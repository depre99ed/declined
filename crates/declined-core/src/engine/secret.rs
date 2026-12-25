//! Lecture unique, conversations cachées, ordres d'effacement du mot de passe de contrainte.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use declined_crypto::{ct_eq, WipeOrder, WipeScope};
use declined_proto::wire::*;
use declined_proto::{decode, encode};

use super::chat::day;
use super::state::*;
use super::Engine;
use crate::guard::Order;
use crate::model::*;
use crate::net::{Net, NetOptions, RelayDesc};

/// Une lecture unique restée ouverte (fenêtre plantée, PC en veille) se ferme d'elle-même.
const ONCE_OPEN_MS: i64 = 10 * 60_000;

type HiddenCode = Option<([u8; 16], [u8; 32])>;

/// Conversations cachées et leur code, en une ligne dont la taille ne dit ni leur nombre ni si la fonction
/// sert.
pub fn pack_hidden(ids: &BTreeSet<String>, code: &HiddenCode) -> Vec<u8> {
    let mut b = postcard::to_allocvec(&(ids, code)).unwrap_or_default();
    b.resize((b.len() / 4096 + 1) * 4096, 0);
    b
}

pub fn unpack_hidden(b: Option<Vec<u8>>) -> (BTreeSet<String>, HiddenCode) {
    b.and_then(|b| postcard::from_bytes(&b).ok()).unwrap_or_default()
}

impl State {
    pub fn save_hidden(&self) -> Res<()> {
        self.store.put("hidden", &pack_hidden(&self.hidden, &self.hidden_code))?;
        Ok(())
    }

    // ------------------------------------------------------------ lecture unique

    /// Montre le contenu une seule fois. Le texte quitte le disque tout de suite ; les fichiers à la
    /// fermeture de la fenêtre.
    pub fn open_once(&mut self, chan: &str, id: &str) -> Res<Message> {
        let m = self.log(chan).get(id).filter(|m| m.once).cloned().ok_or(Fail::from("message introuvable"))?;
        if m.author == self.me {
            return Err("Seule la personne qui le reçoit peut l'ouvrir.".into());
        }
        if m.opened() || self.once.contains_key(id) {
            return Err("Ce message a déjà été ouvert.".into());
        }
        let attachments: Vec<Attachment> = m.attachments.iter().map(|a| self.view_attachment(a, chan, id)).collect();
        if attachments.iter().any(|a| a.state != TransferState::Available) {
            self.wanted_files.extend(m.attachments.iter().map(|a| a.id.clone()));
            self.wake.notify_one();
            return Err("Le fichier n'est pas encore arrivé. Réessaie dans un instant.".into());
        }
        let scope = self.scope(chan)?;
        let rec = OnceRec { scope: Some(scope.clone()), at: m.at, files: m.attachments.iter().map(|a| a.id.clone()).collect(), opened_at: Some(now_ms()), ..Default::default() };
        self.save_once(id, rec);
        self.drop_once(&scope, id, m.at);
        self.send_mine(std::slice::from_ref(&m.author), &AppPayload::Opened { scope, msg: id.into() }, None, Vec::new());
        let mut v = self.view_message(chan, id).ok_or(Fail::from("message introuvable"))?;
        self.emit(CoreEvent::MessageUpdated { message: v.clone() });
        (v.content, v.attachments) = (m.content, attachments);
        Ok(v)
    }

    /// La fenêtre est fermée : les fichiers disparaissent.
    pub fn close_once(&mut self, id: &str) {
        let Some(r) = self.once.get_mut(id).filter(|r| r.opened_at.is_some()) else { return };
        let files = std::mem::take(&mut r.files);
        let r = r.clone();
        self.save_once(id, r);
        for f in files {
            self.forget_file(&f);
        }
    }

    /// `all` : au démarrage, tout ce qui était resté ouvert.
    pub fn finish_once(&mut self, all: bool) {
        let old = now_ms() - ONCE_OPEN_MS;
        let open: Vec<String> = self.once.iter().filter(|(_, r)| !r.files.is_empty() && r.opened_at.is_some_and(|t| all || t < old)).map(|(i, _)| i.clone()).collect();
        for id in open {
            self.close_once(&id);
        }
        if all {
            // Coupure entre l'ouverture et l'effacement, ou renvoi par un autre membre : jamais deux lectures.
            let done: Vec<_> = self.once.iter().filter(|(_, r)| r.opened_at.is_some()).filter_map(|(i, r)| Some((i.clone(), r.scope.clone()?, r.at))).collect();
            for (id, scope, at) in done {
                if self.store.load_channel_op(&scope.chan, &id).is_ok_and(|o| o.is_some()) {
                    self.drop_once(&scope, &id, at);
                }
                self.refused.entry(scope.chan).or_default().insert(id, (day(at), true));
            }
            // Au-delà de la durée de vie maximale, plus personne ne peut renvoyer le message.
            let dead: Vec<String> = self.once.iter().filter(|(_, r)| r.at < now_ms() - 8 * 86_400_000).map(|(i, _)| i.clone()).collect();
            for id in dead {
                self.once.remove(&id);
                let _ = self.store.delete_record("once", &id);
            }
        }
    }

    /// Quelqu'un a ouvert ma lecture unique ; quand tout le monde l'a fait, je l'efface aussi.
    pub fn on_opened(&mut self, from: &str, scope: &Scope, id: &str) {
        let Some(m) = self.log(&scope.chan).get(id).filter(|m| m.once).cloned() else { return };
        if m.author != self.me || m.opened() {
            return;
        }
        let mut r = self.once.get(id).cloned().unwrap_or(OnceRec { scope: Some(scope.clone()), at: m.at, ..Default::default() });
        r.readers.insert(from.into());
        let all = self.recipients(&scope.chan).iter().all(|u| r.readers.contains(u));
        self.save_once(id, r);
        if all {
            let files: Vec<String> = m.attachments.iter().map(|a| a.id.clone()).collect();
            self.drop_once(scope, id, m.at);
            for f in files {
                self.forget_file(&f);
            }
            self.emit_message(&scope.chan, id, false);
        }
    }

    /// Un autre de mes appareils l'a ouverte.
    pub(super) fn opened_elsewhere(&mut self, scope: &Scope, id: &str, at: i64, files: Vec<String>) {
        self.save_once(id, OnceRec { scope: Some(scope.clone()), at, opened_at: Some(now_ms()), ..Default::default() });
        self.drop_once(scope, id, at);
        for f in files {
            self.forget_file(&f);
        }
    }

    fn save_once(&mut self, id: &str, r: OnceRec) {
        let _ = self.store.put_record("once", id, &r);
        self.once.insert(id.into(), r);
    }

    /// Retire le contenu de la mémoire, du disque et des files ; la ligne « ouvert » reste à l'écran.
    fn drop_once(&mut self, scope: &Scope, id: &str, at: i64) {
        self.log(&scope.chan).empty_once(id);
        self.erase_row(scope, id, at);
        self.purge_refs(id);
        self.refused.entry(scope.chan.clone()).or_default().insert(id.into(), (day(at), true));
    }

    // ------------------------------------------------------------ conversations cachées

    /// Conversation (ou salon d'un serveur) cachée en ce moment.
    pub fn is_hidden(&self, chan: &str) -> bool {
        !self.hidden_open && !self.hidden.is_empty() && (self.hidden.contains(chan) || self.locate(chan).is_some_and(|(s, _)| self.hidden.contains(&s)))
    }

    /// Cet événement parle-t-il d'une conversation cachée ?
    pub fn hides(&self, e: &CoreEvent) -> bool {
        use CoreEvent::*;
        if self.hidden_open || self.hidden.is_empty() {
            return false;
        }
        match e {
            MessageCreated { message } | MessageUpdated { message } if self.blank_since.get(&message.channel_id).is_some_and(|t| message.created_at >= *t) => false,
            MessageDeleted { channel_id, .. } if self.blank_since.contains_key(channel_id) => false,
            DmUpdated { dm } => self.is_hidden(&dm.id),
            ServerUpdated { server } => self.is_hidden(&server.id),
            ThreadUpdated { thread } => self.is_hidden(&thread.parent_channel_id),
            MessageCreated { message } | MessageUpdated { message } => self.is_hidden(&message.channel_id),
            MessageDeleted { channel_id, .. } | Typing { channel_id, .. } | VoiceUpdated { channel_id, .. } | SoundPlayed { channel_id, .. } | Notify { channel_id, .. } => self.is_hidden(channel_id),
            CallIncoming { dm_id, .. } | DmRemoved { dm_id } => self.is_hidden(dm_id),
            ServerRemoved { server_id } => self.is_hidden(server_id),
            _ => false,
        }
    }

    fn code_hash(salt: &[u8; 16], code: &str) -> [u8; 32] {
        declined_crypto::kdf::derive("hidden-code", &[salt.as_slice(), code.trim().as_bytes()].concat())
    }

    fn check_code(&self, code: &str) -> Res<()> {
        let ok = self.hidden_code.is_some_and(|(s, h)| ct_eq(&Self::code_hash(&s, code), &h));
        if ok { Ok(()) } else { Err("wrong_code".into()) }
    }

    /// `code` : `None` retire le code, et tout redevient visible.
    pub fn set_hidden_code(&mut self, current: Option<&str>, code: Option<&str>) -> Res<()> {
        if self.hidden_code.is_some() {
            self.check_code(current.unwrap_or_default())?;
        }
        match code {
            Some(c) if c.trim().chars().count() < 4 => return Err("Le code doit faire au moins 4 caractères.".into()),
            Some(c) => {
                let salt = declined_crypto::random_id();
                self.hidden_code = Some((salt, Self::code_hash(&salt, c)));
                self.hidden_open = true;
            }
            None => {
                self.hidden_code = None;
                self.hidden.clear();
            }
        }
        self.save_hidden()?;
        self.emit(CoreEvent::HiddenChanged);
        Ok(())
    }

    /// Vérifie le code, ou le choisit la première fois, sans rien rouvrir.
    pub fn use_hidden_code(&mut self, code: &str) -> Res<()> {
        if self.hidden_code.is_some() {
            return self.check_code(code);
        }
        if code.trim().chars().count() < 4 {
            return Err("Le code doit faire au moins 4 caractères.".into());
        }
        let salt = declined_crypto::random_id();
        self.hidden_code = Some((salt, Self::code_hash(&salt, code)));
        self.save_hidden()
    }

    pub fn hide_conversation(&mut self, id: &str, hidden: bool) -> Res<()> {
        if self.hidden_code.is_none() {
            return Err("Choisis d'abord un code.".into());
        }
        if !self.dms.contains_key(id) && !self.spaces.contains_key(id) {
            return Err("conversation inconnue".into());
        }
        if hidden { self.hidden.insert(id.into()) } else { self.hidden.remove(id) };
        self.blank_since.remove(id);
        self.save_hidden()?;
        self.emit(CoreEvent::HiddenChanged);
        Ok(())
    }

    /// Conversation d'une identité séparée : seule la marque est gardée ici.
    pub fn hide_foreign(&mut self, id: &str, hidden: bool) -> Res<()> {
        if self.hidden_code.is_none() {
            return Err("Choisis d'abord un code.".into());
        }
        if hidden { self.hidden.insert(id.into()) } else { self.hidden.remove(id) };
        self.blank_since.remove(id);
        self.save_hidden()?;
        self.emit(CoreEvent::HiddenChanged);
        Ok(())
    }

    pub fn open_hidden(&mut self, code: &str) -> Res<()> {
        self.check_code(code)?;
        self.hidden_open = true;
        self.emit(CoreEvent::HiddenChanged);
        Ok(())
    }

    pub fn close_hidden(&mut self) {
        self.hidden_open = false;
        self.blank_since.clear();
        self.emit(CoreEvent::HiddenChanged);
    }

    /// MP caché qu'on ouvre depuis la liste d'amis : il a l'air neuf. Une erreur le trahirait.
    pub fn blank_dm(&mut self, id: &str, uid: &str) -> DmChannel {
        let since = *self.blank_since.entry(id.into()).or_insert_with(now_ms);
        let last_message_at = self.log(id).last().map(|m| m.at).filter(|t| *t >= since);
        DmChannel {
            id: id.into(),
            kind: DmKind::Dm,
            member_ids: vec![uid.into()],
            name: None,
            icon: None,
            owner_id: None,
            last_message_at,
            unread: false,
            mention_count: 0,
            ephemeral_seconds: self.settings.default_ephemeral_seconds,
            is_request: false,
            last_read_message_id: None,
            hidden: false,
            as_identity: self.persona.then(|| self.profile.display_name.clone()),
        }
    }

    // ------------------------------------------------------------ contrainte

    /// Ordres d'effacement signés maintenant, scellés vers la clé durable de chaque appareil : ils peuvent
    /// attendre des mois.
    pub fn duress_orders(&self) -> Vec<Order> {
        let order = WipeOrder::issue(&self.identity, None, WipeScope::Everything, now_ms() as u64 / 1000);
        let Ok(bytes) = encode(&order).and_then(|b| encode(&AppPayload::Wipe(b))) else { return Vec::new() };
        // Tous les appareils de mes contacts, et les miens.
        self.everywhere()
            .iter()
            .filter_map(|k| self.dest(k))
            .filter_map(|d| {
                let bundle = declined_crypto::PrekeyBundle::from_bytes(&d.bundle).ok()?;
                let ct = declined_crypto::order::seal(&bundle.cert, &bytes).ok()?;
                let mut relays = d.relays.clone();
                relays.extend(self.relays.iter().map(|r| r.desc.clone()).filter(|r| !d.relays.contains(r)));
                Some((d.node, relays, d.direct, d.mailbox, ct))
            })
            .collect()
    }
}

impl Engine {
    /// Envoie les ordres d'un compte qui n'existe plus ici, avec son ancienne clé réseau, et insiste
    /// tant que l'appli reste ouverte.
    pub async fn send_orders(self: Arc<Self>, device_secret: [u8; 32], mut orders: Vec<Order>) {
        let relays = orders.iter().flat_map(|o| &o.1).filter_map(|r| RelayDesc::parse(r)).fold(Vec::<RelayDesc>::new(), |mut v, r| {
            if !v.iter().any(|x| x.url == r.url) {
                v.push(r);
            }
            v
        });
        let tor = self.tor_proxy.clone();
        // Adresse cachée derrière le relais : elle le reste.
        let hidden = self.st.lock().await.settings.relay_calls && !relays.is_empty();
        // À partir d'ici, plus rien du compte ouvert : le verrouiller libère ses clés, même si des ordres
        // attendent encore des absents. Seule reste l'ancienne clé réseau, sans contenu à protéger.
        drop(self);
        let boxes = super::mailbox::Depositors::new(tor.clone());
        let Ok((net, _rx)) = Net::start(device_secret, NetOptions { relays, tor_proxy: tor, hidden, ..Default::default() }).await else { return };
        for round in 0..200u64 {
            let mut left = Vec::new();
            for o in orders {
                net.add_peer(o.0, &o.1, &o.2).await;
                let direct = async {
                    let f = encode(&PeerRequest::Pairwise(o.4.clone())).ok()?;
                    matches!(decode(&net.request(o.0, &f).await.ok()?), Ok(PeerReply::Ack)).then_some(())
                };
                let sent = direct.await.is_some()
                    || match &o.3 {
                        Some(mb) => {
                            let env = Envelope { id: declined_crypto::random_id(), wants_ack: false, from_node: net.node_id(), items: vec![o.4.clone()], filler: Vec::new() };
                            boxes.deposit(mb, env).await.is_ok()
                        }
                        None => false,
                    };
                if !sent {
                    left.push(o);
                }
            }
            if left.is_empty() {
                break;
            }
            orders = left;
            tokio::time::sleep(Duration::from_secs(15 * (round + 1).min(20))).await;
        }
        net.shutdown().await;
    }
}
