//! Bots : des membres qui ne reçoivent que ce qui leur est adressé (docs/WEBHOOKS-ET-BOTS.md §4).
//!
//! - **Rien de trop ne part** : chaque appli chiffre pour chaque destinataire, elle n'envoie donc pas à un bot un
//!   message qui ne le concerne pas (`recipients_of`), ni au rattrapage (`on_digest`, `on_have`).
//! - **Une commande va de la personne au bot, directement** (`AppPayload::Bot`) : le salon n'en voit que la réponse
//!   publique, si le bot en écrit une.
//! - **Le bot ne croit rien** de ce qu'on lui envoie : options, choix, boutons et formulaires sont comparés à ce
//!   qu'il a lui-même déclaré ou dessiné, et les droits de la personne sont vérifiés ici, avant son programme.

use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

use declined_proto::extra::{self, BotMsg, BotOp, MemberMore, PostExtra, ServerExtra, ServerProfile, MAX_BOT_DATA};
use declined_proto::wire::{AppPayload, Scope};
use declined_proto::{decode, encode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::devices::uid_of;
use super::state::*;
use crate::channel_log::{AttachmentMeta, MsgOp, MsgOpKind, StoredMessage, MAX_ATTACHMENTS, MAX_CONTENT};
use crate::ids;
use crate::model::{CoreEvent, Message, Permission, Relationship};
use crate::rich::{self, Command, Form, Rich};
use crate::server_state::ServerOpKind;

/// Un bot répond pendant un quart d'heure, comme sur Discord.
const LIFE: Duration = Duration::from_secs(15 * 60);
/// Échanges gardés en mémoire, d'un côté comme de l'autre.
const KEPT: usize = 2_000;
/// Demandes d'une même personne : dix d'un coup, puis deux par seconde.
const BURST: f64 = 10.0;
const REFILL: f64 = 2.0;

/// Ce qu'un bot ne peut jamais recevoir en arrivant : de quoi prendre ou détruire le serveur, ou y faire entrer quelqu'un.
const NEVER: [Permission; 4] = [Permission::Administrator, Permission::ManageServer, Permission::CreateInvite, Permission::AllowUnofficialClients];
/// Expulsions et bannissements par un bot : cinq en dix minutes. Un programme qui déraille ne vide pas un serveur.
const PURGE: (usize, Duration) = (5, Duration::from_secs(600));
/// Ce que je garde, chez moi, de ce que j'ai envoyé à chaque bot.
const TRACES: usize = 100;
const TRACE_LIFE: i64 = 30 * 86_400_000;
const BRIEF: i64 = 86_400_000;

/// Bot attendu : ce qui a été coché pour lui, retenu avec l'invitation.
#[derive(Clone, Serialize, Deserialize)]
struct Expected {
    permissions: u64,
    read: Vec<String>,
    voice: bool,
    own: bool,
    all: bool,
}

/// Côté bot : une demande reçue, à laquelle son programme peut encore répondre.
pub struct Asked {
    /// L'appareil qui a demandé : lui seul reçoit la réponse.
    back: String,
    user: Uid,
    chan: String,
    command: Option<String>,
    at: Instant,
}

/// Côté bot : ce qu'il a montré à une seule personne et dont il attend un clic ou un envoi.
struct Shown {
    user: Uid,
    chan: String,
    what: ShownWhat,
    at: Instant,
}

enum ShownWhat {
    Message(Rich),
    Form(Form),
}

#[derive(Default)]
pub struct Bots {
    /// Je suis le programme d'un bot : j'accepte des demandes.
    pub serving: bool,
    pub commands: Vec<Command>,
    /// Messages reçus sans m'être adressés (ami resté dans une version d'avant les bots), jetés sans être gardés.
    pub dropped: u64,
    asked: BTreeMap<String, Asked>,
    shown: BTreeMap<String, Shown>,
    rates: BTreeMap<Uid, (f64, Instant)>,
    /// « personne/commande » : dernier usage, pour les commandes à délai.
    used: BTreeMap<String, Instant>,
    purged: Vec<Instant>,
    /// Passerelle de webhooks : début de ses adresses.
    pub gateway: Option<String>,
    /// Clés de la mémoire du programme, lues une fois.
    keys: Option<std::collections::BTreeSet<String>>,
    /// Côté personne : mes demandes en cours (identifiant → bot, salon).
    waiting: BTreeMap<String, (Uid, String, Instant)>,
}

fn bounded<T>(m: &mut BTreeMap<String, T>, at: impl Fn(&T) -> Instant) {
    m.retain(|_, v| at(v).elapsed() < LIFE);
    while m.len() >= KEPT {
        let Some(old) = m.iter().min_by_key(|(_, v)| at(v)).map(|(k, _)| k.clone()) else { return };
        m.remove(&old);
    }
}

fn act_id(id: &str) -> Res<[u8; 16]> {
    hex::decode(id).ok().and_then(|b| b.try_into().ok()).ok_or("demande inconnue".into())
}

/// Message d'un bot, tel que son programme le demande.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Draft {
    pub content: String,
    #[serde(flatten)]
    pub rich: Rich,
    pub mention_everyone: bool,
    /// N'avertit personne.
    pub silent: bool,
}

impl Draft {
    /// (texte, contenu riche). Sans texte, les versions plus anciennes et les notifications en reçoivent un tiré des
    /// encarts, marqué pour ne pas s'afficher deux fois.
    fn seal(mut self) -> Res<(String, Option<String>)> {
        if self.content.chars().count() > MAX_CONTENT {
            return Err(Fail(format!("{MAX_CONTENT} caractères au maximum.")));
        }
        if self.content.trim().is_empty() && !self.rich.is_empty() {
            let plain = self.rich.plain();
            self.rich.fallback = true;
            self.content = if plain.trim().is_empty() { "[contenu interactif]".into() } else { plain };
        }
        let json = self.rich.write().map_err(Fail)?;
        Ok((self.content, json))
    }
}

impl Bots {
    /// Conversation d'une demande encore valable.
    pub fn asked_in(&self, id: &str) -> Option<String> {
        self.asked.get(id).filter(|a| a.at.elapsed() < LIFE).map(|a| a.chan.clone())
    }
}

/// Mémoire d'un programme : autant de clés, et de cette taille, au plus.
const STORE_KEYS: usize = 10_000;
const STORE_VALUE: usize = 256 << 10;

impl State {
    /// Un bot n'entre en vocal que là où un administrateur l'a permis.
    pub fn bot_may_join(&self, chan: &str) -> Res<()> {
        if !self.bots.serving {
            return Ok(());
        }
        let ok = self.locate(chan).and_then(|(s, _)| self.spaces.get(&s)).is_some_and(|s| s.log.state().bots.get(&self.me).is_some_and(|b| b.voice));
        ok.then_some(()).ok_or("Le vocal n'est pas permis à ce bot : un administrateur peut l'activer dans Paramètres du serveur, Bots.".into())
    }

    /// `value` absente : lit. `null` : efface. Clé vide : la liste des clés.
    pub fn bot_store(&mut self, key: &str, value: Option<Value>) -> Res<Value> {
        if self.bots.keys.is_none() {
            self.bots.keys = Some(self.store.list_records::<String>("botdata")?.into_iter().map(|(k, _)| k).collect());
        }
        let keys = self.bots.keys.get_or_insert_default();
        if key.is_empty() && value.is_none() {
            return Ok(json!(keys));
        }
        if key.is_empty() || key.len() > 200 {
            return Err("Une clé fait de 1 à 200 octets.".into());
        }
        match value {
            None => Ok(self.store.get_record::<String>("botdata", key)?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()),
            Some(Value::Null) => {
                keys.remove(key);
                self.store.delete_record("botdata", key)?;
                Ok(Value::Null)
            }
            Some(v) => {
                let j = v.to_string();
                if j.len() > STORE_VALUE {
                    return Err("Une valeur fait 256 Kio au plus.".into());
                }
                if keys.len() >= STORE_KEYS && !keys.contains(key) {
                    return Err("Dix mille clés au plus.".into());
                }
                keys.insert(key.into());
                self.store.put_record("botdata", key, &j)?;
                Ok(Value::Null)
            }
        }
    }

    // ------------------------------------------------------------ qui reçoit quoi

    /// Déclaré bot dans un serveur que je connais.
    pub fn is_bot(&self, uid: &str) -> bool {
        self.spaces.values().any(|s| s.log.state().is_bot(uid))
    }

    /// Bot qui ne lit pas ce salon en entier.
    pub fn is_deaf_bot(&self, uid: &str, chan: &str) -> bool {
        let Some((space, parent)) = self.locate(chan) else { return false };
        self.spaces.get(&space).is_some_and(|s| {
            let st = s.log.state();
            st.is_bot(uid) && !st.bot_reads(uid, &parent)
        })
    }

    fn names(m: &StoredMessage, bot: &str) -> bool {
        m.author == bot || m.mentions.iter().any(|u| u == bot)
    }

    /// Cette opération est-elle adressée à ce bot ? Message qui le cite ou lui répond ; réaction, vote, épingle,
    /// changement ou suppression d'un message de lui ou qui lui était adressé.
    fn concerns(&mut self, chan: &str, op: &MsgOp, bot: &str) -> bool {
        if op.author == bot {
            return true;
        }
        let target = match &op.kind {
            MsgOpKind::Post { mentions, reply_to, .. } => {
                if mentions.iter().any(|u| u == bot) {
                    return true;
                }
                return reply_to.as_ref().is_some_and(|r| self.log(chan).get(r).is_some_and(|m| m.author == bot));
            }
            MsgOpKind::React { msg, .. } | MsgOpKind::Unreact { msg, .. } | MsgOpKind::Pin { msg } | MsgOpKind::Unpin { msg } | MsgOpKind::Edit { msg, .. } | MsgOpKind::Delete { msg, .. } | MsgOpKind::Vote { msg, .. } => msg,
            MsgOpKind::CreateThread { root: Some(msg), .. } => msg,
            _ => return false,
        };
        self.log(chan).get(target).is_some_and(|m| Self::names(m, bot))
    }

    /// Destinataires d'une opération : ceux qui lisent le salon, plus les bots qu'elle concerne. À demander AVANT de
    /// l'appliquer : une suppression ferait oublier à qui le message était adressé.
    pub fn recipients_of(&mut self, chan: &str, op: &MsgOp) -> Vec<Uid> {
        let mut v = self.recipients(chan);
        let bots: Vec<Uid> = self.audience(chan).into_iter().filter(|u| self.is_deaf_bot(u, chan) && self.contacts.get(u).is_some_and(|c| c.rec.rel != Relationship::Blocked)).collect();
        for b in bots {
            if self.concerns(chan, op, &b) {
                if matches!(op.kind, MsgOpKind::Post { .. }) && op.author == self.me {
                    self.trace_bot(&b, "message", "", chan);
                }
                v.push(b);
            }
        }
        v
    }

    /// Je suis un bot, et une version plus ancienne m'envoie ce qui ne me concerne pas : je ne le garde pas.
    pub fn not_for_me(&mut self, chan: &str, op: &MsgOp) -> bool {
        let me = self.me.clone();
        let no = self.is_deaf_bot(&me, chan) && !self.concerns(chan, op, &me);
        self.bots.dropped += no as u64;
        no
    }

    // ------------------------------------------------------------ ajouter un bot

    fn bot_op(&mut self, server: &str, op: BotOp) -> Res<()> {
        let nothing = ServerOpKind::UpdateServer { name: None, description: None, icon_blob: None, banner_blob: None, allow_unofficial_clients: None };
        self.server_op_with(server, nothing, extra::tail(&ServerExtra { bot: Some(op), ..Default::default() })).map(|_| ())
    }

    /// Invitation à usage unique pour un bot. Ses droits sont ceux qu'on coche, moins ceux qu'aucun bot ne reçoit.
    pub fn invite_bot(&mut self, node: [u8; 32], server: &str, permissions: Vec<Permission>, read: Vec<String>, voice: bool, own: bool, all: bool) -> Res<crate::model::Invite> {
        let st = self.spaces.get(server).ok_or(Fail::from("serveur introuvable"))?.log.state();
        if st.is_group {
            return Err("Un bot s'ajoute à un serveur.".into());
        }
        if !st.has(&self.me, Permission::ManageServer) || !st.has(&self.me, Permission::ManageRoles) {
            return Err("Il faut gérer le serveur et ses rôles pour ajouter un bot.".into());
        }
        if let Some(p) = permissions.iter().find(|p| NEVER.contains(p)) {
            return Err(Fail(format!("Aucun bot ne reçoit ce droit : {}", p.refusal())));
        }
        if let Some(p) = permissions.iter().find(|p| !st.has(&self.me, **p)) {
            return Err(Fail(format!("Tu ne peux pas donner un droit que tu n'as pas : {}", p.refusal())));
        }
        if st.members.keys().filter(|u| st.is_bot(u)).count() >= crate::server_state::MAX_BOTS {
            return Err(Fail(format!("{} bots au maximum par serveur.", crate::server_state::MAX_BOTS)));
        }
        let read = read.into_iter().filter(|c| st.channels.contains_key(c)).collect();
        let inv = self.create_invite(node, 1, Some(86_400), Some((server.into(), None)))?;
        let id = hex::encode(declined_crypto::Invite::decode(&inv.code)?.id());
        self.store.put_record("botinvite", &id, &Expected { permissions: permissions.iter().fold(0, |a, p| a | p.bit()), read, voice, own, all })?;
        Ok(inv)
    }

    /// Avant que l'arrivant n'entre : si l'invitation attendait un bot, tout le monde le sait déjà quand il arrive.
    pub fn expect_bot(&mut self, invite: &[u8; 16], server: &str, user: &str) -> Res<Option<u64>> {
        let id = hex::encode(invite);
        let Some(x) = self.store.get_record::<Expected>("botinvite", &id)? else { return Ok(None) };
        self.bot_op(server, BotOp::Put { user: user.into(), read: x.read, voice: x.voice, rules: Vec::new(), own: x.own, all: x.all })?;
        self.store.delete_record("botinvite", &id)?;
        Ok(Some(x.permissions))
    }

    /// Le bot est entré : son rôle à lui, avec les droits cochés et rien d'autre.
    pub fn settle_bot(&mut self, server: &str, user: &str, permissions: u64) -> Res<()> {
        let name = self.contacts.get(user).map(|c| c.card.profile.display_name.clone()).filter(|n| !n.trim().is_empty()).unwrap_or("Bot".into());
        let role = ids::child('r', &self.server_op(server, ServerOpKind::CreateRole { name: name.chars().take(100).collect() })?);
        self.server_op(server, ServerOpKind::UpdateRole { id: role.clone(), name: None, color: None, hoist: None, mentionable: None, permissions: Some(permissions) })?;
        self.server_op(server, ServerOpKind::SetMemberRoles { user: user.into(), roles: vec![role] })?;
        Ok(())
    }

    /// Réglages d'un bot, changés un par un : salons lus en entier, vocal, qui peut utiliser quoi.
    pub fn set_bot(&mut self, server: &str, user: &str, read: Option<Vec<String>>, voice: Option<bool>, rules: Option<Vec<crate::model::BotRuleView>>, own: Option<bool>, all: Option<bool>) -> Res<()> {
        let old = self.spaces.get(server).and_then(|s| s.log.state().bots.get(user)).cloned().ok_or(Fail::from("Ce n'est pas un bot de ce serveur."))?;
        let rules = rules.map_or(old.rules, |l| l.into_iter().filter(|r| r.off || !r.role_ids.is_empty() || !r.channel_ids.is_empty()).map(|r| extra::BotRule { command: r.command, off: r.off, roles: r.role_ids, channels: r.channel_ids }).collect());
        self.bot_op(server, BotOp::Put { user: user.into(), read: read.unwrap_or_else(|| old.read.into_iter().collect()), voice: voice.unwrap_or(old.voice), rules, own: own.unwrap_or(old.own), all: all.unwrap_or(old.all) })
    }

    // ------------------------------------------------------------ fichiers sans message

    /// Fichier d'une demande ou d'une réponse privée : aucun message ne l'emportera en s'effaçant. Il ne reste qu'un jour.
    fn brief(&mut self, file: &str) {
        let _ = self.store.put_record("botfile", file, &now_ms());
    }

    pub fn sweep_brief(&mut self, now: i64) {
        for (id, at) in self.store.list_records::<i64>("botfile").unwrap_or_default() {
            if now - at > BRIEF {
                self.forget_file(&id);
                let _ = self.store.delete_record("botfile", &id);
            }
        }
    }

    // ------------------------------------------------------------ ce qu'un bot a reçu de moi

    /// Noté chez moi seulement, pour que je puisse le relire.
    pub fn trace_bot(&mut self, bot: &str, kind: &str, text: &str, chan: &str) {
        let mut l = self.bot_traces(bot);
        // Ce qui doit s'effacer ne laisse pas de copie ici : on garde qu'il y a eu un envoi, pas son texte.
        let text = if self.chan_ttl(chan).or(self.settings.my_messages_expire).is_some() { "" } else { text };
        l.push(crate::model::BotTrace { at: now_ms(), kind: kind.into(), text: text.chars().take(200).collect(), channel_id: chan.into() });
        let extra = l.len().saturating_sub(TRACES);
        l.drain(..extra);
        let _ = self.store.put_record("bottrace", bot, &l);
    }

    pub fn bot_traces(&self, bot: &str) -> Vec<crate::model::BotTrace> {
        let l: Vec<crate::model::BotTrace> = self.store.get_record("bottrace", bot).ok().flatten().unwrap_or_default();
        l.into_iter().filter(|t| now_ms() - t.at < TRACE_LIFE).collect()
    }

    /// Un bot expulse ou bannit : pas plus de quelques personnes à la fois.
    pub fn bot_purge(&mut self) -> Res<()> {
        if !self.bots.serving {
            return Ok(());
        }
        self.bots.purged.retain(|t| t.elapsed() < PURGE.1);
        if self.bots.purged.len() >= PURGE.0 {
            return Err("Un bot expulse ou bannit cinq personnes au plus en dix minutes.".into());
        }
        self.bots.purged.push(Instant::now());
        Ok(())
    }

    // ------------------------------------------------------------ côté bot : se présenter

    /// Annonce mes commandes dans chacun de mes serveurs, seulement là où elles ont changé.
    pub fn set_commands(&mut self, list: Vec<Command>) -> Res<()> {
        rich::check_commands(&list).map_err(Fail)?;
        let json = serde_json::to_string(&list)?;
        if json.len() > rich::MAX_COMMANDS_SIZE {
            return Err("Trop de commandes, ou des descriptions trop longues.".into());
        }
        self.bots.commands = list;
        self.store.put("bot_commands", &json)?;
        self.announce_commands();
        Ok(())
    }

    /// À l'ouverture, puis à l'arrivée dans un serveur.
    pub fn announce_commands(&mut self) {
        let Some(json) = self.store.get::<String>("bot_commands").ok().flatten().filter(|_| self.bots.serving) else { return };
        let me = self.me.clone();
        let todo: Vec<(String, Option<String>, Option<crate::server_state::MemberProfile>)> = self
            .spaces
            .iter()
            .filter_map(|(id, s)| s.log.state().members.get(&me).filter(|m| m.commands.as_ref() != Some(&json)).map(|m| (id.clone(), m.nickname.clone(), m.profile.clone())))
            .filter(|(id, ..)| !id.starts_with('g'))
            .collect();
        for (id, nickname, p) in todo {
            let going = self.spaces[&id].log.state().members[&me].going.iter().cloned().collect();
            let extra = self_extra(p.as_ref(), MemberMore { commands: Some(json.clone()), going, event: None });
            if let Err(e) = self.server_op_with(&id, ServerOpKind::SetNickname { user: me.clone(), nickname }, extra) {
                tracing::warn!("commandes non annoncées : {e}");
            }
        }
    }

    // ------------------------------------------------------------ côté personne : demander

    /// Commande, bouton, menu, formulaire ou suggestion, envoyés au bot seul. Rend l'identifiant de la demande.
    pub fn ask_bot(&mut self, chan: &str, bot: &str, data: Value, files: &[AttachmentMeta]) -> Res<String> {
        let scope = self.scope(chan)?;
        if !self.audience(chan).iter().any(|u| u == bot) || !self.is_bot(bot) {
            return Err("Ce bot n'est pas dans cette conversation.".into());
        }
        if !scope.space.starts_with('d') {
            self.check_timeout(&scope.space, &MsgOpKind::Unpin { msg: String::new() })?;
        }
        let c = self.contacts.get(bot).ok_or(Fail::from("bot inconnu"))?;
        if c.rec.rel == Relationship::Blocked {
            return Err("Tu as bloqué ce bot.".into());
        }
        if c.rec.key_changed {
            return Err("La clé de ce bot a changé. Demande à la personne qui l'a ajouté ce qui s'est passé.".into());
        }
        if !c.online {
            return Err("Ce bot est hors ligne : son hébergeur ne l'a pas lancé, ou son PC est éteint.".into());
        }
        if let Some(st) = self.spaces.get(&scope.space).map(|s| s.log.state()) {
            let parent = self.locate(chan).map(|l| l.1).unwrap_or_default();
            if data["name"].as_str().is_some_and(|n| !st.may_use(bot, n, &self.me, &parent)) {
                return Err("Un administrateur a réservé cette commande.".into());
            }
        }
        if data["kind"] != "autocomplete" {
            let text = match data["kind"].as_str() {
                Some("command") => format!("{}{} {}", if data["commandKind"] == "slash" { "/" } else { "" }, data["name"].as_str().unwrap_or(""), listing(&data["options"])),
                Some("form") => listing(&data["values"]),
                _ => data["componentId"].as_str().unwrap_or("").to_string(),
            };
            self.trace_bot(bot, data["kind"].as_str().unwrap_or(""), &text, chan);
        }
        let data = data.to_string();
        if data.len() > MAX_BOT_DATA || files.len() > MAX_ATTACHMENTS {
            return Err("Cette demande est trop longue.".into());
        }
        let id: [u8; 16] = declined_crypto::random_id();
        files.iter().for_each(|f| self.brief(&f.id));
        let files = files.iter().map(encode).collect::<Result<Vec<_>, _>>()?;
        self.enqueue(bot, &AppPayload::Bot(encode(&BotMsg::Act { id, scope, data, files })?), false, None);
        bounded(&mut self.bots.waiting, |w| w.2);
        let id = hex::encode(id);
        self.bots.waiting.insert(id.clone(), (bot.into(), chan.into(), Instant::now()));
        Ok(id)
    }

    // ------------------------------------------------------------ recevoir

    pub fn on_bot(&mut self, back: &str, bytes: &[u8]) -> Res<()> {
        match decode::<BotMsg>(bytes)? {
            BotMsg::Act { id, scope, data, files } => self.on_act(back, id, scope, &data, files),
            BotMsg::Answer { id, data, files } => self.on_answer(back, id, &data, files),
            BotMsg::Watch { scope, key } => {
                self.on_orders_key(uid_of(back), &scope, &key);
                Ok(())
            }
        }
    }

    /// Côté personne : la réponse à une de MES demandes, de ce bot-là, et rien d'autre.
    fn on_answer(&mut self, back: &str, id: [u8; 16], data: &str, files: Vec<Vec<u8>>) -> Res<()> {
        let id = hex::encode(id);
        let Some((bot, chan, at)) = self.bots.waiting.get(&id).cloned() else { return Ok(()) };
        if bot != uid_of(back) || at.elapsed() > LIFE || data.len() > MAX_BOT_DATA {
            return Ok(());
        }
        let mut answer = check_answer(serde_json::from_str(data)?)?;
        let metas: Vec<AttachmentMeta> = files.iter().take(MAX_ATTACHMENTS).filter_map(|f| decode(f).ok()).filter(|a: &AttachmentMeta| a.id == super::files::id_for(&bot, &a.file_key)).collect();
        if let (Some(m), false) = (answer["id"].as_str().map(str::to_string), metas.is_empty()) {
            for a in &metas {
                self.register_file(a, &bot, &chan, &m);
                self.choose_file(&a.id, a.size <= 25 << 20);
                self.brief(&a.id);
            }
            answer["attachments"] = json!(metas.iter().map(|a| self.view_attachment(a, &chan, &m)).collect::<Vec<_>>());
        }
        self.emit(CoreEvent::BotAnswer { interaction_id: id, channel_id: chan, bot_id: bot, answer });
        Ok(())
    }

    /// Côté bot : une demande. Tout est vérifié avant que le programme du développeur ne la voie.
    fn on_act(&mut self, back: &str, id: [u8; 16], scope: Scope, data: &str, files: Vec<Vec<u8>>) -> Res<()> {
        if !self.bots.serving {
            return Err("je ne suis pas un bot".into());
        }
        let user = uid_of(back).to_string();
        self.check_scope(&user, &scope)?;
        if data.len() > MAX_BOT_DATA || files.len() > MAX_ATTACHMENTS || !self.within_quota(&user, data.len()) {
            return Err("demande trop longue".into());
        }
        let id = hex::encode(id);
        if self.bots.asked.contains_key(&id) {
            return Ok(());
        }
        let e = self.bots.rates.entry(user.clone()).or_insert((BURST, Instant::now()));
        e.0 = (e.0 + e.1.elapsed().as_secs_f64() * REFILL).min(BURST);
        e.1 = Instant::now();
        let ok = e.0 >= 1.0;
        if ok {
            e.0 -= 1.0;
        }
        if self.bots.rates.len() > KEPT {
            self.bots.rates.retain(|_, r| r.1.elapsed() < LIFE);
        }
        bounded(&mut self.bots.asked, |a| a.at);
        self.bots.asked.insert(id.clone(), Asked { back: back.into(), user: user.clone(), chan: scope.chan.clone(), command: None, at: Instant::now() });
        if !ok {
            return self.refuse_act(&id, "Doucement : attends quelques secondes.");
        }
        let v: Value = serde_json::from_str(data)?;
        if v["kind"] == "webhook" {
            // Le programme n'en sait rien : l'adresse ne passe que par ici, chiffrée, vers la personne qui la demande.
            let r = self.carried_address(&scope.space, v["webhookId"].as_str().unwrap_or(""), &user, v["renew"] == json!(true));
            return match r {
                Ok(url) => self.answer(&id, json!({ "type": "address", "url": url })),
                Err(e) => self.refuse_act(&id, &e.0),
            };
        }
        let metas: Vec<AttachmentMeta> = files.iter().filter_map(|f| decode(f).ok()).filter(|a: &AttachmentMeta| a.id == super::files::id_for(&user, &a.file_key)).collect();
        match self.checked_act(&user, &scope, &v, &metas) {
            Err(e) => self.refuse_act(&id, &e.0),
            Ok((mut out, command)) => {
                if let Some(a) = self.bots.asked.get_mut(&id) {
                    a.command = command;
                }
                for a in &metas {
                    self.register_file(a, &user, &scope.chan, &id);
                    self.choose_file(&a.id, true);
                    self.brief(&a.id);
                }
                let dm = scope.space.starts_with('d');
                out["id"] = json!(id);
                out["userId"] = json!(user);
                out["channelId"] = json!(scope.chan);
                out["serverId"] = if dm { Value::Null } else { json!(scope.space) };
                out["permissions"] = json!(crate::model::perms_to_vec(self.grants(&user, &scope.chan).0));
                out["attachments"] = json!(metas.iter().map(|a| self.view_attachment(a, &scope.chan, &id)).collect::<Vec<_>>());
                self.emit(CoreEvent::BotInteraction { interaction: out });
                Ok(())
            }
        }
    }

    fn refuse_act(&mut self, id: &str, why: &str) -> Res<()> {
        self.answer(id, json!({ "type": "error", "message": why }))
    }

    /// (ce que verra le programme, nom complet de la commande).
    fn checked_act(&mut self, user: &str, scope: &Scope, v: &Value, files: &[AttachmentMeta]) -> Res<(Value, Option<String>)> {
        let no = |s: &str| Err(Fail::from(s));
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let map = |k: &str| v.get(k).and_then(Value::as_object).cloned().unwrap_or_default();
        let dm = scope.space.starts_with('d');
        let sent: HashSet<String> = files.iter().map(|f| f.id.clone()).collect();
        match s("kind").as_str() {
            k @ ("command" | "autocomplete") => {
                let (kind, name) = (s("commandKind"), s("name"));
                let Some(cmd) = self.bots.commands.iter().find(|c| c.kind == kind && c.name == name).cloned() else { return no("Cette commande n'existe plus. Attends un instant que la liste se mette à jour.") };
                if dm && !cmd.dm {
                    return no("Cette commande s'utilise dans un serveur.");
                }
                let has = self.grants(user, &scope.chan);
                if !dm && !cmd.permissions.iter().all(|p| has.has(*p)) {
                    return no("Tu n'as pas le droit d'utiliser cette commande.");
                }
                let parent = self.locate(&scope.chan).map(|l| l.1).unwrap_or_default();
                if self.spaces.get(&scope.space).is_some_and(|s| !s.log.state().may_use(&self.me, &cmd.name, user, &parent)) {
                    return no("Un administrateur a réservé cette commande.");
                }
                let path: Vec<String> = v.get("path").and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.as_str().map(Into::into)).take(2).collect();
                let partial = k == "autocomplete";
                let options = rich::fill(&cmd, &path, &map("options"), partial).map_err(Fail)?;
                self.check_people(scope, &cmd, &path, &options, files, partial)?;
                if cmd.cooldown > 0 && !partial {
                    let key = format!("{user}/{name}");
                    let left = self.bots.used.get(&key).map_or(0, |t| (cmd.cooldown as u64).saturating_sub(t.elapsed().as_secs()));
                    if left > 0 {
                        return Err(Fail(format!("Encore {left} s avant de réutiliser cette commande.")));
                    }
                    if self.bots.used.len() > KEPT {
                        self.bots.used.retain(|_, t| t.elapsed() < Duration::from_secs(86_400));
                    }
                    self.bots.used.insert(key, Instant::now());
                }
                let full = std::iter::once(name.clone()).chain(path.iter().cloned()).collect::<Vec<_>>().join(" ");
                let mut out = json!({ "type": k, "command": name, "path": path, "options": options });
                match kind.as_str() {
                    "user" => {
                        let t = s("targetId");
                        if !self.audience(&scope.chan).contains(&t) && t != user && t != self.me {
                            return no("Cette personne n'est pas ici.");
                        }
                        out["targetId"] = json!(t);
                    }
                    // Le message est confié au bot par la personne qui clique : c'est elle qui l'a sous les yeux.
                    "message" => {
                        let t = v.get("target").cloned().unwrap_or_default();
                        let f = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or("").chars().take(MAX_CONTENT).collect::<String>();
                        if !ids::valid(&f("id"), "m") || !ids::valid_uid(&f("authorId")) {
                            return no("message inconnu");
                        }
                        out["target"] = json!({ "id": f("id"), "authorId": f("authorId"), "content": f("content"), "trusted": self.log(&scope.chan).get(&f("id")).is_some() });
                    }
                    _ => {}
                }
                if partial {
                    out["focused"] = json!(s("focused"));
                }
                Ok((out, Some(if kind == "slash" { format!("/{full}") } else { full })))
            }
            "component" => {
                let (msg, id) = (s("messageId"), s("componentId"));
                let values: Vec<String> = v.get("values").and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.as_str().map(Into::into)).take(26).collect();
                let me = self.me.clone();
                let rich = match self.bots.shown.get(&msg) {
                    Some(Shown { user: u, chan, what: ShownWhat::Message(r), .. }) if u == user && *chan == scope.chan => Some(r.clone()),
                    _ => self.log(&scope.chan).get(&msg).filter(|m| m.author == me).and_then(|m| Rich::read(m.rich.as_ref()?)),
                };
                let Some(part) = rich.as_ref().and_then(|r| r.component(&id)) else { return no("Ce bouton ne sert plus.") };
                rich::check_values(part, &values).map_err(Fail)?;
                self.check_picks(scope, part, &values)?;
                let private = self.bots.shown.contains_key(&msg);
                Ok((json!({ "type": "component", "messageId": msg, "ephemeral": private, "componentId": id, "values": values }), None))
            }
            "form" => {
                let f = s("form");
                let Some(Shown { user: u, chan, what: ShownWhat::Form(form), .. }) = self.bots.shown.get(&f) else { return no("Ce formulaire a expiré. Recommence.") };
                if u != user || *chan != scope.chan {
                    return no("Ce formulaire n'est pas à toi.");
                }
                let answers = form.answers(&map("values"), &sent).map_err(Fail)?;
                let form_id = form.id.clone();
                self.bots.shown.remove(&f);
                Ok((json!({ "type": "form", "formId": form_id, "values": answers }), None))
            }
            _ => no("demande inconnue"),
        }
    }

    /// Personnes, rôles et salons désignés : seulement ceux que la personne peut voir ici, et fichiers vraiment joints.
    fn check_people(&self, scope: &Scope, cmd: &Command, path: &[String], given: &Map<String, Value>, files: &[AttachmentMeta], partial: bool) -> Res<()> {
        use rich::OptKind::*;
        let mut opts = &cmd.options;
        for p in path {
            if let Some(o) = opts.iter().find(|o| o.name == *p) {
                opts = &o.options;
            }
        }
        for o in opts {
            let Some(v) = given.get(&o.name).and_then(Value::as_str) else { continue };
            let ok = match o.kind {
                User | Role | Mentionable => self.exists(scope, v),
                Channel => self.exists(scope, v) && (o.channel_kinds.is_empty() || o.channel_kinds.contains(&self.kind_of(scope, v))),
                Attachment => files.iter().any(|f| f.id == v && (o.file_types.is_empty() || o.file_types.iter().any(|t| if t.starts_with('.') { f.name.to_lowercase().ends_with(&t.to_lowercase()) } else { f.mime.starts_with(&format!("{t}/")) }))),
                _ => true,
            };
            if !ok && !partial {
                return Err(Fail(format!("« {} » : introuvable ici.", o.name)));
            }
        }
        Ok(())
    }

    fn kind_of(&self, scope: &Scope, id: &str) -> String {
        let Some(st) = self.spaces.get(&scope.space).map(|s| s.log.state()) else { return String::new() };
        match st.channels.get(id) {
            Some(c) if c.forum => "forum",
            Some(c) if c.kind == crate::model::ChannelKind::Voice => "voice",
            Some(_) => "text",
            None => "category",
        }
        .into()
    }

    fn check_picks(&self, scope: &Scope, p: &rich::Part, values: &[String]) -> Res<()> {
        use rich::Part::*;
        let kinds = match p {
            UserSelect(_) => "u",
            RoleSelect(_) => "r",
            ChannelSelect(_) => "c",
            MentionableSelect(_) => "ur",
            _ => return Ok(()),
        };
        let kind = |v: &str| if ids::valid_uid(v) { 'u' } else if v.starts_with(['r', 's']) { 'r' } else { 'c' };
        if values.iter().all(|v| kinds.contains(kind(v)) && self.exists(scope, v)) { Ok(()) } else { Err("Choix introuvable ici.".into()) }
    }

    /// Un membre, un rôle ou un salon visible du serveur ; en privé, l'une des deux personnes.
    fn exists(&self, scope: &Scope, id: &str) -> bool {
        match self.spaces.get(&scope.space) {
            Some(s) => {
                let st = s.log.state();
                st.is_member(id) || id == scope.space || st.roles.iter().any(|r| r.id == id) || st.categories.contains_key(id) || st.channels.contains_key(id) && st.has_in(&self.me, id, Permission::ViewChannel)
            }
            None => id == self.me || self.dms.get(&scope.space).is_some_and(|d| d.peer == id),
        }
    }

    // ------------------------------------------------------------ côté bot : répondre et écrire

    fn answer(&mut self, id: &str, v: Value) -> Res<()> {
        self.answer_with(id, v, &[])
    }

    fn answer_with(&mut self, id: &str, v: Value, files: &[AttachmentMeta]) -> Res<()> {
        let a = self.bots.asked.get(id).filter(|a| a.at.elapsed() < LIFE).ok_or(Fail::from("Cette demande a expiré (15 minutes)."))?;
        let back = a.back.clone();
        let data = v.to_string();
        if data.len() > MAX_BOT_DATA {
            return Err("Cette réponse est trop lourde.".into());
        }
        self.enqueue(&back, &AppPayload::Bot(encode(&BotMsg::Answer { id: act_id(id)?, data, files: files.iter().map(encode).collect::<Result<Vec<_>, _>>()? })?), false, None);
        Ok(())
    }

    /// Réponse à la personne seule : message visible d'elle seule, formulaire, suggestions, attente, fin. Rend
    /// l'identifiant du message ou du formulaire, s'il y en a un.
    pub fn answer_act(&mut self, id: &str, v: Value, files: &[AttachmentMeta]) -> Res<Option<String>> {
        let mut v = check_answer(v)?;
        let (user, chan) = self.bots.asked.get(id).map(|a| (a.user.clone(), a.chan.clone())).ok_or(Fail::from("Cette demande a expiré (15 minutes)."))?;
        let new = match v["type"].as_str() {
            Some("message") => {
                let key = v["id"].as_str().map(str::to_string).filter(|k| self.bots.shown.get(k).is_some_and(|s| s.user == user)).unwrap_or_else(|| ids::derive('m', "réponse privée", &[&declined_crypto::random_id()]));
                let r: Rich = serde_json::from_value(v.clone())?;
                Some((key, ShownWhat::Message(r)))
            }
            Some("form") => Some((hex::encode(declined_crypto::random_id()), ShownWhat::Form(serde_json::from_value(v["form"].clone())?))),
            _ => None,
        };
        let key = new.map(|(key, what)| {
            bounded(&mut self.bots.shown, |s| s.at);
            self.bots.shown.insert(key.clone(), Shown { user, chan, what, at: Instant::now() });
            key
        });
        if let Some(k) = &key {
            v["id"] = json!(k);
        }
        self.answer_with(id, v, files)?;
        files.iter().for_each(|f| self.brief(&f.id));
        Ok(key)
    }

    /// Message public d'un bot. `act` : la demande à laquelle il répond.
    pub fn send_as_bot(&mut self, chan: &str, mut d: Draft, reply_to: Option<String>, attachments: Vec<AttachmentMeta>, act: Option<&str>) -> Res<Message> {
        if let Some(id) = act {
            let a = self.bots.asked.get(id).filter(|a| a.at.elapsed() < LIFE).ok_or(Fail::from("Cette demande a expiré (15 minutes)."))?;
            if a.chan != chan {
                return Err("Une réponse publique va dans la conversation de la demande.".into());
            }
            d.rich.reply = a.command.clone().map(|command| rich::ReplyTo { user: a.user.clone(), command: command.chars().take(100).collect() });
        }
        let everyone = d.mention_everyone && self.grants(&self.me, chan).has(Permission::MentionEveryone);
        if d.content.trim().is_empty() && d.rich.is_empty() && attachments.is_empty() {
            return Err("Un message ne peut pas être vide.".into());
        }
        let d_silent = d.silent;
        let (content, rich) = d.seal()?;
        let m = self.send_hook_message(chan, &content, reply_to, attachments, everyone, PostExtra { rich, silent: d_silent, ..Default::default() })?;
        if let Some(id) = act {
            self.answer(id, json!({ "type": "done", "messageId": m.id }))?;
        }
        Ok(m)
    }

    /// `files` : les fichiers du message sont remplacés par ceux-ci ; `None` : ils restent.
    pub fn edit_as_bot(&mut self, chan: &str, msg: &str, d: Draft, files: Option<Vec<AttachmentMeta>>) -> Res<Message> {
        let m = self.log(chan).get(msg).cloned().ok_or(Fail::from("message introuvable"))?;
        if m.author != self.me {
            return Err("Un bot ne modifie que ses messages.".into());
        }
        let reply = m.rich.as_ref().and_then(|r| Rich::read(r)).and_then(|r| r.reply);
        let mut d = d;
        d.rich.reply = reply;
        if d.content.trim().is_empty() && d.rich.is_empty() && files.as_ref().unwrap_or(&m.attachments).is_empty() {
            return Err("Un message ne peut pas être vide.".into());
        }
        let (content, rich) = d.seal()?;
        let files = files.map(|l| l.iter().map(encode).collect::<Result<Vec<_>, _>>()).transpose()?;
        self.publish_with(chan, MsgOpKind::Edit { msg: msg.into(), content, expires: m.expires_at }, PostExtra { rich: Some(rich.unwrap_or("{}".into())), files, ..Default::default() }, |_, _| Ok(()))?;
        self.view_message(chan, msg).ok_or("message introuvable".into())
    }

    /// Contenu riche à montrer : seulement d'un bot déclaré, d'un webhook, ou de moi.
    pub fn view_rich(&self, m: &StoredMessage, hook: bool) -> Option<Value> {
        let r = m.rich.as_ref().filter(|_| hook || m.author == self.me || self.is_bot(&m.author))?;
        serde_json::to_value(Rich::read(r)?).ok()
    }
}

/// Ma ligne dans un serveur : profil propre à ce serveur, puis commandes si je suis un bot.
pub fn self_extra(p: Option<&crate::server_state::MemberProfile>, more: MemberMore) -> Vec<u8> {
    let bytes = |h: &Option<String>| h.as_ref().and_then(|h| hex::decode(h).ok()?.try_into().ok());
    let profile = p.map_or_else(ServerProfile::default, |p| ServerProfile { avatar: bytes(&p.avatar), banner: bytes(&p.banner), bio: p.bio.clone(), theme: p.theme });
    with_more(&profile, more)
}

pub fn with_more(p: &ServerProfile, more: MemberMore) -> Vec<u8> {
    let mut out = extra::tail(p);
    if more != MemberMore::default() {
        out.extend(extra::tail(&more));
    }
    out
}

/// Réponse d'un bot, contrôlée des deux côtés : avant de partir, et avant d'être montrée.
/// « question : Raclette ? · pour : … »
fn listing(v: &Value) -> String {
    v.as_object().into_iter().flatten().map(|(k, v)| format!("{k} : {}", v.as_str().map_or_else(|| v.to_string(), str::to_string))).collect::<Vec<_>>().join(" · ")
}

fn check_answer(v: Value) -> Res<Value> {
    let s = |k: &str, max: usize| v.get(k).and_then(Value::as_str).map(|s| s.chars().take(max).collect::<String>());
    let id = s("id", 40).filter(|i| ids::valid(i, "m") || ids::valid_hex(i, 32));
    Ok(match v.get("type").and_then(Value::as_str) {
        Some("message") => {
            let content = s("content", MAX_CONTENT).unwrap_or_default();
            let mut r: Rich = serde_json::from_value(json!({ "embeds": v.get("embeds").cloned().unwrap_or(json!([])), "components": v.get("components").cloned().unwrap_or(json!([])) }))?;
            r.reply = None;
            r.check().map_err(Fail)?;
            let files = v.get("files") == Some(&json!(true));
            if content.trim().is_empty() && r.is_empty() && !files {
                return Err("Une réponse ne peut pas être vide.".into());
            }
            let mut out = serde_json::to_value(&r)?;
            (out["type"], out["content"], out["id"]) = (json!("message"), json!(content), json!(id));
            if files {
                out["files"] = json!(true);
            }
            out
        }
        Some("form") => {
            let f: Form = serde_json::from_value(v.get("form").cloned().unwrap_or_default()).map_err(|e| Fail(format!("Formulaire mal écrit : {e}")))?;
            f.check().map_err(Fail)?;
            json!({ "type": "form", "form": f, "id": id })
        }
        Some("choices") => {
            let l: Vec<Value> = v
                .get("choices")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .take(25)
                .filter_map(|c| {
                    let name = c.get("name")?.as_str().filter(|n| !n.trim().is_empty() && n.chars().count() <= 100 && ids::clean_text(n))?;
                    let value = c.get("value").filter(|v| v.is_number() || v.as_str().is_some_and(|s| s.chars().count() <= 100))?;
                    Some(json!({ "name": name, "value": value }))
                })
                .collect();
            json!({ "type": "choices", "choices": l })
        }
        Some("address") => json!({ "type": "address", "url": s("url", 400).filter(|u| u.starts_with("https://") || u.starts_with("http://127.0.0.1:")).ok_or(Fail::from("adresse"))? }),
        Some("wait") => json!({ "type": "wait" }),
        Some("done") => json!({ "type": "done", "messageId": s("messageId", 33).filter(|m| ids::valid(m, "m")) }),
        Some("delete") => json!({ "type": "delete", "id": id }),
        Some("error") => json!({ "type": "error", "message": s("message", 300).unwrap_or_default() }),
        _ => return Err("Une réponse est de type message, form, choices, wait, done, delete ou error.".into()),
    })
}
