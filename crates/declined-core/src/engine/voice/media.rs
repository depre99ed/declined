//! Transport des médias d'un appel : chiffrement, envoi, priorités, mesure du réseau.
//!
//! Ne dépend de rien d'autre dans le cœur : `outils/banc-appels` l'essaie tel quel à travers un
//! réseau simulé.
//!
//! - **Voix** : un datagramme par trame, sans attente ni renvoi ; elle passe devant l'image dans
//!   chaque paquet. Ce qui se perd est couvert par les copies embarquées dans les trames suivantes.
//! - **Image** : un flux QUIC par image (une perte n'en bloque qu'une), envoyé seulement à ceux qui
//!   regardent, abandonné s'il prend du retard.
//! - **Débit** : [`Pace`] remplace le contrôle de congestion prévu pour les téléchargements, qui
//!   étranglait la voix à la première perte. Il suit la file d'attente réelle, pas la perte seule.
//! - Rien ne part sans être chiffré. Une liaison directe OU un relais, jamais l'un à la place de l'autre :
//!   si l'un des deux cache son adresse ([`PeerMedia::relay`]), seul le relais est accepté.

use std::any::Any;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use declined_crypto::{CallKey, FrameCrypter};
use bytes::Bytes;
use iroh::endpoint::{Connection, Controller, ControllerFactory, ControllerMetrics, QuicTransportConfig, RecvStream, RttEstimator};
use noq_proto::congestion::CubicConfig;
use tokio::sync::{Notify, Semaphore};

pub type Sink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

/// Types de trames (mêmes numéros que lib/call/frame.ts).
const MIC: u8 = 0;
const CAMERA: u8 = 1;
const SCREEN: u8 = 2;
const SCREEN_AUDIO: u8 = 3;
/// Entre participants : image clé demandée, « je regarde », perte constatée.
const CONTROL: u8 = 9;
/// Entre l'interface et le cœur seulement, jamais sur le réseau : débits souhaités / mesures.
pub const LOCAL: u8 = 10;
/// Ordres d'une trame de contrôle (premier octet de sa charge), puis les 32 octets de la personne visée.
const WATCH: u8 = 0x10;
const UNWATCH: u8 = 0x20;
const LOSS: u8 = 0x30;
/// [type][drapeaux][horodatage u64].
const HEAD: usize = 10;
/// Drapeau d'une trame de son : remplissage, rien à jouer (voir lib/call/frame.ts).
const FILLER: u8 = 16;

/// Chuchotement : après un changement, le temps laissé à ce qui sort encore de la capture (personne de
/// plus ne l'entend), puis celui pendant lequel les trames partent sans leurs copies des précédentes.
const HOLD: Duration = Duration::from_millis(300);
const SCRUB: Duration = Duration::from_millis(600);

/// « Je regarde » est répété toutes les 3 s ; au-delà de ce délai, la personne ne regarde plus.
const WATCH_LIFE: Duration = Duration::from_secs(10);
/// Si la personne qui partage l'a choisi : une image clé par minute à ceux qui ne regardent pas, pour l'aperçu.
const THUMB_EVERY: Duration = Duration::from_secs(60);

/// Ce qu'une même personne peut faire garder en mémoire, reconnexions comprises : images en cours de
/// réception, leur poids total, et le temps laissé à chacune.
const INBOX_STREAMS: usize = 128;
const INBOX_BYTES: usize = 8 << 20;
const IMAGE_MAX: usize = 4 << 20;
const IMAGE_LIFE: Duration = Duration::from_secs(5);

fn direct(c: &Connection) -> bool {
    c.paths().iter().any(|p| p.is_selected() && p.is_ip())
}

fn relayed(c: &Connection) -> bool {
    crate::net::uses_only(c, |p| p.is_relay())
}

/// Trame de voix sans aucun son, de la même taille que celle-ci.
fn blank(frame: &[u8]) -> Vec<u8> {
    let mut f = vec![0; frame.len()];
    let n = frame.len().min(HEAD + 2);
    f[..n].copy_from_slice(&frame[..n]);
    if let Some(flags) = f.get_mut(HEAD + 2) {
        *flags = FILLER;
    }
    f
}

/// La même trame de voix, sans les copies des précédentes qu'elle embarque (voir lib/call/frame.ts). Même
/// taille. Illisible : muette, jamais telle quelle.
fn without_copies(frame: &[u8]) -> Vec<u8> {
    let strip = || {
        // [seq 2][drapeaux][niveau][k][k+1 longueurs][trames n-k … n-1][trame n][zéros]
        let p = frame.get(HEAD..)?;
        let k = *p.get(4)? as usize;
        let len = |i: usize| p.get(5 + 2 * i..7 + 2 * i).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
        let mut at = 5 + 2 * (k + 1);
        for i in 0..k {
            at += len(i)?;
        }
        let data = p.get(at..at.checked_add(len(k)?)?)?;
        let mut out = vec![0; frame.len()];
        out[..HEAD + 4].copy_from_slice(&frame[..HEAD + 4]);
        out[HEAD + 5..HEAD + 7].copy_from_slice(&(data.len() as u16).to_be_bytes());
        out[HEAD + 7..HEAD + 7 + data.len()].copy_from_slice(data);
        Some(out)
    };
    strip().unwrap_or_else(|| blank(frame))
}

fn is_filler(frame: &[u8]) -> bool {
    matches!(frame.first(), Some(&(MIC | SCREEN_AUDIO))) && frame.get(HEAD + 2).is_some_and(|f| f & FILLER != 0)
}

// ------------------------------------------------------------------ débit

/// Réglages QUIC de toutes les connexions.
///
/// On ne peut pas les réserver aux appels : à l'arrivée d'une connexion, son usage ne se lit pas encore
/// (la poignée de main post-quantique tient sur plusieurs paquets). [`Pace`] se comporte donc comme
/// d'habitude pour les messages et les fichiers, et ne change qu'une fois branché sur un appel.
pub fn transport() -> QuicTransportConfig {
    QuicTransportConfig::builder()
        .congestion_controller_factory(Arc::new(PaceFactory))
        .max_concurrent_uni_streams((INBOX_STREAMS as u32).into())
        // Ce qui attend d'être lu reste borné (illimité par défaut).
        .receive_window((INBOX_BYTES as u32).into())
        // Un paquet doublé par quelques autres n'est pas un paquet perdu (3 par défaut, trop peu en Wi-Fi).
        .packet_threshold(24)
        .time_threshold(1.3)
        // Peu de réserve : une voix vieille d'une seconde ne sert plus à rien.
        .datagram_send_buffer_size(48 * 1024)
        .build()
}

struct PaceFactory;

impl ControllerFactory for PaceFactory {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        let usual = Arc::new(CubicConfig::default()).build(now, mtu);
        Box::new(Pace { flow: Arc::new(Mutex::new(Flow::new(now))), call: Arc::default(), usual })
    }
}

/// Contrôleur de débit d'un chemin réseau, partagé avec le [`Hub`] qui en lit l'état.
#[derive(Debug)]
struct Pace {
    flow: Arc<Mutex<Flow>>,
    /// Ce chemin sert à un appel : [`Flow`] décide. Sinon, le contrôle de congestion habituel.
    call: Arc<AtomicBool>,
    usual: Box<dyn Controller>,
}

impl Pace {
    fn call(&self) -> bool {
        self.call.load(Ordering::Relaxed)
    }
}

const START: f64 = 2_000_000.0;
/// Réseau de la maison (aller-retour de quelques millisecondes) : pas besoin de monter par étapes.
const START_LAN: f64 = 20_000_000.0;
const FLOOR: f64 = 64_000.0;
const CEIL: f64 = 40_000_000.0;
/// Par un relais, l'envoi est celui d'une seule maison, partagé entre tous : jamais plus par liaison.
const RELAY_CEIL: f64 = 4_000_000.0;
/// Débit le plus haut accordé sur un espoir, sans qu'il ait été atteint : de quoi tenir le 1080p.
const HOPE: f64 = 3_500_000.0;
const STEP: Duration = Duration::from_millis(200);

#[derive(Debug)]
struct Trial {
    at: Instant,
    rate: f64,
    loss: f64,
    queue: Duration,
}

/// Débits en bit/s.
#[derive(Debug)]
struct Flow {
    /// Débit que ce chemin supporte sans file d'attente, à notre connaissance.
    rate: f64,
    /// Aller-retour à vide : plus petite mesure des ~30 dernières secondes (3 tranches de 10 s).
    base: [Duration; 3],
    base_at: Instant,
    rtt: Duration,
    /// Plus petit aller-retour de la tranche en cours : insensible à la gigue, monte si une file se forme.
    low: Option<Duration>,
    /// Somme et nombre des mesures de la tranche : leur écart au minimum est la gigue.
    sum: Duration,
    count: u32,
    jitter: Duration,
    queue: Duration,
    acked: u64,
    lost: u64,
    sent: u64,
    /// Débit réellement livré, lissé.
    delivered: f64,
    /// Plus fort débit livré récemment sans qu'une file se forme : preuve que le lien le supporte. S'oublie en une minute.
    proof: f64,
    /// Perte lissée ; `noise` : part qui ne dépend pas de notre débit (mauvais Wi-Fi), prouvée par un essai.
    loss: f64,
    noise: f64,
    /// Baisse en cours d'essai : si rien ne s'améliore, le débit n'était pas en cause et il est rendu.
    trial: Option<Trial>,
    step: Instant,
    congested: Option<Instant>,
    /// Dernière baisse, et la file à ce moment : tant qu'elle se vide, on ne baisse pas davantage.
    cut: Instant,
    cut_queue: Duration,
    /// Ce que le lien laissait passer à la dernière congestion.
    ceiling: Option<f64>,
    /// Premier envoi resté sans réponse.
    waiting: Option<Instant>,
    /// Vient de sortir d'une coupure : ces mesures-là ne disent rien du débit.
    settling: Option<Instant>,
}

impl Flow {
    fn new(now: Instant) -> Self {
        Flow {
            rate: START,
            base: [Duration::MAX; 3],
            base_at: now,
            rtt: Duration::from_millis(100),
            low: None,
            sum: Duration::ZERO,
            count: 0,
            jitter: Duration::ZERO,
            queue: Duration::ZERO,
            acked: 0,
            lost: 0,
            sent: 0,
            delivered: 0.0,
            proof: 0.0,
            loss: 0.0,
            noise: 0.0,
            trial: None,
            step: now,
            congested: None,
            cut: now,
            cut_queue: Duration::ZERO,
            ceiling: None,
            waiting: None,
            settling: None,
        }
    }

    fn base(&self) -> Duration {
        let b = self.base.iter().min().copied().unwrap_or(Duration::MAX);
        if b == Duration::MAX { self.rtt } else { b }
    }

    /// Plus aucune réponse : liaison coupée (Wi-Fi perdu, câble débranché…).
    fn stalled(&self, now: Instant) -> bool {
        let limit = (self.rtt * 3).max(Duration::from_millis(800));
        self.waiting.is_some_and(|t| now.saturating_duration_since(t) > limit)
    }

    fn sent(&mut self, now: Instant, bytes: u64) {
        self.sent += bytes;
        self.waiting.get_or_insert(now);
        self.advance(now);
    }

    fn acked(&mut self, now: Instant, at: Instant, bytes: u64, rtt: Duration) {
        if self.stalled(now) {
            // Retour après une coupure : on repart un peu plus bas, sans tenir compte de ce qui s'est perdu.
            self.rate = (self.rate * 0.7).max(FLOOR);
            self.settling = Some(now + Duration::from_millis(600));
        }
        self.waiting = None;
        self.rtt = rtt;
        let one = now.saturating_duration_since(at);
        if one < Duration::from_millis(5) && self.congested.is_none() {
            self.rate = self.rate.max(START_LAN);
        }
        self.low = Some(self.low.map_or(one, |l| l.min(one)));
        self.sum += one;
        self.count += 1;
        self.base[0] = self.base[0].min(one);
        self.acked += bytes;
        self.advance(now);
    }

    /// Bilan toutes les 200 ms.
    fn advance(&mut self, now: Instant) {
        let dt = now.saturating_duration_since(self.step);
        if dt < STEP {
            return;
        }
        let secs = dt.as_secs_f64();
        self.step = now;
        let (acked, lost, sent) = (std::mem::take(&mut self.acked), std::mem::take(&mut self.lost), std::mem::take(&mut self.sent));
        if now.saturating_duration_since(self.base_at) > Duration::from_secs(10) {
            self.base_at = now;
            self.base.rotate_right(1);
            self.base[0] = self.low.unwrap_or(Duration::MAX);
        }
        let low = self.low.take();
        let mean = std::mem::take(&mut self.sum) / std::mem::take(&mut self.count).max(1);
        if self.settling.is_some_and(|t| now < t) || dt > STEP * 4 {
            return;
        }
        let Some(low) = low else { return };
        self.settling = None;
        let (bps, sent) = (acked as f64 * 8.0 / secs, sent as f64 * 8.0 / secs);
        self.delivered += (bps - self.delivered) * (secs / 0.6).min(1.0);
        if acked + lost > 0 {
            self.loss += (lost as f64 / (acked + lost) as f64 - self.loss) * (secs / 1.6).min(1.0);
        }
        self.noise = self.noise.min(self.loss * 1.5);
        self.jitter = (self.jitter * 7 + mean.saturating_sub(low)) / 8;
        self.queue = (self.queue * 2 + low.saturating_sub(self.base())) / 3;

        let limit = Duration::from_millis(45) + self.jitter.mul_f64(0.8);
        let excess = self.loss - self.noise * 1.4 - 0.02;
        let (slow, lossy) = (self.queue > limit, excess > 0.06);
        if slow || lossy {
            if let Some(t) = self.trial.take_if(|t| now.saturating_duration_since(t.at) > Duration::from_millis(2500) + self.rtt) {
                // Débit baissé depuis plus de deux secondes sans effet : ce lien est comme ça (perte de fond,
                // ou trajet devenu plus long). On l'admet et on rend le débit.
                let same = |now: f64, then: f64| now > then * 0.6;
                let useless = sent < self.rate * 1.2 + 100_000.0
                    && (!lossy || same(self.loss, t.loss)) && (!slow || same(self.queue.as_secs_f64(), t.queue.as_secs_f64()));
                if useless {
                    self.noise = self.noise.max(if lossy { self.loss } else { 0.0 });
                    if slow {
                        self.base = [low, Duration::MAX, Duration::MAX];
                        self.base_at = now;
                        self.queue = Duration::ZERO;
                    }
                    self.rate = self.rate.max(t.rate * 0.85);
                    self.congested = None;
                    return;
                }
            }
            // Une file se forme quelque part : on descend sous ce qui passe vraiment, le temps qu'elle se vide.
            let easing = slow && self.trial.is_some() && self.queue < self.cut_queue.mul_f64(0.9);
            if now.saturating_duration_since(self.cut) > (self.rtt + STEP).max(Duration::from_millis(300)) {
                let t = self.trial.get_or_insert(Trial { at: now, rate: self.rate, loss: self.loss, queue: self.queue });
                (t.loss, t.queue) = (t.loss.max(self.loss), t.queue.max(self.queue));
                let start = t.rate;
                self.rate = if easing {
                    self.rate
                } else if !slow {
                    // Des pertes sans file d'attente : baisse mesurée, le temps de savoir si elle sert.
                    (self.rate * 0.85).max(start * 0.55)
                } else {
                    let used = if sent > self.rate * 0.5 { self.delivered } else { sent * 2.0 };
                    if self.trial.as_ref().is_some_and(|t| t.at == now) && sent > self.rate * 0.5 {
                        self.ceiling = Some(self.delivered);
                    }
                    self.rate.min(used) * if self.queue > limit * 3 { 0.7 } else { 0.85 }
                }
                .max(FLOOR);
                self.cut = now;
                self.cut_queue = self.queue;
            }
            self.congested = Some(now);
            return;
        }
        if self.trial.as_ref().is_some_and(|t| now.saturating_duration_since(t.at) > Duration::from_secs(4)) {
            self.trial = None;
        }
        let clear = self.queue < limit.mul_f64(0.55) && excess < 0.02;
        self.proof *= 1.0 - (secs / 60.0).min(1.0);
        if clear {
            self.proof = self.proof.max(bps);
        }
        if clear && sent <= self.rate * 0.5 && sent > 80_000.0 {
            // L'image demande moins que le débit accordé (écran calme) : rien ne prouve qu'il pourrait monter, et la
            // définition restait bloquée. Après quelques secondes sans accroc, on mise sur le double du déjà vu.
            let calm = self.congested.is_none_or(|t| now.saturating_duration_since(t) > Duration::from_secs(5));
            let hope = (self.proof * 2.0).min(HOPE);
            if calm && self.rate < hope {
                self.rate = (self.rate * (1.0 + 0.15 * secs)).min(hope);
            }
        }
        if clear && sent > self.rate * 0.5 {
            // On ne monte que si le débit accordé sert : vite loin de la dernière limite connue, doucement à
            // son approche, puis de plus en plus vite si elle est dépassée sans dommage.
            let calm = self.congested.is_none_or(|t| now.saturating_duration_since(t) > Duration::from_secs(1));
            let grow = match self.ceiling.map(|c| self.rate / c) {
                _ if !calm => 0.0,
                None => 0.9,
                Some(x) if x < 0.85 => 0.4,
                Some(x) => (0.04 + (x - 1.05).max(0.0) * 2.0).min(0.9),
            };
            self.rate = (self.rate * (1.0 + grow * secs)).min(CEIL);
        }
    }

    /// Cadence d'émission : large tant que rien ne coince, serrée après une congestion.
    fn pacing(&self) -> f64 {
        let near = self.congested.map(|t| self.step.saturating_duration_since(t) < Duration::from_secs(15));
        (self.rate * match near {
            Some(true) => 1.3,
            Some(false) => 2.5,
            None => 4.0,
        })
        .max(300_000.0)
    }
}

impl Controller for Pace {
    fn on_sent(&mut self, now: Instant, bytes: u64, pn: u64) {
        self.flow.lock().unwrap().sent(now, bytes);
        self.usual.on_sent(now, bytes, pn);
    }
    fn on_packet_sent(&mut self, now: Instant, bytes: u16, pn: u64) {
        self.usual.on_packet_sent(now, bytes, pn);
    }
    fn on_cwnd_limited(&mut self) {
        self.usual.on_cwnd_limited();
    }
    fn on_ack(&mut self, now: Instant, sent: Instant, bytes: u64, pn: u64, app_limited: bool, rtt: &RttEstimator) {
        self.flow.lock().unwrap().acked(now, sent, bytes, rtt.get());
        self.usual.on_ack(now, sent, bytes, pn, app_limited, rtt);
    }
    fn on_end_acks(&mut self, now: Instant, in_flight: u64, app_limited: bool, largest: Option<u64>) {
        self.usual.on_end_acks(now, in_flight, app_limited, largest);
    }
    fn on_packet_lost(&mut self, bytes: u16, pn: u64, now: Instant) {
        self.flow.lock().unwrap().lost += bytes as u64;
        self.usual.on_packet_lost(bytes, pn, now);
    }
    fn on_congestion_event(&mut self, now: Instant, sent: Instant, persistent: bool, ecn: bool, lost: u64, pn: u64) {
        self.usual.on_congestion_event(now, sent, persistent, ecn, lost, pn);
    }
    fn on_spurious_congestion_event(&mut self) {
        self.usual.on_spurious_congestion_event();
    }
    fn on_mtu_update(&mut self, mtu: u16) {
        self.usual.on_mtu_update(mtu);
    }
    /// Large exprès : c'est le débit qui limite. Pendant une coupure, la voix continue de partir et
    /// passe dès que le réseau revient, au lieu d'attendre la prochaine sonde de QUIC.
    fn window(&self) -> u64 {
        if !self.call() {
            return self.usual.window();
        }
        let f = self.flow.lock().unwrap();
        (512 * 1024).max((f.rate / 8.0 * (f.rtt.as_secs_f64() + 0.5)) as u64)
    }
    fn metrics(&self) -> ControllerMetrics {
        if !self.call() {
            return self.usual.metrics();
        }
        let mut m = ControllerMetrics::default();
        m.congestion_window = self.window();
        let f = self.flow.lock().unwrap();
        m.pacing_rate = Some((f.pacing() / 8.0) as u64);
        m.bandwidth_estimate = Some(f.rate as u64);
        m
    }
    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(Pace { flow: self.flow.clone(), call: self.call.clone(), usual: self.usual.clone_box() })
    }
    fn initial_window(&self) -> u64 {
        self.usual.initial_window()
    }
    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

/// Ce que le contrôleur sait du chemin utilisé.
#[derive(Clone, Copy)]
struct Path {
    rate: f64,
    rtt: Duration,
    stalled: bool,
    /// Âge au-delà duquel une image non reçue est considérée en retard.
    stale: Duration,
    /// Attente dans la file du lien : elle monte quand autre chose prend la place.
    queue: Duration,
}

impl Default for Path {
    fn default() -> Self {
        Path { rate: START, rtt: Duration::from_millis(100), stalled: false, stale: Duration::from_millis(550), queue: Duration::ZERO }
    }
}

/// État du chemin utilisé par un appel. Un chemin neuf (Wi-Fi vers câble…) passe aussitôt en mode appel.
fn path_of(c: &Connection) -> Option<Path> {
    let id = c.paths().iter().find(|p| p.is_selected()).map(|p| p.id())?;
    let pace = c.congestion_state(id)?.into_any().downcast::<Pace>().ok()?;
    pace.call.store(true, Ordering::Relaxed);
    let f = pace.flow.lock().unwrap();
    // Sur un lien qui perd beaucoup, des images plus légères arrivent bien plus souvent entières.
    let mut rate = f.rate * (1.0 - 3.5 * f.noise).max(0.25);
    if relayed(c) {
        rate = rate.min(RELAY_CEIL);
    }
    Some(Path { rate, rtt: f.rtt, stalled: f.stalled(Instant::now()), stale: Duration::from_millis(300) + f.rtt * 4, queue: f.queue })
}

// ------------------------------------------------------------------ pertes vues à la réception

/// Pertes de la voix d'une personne, constatées ici puis renvoyées à celle-ci.
#[derive(Default)]
struct Heard {
    top: Option<u16>,
    /// Trames reçues parmi les 64 dernières (bit 0 : la plus récente).
    seen: u64,
    /// Trames perdues, par longueur de rafale (1, 2, 3, 4 et plus).
    runs: [f64; 4],
    total: f64,
    told: Option<Instant>,
}

impl Heard {
    fn note(&mut self, seq: u16) {
        let Some(top) = self.top else {
            (self.top, self.seen) = (Some(seq), u64::MAX);
            return;
        };
        let ahead = seq.wrapping_sub(top) as i16;
        if ahead <= 0 {
            if ahead > -64 {
                self.seen |= 1 << -ahead;
            }
            return;
        }
        if ahead > 200 {
            *self = Heard { top: Some(seq), seen: u64::MAX, told: self.told, ..Default::default() };
            return;
        }
        for _ in 0..ahead {
            // Au 41e rang une trame a son verdict : les retardataires ont eu 0,8 s.
            self.total = self.total * 0.998 + 1.0;
            self.runs.iter_mut().for_each(|r| *r *= 0.998);
            if self.seen >> 40 & 1 == 1 && self.seen >> 41 & 1 == 0 {
                let n = (self.seen >> 41).trailing_zeros().min(23) as usize;
                self.runs[n.min(4) - 1] += n as f64;
            }
            self.seen <<= 1;
        }
        self.seen |= 1;
        self.top = Some(seq);
    }

    /// (perte en millièmes, copies à embarquer pour que presque rien ne manque).
    fn verdict(&self) -> (u16, u8) {
        if self.total < 20.0 {
            return (0, 1);
        }
        let share = |n: f64| n / self.total;
        // Avec k copies, une rafale de n trames en perd encore n - k.
        let left = |k: usize| (k..4).map(|i| share(self.runs[i]) * (i + 1 - k) as f64 / (i + 1) as f64).sum::<f64>();
        let need = (1..4).find(|k| left(*k) < 0.003).unwrap_or(4);
        ((share(self.runs.iter().sum()) * 1000.0).round() as u16, need as u8)
    }
}

// ------------------------------------------------------------------ participants

#[derive(Default)]
struct Watching {
    /// Cette personne dit ce qu'elle regarde ; sinon (jamais reçu), on lui envoie tout.
    known: bool,
    at: [Option<Instant>; 2],
}

/// Images d'un même genre en route vers une personne.
#[derive(Default)]
struct Lane {
    pending: Arc<Mutex<VecDeque<(u64, Instant)>>>,
    cancel: Arc<Notify>,
    /// La suite d'images est cassée chez elle : plus rien avant une image clé.
    broken: bool,
    thumb: Option<Instant>,
}

impl Lane {
    /// Abandonne tout ce qui attend ; on repartira d'une image clé.
    fn drop_all(&mut self) {
        self.cancel.notify_waiters();
        self.broken = true;
    }
}

pub struct PeerMedia {
    keys: Vec<FrameCrypter>,
    /// Trames arrivées avant leur clé (elle voyage par une autre connexion).
    early: Vec<(Instant, Bytes)>,
    pub conn: Option<Connection>,
    pub since: Instant,
    /// Dernière trame reçue de cette personne et déchiffrée.
    pub got: Option<Instant>,
    pub direct: bool,
    /// L'un de nous deux cache son adresse IP : seul un relais est accepté (`true` : à travers Tor).
    pub relay: Option<bool>,
    /// Je ne cache pas mon adresse : la liaison peut passer du relais au direct en cours d'appel.
    pub open: bool,
    pub warned: bool,
    pub muted: bool,
    watching: Watching,
    lanes: [Lane; 2],
    path: Path,
    heard: Heard,
    /// Ce que cette personne dit perdre de ma voix (millièmes), et les copies qu'il lui faudrait.
    feedback: Option<(Instant, u16, u8)>,
    inbox: Inbox,
}

impl Default for PeerMedia {
    fn default() -> Self {
        PeerMedia {
            keys: Vec::new(),
            early: Vec::new(),
            conn: None,
            since: Instant::now(),
            got: None,
            direct: false,
            relay: None,
            open: false,
            warned: false,
            muted: false,
            watching: Watching::default(),
            lanes: Default::default(),
            path: Path::default(),
            heard: Heard::default(),
            feedback: None,
            inbox: Inbox::default(),
        }
    }
}

impl PeerMedia {
    /// Un écran ne part que vers quelqu'un qui a cliqué sur « Regarder ». Une caméra part aussi le temps de savoir.
    fn wants(&self, kind: u8) -> bool {
        (kind != SCREEN && !self.watching.known) || self.sees(kind)
    }

    /// Cette personne a dit, il y a moins de [`WATCH_LIFE`], qu'elle affiche cette vidéo.
    fn sees(&self, kind: u8) -> bool {
        self.watching.at[kind as usize - 1].is_some_and(|t| t.elapsed() < WATCH_LIFE)
    }

    fn live(&self, is_direct: fn(&Connection) -> bool) -> Option<&Connection> {
        self.conn.as_ref().filter(|c| c.close_reason().is_none() && self.fits(c, is_direct))
    }

    /// Puis-je lire ce que cette personne envoie ?
    #[cfg(test)]
    pub fn has_key(&self) -> bool {
        !self.keys.is_empty()
    }

    /// Le chemin utilisé est-il bien du genre convenu ?
    pub fn fits(&self, c: &Connection, is_direct: fn(&Connection) -> bool) -> bool {
        self.open || if self.relay.is_some() { relayed(c) } else { is_direct(c) }
    }
}

/// Chemin rapide des médias : sans verrou sur l'état général.
pub struct Hub {
    out: Option<FrameCrypter>,
    /// Clé derrière `out` : la même clé ne doit jamais repartir d'un compteur à zéro.
    out_key: Option<CallKey>,
    pub muted: bool,
    /// Chuchotement : les seules personnes à qui ma voix part.
    whisper: Option<HashSet<String>>,
    /// Ceux d'avant le dernier changement, tant que ce qui était en cours de capture peut encore sortir.
    held: Option<(HashSet<String>, Instant)>,
    /// Jusque-là, pas de copies des trames précédentes.
    scrub: Option<Instant>,
    pub peers: HashMap<String, PeerMedia>,
    /// Bots présents : rien ne leur est envoyé, même chiffré.
    pub bots: HashSet<String>,
    /// Chiffre mes ordres de spectateur aux bots (`BotMsg::Watch`).
    orders: Option<(CallKey, FrameCrypter)>,
    pub sink: Option<Sink>,
    /// Débit constant demandé : micro coupé, des trames vides partent à la place de la voix.
    constant: bool,
    /// Montrer un aperçu de mon partage à ceux qui ne le regardent pas.
    pub previews: bool,
    /// Vérifié à chaque trame : si une liaison directe repasse par un relais, plus aucun média n'y part.
    pub is_direct: fn(&Connection) -> bool,
    order: u64,
    asked: [Option<Instant>; 2],
}

impl Default for Hub {
    fn default() -> Self {
        Hub { out: None, out_key: None, muted: false, whisper: None, held: None, scrub: None, peers: HashMap::new(), bots: HashSet::new(), orders: None, sink: None, constant: false, previews: false, is_direct: direct, order: 0, asked: [None; 2] }
    }
}

impl Hub {
    /// Ma clé d'émission. Les trames suivantes partent aussitôt avec elle.
    pub fn set_key(&mut self, key: &CallKey) {
        if self.out_key.as_ref() != Some(key) {
            self.out = Some(FrameCrypter::new(key, 0));
            self.out_key = Some(key.clone());
        }
    }

    pub fn set_orders_key(&mut self, key: &CallKey) {
        if self.orders.as_ref().is_none_or(|(k, _)| k != key) {
            self.orders = Some((key.clone(), FrameCrypter::new(key, 0)));
        }
    }

    /// Clé d'une autre personne : les trames qui l'avaient devancée sont lues maintenant.
    pub fn add_key(&mut self, uid: &str, key: &CallKey) {
        let p = self.peers.entry(uid.into()).or_default();
        // Émetteur 0, récepteur 1 : un chiffreur refuse les trames portant son propre numéro.
        p.keys.push(FrameCrypter::new(key, 1));
        let extra = p.keys.len().saturating_sub(3);
        p.keys.drain(..extra);
        for (at, f) in std::mem::take(&mut p.early) {
            if at.elapsed() < Duration::from_secs(1) {
                self.receive(uid, &f);
            }
        }
    }

    /// Trame de l'interface → chiffrée → envoyée en direct à chaque participant.
    pub fn send(&mut self, frame: &[u8], rt: &tokio::runtime::Handle) {
        let Some(kind) = frame.first().copied() else { return };
        let empty;
        let mut frame = frame;
        if kind == MIC && self.muted {
            if !self.constant {
                return;
            }
            // Quoi que donne l'interface, aucun son ne sort d'un micro coupé.
            empty = blank(frame);
            frame = &empty;
        }
        match kind {
            LOCAL => self.report(frame),
            MIC | SCREEN_AUDIO | CONTROL => {
                for (uid, ct) in self.outgoing(frame) {
                    let Some(c) = self.peers.get(&uid).and_then(|p| p.live(self.is_direct)) else { continue };
                    if c.send_datagram(ct.clone()).is_err() {
                        // Trop grosse pour un datagramme sur ce chemin : un flux à elle seule.
                        let (c, ct) = (c.clone(), ct.clone());
                        rt.spawn(async move {
                            if let Ok(mut s) = c.open_uni().await {
                                let _ = s.write_all(&ct).await;
                            }
                        });
                    }
                }
            }
            CAMERA | SCREEN => self.send_image(kind, frame, rt),
            _ => {}
        }
    }

    /// Ce qui part, et à qui : le tri du chuchotement se fait ici, avant tout envoi. Les autres reçoivent au
    /// même rythme une trame muette de la même taille, jamais la voix, même chiffrée.
    fn outgoing(&mut self, frame: &[u8]) -> Vec<(String, Bytes)> {
        let Some(kind) = frame.first().copied() else { return Vec::new() };
        let now = Instant::now();
        let voice = kind == MIC;
        let only = if voice { self.audience(now) } else { None };
        let clean;
        let frame = if voice && self.scrub.is_some_and(|t| now < t) && !is_filler(frame) {
            clean = without_copies(frame);
            &clean[..]
        } else {
            frame
        };
        // À un bot : « je regarde », « je ne regarde plus », « image clé », avec leur propre clé. Jamais rien d'autre.
        if let Some(bot) = (kind == CONTROL).then(|| frame.get(HEAD + 1..HEAD + 33)).flatten().map(hex::encode).filter(|t| self.bots.contains(t)) {
            let order = frame.get(HEAD).is_some_and(|o| matches!(o & 0xf0, WATCH | UNWATCH | 0));
            let ct = self.orders.as_mut().filter(|_| order).and_then(|(_, c)| c.encrypt_frame(&frame[..HEAD + 33]).ok());
            return ct.map(|c| (bot, Bytes::from(c))).into_iter().collect();
        }
        let Some(ct) = self.seal(frame) else { return Vec::new() };
        let mut mute: Option<Bytes> = None;
        // Une trame de contrôle adressée à quelqu'un ne va qu'à cette personne.
        let to = (kind == CONTROL).then(|| frame.get(HEAD + 1..HEAD + 33)).flatten().map(hex::encode);
        let uids: Vec<String> = self.peers.iter().filter(|(uid, p)| !self.bots.contains(*uid) && to.as_ref().is_none_or(|t| t == *uid) && (kind != SCREEN_AUDIO || p.wants(SCREEN))).map(|(uid, _)| uid.clone()).collect();
        let mut out = Vec::with_capacity(uids.len());
        for uid in uids {
            if only.as_ref().is_none_or(|o| o.contains(&uid)) {
                out.push((uid, ct.clone()));
                continue;
            }
            if mute.is_none() {
                mute = self.seal(&blank(frame));
            }
            if let Some(m) = &mute {
                out.push((uid, m.clone()));
            }
        }
        out
    }

    /// Qui a le droit d'entendre ma voix maintenant ; rien : tout le monde.
    fn audience(&mut self, now: Instant) -> Option<HashSet<String>> {
        if self.held.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.held = None;
        }
        match (&self.whisper, &self.held) {
            (Some(w), Some((h, _))) => Some(w.intersection(h).cloned().collect()),
            (Some(w), None) => Some(w.clone()),
            (None, Some((h, _))) => Some(h.clone()),
            (None, None) => None,
        }
    }

    pub fn set_whisper(&mut self, to: Option<HashSet<String>>) {
        let now = Instant::now();
        let before = self.audience(now);
        self.whisper = to;
        self.held = before.map(|b| (b, now + HOLD));
        self.scrub = Some(now + SCRUB);
    }

    /// Fin de mon partage : « je regarde » ne vaut que pour lui, jamais pour le suivant.
    pub fn share_over(&mut self) {
        for p in self.peers.values_mut() {
            p.watching.at[SCREEN as usize - 1] = None;
            p.lanes[SCREEN as usize - 1].thumb = None;
        }
    }

    #[cfg(test)]
    pub fn sealed(&mut self, frame: &[u8]) -> Bytes {
        self.seal(frame).expect("clé")
    }

    fn seal(&mut self, frame: &[u8]) -> Option<Bytes> {
        self.out.as_mut()?.encrypt_frame(frame).ok().map(Bytes::from)
    }

    fn send_image(&mut self, kind: u8, frame: &[u8], rt: &tokio::runtime::Handle) {
        let key = frame.get(1).is_some_and(|f| f & 1 != 0);
        let i = kind as usize - 1;
        let is_direct = self.is_direct;
        let now = Instant::now();
        let mut to = Vec::new();
        let mut late = false;
        for (uid, p) in self.peers.iter_mut().filter(|(u, _)| !self.bots.contains(*u)) {
            let Some(c) = p.live(is_direct).cloned() else { continue };
            let wants = p.wants(kind);
            if let Some(path) = path_of(&c) {
                p.path = path;
            }
            let lane = &mut p.lanes[i];
            if !wants {
                lane.broken = true;
                if !(kind == SCREEN && self.previews && key && lane.thumb.is_none_or(|t| now - t > THUMB_EVERY)) {
                    continue;
                }
                lane.thumb = Some(now);
            }
            let old = lane.pending.lock().unwrap().front().is_some_and(|(_, t)| now - *t > p.path.stale);
            if p.path.stalled || old {
                // Retard ou coupure : tout ce qui attend est abandonné, on repartira d'une image clé.
                lane.drop_all();
                late |= wants;
                if p.path.stalled {
                    continue;
                }
            }
            if lane.broken && !key {
                late |= wants;
                continue;
            }
            if key && wants {
                lane.broken = false;
            }
            to.push((uid.clone(), c));
        }
        if !to.is_empty() {
            let Some(ct) = self.seal(frame) else { return };
            for (uid, c) in to {
                self.order += 1;
                let lane = &self.peers[&uid].lanes[i];
                lane.pending.lock().unwrap().push_back((self.order, now));
                rt.spawn(carry(c, ct.clone(), self.order, lane.pending.clone(), lane.cancel.clone()));
            }
        }
        // Une image sautée casse la suite pour ce spectateur : on demande une image clé à l'encodeur.
        if late && self.asked[i].is_none_or(|t| now - t > Duration::from_millis(400)) {
            self.asked[i] = Some(now);
            self.local(CONTROL, &[kind]);
        }
    }

    /// Message du cœur à l'interface : identité nulle.
    fn local(&self, kind: u8, payload: &[u8]) {
        let Some(s) = &self.sink else { return };
        let mut f = vec![0u8; 32 + HEAD];
        f[32] = kind;
        f.extend_from_slice(payload);
        s(f);
    }

    /// Ce que l'appel endure, d'après le dernier bilan : 0 rien, 1 il souffre, 2 on s'entend mal. Hors appel : 0.
    pub fn strain(&self) -> u8 {
        let live = self.peers.values().filter(|p| p.live(self.is_direct).is_some());
        live.map(|p| {
            let mine = p.feedback.filter(|(t, ..)| t.elapsed() < Duration::from_secs(3)).map_or(0, |f| f.1);
            let loss = mine.max(p.heard.verdict().0);
            let queue = p.path.queue.as_millis();
            if p.path.stalled || loss > 80 || queue > 250 { 2 } else { (loss > 25 || queue > 90) as u8 }
        })
        .max()
        .unwrap_or(0)
    }

    /// Débits accordés et mesures, demandés plusieurs fois par seconde par l'interface.
    ///
    /// Demande : [caméra u32][écran u32], débits souhaités en bit/s (0 : rien à envoyer).
    /// Réponse : [caméra u32][écran u32][voix u32][copies u8][spectateurs caméra u8][écran u8], puis par
    /// personne [identité 32][aller-retour ms u16][perte de ma voix ‰ u16][perte de la sienne ‰ u16]
    /// [bit0 liaison directe, bit1 coupée, bit2 regarde ma caméra, bit3 regarde mon écran, bit4 par un relais,
    /// bit5 par Tor].
    fn report(&mut self, frame: &[u8]) {
        let word = |i: usize| frame.get(HEAD + i * 4..HEAD + 4 + i * 4).map_or(0, |b| u32::from_be_bytes(b.try_into().expect("4")));
        let (camera, screen) = (word(0) as f64, word(1) as f64);
        self.constant = frame.get(HEAD + 8) == Some(&1);
        let mut rates = Vec::new();
        let mut viewers = [0u8; 2];
        let (mut need, mut n, mut tight) = (1, 0, CEIL);
        let mut list = Vec::new();
        for (uid, p) in self.peers.iter_mut() {
            let live = p.live(self.is_direct).cloned();
            if let Some(path) = live.as_ref().and_then(path_of) {
                p.path = path;
            }
            let (loss, copies) = p.feedback.filter(|(t, ..)| t.elapsed() < Duration::from_secs(8)).map_or((0, 2), |(_, l, c)| (l, c));
            if live.is_none() {
                // Plus de liaison convenue : les images en route ne doivent pas prendre un autre chemin.
                p.lanes.iter_mut().for_each(Lane::drop_all);
            } else {
                n += 1;
                let w = [p.wants(CAMERA), p.wants(SCREEN)];
                if !p.path.stalled {
                    need = need.max(copies);
                    tight = tight.min(p.path.rate);
                    if w[0] && camera > 0.0 || w[1] && screen > 0.0 {
                        rates.push(p.path.rate);
                    }
                }
                viewers[0] += w[0] as u8;
                viewers[1] += w[1] as u8;
            }
            if let Ok(id) = hex::decode(uid) {
                list.extend_from_slice(&id);
                list.extend_from_slice(&(p.path.rtt.as_millis().min(9999) as u16).to_be_bytes());
                list.extend_from_slice(&loss.to_be_bytes());
                list.extend_from_slice(&p.heard.verdict().0.to_be_bytes());
                // « Regarde » : elle l'a dit récemment, et sa liaison répond. Jamais supposé.
                let on = live.is_some() && !p.path.stalled;
                let sees = |k| (on && p.sees(k)) as u8;
                // Le chemin réel : un appel commencé par le relais a pu passer en direct.
                let relay = match &live {
                    Some(c) if p.open => relayed(c).then_some(p.relay.unwrap_or(false)),
                    _ => p.relay,
                };
                list.push(live.is_some() as u8 | (p.path.stalled as u8) << 1 | sees(CAMERA) << 2 | sees(SCREEN) << 3 | (relay.is_some() as u8) << 4 | (relay == Some(true)) as u8 * 32);
            }
        }
        let (voice, copies) = voice_plan(need, n, tight);
        // Un seul encodeur pour tous : on suit la liaison la plus faible, sauf si elle est très loin des
        // autres (cette personne-là recevra moins d'images, sans pénaliser tout le monde).
        rates.sort_by(f64::total_cmp);
        let mid = rates.get(rates.len() / 2).copied().unwrap_or(START);
        let rate = rates.first().copied().unwrap_or(START).max(mid * 0.4);
        let (camera, screen) = share((rate * 0.92 - voice_cost(voice, copies)).max(0.0), camera, screen);
        let mut out = Vec::with_capacity(16 + list.len());
        out.extend_from_slice(&(camera as u32).to_be_bytes());
        out.extend_from_slice(&(screen as u32).to_be_bytes());
        out.extend_from_slice(&voice.to_be_bytes());
        out.push(copies);
        out.extend_from_slice(&viewers);
        out.extend_from_slice(&list);
        self.local(LOCAL, &out);
    }

    pub fn receive(&mut self, uid: &str, data: &[u8]) {
        let Some(p) = self.peers.get_mut(uid) else { return };
        let Some((_, mut plain)) = p.keys.iter_mut().rev().find_map(|k| k.decrypt_frame(data).ok()) else {
            // Clé pas encore arrivée (quelqu'un vient d'entrer ou de sortir) : on garde un court instant.
            let known = data.first().is_none_or(|id| p.keys.iter().any(|k| k.key_id() == *id));
            if !known {
                p.early.retain(|(t, _)| t.elapsed() < Duration::from_secs(1));
                if p.early.len() < 200 && p.early.iter().map(|(_, d)| d.len()).sum::<usize>() + data.len() < 2 << 20 {
                    p.early.push((Instant::now(), Bytes::copy_from_slice(data)));
                }
            }
            return;
        };
        p.got = Some(Instant::now());
        let filler = is_filler(&plain);
        match plain.first() {
            Some(&MIC) => {
                if let Some(s) = plain.get(HEAD..HEAD + 2) {
                    p.heard.note(u16::from_be_bytes([s[0], s[1]]));
                }
                // Le remplissage compte aussi : sinon les mesures, donc la taille des paquets, changeraient
                // quelques secondes après un micro coupé.
                let muted = p.muted;
                self.tell_loss(uid);
                if muted || filler {
                    return;
                }
            }
            _ if filler => return,
            Some(&CONTROL) => {
                let (op, arg) = (plain.get(HEAD).copied().unwrap_or(0), plain.get(HEAD + 33..).unwrap_or_default());
                match (op & 0xf0, op & 15) {
                    // Image clé : la demande n'est envoyée qu'à moi. L'interface ne connaît que mon identité
                    // principale, elle prendrait une demande faite à une identité séparée pour celle d'un autre.
                    (0, _) => plain.truncate(HEAD + 1),
                    (WATCH | UNWATCH, k @ (CAMERA | SCREEN)) => {
                        p.watching.known = true;
                        p.watching.at[k as usize - 1] = (op & 0xf0 == WATCH).then(Instant::now);
                        return;
                    }
                    (LOSS, _) if arg.len() >= 3 => {
                        p.feedback = Some((Instant::now(), u16::from_be_bytes([arg[0], arg[1]]), arg[2].clamp(1, 4)));
                        return;
                    }
                    _ => return,
                }
            }
            // Réservé aux échanges avec l'interface : personne d'autre ne peut m'en envoyer.
            Some(&LOCAL) | None => return,
            _ => {}
        }
        if let (Some(s), Ok(mut f)) = (&self.sink, hex::decode(uid)) {
            f.extend_from_slice(&plain);
            s(f);
        }
    }

    /// Une fois par seconde, dit à la personne qui parle ce qui se perd de sa voix.
    fn tell_loss(&mut self, uid: &str) {
        let Some(p) = self.peers.get_mut(uid) else { return };
        if p.heard.told.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        let (Some(c), Ok(id)) = (p.live(self.is_direct).cloned(), hex::decode(uid)) else { return };
        p.heard.told = Some(Instant::now());
        let (loss, need) = p.heard.verdict();
        let mut f = vec![0u8; HEAD];
        f[0] = CONTROL;
        f.push(LOSS);
        f.extend_from_slice(&id);
        f.resize(HEAD + 33, 0);
        f.extend_from_slice(&loss.to_be_bytes());
        f.push(need);
        if let Some(ct) = self.seal(&f) {
            let _ = c.send_datagram(ct);
        }
    }

    pub fn close(&mut self) {
        for (_, p) in self.peers.drain() {
            if let Some(c) = p.conn {
                c.close(0u32.into(), b"");
            }
        }
        self.out = None;
        self.out_key = None;
        self.orders = None;
        self.muted = false;
        self.whisper = None;
        self.held = None;
        self.scrub = None;
    }
}

/// Porte une image sur son propre flux, jusqu'à l'accusé de réception ou l'abandon.
async fn carry(c: Connection, ct: Bytes, n: u64, pending: Arc<Mutex<VecDeque<(u64, Instant)>>>, cancel: Arc<Notify>) {
    let send = async {
        let mut s = tokio::select! {
            _ = cancel.notified() => return,
            r = c.open_uni() => match r { Ok(s) => s, Err(_) => return },
        };
        // Dans l'ordre : une image plus ancienne passe toujours devant.
        let _ = s.set_priority(-((n & 0x3fff_ffff) as i32));
        let ok = tokio::select! {
            _ = cancel.notified() => false,
            _ = tokio::time::sleep(Duration::from_secs(4)) => false,
            r = async {
                s.write_all(&ct).await.ok()?;
                s.finish().ok()?;
                s.stopped().await.ok()
            } => r.is_some(),
        };
        if !ok {
            let _ = s.reset(0u32.into());
        }
    };
    send.await;
    pending.lock().unwrap().retain(|(k, _)| *k != n);
}

/// Débit d'Opus et copies embarquées, selon les pertes, le nombre de personnes et la place disponible.
fn voice_plan(need: u8, peers: usize, rate: f64) -> (u32, u8) {
    let need = need.clamp(1, 4);
    let (mut bps, mut copies) = match (peers, need) {
        (..=4, 1) => (48_000, 1),
        (..=4, 2) => (40_000, 2),
        (..=4, k) => (28_000, k),
        (..=9, 1) => (40_000, 1),
        (..=9, k) => (28_000, k.min(3)),
        // Une copie par personne et par trame : à vingt, chaque kilobit compte vingt fois.
        (_, 1) => (32_000, 0),
        (_, _) => (24_000, 1),
    };
    // La voix ne prend pas plus de 70 % d'une liaison étroite.
    while voice_cost(bps, copies) > rate * 0.7 {
        if bps > 24_000 {
            bps = 24_000;
        } else if copies > 1 || (copies == 1 && need == 1) {
            copies -= 1;
        } else if bps > 16_000 {
            bps = 16_000;
        } else if copies > 0 {
            copies = 0;
        } else {
            break;
        }
    }
    (bps, copies)
}

/// Ce que la voix occupe vraiment : 50 paquets par seconde, ~110 octets d'en-têtes et de chiffrement chacun.
fn voice_cost(bps: u32, copies: u8) -> f64 {
    bps as f64 * (1 + copies) as f64 + 44_000.0
}

/// Répartit le débit d'image : le partage d'écran d'abord, la caméra garde de quoi rester lisible.
fn share(spare: f64, camera: f64, screen: f64) -> (f64, f64) {
    const MIN_CAMERA: f64 = 70_000.0;
    const MIN_SCREEN: f64 = 120_000.0;
    let ok = |v: f64, min: f64| if v < min { 0.0 } else { v };
    if camera <= 0.0 || screen <= 0.0 {
        return (ok(camera.min(spare), MIN_CAMERA), ok(screen.min(spare), MIN_SCREEN));
    }
    if spare < MIN_CAMERA + MIN_SCREEN + 60_000.0 {
        return (0.0, ok(screen.min(spare), MIN_SCREEN));
    }
    let s = screen.min((spare * 0.72).max(spare - camera));
    (camera.min(spare - s), s)
}

/// Places de réception d'une personne.
#[derive(Clone)]
struct Inbox {
    streams: Arc<Semaphore>,
    bytes: Arc<Semaphore>,
}

impl Default for Inbox {
    fn default() -> Self {
        Inbox { streams: Arc::new(Semaphore::new(INBOX_STREAMS)), bytes: Arc::new(Semaphore::new(INBOX_BYTES)) }
    }
}

impl Inbox {
    /// Lit une image entière ; rien si elle dépasse la place accordée à cette personne.
    async fn read(&self, s: &mut RecvStream) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut held = self.bytes.try_acquire_many(0).ok()?;
        while let Some(b) = s.read_chunk(IMAGE_MAX).await.ok()? {
            if out.len() + b.len() > IMAGE_MAX {
                return None;
            }
            held.merge(self.bytes.try_acquire_many(b.len() as u32).ok()?);
            out.extend_from_slice(&b);
        }
        Some(out)
    }
}

/// Aller-retour mesuré et contrôle de débit actif, pour les essais.
#[cfg(test)]
pub fn measured(c: &Connection) -> Option<(Duration, bool)> {
    let id = c.paths().iter().find(|p| p.is_selected()).map(|p| p.id())?;
    let pace = c.congestion_state(id)?.into_any().downcast::<Pace>().ok()?;
    let rtt = pace.flow.lock().unwrap().rtt;
    Some((rtt, pace.call()))
}

/// Branche une connexion sur le Hub et lit ce qui en arrive.
pub fn attach(hub: &Arc<Mutex<Hub>>, uid: &str, conn: Connection) {
    let inbox = {
        let mut h = hub.lock().unwrap();
        let is_direct = h.is_direct;
        let Some(p) = h.peers.get_mut(uid) else { return conn.close(0u32.into(), b"") };
        if let Some(old) = p.conn.replace(conn.clone()) {
            old.close(0u32.into(), b"");
        }
        p.since = Instant::now();
        p.direct = p.fits(&conn, is_direct);
        if let Some(path) = path_of(&conn) {
            p.path = path;
        }
        for l in &mut p.lanes {
            l.broken = true;
        }
        p.inbox.clone()
    };
    let (h, u, c) = (hub.clone(), uid.to_string(), conn.clone());
    tokio::spawn(async move {
        while let Ok(d) = c.read_datagram().await {
            h.lock().unwrap().receive(&u, &d);
        }
    });
    // Un appel n'ouvre jamais de flux à deux sens : ce n'est pas l'appli en face.
    let c = conn.clone();
    tokio::spawn(async move {
        if c.accept_bi().await.is_ok() {
            c.close(0u32.into(), b"");
        }
    });
    let (hub, uid) = (hub.clone(), uid.to_string());
    tokio::spawn(async move {
        // La place est prise AVANT d'accepter : au-delà du plafond, les flux attendent chez l'expéditeur.
        while let Ok(place) = inbox.streams.clone().acquire_owned().await {
            let Ok(mut s) = conn.accept_uni().await else { return };
            let (hub, uid, inbox) = (hub.clone(), uid.clone(), inbox.clone());
            tokio::spawn(async move {
                let _place = place;
                if let Ok(Some(b)) = tokio::time::timeout(IMAGE_LIFE, inbox.read(&mut s)).await {
                    hub.lock().unwrap().receive(&uid, &b);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::endpoint::{ConnectOptions, RelayMode, presets};
    use iroh::{Endpoint, EndpointAddr};

    const ALPN: &[u8] = b"essai";

    async fn endpoint() -> Endpoint {
        let b = Endpoint::builder(presets::Minimal).alpns(vec![ALPN.to_vec()]).relay_mode(RelayMode::Disabled).clear_address_lookup().clear_ip_transports().bind_addr((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        b.transport_config(transport()).bind().await.unwrap()
    }

    /// Deux connexions reliées en local : (celle de l'expéditeur, celle du destinataire).
    async fn link(a: &Endpoint, b: &Endpoint) -> (Connection, Connection) {
        let port = b.bound_sockets().iter().find(|s| s.is_ipv4()).unwrap().port();
        let to = EndpointAddr::new(b.id()).with_ip_addr(([127, 0, 0, 1], port).into());
        let accept = async { b.accept().await.unwrap().await.unwrap() };
        let dial = async { a.connect_with_opts(to, ALPN, ConnectOptions::new().with_transport_config(transport())).await.unwrap().await.unwrap() };
        tokio::join!(dial, accept)
    }

    /// Une personne qui ouvre des flux sans jamais les finir ne prend que sa part, même en se reconnectant.
    #[tokio::test(flavor = "multi_thread")]
    async fn one_person_cannot_hold_more_than_its_share() {
        let (a, b) = (endpoint().await, endpoint().await);
        let hub = Arc::new(Mutex::new(Hub::default()));
        hub.lock().unwrap().peers.insert("aa".into(), PeerMedia::default());
        let inbox = hub.lock().unwrap().peers["aa"].inbox.clone();
        let mut open = Vec::new();
        for _ in 0..2 {
            let (ca, cb) = link(&a, &b).await;
            attach(&hub, "aa", cb);
            for _ in 0..INBOX_STREAMS + 40 {
                let Ok(Ok(mut s)) = tokio::time::timeout(Duration::from_millis(50), ca.open_uni()).await else { break };
                let _ = tokio::time::timeout(Duration::from_millis(50), s.write_all(&[7; 200_000])).await;
                open.push(s);
            }
            assert!(open.len() <= 2 * INBOX_STREAMS, "{} flux ouverts", open.len());
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(inbox.bytes.available_permits() < INBOX_BYTES, "des octets sont bien retenus");
        // Rien n'arrive au bout : tout est rendu.
        tokio::time::sleep(IMAGE_LIFE + Duration::from_secs(1)).await;
        assert_eq!(inbox.bytes.available_permits(), INBOX_BYTES);

        let (ca, cb) = link(&a, &b).await;
        attach(&hub, "aa", cb);
        let (mut s, _r) = ca.open_bi().await.unwrap();
        s.write_all(b"x").await.unwrap();
        assert!(tokio::time::timeout(Duration::from_secs(2), ca.closed()).await.is_ok(), "aucun flux à deux sens");
    }

    /// Débit constant : parler, se taire et couper son micro donnent les mêmes paquets, vus de l'extérieur.
    /// Micro coupé, aucun son ne sort, même si l'interface en donne.
    #[tokio::test(flavor = "multi_thread")]
    async fn silence_looks_like_speech_from_outside() {
        let rt = tokio::runtime::Handle::current();
        let (a, b) = (endpoint().await, endpoint().await);
        let (ka, uid) = (CallKey::generate(1), "0b".repeat(32));
        let mut h = Hub { is_direct: |_| true, ..Default::default() };
        h.set_key(&ka);
        h.peers.insert(uid.clone(), PeerMedia::default());
        let hub = Arc::new(Mutex::new(h));
        let (ca, cb) = link(&a, &b).await;
        attach(&hub, &uid, ca);
        let mut reader = FrameCrypter::new(&ka, 1);
        let frame = |flags: u8, fill: u8| [&[MIC, 0][..], &[1; 8], &[0, 9, flags, 80, 1, 0, 120, 0, 120], &vec![fill; 240]].concat();
        let ask = |on: u8| [&[LOCAL, 0][..], &[0; 16], &[on]].concat();
        for constant in [true, false] {
            hub.lock().unwrap().muted = false;
            hub.lock().unwrap().send(&ask(constant as u8), &rt);
            let mut sizes = std::collections::HashSet::new();
            for (muted, f) in [(false, frame(0, 7)), (false, frame(FILLER, 0)), (true, frame(0, 7))] {
                hub.lock().unwrap().muted = muted;
                hub.lock().unwrap().send(&f, &rt);
                let got = tokio::time::timeout(Duration::from_millis(300), cb.read_datagram()).await;
                if muted && !constant {
                    assert!(got.is_err(), "sans débit constant, un micro coupé n'envoie rien");
                    continue;
                }
                let d = got.unwrap().unwrap();
                sizes.insert(d.len());
                let (_, plain) = reader.decrypt_frame(&d).unwrap();
                assert_eq!(is_filler(&plain), muted || f[HEAD + 2] == FILLER);
                assert!(!muted || plain[HEAD + 3..].iter().all(|b| *b == 0), "du son est sorti d'un micro coupé");
            }
            assert_eq!(sizes.len(), 1, "{sizes:?}");
        }
        // Chez l'autre, le remplissage n'arrive jamais jusqu'à l'interface.
        let mut h = Hub::default();
        h.add_key(&uid, &ka);
        let seen = Arc::new(Mutex::new(0));
        let s = seen.clone();
        h.sink = Some(Arc::new(move |_| *s.lock().unwrap() += 1));
        let mut out = FrameCrypter::new(&ka, 0);
        for f in [frame(FILLER, 0), frame(0, 7)] {
            h.receive(&uid, &out.encrypt_frame(&f).unwrap());
        }
        assert_eq!(*seen.lock().unwrap(), 1);
        // Mais il compte dans la mesure des pertes, comme la voix : 3 trames perdues d'affilée se voient.
        for i in (10u16..200).filter(|i| !(100..103).contains(i)) {
            let mut f = frame(FILLER, 0);
            f[HEAD..HEAD + 2].copy_from_slice(&i.to_be_bytes());
            h.receive(&uid, &out.encrypt_frame(&f).unwrap());
        }
        let (loss, need) = h.peers[&uid].heard.verdict();
        assert!(loss > 10 && need == 3, "{loss} {need}");
        assert_eq!(*seen.lock().unwrap(), 1);
        // Une demande d'image clé arrive sans destinataire : elle vaut aussi pour une identité séparée.
        let got = Arc::new(Mutex::new(Vec::new()));
        let g = got.clone();
        h.sink = Some(Arc::new(move |f| *g.lock().unwrap() = f));
        h.receive(&uid, &out.encrypt_frame(&[&[CONTROL, 0][..], &[0; 8], &[CAMERA], &[5; 32]].concat()).unwrap());
        assert_eq!(got.lock().unwrap()[32 + HEAD..], [CAMERA]);
    }

    /// Œil sur le partage : zéro spectateur, arrivée, message en double, départ, intrus, liaison coupée.
    #[tokio::test(flavor = "multi_thread")]
    async fn sharer_sees_who_is_really_watching() {
        let rt = tokio::runtime::Handle::current();
        let (a, b) = (endpoint().await, endpoint().await);
        let (ka, kb, kc) = (CallKey::generate(1), CallKey::generate(1), CallKey::generate(1));
        let (ua, ub, uc) = ("0a".repeat(32), "0b".repeat(32), "0c".repeat(32));
        let hubs = [(&ka, &kb, &ub), (&kb, &ka, &ua)].map(|(mine, theirs, uid)| {
            let mut h = Hub { is_direct: |_| true, ..Default::default() };
            h.set_key(mine);
            h.add_key(uid, theirs);
            Arc::new(Mutex::new(h))
        });
        let [ha, hb] = &hubs;
        let last = Arc::new(Mutex::new(Vec::new()));
        let l = last.clone();
        ha.lock().unwrap().sink = Some(Arc::new(move |f| *l.lock().unwrap() = f));
        // Même lecture que l'interface : drapeaux de la première personne, spectateurs de l'écran.
        let look = || {
            let mut f = vec![0u8; HEAD + 8];
            f[0] = LOCAL;
            ha.lock().unwrap().send(&f, &rt);
            let r = last.lock().unwrap().clone();
            r[32 + HEAD + 15 + 38] & 8 != 0
        };
        let say = |hub: &Arc<Mutex<Hub>>, op: u8, to: &str| {
            let mut f = vec![0u8; HEAD];
            f[0] = CONTROL;
            f.push(op | SCREEN);
            f.extend_from_slice(&hex::decode(to).unwrap());
            hub.lock().unwrap().send(&f, &rt);
        };
        let pause = || tokio::time::sleep(Duration::from_millis(150));

        let (ca, cb) = link(&a, &b).await;
        attach(ha, &ub, ca);
        attach(hb, &ua, cb.clone());
        pause().await;
        assert!(!look(), "dans l'appel sans regarder : pas spectateur");
        // Et rien de l'écran ne lui parvient, ni image ni son, avant son clic.
        let got = Arc::new(Mutex::new(Vec::new()));
        let g = got.clone();
        hb.lock().unwrap().sink = Some(Arc::new(move |f| g.lock().unwrap().push(f[32])));
        let screen = || {
            for kind in [SCREEN, SCREEN_AUDIO] {
                let mut f = vec![0u8; HEAD + 40];
                (f[0], f[1]) = (kind, 1);
                ha.lock().unwrap().send(&f, &rt);
            }
        };
        let seen = || std::mem::take(&mut *got.lock().unwrap()).into_iter().filter(|k| *k == SCREEN || *k == SCREEN_AUDIO).count();
        screen();
        pause().await;
        assert_eq!(seen(), 0, "aucune image avant « Regarder »");
        ha.lock().unwrap().previews = true;
        screen();
        screen();
        pause().await;
        assert_eq!(seen(), 1, "aperçu choisi : une seule image, sans le son");
        ha.lock().unwrap().previews = false;
        say(hb, WATCH, &ua);
        say(hb, WATCH, &ua);
        pause().await;
        assert!(look(), "arrivée");
        screen();
        pause().await;
        assert_eq!(seen(), 2, "image et son après le clic");
        ha.lock().unwrap().share_over();
        screen();
        pause().await;
        assert_eq!(seen(), 0, "un nouveau partage ne va pas à l'ancien spectateur");
        say(hb, WATCH, &ua);
        pause().await;
        assert_eq!(ha.lock().unwrap().peers.len(), 1);
        say(hb, UNWATCH, &ua);
        pause().await;
        assert!(!look(), "départ");

        // Quelqu'un qui n'est pas dans l'appel, ou qui n'a pas la clé de cette personne, ne compte pas.
        let mut stranger = FrameCrypter::new(&kc, 0);
        let f = [&[CONTROL, 0, 0, 0, 0, 0, 0, 0, 0, 0, WATCH | SCREEN][..], &hex::decode(&ua).unwrap()].concat();
        let ct = stranger.encrypt_frame(&f).unwrap();
        ha.lock().unwrap().receive(&uc, &ct);
        ha.lock().unwrap().receive(&ub, &ct);
        assert!(!look() && ha.lock().unwrap().peers.len() == 1, "intrus ignoré");

        say(hb, WATCH, &ua);
        pause().await;
        assert!(look(), "de retour");
        cb.close(0u32.into(), b"");
        pause().await;
        assert!(!look(), "liaison coupée");
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;

    /// Lien simulé : débit `cap`, 30 ms à vide, une file qui se remplit. L'encodeur suit le débit accordé, sans dépasser ce
    /// que l'image demande (`want`), avec une image clé de 150 ko au départ. Rend (débit à la fin, pire file après 5 s).
    fn run(cap: f64, want: impl Fn(f64) -> f64, secs: u64) -> (f64, Duration) {
        let t0 = Instant::now();
        let mut f = Flow::new(t0);
        let (mut queue, mut late, mut debt) = (0.0f64, Duration::ZERO, 150_000.0f64);
        let mut flight: std::collections::VecDeque<(Instant, Instant, u64)> = Default::default();
        for i in 0..secs * 100 {
            let now = t0 + Duration::from_millis(i * 10);
            let s = i as f64 / 100.0;
            debt += (f.rate * 0.9).min(want(s)) / 800.0;
            let out = debt.min(f.pacing() / 800.0);
            debt -= out;
            queue = (queue - cap / 800.0).max(0.0);
            if out >= 1.0 {
                queue += out;
                f.sent(now, out as u64);
                flight.push_back((now, now + Duration::from_secs_f64(0.03 + queue * 8.0 / cap), out as u64));
            }
            while flight.front().is_some_and(|x| x.1 <= now) {
                let (at, _, n) = flight.pop_front().unwrap();
                f.acked(now, at, n, now - at);
            }
            if s > 5.0 {
                late = late.max(Duration::from_secs_f64(queue * 8.0 / cap));
            }
        }
        (f.rate, late)
    }

    /// Un écran calme ne demande que 0,75 Mbit/s : le débit accordé ne dépassait jamais le double, et le partage restait
    /// en 900p. Il doit monter assez pour le 1080p (1,5 Mbit/s accordés à l'image, voir `STEPS` dans codecs.ts).
    #[test]
    fn a_calm_screen_does_not_freeze_the_rate() {
        for (cap, want) in [(20e6, 0.75e6), (6e6, 0.75e6), (4e6, 0.9e6)] {
            // L'image clé du départ, puis le calme.
            let (rate, late) = run(cap, |_| want, 40);
            eprintln!("lien de {:.0} Mbit/s, écran calme : {:.2} Mbit/s, pire file {} ms", cap / 1e6, rate / 1e6, late.as_millis());
            assert!(rate > 2.4e6, "{cap} : {rate}");
        }
    }

    /// Sur un lien faible, l'espoir ne doit pas faire traîner la voix.
    #[test]
    fn hope_never_floods_a_weak_link() {
        for cap in [0.6e6, 1.2e6, 1.8e6] {
            let (rate, late) = run(cap, |s| if s % 20.0 < 10.0 { 0.3e6 } else { 4e6 }, 80);
            eprintln!("lien de {:.1} Mbit/s : accordé {:.2}, pire file {} ms", cap / 1e6, rate / 1e6, late.as_millis());
            assert!(rate < cap * 1.4 && late < Duration::from_millis(900), "{cap} : {rate}, {late:?}");
        }
    }
}

#[cfg(test)]
mod whisper_tests {
    use super::*;

    /// Une trame de micro comme lib/call/frame.ts les écrit : `copies` trames précédentes, puis la neuve.
    fn voice(seq: u16, copies: &[&[u8]], data: &[u8]) -> Vec<u8> {
        let mut f = vec![0u8; HEAD];
        f[0] = MIC;
        f.extend_from_slice(&seq.to_be_bytes());
        f.extend_from_slice(&[0, 90, copies.len() as u8]);
        for d in copies.iter().chain([&data]) {
            f.extend_from_slice(&(d.len() as u16).to_be_bytes());
        }
        for d in copies.iter().chain([&data]) {
            f.extend_from_slice(d);
        }
        f.resize(f.len() + 7, 0);
        f
    }

    fn has(frame: &[u8], what: &[u8]) -> bool {
        frame.windows(what.len()).any(|w| w == what)
    }

    struct Room {
        hub: Hub,
        ears: HashMap<String, FrameCrypter>,
    }

    impl Room {
        fn new(names: &[&str]) -> Room {
            let key = CallKey::generate(0);
            let mut hub = Hub::default();
            hub.set_key(&key);
            for n in names {
                hub.peers.entry(n.to_string()).or_default();
            }
            Room { hub, ears: names.iter().map(|n| (n.to_string(), FrameCrypter::new(&key, 1))).collect() }
        }
        /// Ce que chacun recevrait, déchiffré.
        fn send(&mut self, frame: &[u8]) -> HashMap<String, Vec<u8>> {
            let out = self.hub.outgoing(frame);
            out.into_iter().map(|(u, ct)| { let p = self.ears.get_mut(&u).unwrap().decrypt_frame(&ct).unwrap().1; (u, p) }).collect()
        }
    }

    fn only(names: &[&str]) -> Option<HashSet<String>> {
        Some(names.iter().map(|n| n.to_string()).collect())
    }

    #[test]
    fn a_whisper_leaves_only_for_the_chosen() {
        let mut r = Room::new(&["bob", "carole", "david"]);
        let open = voice(1, &[], b"BONJOUR-TOUS");
        assert!(r.send(&open).values().all(|f| f == &open));
        r.hub.set_whisper(only(&["bob"]));
        std::thread::sleep(HOLD + Duration::from_millis(50));
        let secret = voice(2, &[b"BONJOUR-TOUS"], b"SECRET-POUR-BOB");
        let got = r.send(&secret);
        assert_eq!(got.len(), 3, "tout le monde reçoit une trame, au même rythme");
        assert!(has(&got["bob"], b"SECRET-POUR-BOB"));
        for other in ["carole", "david"] {
            let f = &got[other];
            assert_eq!(f.len(), got["bob"].len(), "même taille");
            assert!(is_filler(f) && !has(f, b"SECRET") && !has(f, b"BONJOUR"), "muette");
            assert_eq!(f[HEAD..HEAD + 2], secret[HEAD..HEAD + 2], "même numéro, pour les mesures");
            assert!(f[HEAD + 3..].iter().all(|b| *b == 0));
        }
        // On peut en ajouter : la personne ajoutée n'entend pas ce qui précède, même par les copies.
        r.hub.set_whisper(only(&["bob", "carole"]));
        let next = voice(3, &[b"SECRET-POUR-BOB"], b"POUR-LES-DEUX");
        let got = r.send(&next);
        assert!(got.values().all(|f| !has(f, b"SECRET-POUR-BOB")));
        assert!(has(&got["bob"], b"POUR-LES-DEUX") && is_filler(&got["carole"]) && is_filler(&got["david"]), "encore un instant");
        std::thread::sleep(HOLD + Duration::from_millis(50));
        let got = r.send(&voice(4, &[b"POUR-LES-DEUX"], b"SUITE"));
        assert!(has(&got["carole"], b"SUITE") && !has(&got["carole"], b"POUR-LES-DEUX") && is_filler(&got["david"]));
    }

    #[test]
    fn stopping_never_replays_the_whisper_to_the_others() {
        let mut r = Room::new(&["bob", "carole"]);
        r.hub.set_whisper(only(&["bob"]));
        std::thread::sleep(HOLD + Duration::from_millis(50));
        r.send(&voice(1, &[], b"SECRET"));
        r.hub.set_whisper(None);
        // Ce qui était encore dans la capture au moment du clic reste privé.
        let tail = r.send(&voice(2, &[b"SECRET"], b"FIN-DE-PHRASE"));
        assert!(has(&tail["bob"], b"FIN-DE-PHRASE") && is_filler(&tail["carole"]));
        std::thread::sleep(HOLD + Duration::from_millis(50));
        let got = r.send(&voice(3, &[b"SECRET", b"FIN-DE-PHRASE"], b"A-TOUS"));
        assert!(got.values().all(|f| has(f, b"A-TOUS") && !has(f, b"SECRET") && !has(f, b"FIN-DE-PHRASE")));
        std::thread::sleep(SCRUB - HOLD);
        let usual = voice(4, &[b"A-TOUS"], b"NORMAL");
        assert!(r.send(&usual).values().all(|f| f == &usual), "les copies reviennent");
    }

    #[test]
    fn a_whisper_to_someone_gone_reaches_nobody() {
        let mut r = Room::new(&["bob", "carole"]);
        r.hub.set_whisper(only(&["bob"]));
        r.hub.peers.remove("bob");
        let got = r.send(&voice(1, &[], b"SECRET"));
        assert!(got.len() == 1 && is_filler(&got["carole"]) && !has(&got["carole"], b"SECRET"));
        // Une personne qui arrive pendant un chuchotement n'est pas dans la liste.
        r.hub.peers.entry("david".into()).or_default();
        r.ears.insert("david".into(), FrameCrypter::new(r.hub.out_key.as_ref().unwrap(), 1));
        assert!(is_filler(&r.send(&voice(2, &[], b"SECRET"))["david"]));
    }

    #[test]
    fn broken_frames_are_silenced_rather_than_sent_whole() {
        let good = voice(9, &[b"AVANT", b"ENCORE"], b"NEUF");
        let stripped = without_copies(&good);
        assert!(stripped.len() == good.len() && has(&stripped, b"NEUF") && !has(&stripped, b"AVANT") && !has(&stripped, b"ENCORE"));
        for i in 0..good.len() {
            let cut = without_copies(&good[..i]);
            assert!(cut.len() == i && !has(&cut, b"AVANT"), "coupé à {i}");
        }
        let mut lie = good.clone();
        lie[HEAD + 4] = 255;
        assert!(is_filler(&without_copies(&lie)) && !has(&without_copies(&lie), b"AVANT"));
    }
}
