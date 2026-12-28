//! Un bot joue un fichier dans un salon vocal : des trames de voix comme celles du micro, sans micro.
//!
//! Il n'entend rien : il ne reçoit la clé de personne (`voice::send_key`), et rien ne lui est envoyé (`Hub::bots`).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::state::{Fail, Res};
use super::Engine;
use crate::model::CoreEvent;

const FRAME: Duration = Duration::from_millis(20);
/// Un fichier plus gros n'est pas chargé : trois heures à 160 kbit/s.
const MAX_FILE: u64 = 220 << 20;
/// Niveau annoncé : de quoi allumer le contour « parle ».
const LEVEL: u8 = 100;

/// Images déjà compressées (H.264, Annex B, une par élément), qui arrivent à mesure qu'on les consomme.
pub struct Video {
    pub frames: tokio::sync::mpsc::Receiver<Vec<u8>>,
    pub codec: String,
    pub width: u16,
    pub height: u16,
    pub fps: u8,
}

/// Une image au-delà n'est pas envoyée.
const MAX_IMAGE: usize = 2 << 20;

/// Contient une image complète (IDR) : on peut commencer à regarder ici.
fn is_key(b: &[u8]) -> bool {
    b.windows(4).any(|w| w[..3] == [0, 0, 1] && w[3] & 0x1f == 5)
}

/// Même forme que lib/call/frame.ts : en-tête, numéro, réglages du décodeur sur les images clés, puis l'image.
fn image(v: &Video, b: &[u8], n: u64) -> Vec<u8> {
    let key = is_key(b);
    let mut f = vec![2u8, key as u8];
    f.extend_from_slice(&(n * 1_000_000 / v.fps as u64).to_be_bytes());
    f.push(1 << 4 | key as u8);
    f.extend_from_slice(&(n as u16).to_be_bytes());
    if key {
        f.extend_from_slice(&v.width.to_be_bytes());
        f.extend_from_slice(&v.height.to_be_bytes());
        f.extend_from_slice(&[v.fps, v.codec.len() as u8]);
        f.extend_from_slice(v.codec.as_bytes());
        f.extend_from_slice(&[0, 0]);
    }
    f.extend_from_slice(b);
    f
}

pub struct Track {
    /// Type de trame : la voix, ou le son d'un partage (seulement à ceux qui regardent).
    kind: u8,
    /// Distingue deux morceaux du même salon : la fin du premier n'est pas celle du second.
    id: String,
    packets: Vec<Vec<u8>>,
    stereo: bool,
    chan: String,
    at: AtomicUsize,
    paused: AtomicBool,
    stopped: AtomicBool,
}

impl Track {
    fn view(&self) -> Value {
        let ms = |n: usize| n * FRAME.as_millis() as usize;
        json!({ "id": self.id, "channelId": self.chan, "positionMs": ms(self.at.load(Relaxed)), "durationMs": ms(self.packets.len()), "paused": self.paused.load(Relaxed) })
    }

    /// Même forme que lib/call/frame.ts : en-tête, charge, une copie du paquet précédent, et toujours la même taille.
    fn frame(&self, i: usize, seq: u16, fresh: bool, slot: usize) -> Vec<u8> {
        let copy = (i > 0 && !fresh).then(|| &self.packets[i - 1]);
        let list: Vec<&Vec<u8>> = copy.into_iter().chain([&self.packets[i]]).collect();
        let mut f = vec![self.kind, 0];
        f.extend_from_slice(&(seq as u64 * 20_000).to_be_bytes());
        f.extend_from_slice(&seq.to_be_bytes());
        f.push(fresh as u8 | (((i + 1 == self.packets.len()) as u8) << 1) | ((self.stereo as u8) << 3));
        f.extend_from_slice(&[LEVEL, list.len() as u8 - 1]);
        list.iter().for_each(|p| f.extend_from_slice(&(p.len() as u16).to_be_bytes()));
        list.iter().for_each(|p| f.extend_from_slice(p));
        f.resize(f.len().max(10 + 5 + 2 * (2 + slot)), 0);
        f
    }
}

impl Engine {
    /// Remplace ce qui était en train de jouer.
    pub async fn play(self: &Arc<Self>, chan: &str, path: &str) -> Res<Value> {
        self.begin(chan, path, None).await
    }

    /// Diffuse une vidéo comme un partage d'écran : elle n'est envoyée qu'à ceux qui la regardent.
    pub async fn play_video(self: &Arc<Self>, chan: &str, sound: &str, v: Video) -> Res<Value> {
        if !(1..=60).contains(&v.fps) || v.width == 0 || v.height == 0 || v.codec.len() > 40 {
            return Err("Format vidéo inattendu.".into());
        }
        self.begin(chan, sound, Some(v)).await
    }

    async fn begin(self: &Arc<Self>, chan: &str, path: &str, video: Option<Video>) -> Res<Value> {
        let path = std::path::PathBuf::from(path);
        let (packets, stereo) = tokio::task::spawn_blocking(move || {
            if std::fs::metadata(&path)?.len() > MAX_FILE {
                return Err(Fail::from("Ce fichier est trop gros : 220 Mio au plus."));
            }
            super::sounds::track(&std::fs::read(&path)?)
        })
        .await
        .map_err(|e| Fail(e.to_string()))??;
        if !self.in_voice(chan).await {
            return Err("Entre d'abord dans ce salon vocal (joinVoice).".into());
        }
        let kind = if video.is_some() { 3 } else { 0 };
        if video.is_some() {
            self.st.lock().await.voice_set(|p| p.streaming = true)?;
        }
        let t = Arc::new(Track { kind, id: hex::encode(rand::random::<[u8; 8]>()), packets, stereo, chan: chan.into(), at: AtomicUsize::new(0), paused: AtomicBool::new(false), stopped: AtomicBool::new(false) });
        if let Some(old) = self.player.lock().unwrap().replace(t.clone()) {
            old.stopped.store(true, Relaxed);
        }
        let (e, view) = (self.clone(), t.view());
        tokio::spawn(async move { e.run_track(t, video).await });
        Ok(view)
    }

    async fn in_voice(&self, chan: &str) -> bool {
        self.st.lock().await.voice.mine.as_ref().is_some_and(|m| m.chan == chan)
    }

    async fn run_track(self: Arc<Self>, t: Arc<Track>, mut video: Option<Video>) {
        let mut shown = 0u64;
        let rt = tokio::runtime::Handle::current();
        let slot = t.packets.iter().map(Vec::len).max().unwrap_or(0);
        // Les numéros continuent d'un morceau à l'autre : chez les autres, c'est le même micro.
        let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() / 20;
        let (mut seq, mut fresh) = (epoch as u16, true);
        let (mut start, mut sent, mut checked) = (Instant::now(), 0u32, Instant::now());
        while !t.stopped.load(Relaxed) && t.at.load(Relaxed) < t.packets.len() {
            tokio::time::sleep(Duration::from_millis(8)).await;
            if checked.elapsed() > Duration::from_millis(500) {
                checked = Instant::now();
                if !self.in_voice(&t.chan).await {
                    break;
                }
            }
            if t.paused.load(Relaxed) {
                (start, sent, fresh) = (Instant::now(), 0, true);
                continue;
            }
            // L'ordinateur a dormi ou calé : on reprend ici, sans rattraper en rafale.
            if start.elapsed() > FRAME * (sent + 25) {
                (start, sent, fresh) = (Instant::now(), 0, true);
            }
            while FRAME * sent <= start.elapsed() {
                let i = t.at.load(Relaxed);
                if i >= t.packets.len() {
                    break;
                }
                let f = t.frame(i, seq, fresh, slot);
                self.hub.lock().unwrap().send(&f, &rt);
                (seq, sent, fresh) = (seq.wrapping_add(1), sent + 1, false);
                t.at.store(i + 1, Relaxed);
            }
            // L'image suit le son : sa date vient de ce qui a déjà été joué, donc une pause ou un à-coup les garde ensemble.
            if let Some(v) = &mut video {
                while shown * 50 <= t.at.load(Relaxed) as u64 * v.fps as u64 {
                    match v.frames.try_recv() {
                        Ok(b) => {
                            if b.len() <= MAX_IMAGE {
                                self.hub.lock().unwrap().send(&image(v, &b, shown), &rt);
                            }
                            shown += 1;
                        }
                        // Pas encore prête, ou film fini avant le son.
                        Err(_) => break,
                    }
                }
            }
        }
        let finished = t.at.load(Relaxed) >= t.packets.len();
        // Remplacé par un autre morceau : c'est lui qui décide si le partage continue.
        let last = {
            let mut p = self.player.lock().unwrap();
            let last = p.as_ref().is_some_and(|x| Arc::ptr_eq(x, &t));
            if last {
                *p = None;
            }
            last || p.as_ref().is_some_and(|x| x.kind == 0)
        };
        if video.is_some() && last {
            let _ = self.st.lock().await.voice_set(|p| p.streaming = false);
        }
        let _ = self.events.send(CoreEvent::BotAudioEnd { id: t.id.clone(), channel_id: t.chan.clone(), finished });
    }

    /// « pause », « resume », « stop » ou « state ». Rend ce qui joue, ou rien.
    pub fn audio(&self, action: &str) -> Res<Value> {
        let p = self.player.lock().unwrap();
        let Some(t) = p.as_ref() else { return Ok(Value::Null) };
        match action {
            "pause" => t.paused.store(true, Relaxed),
            "resume" => t.paused.store(false, Relaxed),
            "stop" => t.stopped.store(true, Relaxed),
            "state" => {}
            _ => return Err("Une action est pause, resume, stop ou state.".into()),
        }
        Ok(t.view())
    }
}
