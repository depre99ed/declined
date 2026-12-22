//! Réseau simulé : chaque sens a sa perte (isolée ou en rafales), son délai, sa gigue, son débit
//! (file d'attente limitée, comme une box) et ses coupures. Tirages reproductibles (graine).
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::io;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use bytes::Bytes;
use iroh::endpoint::transports::{CustomEndpoint, CustomSender, CustomTransport, RecvInfo, Transmit};
use iroh_base::{CustomAddr, EndpointId};
use tokio::sync::mpsc;

pub const ID: u64 = 0xAB21;

pub fn addr(id: EndpointId) -> CustomAddr {
    CustomAddr::from((ID, &id.as_bytes()[..]))
}

/// Un sens de la liaison. Les temps sont en millisecondes depuis le début de la mesure.
#[derive(Clone, Debug, Default)]
pub struct Sens {
    pub delai: f64,
    /// Gigue : retard variable entre 0 et cette valeur, qui change toutes les 60 ms environ (comme un
    /// Wi-Fi chargé, l'ordre est gardé). En plus, 3 % des paquets sont doublés par les suivants.
    pub gigue: f64,
    /// Part de paquets perdus (0..1).
    pub perte: f64,
    /// Longueur moyenne d'une rafale de pertes, en paquets (1 : pertes isolées).
    pub rafale: f64,
    /// Débit (kbit/s) à partir d'un instant. Vide : illimité.
    pub debit: Vec<(f64, f64)>,
    /// File d'attente de la box (ms au débit courant) ; au-delà, les paquets tombent.
    pub file: f64,
    /// Coupures totales : (début, durée).
    pub coupures: Vec<(f64, f64)>,
}

struct Lien {
    r: Sens,
    graine: u64,
    mauvais: bool,
    libre: f64,
    vague: (f64, f64, f64),
    dernier: f64,
    pub envoyes: u64,
    pub octets: u64,
    pub perdus: u64,
}

impl Lien {
    fn alea(&mut self) -> f64 {
        self.graine = self.graine.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.graine;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Instant d'arrivée, ou None si le paquet est perdu.
    fn passe(&mut self, t: f64, n: usize) -> Option<f64> {
        self.envoyes += 1;
        self.octets += n as u64 + 28;
        if self.r.coupures.iter().any(|(d, l)| t >= *d && t < d + l) {
            self.perdus += 1;
            return None;
        }
        let mut depart = t;
        if let Some((_, k)) = self.r.debit.iter().rev().find(|(d, _)| t >= *d) {
            let attente = (self.libre - t).max(0.0);
            if attente > self.r.file {
                self.perdus += 1;
                return None;
            }
            self.libre = self.libre.max(t) + (n + 28) as f64 * 8.0 / k;
            depart = self.libre;
        }
        // Gilbert-Elliott : la perte moyenne est `perte`, une rafale dure `rafale` paquets.
        let (p, r) = (self.r.perte, 1.0 / self.r.rafale.max(1.0));
        let x = self.alea();
        self.mauvais = if self.r.rafale <= 1.0 { x < p } else if self.mauvais { x > r } else { x < p * r / (1.0 - p) };
        if self.mauvais {
            self.perdus += 1;
            return None;
        }
        if t >= self.vague.0 + 60.0 {
            self.vague = (t, self.vague.2, self.r.gigue * self.alea());
        }
        let g = self.vague.1 + (self.vague.2 - self.vague.1) * ((t - self.vague.0) / 60.0);
        let arrivee = depart + self.r.delai + g;
        if self.alea() < 0.03 {
            return Some(arrivee + self.r.gigue.clamp(3.0, 30.0) * self.alea());
        }
        self.dernier = self.dernier.max(arrivee);
        Some(self.dernier)
    }
}

type Colis = (Bytes, CustomAddr);

struct Etat {
    t0: Instant,
    liens: HashMap<(EndpointId, EndpointId), Lien>,
    boites: HashMap<EndpointId, mpsc::UnboundedSender<Colis>>,
    route: BinaryHeap<Reverse<(Instant, u64)>>,
    colis: HashMap<u64, (EndpointId, Colis)>,
    n: u64,
    /// Temps où le PC était trop occupé pour simuler (ms) : au-delà de ~100, la mesure ne vaut rien.
    pub retard: f64,
}

#[derive(Clone)]
pub struct Reseau(Arc<Mutex<Etat>>);

impl std::fmt::Debug for Reseau {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reseau")
    }
}

impl Reseau {
    pub fn new() -> Self {
        let r = Reseau(Arc::new(Mutex::new(Etat { t0: Instant::now(), liens: HashMap::new(), boites: HashMap::new(), route: BinaryHeap::new(), colis: HashMap::new(), n: 0, retard: 0.0 })));
        let w = Arc::downgrade(&r.0);
        // Fil à part, précis à la fraction de milliseconde, sans changer la minuterie de Windows :
        // les minuteries de QUIC restent celles de l'appli réelle.
        std::thread::spawn(move || {
            let mut avant = Instant::now();
            while let Some(e) = w.upgrade() {
                let mut e = e.lock().unwrap();
                let now = Instant::now();
                let trou = (now - avant).as_secs_f64() * 1000.0;
                if trou > 8.0 {
                    e.retard += trou;
                }
                avant = now;
                while e.route.peek().is_some_and(|Reverse((t, _))| *t <= now) {
                    let Reverse((_, k)) = e.route.pop().unwrap();
                    if let Some((to, c)) = e.colis.remove(&k) {
                        if let Some(b) = e.boites.get(&to) {
                            let _ = b.send(c);
                        }
                    }
                }
                drop(e);
                // Un vrai sommeil : attendre en boucle occupait un cœur entier par essai.
                std::thread::sleep(Duration::from_micros(200));
            }
        });
        r
    }

    pub fn retard(&self) -> f64 {
        self.0.lock().unwrap().retard.round()
    }

    /// Règle un sens et remet l'horloge à zéro si demandé.
    pub fn regle(&self, de: EndpointId, a: EndpointId, r: Sens, graine: u64) {
        let mut e = self.0.lock().unwrap();
        e.liens.insert((de, a), Lien { r, graine, mauvais: false, libre: 0.0, vague: (-1e9, 0.0, 0.0), dernier: 0.0, envoyes: 0, octets: 0, perdus: 0 });
    }

    pub fn depart(&self) -> Instant {
        let mut e = self.0.lock().unwrap();
        e.t0 = Instant::now();
        e.t0
    }

    /// (paquets envoyés, octets, perdus) dans ce sens.
    pub fn compte(&self, de: EndpointId, a: EndpointId) -> (u64, u64, u64) {
        let e = self.0.lock().unwrap();
        e.liens.get(&(de, a)).map(|l| (l.envoyes, l.octets, l.perdus)).unwrap_or_default()
    }

    pub fn transport(&self, id: EndpointId) -> Arc<Prise> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.0.lock().unwrap().boites.insert(id, tx);
        Arc::new(Prise { id, net: self.clone(), ici: n0_watcher::Watchable::new(vec![addr(id)]), rx: Mutex::new(Some(rx)) })
    }

    fn envoie(&self, de: EndpointId, a: EndpointId, data: &[u8]) {
        let mut e = self.0.lock().unwrap();
        let t = e.t0.elapsed().as_secs_f64() * 1000.0;
        let quand = match e.liens.get_mut(&(de, a)) {
            Some(l) => match l.passe(t, data.len()) {
                Some(q) => q,
                None => return,
            },
            None => t,
        };
        let at = e.t0 + Duration::from_secs_f64(quand.max(0.0) / 1000.0);
        e.n += 1;
        let k = e.n;
        e.colis.insert(k, (a, (Bytes::copy_from_slice(data), addr(de))));
        e.route.push(Reverse((at, k)));
    }
}

#[derive(Debug)]
pub struct Prise {
    id: EndpointId,
    net: Reseau,
    ici: n0_watcher::Watchable<Vec<CustomAddr>>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<Colis>>>,
}

#[derive(Debug)]
struct Bout {
    id: EndpointId,
    net: Reseau,
    ici: n0_watcher::Watchable<Vec<CustomAddr>>,
    rx: mpsc::UnboundedReceiver<Colis>,
}

#[derive(Debug)]
struct Envoi {
    id: EndpointId,
    net: Reseau,
}

impl CustomTransport for Prise {
    fn bind(&self) -> io::Result<Box<dyn CustomEndpoint>> {
        let rx = self.rx.lock().unwrap().take().ok_or_else(|| io::Error::other("déjà ouvert"))?;
        Ok(Box::new(Bout { id: self.id, net: self.net.clone(), ici: self.ici.clone(), rx }))
    }
}

impl CustomEndpoint for Bout {
    fn watch_local_addrs(&self) -> n0_watcher::Direct<Vec<CustomAddr>> {
        self.ici.watch()
    }
    fn create_sender(&self) -> Arc<dyn CustomSender> {
        Arc::new(Envoi { id: self.id, net: self.net.clone() })
    }
    fn poll_recv(&mut self, cx: &mut Context, bufs: &mut [io::IoSliceMut<'_>], metas: &mut [noq_udp::RecvMeta], infos: &mut [RecvInfo]) -> Poll<io::Result<usize>> {
        if bufs.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let mut n = 0;
        while n < bufs.len() {
            match self.rx.poll_recv(cx) {
                Poll::Ready(Some((d, from))) => {
                    if d.len() > bufs[n].len() {
                        continue;
                    }
                    bufs[n][..d.len()].copy_from_slice(&d);
                    metas[n].len = d.len();
                    metas[n].stride = d.len();
                    infos[n] = RecvInfo::new(from, Some(addr(self.id)));
                    n += 1;
                }
                Poll::Ready(None) => return Poll::Ready(Err(io::Error::other("fermé"))),
                Poll::Pending => break,
            }
        }
        if n > 0 { Poll::Ready(Ok(n)) } else { Poll::Pending }
    }
}

impl CustomSender for Envoi {
    fn is_valid_send_addr(&self, a: &CustomAddr) -> bool {
        a.id() == ID
    }
    fn poll_send(&self, _: &mut Context, dst: &CustomAddr, _: Option<&CustomAddr>, t: &Transmit<'_>) -> Poll<io::Result<()>> {
        let Ok(k) = <&[u8; 32]>::try_from(dst.data()) else { return Poll::Ready(Err(io::Error::other("adresse"))) };
        let to = EndpointId::from_bytes(k).map_err(io::Error::other)?;
        for d in t.contents.chunks(t.segment_size.unwrap_or(t.contents.len()).max(1)) {
            self.net.envoie(self.id, to, d);
        }
        Poll::Ready(Ok(()))
    }
}
