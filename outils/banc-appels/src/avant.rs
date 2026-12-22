//! Le Hub tel qu'il était avant le travail sur la qualité (2026-12-21) : sert de point de comparaison.
#![allow(dead_code)]
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use declined_crypto::{CallKey, FrameCrypter};
use iroh::endpoint::Connection;

type Uid = String;
pub type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

/// Chemin rapide des médias : sans verrou sur l'état général.
#[derive(Default)]
pub struct Hub {
    out: Option<FrameCrypter>,
    /// Clé derrière `out` : la même clé ne doit jamais repartir d'un compteur à zéro.
    out_key: Option<CallKey>,
    muted: bool,
    pub peers: HashMap<Uid, PeerMedia>,
    pub sink: Option<Sink>,
}

pub struct PeerMedia {
    keys: Vec<FrameCrypter>,
    pub conn: Option<Connection>,
    pub since: Instant,
    pub direct: bool,
    pub warned: bool,
    muted: bool,
    /// Images en cours d'envoi : au-delà d'un seuil on saute, pour ne pas prendre du retard.
    inflight: Arc<AtomicUsize>,
}

impl Default for PeerMedia {
    fn default() -> Self {
        PeerMedia { keys: Vec::new(), conn: None, since: Instant::now(), direct: false, warned: false, muted: false, inflight: Arc::default() }
    }
}

const MAX_INFLIGHT: usize = 12;
/// Demande d'image clé (voir lib/call côté interface).
const CONTROL_KEYFRAME: u8 = 9;

impl Hub {
    /// Trame de l'interface → chiffrée → envoyée en direct à chaque participant.
    pub fn send(&mut self, frame: &[u8], rt: &tokio::runtime::Handle) {
        let Some(kind) = frame.first().copied() else { return };
        if self.muted && kind == 0 {
            return;
        }
        let Some(ct) = self.out.as_mut().and_then(|o| o.encrypt_frame(frame).ok()) else { return };
        let ct = bytes_of(ct);
        let mut dropped = false;
        for p in self.peers.values() {
            let Some(c) = p.conn.as_ref().filter(|c| p.direct && c.close_reason().is_none()) else { continue };
            if matches!(kind, 0 | 3 | CONTROL_KEYFRAME) && c.max_datagram_size().is_some_and(|m| ct.len() <= m) {
                let _ = c.send_datagram(ct.clone());
                continue;
            }
            if p.inflight.load(Ordering::Relaxed) >= MAX_INFLIGHT {
                dropped = true;
                continue;
            }
            p.inflight.fetch_add(1, Ordering::Relaxed);
            let (c, ct, n) = (c.clone(), ct.clone(), p.inflight.clone());
            rt.spawn(async move {
                let send = async {
                    let mut s = c.open_uni().await.ok()?;
                    s.write_all(&ct).await.ok()?;
                    s.finish().ok()?;
                    s.stopped().await.ok()
                };
                let _ = tokio::time::timeout(std::time::Duration::from_secs(2), send).await;
                n.fetch_sub(1, Ordering::Relaxed);
            });
        }
        // Une image sautée casse la suite pour ce spectateur : on demande une image clé à l'encodeur.
        if dropped && matches!(kind, 1 | 2) {
            if let Some(s) = self.sink.clone() {
                let mut f = vec![0u8; 32];
                f.extend_from_slice(&[CONTROL_KEYFRAME, 0, 0, 0, 0, 0, 0, 0, 0, 0, kind]);
                s(f);
            }
        }
    }

    pub fn receive(&mut self, uid: &str, data: &[u8]) {
        let Some(p) = self.peers.get_mut(uid) else { return };
        for k in p.keys.iter_mut().rev() {
            if let Ok((_, plain)) = k.decrypt_frame(data) {
                if p.muted && plain.first() == Some(&0) {
                    return;
                }
                if let (Some(s), Ok(id)) = (self.sink.clone(), hex::decode(uid)) {
                    let mut f = id;
                    f.extend_from_slice(&plain);
                    s(f);
                }
                return;
            }
        }
    }

    fn close(&mut self) {
        for (_, p) in self.peers.drain() {
            if let Some(c) = p.conn {
                c.close(0u32.into(), b"");
            }
        }
        self.out = None;
        self.out_key = None;
        self.muted = false;
    }
}

fn bytes_of(v: Vec<u8>) -> bytes::Bytes {
    bytes::Bytes::from(v)
}


impl Hub {
    pub fn keys(&mut self, uid: &str, mine: &CallKey, theirs: &CallKey) {
        self.out = Some(FrameCrypter::new(mine, 0));
        self.peers.entry(uid.into()).or_default().keys.push(FrameCrypter::new(theirs, 1));
    }
}

/// Copie de `attach_call` (engine/mod.rs).
pub fn attach(hub: &Arc<Mutex<Hub>>, uid: &str, conn: Connection) {
    {
        let mut h = hub.lock().unwrap();
        let p = h.peers.entry(uid.into()).or_default();
        p.conn = Some(conn.clone());
        p.direct = true;
    }
    let (h2, u2, c2) = (hub.clone(), uid.to_string(), conn.clone());
    tokio::spawn(async move {
        while let Ok(d) = c2.read_datagram().await {
            h2.lock().unwrap().receive(&u2, &d);
        }
    });
    let (hub, uid) = (hub.clone(), uid.to_string());
    tokio::spawn(async move {
        while let Ok(mut s) = conn.accept_uni().await {
            let (hub, uid) = (hub.clone(), uid.clone());
            tokio::spawn(async move {
                if let Ok(b) = s.read_to_end(4 << 20).await {
                    hub.lock().unwrap().receive(&uid, &b);
                }
            });
        }
    });
}
