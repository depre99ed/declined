//! Serveurs et groupes privés : opérations signées, arrivée et départ de membres.

use std::collections::BTreeSet;

use declined_crypto::HybridSignature;
use declined_proto::encode;
use declined_proto::wire::*;

use super::state::*;
use crate::ids;
use crate::model::*;
use crate::server_state::{ServerLog, ServerOp, ServerOpKind, WireOverwrite, MAX_GROUP, MAX_OVERWRITES, MAX_ROLES};

fn signed_bytes(space: &str, body: &[u8]) -> Vec<u8> {
    let mut v = (space.len() as u32).to_le_bytes().to_vec();
    v.extend_from_slice(space.as_bytes());
    v.extend_from_slice(b"/journal/");
    v.extend_from_slice(body);
    v
}

/// Bornes de tout ce qu'une opération peut contenir. Hors de là, elle n'existe pas.
fn shape_ok(k: &ServerOpKind) -> bool {
    use ServerOpKind::*;
    let short = |s: &str, n: usize| s.chars().count() <= n && ids::clean_text(s);
    let text = |s: &str| s.chars().count() <= 1024 && ids::clean_text(&s.replace('\n', " "));
    let blob = |b: &Option<Option<String>>| b.iter().flatten().all(|h| ids::valid_hex(h, 64));
    match k {
        CreateServer { name } | CreateRole { name } | CreateCategory { name } | CreateChannel { name, .. } => short(name, 100),
        CreateGroup { name, members } => short(name, 100) && members.len() <= MAX_GROUP && members.iter().all(|u| ids::valid_uid(u)),
        UpdateServer { name, description, icon_blob, banner_blob, .. } => {
            name.iter().all(|n| short(n, 100)) && description.iter().all(|d| text(d)) && blob(icon_blob) && blob(banner_blob)
        }
        UpdateRole { id, name, color, .. } => ids::valid(id, "rs") && name.iter().all(|n| short(n, 100)) && color.iter().flatten().all(|c| c.len() == 7),
        UpdateCategory { id, name } => ids::valid(id, "k") && short(name, 100),
        UpdateChannel { id, name, topic, overwrites, .. } => {
            ids::valid(id, "cg")
                && name.iter().all(|n| short(n, 100))
                && topic.iter().all(|t| text(t))
                && overwrites.iter().all(|o| o.len() <= MAX_OVERWRITES && o.iter().all(|w| if w.is_role { ids::valid(&w.target, "rs") } else { ids::valid_uid(&w.target) }))
        }
        DeleteRole { id } => ids::valid(id, "r"),
        ReorderRoles { ids: v } => v.len() <= MAX_ROLES && v.iter().all(|r| ids::valid(r, "r")),
        DeleteCategory { id } | MoveCategory { id, .. } => ids::valid(id, "k"),
        DeleteChannel { id } => ids::valid(id, "c"),
        MoveChannel { id, category_id, .. } => ids::valid(id, "c") && category_id.iter().all(|c| ids::valid(c, "k")),
        AddMember { user, invite_code_hash } => ids::valid_uid(user) && invite_code_hash.len() <= 64,
        SetMemberRoles { user, roles } => ids::valid_uid(user) && roles.len() <= MAX_ROLES && roles.iter().all(|r| ids::valid(r, "r")),
        SetNickname { user, nickname } => ids::valid_uid(user) && nickname.iter().all(|n| short(n, 32)),
        TransferOwnership { to: user } | Unban { user } => ids::valid_uid(user),
        Kick { user, reason } | Ban { user, reason } => ids::valid_uid(user) && text(reason),
        CreateEmoji { name, blob, .. } => name.len() <= 32 && ids::valid_hex(blob, 64),
        RenameEmoji { id, name } => ids::valid(id, "e") && name.len() <= 32,
        DeleteEmoji { id } => ids::valid(id, "e"),
        CreateSound { name, blob, emoji, .. } => short(name, 32) && ids::valid_hex(blob, 64) && emoji.iter().all(|e| !e.is_empty() && e.len() <= 64 && short(e, 16)),
        DeleteSound { id } => ids::valid(id, "n"),
        Timeout { user, until } => ids::valid_uid(user) && until.is_none_or(|u| (0..1 << 53).contains(&u)),
        DeleteServer | Leave => true,
    }
}

impl State {
    // ------------------------------------------------------------ écrire

    /// Signe et applique une opération de serveur, puis l'envoie aux membres (y compris à la
    /// personne qui vient d'être expulsée : son appli doit savoir qu'elle ne l'est plus).
    /// Renvoie l'identifiant de l'opération, dont dérive celui de l'objet créé.
    pub fn server_op(&mut self, space: &str, kind: ServerOpKind) -> Res<String> {
        self.server_op_with(space, kind, Vec::new())
    }

    /// `extra` : ajouts à la suite, ignorés des versions plus anciennes (`declined_proto::extra`).
    pub fn server_op_with(&mut self, space: &str, kind: ServerOpKind, extra: Vec<u8>) -> Res<String> {
        let sp = self.spaces.get(space).ok_or(Fail::from("serveur introuvable"))?;
        let before: BTreeSet<Uid> = sp.log.state().members.keys().cloned().collect();
        let (op, body) = self.write_op(space, sp.log.next_lamport(), sp.log.heads(), kind, extra)?;
        sp.log.check(&op)?;
        let sig = self.identity.sign_with_context(OP_CONTEXT, &signed_bytes(space, &body)).as_bytes().to_vec();
        let id = op.id.clone();
        if self.spaces.get_mut(space).expect("présent").log.extend(vec![op]).is_empty() {
            return Err("Ce serveur a trop d'historique pour accepter ce changement.".into());
        }
        let signed = Signed { body, sig };
        self.store.append_server_op(space, &id, &signed)?;
        let after: BTreeSet<Uid> = self.spaces[space].log.state().members.keys().cloned().collect();
        let p = AppPayload::ServerOps { server: space.into(), ops: vec![signed] };
        // Un nouveau membre reçoit tout le journal (`welcome`).
        let to: Vec<Uid> = before.union(&after).filter(|u| **u != self.me && (before.contains(*u) || !after.contains(*u))).cloned().collect();
        self.send_mine(&to, &p, None, Vec::new());
        self.after_server_change(space, &before);
        Ok(id)
    }

    fn write_op(&self, space: &str, lamport: u64, parents: Vec<String>, kind: ServerOpKind, extra: Vec<u8>) -> Res<(ServerOp, Vec<u8>)> {
        if !shape_ok(&kind) {
            return Err("Nom ou texte refusé : trop long, ou avec des caractères invisibles.".into());
        }
        let mut op = ServerOp { id: String::new(), lamport, parents, salt: declined_crypto::random_id(), author: self.me.clone(), at: now_ms(), kind, extra };
        let mut body = encode(&op)?;
        body.extend_from_slice(&op.extra);
        if body.len() > MAX_SERVER_OP {
            return Err("Ce changement est trop volumineux.".into());
        }
        op.id = ids::derive('o', "serveur", &[space.as_bytes(), &body]);
        Ok((op, body))
    }

    /// Crée un serveur ou un groupe : son identifiant découle de l'acte de création signé.
    pub fn create_space(&mut self, first: ServerOpKind) -> Res<String> {
        let (op, body) = self.write_op("", 1, Vec::new(), first, Vec::new())?;
        let id = space_id(&op.kind, &body);
        let op = ServerOp { id: ids::derive('o', "serveur", &[id.as_bytes(), &body]), ..op };
        let mut log = ServerLog::new(&id);
        log.check(&op)?;
        log.extend(vec![op.clone()]);
        let sig = self.identity.sign_with_context(OP_CONTEXT, &signed_bytes(&id, &body)).as_bytes().to_vec();
        let first = Signed { body, sig };
        self.store.append_server_op(&id, &op.id, &first)?;
        self.copy_to_own(&AppPayload::ServerOps { server: id.clone(), ops: vec![first] }, &[], None, &[]);
        let position = self.spaces.values().map(|s| s.rec.position + 1).max().unwrap_or(0);
        self.spaces.insert(id.clone(), Space { log, rec: SpaceRec { position, ..Default::default() } });
        self.save_space(&id);
        self.after_server_change(&id, &BTreeSet::new());
        Ok(id)
    }

    pub fn create_server(&mut self, name: &str, icon: Option<AssetHash>, template: &str) -> Res<String> {
        let id = self.create_space(ServerOpKind::CreateServer { name: name.into() })?;
        if let Some(h) = icon {
            self.server_op(&id, ServerOpKind::UpdateServer { name: None, description: None, icon_blob: Some(Some(hex::encode(h))), banner_blob: None, allow_unofficial_clients: None })?;
        }
        let (text, voice): (&[&str], &[&str]) = match template {
            "gaming" => (&["général", "clips", "recherche-de-joueurs"], &["Salon", "En partie"]),
            "friends" => (&["général", "photos", "sorties"], &["Salon"]),
            "study" => (&["général", "aide-aux-devoirs", "ressources"], &["Salle de travail", "Pause"]),
            "club" => (&["annonces", "général", "événements"], &["Réunion"]),
            _ => (&["général"], &["Général"]),
        };
        for (title, kind, names) in [("Salons textuels", ChannelKind::Text, text), ("Salons vocaux", ChannelKind::Voice, voice)] {
            let cat = ids::child('k', &self.server_op(&id, ServerOpKind::CreateCategory { name: title.into() })?);
            for n in names {
                self.server_op(&id, ServerOpKind::CreateChannel { name: (*n).into(), kind, category_id: Some(cat.clone()), private: false })?;
            }
        }
        Ok(id)
    }

    pub fn create_group(&mut self, members: Vec<Uid>, name: &str) -> Res<String> {
        if members.is_empty() || members.iter().any(|u| self.contacts.get(u).is_none_or(|c| c.rec.rel != Relationship::Friend)) {
            return Err("Un groupe se crée avec des amis.".into());
        }
        let id = self.create_space(ServerOpKind::CreateGroup { name: name.into(), members: members.clone() })?;
        self.chans.entry(id.clone()).or_insert_with(|| ChanRec { space: id.clone(), ..Default::default() });
        self.save_chan(&id);
        if let Some(t) = self.settings.default_ephemeral_seconds {
            self.server_op(&id, ServerOpKind::UpdateChannel { id: id.clone(), name: None, topic: None, ephemeral_seconds: Some(Some(t)), slowmode_seconds: None, user_limit: None, overwrites: None })?;
        }
        for u in members {
            self.welcome(&u, &id);
        }
        Ok(id)
    }

    /// Donne à un nouveau membre tout le journal et les cartes, et sa carte aux autres.
    pub fn welcome(&mut self, uid: &str, space: &str) {
        self.send_cards(uid, space, true);
        let ops = self.server_ops_signed(space);
        self.send_server_ops(uid, space, ops, true);
        let Some(card) = self.contacts.get(uid).map(|c| c.rec.card.clone()) else { return };
        for u in self.member_ids(space) {
            if u != uid {
                self.enqueue(&u, &AppPayload::Cards { server: space.into(), cards: vec![card.clone()] }, true, None);
            }
        }
        self.offer_sync(uid);
    }

    /// Envoie des opérations par lots, parents d'abord.
    pub fn send_server_ops(&mut self, to: &str, space: &str, ops: Vec<Signed>, durable: bool) {
        let mut v: Vec<_> = ops.into_iter().filter_map(|s| Some((Self::decode_server_op(space, &s)?.lamport, s))).collect();
        v.sort_by_key(|x| x.0);
        let (mut part, mut size) = (Vec::new(), 0);
        for (_, s) in v {
            size += s.body.len() + s.sig.len();
            part.push(s);
            if size > 2 << 20 {
                self.enqueue(to, &AppPayload::ServerOps { server: space.into(), ops: std::mem::take(&mut part) }, durable, None);
                size = 0;
            }
        }
        if !part.is_empty() {
            self.enqueue(to, &AppPayload::ServerOps { server: space.into(), ops: part }, durable, None);
        }
    }

    pub fn member_ids(&self, space: &str) -> Vec<Uid> {
        self.spaces.get(space).map(|s| s.log.state().members.keys().filter(|u| **u != self.me).cloned().collect()).unwrap_or_default()
    }

    /// Cartes de tous les membres, anciens compris (il faut leur clé pour vérifier leurs
    /// anciens messages).
    pub fn send_cards(&mut self, to: &str, space: &str, durable: bool) {
        let uid = super::devices::uid_of(to);
        let Some(st) = self.spaces.get(space).map(|s| s.log.state()) else { return };
        let mut cards = vec![self.my_card.clone()];
        cards.extend(st.members.keys().chain(st.former.iter()).filter(|u| u.as_str() != uid && **u != self.me).filter_map(|u| self.card_to_share(u)));
        for part in cards.chunks(50) {
            self.enqueue(to, &AppPayload::Cards { server: space.into(), cards: part.to_vec() }, durable, None);
        }
    }

    // ------------------------------------------------------------ recevoir

    pub fn on_cards(&mut self, from: &str, server: &str, cards: Vec<Signed>) -> Res<()> {
        let known = self.spaces.get(server).is_some_and(|s| s.log.state().is_member(from));
        if !known && !self.expects(from, server) {
            return Err("cartes inattendues".into());
        }
        for c in cards.iter().take(120) {
            // De passage d'abord : seules les cartes de vrais membres (ou d'anciens) sont gardées.
            if let Ok(uid) = self.learn_card(c, None, true, None) {
                self.keep_if_member(&uid, server);
            }
        }
        // Avec ces cartes, des opérations refusées tout à l'heure deviennent vérifiables.
        if known && self.missing_cards.remove(&(from.to_string(), server.to_string())) {
            self.ask_server_ops(from, server);
        }
        Ok(())
    }

    fn keep_if_member(&mut self, uid: &str, server: &str) {
        let real = self.spaces.get(server).is_some_and(|s| s.log.state().is_member(uid) || s.log.state().former.contains(uid));
        if real && self.contacts.get(uid).is_some_and(|c| c.transient) {
            self.keep(uid);
        }
    }

    fn ask_server_ops(&mut self, from: &str, space: &str) {
        let Some(sp) = self.spaces.get(space) else { return };
        let have = sp.log.op_ids().into_iter().collect();
        let scope = Scope { space: space.into(), chan: String::new() };
        self.enqueue(from, &AppPayload::SyncHave { scope, days: vec![(0, have)] }, false, None);
    }

    /// Attend-on ce serveur de cette personne ? (code d'invitation accepté, ou groupe d'un ami)
    fn expects(&self, from: &str, space: &str) -> bool {
        self.joining.get(space).is_some_and(|u| u == from)
            || (space.starts_with('g') && !self.spaces.contains_key(space) && self.contacts.get(from).is_some_and(|c| c.rec.rel == Relationship::Friend))
    }

    pub fn on_server_ops(&mut self, from: &str, space: &str, ops: Vec<Signed>) -> Res<()> {
        if !ids::valid(space, "sg") {
            return Err("identifiant".into());
        }
        let known = self.spaces.contains_key(space);
        // Seul un membre actuel transmet quelque chose. (Exception : apprendre de quelqu'un qui
        // l'est encore que je ne le suis plus — il l'est toujours dans mon propre journal.)
        let own = from == self.me;
        if !own && !(known && self.spaces[space].log.state().is_member(from)) && !self.expects(from, space) {
            return Err("serveur inattendu".into());
        }
        // Gros serveur : le journal arrive en plusieurs lots, mon arrivée est dans le dernier.
        let mut ops = ops;
        if !known {
            let mut all = self.arriving.remove(space).filter(|a| a.from == from).map(|a| a.ops).unwrap_or_default();
            all.append(&mut ops);
            ops = all;
        }
        let raw = if known { Vec::new() } else { ops.clone() };
        let mut good = std::collections::HashMap::new();
        let mut unknown = BTreeSet::new();
        for s in ops.into_iter().take(20_000) {
            let Some(op) = Self::decode_server_op(space, &s).filter(|o| shape_ok(&o.kind) && ids::valid_uid(&o.author)) else { continue };
            if good.contains_key(&op.id) || self.spaces.get(space).is_some_and(|sp| sp.log.contains(&op.id)) {
                continue;
            }
            let Some(id) = self.identity_of(&op.author) else {
                unknown.insert(op.author.clone());
                continue;
            };
            let valid = HybridSignature::from_bytes(&s.sig).and_then(|sig| id.verify_with_context(OP_CONTEXT, &signed_bytes(space, &s.body), &sig));
            if valid.is_ok() {
                good.insert(op.id.clone(), (op, s));
            }
        }
        let mut log = match self.spaces.get(space) {
            Some(sp) => sp.log.clone(),
            None => ServerLog::new(space),
        };
        let before: BTreeSet<Uid> = log.state().members.keys().cloned().collect();
        let added = log.extend(good.values().map(|g| g.0.clone()).collect());
        if known && added.len() < good.len() && self.may_ask(from, space) {
            // Des parents manquent : on redemande la suite, une fois.
            self.ask_server_ops(from, space);
        }
        if known && !unknown.is_empty() && self.may_ask(from, &format!("cartes/{space}")) {
            self.missing_cards.insert((from.to_string(), space.to_string()));
            self.enqueue(from, &AppPayload::CardRequest { server: space.into(), users: unknown.into_iter().take(100).collect() }, false, None);
        }
        if added.is_empty() {
            return Ok(());
        }
        // Un serveur qu'on découvre doit nous compter parmi ses membres.
        if !known && !log.state().is_member(&self.me) {
            // Un serveur que j'ai demandé peut être gros ; un groupe annoncé par un ami, non.
            let max = if self.joining.contains_key(space) { 64 << 20 } else { 4 << 20 };
            if raw.iter().map(|s| s.body.len() + s.sig.len()).sum::<usize>() < max {
                self.make_arrival_room(from);
                self.arriving.insert(space.into(), Arriving { from: from.into(), at: std::time::Instant::now(), ops: raw });
            }
            return Ok(());
        }
        self.store.batch(|st| {
            for id in &added {
                st.append_server_op(space, id, &good[id].1)?;
            }
            Ok(())
        })?;
        match self.spaces.get_mut(space) {
            Some(sp) => sp.log = log,
            None => {
                let position = self.spaces.values().map(|s| s.rec.position + 1).max().unwrap_or(0);
                self.spaces.insert(space.into(), Space { log, rec: SpaceRec { position, ..Default::default() } });
            }
        }
        self.save_space(space);
        self.after_server_change(space, &before);
        if self.bots.serving {
            self.announce_commands();
        }
        // Nouvelle arrivée : de quoi comparer l'historique.
        if !before.contains(&self.me) && self.spaces.contains_key(space) {
            self.joining.remove(space);
            for u in self.member_ids(space) {
                self.greet(&u);
                self.send_presence(&u);
                self.offer_sync(&u);
            }
            self.emit_space(space);
        }
        Ok(())
    }

    /// Journaux incomplets : trois au plus par personne et seize en tout, les plus vieux partent.
    fn make_arrival_room(&mut self, from: &str) {
        loop {
            let waiting = || self.arriving.iter().filter(|(s, _)| !self.joining.contains_key(*s));
            let old = if waiting().filter(|(_, a)| a.from == from).count() >= 3 {
                waiting().filter(|(_, a)| a.from == from).min_by_key(|(_, a)| a.at)
            } else if self.arriving.len() >= 16 {
                waiting().min_by_key(|(_, a)| a.at)
            } else {
                None
            };
            let Some(s) = old.map(|(s, _)| s.clone()) else { return };
            self.arriving.remove(&s);
        }
    }

    /// Conséquences locales d'un changement : départs, images à demander, salons disparus.
    fn after_server_change(&mut self, space: &str, before: &BTreeSet<Uid>) {
        self.settle_timeouts();
        // Les droits ont pu changer : ce qui était refusé mérite un nouvel essai.
        self.refused.clear();
        let Some(sp) = self.spaces.get(space) else { return };
        let st = sp.log.state();
        let is_group = st.is_group;
        if st.deleted || (!st.is_member(&self.me) && !st.owner.is_empty()) {
            let was_member = before.contains(&self.me);
            let (name, me) = (&st.name, self.me.as_str());
            // Mon départ, volontaire ou non : la dernière opération qui me concerne le dit.
            let why = sp.log.ops().iter().rev().find_map(|o| match &o.kind {
                ServerOpKind::Leave if o.author == me => Some(format!("Tu as quitté « {name} ».")),
                ServerOpKind::Kick { user, .. } if user == me => Some(format!("Tu as été expulsé de « {name} ».")),
                ServerOpKind::Ban { user, .. } if user == me => Some(format!("Tu as été banni de « {name} ».")),
                _ => None,
            });
            let text = if st.deleted { format!("Le serveur « {name} » a été supprimé.") } else { why.unwrap_or_else(|| format!("Tu n'es plus membre de « {name} ».")) };
            if was_member || st.deleted || !self.joining.contains_key(space) {
                let hidden = self.is_hidden(space);
                self.drop_space(space);
                if was_member && !is_group && !hidden {
                    self.toast("info", text);
                }
            }
            return;
        }
        let after: BTreeSet<Uid> = st.members.keys().cloned().collect();
        let hashes: Vec<String> = st.blobs().cloned().collect();
        let gone: Vec<String> = self
            .chans
            .iter()
            .filter(|(c, r)| {
                let ch = r.parent.as_ref().unwrap_or(c);
                // Création annulée par un retrait de droits : le salon se cache, ses messages restent.
                let hidden = !st.channels.contains_key(ch) && !st.deleted_channels.contains(ch);
                r.space == space && !hidden && !st.has_in(&self.me, ch, Permission::ViewChannel)
            })
            .map(|(c, _)| c.clone())
            .collect();
        let missing: Vec<AssetHash> = hashes
            .iter()
            .filter_map(|h| hex::decode(h).ok()?.try_into().ok())
            .filter(|h| !self.assets.contains(h))
            .collect();
        if is_group && !self.chans.contains_key(space) {
            self.chans.insert(space.into(), ChanRec { space: space.into(), ..Default::default() });
            self.save_chan(space);
        }
        for c in gone {
            self.drop_chan(&c);
        }
        if !missing.is_empty() {
            for u in self.member_ids(space) {
                self.enqueue(&u, &AppPayload::AssetRequest(missing.clone()), false, None);
            }
        }
        let people: Vec<Uid> = after.iter().chain(self.spaces[space].log.state().former.iter()).cloned().collect();
        for u in &people {
            self.keep_if_member(u, space);
        }
        for u in after.difference(before) {
            if *u != self.me {
                self.greet(u);
            }
        }
        for u in before.difference(&after).cloned().collect::<Vec<_>>() {
            self.voice_forget(&u, Some(space));
        }
        self.emit_space(space);
        if before.contains(&self.me) {
            let new: Vec<Uid> = after.difference(before).cloned().collect();
            self.emit_arrivals(space, &new);
        }
    }

    pub fn drop_chan(&mut self, chan: &str) {
        let files: Vec<_> = self.log(chan).messages().flat_map(|m| m.attachments.iter().map(|a| (a.id.clone(), m.author.clone(), m.id.clone()))).collect();
        for (f, author, msg) in files {
            self.forget_file_of(&f, &author, &msg);
        }
        self.drop_capsules(|r| r.chan == chan);
        let cards: Vec<String> = self.log(chan).messages().filter(|m| m.capsule.is_some()).map(|m| m.id.clone()).collect();
        for c in cards {
            self.forget_opened(&c);
        }
        self.refused.remove(chan);
        self.logs.remove(chan);
        self.chans.remove(chan);
        let _ = self.store.delete_channel(chan);
        let _ = self.store.delete_record("chan", chan);
    }

    pub fn drop_space(&mut self, space: &str) {
        let chans: Vec<_> = self.chans.iter().filter(|(_, r)| r.space == space).map(|(c, _)| c.clone()).collect();
        for c in chans {
            self.drop_chan(&c);
        }
        if let Some(s) = self.spaces.remove(space) {
            s.rec.muted.iter().for_each(|i| self.forget_mute(i));
        }
        let _ = self.store.delete_server(space);
        let _ = self.store.delete_record("space", space);
        self.emit(if space.starts_with('g') {
            CoreEvent::DmRemoved { dm_id: space.into() }
        } else {
            CoreEvent::ServerRemoved { server_id: space.into() }
        });
    }

    pub fn save_space(&self, space: &str) {
        if let Some(s) = self.spaces.get(space) {
            let _ = self.store.put_record("space", space, &s.rec);
        }
    }

    // ------------------------------------------------------------ recherche d'objets

    pub fn space_of_channel(&self, chan: &str) -> Res<String> {
        self.spaces.iter().find(|(_, s)| s.log.state().channels.contains_key(chan)).map(|(i, _)| i.clone()).ok_or("salon introuvable".into())
    }

    pub fn space_of_category(&self, cat: &str) -> Res<String> {
        self.spaces.iter().find(|(_, s)| s.log.state().categories.contains_key(cat)).map(|(i, _)| i.clone()).ok_or("catégorie introuvable".into())
    }
}

pub fn overwrites_to_wire(v: &[PermissionOverwrite]) -> Vec<WireOverwrite> {
    v.iter().map(WireOverwrite::from).collect()
}
