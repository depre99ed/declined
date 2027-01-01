//! Invitations, amis, profil, présence — et le tri de tout ce qui arrive.

use declined_crypto::{Invite, InviteTarget, LeaseGrant, LeaseRevocation, WipeOrder};
use declined_proto::wire::*;
use declined_proto::{decode, encode};

use super::chat::PastStates;
use super::devices::{device_addr, Shown};
use super::state::*;
use crate::ids;
use crate::model::*;
use crate::net::NodeId;
use crate::server_state::ServerOpKind;

/// Refus temporaire : l'expéditeur garde son message.
pub const LATER: &str = "plus tard";

/// Ce que lit la personne dont le code n'est pas accepté.
pub fn refusal(r: &InviteResult) -> &'static str {
    match r {
        InviteResult::Used => "invite_used",
        InviteResult::Expired => "invite_expired",
        InviteResult::Banned => "invite_banned",
        InviteResult::Ok { .. } | InviteResult::Unknown => "invite_dead",
    }
}

/// Ordre des états sur le réseau.
const STATUS: [Status; 5] = [Status::Online, Status::Idle, Status::Dnd, Status::Invisible, Status::Offline];


impl State {
    // ------------------------------------------------------------ invitations

    pub fn create_invite(&mut self, node: [u8; 32], max_uses: u32, expires_in: Option<u64>, server: Option<(String, Option<String>)>) -> Res<crate::model::Invite> {
        if self.bots.serving {
            // Tout membre en a souvent le droit ; un bot ne fait entrer personne.
            return Err("Un bot n'invite personne.".into());
        }
        let target = match &server {
            None => InviteTarget::Friend,
            Some((s, _)) => {
                if !self.spaces.get(s).is_some_and(|x| x.log.state().has(&self.me, Permission::CreateInvite)) {
                    return Err("Tu n'as pas la permission de créer une invitation.".into());
                }
                InviteTarget::Server(hex::decode(&s[1..]).ok().and_then(|b| b.try_into().ok()).ok_or(Fail::from("serveur"))?)
            }
        };
        let mut relays: Vec<String> = self.relays.iter().map(|r| r.desc.clone()).take(2).collect();
        // Sans relais, on donne l'adresse sur le réseau local : utile entre PC de la même maison.
        relays.extend(self.direct.iter().take(4 - relays.len()).map(|d| format!("direct:{d}")));
        let expires = expires_in.map(|s| now_ms() as u64 / 1000 + s.max(60)).unwrap_or(0);
        let inv = Invite::new(&self.identity.public(), node, relays, expires, max_uses.min(u16::MAX as u32) as u16, target);
        inv.try_encode()?;
        let rec = InviteRec { invite: inv.clone(), uses: Default::default(), revoked: false, created_at: now_ms(), channel: server.and_then(|s| s.1) };
        self.save_invite(&inv.id(), &rec);
        self.wake.notify_one(); // un ancien ami peut revenir avec ce code
        let v = self.view_invite(&rec);
        self.invites.insert(inv.id(), rec);
        Ok(v)
    }

    pub fn save_invite(&self, id: &[u8; 16], r: &InviteRec) {
        let _ = self.store.put_record("invite", &hex::encode(id), r);
    }

    /// Vérifie une preuve d'invitation. `Ok(None)` : valable ; sinon la raison du refus.
    fn check_invite(&self, id: &[u8; 16], from: &str, proof: &[u8; 32]) -> Result<&InviteRec, InviteResult> {
        let r = self.invites.get(id).filter(|r| !r.revoked).ok_or(InviteResult::Unknown)?;
        let who = self.identity_of(from).ok_or(InviteResult::Unknown)?;
        r.invite.verify_request(&who, proof).map_err(|_| InviteResult::Unknown)?;
        if r.invite.is_expired(now_ms() as u64 / 1000) {
            return Err(InviteResult::Expired);
        }
        // Déjà refusée avec ce code : il ne me relance pas.
        if self.declined.contains(&(*id, from.to_string())) {
            return Err(InviteResult::Used);
        }
        if r.invite.max_uses != 0 && r.uses.len() >= r.invite.max_uses as usize && !r.uses.contains(from) {
            return Err(InviteResult::Used);
        }
        Ok(r)
    }

    fn on_invite_open(&mut self, from: &str, id: [u8; 16], proof: [u8; 32]) {
        if self.check_invite(&id, from, &proof).is_ok() {
            self.greet(from);
        }
        let result = match self.check_invite(&id, from, &proof).and_then(|r| self.may_enter(&r.invite, from).map(|_| r)) {
            Err(e) => e,
            Ok(r) => InviteResult::Ok {
                server: match r.invite.target {
                    InviteTarget::Friend => None,
                    InviteTarget::Server(b) => {
                        let sid = format!("s{}", hex::encode(b));
                        self.spaces.get(&sid).map(|s| {
                            let st = s.log.state();
                            ServerCard {
                                id: sid,
                                name: st.name.clone(),
                                icon: st.icon_blob.as_ref().and_then(|h| hex::decode(h).ok()).and_then(|h| h.try_into().ok()),
                                member_count: st.members.len() as u32,
                            }
                        })
                    }
                },
            },
        };
        self.enqueue_any(from, &AppPayload::InviteInfo { invite: id, result });
    }

    /// Ce serveur laissera-t-il entrer cette personne ? Mieux vaut le lui dire avant qu'elle compare les mots.
    fn may_enter(&self, i: &Invite, from: &str) -> Result<(), InviteResult> {
        let InviteTarget::Server(b) = i.target else { return Ok(()) };
        let Some(st) = self.spaces.get(&format!("s{}", hex::encode(b))).map(|s| s.log.state()) else { return Err(InviteResult::Unknown) };
        if st.bans.contains_key(from) {
            return Err(InviteResult::Banned);
        }
        // Expulsée après être entrée avec ce code, ou je n'ai plus le droit d'inviter.
        let spent = st.used_invites.contains(&format!("{}:{from}", hex::encode(i.id())));
        if !st.is_member(from) && (spent || !st.has(&self.me, Permission::CreateInvite)) { Err(InviteResult::Unknown) } else { Ok(()) }
    }

    /// Retient les codes d'ami présentés par une personne que je refuse.
    pub fn decline_invites(&mut self, uid: &str) {
        let ids: Vec<[u8; 16]> = self.invites.iter().filter(|(_, r)| r.invite.target == InviteTarget::Friend && r.uses.contains(uid)).map(|(i, _)| *i).collect();
        for i in ids {
            if self.declined.insert((i, uid.into())) {
                let _ = self.store.put_record("declined", &format!("{}/{uid}", hex::encode(i)), &true);
            }
        }
    }

    /// Comme `enqueue`, mais pour un inconnu de passage (jamais écrit sur le disque).
    pub fn enqueue_any(&mut self, uid: &str, p: &AppPayload) {
        self.enqueue(uid, p, true, None);
    }

    /// À l'appareil qui a fait le code : les autres appareils de cette personne ne le connaissent pas.
    pub fn enqueue_inviter(&mut self, uid: &str, i: &Invite, p: &AppPayload) {
        let to = if self.contacts.get(uid).is_some_and(|c| c.has_device(&i.node_id)) { device_addr(uid, &i.node_id) } else { uid.into() };
        self.enqueue(&to, p, true, None);
    }

    fn use_invite(&mut self, id: &[u8; 16], uid: &str) {
        if let Some(r) = self.invites.get_mut(id) {
            r.uses.insert(uid.into());
            let r = r.clone();
            self.save_invite(id, &r);
        }
    }

    // ------------------------------------------------------------ amis

    pub fn words(&self, uid: &str) -> Res<Vec<String>> {
        // Toujours les deux appareils principaux : en ajouter un ne change pas les mots.
        let (other, node) = self.contacts.get(uid).map(|c| (c.identity.clone(), c.node)).ok_or(Fail::from("personne inconnue"))?;
        Ok(declined_crypto::words::verification_words((&self.identity.public(), &self.main_node()), (&other, &node)).into_iter().map(String::from).collect())
    }

    pub fn set_rel(&mut self, uid: &str, rel: Relationship) {
        let old = self.contacts.get(uid).map(|c| c.rec.rel);
        if let Some(c) = self.contacts.get_mut(uid) {
            c.transient = false;
            if rel == Relationship::Friend && c.rec.rel != Relationship::Friend {
                c.rec.since = Some(now_ms());
            }
            c.rec.rel = rel;
        }
        if let Some(old) = old {
            self.rel_changed(uid, old);
        }
        self.keep(uid);
        self.emit_user(uid);
    }

    pub fn send_friend_request(&mut self, uid: &str, invite: &Invite) -> Res<()> {
        let rel = self.contacts.get(uid).map(|c| c.rec.rel).ok_or(Fail::from("personne inconnue"))?;
        if rel == Relationship::Friend {
            return Err("Vous êtes déjà amis.".into());
        }
        let proof = invite.request_proof(&self.identity.public());
        self.set_rel(uid, Relationship::PendingOut);
        if let Some(c) = self.contacts.get_mut(uid) {
            c.rec.invite = Some((invite.id(), proof));
        }
        self.save_contact(uid);
        self.greet(uid);
        self.enqueue_inviter(uid, invite, &AppPayload::FriendRequest { invite: invite.id(), proof });
        Ok(())
    }

    pub fn become_friends(&mut self, uid: &str) {
        self.set_rel(uid, Relationship::Friend);
        // Un ancien « je te retire », jamais accusé, ne doit pas repartir après coup.
        for k in self.queues(uid) {
            self.drop_class(&k, 0);
        }
        // La conversation existe dès maintenant (fermée tant que personne n'écrit) : on peut
        // recevoir un appel ou un message sans l'avoir ouverte.
        let dm = dm_id(&self.me, uid);
        let ephemeral = self.settings.default_ephemeral_seconds;
        self.dms.entry(dm.clone()).or_insert_with(|| DmRec { peer: uid.into(), open: false, request: false, ephemeral }).request = false;
        self.save_dm(&dm);
        self.chans.entry(dm.clone()).or_insert_with(|| ChanRec { space: dm.clone(), ..Default::default() });
        self.save_chan(&dm);
        self.emit_space(&dm);
        self.greet(uid);
        self.ensure_lease(uid);
        self.share_mailbox(uid);
        self.send_presence(uid);
    }

    // ------------------------------------------------------------ présence

    /// Cet appareil ne sait pas encore où me laisser des messages.
    fn needs_mailbox(&self, uid: &str, node: &NodeId) -> bool {
        let token = |c: &Contact| if c.node == *node { c.rec.my_token } else { c.peer.device(node).and_then(|d| d.my_token) };
        self.relays.iter().any(|r| r.mailbox.is_some()) && self.contacts.get(uid).is_some_and(|c| !c.transient && c.has_device(node) && token(c).is_none())
    }

    pub fn send_presence(&mut self, uid: &str) {
        self.send_presence_to(uid, uid);
    }

    /// `to` : tous ses appareils, ou un seul.
    fn send_presence_to(&mut self, uid: &str, to: &str) {
        let hide = !self.settings.share_presence;
        // « Invisible » part comme « hors ligne » : même une appli modifiée ne voit pas la différence.
        let hide = hide || self.status == Status::Invisible;
        let status = if hide { 4 } else { STATUS.iter().position(|s| *s == self.status).unwrap_or(0) as u8 };
        let custom = if hide { None } else { self.custom.as_ref().and_then(|c| encode(c).ok()) };
        // Un logiciel d'enregistrement ne regarde que les gens avec qui je suis en appel.
        let recording = !self.recorders.is_empty() && self.call_peers().iter().any(|u| u == uid);
        // Le mode fantôme se propose à mes amis, jamais aux autres, et « Invisible » ne laisse rien paraître.
        let friend = self.contacts.get(uid).is_some_and(|c| c.rec.rel == Relationship::Friend);
        let ghost = self.settings.ghost_mode && friend && self.status != Status::Invisible;
        self.enqueue(to, &AppPayload::Presence { status, custom, recording, ghost }, false, None);
    }

    pub fn broadcast_presence(&mut self) {
        for u in self.everyone() {
            self.send_presence(&u);
        }
    }

    /// Un appareil de cette personne vient de se relier.
    pub fn on_connected(&mut self, uid: &str, node: NodeId) {
        if uid == self.me {
            return self.on_own_connected(node);
        }
        let Some(c) = self.contacts.get_mut(uid) else { return };
        let fresh = c.up.insert(node) && c.up.len() == 1;
        if fresh && c.shown.is_empty() {
            c.online = true; // sa présence suit, ce qu'on savait d'elle reste affiché en attendant
        } else {
            c.merge_presence();
        }
        if c.rec.rel == Relationship::Blocked {
            return;
        }
        let (key, to) = (self.queue_key(uid, &node), device_addr(uid, &node));
        if self.parted(uid) {
            // Un ancien ami qui frappe n'apprend rien de moi ; ce que j'ai à lui remettre part quand même.
            self.dirty.insert(key);
            self.wake.notify_one();
            return;
        }
        self.greet(uid);
        self.send_presence_to(uid, &to);
        self.ensure_lease(uid);
        if self.needs_mailbox(uid, &node) {
            self.share_mailbox(uid);
        }
        self.offer_sync(&to);
        self.ask_missing_blobs(&to);
        self.voice_connected(uid, &to);
        // Les dépôts non accusés repartiront en direct si l'accusé ne vient pas.
        self.recheck.insert(key.clone(), std::time::Instant::now());
        self.dirty.insert(key);
        self.wake.notify_one();
        self.emit_user(uid);
    }

    /// Images et sons de nos serveurs annoncés pendant que personne ne pouvait me les donner.
    fn ask_missing_blobs(&mut self, to: &str) {
        let uid = super::devices::uid_of(to);
        let missing: std::collections::BTreeSet<AssetHash> = self
            .spaces
            .values()
            .map(|s| s.log.state())
            .filter(|st| st.is_member(uid))
            .flat_map(|st| st.blobs())
            .filter_map(|h| hex::decode(h).ok()?.try_into().ok())
            .filter(|h| !self.assets.contains(h))
            .collect();
        if !missing.is_empty() {
            self.enqueue(to, &AppPayload::AssetRequest(missing.into_iter().take(64).collect()), false, None);
        }
    }

    pub fn on_disconnected(&mut self, uid: &str, node: &NodeId) {
        if uid == self.me {
            self.own_voice_gone(node);
            return self.emit(CoreEvent::DevicesChanged);
        }
        let Some(c) = self.contacts.get_mut(uid) else { return };
        c.up.remove(node);
        c.merge_presence();
        self.voice_device_gone(uid, node);
        self.emit_user(uid);
    }

    // ------------------------------------------------------------ tri

    /// Traite un message déchiffré. L'identité de `from` est prouvée par la session, et l'appareil `via`
    /// par la liaison (ou par le jeton de ma boîte aux lettres, donné à lui seul).
    pub fn handle(&mut self, from: &str, via: NodeId, bytes: &[u8]) -> Res<()> {
        let mut p: AppPayload = decode(bytes)?;
        if from == self.me {
            return self.handle_own(via, p);
        }
        let mut dated = None;
        if let AppPayload::Dated { n, what } = &p {
            let inner: AppPayload = decode(what)?;
            dated = Some((state_class(&inner).ok_or(Fail::from("commande"))?, *n));
            p = inner;
        }
        if let AppPayload::Hello { card, build } = &p {
            // Se présenter ne suffit pas à devenir un contact : une inconnue le reste.
            let transient = self.contacts.get(from).is_none_or(|c| c.transient);
            self.learn_card(card, Some(from), transient, Some(via))?;
            let official = super::check_build(build);
            let c = self.contacts.get_mut(from).ok_or(Fail::from("inconnu"))?;
            c.rec.official = official;
            c.rec.version = build.version.chars().filter(|c| c.is_ascii_graphic()).take(40).collect();
            let arrived = !c.up.contains(&via) && self.online_nodes.contains(&via);
            self.save_contact(from);
            if arrived {
                self.on_connected(from, via);
            }
            self.emit_user(from);
            self.contact_changed(from);
            return Ok(());
        }
        let Some(c) = self.contacts.get(from) else { return Err("inconnu".into()) };
        let (rel, transient, changed) = (c.rec.rel, c.transient, c.rec.key_changed);
        // Un appareil que ni sa carte ni sa liste ne nomment : clé d'identité volée, ou appareil trop neuf
        // pour moi. Rien n'est traité, même un ordre d'effacement ; s'il est légitime, il réessaiera.
        if !c.has_device(&via) {
            if c.rec.rel == Relationship::Blocked {
                self.note_stray(from, via);
            }
            return Err(Fail(LATER.into()));
        }
        let main = c.node == via;
        let back = device_addr(from, &via);
        let urgent = matches!(p, AppPayload::Wipe(_) | AppPayload::LeaseRevocation(_));
        if rel == Relationship::Blocked && !urgent {
            return Ok(());
        }
        // Nouvel appareil pas encore revérifié : peut-être une identité volée. Rien ne passe,
        // dans aucun sens, tant que les mots n'ont pas été comparés.
        if changed && !urgent {
            return Err(Fail(LATER.into()));
        }
        // Un inconnu ne peut que présenter une invitation (ou y répondre).
        if transient
            && !matches!(
                p,
                AppPayload::InviteOpen { .. } | AppPayload::InviteInfo { .. } | AppPayload::FriendRequest { .. } | AppPayload::ServerJoin { .. } | AppPayload::AssetRequest(_) | AppPayload::Asset(_) | AppPayload::ListSeen(_)
            )
        {
            return Err("inconnu".into());
        }
        let Some(p) = self.let_through(from, p) else { return Ok(()) };
        if let (Some((k, n)), Some(c)) = (dated, self.contacts.get_mut(from)) {
            // L'amitié et la durée des éphémères sont à la personne ; la boîte aux lettres, à chaque appareil.
            let seen = match c.peer.device_mut(&via).filter(|_| k == 2 && !main) {
                Some(d) => &mut d.seen_mailbox,
                None => &mut c.rec.seen_state[k as usize],
            };
            if n <= *seen {
                return Ok(()); // une plus récente est déjà passée
            }
            *seen = n;
            self.save_contact(from);
            self.save_peer(from);
        }
        let mut cache = PastStates::new();
        match p {
            AppPayload::Hello { .. } | AppPayload::Dated { .. } | AppPayload::Own(_) => return Err("commande".into()),
            AppPayload::Bot(b) => self.on_bot(&back, &b)?,
            AppPayload::Device(h) => self.on_device(from, via, h)?,
            AppPayload::ListSeen(v) if main => self.on_list_seen(from, v),
            AppPayload::ListSeen(_) => {}
            // Seul mon appareil principal fait des codes, donc lui seul sait lesquels valent : un appareil ajouté se
            // tait, sinon son « code inconnu » arriverait avant la vraie réponse.
            AppPayload::InviteOpen { .. } | AppPayload::ServerJoin { .. } if !self.is_main() => {}
            AppPayload::FriendRequest { .. } if !self.is_main() && rel != Relationship::Friend => {}
            AppPayload::InviteOpen { invite, proof } => {
                // Qui ouvre un code n'a peut-être que mes clés, même si je m'étais déjà présenté : je recommence.
                self.regreet(from, &via);
                self.on_invite_open(from, invite, proof)
            }
            AppPayload::InviteInfo { invite, result } => {
                if let Some(w) = self.invite_waiters.remove(&invite) {
                    let _ = w.send(result);
                } else if !matches!(result, InviteResult::Ok { .. }) && self.joining.values().any(|u| u == from) {
                    // Réponse tardive : l'écran n'attend plus, il faut quand même le dire.
                    self.joining.retain(|_, u| u != from);
                    self.toast("warning", if result == InviteResult::Banned { "Tu as été banni du serveur que tu voulais rejoindre." } else { "Le code du serveur que tu voulais rejoindre ne marche plus. Demandes-en un nouveau." });
                }
            }
            AppPayload::FriendRequest { invite, proof } => {
                if rel == Relationship::Friend {
                    self.enqueue(from, &AppPayload::FriendAccept, true, None);
                    return Ok(());
                }
                match self.check_invite(&invite, from, &proof) {
                    Err(e) => {
                        if e == InviteResult::Used && !self.declined.contains(&(invite, from.to_string())) {
                            self.toast("warning", "Quelqu'un a présenté un code d'invitation déjà utilisé. Si tu l'avais donné à une seule personne, le code a pu être intercepté.");
                        }
                        self.enqueue_any(from, &AppPayload::InviteInfo { invite, result: e });
                    }
                    Ok(_) => {
                        self.use_invite(&invite, from);
                        if rel == Relationship::PendingOut {
                            self.become_friends(from);
                            self.enqueue(from, &AppPayload::FriendAccept, true, None);
                        } else {
                            self.set_rel(from, Relationship::PendingIn);
                            self.greet(from);
                            self.notify_friend(from, "t'a envoyé une demande d'ami");
                        }
                    }
                }
            }
            AppPayload::FriendAccept if rel == Relationship::PendingOut => {
                self.become_friends(from);
                self.notify_friend(from, "a accepté ta demande d'ami");
            }
            AppPayload::FriendDecline if rel == Relationship::PendingOut => self.set_rel(from, Relationship::None),
            AppPayload::FriendRemove if matches!(rel, Relationship::Friend | Relationship::PendingIn) => self.set_rel(from, Relationship::None),
            AppPayload::FriendAccept | AppPayload::FriendDecline | AppPayload::FriendRemove => {}
            // Seulement sans boîte à moi, et jamais après avoir retiré celle qu'on m'avait offerte.
            AppPayload::RelayGift(t) => {
                let refused = self.store.get::<bool>("no_gift").ok().flatten().unwrap_or(false);
                // D'un ami, ou sur un relais que j'utilise déjà (celui de qui m'a invité sur un serveur).
                // Un relais que sa carte annonce déjà : on ne me fait pas contacter n'importe quelle adresse.
                let known = t.parse::<declined_relay::common::PairingTicket>().is_ok_and(|t| {
                    self.contacts.get(from).is_some_and(|c| c.card.relays.iter().any(|r| crate::net::RelayDesc::parse(r).is_some_and(|d| d.same(&crate::net::RelayDesc { url: t.relay_url.clone(), token: None, onion: t.onion.clone() }))))
                });
                if t.len() < 1_000 && known && !refused && (rel == Relationship::Friend || self.relays.iter().any(|r| t.contains(&super::mailbox::url_of(&r.desc)))) && !self.has_own_mailbox() && self.shares_relay_with(from) {
                    self.gift = Some((from.into(), t));
                }
            }
            AppPayload::Mailbox(a) => {
                if let Some(c) = self.contacts.get_mut(from) {
                    match c.peer.device_mut(&via).filter(|_| !main) {
                        Some(d) => d.mailbox = a,
                        None => c.rec.mailbox = a,
                    }
                }
                self.save_contact(from);
                self.save_peer(from);
            }
            AppPayload::Presence { status, custom, recording, ghost } => {
                let custom = custom.and_then(|b| decode::<CustomStatus>(&b).ok()).filter(|c| c.text.chars().count() <= 128 && ids::clean_text(&c.text));
                if let Some(c) = self.contacts.get_mut(from).filter(|c| c.up.contains(&via)) {
                    let status = STATUS.get(status as usize).copied().unwrap_or(Status::Offline);
                    c.shown.insert(via, Shown { status, custom, recording, ghost });
                    c.merge_presence();
                }
                self.emit_user(from);
            }
            AppPayload::Typing { scope } => {
                self.check_scope(from, &scope)?;
                if !self.grants(from, &scope.chan).has(Permission::SendMessages) {
                    return Err("ne peut pas écrire".into());
                }
                self.emit(CoreEvent::Typing { channel_id: scope.chan, user_id: from.into(), until: now_ms() + 8_000 });
            }
            AppPayload::Read { scope, msg } => self.on_read(from, &scope, &msg),
            AppPayload::Opened { scope, msg } => {
                self.check_scope(from, &scope)?;
                self.on_opened(from, &scope, &msg);
            }
            AppPayload::EnvelopeAck(ids) => self.envelope_acked(&self.queue_key(from, &via), &ids),
            AppPayload::DmOps { scope, ops } => {
                self.accept_dm_scope(from, &scope)?;
                self.check_scope(from, &scope)?;
                self.take_ops(from, &scope, ops.into_iter().map(|body| Signed { body, sig: Vec::new() }).collect(), &mut cache);
            }
            AppPayload::DmEphemeral { seconds } => {
                let id = dm_id(&self.me, from);
                if let Some(d) = self.dms.get_mut(&id) {
                    d.ephemeral = seconds.filter(|s| *s > 0);
                    self.save_dm(&id);
                    self.emit_space(&id);
                }
            }
            AppPayload::Ops { scope, ops } => {
                if scope.space.starts_with('d') {
                    return Err("refusé".into());
                }
                self.check_scope(from, &scope)?;
                self.take_ops(from, &scope, ops, &mut cache);
            }
            AppPayload::ServerOps { server, ops } => self.on_server_ops(from, &server, ops)?,
            AppPayload::Cards { server, cards } => self.on_cards(from, &server, cards)?,
            AppPayload::CardRequest { server, users } => {
                let Some(st) = self.spaces.get(&server).map(|s| s.log.state()).filter(|s| s.is_member(from)) else { return Ok(()) };
                let cards: Vec<_> = users
                    .iter()
                    .take(100)
                    .filter(|u| st.is_member(u) || st.former.contains(*u))
                    .filter_map(|u| self.card_to_share(u))
                    .collect();
                if !cards.is_empty() && self.within_quota(from, cards.len() * 40_000) {
                    self.enqueue(&back, &AppPayload::Cards { server, cards }, false, None);
                }
            }
            AppPayload::ServerJoin { invite, proof } => self.on_server_join(from, invite, proof),
            AppPayload::SyncDigest { scope, digest } => self.on_digest(&back, scope, digest),
            AppPayload::SyncHave { scope, days } => self.on_have(&back, scope, days),
            AppPayload::AssetRequest(hashes) => {
                for h in hashes.iter().take(64) {
                    let stored = self.store.get_record::<Vec<u8>>("asset", &hex::encode(h)).ok().flatten();
                    let Some(b) = stored.or_else(|| self.serve_my_sound(from, h)) else { continue };
                    if !self.within_quota(from, b.len()) {
                        break;
                    }
                    // Un inconnu n'est « en ligne » pour nous qu'une fois présenté.
                    self.enqueue(&back, &AppPayload::Asset(b), transient, None);
                }
            }
            AppPayload::Asset(bytes) => {
                let h = *blake3::hash(&bytes).as_bytes();
                if !self.sound_arrived(from, &h, &bytes) {
                    self.take_asset(&bytes)?;
                }
            }
            AppPayload::LeaseGrant(b) => {
                let g: LeaseGrant = decode(&b)?;
                self.on_lease(from, g)?;
            }
            AppPayload::LeaseRevocation(b) => {
                let r: LeaseRevocation = decode(&b)?;
                self.on_revocation(from, &r)?;
            }
            AppPayload::Wipe(b) => {
                let w: WipeOrder = decode(&b)?;
                self.on_wipe(from, &w)?;
            }
            AppPayload::Voice { scope, msg } => self.on_voice(from, via, scope, msg),
            AppPayload::FileInMailbox { file, blob, size } => self.on_file_in_mailbox(from, &file, blob, size),
        }
        Ok(())
    }

    fn take_ops(&mut self, from: &str, scope: &Scope, ops: Vec<Signed>, cache: &mut PastStates) {
        for s in ops {
            if let Err(e) = self.ingest(from, scope, &s, cache) {
                tracing::debug!("opération refusée : {e}");
            }
        }
    }

    fn on_server_join(&mut self, from: &str, invite: [u8; 16], proof: [u8; 32]) {
        let target = match self.check_invite(&invite, from, &proof) {
            Ok(r) => r.invite.target,
            Err(result) => return self.enqueue_any(from, &AppPayload::InviteInfo { invite, result }),
        };
        let InviteTarget::Server(b) = target else { return };
        let sid = format!("s{}", hex::encode(b));
        let member = self.spaces.get(&sid).is_some_and(|s| s.log.state().is_member(from));
        let bot = if member { Ok(None) } else { self.expect_bot(&invite, &sid, from) };
        let bot = match bot {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!("bot refusé : {e}");
                return self.enqueue_any(from, &AppPayload::InviteInfo { invite, result: InviteResult::Unknown });
            }
        };
        if !member {
            if let Err(e) = self.server_op(&sid, ServerOpKind::AddMember { user: from.into(), invite_code_hash: hex::encode(invite) }) {
                tracing::info!("arrivée refusée : {e}");
                let banned = self.spaces.get(&sid).is_some_and(|s| s.log.state().bans.contains_key(from));
                return self.enqueue_any(from, &AppPayload::InviteInfo { invite, result: if banned { InviteResult::Banned } else { InviteResult::Unknown } });
            }
        }
        self.keep(from);
        self.use_invite(&invite, from);
        if let Some(rights) = bot {
            if let Err(e) = self.settle_bot(&sid, from, rights) {
                self.emit(CoreEvent::Toast { level: "warning".into(), text: format!("Le bot est entré, mais sans ses droits : {e}") });
            }
        }
        self.greet(from);
        self.welcome(from, &sid);
        self.send_presence(from); // sinon chacun voit l'autre hors ligne jusqu'à la prochaine connexion
        self.voice_connected(from, from);
    }

    /// Range une image attendue.
    pub(super) fn take_asset(&mut self, bytes: &[u8]) -> Res<()> {
        let h = *blake3::hash(bytes).as_bytes();
        if self.wants_asset(&h) {
            self.add_asset(bytes)?;
            self.asset_arrived(&h);
        }
        Ok(())
    }

    fn wants_asset(&self, h: &AssetHash) -> bool {
        if self.assets.contains(h) {
            return false;
        }
        let hx = hex::encode(h);
        self.preview_assets.contains(h)
            || self.is_hook_face(h)
            || self.account.is_some() && profile_assets(&self.profile).contains(h)
            || self.contacts.values().any(|c| profile_assets(&c.card.profile).contains(h))
            || self.spaces.values().any(|s| s.log.state().blobs().any(|b| *b == hx))
    }

    fn asset_arrived(&mut self, h: &AssetHash) {
        let hx = hex::encode(h);
        let users: Vec<_> = self.contacts.iter().filter(|(_, c)| profile_assets(&c.card.profile).contains(h)).map(|(u, _)| u.clone()).collect();
        for u in users {
            self.emit_user(&u);
        }
        if profile_assets(&self.profile).contains(h) {
            self.emit_me();
        }
        self.hook_face_arrived(h);
        let spaces: Vec<_> = self
            .spaces
            .iter()
            .filter(|(_, s)| s.log.state().blobs().any(|b| *b == hx))
            .map(|(i, _)| i.clone())
            .collect();
        for s in spaces {
            self.emit_space(&s);
        }
    }

    // ------------------------------------------------------------ boîte aux lettres

    /// Ma propre boîte, vue comme un de mes contacts la voit (pour y déposer de fausses enveloppes).
    pub fn my_mailbox(&self) -> Option<MailboxAddress> {
        let m = self.relays.iter().find_map(|r| r.mailbox.clone())?;
        let own = self.account.iter().flat_map(|a| &a.others).find_map(|d| d.my_token);
        let secret = self.contacts.values().find_map(|c| c.rec.my_token).or(own)?;
        Some(MailboxAddress { relay: m.relay, relay_node_id: m.node, mailbox_id: m.mailbox, secret })
    }

    /// Ami, ou membre d'un serveur ou d'un groupe avec moi.
    pub fn shares_relay_with(&self, uid: &str) -> bool {
        self.contacts.get(uid).is_some_and(|c| c.rec.rel == Relationship::Friend || c.rec.rel != Relationship::Blocked && self.spaces.values().any(|s| s.log.state().members.contains_key(uid)))
    }

    /// Ma boîte a disparu, ou change : les jetons d'avant ne valent plus rien. Chacun l'apprend, mes appareils compris.
    pub fn renew_all_tokens(&mut self) {
        for u in self.everyone() {
            self.forget_tokens(&u);
            self.share_mailbox(&u);
        }
        self.share_own_mailboxes();
    }

    /// Donne (ou retire) à une personne l'adresse de ma boîte aux lettres. Chacun de ses appareils a son
    /// propre jeton : il prouve de quel appareil vient un dépôt.
    pub fn share_mailbox(&mut self, uid: &str) {
        if !self.is_known_by(uid) {
            return; // il ne connaît que l'appareil principal, qui a sa propre boîte
        }
        let mine = self.relays.iter().find_map(|r| r.mailbox.clone());
        let Some(c) = self.contacts.get_mut(uid) else { return };
        let main = c.node;
        let mut out = Vec::new();
        let addr = |slot: &mut Option<[u8; 32]>| {
            mine.as_ref().map(|m| {
                let secret = *slot.get_or_insert_with(declined_relay::common::new_token);
                MailboxAddress { relay: m.relay.clone(), relay_node_id: m.node, mailbox_id: m.mailbox, secret }
            })
        };
        out.push((main, addr(&mut c.rec.my_token)));
        for d in c.peer.devices.iter_mut().filter(|d| d.hello.is_some()) {
            out.push((d.node, addr(&mut d.my_token)));
        }
        self.save_contact(uid);
        self.save_peer(uid);
        self.tokens_dirty = true;
        for (n, a) in out {
            self.enqueue(&device_addr(uid, &n), &AppPayload::Mailbox(a), true, None);
        }
    }

    /// Reprend tous les jetons donnés à cette personne.
    pub fn forget_tokens(&mut self, uid: &str) {
        if let Some(c) = self.contacts.get_mut(uid) {
            c.rec.my_token = None;
            c.peer.devices.iter_mut().for_each(|d| d.my_token = None);
        }
        self.save_contact(uid);
        self.save_peer(uid);
        self.tokens_dirty = true;
    }

    /// Vide toutes les files d'une personne.
    pub fn forget_queues(&mut self, uid: &str) {
        for k in self.outbox.keys().filter(|k| super::devices::uid_of(k) == uid).cloned().collect::<Vec<_>>() {
            self.purge_outbox(&k);
        }
    }
}
