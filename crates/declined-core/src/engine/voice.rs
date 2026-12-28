//! Appels et salons vocaux.
//!
//! Chacun chiffre ce qu'il émet avec SA clé, envoyée à chaque participant par sa session
//! privée. Quelqu'un arrive : la clé avance (il ne peut pas lire ce qui précède). Quelqu'un
//! part : nouvelle clé au hasard (il ne peut pas lire ce qui suit). Leur transport est dans [`media`].
//!
//! **Chemin.** Par défaut, une liaison directe et rien d'autre. Si l'un des deux cache son adresse IP
//! (réglage « par le relais », ou Tor), seulement un relais : il annonce où le joindre ([`CallVia`]),
//! n'a aucune prise UDP, et c'est l'autre qui se connecte. Avec Tor, trop lent pour bien s'entendre,
//! un appareil éphémère se branche en direct sur MON relais le temps de l'appel ; sur le relais de
//! quelqu'un d'autre, qui verrait mon adresse, on reste à travers Tor.

pub mod media;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use declined_crypto::CallKey;
use declined_proto::account::OwnMsg;
use declined_proto::wire::*;
use declined_proto::{decode, encode, ALPN_CALL};
use iroh::endpoint::Connection;

pub use media::Hub;

use super::{callplus::CallExtra, devices::device_addr, state::*, Engine};
use crate::channel_log::MsgOpKind;
use crate::model::*;
use crate::net::{self, Inbound, Net, NetOptions, RelayDesc};

#[derive(Clone, Default)]
pub struct Peer {
    pub joined_at: i64,
    pub mute: bool,
    pub deaf: bool,
    pub video: bool,
    pub streaming: bool,
    pub server_mute: bool,
    /// Cette personne cache son adresse : où la joindre.
    pub via: Option<CallVia>,
    /// Celui de ses appareils qui est dans l'appel. Une personne n'y est que d'un seul à la fois.
    pub node: [u8; 32],
}

/// Mon chemin pour un appel, quand je cache mon adresse.
pub struct Route {
    pub via: CallVia,
    /// Appareil éphémère, s'il en a fallu un.
    pub net: Option<Net>,
    /// Je n'ai pas demandé à cacher mon adresse pendant les appels : le relais ne sert qu'à se trouver.
    pub open: bool,
}

pub struct Mine {
    pub chan: String,
    pub space: String,
    pub me: Peer,
    pub key: CallKey,
    /// Ce que les bots présents peuvent lire de moi : mes ordres de spectateur, rien d'autre.
    pub orders: CallKey,
    /// J'ai lancé cet appel privé : c'est mon appli qui écrit « a commencé un appel ».
    pub caller: bool,
    pub ever: BTreeSet<Uid>,
    /// Appareils chez qui ça a déjà sonné.
    pub rung: BTreeSet<Uid>,
    /// Prévenus : leur version ne joue pas mes sons.
    pub deaf_to_mine: BTreeSet<Uid>,
    /// Dernier son perso joué, tant qu'on n'a pas vérifié qui l'a reçu.
    pub played: Option<Instant>,
    pub declined: BTreeSet<Uid>,
    /// Chuchotement (voir `callplus`).
    pub extra: CallExtra,
}

#[derive(Default)]
pub struct Voice {
    pub rooms: BTreeMap<String, BTreeMap<Uid, Peer>>,
    pub mine: Option<Mine>,
    pub ringing: BTreeMap<String, Uid>,
    /// Appel que tient un autre de mes appareils, et les gens qui y sont, d'après lui.
    pub elsewhere: Option<([u8; 32], String, BTreeSet<Uid>)>,
    pub hub: Arc<Mutex<Hub>>,
    /// Préparé pour l'appel que je vais rejoindre, puis utilisé.
    pub next: Option<Route>,
    pub route: Option<Route>,
    /// À fermer (voir call_tick).
    pub closing: Vec<Net>,
    /// Passage demandé à ma box (voir `passage`).
    pub passage: &'static str,
    /// Dernier son joué par chacun.
    /// Sons encore permis à chacun, et depuis quand ce compte est juste.
    pub sounds_at: BTreeMap<Uid, (f32, Instant)>,
    /// Ont déjà demandé un de mes sons : leur version les connaît.
    pub hears_mine: BTreeSet<Uid>,
    /// Sons perso des autres, en mémoire seulement : (empreinte, octets).
    pub heard: std::collections::VecDeque<(String, Arc<Vec<u8>>)>,
    /// Son perso demandé à chacun, pas encore arrivé (un à la fois).
    pub wanted: BTreeMap<Uid, super::sounds::Wanted>,
}

impl State {
    pub(super) fn voice_send(&mut self, to: &str, chan: &str, space: &str, msg: VoiceMsg) {
        let scope = Scope { space: space.into(), chan: chan.into() };
        // Ce qui n'a de sens que dans l'appel ne va qu'à l'appareil qui y est ; le reste, à tous.
        let to = match msg {
            VoiceMsg::Key { .. } | VoiceMsg::Sound { .. } => self.call_addr(to, chan),
            _ => to.into(),
        };
        self.enqueue(&to, &AppPayload::Voice { scope, msg }, false, None);
    }

    /// L'appareil par lequel cette personne est dans l'appel.
    pub(super) fn call_addr(&self, uid: &str, chan: &str) -> String {
        self.voice.rooms.get(chan).and_then(|r| r.get(uid)).map_or_else(|| uid.into(), |p| device_addr(uid, &p.node))
    }

    fn my_state_msg(&self) -> Option<(String, String, VoiceMsg)> {
        let m = self.voice.mine.as_ref()?;
        Some((
            m.chan.clone(),
            m.space.clone(),
            VoiceMsg::State { joined_at: m.me.joined_at, mute: m.me.mute, deaf: m.me.deaf, video: m.me.video, streaming: m.me.streaming, via: m.me.via.clone() },
        ))
    }

    /// Autres participants de mon appel.
    pub fn call_peers(&self) -> Vec<Uid> {
        let Some(m) = &self.voice.mine else { return Vec::new() };
        self.voice.rooms.get(&m.chan).map(|r| r.keys().filter(|u| **u != self.me).cloned().collect()).unwrap_or_default()
    }

    /// Ceux qui savent qui est dans ce vocal : les membres, et les bots à qui un administrateur l'a permis.
    pub fn voice_recipients(&self, chan: &str) -> Vec<Uid> {
        let mut v = self.recipients(chan);
        if let Some(st) = self.locate(chan).and_then(|(s, _)| self.spaces.get(&s)).map(|s| s.log.state()) {
            v.extend(self.audience(chan).into_iter().filter(|u| st.bots.get(u).is_some_and(|b| b.voice) && !v.contains(u)).collect::<Vec<_>>());
        }
        v
    }

    fn announce(&mut self) {
        let Some((chan, space, msg)) = self.my_state_msg() else { return };
        for u in self.voice_recipients(&chan) {
            self.voice_send(&u, &chan, &space, msg.clone());
        }
        let p = self.voice.mine.as_ref().expect("présent").me.clone();
        self.voice.rooms.entry(chan.clone()).or_default().insert(self.me.clone(), p);
        self.emit_voice(&chan);
        if let Some((scope, msg)) = self.own_voice_state() {
            self.tell_all(&OwnMsg::Voice { scope, msg }, false);
            self.tell_room();
        }
    }

    /// Dit à mes autres appareils qui est avec moi, pour qu'ils sachent qui retrouver avant de prendre la suite.
    pub(super) fn tell_room(&mut self) {
        if self.account.is_none() {
            return;
        }
        let Some(m) = &self.voice.mine else { return };
        let msg = OwnMsg::Room { chan: m.chan.clone(), people: self.call_peers() };
        self.tell_all(&msg, false);
    }

    /// Reprendre ici l'appel tenu ailleurs : ceux que je ne pourrais pas encore entendre depuis cet appareil. `None` :
    /// je n'y suis sur aucun autre. Zéro personne en tout : l'autre appareil ne l'a pas (encore) dit.
    fn not_here_yet(&self, chan: &str) -> Option<(Vec<Uid>, usize)> {
        let room = self.voice.rooms.get(chan)?;
        let there = room.get(&self.me).filter(|p| p.node != *self.device.node_id())?;
        let Some((_, _, people)) = self.voice.elsewhere.as_ref().filter(|(n, c, _)| c == chan && *n == there.node) else { return Some((vec![String::new()], 0)) };
        let humans: Vec<&Uid> = people.iter().filter(|u| !self.is_bot(u)).collect();
        let missing = humans.iter().filter(|u| !room.contains_key(**u) || !self.reaches(u)).map(|u| u.to_string()).collect();
        Some((missing, humans.len()))
    }

    fn send_key(&mut self, to: &[Uid]) {
        let Some(m) = &self.voice.mine else { return };
        let (chan, space) = (m.chan.clone(), m.space.clone());
        let Ok(key) = encode(&m.key) else { return };
        // Jamais à un bot : il joue du son, il n'en entend pas. Sans cette clé, ce qu'il recevrait est illisible.
        let (bots, to): (Vec<Uid>, Vec<Uid>) = to.iter().cloned().partition(|u| self.is_bot(u));
        self.send_orders_key(&bots);
        for u in &to {
            self.voice_send(u, &chan, &space, VoiceMsg::Key { key: key.clone() });
        }
        self.voice.hub.lock().unwrap().set_key(&self.voice.mine.as_ref().expect("présent").key);
    }

    /// Un bot qui diffuse une vidéo doit savoir qui la regarde, et rien de plus.
    fn send_orders_key(&mut self, bots: &[Uid]) {
        let Some(m) = self.voice.mine.as_ref().filter(|_| !self.bots.serving) else { return };
        let (scope, orders) = (Scope { space: m.space.clone(), chan: m.chan.clone() }, m.orders.clone());
        self.voice.hub.lock().unwrap().set_orders_key(&orders);
        for b in bots {
            let msg = encode(&orders).and_then(|key| encode(&declined_proto::extra::BotMsg::Watch { scope: scope.clone(), key }));
            if let Ok(msg) = msg {
                let to = self.call_addr(b, &scope.chan);
                self.enqueue(&to, &AppPayload::Bot(msg), false, None);
            }
        }
    }

    /// Je suis un bot dans ce vocal : de quoi lire les ordres de spectateur de cette personne.
    pub(super) fn on_orders_key(&mut self, from: &str, scope: &Scope, key: &[u8]) {
        let here = self.bots.serving && self.voice.mine.as_ref().is_some_and(|m| m.chan == scope.chan && m.space == scope.space);
        if let (true, Ok(key)) = (here && self.voice.rooms.get(&scope.chan).is_some_and(|r| r.contains_key(from)), decode::<CallKey>(key)) {
            self.voice.hub.lock().unwrap().add_key(from, &key);
        }
    }

    /// Appareil derrière lequel se trouve cette personne : le sien, ou celui annoncé pour l'appel.
    pub fn call_uid(&self, node: &[u8; 32]) -> Option<Uid> {
        let room = self.voice.mine.as_ref().and_then(|m| self.voice.rooms.get(&m.chan));
        let there = room.and_then(|r| r.iter().find(|(u, p)| **u != self.me && p.via.as_ref().is_some_and(|v| v.node == *node)));
        self.by_node.get(node).cloned().or_else(|| there.map(|(u, _)| u.clone()))
    }

    /// Les personnes que c'est à moi de joindre : celle qui cache son adresse attend l'autre.
    pub fn call_targets(&self) -> BTreeMap<Uid, Option<CallVia>> {
        let Some(m) = &self.voice.mine else { return BTreeMap::new() };
        let Some(r) = self.voice.rooms.get(&m.chan) else { return BTreeMap::new() };
        let mine = |u: &Uid, p: &Peer| match (&m.me.via, &p.via) {
            (None, Some(_)) => true,
            (Some(_), None) => false,
            _ => self.me < *u,
        };
        r.iter().filter(|(u, p)| **u != self.me && mine(u, p)).map(|(u, p)| (u.clone(), p.via.clone())).collect()
    }

    /// Dit au transport qui n'est joignable que par un relais. Une liaison de l'autre genre est fermée.
    fn set_paths(&mut self) {
        let Some(m) = &self.voice.mine else { return };
        let Some(r) = self.voice.rooms.get(&m.chan) else { return };
        let bots = r.keys().filter(|u| self.is_bot(u)).cloned().collect();
        let mut hub = self.voice.hub.lock().unwrap();
        hub.bots = bots;
        // Sans chemin particulier, je ne cache pas mon adresse : direct si possible, sinon par le relais.
        let open = self.voice.route.as_ref().is_none_or(|r| r.open);
        for (uid, p) in hub.peers.iter_mut() {
            p.open = open;
            let theirs = r.get(uid).and_then(|p| p.via.as_ref());
            let relay = [m.me.via.as_ref(), theirs].into_iter().flatten().map(|v| v.tor).reduce(|a, b| a || b);
            if relay.is_some() != p.relay.is_some() {
                if let Some(c) = p.conn.take() {
                    c.close(0u32.into(), b"");
                }
                p.since = Instant::now();
            }
            p.relay = relay;
        }
    }

    pub fn voice_join(&mut self, chan: &str, caller: bool, video: bool, tor: bool) -> Res<CallSession> {
        let mut next = self.voice.next.take();
        let r = self.join(chan, caller, video, tor, &mut next);
        self.voice.closing.extend(next.and_then(|r| r.net));
        r
    }

    fn join(&mut self, chan: &str, caller: bool, video: bool, tor: bool, next: &mut Option<Route>) -> Res<CallSession> {
        if tor && next.is_none() {
            return Err(NO_RELAY.into());
        }
        let (space, parent) = self.locate(chan).ok_or(Fail::from("salon introuvable"))?;
        if let Some(d) = self.dms.get(&space) {
            let p = d.peer.clone();
            self.can_talk(&p)?;
            if !self.is_known_by(&p) {
                return Err(MAIN_ONLY.into());
            }
        }
        if self.spaces.get(&space).is_some_and(|s| s.log.state().timeout_until(&self.me, now_ms()).is_some()) {
            return Err("Tu es exclu temporairement : tu ne peux pas rejoindre de salon vocal.".into());
        }
        if !self.grants(&self.me, chan).has(Permission::Connect) {
            return Err("Tu n'as pas la permission de rejoindre ce salon.".into());
        }
        if self.voice.mine.as_ref().is_some_and(|m| m.chan == chan) {
            return self.view_call().ok_or("appel".into());
        }
        let limit = self.spaces.get(&space).and_then(|s| s.log.state().channels.get(&parent)).map(|c| c.user_limit).unwrap_or(0);
        let here = self.voice.rooms.get(chan).map(|r| r.len()).unwrap_or(0) as u32;
        if limit > 0 && here >= limit && !self.grants(&self.me, chan).has(Permission::MoveMembers) {
            return Err("Ce salon vocal est complet.".into());
        }
        self.voice_leave();
        self.voice.ringing.remove(chan);
        self.tell_all(&OwnMsg::CallTaken { chan: chan.into() }, false);
        // Plus récent que ma présence sur un autre appareil, même si nos horloges diffèrent : c'est elle qui cède.
        let before = self.voice.rooms.values().filter_map(|r| r.get(&self.me)).map(|p| p.joined_at + 1).max().unwrap_or(0);
        self.voice.mine = Some(Mine {
            chan: chan.into(),
            space: space.clone(),
            me: Peer { joined_at: now_ms().max(before), node: *self.device.node_id(), video, via: next.as_ref().map(|r| r.via.clone()), ..Default::default() },
            key: CallKey::generate(0),
            orders: CallKey::generate(0),
            caller,
            ever: [self.me.clone()].into(),
            rung: BTreeSet::new(),
            deaf_to_mine: BTreeSet::new(),
            played: None,
            declined: BTreeSet::new(),
            extra: CallExtra::default(),
        });
        self.voice.route = next.take();
        let others = self.voice.rooms.get(chan).map(|r| r.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
        self.announce();
        self.send_key(&others);
        {
            let mut hub = self.voice.hub.lock().unwrap();
            for u in &others {
                hub.peers.entry(u.clone()).or_default();
            }
        }
        self.set_paths();
        if let Some(m) = &mut self.voice.mine {
            m.ever.extend(others);
        }
        for u in self.recipients(chan) {
            for k in self.queues(&u) {
                self.ring(&u, &k);
            }
        }
        self.wake.notify_one();
        self.emit_call();
        self.play_entrance();
        self.view_call().ok_or("appel".into())
    }

    /// Fait sonner sur un appareil d'une personne, une seule fois. Si elle n'est pas encore joignable (elle ou moi
    /// venons d'ouvrir l'appli), ça sonnera à sa connexion, pendant la première minute de l'appel.
    fn ring(&mut self, uid: &str, key: &str) {
        let online = self.is_up(key);
        let Some(m) = &mut self.voice.mine else { return };
        // Elle est déjà là, d'un autre appareil : ça ne sonne plus nulle part chez elle.
        if !m.caller || !online || now_ms() - m.me.joined_at > 60_000 || m.ever.contains(uid) || m.declined.contains(uid) || !m.rung.insert(key.into()) {
            return;
        }
        let (chan, space, video) = (m.chan.clone(), m.space.clone(), m.me.video);
        self.voice_send(&match super::devices::node_of(key) { Some(_) => key.to_string(), None => self.contacts.get(uid).map_or(uid.into(), |c| device_addr(uid, &c.node)) }, &chan, &space, VoiceMsg::Ring { video });
    }

    /// Refuse l'appel qui sonne dans cette conversation, s'il y en a un.
    pub fn voice_decline(&mut self, dm: &str) -> Res<()> {
        if let Some(u) = self.voice.ringing.remove(dm) {
            let scope = self.scope(dm)?;
            self.enqueue(&u, &AppPayload::Voice { scope, msg: VoiceMsg::Decline }, false, None);
            // Mes autres appareils se taisent aussi.
            self.tell_all(&declined_proto::account::OwnMsg::CallTaken { chan: dm.into() }, false);
        }
        Ok(())
    }

    pub fn voice_leave(&mut self) {
        let warned = if self.recorders.is_empty() { Vec::new() } else { self.call_peers() };
        let Some(m) = self.voice.mine.take() else { return };
        for u in warned {
            self.send_presence(&u); // l'appel est fini : ce que j'ai d'ouvert ne la regarde plus
        }
        for u in self.voice_recipients(&m.chan) {
            self.voice_send(&u, &m.chan, &m.space, VoiceMsg::Leave);
        }
        if self.account.is_some() {
            let scope = Scope { space: m.space.clone(), chan: m.chan.clone() };
            self.tell_all(&OwnMsg::Voice { scope, msg: VoiceMsg::Leave }, false);
        }
        self.voice.hub.lock().unwrap().close();
        self.voice.closing.extend(self.voice.route.take().and_then(|r| r.net));
        if let Some(r) = self.voice.rooms.get_mut(&m.chan) {
            r.remove(&self.me);
            if r.is_empty() {
                self.voice.rooms.remove(&m.chan);
            }
        }
        self.emit_voice(&m.chan);
        self.emit(CoreEvent::CallUpdated { call: None });
        if m.caller {
            let answered = m.ever.len() > 1;
            let dur = answered.then(|| (now_ms() - m.me.joined_at).max(0) as u64);
            let ttl = self.chan_ttl(&m.chan);
            let _ = self.publish(
                &m.chan,
                MsgOpKind::Post {
                    content: String::new(),
                    reply_to: None,
                    attachments: Vec::new(),
                    mention_everyone: false,
                    mentions: Vec::new(),
                    call: Some((dur, m.ever.into_iter().collect())),
                    ttl,
                    once: false,
                    poll: None,
                },
            );
        }
    }

    pub fn voice_set(&mut self, f: impl FnOnce(&mut Peer)) -> Res<()> {
        let Some(m) = &self.voice.mine else { return Ok(()) };
        let g = self.grants(&self.me, &m.chan.clone());
        let m = self.voice.mine.as_mut().expect("présent");
        let before = m.me.clone();
        f(&mut m.me);
        if (m.me.video && !before.video || m.me.streaming && !before.streaming) && !g.has(Permission::Video) {
            m.me = before;
            return Err("La vidéo n'est pas autorisée dans ce salon.".into());
        }
        if m.me.streaming {
            self.voice.hub.lock().unwrap().previews = self.settings.screen_previews;
        } else {
            self.voice.hub.lock().unwrap().share_over();
        }
        self.voice.hub.lock().unwrap().muted = m.me.mute || m.me.deaf && !self.bots.serving || m.me.server_mute || !g.has(Permission::Speak);
        self.announce();
        self.emit_call();
        Ok(())
    }

    pub fn voice_moderate(&mut self, chan: &str, user: &str, msg: VoiceMsg) -> Res<()> {
        let need = if matches!(msg, VoiceMsg::Disconnect { .. }) { Permission::MoveMembers } else { Permission::MuteMembers };
        if !self.may_moderate(&self.me, chan, user, need) {
            return Err("Tu n'as pas la permission de faire cela.".into());
        }
        let (space, _) = self.locate(chan).ok_or(Fail::from("salon"))?;
        for u in self.voice_recipients(chan) {
            self.voice_send(&u, chan, &space, msg.clone());
        }
        let me = self.me.clone();
        self.apply_moderation(&me, chan, &msg);
        Ok(())
    }

    /// Déplace quelqu'un vers un autre salon vocal. C'est son appli qui y entre, après avoir vérifié mon droit.
    pub fn voice_move(&mut self, chan: &str, user: &str, to: &str) -> Res<()> {
        let (space, _) = self.locate(chan).ok_or(Fail::from("salon"))?;
        if !self.may_be_moved(&self.me, chan, user, to) {
            return Err("Tu ne peux pas déplacer cette personne vers ce salon.".into());
        }
        if !self.voice.rooms.get(chan).is_some_and(|r| r.contains_key(user)) {
            return Err("Cette personne n'est pas dans ce salon vocal.".into());
        }
        self.voice_send(user, chan, &space, VoiceMsg::Move { user: user.into(), to: to.into() });
        Ok(())
    }

    fn may_be_moved(&self, by: &str, chan: &str, user: &str, to: &str) -> bool {
        let same = self.locate(chan).zip(self.locate(to)).is_some_and(|(a, b)| a.0 == b.0);
        let voice = self.locate(to).and_then(|(s, _)| self.spaces.get(&s)?.log.state().channels.get(to).map(|c| c.kind)) == Some(crate::model::ChannelKind::Voice);
        same && voice && chan != to && self.may_moderate(by, chan, user, Permission::MoveMembers) && self.grants(user, to).has(Permission::Connect)
    }

    fn may_moderate(&self, by: &str, chan: &str, target: &str, need: Permission) -> bool {
        let Some((space, _)) = self.locate(chan) else { return false };
        let Some(st) = self.spaces.get(&space).map(|s| s.log.state()) else { return false };
        !st.is_group && self.grants(by, chan).has(need) && (by == target || by == st.owner || (target != st.owner && st.top_rank(by) < st.top_rank(target)))
    }

    fn apply_moderation(&mut self, by: &str, chan: &str, msg: &VoiceMsg) {
        match msg {
            VoiceMsg::ServerMute { user, muted } if self.may_moderate(by, chan, user, Permission::MuteMembers) => {
                if let Some(p) = self.voice.rooms.get_mut(chan).and_then(|r| r.get_mut(user)) {
                    p.server_mute = *muted;
                }
                if *user == self.me {
                    if let Some(m) = &mut self.voice.mine {
                        m.me.server_mute = *muted;
                    }
                    let _ = self.voice_set(|_| {});
                } else if let Some(p) = self.voice.hub.lock().unwrap().peers.get_mut(user) {
                    p.muted = *muted;
                }
                self.emit_voice(chan);
                self.emit_call();
            }
            VoiceMsg::Disconnect { user } if self.may_moderate(by, chan, user, Permission::MoveMembers) => {
                if *user == self.me && self.voice.mine.as_ref().is_some_and(|m| m.chan == chan) {
                    self.voice_leave();
                    self.toast("info", "Un modérateur t'a déconnecté du salon vocal.");
                }
            }
            _ => {}
        }
    }

    pub fn on_voice(&mut self, from: &str, node: [u8; 32], scope: Scope, msg: VoiceMsg) {
        let chan = scope.chan.as_str();
        // Exclue, ou privée du droit d'entrer pendant qu'elle y était : son départ compte quand même, sinon elle y
        // resterait affichée.
        let may = matches!(msg, VoiceMsg::Leave) || self.grants(from, chan).has(Permission::Connect);
        if self.check_scope(from, &scope).is_err() || !may {
            return;
        }
        let space = scope.space.clone();
        let same = self.voice.mine.as_ref().is_some_and(|m| m.chan == chan);
        // L'appareil par lequel elle y est déjà.
        let there = self.voice.rooms.get(chan).and_then(|r| r.get(from)).map(|p| (p.node, p.joined_at));
        match msg {
            VoiceMsg::Ring { video: _ } => {
                let friend = self.contacts.get(from).is_some_and(|c| c.rec.rel == Relationship::Friend);
                let elsewhere = self.voice.rooms.get(chan).is_some_and(|r| r.contains_key(&self.me));
                if space.starts_with('s') || same || elsewhere || (space.starts_with('d') && !friend) || self.status == Status::Dnd {
                    return;
                }
                self.voice.ringing.insert(chan.into(), from.into());
                if let Some(d) = self.dms.get_mut(chan) {
                    d.open = true;
                    self.save_dm(chan);
                    self.emit_space(chan);
                }
                self.emit(CoreEvent::CallIncoming { dm_id: chan.into(), from_user_id: from.into() });
            }
            VoiceMsg::Decline => {
                if same {
                    let n = self.name_of(from);
                    self.toast("info", format!("{n} a refusé l'appel."));
                    if let Some(m) = &mut self.voice.mine {
                        m.declined.insert(from.into());
                    }
                    self.emit_call();
                }
            }
            VoiceMsg::State { joined_at, mute, deaf, video, streaming, via } => {
                // Un bot n'entre que là où un administrateur l'a permis.
                if self.spaces.get(&scope.space).is_some_and(|s| s.log.state().bots.get(from).is_some_and(|b| !b.voice)) {
                    return;
                }
                // Personne ne se fait passer, dans l'appel, pour l'appareil d'un autre.
                if via.as_ref().is_some_and(|v| self.by_node.get(&v.node).is_some_and(|u| u != from) || v.node == *self.device.node_id() || v.relays.is_empty() || v.relays.len() > 3 || v.relays.iter().any(|r| r.len() > 400)) {
                    return;
                }
                // Elle vient de changer d'appareil : ce que dit encore l'ancien ne compte plus.
                if there.is_some_and(|(n, t)| n != node && joined_at < t && self.is_up(&device_addr(from, &n))) {
                    return;
                }
                // Une personne n'est que dans un salon à la fois.
                let elsewhere: Vec<String> = self.voice.rooms.iter().filter(|(c, r)| c.as_str() != chan && r.contains_key(from)).map(|(c, _)| c.clone()).collect();
                for c in elsewhere {
                    self.peer_left(from, &c);
                }
                self.voice_doubt.remove(from);
                // Même salon, autre arrivée : son appli s'est arrêtée net et revient. Il lui faut une nouvelle clé.
                if self.voice.rooms.get(chan).and_then(|r| r.get(from)).is_some_and(|p| p.joined_at != joined_at || p.node != node) {
                    self.peer_left(from, chan);
                }
                let room = self.voice.rooms.entry(chan.into()).or_default();
                let old = room.insert(from.into(), Peer { joined_at, mute, deaf, video, streaming, server_mute: false, via, node });
                if let (Some(o), Some(p)) = (&old, room.get_mut(from)) {
                    p.server_mute = o.server_mute;
                }
                if same && old.is_none() {
                    // Arrivée : ma clé avance, tout le monde reçoit la nouvelle.
                    if let Some(m) = &mut self.voice.mine {
                        m.key = m.key.advance();
                        m.ever.insert(from.into());
                    }
                    self.voice.hub.lock().unwrap().peers.entry(from.into()).or_default();
                    if let Some((c, s, st)) = self.my_state_msg() {
                        self.voice_send(from, &c, &s, st);
                    }
                    let peers = self.call_peers();
                    self.send_key(&peers);
                    self.film_welcome(from);
                    self.tell_room();
                    if !self.recorders.is_empty() {
                        self.send_presence(from);
                    }
                    self.wake.notify_one();
                }
                if same {
                    self.set_paths();
                }
                self.emit_voice(chan);
                if same {
                    self.emit_call();
                }
            }
            VoiceMsg::Leave => {
                if self.voice.ringing.get(chan).is_some_and(|u| u == from) {
                    self.voice.ringing.remove(chan);
                    self.emit(CoreEvent::CallIncoming { dm_id: chan.into(), from_user_id: String::new() });
                }
                if there.is_some_and(|t| t.0 == node) {
                    self.peer_left(from, chan);
                }
            }
            VoiceMsg::Key { key } => {
                // Une version d'avant les bots donne sa clé à tout le monde : un bot n'en veut pas.
                if !same || there.is_some_and(|t| t.0 != node) || self.bots.serving {
                    return;
                }
                let Ok(key) = decode::<CallKey>(&key) else { return };
                self.voice.hub.lock().unwrap().add_key(from, &key);
            }
            VoiceMsg::Sound { id } => self.on_sound(from, chan, &id),
            VoiceMsg::Move { user, to } => {
                if user == self.me && same && self.may_be_moved(from, chan, &user, &to) {
                    self.emit(CoreEvent::VoiceMoved { channel_id: chan.into(), to_channel_id: to, by_user_id: from.into() });
                }
            }
            m @ (VoiceMsg::ServerMute { .. } | VoiceMsg::Disconnect { .. }) => self.apply_moderation(from, chan, &m),
        }
    }

    pub(super) fn peer_left(&mut self, uid: &str, chan: &str) {
        let Some(r) = self.voice.rooms.get_mut(chan) else { return };
        if r.remove(uid).is_none() {
            return;
        }
        if r.is_empty() {
            self.voice.rooms.remove(chan);
        }
        if self.voice.mine.as_ref().is_some_and(|m| m.chan == chan) {
            if let Some(c) = self.voice.hub.lock().unwrap().peers.remove(uid).and_then(|p| p.conn) {
                c.close(0u32.into(), b"");
            }
            self.extra_peer_left(uid);
            self.tell_room();
            // Départ : clé toute neuve, que la personne partie ne peut pas calculer.
            if let Some(m) = &mut self.voice.mine {
                m.key = CallKey::generate(m.key.generation().wrapping_add(1));
            }
            let peers = self.call_peers();
            self.send_key(&peers);
            self.emit_call();
            if !self.recorders.is_empty() {
                self.send_presence(uid); // partie avant moi : l'alerte ne la suit pas
            }
        }
        self.emit_voice(chan);
    }

    /// Un appareil d'une personne s'est déconnecté.
    pub(super) fn voice_device_gone(&mut self, uid: &str, node: &[u8; 32]) {
        let rooms: Vec<String> = self.voice.rooms.iter().filter(|(_, r)| r.get(uid).is_some_and(|p| p.node == *node)).map(|(c, _)| c.clone()).collect();
        for c in rooms {
            self.peer_left(uid, &c);
        }
        if self.contacts.get(uid).is_none_or(|c| !c.online) {
            self.voice.ringing.retain(|_, u| u != uid);
        }
    }

    // ------------------------------------------------------------ mes autres appareils

    pub(super) fn own_voice_state(&self) -> Option<(Scope, VoiceMsg)> {
        self.account.as_ref()?;
        self.my_state_msg().map(|(chan, space, m)| (Scope { space, chan }, m))
    }

    /// Je suis (ou je ne suis plus) dans un appel sur un autre de mes appareils.
    pub(super) fn on_own_voice(&mut self, via: [u8; 32], scope: Scope, msg: VoiceMsg) {
        let chan = scope.chan.as_str();
        if self.locate(chan).is_none_or(|(s, _)| s != scope.space) {
            return;
        }
        match msg {
            VoiceMsg::State { joined_at, mute, deaf, video, streaming, via: relay } => {
                match self.voice.mine.as_ref().map(|m| m.me.joined_at) {
                    Some(mine) if (mine, self.device.node_id()) >= (joined_at, &via) => return, // c'est l'autre qui va partir
                    Some(_) => {
                        self.voice_leave();
                        self.toast("info", "Ton appel continue sur un autre de tes appareils.");
                    }
                    None => {}
                }
                let room = self.voice.elsewhere.take().filter(|e| e.0 == via && e.1 == scope.chan);
                self.own_voice_gone(&via);
                self.voice.elsewhere = room;
                self.voice.rooms.entry(chan.into()).or_default().insert(self.me.clone(), Peer { joined_at, mute, deaf, video, streaming, server_mute: false, via: relay, node: via });
                self.stop_ringing(chan);
                self.emit_voice(chan);
            }
            VoiceMsg::Leave => self.own_voice_gone(&via),
            _ => {}
        }
    }

    pub(super) fn own_voice_gone(&mut self, node: &[u8; 32]) {
        let me = self.me.clone();
        self.voice.elsewhere.take_if(|e| e.0 == *node);
        let rooms: Vec<String> = self.voice.rooms.iter().filter(|(_, r)| r.get(&me).is_some_and(|p| p.node == *node)).map(|(c, _)| c.clone()).collect();
        for c in rooms {
            if let Some(r) = self.voice.rooms.get_mut(&c) {
                r.remove(&me);
                if r.is_empty() {
                    self.voice.rooms.remove(&c);
                }
            }
            self.emit_voice(&c);
        }
    }

    /// Répondu ou refusé ailleurs.
    pub(super) fn stop_ringing(&mut self, chan: &str) {
        if self.voice.ringing.remove(chan).is_some() {
            self.emit(CoreEvent::CallIncoming { dm_id: chan.into(), from_user_id: String::new() });
        }
    }

    /// Quelqu'un s'est déconnecté, ou a quitté un serveur.
    pub fn voice_forget(&mut self, uid: &str, space: Option<&str>) {
        let rooms: Vec<String> = self.voice.rooms.iter().filter(|(_, r)| r.contains_key(uid)).map(|(c, _)| c.clone()).collect();
        for c in rooms {
            if space.is_none_or(|s| self.locate(&c).is_none_or(|(x, _)| x == s)) {
                self.peer_left(uid, &c);
            }
        }
        self.voice.ringing.retain(|_, u| u != uid);
    }

    /// Une personne se connecte : lui dire si je suis dans un vocal qu'elle voit.
    /// `to` : l'appareil qui vient d'arriver, ou tous.
    pub fn voice_connected(&mut self, uid: &str, to: &str) {
        let Some((chan, space, msg)) = self.my_state_msg() else { return };
        if self.voice_recipients(&chan).iter().any(|u| u == uid) {
            self.voice_send(to, &chan, &space, msg);
            for k in self.queues(to) {
                self.ring(uid, &k);
            }
        }
    }

    // ------------------------------------------------------------ vues

    fn peer_view(&self, chan: &str, uid: &str, p: &Peer) -> VoiceState {
        let hub = self.voice.hub.lock().unwrap();
        VoiceState {
            user_id: uid.into(),
            channel_id: chan.into(),
            self_mute: p.mute,
            self_deaf: p.deaf,
            server_mute: p.server_mute,
            server_deaf: false,
            video: p.video,
            streaming: p.streaming,
            speaking: false,
            joined_at: p.joined_at,
            direct_unavailable: hub.peers.get(uid).is_some_and(|m| m.warned),
            whispering_to_me: self.voice.mine.as_ref().is_some_and(|m| m.chan == chan && m.extra.whispering.contains(uid)),
        }
    }

    pub fn view_voice(&self, chan: &str) -> Vec<VoiceState> {
        let mut v: Vec<_> = self.voice.rooms.get(chan).map(|r| r.iter().map(|(u, p)| self.peer_view(chan, u, p)).collect()).unwrap_or_default();
        v.sort_by(|a: &VoiceState, b| (a.joined_at, &a.user_id).cmp(&(b.joined_at, &b.user_id)));
        v
    }

    pub fn view_call(&self) -> Option<CallSession> {
        let m = self.voice.mine.as_ref()?;
        let participants = self.view_voice(&m.chan);
        let ping = {
            let hub = self.voice.hub.lock().unwrap();
            hub.peers.values().filter_map(|p| p.conn.as_ref().and_then(net::rtt_ms)).max()
        };
        Some(CallSession {
            channel_id: m.chan.clone(),
            server_id: m.space.starts_with('s').then(|| m.space.clone()),
            started_at: participants.iter().map(|p| p.joined_at).min().unwrap_or(m.me.joined_at),
            participants,
            ping,
            quality: match ping {
                Some(p) if p > 250 => "bad",
                Some(p) if p > 120 => "medium",
                _ => "good",
            }
            .into(),
            ringing: self.audience(&m.chan).into_iter().filter(|u| m.caller && !m.ever.contains(u) && !m.declined.contains(u)).collect(),
            declined: m.declined.iter().cloned().collect(),
            answered: m.ever.len() > 1,
            whisper: m.extra.whisper.iter().cloned().collect(),
            mic: m.extra.mic_view(),
            film: m.extra.film_view(),
            passage: if self.voice.passage.is_empty() { "off" } else { self.voice.passage }.into(),
        })
    }

    pub fn emit_voice(&self, chan: &str) {
        self.emit(CoreEvent::VoiceUpdated { channel_id: chan.into(), states: self.view_voice(chan) });
    }

    pub fn emit_call(&self) {
        self.emit(CoreEvent::CallUpdated { call: self.view_call() });
    }
}

const MAIN_ONLY: &str = "Cette personne a une version de Declined qui ne connaît pas encore tes autres appareils. Appelle-la depuis ton appareil principal.";
const NO_RELAY: &str = "Pour cacher ton adresse IP pendant un appel, il faut un relais. Ajoute-en un dans Paramètres, Relais et réseau.";

impl Engine {
    /// Avant de continuer ici un appel tenu sur un autre de mes appareils : attend d'être relié à ceux qui y sont.
    /// L'autre raccroche dès que j'arrive ; entrer trop tôt, c'était se retrouver seul.
    pub async fn gather(self: &Arc<Self>, chan: &str) -> Res<()> {
        let start = Instant::now();
        let limit = Duration::from_secs(if self.tor() { 30 } else { 12 });
        loop {
            let missing = self.st.lock().await.not_here_yet(chan);
            let Some((missing, all)) = missing.filter(|(m, _)| !m.is_empty()) else { return Ok(()) };
            if start.elapsed() > if all == 0 { Duration::from_millis(1500) } else { limit } {
                if missing.len() < all || all == 0 {
                    return Ok(()); // le plus gros est là, les autres suivront
                }
                let st = self.st.lock().await;
                let who = if all == 1 { st.name_of(&missing[0]) } else { "les autres".into() };
                return Err(Fail(format!("Cet appareil n'arrive pas encore à joindre {who}. L'appel continue sur ton autre appareil : réessaie dans un instant.")));
            }
            if start.elapsed().as_millis() % 3000 < 100 {
                let known = self.st.lock().await.recipients(chan);
                self.look_for(&known);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Avant de rejoindre un appel : si je cache mon adresse, prépare le chemin par un relais.
    pub async fn open_route(self: &Arc<Self>) -> Res<()> {
        let tor = self.tor_proxy.is_some();
        let (hide, relays) = {
            let st = self.st.lock().await;
            (st.settings.relay_calls, st.relays.iter().map(|r| (r.desc.clone(), r.mailbox.as_ref().is_some_and(|m| !m.lent))).collect::<Vec<_>>())
        };
        if !hide && !tor {
            return Ok(());
        }
        // Avec Tor, seul un relais où j'ai mon accès peut voir mon adresse, pas celui d'un ami (repris ou prêté).
        let open: Vec<RelayDesc> = relays.iter().filter(|(_, mine)| *mine || !tor).filter_map(|(d, _)| RelayDesc::parse(d)).filter(|d| !d.tor_only()).collect();
        let main = self.net();
        let direct = tor && !main.is_hidden() && !relays.is_empty();
        let route = if direct {
            let descs: Vec<String> = relays.iter().map(|(d, _)| d.clone()).filter(|d| d.len() <= 400).take(3).collect();
            Route { via: CallVia { node: main.node_id(), relays: descs, tor }, net: None, open: true }
        } else if open.is_empty() && tor && !relays.is_empty() || main.is_hidden() && !tor && !open.is_empty() {
            let relays = relays.into_iter().map(|(d, _)| d).filter(|d| d.len() <= 400).take(3).collect();
            Route { via: CallVia { node: main.node_id(), relays, tor }, net: None, open: false }
        } else if open.is_empty() {
            return Err(NO_RELAY.into());
        } else {
            let via = |node| CallVia { node, relays: open.iter().map(ToString::to_string).filter(|d| d.len() <= 400).take(3).collect(), tor: false };
            let net = self.call_net(NetOptions { relays: open.clone(), hidden: true, ..Default::default() }, 3).await?;
            Route { via: via(net.node_id()), net: Some(net), open: false }
        };
        let mut st = self.st.lock().await;
        let old = st.voice.next.replace(route);
        st.voice.closing.extend(old.and_then(|r| r.net));
        Ok(())
    }

    /// Appareil éphémère d'un appel. Rendu branché au relais, avant qu'on l'annonce : sinon les premiers
    /// paquets de l'autre se perdent.
    async fn call_net(self: &Arc<Self>, opt: NetOptions, wait: u64) -> Res<Net> {
        let (net, mut rx) = Net::start(rand::random(), opt).await?;
        let me = self.clone();
        self.spawn(async move {
            while let Some(ev) = rx.recv().await {
                if let Inbound::Connection { from, alpn, conn } = ev {
                    if alpn == ALPN_CALL {
                        me.spawn(me.clone().accept_call(from, conn));
                    }
                }
            }
        });
        let t = Instant::now();
        while !net.relay_connected() && t.elapsed() < Duration::from_secs(wait) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Ok(net)
    }

    pub(super) async fn dial_call(&self, uid: &str, via: Option<CallVia>) -> Res<Connection> {
        let Some(v) = via else {
            let to = {
                let st = self.st.lock().await;
                st.voice.mine.as_ref().map_or_else(|| uid.to_string(), |m| st.call_addr(uid, &m.chan))
            };
            return self.dial(&to, ALPN_CALL).await;
        };
        let urls = |l: &[String]| l.iter().filter_map(|r| Some(RelayDesc::parse(r)?.url)).collect::<Vec<_>>();
        // Même relais que moi : par mon appareil éphémère. Sinon par ma connexion habituelle (Tor compris).
        let mut relays = v.relays.clone();
        let shared = {
            let st = self.st.lock().await;
            let r = st.voice.route.as_ref();
            // (Relais ajouté depuis peu : ma connexion habituelle n'est pas encore cachée, elle ne sert pas.)
            r.filter(|r| !self.net().is_hidden() || urls(&r.via.relays).iter().any(|u| urls(&v.relays).contains(u))).and_then(|r| r.net.clone())
        };
        if shared.is_some() {
            // Cet appareil éphémère sort sans Tor : il ne va que vers les relais que J'AI choisis, jamais vers
            // un autre glissé dans l'annonce.
            let st = self.st.lock().await;
            let mine = st.voice.route.as_ref().map(|r| urls(&r.via.relays)).unwrap_or_default();
            relays.retain(|r| RelayDesc::parse(r).is_some_and(|d| mine.contains(&d.url)));
        }
        let net = shared.unwrap_or_else(|| self.net());
        net.add_peer(v.node, &relays, &[]).await;
        Ok(net.dial(v.node, ALPN_CALL).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use declined_proto::ALPN_FILE;

    /// Par la vraie couche réseau : celui qui appelle ET celui qui reçoit la connexion mesurent la
    /// liaison et règlent leur débit. Une connexion de fichiers garde son fonctionnement habituel.
    #[tokio::test(flavor = "multi_thread")]
    async fn both_ends_of_a_call_control_their_rate() {
        let (a, _ra) = Net::start([1; 32], NetOptions::default()).await.unwrap();
        let (b, mut rb) = Net::start([2; 32], NetOptions::default()).await.unwrap();
        let port = b.endpoint().bound_sockets().into_iter().find(|s| s.is_ipv4()).unwrap().port();
        a.add_peer(b.node_id(), &[], &[format!("127.0.0.1:{port}")]).await;
        for (alpn, call) in [(ALPN_CALL, true), (ALPN_FILE, false)] {
            let ca = a.dial(b.node_id(), alpn).await.unwrap();
            let cb = loop {
                if let Some(Inbound::Connection { conn, .. }) = rb.recv().await {
                    break conn;
                }
            };
            if call {
                for c in [&ca, &cb] {
                    let hub = Arc::new(Mutex::new(Hub::default()));
                    hub.lock().unwrap().peers.insert("aa".into(), Default::default());
                    media::attach(&hub, "aa", c.clone());
                }
            }
            for _ in 0..20 {
                for c in [&ca, &cb] {
                    c.send_datagram(vec![0u8; 200].into()).unwrap();
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            for (who, c) in [("appelant", &ca), ("appelé", &cb)] {
                let (rtt, on) = media::measured(c).unwrap_or_else(|| panic!("{who} : débit non contrôlé"));
                assert!(on == call && rtt < Duration::from_millis(60), "{who} : {rtt:?}, appel : {on}");
            }
        }
    }
}
