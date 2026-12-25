//! Relais de la communauté : une petite boîte aux lettres pour qui n'est l'ami de personne.
//!
//! L'appli ne connaît que son adresse `.onion`, fixée à la compilation (`DECLINED_COMMUNITY_RELAY`) ; sans elle, la
//! fonction n'existe pas. La boîte se demande sans code, contre un calcul d'une à deux secondes, en arrière-plan.
//! Un relais à soi, ou prêté par un ami, la remplace toujours. Une identité séparée ne s'en sert jamais : elle
//! partagerait la boîte, donc le nom, du compte principal.

use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_proto::mailbox::ErrorCode;
use declined_relay::client::{ClientError, MailboxClient, Paired};
use declined_relay::common::{relay_token_to_auth_string, MailboxAddr, PublicRelay, PUBLIC_ENTRY};
use serde::Serialize;

use super::state::*;
use crate::model::CoreEvent;
use super::Engine;
use crate::net::{Net, NetOptions, RelayDesc};

/// Nom réservé : c'est lui qui distingue cette boîte de celle qu'on aurait chez soi sur le même relais.
pub const LABEL: &str = "Relais de la communauté";

/// Le relais de la communauté de cette version, s'il y en a un.
pub fn relay(_dir: &std::path::Path) -> Option<PublicRelay> {
    #[cfg(test)]
    return tests::LINES.lock().unwrap().iter().find(|(d, _)| _dir.starts_with(d)).map(|(_, r)| r.clone());
    #[cfg(not(test))]
    {
        // Versions de développement : aussi au lancement, pour essayer avec un relais local.
        #[cfg(debug_assertions)]
        if let Some(r) = std::env::var("DECLINED_COMMUNITY_RELAY").ok().and_then(|s| s.parse().ok()) {
            return Some(r);
        }
        option_env!("DECLINED_COMMUNITY_RELAY").filter(|s| !s.is_empty())?.parse().ok()
    }
}

/// Où en est ma demande.
#[derive(Default)]
pub struct Ask {
    busy: bool,
    error: Option<&'static str>,
    tries: u32,
    next: Option<Instant>,
}

/// Pour l'interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityView {
    pub available: bool,
    /// off, tor (il faut l'activer), asking, ready, replaced (j'ai une autre boîte) ou error.
    pub state: &'static str,
    pub error: Option<&'static str>,
}

impl RelayRec {
    pub fn is_community(&self) -> bool {
        self.label == LABEL
    }
}

impl State {
    /// Une boîte à moi, ou prêtée : elle passe avant celle de la communauté.
    pub fn has_own_mailbox(&self) -> bool {
        self.relays.iter().any(|r| r.mailbox.is_some() && !r.is_community())
    }
}

fn why(e: &ClientError) -> &'static str {
    match e {
        ClientError::Refused(ErrorCode::QuotaExceeded) => "Le relais de la communauté est complet pour le moment.",
        ClientError::Refused(ErrorCode::Unavailable) => CLOSED,
        ClientError::Refused(ErrorCode::RateLimited { .. }) | ClientError::TooHard => "Le relais de la communauté est très demandé en ce moment.",
        ClientError::Refused(_) => "Le relais de la communauté a refusé la demande.",
        _ => SILENT,
    }
}

const CLOSED: &str = "Le relais de la communauté est fermé en ce moment.";
const SILENT: &str = "Le relais de la communauté ne répond pas à travers Tor.";

impl Engine {
    pub async fn community_view(&self) -> CommunityView {
        let available = relay(&self.dir).is_some();
        let (want, own, have) = {
            let st = self.st.lock().await;
            (st.settings.community_relay, st.has_own_mailbox(), st.relays.iter().any(|r| r.is_community() && r.mailbox.is_some()))
        };
        let a = self.community.lock().unwrap();
        let state = match () {
            _ if !available || !want => "off",
            _ if own => "replaced",
            // Prête quand le réseau l'est aussi : il se refait juste après, avec le nouvel accès.
            _ if have && !a.busy => "ready",
            _ if self.tor_proxy.is_none() => "tor",
            _ if a.busy || a.error.is_none() => "asking",
            _ => "error",
        };
        CommunityView { available, state, error: a.error.filter(|_| state == "error") }
    }

    /// Réessaie tout de suite (Tor vient d'être prêt, ou la personne l'a demandé).
    pub fn community_again(&self) {
        let mut a = self.community.lock().unwrap();
        (a.next, a.tries) = (None, 0);
        if !a.busy {
            a.error = None;
        }
    }

    /// Un pas : demander la boîte s'il en faut une, la rendre si elle ne sert plus.
    pub(crate) async fn community_step(self: &Arc<Self>) {
        let (want, own, rec) = {
            let st = self.st.lock().await;
            if st.persona {
                return;
            }
            (st.settings.community_relay, st.has_own_mailbox(), st.relays.iter().find(|r| r.is_community()).cloned())
        };
        if rec.is_some() && (!want || own) {
            if let Err(x) = self.leave_community().await {
                tracing::warn!("relais de la communauté : {x}");
            }
            return;
        }
        let Some(to) = relay(&self.dir).filter(|_| want && !own && self.tor_proxy.is_some()) else { return };
        if rec.is_some_and(|r| r.mailbox.is_some()) {
            return;
        }
        {
            let mut a = self.community.lock().unwrap();
            if a.next.is_some_and(|t| t > Instant::now()) {
                return;
            }
            a.busy = true;
        }
        let r = self.ask_community(&to).await;
        if r.is_ok() {
            // Rien ne l'annonçait : l'écran des codes d'ami croyait encore qu'il n'y a pas de relais.
            let _ = self.events.send(CoreEvent::SettingsChanged);
        }
        let mut a = self.community.lock().unwrap();
        a.busy = false;
        match r {
            Ok(()) => *a = Ask::default(),
            Err(x) => {
                tracing::info!("relais de la communauté : {x}");
                a.error = Some(x);
                a.tries += 1;
                // De plus en plus rarement, une demi-heure au plus : un relais complet n'a pas besoin d'être assailli.
                a.next = Some(Instant::now() + Duration::from_secs((30u64 << a.tries.min(6)).min(1800)));
            }
        }
    }

    async fn ask_community(self: &Arc<Self>, to: &PublicRelay) -> Result<(), &'static str> {
        let desc = |token: String| RelayDesc { url: format!("http://{}", to.onion).parse().expect("adresse vérifiée"), token: Some(token), onion: None };
        let entry = desc(PUBLIC_ENTRY.into());
        // Déjà relié à ce relais (celui de la personne qui m'a invité) : une deuxième liaison du même appareil
        // couperait la première. Sinon, un réseau le temps de la demande, comme pour un appairage.
        let there = self.st.lock().await.relays.iter().any(|r| RelayDesc::parse(&r.desc).is_some_and(|d| d.same(&entry))) && self.net().relay_connected();
        let temp = if there { None } else { Some(Net::start(self.device_secret, NetOptions { relays: vec![entry], tor_proxy: self.tor_proxy.clone(), ..Default::default() }).await.map_err(|_| SILENT)?) };
        let net = temp.as_ref().map_or_else(|| self.net(), |(n, _)| n.clone());
        let addr = MailboxAddr { relay_url: desc(String::new()).url, node: to.mailbox_node };
        let ask = async {
            let c = loop {
                // Avant que le passage par Tor soit ouvert, la demande se perd, et sa réponse s'attendrait trente
                // secondes pour rien : la première fois, Tor met de dix secondes à une minute.
                while !net.relay_connected() {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                match tokio::time::timeout(Duration::from_secs(12), MailboxClient::connect(net.endpoint(), &addr)).await {
                    Ok(Ok(c)) => break c,
                    Ok(Err(x)) => tracing::debug!("relais de la communauté pas encore joint : {x}"),
                    Err(_) => tracing::debug!("relais de la communauté : pas de réponse, nouvel essai"),
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            };
            let r = c.open_public().await;
            c.close();
            r.map_err(|x| why(&x))
        };
        let denied = async {
            while temp.is_none() || !net.relay_denied() {
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        };
        let got = tokio::select! {
            r = tokio::time::timeout(Duration::from_secs(180), ask) => r.unwrap_or(Err(SILENT)),
            _ = denied => Err(CLOSED),
        };
        if let Some((n, _)) = &temp {
            let _ = tokio::time::timeout(Duration::from_secs(3), n.shutdown()).await;
        }
        let Paired { mailbox, relay_token, .. } = got?;
        let desc = desc(relay_token_to_auth_string(&relay_token));
        // « Prêtée » : ce relais n'est pas à moi, il ne doit jamais voir mon adresse.
        self.adopt_box(&desc, LABEL.into(), *to.mailbox_node.as_bytes(), mailbox, true).await.map_err(|_| "Cet appareil n'a pas pu enregistrer la boîte.")?;
        if temp.is_some() {
            // En plein appel, le réseau ne se refait pas : la boîte sert quand même tout de suite.
            self.net().insert_relay(&desc).await;
        }
        self.renew_net().await.map_err(|_| SILENT)
    }

    /// Rend ma boîte de la communauté. `true` : il y en avait une.
    pub(crate) async fn leave_community(self: &Arc<Self>) -> Res<bool> {
        let Some(rec) = self.st.lock().await.relays.iter().find(|r| r.is_community()).cloned() else { return Ok(false) };
        if let Some(m) = &rec.mailbox {
            let bye = async {
                if let Ok((c, id)) = self.owner_client().await {
                    if id == m.mailbox {
                        let _ = c.delete_mailbox(id).await;
                    }
                }
            };
            // Injoignable : le relais l'effacera de lui-même, faute d'être ouverte.
            let _ = tokio::time::timeout(Duration::from_secs(10), bye).await;
            *self.owner.lock().await = None;
        }
        {
            let mut st = self.st.lock().await;
            st.relays.retain(|r| !r.is_community());
            st.store.put("relays", &st.relays)?;
            st.refresh_card()?;
            st.renew_all_tokens();
        }
        if let Some(d) = RelayDesc::parse(&rec.desc) {
            self.net().remove_relay(&d).await;
        }
        Ok(true)
    }
}

#[cfg(test)]
#[path = "community_tests.rs"]
mod tests;
