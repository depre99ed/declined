//! À qui ma porte est fermée : une personne bloquée, et un ancien ami avec qui je ne partage plus rien. Leurs
//! appareils ne peuvent plus se relier au mien : ils ne voient ni quand je suis là, ni mon adresse.
//! Et qui j'ai vraiment vérifié par mots.

use std::collections::HashSet;
use std::time::Instant;

use declined_proto::wire::AppPayload;
use declined_proto::decode;
use serde::{Deserialize, Serialize};

use super::devices::uid_of;
use super::state::*;
use super::Engine;
use crate::channel_log::{MsgOp, MsgOpKind};
use crate::model::*;
use crate::net::NodeId;

/// Rangé à part de la fiche : une version d'avant l'ignore sans rien perdre.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct TrustRec {
    /// Mots comparés avec cette personne, et quand.
    pub verified: Option<i64>,
    /// Fin de notre amitié : seul un code créé après lui rouvre la porte.
    pub parted: Option<i64>,
}

/// Appareils inconnus d'une personne bloquée, retenus le temps de la session.
const MAX_STRAYS: usize = 64;

impl State {
    // ------------------------------------------------------------ mots comparés

    /// Une amitié ne se noue qu'après avoir comparé les mots ; pour les autres, il faut l'avoir fait à part.
    pub fn verified(&self, uid: &str) -> bool {
        self.contacts.get(uid).is_some_and(|c| !c.rec.key_changed && (c.rec.rel == Relationship::Friend || self.trust.get(uid).is_some_and(|t| t.verified.is_some())))
    }

    pub fn mark_verified(&mut self, uid: &str) {
        self.edit_trust(uid, |t| t.verified = Some(now_ms()));
        self.emit_user(uid);
    }

    fn edit_trust(&mut self, uid: &str, f: impl FnOnce(&mut TrustRec)) {
        let t = self.trust.entry(uid.into()).or_default();
        f(t);
        if let Err(e) = self.store.put_record("trust", uid, t) {
            tracing::error!("confiance : {e}");
        }
    }

    // ------------------------------------------------------------ ancien ami

    /// Ancien ami sans serveur ni groupe en commun, et que je ne suis pas en train de rejoindre.
    pub fn parted(&self, uid: &str) -> bool {
        self.contacts.get(uid).is_some_and(|c| c.rec.rel == Relationship::None && c.rec.since.is_some())
            && !self.joining.values().any(|u| u == uid)
            && !self.spaces.values().any(|s| s.log.state().members.contains_key(uid))
    }

    /// La relation vient de passer de `old` à celle d'aujourd'hui.
    pub(super) fn rel_changed(&mut self, uid: &str, old: Relationship) {
        let Some((rel, changed)) = self.contacts.get(uid).map(|c| (c.rec.rel, c.rec.key_changed)) else { return };
        if rel == old {
            return;
        }
        if old == Relationship::Friend && !changed {
            self.edit_trust(uid, |t| t.verified = Some(now_ms()));
        }
        if rel == Relationship::Friend {
            self.edit_trust(uid, |t| t.parted = None);
        } else if rel == Relationship::None {
            self.edit_trust(uid, |t| t.parted = Some(now_ms()));
            if self.parted(uid) {
                self.forget_tokens(uid); // il ne dépose plus rien dans ma boîte aux lettres
            }
        }
        self.wake.notify_one();
    }

    /// Amitiés finies avant que cette date soit retenue : elle commence maintenant.
    pub(super) fn date_old_partings(&mut self) {
        let old: Vec<Uid> = self.contacts.iter().filter(|(u, c)| c.rec.rel == Relationship::None && c.rec.since.is_some() && self.trust.get(*u).is_none_or(|t| t.parted.is_none())).map(|(u, _)| u.clone()).collect();
        for u in old {
            self.edit_trust(&u, |t| t.parted = Some(now_ms()));
        }
    }

    /// Ce n'est plus un ancien ami mais une simple connaissance : la conversation peut reprendre.
    fn reopen(&mut self, uid: &str) {
        if let Some(c) = self.contacts.get_mut(uid) {
            c.rec.since = None;
        }
        self.edit_trust(uid, |t| t.parted = None);
        self.save_contact(uid);
        self.contact_changed(uid);
        self.wake.notify_one();
    }

    /// J'écris dans cette conversation : c'est moi qui rouvre la porte.
    pub(super) fn reopen_by_writing(&mut self, chan: &str) {
        let peer = self.locate(chan).and_then(|(space, _)| self.dms.get(&space).map(|d| d.peer.clone()));
        if let Some(u) = peer.filter(|u| self.parted(u)) {
            self.reopen(&u);
        }
    }

    // ------------------------------------------------------------ ce qui passe encore

    /// Ce que cette personne m'envoie, une fois retiré ce qu'elle n'a plus le droit de m'envoyer. Supprimer ses
    /// propres messages reste toujours permis.
    pub(super) fn let_through(&mut self, from: &str, p: AppPayload) -> Option<AppPayload> {
        let parted = self.parted(from);
        let policy = self.settings.allow_message_requests.as_str();
        let friend = self.contacts.get(from).is_some_and(|c| c.rec.rel == Relationship::Friend);
        if parted && policy == "everyone" && matches!(p, AppPayload::DmOps { .. }) {
            // Comme n'importe quel inconnu : son message arrive dans les demandes.
            self.reopen(from);
            let id = dm_id(&self.me, from);
            if let Some(d) = self.dms.get_mut(&id) {
                d.request = true;
                self.save_dm(&id);
                self.emit_space(&id);
            }
            return Some(p);
        }
        // « Personne » : seuls mes amis m'écrivent, même dans une conversation qui existe déjà.
        let private = |s: &declined_proto::wire::Scope| s.space.starts_with('d');
        let shut = policy == "nobody"
            && !friend
            && match &p {
                AppPayload::DmOps { .. } | AppPayload::DmEphemeral { .. } => true,
                AppPayload::Typing { scope } | AppPayload::Voice { scope, .. } => private(scope),
                _ => false,
            }
            && !self.is_bot(from);
        // D'un ancien ami, il ne reste que de quoi redevenir ami, et ce qui concerne ses propres messages chez moi.
        let content = matches!(
            p,
            AppPayload::Presence { .. }
                | AppPayload::Typing { .. }
                | AppPayload::DmOps { .. }
                | AppPayload::DmEphemeral { .. }
                | AppPayload::SyncDigest { .. }
                | AppPayload::SyncHave { .. }
                | AppPayload::Voice { .. }
                | AppPayload::FileInMailbox { .. }
                | AppPayload::RelayGift(_)
                | AppPayload::Bot(_)
                | AppPayload::Ops { .. }
                | AppPayload::ServerOps { .. }
                | AppPayload::Cards { .. }
                | AppPayload::CardRequest { .. }
        );
        if !shut && !(parted && content) {
            return Some(p);
        }
        match p {
            AppPayload::DmOps { scope, mut ops } if self.dms.contains_key(&scope.space) => {
                ops.retain(|b| decode::<MsgOp>(b).is_ok_and(|o| matches!(o.kind, MsgOpKind::Delete { .. })));
                (!ops.is_empty()).then_some(AppPayload::DmOps { scope, ops })
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------ portes fermées

    /// Un code que je lui donne après coup, une réponse que j'attends, un dernier message à lui remettre : il peut
    /// encore frapper.
    fn may_knock(&self, uid: &str) -> bool {
        let since = self.trust.get(uid).and_then(|t| t.parted).unwrap_or(0);
        let now = now_ms() as u64 / 1000;
        self.settings.allow_message_requests == "everyone"
            || self.opening.contains_key(uid)
            || self.outbox.iter().any(|(k, q)| uid_of(k) == uid && q.iter().any(|i| i.durable))
            || self.invites.values().any(|r| {
                let left = r.invite.max_uses == 0 || r.uses.len() < r.invite.max_uses as usize || r.uses.contains(uid);
                r.created_at >= since && !r.revoked && !r.invite.is_expired(now) && left
            })
    }

    /// Appareils dont les connexions sont refusées.
    pub fn barred(&self) -> HashSet<NodeId> {
        let shut = |u: &Uid, c: &Contact| match c.rec.rel {
            Relationship::Blocked => true,
            Relationship::None => self.parted(u) && !self.may_knock(u),
            _ => false,
        };
        let mut v: HashSet<NodeId> = self.contacts.iter().filter(|(u, c)| !c.transient && shut(u, c)).flat_map(|(_, c)| c.nodes().collect::<Vec<_>>()).collect();
        v.extend(self.strays.iter().filter(|(_, u)| self.contacts.get(*u).is_some_and(|c| c.rec.rel == Relationship::Blocked)).map(|(n, _)| *n));
        v.retain(|n| !self.is_own(n));
        v
    }

    /// Une personne bloquée se présente par un appareil que je ne lui connaissais pas.
    pub(super) fn note_stray(&mut self, uid: &str, node: NodeId) {
        if self.strays.len() < MAX_STRAYS && !self.contacts.get(uid).is_some_and(|c| c.has_device(&node)) {
            self.strays.insert(node, uid.into());
            self.wake.notify_one();
        }
    }
}

impl Engine {
    /// J'ouvre le code d'un ancien ami : il peut entrer avant même que je l'appelle, sinon je raccrocherais sur sa réponse.
    pub(super) async fn expect(&self, node: &NodeId) {
        {
            let mut st = self.st.lock().await;
            let Some(uid) = st.contacts.iter().find(|(_, c)| c.nodes().any(|n| n == *node)).map(|(u, _)| u.clone()) else { return };
            st.opening.insert(uid, Instant::now());
        }
        self.close_doors().await;
    }

    /// Dit au réseau qui refuser. Une liaison que j'ai moi-même ouverte (ordre d'effacement) finit son envoi d'abord.
    pub(super) async fn close_doors(&self) {
        let (barred, idle) = {
            let st = self.st.lock().await;
            let barred = st.barred();
            let idle: Vec<NodeId> = barred.iter().filter(|n| st.online_nodes.contains(*n) && st.by_node.get(*n).is_none_or(|u| !st.outbox.keys().any(|k| uid_of(k) == u))).copied().collect();
            (barred, idle)
        };
        let net = self.net();
        net.bar(barred);
        for n in idle {
            net.hang_up(&n);
        }
    }
}
