//! Ce qu'un téléphone demande au cœur, et pas un PC.
//!
//! **Le voile.** Sur PC, le verrouillage automatique ferme le coffre. Sur un téléphone, il couperait la réception
//! dix minutes après chaque usage. Le voile verrouille donc l'écran de l'appli seulement : l'interface n'obtient plus
//! rien avant le mot de passe ou l'empreinte, mais les clés restent en mémoire et les messages arrivent. Un mauvais
//! mot de passe, le mode fantôme et « ne pas rester joignable » ferment vraiment le coffre.
//!
//! **Le repos.** Écran éteint : pas de faux trafic, recherches et relèves espacées.

use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::app::App;
use crate::engine::state::Res;
use crate::model::*;

/// L'empreinte ne remplace le mot de passe que trois jours, et jamais après un redémarrage : on peut forcer un doigt, et
/// un mot de passe jamais tapé s'oublie.
const FINGER_FOR: u64 = 72 * 3600 * 1000;

/// `saved` : « numéro d'allumage, millisecondes depuis cet allumage » au dernier mot de passe tapé. Tout doute répond non.
pub fn password_is_recent(saved: &str, boot: u64, now: u64) -> bool {
    let read = || {
        let (b, t) = saved.split_once(' ')?;
        Some(b.parse::<u64>().ok()? == boot && now.checked_sub(t.parse().ok()?)? < FINGER_FOR)
    };
    read().unwrap_or(false)
}

impl App {
    pub fn is_veiled(&self) -> bool {
        self.veiled.load(Ordering::SeqCst)
    }

    /// Ce que l'interface voit : voilée, l'appli est verrouillée.
    pub(crate) fn shown_phase(&self) -> AppPhase {
        if self.is_veiled() { AppPhase::Locked } else { self.phase() }
    }

    /// Le coffre lui-même.
    pub fn phase_now(&self) -> AppPhase {
        self.phase()
    }

    pub fn is_ghost(&self) -> bool {
        self.prefs.lock().unwrap()["ghost"].as_bool().unwrap_or(false)
    }

    /// Inactivité avant de verrouiller l'écran de l'appli.
    pub fn auto_lock_after(&self) -> Option<Duration> {
        let m = self.prefs.lock().unwrap()["autoLockMinutes"].as_u64().unwrap_or(0);
        (m > 0 && self.phase() == AppPhase::Unlocked).then(|| Duration::from_secs(m * 60))
    }

    /// Verrouillage après inactivité : le voile si l'appli reste joignable, sinon le coffre se ferme.
    pub async fn soft_lock(&self) -> Res<()> {
        if self.veil() { Ok(()) } else { self.lock().await }
    }

    /// `false` : l'appli ne reste pas joignable, il faut fermer le coffre.
    pub fn veil(&self) -> bool {
        if !self.stays_in_background() {
            return false;
        }
        if !self.veiled.swap(true, Ordering::SeqCst) {
            for e in self.engines() {
                e.staged.lock().unwrap().clear();
            }
            self.emit_phase();
        }
        true
    }

    pub(crate) fn unveil(&self) {
        if self.veiled.swap(false, Ordering::SeqCst) {
            self.emit_phase();
        }
    }

    /// `true` : bon mot de passe, l'écran s'ouvre. Rien n'est dit d'autre : l'appelant ferme alors le coffre.
    pub(crate) async fn lift_veil(&self, password: &str) -> Res<bool> {
        let s = self.stretch(password.to_string()).await?;
        let ok = self.try_open(&s).is_ok();
        if ok {
            self.unveil();
        }
        Ok(ok)
    }

    // ------------------------------------------------------------ repos

    pub fn set_resting(&self, on: bool) {
        for e in self.engines() {
            e.set_resting(on);
        }
    }

    /// La connexion est-elle comptée (données mobiles) ? Dit par le téléphone. Quand elle ne l'est plus, les vidéos
    /// d'amis laissées de côté arrivent.
    pub async fn set_metered(&self, on: bool) {
        if crate::engine::files::METERED.swap(on, std::sync::atomic::Ordering::Relaxed) && !on {
            for e in self.engines() {
                e.st.lock().await.want_auto_files();
            }
        }
    }

    /// Autre réseau (Wi-Fi, mobile, avion) : les liaisons se refont tout de suite, sans attendre leur mort.
    pub async fn network_changed(&self) {
        for e in self.engines() {
            e.net().endpoint().network_change().await;
            e.rouse();
        }
    }

    /// Android vient de laisser l'appli travailler un instant : relever maintenant.
    pub async fn wake_up(&self) {
        for e in self.engines() {
            e.rouse();
        }
    }

    /// Une notification a-t-elle le droit de faire vibrer ? Jamais pour un message reçu en mode fantôme : ça
    /// trahirait. Ni en « Ne pas déranger ».
    pub async fn may_vibrate(&self, message: bool) -> bool {
        let Ok(e) = self.engine() else { return false };
        let st = e.st.lock().await;
        st.settings.vibrations && !(message && st.settings.ghost_mode) && !matches!(st.status, crate::model::Status::Dnd)
    }

    // ------------------------------------------------------------ appels, depuis une notification

    /// Nom à afficher quand quelqu'un appelle. Vide si les notifications sont discrètes.
    pub async fn caller_name(&self, uid: &str) -> String {
        for e in self.engines() {
            let st = e.st.lock().await;
            if st.settings.discreet_notifications {
                return String::new();
            }
            if st.contacts.contains_key(uid) {
                return st.name_of(uid);
            }
        }
        String::new()
    }

    /// Des événements se sont perdus : suis-je en appel, et qui sonne (conversation, personne) ?
    pub async fn calls_now(&self) -> (bool, Vec<(String, String)>) {
        let (mut on, mut rings) = (false, Vec::new());
        for e in self.engines() {
            let st = e.st.lock().await;
            on |= st.voice.mine.is_some();
            rings.extend(st.voice.ringing.iter().map(|(dm, uid)| (dm.clone(), uid.clone())));
        }
        (on, rings)
    }

    /// Quelqu'un attend-il encore une réponse dans cette conversation ?
    pub async fn still_ringing(&self, dm: &str) -> bool {
        for e in self.engines() {
            if e.st.lock().await.voice.ringing.contains_key(dm) {
                return true;
            }
        }
        false
    }

    /// Refuser ne montre rien : possible sans déverrouiller.
    pub async fn decline_from_shell(&self, dm: &str) {
        for e in self.engines() {
            let mut st = e.st.lock().await;
            if st.voice.ringing.contains_key(dm) {
                let _ = st.voice_decline(dm);
            }
        }
    }

    pub async fn hang_up_from_shell(&self) {
        for e in self.engines() {
            e.st.lock().await.voice_leave();
        }
    }
}
