//! Le repos d'un téléphone : un seul fil, celui de son relais.
//!
//! Une liaison ouverte bat toutes les 5 secondes, et chaque battement réveille la radio du téléphone. Écran éteint
//! depuis quelques minutes, le téléphone demande donc à chacun la permission de raccrocher (`ASK`), et ne garde que
//! son relais. L'autre continue de le voir en ligne, et le rappelle par ce relais pour un message ou un appel.
//!
//! - L'autre décide : s'il ne peut pas me rappeler (pas de relais commun à sa portée), ou s'il ne connaît pas cette
//!   demande (versions d'avant la 1.1.2, qui la prennent pour du faux trafic), la liaison reste ouverte.
//! - Un repos a une fin : sans nouvelles, l'autre me croit hors ligne au bout de `THEIRS`. Je me montre avant (`MINE`).
//! - L'heure est celle du système : l'horloge des minuteries s'arrête quand le téléphone dort.

use super::devices::{device_addr, uid_of};
use super::*;
use rand::Rng;

/// Contenu d'un `Noise`. Au hasard, il n'aurait jamais cette valeur.
pub(crate) const ASK: &[u8] = b"declined/repos/1";
/// Je me remontre au plus tard après.
const MINE: i64 = 28 * 60_000;
/// Sans nouvelles, la personne est hors ligne.
const THEIRS: i64 = 45 * 60_000;
/// Rappelé sans réponse : pas de nouveau repos avant.
const TRUST_AGAIN: i64 = 6 * 3_600_000;
/// Écran éteint depuis au moins ce temps, plus un peu de hasard : l'heure exacte où je pose mon téléphone ne regarde personne.
const AFTER: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 90 });
const JITTER_MS: u64 = if cfg!(test) { 1 } else { 90_000 };
const QUIET: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 12 });
const STEP: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });

#[derive(Debug, Clone, Copy)]
pub struct Nap {
    /// C'est moi qui ai raccroché.
    mine: bool,
    /// À partir de là, on se rappelle.
    seek: i64,
    /// Après, la personne est vraiment absente.
    until: i64,
}

impl State {
    /// Liaison fermée exprès, et toujours valable.
    pub fn napping(&self, node: &NodeId) -> bool {
        self.naps.get(node).is_some_and(|n| now_ms() < n.until)
    }

    /// Il est temps de rappeler cet appareil.
    pub(super) fn nap_due(&self, key: &str) -> bool {
        self.dest(key).and_then(|d| self.naps.get(&d.node)).is_some_and(|n| now_ms() >= n.seek)
    }

    /// Rappeler cet appareil au prochain tour, sans attendre la fin de son repos.
    pub(super) fn call_back(&mut self, node: &NodeId) {
        if let Some(n) = self.naps.get_mut(node) {
            n.seek = now_ms();
        }
    }

    /// J'appelle cette personne et elle n'a pas encore répondu.
    pub(super) fn calling(&self, uid: &str) -> bool {
        let uid = uid_of(uid);
        self.voice.mine.as_ref().is_some_and(|m| m.caller && now_ms() - m.me.joined_at < 60_000 && !m.ever.contains(uid) && !m.declined.contains(uid) && self.recipients(&m.chan).iter().any(|u| u == uid))
    }

    /// Un appareil demande à raccrocher. `Later` : d'accord, je le rappellerai. `Ack` : non.
    pub(super) fn accept_nap(&mut self, node: NodeId, tor: bool) -> PeerReply {
        let Some(uid) = self.by_node.get(&node).cloned() else { return PeerReply::Ack };
        let key = device_addr(&uid, &node);
        let reachable = self.dest(&key).is_some_and(|d| d.relays.iter().filter_map(|r| RelayDesc::parse(r)).any(|r| r.address(tor).is_some()));
        let busy = self.voice.mine.as_ref().is_some_and(|m| uid == self.me || self.recipients(&m.chan).contains(&uid));
        let waiting = [&uid, &key].iter().any(|k| self.outbox.get(*k).is_some_and(|q| q.iter().any(|i| i.durable && i.deposited.is_none())));
        if !reachable || busy || waiting || self.light_sleepers.get(&node).is_some_and(|t| now_ms() - t < TRUST_AGAIN) {
            return PeerReply::Ack;
        }
        let until = now_ms() + THEIRS;
        self.naps.insert(node, Nap { mine: false, seek: until, until });
        PeerReply::Later
    }

    /// Rappelé, il n'a pas répondu : il est absent, et je ne le laisserai plus raccrocher.
    pub(super) fn nap_failed(&mut self, uid: &str, node: &NodeId) {
        if self.naps.remove(node).is_none() {
            return;
        }
        self.light_sleepers.insert(*node, now_ms());
        self.online_nodes.remove(node);
        let uid = uid_of(uid).to_string();
        // Ça sonnera s'il revient pendant l'appel.
        let key = self.queue_key(&uid, node);
        if let Some(m) = &mut self.voice.mine {
            m.rung.retain(|k| *k != key);
        }
        self.on_disconnected(&uid, node);
    }
}

impl Engine {
    pub(super) async fn nap_loop(self: Arc<Self>) {
        // Ont refusé : inutile de redemander sans arrêt.
        let mut refused: HashMap<NodeId, Instant> = HashMap::new();
        loop {
            self.rested.notified().await;
            let start = Instant::now() + AFTER + Duration::from_millis(rand::rng().random_range(0..JITTER_MS));
            let mut lost: Option<Instant> = None;
            let mut probing = true;
            while self.resting() {
                tokio::time::sleep(STEP).await;
                if Instant::now() < start || !self.resting() {
                    continue;
                }
                let net = self.net();
                if !net.relay_connected() {
                    // Mon relais ne répond plus : personne ne peut me rappeler, c'est à moi de le faire.
                    if lost.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(30) {
                        self.end_my_naps().await;
                    }
                    continue;
                }
                lost = None;
                self.rest_from_mailbox().await;
                // En appel, l'adresse publique sert à passer en direct.
                let call = self.st.lock().await.voice.mine.is_some();
                if probing != call {
                    probing = call;
                    self.probe(probing).await;
                }
                refused.retain(|_, t| t.elapsed() < Duration::from_secs(1800));
                let ready: Vec<NodeId> = {
                    let st = self.st.lock().await;
                    if st.voice.mine.is_some() || !st.voice.ringing.is_empty() || !self.downloading.lock().unwrap().is_empty() {
                        continue;
                    }
                    let busy = |n: &NodeId| {
                        let Some(uid) = st.by_node.get(n) else { return true };
                        [uid.clone(), device_addr(uid, n)].iter().any(|k| st.outbox.get(k).is_some_and(|q| q.iter().any(|i| i.deposited.is_none())))
                    };
                    net.quiet_nodes(QUIET).into_iter().filter(|n| !refused.contains_key(n) && !busy(n)).collect()
                };
                for node in ready {
                    if !self.resting() {
                        break;
                    }
                    if !self.nap(&net, node).await {
                        refused.insert(node, Instant::now());
                    }
                }
                net.drop_foreign_relays().await;
            }
            if !probing {
                self.probe(true).await;
            }
        }
    }

    /// Raccroche avec cet appareil, s'il est d'accord.
    pub(super) async fn nap(&self, net: &Net, node: NodeId) -> bool {
        let Ok(ask) = encode(&PeerRequest::Noise(ASK.to_vec())) else { return false };
        let Ok(r) = net.request(node, &ask).await else { return false };
        if !matches!(decode(&r), Ok(PeerReply::Later)) {
            return false;
        }
        {
            let mut st = self.st.lock().await;
            let now = now_ms();
            // L'appli est revenue devant, ou un appel commence, pendant qu'on attendait sa réponse. L'autre me croit
            // déjà au repos : on refait la liaison tout de suite, au lieu de la fermer pour une demi-heure.
            if !self.resting() || st.voice.mine.is_some() || !st.voice.ringing.is_empty() {
                let grace = if self.tor() { 40_000 } else { 15_000 };
                st.naps.insert(node, Nap { mine: true, seek: now, until: now + grace });
                drop(st);
                net.hang_up(&node);
                self.look.notify_one();
                return true;
            }
            st.naps.insert(node, Nap { mine: true, seek: now + MINE, until: now + MINE + 60_000 });
            // Je ne saurai pas quand elle quitte un salon vocal : elle me le redira au retour si elle y est encore.
            if let Some(uid) = st.by_node.get(&node).cloned() {
                if uid == st.me { st.own_voice_gone(&node) } else { st.voice_device_gone(&uid, &node) }
            }
        }
        net.hang_up(&node);
        true
    }

    /// L'appli revient devant (ou mon relais est tombé) : je rappelle tout le monde.
    pub(super) async fn end_my_naps(&self) {
        let now = now_ms();
        let grace = if self.tor() { 40_000 } else { 15_000 };
        let mut any = false;
        for n in self.st.lock().await.naps.values_mut().filter(|n| n.mine && n.seek > now) {
            (n.seek, n.until, any) = (now, now + grace, true);
        }
        if any {
            self.look.notify_one();
        }
    }

    async fn probe(&self, on: bool) {
        let relays: Vec<_> = self.st.lock().await.relays.iter().filter_map(|r| RelayDesc::parse(&r.desc)).collect();
        self.net().probe(&relays, on).await;
    }

    /// Entre deux relèves, la liaison avec ma boîte aux lettres battrait elle aussi toutes les 5 secondes.
    async fn rest_from_mailbox(&self) {
        if let Ok(mut o) = self.owner.try_lock() {
            *o = None;
        }
        if self.depositing.lock().unwrap().is_empty() {
            self.depositors.rest().await;
        }
    }
}
