//! Vie privée dans la durée : baux de lecture, ordres d'effacement, messages éphémères,
//! sauvegarde.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use declined_crypto::{Fingerprint, LeaseGrant, LeaseKey, LeaseRevocation, WipeOrder, WipeScope};
use declined_proto::wire::*;
use declined_proto::{decode, encode};
use serde::{Deserialize, Serialize};

use super::state::*;
use crate::ids;
use crate::channel_log::{MsgOp, MsgOpKind};
use crate::model::*;

const DAY_S: u64 = 86_400;
/// Au-delà, c'est l'horloge du PC qui est fausse, pas une longue absence.
const CLOCK_JUMP: i64 = 400 * 86_400_000;
/// Heure retenue en avance de plus que ça sur le PC : elle venait d'un mauvais réglage, corrigé
/// depuis. En deçà, on garde l'heure retenue (reculer un peu l'horloge ne prolonge pas un bail).
const CLOCK_BACK: i64 = 2 * 86_400_000;
/// Bail provisoire quand l'auteur ne nous a pas encore donné le sien (message transmis par un tiers).
const PROVISIONAL_DAYS: i64 = 30;
/// Un journal inutilisé quitte la mémoire.
const LOG_IDLE: Duration = Duration::from_secs(240);

/// Contenu d'un fichier de secours. Ni sessions ni clés d'appareil : restaurer d'anciennes clés
/// de session ferait réutiliser des clés de message.
#[derive(Serialize, Deserialize)]
pub struct Backup {
    /// Identités séparées.
    pub personas: Vec<Backup>,
    pub version: u32,
    pub identity: Vec<u8>,
    pub device_secret: [u8; 32],
    pub created_at: i64,
    pub profile: Profile,
    pub card_rev: u64,
    pub settings: String,
    pub relays: Vec<RelayRec>,
    pub contacts: Vec<(Uid, ContactRec)>,
    pub dms: Vec<(String, DmRec)>,
    pub spaces: Vec<(String, SpaceRec, Vec<Signed>)>,
    pub assets: Vec<Vec<u8>>,
    /// Décorations importées : (image, genre, nom).
    pub decorations: Vec<(String, String, String)>,
    pub chans: Vec<(String, ChanRec)>,
    pub leases: Vec<(String, LeaseRec)>,
    pub wiped: Vec<((String, Uid), i64)>,
    /// (salon, opération, contenu, auteur, bail)
    pub messages: Vec<(String, String, Vec<u8>, Uid, Option<String>)>,
    /// Elles restent cachées après une restauration, avec le même code.
    pub hidden: BTreeSet<String>,
    pub hidden_code: Option<([u8; 16], [u8; 32])>,
    pub folders: Vec<ServerFolder>,
}

impl Backup {
    pub(super) fn empty() -> Self {
        Backup {
            personas: Vec::new(),
            version: 0,
            identity: Vec::new(),
            device_secret: [0; 32],
            created_at: 0,
            profile: Profile::default(),
            card_rev: 0,
            settings: String::new(),
            relays: Vec::new(),
            contacts: Vec::new(),
            dms: Vec::new(),
            spaces: Vec::new(),
            assets: Vec::new(),
            decorations: Vec::new(),
            chans: Vec::new(),
            leases: Vec::new(),
            wiped: Vec::new(),
            messages: Vec::new(),
            hidden: BTreeSet::new(),
            hidden_code: None,
            folders: Vec::new(),
        }
    }
}

/// Écart d'horloge admis entre deux appareils, pour un ordre d'effacement.
pub(super) const CLOCK_SLACK: i64 = 10 * 60_000;

impl State {
    /// Heure fiable : ne recule jamais, même si l'horloge du PC est reculée.
    pub fn safe_now(&self) -> i64 {
        let now = now_ms();
        if self.clock_is_wrong() {
            self.clock
        } else if self.clock > now + CLOCK_BACK {
            now
        } else {
            now.max(self.clock)
        }
    }

    /// L'heure du PC a fait un bond invraisemblable (pile morte, mauvais réglage) : on ne
    /// détruit rien sur cette base.
    pub fn clock_is_wrong(&self) -> bool {
        self.clock > 0 && now_ms() > self.clock + CLOCK_JUMP
    }

    /// À l'ouverture. Une heure déjà signalée comme suspecte au lancement précédent, et que
    /// personne n'a corrigée, est la bonne : le PC est resté éteint très longtemps.
    pub fn settle_clock(&mut self) {
        let doubt: i64 = self.store.get("clock_doubt").ok().flatten().unwrap_or(0);
        if doubt == 0 {
            return;
        }
        if self.clock_is_wrong() && now_ms() >= doubt {
            self.clock = now_ms();
            let _ = self.store.put("clock", &self.clock);
        }
        if !self.clock_is_wrong() {
            let _ = self.store.put("clock_doubt", &0i64);
        }
    }

    // ------------------------------------------------------------ baux reçus

    /// Clé qui scelle ce que j'enregistre de cette personne.
    pub fn lease_for(&mut self, author: &str) -> (String, LeaseKey) {
        let now = self.safe_now();
        let best = self.leases.iter().filter(|(_, l)| l.author == author && l.expires_at > now).max_by_key(|(_, l)| (l.seq, l.expires_at));
        if let Some((id, l)) = best {
            return (id.clone(), l.key.clone());
        }
        let key = LeaseKey::generate();
        let id = hex::encode(key.id);
        let rec = LeaseRec { author: author.into(), key: key.clone(), expires_at: now + PROVISIONAL_DAYS * DAY_S as i64 * 1000, seq: 0 };
        let _ = self.store.put_record("lease", &id, &rec);
        self.leases.insert(id.clone(), rec);
        (id, key)
    }

    pub fn on_lease(&mut self, from: &str, g: LeaseGrant) -> Res<()> {
        let now = self.safe_now();
        let who = self.identity_of(from).ok_or(Fail::from("inconnu"))?;
        // L'émetteur a pu poster ce bail il y a des jours : seule l'échéance compte.
        g.verify(&who, now as u64 / 1000)?;
        if g.recipient != self.fingerprint() {
            return Err("bail d'un autre".into());
        }
        let until = (g.expires_at.min(1 << 40) as i64) * 1000;
        let (id, seq) = (hex::encode(g.key.id), g.seq.saturating_add(1));
        if self.leases.get(&id).is_some_and(|l| l.seq >= seq || l.author != from) {
            return Ok(());
        }
        self.leases.insert(id.clone(), LeaseRec { author: from.into(), key: g.key, expires_at: until, seq });
        // Le nouveau terme vaut aussi pour ce qui avait été rangé avant.
        for l in self.leases.values_mut().filter(|l| l.author == from) {
            l.expires_at = until;
        }
        let recs: Vec<_> = self.leases.iter().filter(|(_, l)| l.author == from).map(|(i, l)| (i.clone(), l.clone())).collect();
        for (i, l) in recs {
            self.store.put_record("lease", &i, &l)?;
        }
        Ok(())
    }

    pub fn on_revocation(&mut self, from: &str, r: &LeaseRevocation) -> Res<()> {
        r.verify(&self.identity_of(from).ok_or(Fail::from("inconnu"))?)?;
        let hit: Vec<_> = self
            .leases
            .iter()
            .filter(|(i, l)| l.author == from && r.lease_id.is_none_or(|id| hex::encode(id) == **i))
            .map(|(i, _)| i.clone())
            .collect();
        for id in hit {
            self.kill_lease(&id);
        }
        self.wipe_user(from, end_of(r.issued_at), None);
        Ok(())
    }

    /// Détruit une clé de bail : ce qu'elle scellait devient illisible, puis disparaît.
    fn kill_lease(&mut self, id: &str) {
        self.leases.remove(id);
        let _ = self.store.delete_record("lease", id);
        let _ = self.store.delete_by_lease(id);
    }

    // ------------------------------------------------------------ mes baux

    /// Donne (ou prolonge, au plus deux fois par jour) à une personne le droit de garder mes messages.
    pub fn ensure_lease(&mut self, uid: &str) {
        // Confié à mon appareil principal, un renouvellement passerait pour fait alors qu'il n'est pas parti.
        if !self.reaches(uid) {
            return;
        }
        let Some(c) = self.contacts.get(uid).filter(|c| !c.transient) else { return };
        let now = now_ms() as u64 / 1000;
        let until = now + self.settings.lease_days.clamp(1, 3650) as u64 * DAY_S;
        let fp: Fingerprint = c.identity.fingerprint();
        let g = match self.my_leases.get(uid) {
            Some(g) if now < g.issued_at + DAY_S / 2 && g.expires_at.abs_diff(until) < DAY_S => return,
            // Numéros épuisés (un appareil volé a pu les pousser au bout) : un bail neuf, avec une autre clé.
            Some(g) => g.renew(&self.identity, now, until).or_else(|_| LeaseGrant::issue(&self.identity, &fp, &LeaseKey::generate(), now, until)),
            None => LeaseGrant::issue(&self.identity, &fp, &LeaseKey::generate(), now, until),
        };
        match g.map_err(Fail::from).and_then(|g| Ok((encode(&g)?, g))) {
            Ok((bytes, g)) => {
                let _ = self.store.put_record("mylease", uid, &g);
                self.tell_lease(uid, &g);
                self.my_leases.insert(uid.into(), g);
                self.enqueue(uid, &AppPayload::LeaseGrant(bytes), true, None);
            }
            Err(e) => tracing::error!("bail : {e}"),
        }
    }

    /// Un appareil retiré connaissait les clés de tous mes baux, et a pu en fausser les numéros : tout est neuf.
    pub(super) fn replace_all_leases(&mut self) {
        for u in std::mem::take(&mut self.my_leases).into_keys() {
            let _ = self.store.delete_record("mylease", &u);
        }
        self.renew_all_leases();
    }

    pub fn renew_all_leases(&mut self) {
        for u in self.everyone() {
            self.ensure_lease(&u);
        }
    }

    // ------------------------------------------------------------ effacement

    pub fn on_wipe(&mut self, from: &str, w: &WipeOrder) -> Res<()> {
        w.verify(&self.identity_of(from).ok_or(Fail::from("inconnu"))?, &self.fingerprint())?;
        let until = end_of(w.issued_at);
        match w.scope {
            // Elle a écrit APRÈS la signature de cet ordre : il vient d'une copie volée, pas d'elle. Ce qu'il
            // vise est effacé, mais la relation et la suite restent.
            WipeScope::Everything if self.wrote_after(from, until) => self.wipe_user(from, until, None),
            WipeScope::Everything => {
                self.wipe_user(from, until, None);
                let ids: Vec<_> = self.leases.iter().filter(|(_, l)| l.author == from).map(|(i, _)| i.clone()).collect();
                for id in ids {
                    self.kill_lease(&id);
                }
                // Son identité vient d'être détruite : il ne reste rien à garder d'elle.
                let gone = self.contacts.get(from).map(|c| profile_assets(&c.card.profile)).unwrap_or_default();
                if let Some(c) = self.contacts.get_mut(from) {
                    c.card.profile = erased_profile();
                    (c.card.relays, c.card.direct) = (Vec::new(), Vec::new());
                    c.rec.card = Signed { body: encode(&c.card)?, sig: Vec::new() };
                    // Bloquée, elle le reste : sinon cet ordre suffirait à se débloquer.
                    if c.rec.rel != Relationship::Blocked {
                        c.rec.rel = Relationship::None;
                    }
                    c.rec.note.clear();
                    c.rec.mailbox = None;
                    c.peer.devices.iter_mut().for_each(|d| d.mailbox = None);
                    c.custom = None;
                }
                // Ses images, sauf celles que quelqu'un d'autre (ou moi) utilise aussi.
                for h in gone {
                    if !self.asset_used(&h) {
                        self.assets.remove(&h);
                        let _ = self.store.delete_record("asset", &hex::encode(h));
                    }
                }
                self.save_contact(from);
                self.save_peer(from);
                self.forget_queues(from);
                self.need_compact = true;
                self.emit_user(from);
            }
            WipeScope::Conversation(b) => {
                let space = self.dms.keys().chain(self.spaces.keys()).find(|s| ids::raw(s) == Some(b)).cloned();
                if let Some(s) = space {
                    self.wipe_user(from, until, Some(&s));
                }
            }
        }
        Ok(())
    }

    fn wrote_after(&mut self, uid: &str, t: i64) -> bool {
        let chans: Vec<String> = self.chans.keys().cloned().collect();
        chans.iter().any(|c| self.log(c).ops().any(|o| o.author == uid && o.at > t))
    }

    /// Efface tout ce qu'une personne a écrit jusqu'à `until`, partout ou dans une conversation.
    ///
    /// `until` vient d'un ordre signé, mais sa date est celle de l'horloge de l'auteur, ou de qui a volé un de
    /// ses appareils. Datée de loin, elle ferait refuser en silence tout ce qu'il écrira d'ici là : on n'efface
    /// que ce qui peut exister, et une date à plus de dix minutes d'ici ne vaut pas mieux que « maintenant ».
    pub fn wipe_user(&mut self, uid: &str, until: i64, space: Option<&str>) {
        let now = now_ms();
        self.erase_from(uid, until.min(now + DAY_S as i64 * 1000), space);
        let until = if until > now + CLOCK_SLACK { now } else { until };
        // On s'en souvient : quelqu'un qui n'a pas reçu l'ordre ne pourra pas les faire revenir.
        let spaces: Vec<String> = match space {
            Some(s) => vec![s.into()],
            None => {
                let mut v: Vec<_> = self.spaces.keys().cloned().collect();
                v.push(dm_id(&self.me, uid));
                v
            }
        };
        for sp in spaces {
            self.mark_wiped(&sp, uid, until);
        }
    }

    fn mark_wiped(&mut self, space: &str, uid: &str, until: i64) {
        let k = (space.to_string(), uid.to_string());
        let u = self.wiped.get(&k).copied().unwrap_or(0).max(until);
        let _ = self.store.put_record("wiped", &format!("{space}/{uid}"), &u);
        self.wiped.insert(k, u);
    }

    /// Rend, par conversation, la date du dernier contenu effacé.
    fn erase_from(&mut self, uid: &str, until: i64, space: Option<&str>) -> Vec<(String, i64)> {
        let mut last = Vec::new();
        let chans: Vec<(String, String)> =
            self.chans.iter().filter(|(_, r)| space.is_none_or(|s| s == r.space)).map(|(c, r)| (c.clone(), r.space.clone())).collect();
        for (chan, sp) in chans {
            let files: Vec<_> = self
                .log(&chan)
                .messages()
                .filter(|m| m.author == uid && m.at <= until)
                .flat_map(|m| m.attachments.iter().map(|a| (a.id.clone(), m.id.clone())))
                .collect();
            let ops: Vec<(String, i64)> = self.log(&chan).ops().filter(|o| o.author == uid && o.at <= until).map(|o| (o.id.clone(), o.at)).collect();
            let Some(newest) = ops.iter().map(|o| o.1).max() else { continue };
            last.push((sp.clone(), newest));
            for (f, msg) in files {
                self.forget_file_of(&f, uid, &msg);
            }
            let scope = Scope { space: sp.clone(), chan: chan.clone() };
            for (o, _) in &ops {
                self.erase_op(&scope, o);
            }
            let msgs = self.log(&chan).wipe_author(uid, until);
            if let Some(r) = self.chans.get_mut(&chan) {
                r.messages = r.messages.saturating_sub(msgs.len() as u32);
                r.unread = 0;
                r.mentions = 0;
            }
            self.save_chan(&chan);
            for m in msgs {
                self.emit(CoreEvent::MessageDeleted { channel_id: chan.clone(), message_id: m });
            }
            self.emit_space(&sp);
        }
        self.need_compact = true;
        last
    }

    /// Cette image sert-elle à quelqu'un que je connais, à un serveur ou à moi ?
    pub fn asset_used(&self, h: &AssetHash) -> bool {
        let hx = hex::encode(h);
        profile_assets(&self.profile).contains(h)
            || self.store.get_record::<(String, String)>("decoration", &hx).ok().flatten().is_some()
            || self.is_hook_face(h)
            || self.contacts.values().any(|c| profile_assets(&c.card.profile).contains(h))
            || self.spaces.values().any(|s| s.log.state().blobs().any(|b| *b == hx))
    }

    /// Efface une image ou un son dont plus rien ne se sert.
    pub fn drop_unused_asset(&mut self, h: &AssetHash) {
        if !self.asset_used(h) && self.assets.remove(h) {
            let _ = self.store.delete_record("asset", &hex::encode(h));
            self.need_compact = true;
        }
    }

    /// « Effacer mes messages » d'une conversation, chez moi et chez tous les autres.
    pub fn wipe_mine(&mut self, space: &str) -> Res<()> {
        let id = ids::raw(space).ok_or(Fail::from("conversation introuvable"))?;
        let w = WipeOrder::issue(&self.identity, None, WipeScope::Conversation(id), now_ms() as u64 / 1000);
        let bytes = encode(&w)?;
        let to: Vec<Uid> = match self.dms.get(space) {
            Some(d) => vec![d.peer.clone()],
            None => self.member_ids(space),
        };
        self.send_mine(&to, &AppPayload::Wipe(bytes), None, Vec::new());
        let me = self.me.clone();
        self.drop_capsules(|r| r.space == space);
        self.wipe_user(&me, now_ms(), Some(space));
        Ok(())
    }

    /// Bouton panique : prépare les ordres d'effacement, déjà chiffrés, pour chacun.
    pub fn panic_orders(&mut self) -> Vec<(Uid, [u8; 32], Option<MailboxAddress>, Vec<u8>)> {
        let now = now_ms() as u64 / 1000;
        let order = WipeOrder::issue(&self.identity, None, WipeScope::Everything, now);
        let Ok(bytes) = encode(&order).and_then(|b| encode(&AppPayload::Wipe(b))) else { return Vec::new() };
        self.everywhere()
            .into_iter()
            .filter_map(|k| {
                // Session neuve : l'ordre doit être lisible même si l'autre a perdu les anciennes.
                self.open_session(&k).ok()?;
                let (node, ct) = self.encrypt_for(&k, &bytes).ok()?;
                let mb = self.dest(&k).and_then(|d| d.mailbox);
                Some((k, node, mb, ct))
            })
            .collect()
    }

    /// Tous les appareils à prévenir d'un effacement : les miens, et ceux de mes contacts qui me
    /// connaissent (les autres le seront par mon appareil principal, prévenu lui aussi).
    pub(super) fn everywhere(&self) -> Vec<String> {
        let own = self.other_nodes().into_iter().map(|n| super::devices::device_addr(&self.me, &n));
        own.chain(self.contacts.iter().filter(|(u, c)| !c.transient && self.is_known_by(u)).flat_map(|(u, _)| self.queues(u))).collect()
    }

    // ------------------------------------------------------------ ménage régulier

    /// Toutes les quelques secondes : éphémères, baux échus, mémoire.
    pub fn housekeeping(&mut self) {
        self.tell_who_cannot_hear();
        self.settle_timeouts();
        if self.clock_is_wrong() {
            if !std::mem::replace(&mut self.clock_warned, true) {
                let _ = self.store.put("clock_doubt", &now_ms());
                self.toast("warning", "L'heure de ce PC semble fausse de plus d'un an. Corrige-la : en attendant, rien n'est effacé automatiquement. Si elle est juste, relance l'appli.");
            }
            return;
        }
        self.clock_warned = false;
        let now = self.safe_now();
        if now > self.clock + 60_000 || now < self.clock {
            self.clock = now;
            let _ = self.store.put("clock", &now);
        }
        self.finish_once(false);
        self.drop_orphan_capsules();
        self.end_mutes(now);
        self.drop_unsent_votes(now);
        let chans: Vec<(String, String)> = self.logs.keys().filter_map(|c| Some((c.clone(), self.chans.get(c)?.space.clone()))).collect();
        for (chan, space) in chans {
            let slot = self.logs.get_mut(&chan).expect("présent");
            let (gone, erase) = slot.log.purge_expired(now);
            if gone.is_empty() {
                continue;
            }
            let scope = Scope { space, chan: chan.clone() };
            for e in erase {
                self.erase_op(&scope, &e);
            }
            if let Some(r) = self.chans.get_mut(&chan) {
                r.messages = r.messages.saturating_sub(gone.len() as u32);
            }
            for m in gone {
                self.emit(CoreEvent::MessageDeleted { channel_id: chan.clone(), message_id: m });
            }
            if chan.starts_with('t') {
                self.emit_thread(&chan);
            }
        }
        let dead: Vec<(String, Uid)> = self.leases.iter().filter(|(_, l)| l.expires_at <= now).map(|(i, l)| (i.clone(), l.author.clone())).collect();
        for (id, author) in dead {
            let last = !self.leases.iter().any(|(i, l)| *i != id && l.author == author && l.expires_at > now);
            if last {
                // Seul ce que je gardais part : ce qu'elle a écrit pendant mon absence, et qui
                // attend encore dans la boîte aux lettres, arrivera avec un nouveau bail.
                for (space, at) in self.erase_from(&author, now, None) {
                    self.mark_wiped(&space, &author, at);
                }
            }
            self.kill_lease(&id);
        }
        if self.custom.as_ref().and_then(|c| c.expires_at).is_some_and(|e| e <= now) {
            self.custom = None;
            let _ = self.store.put("status", &(self.status, &self.custom));
            self.broadcast_presence();
            self.emit_me();
        }
        self.logs.retain(|_, s| s.used.elapsed() < LOG_IDLE);
        // Dépôts sans accusé une minute après la reconnexion, ou perdus depuis quinze jours.
        let due: Vec<Uid> = self.recheck.iter().filter(|(_, t)| t.elapsed() > Duration::from_secs(60)).map(|(u, _)| u.clone()).collect();
        for u in due {
            self.recheck.remove(&u);
            if self.is_up(&u) {
                self.requeue(&u);
            }
        }
        self.make_room();
        self.arriving.retain(|_, a| a.at.elapsed() < Duration::from_secs(600));
        self.compact_if_needed();
    }

    /// Une fois par heure : les éphémères des salons fermés, le renouvellement des clés.
    pub fn slow_housekeeping(&mut self) {
        let chans: Vec<String> = self.chans.keys().cloned().collect();
        for c in chans {
            let had = self.logs.contains_key(&c);
            self.log(&c);
            if !had {
                // Chargé juste pour la purge : sera rendu au prochain passage.
                if let Some(s) = self.logs.get_mut(&c) {
                    s.used = Instant::now().checked_sub(LOG_IDLE).unwrap_or(s.used);
                }
            }
        }
        self.renew_all_leases();
        // Sons retirés d'un serveur : leur copie part aussi.
        let sounds: Vec<AssetHash> = self.assets.iter().filter(|h| self.store.get_record::<Vec<u8>>("asset", &hex::encode(h)).ok().flatten().is_some_and(|b| b.starts_with(b"OggS"))).copied().collect();
        for h in sounds {
            self.drop_unused_asset(&h);
        }
        let last: i64 = self.store.get("prekey_at").ok().flatten().unwrap_or(0);
        if now_ms() - last > 7 * DAY_S as i64 * 1000 {
            self.device.rotate_prekey();
            if self.store.put("device", &self.device).is_ok() {
                let _ = self.store.put("prekey_at", &now_ms());
                let _ = self.refresh_card();
            }
        }
        let old: Vec<Uid> =
            self.outbox.iter().filter(|(_, q)| q.iter().any(|i| i.deposited.is_some_and(|d| d.1 < now_ms() - 15 * DAY_S as i64 * 1000))).map(|(u, _)| u.clone()).collect();
        for u in old {
            self.requeue(&u);
        }
        for (id, at) in self.store.list_records::<i64>("envelope").unwrap_or_default() {
            if at.abs() < now_ms() - 20 * DAY_S as i64 * 1000 {
                let _ = self.store.delete_record("envelope", &id);
            }
        }
        self.invites.retain(|_, r| !r.revoked && !r.invite.is_expired(now_ms() as u64 / 1000));
    }

    // ------------------------------------------------------------ sauvegarde

    pub fn export(&self, device_secret: [u8; 32], with_messages: bool) -> Res<Backup> {
        let mut messages = Vec::new();
        let mut chans = self.chans.clone();
        let mut card_digests = Vec::new();
        if with_messages {
            for chan in self.chans.keys() {
                for row in self.store.load_channel_ops(chan)? {
                    let Some(op) = self.open_op(&row) else { continue };
                    let m = decode::<MsgOp>(&op.body)?;
                    if let (MsgOpKind::Post { once: true, .. }, Some(r)) = (&m.kind, chans.get_mut(chan)) {
                        // Une copie permettrait une deuxième lecture. Le résumé n'en parle pas non plus.
                        r.toggle(&row.op_id, m.at, false);
                        continue;
                    }
                    let author = m.author;
                    messages.push((chan.clone(), row.op_id.clone(), encode(&op)?, author, row.lease));
                }
            }
        } else {
            // Sans les messages, la carte d'une capsule en attente part quand même : sinon elle
            // passerait pour supprimée et la capsule serait jetée.
            for (id, c) in &self.capsules {
                let Some(row) = self.store.load_channel_op(&c.chan, id)? else { continue };
                let Some(op) = self.open_op(&row) else { continue };
                let at = decode::<MsgOp>(&op.body)?.at;
                messages.push((c.chan.clone(), id.clone(), encode(&op)?, self.me.clone(), None));
                card_digests.push((c.chan.clone(), id.clone(), at));
            }
        }
        let mut assets = Vec::new();
        for h in &self.assets {
            if let Some(b) = self.store.get_record::<Vec<u8>>("asset", &hex::encode(h))? {
                assets.push(b);
            }
        }
        // Sans les messages, les résumés mentiraient : on ne garde que la structure (et les cartes
        // des capsules qui attendent).
        if !with_messages {
            for r in chans.values_mut() {
                *r = ChanRec { space: std::mem::take(&mut r.space), parent: r.parent.take(), joined: r.joined, ..Default::default() };
            }
            for (chan, id, at) in card_digests {
                if let Some(r) = chans.get_mut(&chan) {
                    r.toggle(&id, at, true);
                }
            }
        }
        Ok(Backup {
            personas: Vec::new(),
            version: 1,
            identity: self.identity.to_secret_bytes().expose().to_vec(),
            device_secret,
            created_at: self.created_at,
            profile: self.profile.clone(),
            card_rev: self.card_rev,
            settings: serde_json::to_string(&self.settings)?,
            relays: self.relays.clone(),
            contacts: self.contacts.iter().filter(|(_, c)| !c.transient).map(|(u, c)| (u.clone(), c.rec.clone())).collect(),
            dms: self.dms.iter().map(|(i, d)| (i.clone(), d.clone())).collect(),
            spaces: self.spaces.iter().map(|(i, s)| (i.clone(), s.rec.clone(), self.server_ops_signed(i))).collect(),
            assets,
            decorations: self.store.list_records::<(String, String)>("decoration")?.into_iter().map(|(i, (k, n))| (i, k, n)).collect(),
            chans: chans.into_iter().collect(),
            leases: if with_messages { self.leases.iter().map(|(i, l)| (i.clone(), l.clone())).collect() } else { Vec::new() },
            wiped: self.wiped.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            messages,
            hidden: self.hidden.clone(),
            hidden_code: self.hidden_code,
            folders: self.store.get("folders")?.unwrap_or_default(),
        })
    }

    /// Range les messages d'une sauvegarde (le reste est fait à la création de l'état).
    pub fn import_messages(&mut self, messages: Vec<(String, String, Vec<u8>, Uid, Option<String>)>) -> Res<()> {
        for (chan, id, op, author, lease) in messages {
            let payload = match &lease {
                None => op,
                Some(l) => match self.leases.get(l) {
                    Some(l) if l.expires_at > now_ms() => l.key.seal(id.as_bytes(), &op),
                    _ => continue,
                },
            };
            self.store.append_channel_op(&chan, &id, &author, lease.as_deref(), &payload)?;
        }
        Ok(())
    }
}


fn end_of(secs: u64) -> i64 {
    (secs.min(1 << 40) as i64) * 1000 + 999
}
