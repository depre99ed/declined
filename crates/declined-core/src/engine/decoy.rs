//! Faux messages et retard des vrais : quelqu'un qui observe la connexion ne sait plus quand une
//! conversation a lieu. Un faux coûte un aller-retour réseau, rien sur le disque, aucune clé de session.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use declined_proto::encode;
use declined_proto::wire::*;
use rand::Rng;
use tokio::sync::Notify;

use super::Engine;
use crate::model::*;

/// Intervalle moyen des faux messages, par cran, en secondes. Le cran 5 est exact, pas au hasard.
const EVERY: [f64; 5] = [300.0, 60.0, 15.0, 6.0, 2.0];
/// Tailles qu'ont les vrais messages : court en privé (jusqu'à 1 Kio), long en privé, court dans un serveur
/// ou un groupe (la signature post-quantique le fait passer au palier de 16 Kio).
const SHORT: usize = declined_crypto::session::SHORT_MESSAGE_LEN;
pub const SIZES: [usize; 3] = [SHORT, SHORT + (3 << 10), SHORT + (15 << 10)];

fn decoy_size() -> usize {
    match rand::rng().random_range(0..6) {
        0..=2 => SIZES[0],
        3 => SIZES[1],
        _ => SIZES[2],
    }
}
const MAX_DELAY_MS: u64 = 2_000;

#[derive(Default)]
pub(crate) struct Pace {
    /// Vrais messages qui attendent le prochain créneau du cran 5.
    waiting: AtomicU32,
    slot: Notify,
    /// Vrais envois réellement partis.
    sent: AtomicU32,
}

impl Pace {
    pub(crate) fn real(&self) {
        self.sent.fetch_add(1, Ordering::Relaxed);
    }
}

impl Engine {
    pub(crate) async fn decoy_loop(self: Arc<Self>) {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        for n in 0u64.. {
            tick.tick().await;
            if self.resting() {
                self.pause(Duration::from_secs(1), Duration::from_secs(3600)).await;
                continue;
            }
            let (on, level) = {
                let st = self.st.lock().await;
                (st.settings.decoy_enabled, st.settings.decoy_level.clamp(1, 5))
            };
            if !on {
                continue;
            }
            let go = match level {
                5 => n % 2 == 0,
                // Arrivées au hasard sans mémoire : aucun rythme à reconnaître.
                l => rand::rng().random_bool(1.0 - (-1.0 / EVERY[l as usize - 1]).exp()),
            };
            if !go {
                continue;
            }
            if level == 5 && self.pace.waiting.load(Ordering::Relaxed) > 0 {
                // Un vrai prend la place du faux, une personne par créneau. S'il ne part pas (absente, relais
                // éteint), le faux part quand même : aucun trou dans le rythme.
                let before = self.pace.sent.load(Ordering::Relaxed);
                self.pace.slot.notify_one();
                tokio::time::sleep(Duration::from_millis(250)).await;
                if self.pace.sent.load(Ordering::Relaxed) != before {
                    continue;
                }
            }
            let me = self.clone();
            self.spawn(async move { me.send_decoy(level).await });
        }
    }

    /// Vers une personne en ligne au hasard, sinon vers ma propre boîte aux lettres.
    async fn send_decoy(&self, level: u8) {
        let (node, mine, community) = {
            let st = self.st.lock().await;
            let online: Vec<_> = st.contacts.values().filter(|c| c.online && !c.transient && c.rec.rel != Relationship::Blocked).flat_map(|c| c.up.iter().copied()).filter(|n| !st.napping(n)).collect();
            let pick = (!online.is_empty()).then(|| online[rand::rng().random_range(0..online.len())]);
            (pick, st.my_mailbox(), !st.has_own_mailbox())
        };
        let mut junk = vec![0u8; decoy_size()];
        rand::fill(&mut junk[..]);
        if let Some(n) = node {
            if let Ok(f) = encode(&PeerRequest::Noise(junk)) {
                let _ = self.net().request(n, &f).await;
            }
        } else if let Some(mb) = mine {
            // Le relais de la communauté est petit et partagé : pas plus d'un faux message toutes les dix secondes.
            if community && !rand::rng().random_bool((EVERY[level as usize - 1] / 10.0).min(1.0)) {
                return;
            }
            let _ = self.deposit_filler(&mb, junk).await;
        }
    }

    /// Mode fantôme : court retard avant un vrai message, une fois pour toute une rafale.
    pub(crate) async fn wait_turn(&self, uid: &str) {
        let level = {
            let st = self.st.lock().await;
            let s = &st.settings;
            let q = st.outbox.get(uid);
            let post = q.is_some_and(|q| q.iter().any(|i| i.durable && i.deposited.is_none()));
            if !s.delay_messages || !post || q.is_some_and(|q| q.iter().any(|i| i.urgent)) {
                return;
            }
            if s.decoy_enabled { s.decoy_level } else { 0 }
        };
        if level == 5 {
            self.pace.waiting.fetch_add(1, Ordering::Relaxed);
            let _ = tokio::time::timeout(Duration::from_millis(MAX_DELAY_MS + 500), self.pace.slot.notified()).await;
            self.pace.waiting.fetch_sub(1, Ordering::Relaxed);
        } else {
            let ms = rand::rng().random_range(0..MAX_DELAY_MS);
            tokio::time::sleep(Duration::from_millis(ms)).await;
        }
    }
}

/// Taille arrondie (Padmé) : 12 % de plus au maximum, et des millions de tailles deviennent quelques
/// dizaines.
pub fn padme(len: u64) -> u64 {
    if len < 2 {
        return len;
    }
    let e = 63 - len.leading_zeros() as u64;
    let s = 64 - e.leading_zeros() as u64;
    let mask = (1u64 << (e - s.min(e))) - 1;
    len.saturating_add(mask) & !mask
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un faux message et un « ok » chiffré ont la même taille au bit près, réponse comprise.
    #[test]
    fn a_decoy_looks_like_a_message() {
        use declined_proto::encode;
        let (junk, real) = (vec![1u8; SHORT], vec![2u8; SHORT]);
        assert_eq!(encode(&PeerRequest::Noise(junk)).unwrap().len(), encode(&PeerRequest::Pairwise(real)).unwrap().len());
    }

    #[test]
    fn file_sizes_collapse_into_a_few() {
        let mut seen = std::collections::BTreeSet::new();
        for len in (1_000_000..2_000_000u64).step_by(997) {
            let p = padme(len);
            assert!(p >= len && p as f64 <= len as f64 * 1.12, "{len} → {p}");
            seen.insert(p);
        }
        assert!(seen.len() <= 36, "{} tailles", seen.len());
        assert_eq!((padme(0), padme(1), padme(9)), (0, 1, 10));
    }
}
