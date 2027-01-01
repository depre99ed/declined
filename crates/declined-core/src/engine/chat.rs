//! Messages : écrire, recevoir, synchroniser, lire.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use declined_crypto::HybridSignature;
use declined_proto::extra::PostExtra;
use declined_proto::wire::*;
use declined_proto::{decode, encode};

use super::devices::uid_of;
use super::polls::Timing;
use super::state::*;
use crate::channel_log::{post_expiry, AttachmentMeta, Grants, MsgOp, MsgOpKind, MAX_TTL};
use crate::ids;
use crate::model::*;
use crate::server_state::ServerState;

const DAY_MS: i64 = 86_400_000;
/// Cinq ans, années bissextiles comprises : le plus loin qu'une capsule puisse viser.
pub const CAPSULE_MAX_MS: i64 = 1827 * DAY_MS;
/// Taille visée d'un lot de synchronisation.
const BATCH: usize = 2 << 20;

fn id_hash(id: &str) -> u64 {
    u64::from_le_bytes(blake3::hash(id.as_bytes()).as_bytes()[..8].try_into().expect("8"))
}

pub fn day(at: i64) -> u32 {
    (at / DAY_MS).clamp(0, u32::MAX as i64) as u32
}

/// États passés d'un serveur, calculés une fois par lot.
pub type PastStates = HashMap<(String, u64), Arc<ServerState>>;

/// Lit une opération de message ; son identifiant découle de son contenu et de la conversation.
pub fn decode_msg_op(scope: &Scope, body: &[u8]) -> Res<MsgOp> {
    if body.len() > MAX_MSG_OP {
        return Err("opération trop grosse".into());
    }
    let mut op: MsgOp = decode(body)?;
    op.id = msg_op_id(scope, &op.kind, body);
    op.extra = checked_extra(&op, declined_proto::extra::read_post::<MsgOp>(body).unwrap_or_default());
    shape_ok(&op)?;
    Ok(op)
}

fn msg_op_id(scope: &Scope, kind: &MsgOpKind, body: &[u8]) -> String {
    let p = if matches!(kind, MsgOpKind::Post { .. }) { 'm' } else { 'o' };
    ids::derive(p, "message", &[scope.space.as_bytes(), scope.chan.as_bytes(), body])
}

/// La suite d'un message : ce qui est hors bornes ou n'a pas de sens ici n'existe pas, le message
/// reste lisible.
fn checked_extra(op: &MsgOp, e: PostExtra) -> PostExtra {
    let MsgOpKind::Post { attachments, call, once, poll, .. } = &op.kind else {
        let burst = matches!(op.kind, MsgOpKind::React { .. }) && e.tags.contains(&crate::channel_log::SUPER);
        let rich = e.rich.filter(|r| matches!(op.kind, MsgOpKind::Edit { .. }) && r.len() <= declined_proto::extra::MAX_RICH && (r == "{}" || crate::rich::Rich::read(r).is_some()));
        let close = e.close && matches!(&op.kind, MsgOpKind::Vote { choices, .. } if choices.is_empty());
        let gone = e.gone && matches!(op.kind, MsgOpKind::UpdateThread { archived: Some(true), .. });
        let files = e.files.filter(|f| matches!(op.kind, MsgOpKind::Edit { .. }) && f.len() <= crate::channel_log::MAX_ATTACHMENTS && f.iter().all(|b| declined_proto::decode::<AttachmentMeta>(b).is_ok_and(|a| a.voice.is_none() && file_ok(&op.author, &a))));
        let of = e.of.filter(|u| matches!(op.kind, MsgOpKind::Unreact { .. }) && ids::valid_uid(u) && *u != op.author);
        return PostExtra { tags: if burst { vec![crate::channel_log::SUPER] } else { Vec::new() }, rich, of, close, gone, files, ..Default::default() };
    };
    let mut e = e.valid();
    (e.of, e.close, e.gone, e.files) = (None, false, false, None);
    let card = attachments.is_empty() && call.is_none() && !once && poll.is_none();
    e.capsule = e.capsule.filter(|c| card && c.opens_at <= op.at.saturating_add(CAPSULE_MAX_MS + DAY_MS));
    e.opens = e.opens.filter(|_| e.capsule.is_none());
    e.rich = e.rich.filter(|r| call.is_none() && poll.is_none() && !once && e.capsule.is_none() && crate::rich::Rich::read(r).is_some());
    e.hook = e.hook.filter(|_| call.is_none() && poll.is_none() && !once && e.capsule.is_none() && e.opens.is_none());
    e
}

fn file_ok(author: &str, a: &AttachmentMeta) -> bool {
    a.id == super::files::id_for(author, &a.file_key) && a.size < 1 << 46 && a.name.len() <= 800 && a.mime.len() <= 100 && a.thumbnail.as_ref().is_none_or(|t| t.len() <= 32 << 10)
}

/// Bornes de tout ce qui vient d'un autre.
fn shape_ok(op: &MsgOp) -> Res<()> {
    let msg = |m: &String| ids::valid(m, "m");
    let ok = ids::valid_uid(&op.author)
        && op.at >= 0
        && op.at < now_ms().saturating_add(DAY_MS)
        && match &op.kind {
            MsgOpKind::Post { reply_to, attachments, mentions, call, .. } => {
                reply_to.iter().all(msg)
                    && mentions.len() <= 50
                    && mentions.iter().all(|u| ids::valid_uid(u))
                    && call.as_ref().is_none_or(|c| c.1.len() <= 64 && c.1.iter().all(|u| ids::valid_uid(u)))
                    && attachments.iter().all(|a| file_ok(&op.author, a))
            }
            MsgOpKind::Edit { msg: m, .. } | MsgOpKind::Pin { msg: m } | MsgOpKind::Unpin { msg: m } => msg(m),
            MsgOpKind::Delete { msg: m, of } => msg(m) && of.iter().all(|u| ids::valid_uid(u)),
            MsgOpKind::React { msg: m, emoji } | MsgOpKind::Unreact { msg: m, emoji } => msg(m) && emoji.custom_id.as_ref().is_none_or(|e| ids::valid(e, "e")),
            MsgOpKind::CreateThread { root, name } => root.iter().all(msg) && ids::clean_text(name),
            MsgOpKind::UpdateThread { thread_id, name, .. } => ids::valid(thread_id, "t") && name.iter().all(|n| ids::clean_text(n)),
            MsgOpKind::Vote { msg: m, choices } => msg(m) && choices.len() <= 10,
        };
    if ok { Ok(()) } else { Err("opération mal formée".into()) }
}

impl State {
    /// SEULE porte d'entrée d'une conversation désignée par quelqu'un d'autre. Vérifie que la
    /// conversation existe, qu'elle est bien dans l'espace annoncé et que `from` la voit.
    pub fn check_scope(&self, from: &str, scope: &Scope) -> Res<()> {
        let (space, _) = self.locate(&scope.chan).ok_or(Fail::from("conversation inconnue"))?;
        if space != scope.space || !self.audience(&scope.chan).iter().any(|u| u == from) {
            return Err("conversation refusée".into());
        }
        Ok(())
    }

    // ------------------------------------------------------------ droits

    /// Droits d'une personne dans une conversation, maintenant.
    pub fn grants(&self, user: &str, chan: &str) -> Grants {
        let Some((space, parent)) = self.locate(chan) else { return Grants(0) };
        if let Some(d) = self.dms.get(&space) {
            return if user == self.me || user == d.peer { Grants::dm() } else { Grants(0) };
        }
        let Some(s) = self.spaces.get(&space) else { return Grants(0) };
        let g = thread_grants(s.log.state().channel_permissions(user, &parent), chan != parent);
        // Exclue temporairement, une personne ne fait plus que lire.
        let read = Permission::ViewChannel.bit() | Permission::ReadHistory.bit();
        if s.log.state().timeout_until(user, now_ms()).is_some() { Grants(g.0 & read) } else { g }
    }

    fn past_grants(&self, op: &MsgOp, chan: &str, cache: &mut PastStates) -> Grants {
        let Some((space, parent)) = self.locate(chan) else { return Grants(0) };
        let Some(s) = self.spaces.get(&space) else { return Grants(0) };
        let st = cache.entry((space, op.srv)).or_insert_with(|| Arc::new(s.log.state_at(op.srv)));
        thread_grants(st.channel_permissions(&op.author, &parent), chan != parent)
    }

    // ------------------------------------------------------------ écrire

    /// Crée une opération, l'applique ici et l'envoie à tous ceux qui voient la conversation.
    ///
    /// Le message et son envoi sont écrits d'un bloc : si le disque refuse, il n'en reste rien et on le dit.
    pub fn publish(&mut self, chan: &str, kind: MsgOpKind) -> Res<String> {
        self.publish_with(chan, kind, PostExtra::default(), |_, _| Ok(()))
    }

    /// Comme `publish`, avec la suite du message et ce qui doit être écrit dans le même bloc (tout
    /// ou rien).
    pub fn publish_with(&mut self, chan: &str, kind: MsgOpKind, extra: PostExtra, also: impl FnOnce(&mut Self, &str) -> Res<()>) -> Res<String> {
        if self.store.in_block() {
            let id = self.publish_now(chan, kind, extra)?;
            also(self, &id)?;
            return Ok(id);
        }
        let seq = self.out_seq;
        self.store.take_failure();
        self.store.begin().map_err(|_| Fail::from(NOT_SAVED))?;
        let mut r = self.publish_now(chan, kind, extra);
        let mut kept = true;
        if let Ok(id) = &r {
            if let Err(e) = also(self, id) {
                (kept, r) = (false, Err(e));
            }
        }
        if !self.store.take_failure() && kept && self.store.commit().is_ok() {
            return r;
        }
        self.store.abort();
        self.logs.clear(); // relus depuis le disque
        for q in self.outbox.values_mut() {
            q.retain(|i| i.seq <= seq);
        }
        self.outbox.retain(|_, q| !q.is_empty());
        match r {
            Ok(id) => {
                self.delivered.remove(&id);
                self.emit(CoreEvent::MessageDeleted { channel_id: chan.into(), message_id: id });
                Err(NOT_SAVED.into())
            }
            // `also` a refusé : sa raison vaut mieux que « disque plein ».
            Err(e) if !kept => Err(e),
            Err(_) => Err(NOT_SAVED.into()),
        }
    }

    fn publish_now(&mut self, chan: &str, kind: MsgOpKind, extra: PostExtra) -> Res<String> {
        let scope = self.scope(chan)?;
        if let Some(d) = self.dms.get(&scope.space) {
            let peer = d.peer.clone();
            self.can_talk(&peer)?;
        }
        let is_post = matches!(kind, MsgOpKind::Post { .. });
        // Un vote est suivi aussi : resté chez moi jusqu'à la fin du sondage, il ne compte pour personne.
        let tracked = is_post || matches!(kind, MsgOpKind::Vote { .. }) && !extra.close;
        self.check_timeout(&scope.space, &kind)?;
        if extra.of.is_some() && self.spaces.get(&scope.space).is_some_and(|s| s.log.state().timeout_until(&self.me, now_ms()).is_some()) {
            return Err("Tu es exclu temporairement de ce serveur.".into());
        }
        let mut at = self.spaces.get(&scope.space).map_or_else(now_ms, |s| s.log.state().after_timeout(&self.me, now_ms()));
        if self.account.is_some() {
            // J'ai pu tout effacer ici depuis un autre appareil dont l'horloge avance : daté d'avant, ce
            // message serait refusé partout. Une heure d'écart au plus, au-delà c'est l'horloge qui est fausse.
            at = at.max(self.wiped_until(&scope.space, &self.me).min(now_ms() + 3_600_000) + 1);
        }
        let mut op = MsgOp {
            id: String::new(),
            salt: declined_crypto::random_id(),
            lamport: self.log(chan).next_lamport(at),
            author: self.me.clone(),
            at,
            srv: self.spaces.get(&scope.space).map(|s| s.log.state().max_lamport).unwrap_or(0),
            kind,
            extra,
        };
        let mut body = encode(&op)?;
        if op.extra != PostExtra::default() {
            body.extend(declined_proto::extra::post_tail(&op.extra));
        }
        op.id = msg_op_id(&scope, &op.kind, &body);
        shape_ok(&op)?;
        let refs = text_refs(&op);
        let signed = !self.dms.contains_key(&scope.space);
        let sig = if signed { self.identity.sign_with_context(OP_CONTEXT, &scoped(&scope, &body)).as_bytes().to_vec() } else { Vec::new() };
        let grants = self.grants(&self.me.clone(), chan);
        let id = op.id.clone();
        let to = self.recipients_of(chan, &op);
        self.admit(&scope, op, &body, &sig, grants)?;
        let p = if signed {
            AppPayload::Ops { scope, ops: vec![Signed { body, sig }] }
        } else {
            AppPayload::DmOps { scope, ops: vec![body] }
        };
        if to.is_empty() && is_post {
            self.delivered.insert(id.clone(), DeliveryState::Sent);
        }
        for uid in &to {
            self.ensure_lease(uid);
        }
        self.send_mine(&to, &p, tracked.then(|| (chan.to_string(), id.clone())), refs);
        Ok(id)
    }

    /// Destinataires réels : ceux qui voient la conversation, sauf les versions non officielles
    /// (à moins que le serveur les accepte).
    pub fn recipients(&self, chan: &str) -> Vec<Uid> {
        let allow = self
            .locate(chan)
            .and_then(|(s, _)| self.spaces.get(&s).map(|s| s.log.state().allow_unofficial_clients))
            .unwrap_or(false);
        let mut v = self.audience(chan);
        // Un bot reçoit ce qui lui est adressé (`recipients_of`), ni frappe, ni lecture, ni appel.
        v.retain(|u| !self.is_deaf_bot(u, chan));
        v.retain(|u| self.contacts.get(u).is_some_and(|c| c.rec.rel != Relationship::Blocked && (allow || c.rec.official || self.is_bot(u))));
        v
    }

    pub fn send_message(&mut self, chan: &str, content: &str, reply_to: Option<String>, attachments: Vec<AttachmentMeta>) -> Res<Message> {
        self.send_message_as(chan, content, reply_to, attachments, false, false)
    }

    /// `once` : lecture unique.
    pub fn send_message_as(&mut self, chan: &str, content: &str, reply_to: Option<String>, attachments: Vec<AttachmentMeta>, once: bool, ping: bool) -> Res<Message> {
        self.send_message_with(chan, content, reply_to, attachments, once, ping, PostExtra::default())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send_message_with(&mut self, chan: &str, content: &str, reply_to: Option<String>, attachments: Vec<AttachmentMeta>, once: bool, ping: bool, extra: PostExtra) -> Res<Message> {
        // La durée la plus courte gagne : celle de la conversation, la mienne, ou sept jours pour une
        // lecture unique que quelqu'un n'ouvrirait jamais.
        let ttl = [self.chan_ttl(chan), self.settings.my_messages_expire, once.then_some(7 * 86_400)].into_iter().flatten().min();
        self.check_slowmode(chan)?;
        self.reopen_by_writing(chan);
        let (mut mentions, everyone) = parse_mentions(content);
        self.mention_roles(chan, content, &mut mentions);
        // Répondre en prévenant la personne citée vaut une mention, sans l'écrire dans le texte.
        if let Some(r) = reply_to.as_ref().filter(|_| ping) {
            let author = self.log(chan).get(r).map(|m| m.author.clone());
            mentions.extend(author.filter(|a| *a != self.me && !mentions.contains(a) && ids::valid_uid(a)));
        }
        let id = self.publish_with(
            chan,
            MsgOpKind::Post {
                content: content.trim_end().to_string(),
                reply_to,
                attachments,
                mention_everyone: everyone,
                mentions,
                call: None,
                ttl,
                once,
                poll: None,
            },
            extra,
            |_, _| Ok(()),
        )?;
        self.mark_read(chan, &id, false);
        self.view_message(chan, &id).ok_or("message introuvable".into())
    }

    /// `<@&rôle>` prévient ses membres, cinquante au plus, si ce rôle l'accepte ou si je peux prévenir tout le monde.
    fn mention_roles(&self, chan: &str, content: &str, mentions: &mut Vec<Uid>) {
        let Some((space, parent)) = self.locate(chan) else { return };
        let Some(st) = self.spaces.get(&space).map(|s| s.log.state()).filter(|st| !st.is_group) else { return };
        let free = st.has_in(&self.me, &parent, Permission::MentionEveryone);
        for id in content.split("<@&").skip(1).filter_map(|p| p.split_once('>')).map(|(id, _)| id) {
            if st.roles.iter().any(|r| r.id == id && (r.mentionable || free)) {
                for m in st.members.values().filter(|m| m.roles.contains(id) && m.user != self.me) {
                    if mentions.len() < 50 && !mentions.contains(&m.user) {
                        mentions.push(m.user.clone());
                    }
                }
            }
        }
    }

    /// Message d'un webhook que je porte. `everyone` : déjà vérifié. Le mode lent ne s'applique pas (la réception a
    /// sa propre limite), et rien n'est marqué comme lu : je ne l'ai pas écrit moi-même.
    pub fn send_hook_message(&mut self, chan: &str, content: &str, reply_to: Option<String>, attachments: Vec<AttachmentMeta>, everyone: bool, extra: PostExtra) -> Res<Message> {
        let ttl = [self.chan_ttl(chan), self.settings.my_messages_expire].into_iter().flatten().min();
        // Un texte de secours est tiré des encarts : quelqu'un cité dans un classement n'est pas appelé.
        let fallback = extra.rich.as_deref().and_then(crate::rich::Rich::read).is_some_and(|r| r.fallback);
        let mut mentions = if fallback { Vec::new() } else { parse_mentions(content).0 };
        if !fallback {
            self.mention_roles(chan, content, &mut mentions);
        }
        let kind = MsgOpKind::Post { content: content.trim_end().to_string(), reply_to, attachments, mention_everyone: everyone, mentions, call: None, ttl, once: false, poll: None };
        let id = self.publish_with(chan, kind, extra, |_, _| Ok(()))?;
        self.view_message(chan, &id).ok_or("message introuvable".into())
    }

    /// Durée de vie des messages de cette conversation.
    pub fn chan_ttl(&self, chan: &str) -> Option<u64> {
        let (space, parent) = self.locate(chan)?;
        match self.dms.get(&space) {
            Some(d) => d.ephemeral,
            None => self.spaces.get(&space)?.log.state().channels.get(&parent)?.ephemeral_seconds,
        }
        .map(|t| t.clamp(5, MAX_TTL))
    }

    /// Dernières mentions, dans tous mes serveurs, ouverts ou non dans l'interface.
    pub fn recent_mentions(&mut self) -> Vec<Message> {
        const LOOK: usize = 300;
        let chans: Vec<String> = self.chans.iter().filter(|(c, r)| self.spaces.contains_key(&r.space) && !self.is_hidden(c)).map(|(c, _)| c.clone()).collect();
        let me = self.me.clone();
        let mut found = Vec::new();
        for c in chans {
            if !self.grants(&me, &c).has(Permission::ReadHistory) {
                continue;
            }
            found.extend(self.log(&c).messages().rev().take(LOOK).filter(|m| m.author != me && (m.mention_everyone || m.mentions.contains(&me))).map(|m| (m.at, c.clone(), m.id.clone())));
        }
        found.sort_by(|a, b| b.0.cmp(&a.0));
        found.truncate(30);
        found.into_iter().filter_map(|(_, c, id)| self.view_message(&c, &id)).collect()
    }

    pub fn check_slowmode(&mut self, chan: &str) -> Res<()> {
        let Some((space, parent)) = self.locate(chan) else { return Ok(()) };
        let Some(s) = self.spaces.get(&space) else { return Ok(()) };
        let wait = s.log.state().channels.get(&parent).map(|c| c.slowmode_seconds).unwrap_or(0) as i64 * 1000;
        if wait == 0 || self.grants(&self.me, chan).has(Permission::ManageMessages) {
            return Ok(());
        }
        let me = self.me.clone();
        let last = self.log(chan).messages().rev().find(|m| m.author == me).map(|m| m.at).unwrap_or(0);
        let left = last + wait - now_ms();
        if left > 0 { Err(Fail(format!("Mode lent : encore {} s.", (left + 999) / 1000))) } else { Ok(()) }
    }

    // ------------------------------------------------------------ recevoir

    /// Opération reçue. `from` : la personne à l'autre bout de la session.
    /// Renvoie l'id du message créé, s'il y en a un.
    pub fn ingest(&mut self, from: &str, scope: &Scope, s: &Signed, cache: &mut PastStates) -> Res<Option<String>> {
        let op = decode_msg_op(scope, &s.body)?;
        if self.log(&scope.chan).contains(&op.id) {
            return Ok(None);
        }
        // Refusé pour de bon, ou lecture unique déjà ouverte : le contenu ne revient jamais sur le disque.
        if self.once.get(&op.id).is_some_and(|r| r.opened_at.is_some()) || self.refused.get(&scope.chan).and_then(|m| m.get(&op.id)).is_some_and(|r| r.1) {
            return Ok(None);
        }
        // Clé à revérifier : ses messages n'entrent pas non plus par quelqu'un d'autre.
        if self.contacts.get(&op.author).is_some_and(|c| c.rec.key_changed) {
            return Err("auteur à revérifier".into());
        }
        if self.not_for_me(&scope.chan, &op) {
            return Err("pas adressé à ce bot".into());
        }
        let is_dm = scope.space.starts_with('d');
        // Un autre de mes appareils me rend une conversation entière, comme ma propre base.
        let own = from == self.me;
        let grants = if is_dm {
            if op.author != from && !(own && self.dms.get(&scope.space).is_some_and(|d| d.peer == op.author)) {
                return Err("auteur inattendu".into());
            }
            Grants::dm()
        } else {
            let id = self.identity_of(&op.author).ok_or(Fail::from("auteur inconnu"))?;
            id.verify_with_context(OP_CONTEXT, &scoped(scope, &s.body), &HybridSignature::from_bytes(&s.sig)?)?;
            let now = self.grants(&op.author, &scope.chan);
            // L'historique de quelqu'un qui est parti ou a perdu ses droits n'est cru que d'une
            // personne de confiance (qui gère les messages) : sinon un complice pourrait faire
            // passer de nouveaux messages pour d'anciens.
            let trusted = own || op.author != from && self.grants(from, &scope.chan).has(Permission::ManageMessages);
            if self.silenced(scope, &op, trusted) {
                self.refuse(&scope.chan, &op, false);
                if !trusted {
                    self.ask_trusted(scope, &op);
                }
                return Err("auteur exclu temporairement".into());
            }
            if trusted { Grants(now.0 | self.past_grants(&op, &scope.chan, cache).0) } else { now }
        };
        if self.contacts.get(&op.author).is_some_and(|c| c.rec.rel == Relationship::Blocked) || op.at <= self.wiped_until(&scope.space, &op.author) {
            self.refuse(&scope.chan, &op, true);
            return Ok(None);
        }
        let end = match &op.kind {
            MsgOpKind::Post { ttl, .. } => post_expiry(op.at, *ttl, &op.extra),
            MsgOpKind::Edit { expires, .. } => *expires,
            _ => None,
        };
        if end.is_some_and(|e| e <= now_ms()) {
            self.refuse(&scope.chan, &op, true);
            return Ok(None);
        }
        match self.vote_timing(from, scope, &op) {
            Timing::Counts => {}
            Timing::Early => {
                self.keep_early_vote(from, scope, &op, s);
                return Ok(None);
            }
            Timing::TooLate => {
                self.refuse(&scope.chan, &op, false);
                return Err("vote arrivé après la fin".into());
            }
        }
        let r = self.admit(scope, op.clone(), &s.body, &s.sig, grants);
        if r.is_err() {
            self.refuse(&scope.chan, &op, false);
        } else if matches!(op.kind, MsgOpKind::CreateThread { .. }) {
            // Un vieux fil que je découvre : ses messages existent déjà ailleurs, et la comparaison des
            // journaux, faite avant que je le connaisse, ne les a pas demandés.
            let days = (day(op.at)..=day(now_ms())).rev().take(400).collect();
            self.tell_have(from, Scope { space: scope.space.clone(), chan: ids::child('t', &op.id) }, days);
        }
        for v in self.early_votes.remove(&op.id).into_iter().flatten().filter(|v| v.scope == *scope) {
            let before = self.arrived.replace(v.at);
            let _ = self.ingest(&v.from, &v.scope, &v.op, cache);
            self.arrived = before;
        }
        r
    }

    /// Retient ce qu'on n'a pas voulu garder, pour ne pas se le faire renvoyer à chaque
    /// connexion. `always` : refusé d'où que ça vienne ; sinon, une personne de confiance peut
    /// encore le faire accepter.
    fn refuse(&mut self, chan: &str, op: &MsgOp, always: bool) {
        let m = self.refused.entry(chan.into()).or_default();
        if m.len() < 5_000 {
            m.insert(op.id.clone(), (day(op.at), always));
        }
    }

    /// Applique une opération autorisée, l'écrit sur le disque et prévient l'interface.
    fn admit(&mut self, scope: &Scope, op: MsgOp, body: &[u8], sig: &[u8], grants: Grants) -> Res<Option<String>> {
        let chan = scope.chan.as_str();
        let (id, author, at) = (op.id.clone(), op.author.clone(), op.at);
        let kind = op.kind.clone();
        let opens = op.extra.opens.clone();
        let gone = op.extra.gone;
        // Fichiers qu'une modification va remplacer.
        let replaced = match (&kind, &op.extra.files) {
            (MsgOpKind::Edit { msg, .. }, Some(_)) => self.log(chan).get(msg).map(|m| m.attachments.clone()),
            _ => None,
        };
        let fx = self.log(chan).insert(op, grants)?;

        let mut bytes = encode(&StoredOp { body: body.to_vec(), sig: sig.to_vec(), grants })?;
        let mut lease = None;
        if author != self.me {
            let l = self.lease_for(&author);
            bytes = l.1.seal(id.as_bytes(), &bytes);
            lease = Some(l.0);
        }
        let erased_now = fx.erase_ops.contains(&id);
        if !erased_now {
            self.store.append_channel_op(chan, &id, &author, lease.as_deref(), &bytes)?;
            self.digest_toggle(scope, &id, at, true);
        }
        for e in fx.erase_ops.iter().filter(|e| **e != id) {
            self.erase_op(scope, e);
        }

        match &kind {
            MsgOpKind::Post { attachments, mentions, .. } if fx.created => {
                for a in attachments {
                    self.register_file(a, &author, chan, &id);
                }
                if let Some(mark) = self.log(chan).get(&id).and_then(|m| m.hook.clone()) {
                    self.note_hook_face(&scope.space, &author, &mark);
                }
                let mine = author == self.me;
                let muted = self.is_muted(chan);
                let me_mentioned = mentions.contains(&self.me)
                    || self.log(chan).get(&id).is_some_and(|m| m.mention_everyone)
                    || scope.space.starts_with(['d', 'g']);
                let r = self.chans.entry(chan.into()).or_insert_with(|| ChanRec { space: scope.space.clone(), ..Default::default() });
                r.last_at = Some(r.last_at.unwrap_or(0).max(at));
                r.messages += 1;
                if !mine && at > r.read_at {
                    r.unread += 1;
                    if me_mentioned && !muted {
                        r.mentions += 1;
                    }
                }
                self.save_chan(chan);
                if let Some(d) = self.dms.get_mut(&scope.space) {
                    let first = !d.open;
                    d.open = true;
                    if first && !mine {
                        let friend = self.contacts.get(&author).is_some_and(|c| c.rec.rel == Relationship::Friend);
                        let bot = self.is_bot(&author);
                        self.dms.get_mut(&scope.space).expect("présent").request = !friend && !bot;
                    }
                    self.save_dm(&scope.space);
                }
                self.emit_message(chan, &id, true);
                // La carte et son contenu arrivent dans un ordre ou dans l'autre.
                self.remember_opened(chan, &id);
                if let Some(card) = &opens {
                    self.remember_opened(chan, card);
                    self.emit_message(chan, card, false); // la carte devient « Ouverte »
                }
                self.emit_space(&scope.space);
                if chan.starts_with('t') {
                    self.emit_thread(chan);
                }
                // Déjà lu sur un autre appareil : pas la peine d'en reparler ici.
                let seen = self.account.is_some() && self.chans.get(chan).is_some_and(|r| r.read_at >= at);
                if !mine && !muted && !seen {
                    self.notify_message(chan, &id, me_mentioned);
                }
            }
            MsgOpKind::CreateThread { root, .. } => {
                let thread_id = &ids::child('t', &id);
                let parent = scope.chan.clone();
                self.chans
                    .entry(thread_id.clone())
                    .or_insert_with(|| ChanRec { space: scope.space.clone(), parent: Some(parent), joined: author == self.me, ..Default::default() });
                self.save_chan(thread_id);
                self.emit_thread(thread_id);
                if let Some(r) = root {
                    self.emit_message(chan, r, false);
                }
                self.emit_notice(chan, &id);
            }
            MsgOpKind::Pin { .. } => self.emit_notice(chan, &id),
            MsgOpKind::UpdateThread { thread_id, .. } if gone => {
                self.drop_chan(thread_id);
                self.emit(CoreEvent::ThreadRemoved { thread_id: thread_id.clone(), parent_channel_id: chan.into() });
            }
            MsgOpKind::UpdateThread { thread_id, .. } => self.emit_thread(thread_id),
            MsgOpKind::Edit { msg, .. } if replaced.is_some() => {
                let now = self.log(chan).get(msg).map(|m| m.attachments.clone()).unwrap_or_default();
                for old in replaced.iter().flatten().filter(|o| !now.iter().any(|a| a.id == o.id)) {
                    self.forget_file_of(&old.id, &author, msg);
                }
                for a in &now {
                    self.register_file(a, &author, chan, msg);
                }
            }
            _ => {}
        }
        if let Some(d) = &fx.deleted {
            self.discard_capsule(d);
            if let Some(r) = self.chans.get_mut(chan) {
                r.messages = r.messages.saturating_sub(1);
            }
            self.save_chan(chan);
            self.emit(CoreEvent::MessageDeleted { channel_id: chan.into(), message_id: d.clone() });
            if chan.starts_with('t') {
                self.emit_thread(chan);
            }
        } else if let (Some(t), false) = (&fx.touched, fx.created) {
            self.emit_message(chan, t, false);
        }
        Ok(fx.created.then_some(id))
    }

    /// Efface une opération du disque, du résumé et des files d'envoi (le contenu en mémoire
    /// l'est déjà).
    pub fn erase_op(&mut self, scope: &Scope, op_id: &str) {
        self.forget_opened(op_id);
        if let Ok(Some(row)) = self.store.load_channel_op(&scope.chan, op_id) {
            if let Some(op) = self.open_op(&row).and_then(|s| decode_msg_op(scope, &s.body).ok()) {
                self.digest_toggle(scope, op_id, op.at, false);
                if let MsgOpKind::Post { attachments, .. } = &op.kind {
                    for a in attachments {
                        self.forget_file_of(&a.id, &op.author, op_id);
                    }
                }
                if let (MsgOpKind::Edit { msg, .. }, Some(files)) = (&op.kind, &op.extra.files) {
                    for a in files.iter().filter_map(|b| declined_proto::decode::<AttachmentMeta>(b).ok()) {
                        self.forget_file_of(&a.id, &op.author, msg);
                    }
                }
                for m in text_refs(&op) {
                    self.purge_refs(&m);
                }
            }
        }
        let _ = self.store.delete_channel_op(&scope.chan, op_id);
        self.need_compact = true;
        self.save_chan(&scope.chan);
    }

    /// Efface la ligne d'une opération, sans toucher à ses fichiers.
    pub fn erase_row(&mut self, scope: &Scope, op_id: &str, at: i64) {
        self.digest_toggle(scope, op_id, at, false);
        let _ = self.store.delete_channel_op(&scope.chan, op_id);
        self.need_compact = true;
    }

    fn digest_toggle(&mut self, scope: &Scope, op_id: &str, at: i64, add: bool) {
        let r = self.chans.entry(scope.chan.clone()).or_insert_with(|| ChanRec { space: scope.space.clone(), ..Default::default() });
        r.toggle(op_id, at, add);
        self.save_chan(&scope.chan);
    }

    // ------------------------------------------------------------ synchronisation

    /// À la connexion : propose de comparer tout ce qu'on partage avec cette personne.
    /// `to` : l'appareil à qui comparer.
    pub fn offer_sync(&mut self, to: &str) {
        let uid = uid_of(to);
        let mut out = Vec::new();
        let dm = dm_id(&self.me, uid);
        if self.dms.contains_key(&dm) {
            out.extend(self.chans.iter().filter(|(_, r)| r.space == dm).map(|(c, r)| (Scope { space: dm.clone(), chan: c.clone() }, wire_digest(r))));
        }
        for (id, sp) in &self.spaces {
            let st = sp.log.state();
            if !st.is_member(uid) {
                continue;
            }
            out.push((Scope { space: id.clone(), chan: String::new() }, server_digest(sp.log.op_ids().iter())));
            for c in st.channels.keys().filter(|c| st.has_in(uid, c, Permission::ReadHistory) && st.has_in(&self.me, c, Permission::ViewChannel)) {
                let empty = ChanRec::default();
                out.push((Scope { space: id.clone(), chan: c.clone() }, wire_digest(self.chans.get(c).unwrap_or(&empty))));
                for (t, r) in self.chans.iter().filter(|(_, r)| r.parent.as_deref() == Some(c)) {
                    out.push((Scope { space: id.clone(), chan: t.clone() }, wire_digest(r)));
                }
            }
        }
        for (scope, digest) in out {
            self.enqueue(to, &AppPayload::SyncDigest { scope, digest }, false, None);
        }
    }

    pub fn wiped_until(&self, space: &str, uid: &str) -> i64 {
        self.wiped.get(&(space.into(), uid.into())).copied().unwrap_or(0)
    }

    /// Vrai si on peut (re)demander quelque chose à cette personne pour ce serveur maintenant.
    pub fn may_ask(&mut self, uid: &str, space: &str) -> bool {
        let k = (uid.to_string(), space.to_string());
        if self.asked.get(&k).is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(20)) {
            return false;
        }
        self.asked.insert(k, std::time::Instant::now());
        true
    }

    /// Dit à une personne qu'elle n'est plus membre, preuve à l'appui.
    fn prove_departure(&mut self, to: &str, space: &str) {
        let from = uid_of(to);
        let Some(sp) = self.spaces.get(space) else { return };
        // Parti sans le savoir (expulsé pendant son absence) : on lui transmet la preuve.
        // Avec tout ce dont elle dépend : sans ça, la preuve ne se rattache à rien chez lui.
        let all: Vec<_> = self.server_ops_signed(space).into_iter().filter_map(|s| Some((Self::decode_server_op(space, &s)?, s))).collect();
        let ends = all.iter().filter(|(o, _)| ends_membership(o, from)).map(|(o, _)| o.id.clone()).collect::<Vec<_>>();
        if !sp.log.state().former.contains(from) || ends.is_empty() {
            return;
        }
        let need = sp.log.with_ancestors(ends);
        let (mut ops, mut authors) = (Vec::new(), std::collections::BTreeSet::new());
        for (o, s) in all.into_iter().filter(|(o, _)| need.contains(&o.id)) {
            authors.insert(o.author);
            ops.push(s);
        }
        if self.within_quota(from, 1 << 20) {
            // Seulement les cartes des auteurs : il n'a pas à connaître les nouveaux venus.
            let cards: Vec<_> = authors.iter().filter(|u| *u != from).filter_map(|u| self.card_to_share(u)).collect();
            for part in cards.chunks(50) {
                self.enqueue(to, &AppPayload::Cards { server: space.into(), cards: part.to_vec() }, false, None);
            }
            self.send_server_ops(to, space, ops, false);
        }
    }

    /// L'autre a envoyé son résumé : pour les jours qui diffèrent, on lui dit ce qu'on a.
    /// `to` : l'appareil qui l'a envoyé.
    pub fn on_digest(&mut self, to: &str, scope: Scope, theirs: Digest) {
        let from = uid_of(to);
        if scope.chan.is_empty() {
            let Some(sp) = self.spaces.get(&scope.space) else { return };
            if !sp.log.state().is_member(from) {
                return self.prove_departure(to, &scope.space);
            }
            let mine = sp.log.op_ids();
            if server_digest(mine.iter()) != theirs {
                self.enqueue(to, &AppPayload::SyncHave { scope, days: vec![(0, mine.into_iter().collect())] }, false, None);
            }
            return;
        }
        if theirs.len() > 40_000 || self.check_scope(from, &scope).is_err() || self.is_deaf_bot(from, &scope.chan) {
            return;
        }
        let mine = self.chans.get(&scope.chan).map(wire_digest).unwrap_or_default();
        let m: BTreeMap<_, _> = mine.iter().map(|d| (d.0, d)).collect();
        let t: BTreeMap<_, _> = theirs.iter().map(|d| (d.0, d)).collect();
        // Un appareil ajouté ne garde pas ce qui date d'avant lui : inutile de le redemander à chaque fois.
        let since = self.account.as_ref().map_or(0, |a| day(a.floor));
        let days: Vec<u32> = m.keys().chain(t.keys()).copied().filter(|d| *d >= since && m.get(d) != t.get(d)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        self.tell_have(to, scope, days);
    }

    /// Dit à cette personne ce que j'ai pour ces jours-là : elle enverra ce qui me manque.
    pub fn tell_have(&mut self, to: &str, scope: Scope, days: Vec<u32>) {
        if days.is_empty() {
            return;
        }
        let mut have: BTreeMap<u32, Vec<String>> = days.into_iter().map(|d| (d, Vec::new())).collect();
        for op in self.log(&scope.chan).ops() {
            if let Some(v) = have.get_mut(&day(op.at)) {
                v.push(op.id.clone());
            }
        }
        let trusted = uid_of(to) == self.me || self.grants(uid_of(to), &scope.chan).has(Permission::ManageMessages);
        for (id, (d, always)) in self.refused.get(&scope.chan).into_iter().flatten() {
            if let (Some(v), true) = (have.get_mut(d), *always || !trusted) {
                v.push(id.clone());
            }
        }
        self.enqueue(to, &AppPayload::SyncHave { scope, days: have.into_iter().collect() }, false, None);
    }

    /// L'autre a dit ce qu'il a : on lui envoie ce qui lui manque.
    pub fn on_have(&mut self, to: &str, scope: Scope, days: Vec<(u32, Vec<String>)>) {
        let from = uid_of(to);
        if scope.chan.is_empty() {
            if !self.spaces.get(&scope.space).is_some_and(|s| s.log.state().is_member(from)) {
                // Son expulsion lui est arrivée avant ce qui l'autorise : sans la suite, il garderait le serveur.
                return self.prove_departure(to, &scope.space);
            }
            let known: std::collections::HashSet<_> = days.into_iter().flat_map(|d| d.1).collect();
            let ops: Vec<_> = self
                .server_ops_signed(&scope.space)
                .into_iter()
                .filter(|s| Self::decode_server_op(&scope.space, s).is_some_and(|o| !known.contains(&o.id)))
                .collect();
            if !ops.is_empty() && self.within_quota(from, 1 << 20) {
                self.send_cards(to, &scope.space, false);
                self.send_server_ops(to, &scope.space, ops, false);
            }
            return;
        }
        let is_dm = scope.space.starts_with('d');
        if self.check_scope(from, &scope).is_err() || self.is_deaf_bot(from, &scope.chan) || !self.grants(from, &scope.chan).has(Permission::ReadHistory) {
            return;
        }
        let days: HashMap<u32, std::collections::HashSet<String>> = days.into_iter().map(|(d, v)| (d, v.into_iter().collect())).collect();
        let me = self.me.clone();
        let missing: Vec<String> = self
            .log(&scope.chan)
            .ops()
            .filter(|o| (!is_dm || o.author == me) && days.get(&day(o.at)).is_some_and(|k| !k.contains(&o.id)))
            .map(|o| o.id.clone())
            .collect();
        let (mut batch, mut refs, mut size) = (Vec::new(), Vec::new(), 0);
        for id in missing {
            let Ok(Some(row)) = self.store.load_channel_op(&scope.chan, &id) else { continue };
            let Some(s) = self.open_op(&row) else { continue };
            if !self.within_quota(from, s.body.len() + s.sig.len()) {
                break; // la suite à la prochaine comparaison
            }
            size += s.body.len() + s.sig.len();
            refs.extend(decode_msg_op(&scope, &s.body).map(|o| text_refs(&o)).unwrap_or_default());
            batch.push(Signed { body: s.body, sig: s.sig });
            if size > BATCH {
                self.send_batch(to, &scope, std::mem::take(&mut batch), std::mem::take(&mut refs), is_dm);
                size = 0;
            }
        }
        if !batch.is_empty() {
            self.send_batch(to, &scope, batch, refs, is_dm);
        }
    }

    fn send_batch(&mut self, to: &str, scope: &Scope, ops: Vec<Signed>, refs: Vec<String>, is_dm: bool) {
        let p = if is_dm {
            AppPayload::DmOps { scope: scope.clone(), ops: ops.into_iter().map(|s| s.body).collect() }
        } else {
            AppPayload::Ops { scope: scope.clone(), ops }
        };
        self.ensure_lease(uid_of(to));
        self.enqueue_with(to, &p, true, None, refs);
    }

    /// Limite ce qu'une personne peut nous faire envoyer sur simple demande (64 Mo par minute).
    pub fn within_quota(&mut self, uid: &str, bytes: usize) -> bool {
        let e = self.served.entry(uid.into()).or_insert_with(|| (std::time::Instant::now(), 0));
        if e.0.elapsed() > std::time::Duration::from_secs(60) {
            *e = (std::time::Instant::now(), 0);
        }
        e.1 += bytes;
        e.1 <= 64 << 20
    }

    // ------------------------------------------------------------ lecture

    pub fn mark_read(&mut self, chan: &str, msg: &str, tell: bool) {
        // Sans message désigné (conversation jamais ouverte ici) : tout est lu.
        let msg = if msg.is_empty() { self.log(chan).last().map(|m| m.id.clone()) } else { self.real_message(chan, msg) };
        let Some(msg) = msg else { return };
        let Some(at) = self.log(chan).get(&msg).map(|m| m.at) else { return };
        let Ok(scope) = self.scope(chan) else { return };
        let old = self.chans.get(chan).map(|r| r.read_at).unwrap_or(0);
        if at <= old {
            return;
        }
        let me = self.me.clone();
        let left = self.log(chan).messages().rev().take_while(|m| m.at > at).filter(|m| m.author != me).count() as u32;
        let r = self.chans.entry(chan.into()).or_insert_with(|| ChanRec { space: scope.space.clone(), ..Default::default() });
        r.read_at = at;
        r.read_id = Some(msg.clone());
        r.unread = left;
        r.mentions = r.mentions.min(left);
        self.save_chan(chan);
        self.emit_space(&scope.space);
        if tell && self.settings.send_read_receipts && scope.space.starts_with(['d', 'g']) {
            for u in self.recipients(chan) {
                self.enqueue(&u, &AppPayload::Read { scope: scope.clone(), msg: msg.clone() }, true, None);
            }
        }
    }

    /// « Marquer comme non lu » : recule le repère juste avant ce message.
    pub fn mark_unread(&mut self, chan: &str, msg: &str) -> Res<()> {
        let at = self.log(chan).get(msg).map(|m| m.at).ok_or(Fail::from("message introuvable"))?;
        let me = self.me.clone();
        let prev = self.log(chan).messages().rev().find(|m| m.at < at).map(|m| (m.at, m.id.clone()));
        let left = self.log(chan).messages().rev().take_while(|m| m.at >= at).filter(|m| m.author != me).count() as u32;
        if let Some(r) = self.chans.get_mut(chan) {
            r.read_at = prev.as_ref().map(|p| p.0).unwrap_or(0);
            r.read_id = prev.map(|p| p.1);
            r.unread = left;
        }
        self.save_chan(chan);
        let (space, _) = self.locate(chan).ok_or(Fail::from("conversation introuvable"))?;
        self.emit_space(&space);
        Ok(())
    }

    pub fn on_read(&mut self, from: &str, scope: &Scope, msg: &str) {
        if self.check_scope(from, scope).is_err() {
            return;
        }
        let Some(at) = self.log(&scope.chan).get(msg).map(|m| m.at) else { return };
        let e = self.read_by.entry(scope.chan.clone()).or_default().entry(from.into()).or_insert(0);
        if at <= *e {
            return;
        }
        let old = std::mem::replace(e, at);
        let me = self.me.clone();
        let ids: Vec<_> = self.log(&scope.chan).messages().rev().take(50).filter(|m| m.author == me && m.at > old && m.at <= at).map(|m| m.id.clone()).collect();
        for id in ids {
            self.delivered.insert(id.clone(), DeliveryState::Read);
            self.emit_message(&scope.chan, &id, false);
        }
    }

    pub fn search(&mut self, q: &SearchQuery) -> Res<Vec<Message>> {
        let needle = fold(q.text.trim());
        let chans: Vec<String> = if let Some(c) = q.scope.channel_id.as_ref().or(q.scope.dm_id.as_ref()) {
            vec![c.clone()]
        } else if let Some(s) = &q.scope.server_id {
            self.chans.iter().filter(|(_, r)| r.space == *s).map(|(c, _)| c.clone()).collect()
        } else {
            self.chans.keys().cloned().collect()
        };
        let chans: Vec<String> = chans.into_iter().filter(|c| !self.is_hidden(c)).collect();
        let (me, now) = (self.me.clone(), self.safe_now());
        let mut hits: Vec<(i64, String, String)> = Vec::new();
        for c in chans {
            if !self.grants(&me, &c).has(Permission::ViewChannel) {
                continue;
            }
            for m in self.log(&c).messages().rev() {
                let in_poll = |p: &crate::channel_log::Poll| std::iter::once(&p.spec.question).chain(&p.spec.options).any(|t| fold(t).contains(&needle));
                let ok = !m.once
                    && q.before.is_none_or(|b| m.at <= b)
                    && (needle.is_empty() || fold(&m.content).contains(&needle) || m.attachments.iter().any(|a| fold(&a.name).contains(&needle)) || m.poll.as_ref().is_some_and(in_poll))
                    && q.from_user_id.as_ref().is_none_or(|u| *u == m.author)
                    && q.has_attachment.is_none_or(|h| h != m.attachments.is_empty())
                    && (!q.pinned_only.unwrap_or(false) || m.pinned)
                    && m.expires_at.is_none_or(|e| e > now);
                if ok {
                    hits.push((m.at, c.clone(), m.id.clone()));
                }
            }
        }
        hits.sort_by(|a, b| b.0.cmp(&a.0));
        hits.truncate(100);
        Ok(hits.into_iter().filter_map(|(_, c, m)| self.view_message(&c, &m)).collect())
    }

    // ------------------------------------------------------------ MP

    pub fn save_dm(&self, id: &str) {
        if let Some(d) = self.dms.get(id) {
            let _ = self.store.put_record("dm", id, d);
        }
    }

    pub fn open_dm(&mut self, uid: &str) -> Res<String> {
        if !self.contacts.contains_key(uid) {
            return Err("personne inconnue".into());
        }
        let id = dm_id(&self.me, uid);
        let ttl = self.settings.default_ephemeral_seconds;
        let d = self.dms.entry(id.clone()).or_insert_with(|| DmRec { peer: uid.into(), open: true, request: false, ephemeral: ttl });
        d.open = true;
        self.save_dm(&id);
        self.chans.entry(id.clone()).or_insert_with(|| ChanRec { space: id.clone(), ..Default::default() });
        self.save_chan(&id);
        Ok(id)
    }

    /// Un MP reçu crée la conversation (en « demande » si la personne n'est pas amie).
    pub fn accept_dm_scope(&mut self, from: &str, scope: &Scope) -> Res<()> {
        let id = dm_id(&self.me, from);
        if scope.space != id {
            return Err("conversation inattendue".into());
        }
        if scope.chan != id && !self.dms.contains_key(&id) {
            return Err("conversation inconnue".into());
        }
        // Un bot d'un de mes serveurs n'est pas un inconnu : un administrateur l'y a mis, et je peux le bloquer.
        let bot = self.is_bot(from);
        if let Some(d) = self.dms.get_mut(&id) {
            if bot && std::mem::take(&mut d.request) {
                self.save_dm(&id);
                self.emit_space(&id);
            }
            return Ok(());
        }
        let friend = self.contacts.get(from).is_some_and(|c| c.rec.rel == Relationship::Friend);
        if !friend {
            match self.settings.allow_message_requests.as_str() {
                "nobody" => return Err("refusé".into()),
                "friends_of_friends" if !self.spaces.values().any(|s| s.log.state().is_member(from)) => return Err("refusé".into()),
                _ => {}
            }
        }
        self.dms.insert(id.clone(), DmRec { peer: from.into(), open: false, request: !friend && !bot, ephemeral: None });
        self.save_dm(&id);
        self.chans.entry(id.clone()).or_insert_with(|| ChanRec { space: id.clone(), ..Default::default() });
        self.keep(from);
        Ok(())
    }

    /// Durée des messages éphémères d'un MP : réglage commun aux deux personnes.
    pub fn set_dm_ephemeral(&mut self, id: &str, sec: Option<u64>) -> Res<()> {
        let d = self.dms.get_mut(id).ok_or(Fail::from("conversation introuvable"))?;
        d.ephemeral = sec.filter(|s| *s > 0);
        let (peer, sec) = (d.peer.clone(), d.ephemeral);
        self.save_dm(id);
        self.emit_space(id);
        self.enqueue(&peer, &AppPayload::DmEphemeral { seconds: sec }, true, None);
        Ok(())
    }

    pub fn is_muted(&self, chan: &str) -> bool {
        self.locate(chan).is_some_and(|(s, p)| self.spaces.get(&s).is_some_and(|x| x.rec.muted.contains(&p) || x.rec.muted.contains(&s)))
    }

    /// Rend muet un salon ou un serveur entier (`id`), pour `seconds` ou jusqu'à ce que je le réactive.
    pub fn set_muted(&mut self, space: &str, id: &str, on: bool, seconds: Option<i64>) {
        let Some(sp) = self.spaces.get_mut(space) else { return };
        if on { sp.rec.muted.insert(id.into()) } else { sp.rec.muted.remove(id) };
        self.save_space(space);
        self.forget_mute(id);
        if let Some(s) = seconds.filter(|s| on && *s > 0) {
            let until = now_ms() + s.min(366 * 86_400) * 1000;
            self.mute_until.insert(id.into(), until);
            let _ = self.store.put_record("mute", id, &until);
        }
        self.emit_space(space);
    }

    pub fn forget_mute(&mut self, id: &str) {
        if self.mute_until.remove(id).is_some() {
            let _ = self.store.delete_record("mute", id);
        }
    }

    /// Réactive ce dont la durée est passée.
    pub fn end_mutes(&mut self, now: i64) {
        let over: Vec<String> = self.mute_until.iter().filter(|(_, t)| **t <= now).map(|(i, _)| i.clone()).collect();
        for id in over {
            match self.spaces.iter().find(|(_, s)| s.rec.muted.contains(&id)).map(|(s, _)| s.clone()) {
                Some(space) => self.set_muted(&space, &id, false, None),
                None => self.forget_mute(&id),
            }
        }
    }
}

/// Dans un fil, c'est « Envoyer des messages dans les fils » qui compte.
fn thread_grants(perms: u64, is_thread: bool) -> Grants {
    if !is_thread {
        return Grants(perms);
    }
    let send = Permission::SendMessages.bit();
    Grants(if perms & Permission::SendInThreads.bit() != 0 { perms | send } else { perms & !send })
}

/// Ce qui est signé : l'opération ET la conversation (sinon un membre pourrait la rejouer ailleurs).
fn scoped(scope: &Scope, body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(body.len() + 100);
    for s in [&scope.space, &scope.chan] {
        v.extend_from_slice(&(s.len() as u32).to_le_bytes());
        v.extend_from_slice(s.as_bytes());
    }
    v.extend_from_slice(body);
    v
}

impl ChanRec {
    /// Ajoute ou retire une opération du résumé.
    pub fn toggle(&mut self, op_id: &str, at: i64, add: bool) {
        let e = self.digest.entry(day(at)).or_default();
        e.0 = if add { e.0 + 1 } else { e.0.saturating_sub(1) };
        e.1 ^= id_hash(op_id);
        if e.0 == 0 {
            self.digest.remove(&day(at));
        }
    }
}

pub(super) fn wire_digest(r: &ChanRec) -> Digest {
    r.digest.iter().map(|(d, (n, h))| (*d, *n, h.to_le_bytes())).collect()
}

pub fn server_digest<'a>(ids: impl Iterator<Item = &'a String>) -> Digest {
    let (n, h) = ids.fold((0u32, 0u64), |(n, h), id| (n + 1, h ^ id_hash(id)));
    vec![(0, n, h.to_le_bytes())]
}

/// Messages dont cette opération contient le texte.
pub fn text_refs(op: &MsgOp) -> Vec<String> {
    match &op.kind {
        MsgOpKind::Post { .. } => vec![op.id.clone()],
        MsgOpKind::Edit { msg, .. } => vec![msg.clone()],
        _ => Vec::new(),
    }
}

fn ends_membership(o: &crate::server_state::ServerOp, uid: &str) -> bool {
    use crate::server_state::ServerOpKind::*;
    match &o.kind {
        Kick { user, .. } | Ban { user, .. } => user == uid,
        DeleteServer => true,
        _ => false,
    }
}

/// Texte comparable : sans majuscules ni accents (« Été » se trouve en tapant « ete »).
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        out.push(match c {
            '\u{300}'..='\u{36f}' => continue, // accent écrit à part
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'ď' | 'đ' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
            'ğ' => 'g',
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => 'i',
            'ł' | 'ľ' | 'ĺ' => 'l',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
            'ř' | 'ŕ' => 'r',
            'ś' | 'š' | 'ş' | 'ș' => 's',
            'ť' | 'ţ' | 'ț' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            '’' => '\'',
            'œ' | 'æ' | 'ß' => {
                out.push_str(if c == 'œ' { "oe" } else if c == 'æ' { "ae" } else { "ss" });
                continue;
            }
            c => c,
        });
    }
    out
}

/// Mentions `<@id>` et @everyone / @here d'un texte.
pub fn parse_mentions(s: &str) -> (Vec<String>, bool) {
    let mut v: Vec<String> = s
        .split("<@")
        .skip(1)
        .filter_map(|p| p.split_once('>'))
        .map(|(id, _)| id.to_string())
        .filter(|id| id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit()))
        .collect();
    v.sort();
    v.dedup();
    v.truncate(50);
    (v, s.contains("@everyone") || s.contains("@here"))
}
