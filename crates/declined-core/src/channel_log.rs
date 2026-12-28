//! Journal des messages d'un salon, d'un MP ou d'un fil.
//!
//! Même principe que les serveurs : chaque action est une opération authentifiée, appliquée
//! dans un ordre total. Les droits de l'auteur sont évalués UNE fois, à l'arrivée
//! (`Grants`), puis gardés avec l'opération : un rejeu après l'expulsion de quelqu'un ne fait
//! pas disparaître ce qu'il avait légitimement écrit.

use std::collections::{BTreeMap, BTreeSet};

use declined_proto::extra::PostExtra;
use serde::{Deserialize, Serialize};

use crate::model::{EmojiRef, Permission};

pub type UserId = String;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttachmentMeta {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub mime: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    /// Empreinte racine des blocs chiffrés (`declined_crypto::file::file_root`).
    pub root: [u8; 32],
    /// Clé du fichier, transmise DANS le message chiffré.
    pub file_key: [u8; 32],
    /// Petite vignette JPEG pour les images (optionnelle).
    pub thumbnail: Option<Vec<u8>>,
    /// Message vocal : durée et onde, dessinées avant même l'arrivée du fichier.
    pub voice: Option<VoiceMeta>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceMeta {
    pub duration_ms: u64,
    /// Volume de 0 à 255, à intervalles réguliers.
    pub peaks: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PollSpec {
    pub question: String,
    pub options: Vec<String>,
    pub multi: bool,
    /// Fin du vote (ms) ; `None` : jamais.
    pub ends_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MsgOpKind {
    Post {
        content: String,
        reply_to: Option<String>,
        attachments: Vec<AttachmentMeta>,
        mention_everyone: bool,
        mentions: Vec<UserId>,
        /// Appel terminé : durée et participants.
        call: Option<(Option<u64>, Vec<UserId>)>,
        /// Durée de vie en secondes (messages éphémères), fixée par l'auteur.
        ttl: Option<u64>,
        /// Lecture unique.
        once: bool,
        poll: Option<PollSpec>,
    },
    /// `expires` : échéance (ms) du message modifié, s'il est éphémère. Une modification reçue
    /// trop tard ne doit pas ramener son texte.
    Edit { msg: String, content: String, expires: Option<i64> },
    /// `of` : auteur du message, quand ce n'est pas la personne qui supprime. Un modérateur qui
    /// l'omet ou en nomme un autre ne supprime rien : le journal des actions ne ment pas.
    Delete { msg: String, of: Option<UserId> },
    React { msg: String, emoji: EmojiRef },
    Unreact { msg: String, emoji: EmojiRef },
    Pin { msg: String },
    Unpin { msg: String },
    /// L'identifiant du fil est dérivé de l'opération (`ids::child('t', …)`).
    CreateThread { root: Option<String>, name: String },
    UpdateThread { thread_id: String, name: Option<String>, archived: Option<bool> },
    /// Numéros des réponses choisies. Le dernier vote d'une personne remplace les précédents ;
    /// liste vide : vote retiré.
    Vote { msg: String, choices: Vec<u8> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MsgOp {
    /// Calculé à partir du contenu et de la conversation (voir `ids`), jamais transmis.
    /// Pour `Post`, c'est aussi l'id du message.
    #[serde(skip)]
    pub id: String,
    /// Aléa : l'identifiant ne permet pas de deviner un message court.
    pub salt: [u8; 16],
    pub lamport: u64,
    pub author: UserId,
    pub at: i64,
    /// Horloge du journal du serveur vue par l'auteur : ses droits se jugent à cette date.
    pub srv: u64,
    pub kind: MsgOpKind,
    /// Ce qui suit l'opération dans les octets signés (capsule temporelle) ; lu par `decode_msg_op`.
    #[serde(skip)]
    pub extra: PostExtra,
}

impl MsgOp {
    fn key(&self) -> (u64, &str, &str) {
        (self.lamport, &self.author, &self.id)
    }
}

/// Droits de l'auteur au moment où l'opération a été admise (bits de `Permission`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grants(pub u64);

impl Grants {
    pub fn has(self, p: Permission) -> bool {
        self.0 & p.bit() != 0
    }

    /// MP à deux : tout sauf la modération des messages de l'autre.
    pub fn dm() -> Self {
        use Permission::*;
        Grants(
            [
                ViewChannel, SendMessages, AttachFiles, AddReactions, PinMessages, ReadHistory, CreateThreads,
                SendInThreads, UseExternalEmojis, Connect, Speak, Video,
            ]
            .iter()
            .fold(0, |a, p| a | p.bit()),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredMessage {
    pub id: String,
    pub author: UserId,
    pub at: i64,
    pub content: String,
    pub edited_at: Option<i64>,
    pub reply_to: Option<String>,
    pub attachments: Vec<AttachmentMeta>,
    /// Dans l'ordre d'ajout, le même chez tout le monde.
    /// (emoji, qui, et parmi eux : en super réaction).
    pub reactions: Vec<(EmojiRef, BTreeSet<UserId>, BTreeSet<UserId>)>,
    pub pinned: bool,
    pub mentions: Vec<UserId>,
    pub mention_everyone: bool,
    pub call: Option<(Option<u64>, Vec<UserId>)>,
    pub thread_id: Option<String>,
    pub expires_at: Option<i64>,
    /// Lecture unique ; ouvert dès que le contenu est vide.
    pub once: bool,
    pub poll: Option<Poll>,
    /// Nom de l'autocollant, s'il en est un.
    pub sticker: Option<String>,
    /// Étiquettes d'un sujet de forum.
    pub tags: Vec<u8>,
    /// Carte d'une capsule temporelle.
    pub capsule: Option<CapsuleMark>,
    /// Contenu d'une capsule : identifiant de sa carte.
    pub opens: Option<String>,
    /// Posté par un webhook. À n'afficher que si le serveur le connaît, porté par cet auteur.
    pub hook: Option<declined_proto::extra::HookMark>,
    /// Encarts et composants (JSON valable), à n'afficher que d'un bot ou d'un webhook.
    pub rich: Option<String>,
    /// Envoyé sans avertir personne.
    pub silent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CapsuleMark {
    pub opens_at: i64,
    /// Son auteur en a publié le contenu.
    pub opened: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Poll {
    pub spec: PollSpec,
    /// personne → réponses choisies (jamais vide)
    pub votes: BTreeMap<UserId, Vec<u8>>,
}

impl StoredMessage {
    pub fn opened(&self) -> bool {
        self.once && self.content.is_empty() && self.attachments.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadMeta {
    pub id: String,
    pub root: Option<String>,
    pub name: String,
    pub owner: UserId,
    pub created_at: i64,
    pub archived: bool,
}

/// Écart d'horloge logique toléré : au-delà, quelqu'un cherche à bloquer la conversation.
/// Plus grande horloge logique permise à une opération datée de `at`. Borne absolue, la même pour
/// tous : un écart relatif à ce qu'on a déjà reçu rendrait la suite irrecevable pour les nouveaux
/// venus. Elle avance avec le temps, donc une horloge poussée au maximum est vite rattrapée.
fn max_lamport_at(at: i64) -> u64 {
    (at.max(0) as u64).max(1 << 40)
}
pub const MAX_CONTENT: usize = 4000;
/// Durée de vie maximale d'un message éphémère : un an.
pub const MAX_TTL: u64 = 365 * 86_400;
pub const MAX_ATTACHMENTS: usize = 10;
pub const MAX_REACTIONS_PER_MESSAGE: usize = 20;
pub const MAX_VOICE_MS: u64 = 10 * 60_000;
pub const MAX_PEAKS: usize = 64;
pub const MAX_VOICE_SIZE: u64 = 16 << 20;
/// Un autocollant : côté le plus long (px), poids, longueur du nom.
pub const STICKER_SIDE: u32 = 320;
pub const STICKER_SIZE: u64 = 512 << 10;
pub const STICKER_NAME: usize = 32;
/// Étiquettes d'un sujet de forum.
/// Étiquette d'une réaction : super réaction. Une version plus ancienne l'ignore et voit une réaction ordinaire.
pub const SUPER: u8 = 1;
pub const MAX_POST_TAGS: usize = declined_proto::extra::MAX_TAGS;
pub const MAX_QUESTION: usize = 300;
pub const MAX_ANSWER: usize = 55;
pub const MAX_ANSWERS: usize = 10;
/// Durée d'un sondage : une heure (à une minute près, l'envoi prend du temps) à quatorze jours.
const POLL_MS: std::ops::RangeInclusive<i64> = 59 * 60_000..=14 * 86_400_000;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum MsgError {
    #[error("{}", .0.refusal())]
    Missing(Permission),
    #[error("Ce message n'existe plus.")]
    NotFound,
    #[error("{}", explain(.0))]
    Invalid(&'static str),
}

fn explain(what: &str) -> &'static str {
    match what {
        "taille" => "Ce message est trop long, ou a trop de fichiers.",
        "vide" => "Un message ne peut pas être vide.",
        "nom du fil" => "Le nom d'un fil fait de 1 à 100 caractères.",
        "fil" | "fil déjà créé" => "Ce message a déjà un fil.",
        "trop de réactions" => "Ce message a déjà trop de réactions différentes.",
        "sondage clos" => "Ce sondage est terminé.",
        "sondage" | "un sondage est seul dans son message" => "Ce sondage n'est pas valable : une question et 2 à 10 réponses courtes.",
        "message vocal" => "Ce message vocal n'est pas valable : dix minutes au plus.",
        _ => "Cette action n'est pas possible.",
    }
}

pub fn emoji_key(e: &EmojiRef) -> String {
    match (&e.custom_id, &e.unicode) {
        (Some(id), _) => format!("c:{id}"),
        (None, Some(u)) => format!("u:{u}"),
        _ => format!("n:{}", e.name),
    }
}

/// Opération admise. `scrubbed` : le contenu a été effacé (supprimé, expiré) ; on garde
/// l'identifiant pour ne pas la redemander, mais on ne la transmet plus.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    op: MsgOp,
    grants: Grants,
    scrubbed: bool,
}

/// Ce que l'appelant doit faire après une insertion.
#[derive(Debug, Default, PartialEq)]
pub struct Effect {
    /// Lignes à effacer du disque (opérations qui portaient le texte supprimé).
    pub erase_ops: Vec<String>,
    /// Message modifié ou créé, à rafraîchir dans l'interface.
    pub touched: Option<String>,
    pub deleted: Option<String>,
    pub created: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ChannelLog {
    entries: Vec<Entry>,
    ids: BTreeSet<String>,
    messages: BTreeMap<(i64, String), StoredMessage>,
    index: BTreeMap<String, (i64, String)>,
    pub threads: BTreeMap<String, ThreadMeta>,
    /// Fils supprimés : ils ne reviennent pas.
    gone_threads: BTreeSet<String>,
    pub max_lamport: u64,
}

impl ChannelLog {
    pub fn next_lamport(&self, at: i64) -> u64 {
        self.max_lamport.saturating_add(1).min(max_lamport_at(at))
    }

    pub fn contains(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    /// Note un identifiant dont le contenu a déjà été effacé (chargé depuis le disque).
    pub fn mark_known(&mut self, id: String) {
        self.ids.insert(id);
    }

    /// Opérations transmissibles (contenu intact).
    pub fn ops(&self) -> impl Iterator<Item = &MsgOp> {
        self.entries.iter().filter(|e| !e.scrubbed).map(|e| &e.op)
    }

    /// Suppressions faites par quelqu'un d'autre que l'auteur : (opération, auteur du message).
    pub fn moderated(&self) -> impl Iterator<Item = (&MsgOp, &UserId)> {
        // Le message effacé n'est plus là pour trancher ; tant que l'appli reste ouverte, son auteur l'est.
        let authors: BTreeMap<&str, &str> = self.entries.iter().filter(|e| matches!(e.op.kind, MsgOpKind::Post { .. })).map(|e| (e.op.id.as_str(), e.op.author.as_str())).collect();
        let mut seen = BTreeSet::new();
        self.entries.iter().filter_map(move |e| match &e.op.kind {
            MsgOpKind::Delete { msg, of: Some(u) } if *u != e.op.author && !self.index.contains_key(msg) && authors.get(msg.as_str()).is_none_or(|a| a == u) && seen.insert(msg.as_str()) => Some((&e.op, u)),
            _ => None,
        })
    }

    /// Messages, du plus ancien au plus récent.
    pub fn messages(&self) -> impl DoubleEndedIterator<Item = &StoredMessage> {
        self.messages.values()
    }

    /// Messages strictement plus anciens que (`at`, `id`), du plus récent au plus ancien, même si
    /// le message qui portait ce repère a disparu depuis.
    pub fn older_than(&self, at: i64, id: &str) -> impl Iterator<Item = &StoredMessage> {
        self.messages.range(..(at, id.to_string())).rev().map(|(_, m)| m)
    }

    pub fn last(&self) -> Option<&StoredMessage> {
        self.messages.values().next_back()
    }

    pub fn get(&self, id: &str) -> Option<&StoredMessage> {
        self.index.get(id).and_then(|k| self.messages.get(k))
    }

    /// Messages du plus ancien au plus récent ; `before` = id exclu, `limit` max.
    pub fn page(&self, before: Option<&str>, limit: usize, now: i64) -> (Vec<&StoredMessage>, bool) {
        let live = |m: &&StoredMessage| m.expires_at.is_none_or(|e| e > now);
        let mut v: Vec<_> = match before.and_then(|b| self.index.get(b)).cloned() {
            Some(u) => self.messages.range(..u).rev().map(|(_, m)| m).filter(live).take(limit + 1).collect(),
            None => self.messages.values().rev().filter(live).take(limit + 1).collect(),
        };
        let more = v.len() > limit;
        v.truncate(limit);
        v.reverse();
        (v, more)
    }

    /// La suite d'une page : `limit` messages au plus après `id`, et s'il en reste ensuite.
    pub fn page_after(&self, id: &str, limit: usize, now: i64) -> (Vec<&StoredMessage>, bool) {
        let Some(k) = self.index.get(id) else { return (Vec::new(), false) };
        let live = |m: &&StoredMessage| m.expires_at.is_none_or(|e| e > now) && m.id != id;
        let mut v: Vec<_> = self.messages.range(k..).map(|(_, m)| m).filter(live).take(limit + 1).collect();
        let more = v.len() > limit;
        v.truncate(limit);
        (v, more)
    }

    /// Fenêtre autour d'un message (« aller au message ») ; s'il en reste avant, et après.
    pub fn around(&self, id: &str, limit: usize, now: i64) -> (Vec<&StoredMessage>, bool, bool) {
        let Some(target) = self.get(id).filter(|m| m.expires_at.is_none_or(|e| e > now)) else {
            let (v, more) = self.page(None, limit, now);
            return (v, more, false);
        };
        let half = (limit / 2).max(1);
        let (mut v, before) = self.page(Some(id), half, now);
        let (next, after) = self.page_after(id, half, now);
        v.push(target);
        v.extend(next);
        (v, before, after)
    }

    pub fn pinned(&self) -> Vec<&StoredMessage> {
        self.messages.values().filter(|m| m.pinned).collect()
    }

    /// Épinglages et créations de fils, à annoncer dans la conversation :
    /// (opération, date, auteur, fil et son nom).
    #[allow(clippy::type_complexity)]
    pub fn notable(&self) -> Vec<(String, i64, UserId, Option<(String, String)>)> {
        let mut pinned = BTreeSet::new();
        let mut out = Vec::new();
        for op in self.entries.iter().filter(|e| !e.scrubbed).map(|e| &e.op) {
            let thread = match &op.kind {
                MsgOpKind::Pin { msg } if self.contains(msg) && pinned.insert(msg.as_str()) => None,
                MsgOpKind::Unpin { msg } => {
                    pinned.remove(msg.as_str());
                    continue;
                }
                MsgOpKind::CreateThread { root, .. } => {
                    let id = crate::ids::child('t', &op.id);
                    let Some(t) = self.threads.get(&id) else { continue };
                    // Parti du dernier message : la carte du fil est déjà sous les yeux, juste au-dessus.
                    let after = |k: &(i64, String)| self.messages.range((std::ops::Bound::Excluded(k.clone()), std::ops::Bound::Unbounded)).next().is_some_and(|(n, _)| n.0 <= op.at);
                    if root.as_ref().and_then(|r| self.index.get(r)).is_some_and(|k| !after(k)) {
                        continue;
                    }
                    Some((id, t.name.clone()))
                }
                _ => continue,
            };
            out.push((op.id.clone(), op.at, op.author.clone(), thread));
        }
        out
    }

    /// Sondage visé par ce vote, et sa fin.
    pub fn deadline_of(&self, vote: &str) -> Option<(String, i64)> {
        let e = self.entries.iter().rev().find(|e| e.op.id == vote)?;
        let MsgOpKind::Vote { msg, .. } = &e.op.kind else { return None };
        Some((msg.clone(), self.get(msg)?.poll.as_ref()?.spec.ends_at?))
    }

    /// Retire une opération comme si elle n'avait jamais existé.
    pub fn forget(&mut self, op_id: &str) {
        if self.ids.remove(op_id) {
            self.entries.retain(|e| e.op.id != op_id);
            self.rebuild();
        }
    }

    /// Opérations qui portent du contenu pour ce message (envoi, modifications, votes).
    fn content_ops(&self, msg: &str) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| match &e.op.kind {
                MsgOpKind::Post { .. } => e.op.id == msg,
                MsgOpKind::Edit { msg: m, .. } | MsgOpKind::Vote { msg: m, .. } => m == msg,
                _ => false,
            })
            .map(|e| e.op.id.clone())
            .collect()
    }

    fn scrub(&mut self, ids: &[String]) {
        for e in self.entries.iter_mut().filter(|e| ids.contains(&e.op.id)) {
            e.scrubbed = true;
            match &mut e.op.kind {
                MsgOpKind::Post { content, attachments, mentions, poll, .. } => {
                    e.op.extra.sticker = None;
                    e.op.extra.tags.clear();
                    (e.op.extra.rich, e.op.extra.hook) = (None, None);
                    content.clear();
                    attachments.clear();
                    mentions.clear();
                    *poll = None;
                }
                MsgOpKind::Vote { choices, .. } => choices.clear(),
                MsgOpKind::Edit { content, .. } => {
                    content.clear();
                    e.op.extra.rich = None;
                    e.op.extra.files = None;
                }
                _ => {}
            }
        }
    }

    /// Lecture unique ouverte : le contenu disparaît, la ligne reste.
    pub fn empty_once(&mut self, id: &str) {
        if let Some(m) = self.get_mut(id).ok().filter(|m| m.once) {
            m.content.clear();
            m.attachments.clear();
        }
        for e in self.entries.iter_mut().filter(|e| e.op.id == id) {
            if let MsgOpKind::Post { content, attachments, once: true, .. } = &mut e.op.kind {
                content.clear();
                attachments.clear();
            }
        }
    }

    /// Retire les messages éphémères expirés : (messages retirés, opérations à effacer).
    pub fn purge_expired(&mut self, now: i64) -> (Vec<String>, Vec<String>) {
        let gone: Vec<_> =
            self.messages.values().filter(|m| m.expires_at.is_some_and(|e| e <= now)).map(|m| m.id.clone()).collect();
        let mut erase = Vec::new();
        for id in &gone {
            erase.extend(self.content_ops(id));
            if let Some(k) = self.index.remove(id) {
                self.messages.remove(&k);
            }
        }
        // Modifications d'éphémères dont le message n'est jamais arrivé.
        let late = self.entries.iter().filter(|e| !e.scrubbed && matches!(&e.op.kind, MsgOpKind::Edit { expires: Some(x), .. } if *x <= now));
        let late: Vec<String> = late.map(|e| e.op.id.clone()).filter(|i| !erase.contains(i)).collect();
        erase.extend(late);
        self.scrub(&erase);
        (gone, erase)
    }

    /// Efface tout ce qu'a écrit `author` jusqu'à `until` (ordre d'effacement, fin de bail).
    /// Renvoie les messages retirés.
    pub fn wipe_author(&mut self, author: &str, until: i64) -> Vec<String> {
        let hit = |op: &MsgOp| op.author == author && op.at <= until;
        if !self.entries.iter().any(|e| hit(&e.op)) {
            return Vec::new();
        }
        let removed: BTreeSet<String> = self.entries.iter().filter(|e| hit(&e.op)).map(|e| e.op.id.clone()).collect();
        let msgs = self.messages.values().filter(|m| removed.contains(&m.id)).map(|m| m.id.clone()).collect();
        self.entries.retain(|e| !hit(&e.op));
        self.ids.retain(|i| !removed.contains(i));
        self.rebuild();
        msgs
    }

    /// Insère une opération (idempotent, rejeu si désordre). Une opération sans effet pour
    /// l'instant (cible pas encore reçue) est gardée : elle s'appliquera quand la cible viendra.
    pub fn insert(&mut self, op: MsgOp, grants: Grants) -> Result<Effect, MsgError> {
        if self.contains(&op.id) {
            return Ok(Effect::default());
        }
        if op.lamport > max_lamport_at(op.at) {
            return Err(MsgError::Invalid("horloge"));
        }
        validate(&op, grants)?;
        if let MsgOpKind::Delete { msg, of: Some(u) } = &op.kind {
            if self.get(msg).is_some_and(|m| m.author != *u) {
                return Err(MsgError::Invalid("auteur du message"));
            }
        }
        self.max_lamport = self.max_lamport.max(op.lamport);
        self.ids.insert(op.id.clone());
        let in_order = self.entries.last().is_none_or(|l| l.op.key() < op.key());
        let entry = Entry { op: op.clone(), grants, scrubbed: false };
        if in_order {
            self.entries.push(entry);
            let _ = self.apply(&op, grants);
        } else {
            let at = self.entries.partition_point(|e| e.op.key() < op.key());
            self.entries.insert(at, entry);
            self.rebuild();
        }
        let mut fx = Effect::default();
        match &op.kind {
            MsgOpKind::Post { .. } => {
                if self.get(&op.id).is_some() {
                    fx.created = true;
                    fx.touched = Some(op.id.clone());
                } else {
                    // Déjà supprimé par une opération arrivée avant lui.
                    fx.erase_ops = self.content_ops(&op.id);
                }
            }
            MsgOpKind::Delete { msg, .. } => {
                if self.get(msg).is_none() {
                    fx.erase_ops = self.content_ops(msg);
                    fx.deleted = Some(msg.clone());
                }
            }
            MsgOpKind::Edit { msg, .. }
            | MsgOpKind::React { msg, .. }
            | MsgOpKind::Unreact { msg, .. }
            | MsgOpKind::Pin { msg }
            | MsgOpKind::Unpin { msg } => fx.touched = self.get(msg).map(|m| m.id.clone()),
            MsgOpKind::Vote { msg, .. } => {
                fx.touched = self.get(msg).map(|m| m.id.clone());
                if fx.touched.is_none() && self.contains(msg) {
                    fx.erase_ops = vec![op.id.clone()]; // sondage déjà effacé
                }
            }
            MsgOpKind::CreateThread { root, .. } => fx.touched = root.clone(),
            MsgOpKind::UpdateThread { .. } => {}
        }
        if !fx.erase_ops.is_empty() {
            let e = fx.erase_ops.clone();
            self.scrub(&e);
        }
        Ok(fx)
    }

    /// Chargement en masse depuis le disque.
    pub fn load(ops: Vec<(MsgOp, Grants)>) -> Self {
        let mut log = ChannelLog::default();
        for (op, grants) in ops {
            log.max_lamport = log.max_lamport.max(op.lamport);
            if log.ids.insert(op.id.clone()) {
                log.entries.push(Entry { op, grants, scrubbed: false });
            }
        }
        log.entries.sort_by(|a, b| a.op.key().cmp(&b.op.key()));
        log.rebuild();
        log
    }

    fn rebuild(&mut self) {
        self.messages.clear();
        self.index.clear();
        self.threads.clear();
        self.gone_threads.clear();
        let entries = std::mem::take(&mut self.entries);
        for e in entries.iter().filter(|e| !e.scrubbed) {
            let _ = self.apply(&e.op, e.grants);
        }
        self.entries = entries;
    }

    fn apply(&mut self, op: &MsgOp, g: Grants) -> Result<(), MsgError> {
        let a = op.author.as_str();
        match &op.kind {
            MsgOpKind::Post { content, reply_to, attachments, mention_everyone, mentions, call, ttl, once, poll } => {
                let m = StoredMessage {
                    id: op.id.clone(),
                    author: a.into(),
                    at: op.at,
                    content: content.clone(),
                    edited_at: None,
                    reply_to: reply_to.clone(),
                    attachments: attachments.clone(),
                    reactions: Vec::new(),
                    pinned: false,
                    mentions: mentions.clone(),
                    mention_everyone: *mention_everyone && g.has(Permission::MentionEveryone),
                    call: call.clone(),
                    thread_id: None,
                    expires_at: post_expiry(op.at, *ttl, &op.extra),
                    once: *once,
                    poll: poll.clone().map(|spec| Poll { spec, votes: BTreeMap::new() }),
                    sticker: sticker_of(op),
                    tags: tags_of(&op.extra),
                    capsule: op.extra.capsule.as_ref().map(|c| CapsuleMark { opens_at: c.opens_at, opened: false }),
                    opens: op.extra.opens.clone(),
                    hook: op.extra.hook.clone(),
                    rich: op.extra.rich.clone(),
                    silent: op.extra.silent,
                };
                let k = (op.at, op.id.clone());
                self.index.insert(op.id.clone(), k.clone());
                self.messages.insert(k, m);
                // Seul l'auteur de la carte peut l'ouvrir : un autre qui la citerait n'y change rien.
                if let Some(card) = &op.extra.opens {
                    if let Ok(c) = self.get_mut(card) {
                        if c.author == a {
                            if let Some(mark) = &mut c.capsule {
                                mark.opened = true;
                            }
                        }
                    }
                }
            }
            MsgOpKind::Edit { msg, content, .. } => {
                let m = self.get_mut(msg)?;
                if m.author != a || m.once || m.poll.is_some() || m.capsule.is_some() {
                    return Err(MsgError::Invalid("seul l'auteur modifie"));
                }
                m.content = content.clone();
                m.edited_at = Some(op.at);
                if let Some(r) = &op.extra.rich {
                    m.rich = Some(r.clone()).filter(|r| r != "{}");
                }
                if let Some(f) = &op.extra.files {
                    m.attachments = f.iter().filter_map(|b| declined_proto::decode(b).ok()).collect();
                }
            }
            MsgOpKind::Delete { msg, of } => {
                let author = self.get(msg).ok_or(MsgError::NotFound)?.author.clone();
                if author != a && !g.has(Permission::ManageMessages) {
                    return Err(MsgError::Missing(Permission::ManageMessages));
                }
                if author != a && of.as_ref() != Some(&author) {
                    return Err(MsgError::Invalid("auteur du message"));
                }
                let k = self.index.remove(msg).ok_or(MsgError::NotFound)?;
                self.messages.remove(&k);
            }
            MsgOpKind::React { msg, emoji } => {
                let m = self.get_mut(msg)?;
                let key = emoji_key(emoji);
                let i = match m.reactions.iter().position(|r| emoji_key(&r.0) == key) {
                    Some(i) => i,
                    None if m.reactions.len() >= MAX_REACTIONS_PER_MESSAGE => return Err(MsgError::Invalid("trop de réactions")),
                    None => {
                        m.reactions.push((emoji.clone(), BTreeSet::new(), BTreeSet::new()));
                        m.reactions.len() - 1
                    }
                };
                m.reactions[i].1.insert(a.into());
                if op.extra.tags.contains(&SUPER) {
                    m.reactions[i].2.insert(a.into());
                }
            }
            MsgOpKind::Unreact { msg, emoji } => {
                if op.extra.of.is_some() && !g.has(Permission::ManageMessages) {
                    return Err(MsgError::Missing(Permission::ManageMessages));
                }
                let a = op.extra.of.as_deref().unwrap_or(a);
                let m = self.get_mut(msg)?;
                let key = emoji_key(emoji);
                if let Some(i) = m.reactions.iter().position(|r| emoji_key(&r.0) == key) {
                    m.reactions[i].1.remove(a);
                    m.reactions[i].2.remove(a);
                    if m.reactions[i].1.is_empty() {
                        m.reactions.remove(i);
                    }
                }
            }
            MsgOpKind::Pin { msg } | MsgOpKind::Unpin { msg } => {
                self.get_mut(msg)?.pinned = matches!(op.kind, MsgOpKind::Pin { .. });
            }
            MsgOpKind::CreateThread { root, name } => {
                let thread_id = &crate::ids::child('t', &op.id);
                if self.threads.contains_key(thread_id) || self.gone_threads.contains(thread_id) {
                    return Err(MsgError::Invalid("fil"));
                }
                if let Some(r) = root {
                    let m = self.get_mut(r)?;
                    if m.thread_id.is_some() {
                        return Err(MsgError::Invalid("fil déjà créé"));
                    }
                    m.thread_id = Some(thread_id.clone());
                }
                self.threads.insert(
                    thread_id.clone(),
                    ThreadMeta {
                        id: thread_id.clone(),
                        root: root.clone(),
                        name: name.trim().into(),
                        owner: a.into(),
                        created_at: op.at,
                        archived: false,
                    },
                );
            }
            MsgOpKind::UpdateThread { thread_id, name, archived } => {
                let t = self.threads.get_mut(thread_id).ok_or(MsgError::NotFound)?;
                if t.owner != a && !g.has(Permission::ManageThreads) {
                    return Err(MsgError::Missing(Permission::ManageThreads));
                }
                if op.extra.gone {
                    let root = t.root.clone();
                    self.threads.remove(thread_id);
                    self.gone_threads.insert(thread_id.clone());
                    if let Some(m) = root.and_then(|r| self.get_mut(&r).ok()) {
                        m.thread_id = None;
                    }
                    return Ok(());
                }
                if let Some(n) = name {
                    t.name = n.trim().into();
                }
                if let Some(x) = archived {
                    t.archived = *x;
                }
            }
            MsgOpKind::Vote { msg, choices } => {
                if op.extra.close {
                    let m = self.get_mut(msg)?;
                    if m.author != a && !g.has(Permission::ManageMessages) {
                        return Err(MsgError::Missing(Permission::ManageMessages));
                    }
                    let p = m.poll.as_mut().ok_or(MsgError::NotFound)?;
                    p.spec.ends_at = Some(p.spec.ends_at.map_or(op.at, |e| e.min(op.at)));
                    return Ok(());
                }
                let p = self.get_mut(msg)?.poll.as_mut().ok_or(MsgError::NotFound)?;
                // Rien d'une date falsifiée ne se voit ici : l'heure d'arrivée est jugée avant (`State::ingest`).
                if p.spec.ends_at.is_some_and(|e| op.at > e) {
                    return Err(MsgError::Invalid("sondage clos"));
                }
                if choices.iter().any(|c| *c as usize >= p.spec.options.len()) || (!p.spec.multi && choices.len() > 1) {
                    return Err(MsgError::Invalid("réponse"));
                }
                if choices.is_empty() {
                    p.votes.remove(a);
                } else {
                    p.votes.insert(a.into(), choices.clone());
                }
            }
        }
        Ok(())
    }

    fn get_mut(&mut self, id: &str) -> Result<&mut StoredMessage, MsgError> {
        let k = self.index.get(id).ok_or(MsgError::NotFound)?;
        self.messages.get_mut(k).ok_or(MsgError::NotFound)
    }
}

/// Nom de l'autocollant, si le message a bien la forme d'un autocollant : sinon c'est une image ordinaire.
fn sticker_of(op: &MsgOp) -> Option<String> {
    op.extra.sticker.as_ref().filter(|s| is_sticker_post(&op.kind) && sticker_name_ok(&s.name)).map(|s| s.name.clone())
}

/// Étiquettes d'un sujet, sans doublon, cinq au plus.
fn tags_of(x: &PostExtra) -> Vec<u8> {
    let mut seen = BTreeSet::new();
    x.tags.iter().copied().filter(|t| seen.insert(*t)).take(MAX_POST_TAGS).collect()
}

pub fn sticker_name_ok(n: &str) -> bool {
    !n.trim().is_empty() && n.chars().count() <= STICKER_NAME && crate::ids::clean_text(n)
}

/// Un autocollant est seul dans son message : une image petite et légère, sans texte.
fn is_sticker_post(kind: &MsgOpKind) -> bool {
    let MsgOpKind::Post { content, attachments, call: None, once: false, poll: None, .. } = kind else { return false };
    let [a] = attachments.as_slice() else { return false };
    content.is_empty()
        && a.voice.is_none()
        && matches!(a.mime.as_str(), "image/png" | "image/webp" | "image/gif")
        && a.size <= STICKER_SIZE
        && a.width.zip(a.height).is_some_and(|(w, h)| (1..=STICKER_SIDE).contains(&w) && (1..=STICKER_SIDE).contains(&h))
}

/// Échéance d'un message éphémère.
pub fn expiry(at: i64, ttl: Option<u64>) -> Option<i64> {
    ttl.map(|s| at.saturating_add((s.min(MAX_TTL) as i64) * 1000))
}

/// Échéance d'un message : la carte d'une capsule ne s'efface pas avant sa date, sa durée de vie
/// commence à l'ouverture.
pub fn post_expiry(at: i64, ttl: Option<u64>, extra: &PostExtra) -> Option<i64> {
    expiry(extra.capsule.as_ref().map_or(at, |c| c.opens_at.max(at)), ttl)
}

/// Contrôles qui ne dépendent que de l'opération et des droits de son auteur.
fn validate(op: &MsgOp, g: Grants) -> Result<(), MsgError> {
    let need = |p: Permission| if g.has(p) { Ok(()) } else { Err(MsgError::Missing(p)) };
    match &op.kind {
        MsgOpKind::Post { content, attachments, call, once, poll, .. } => {
            need(Permission::SendMessages)?;
            if !attachments.is_empty() {
                need(Permission::AttachFiles)?;
            }
            if content.chars().count() > MAX_CONTENT || attachments.len() > MAX_ATTACHMENTS {
                return Err(MsgError::Invalid("taille"));
            }
            if content.trim().is_empty() && attachments.is_empty() && call.is_none() && poll.is_none() {
                return Err(MsgError::Invalid("vide"));
            }
            if let Some(v) = attachments.iter().find_map(|a| a.voice.as_ref().map(|v| (a, v))) {
                voice_ok(v.0, v.1, attachments.len())?;
            }
            if let Some(p) = poll {
                if !content.is_empty() || !attachments.is_empty() || call.is_some() || *once {
                    return Err(MsgError::Invalid("un sondage est seul dans son message"));
                }
                poll_ok(p, op.at)?;
            }
        }
        MsgOpKind::Vote { choices, .. } => {
            need(Permission::SendMessages)?;
            let distinct: BTreeSet<u8> = choices.iter().copied().collect();
            if choices.len() > MAX_ANSWERS || distinct.len() != choices.len() {
                return Err(MsgError::Invalid("vote"));
            }
        }
        MsgOpKind::Edit { content, .. } => {
            if content.chars().count() > MAX_CONTENT {
                return Err(MsgError::Invalid("taille"));
            }
        }
        MsgOpKind::React { emoji, .. } => {
            need(Permission::AddReactions)?;
            if emoji.name.len() > 64 || emoji.unicode.as_ref().is_some_and(|u| u.len() > 64) {
                return Err(MsgError::Invalid("emoji"));
            }
        }
        MsgOpKind::Pin { .. } | MsgOpKind::Unpin { .. } => {
            if !g.has(Permission::ManageMessages) {
                need(Permission::PinMessages)?;
            }
        }
        MsgOpKind::CreateThread { name, .. } => {
            need(Permission::CreateThreads)?;
            if name.trim().is_empty() || name.chars().count() > 100 {
                return Err(MsgError::Invalid("nom du fil"));
            }
        }
        MsgOpKind::Delete { of: Some(_), .. } => need(Permission::ManageMessages)?,
        MsgOpKind::UpdateThread { name: Some(n), .. } if n.trim().is_empty() || n.chars().count() > 100 => {
            return Err(MsgError::Invalid("nom du fil"));
        }
        _ => {}
    }
    Ok(())
}

fn voice_ok(a: &AttachmentMeta, v: &VoiceMeta, files: usize) -> Result<(), MsgError> {
    let ok = files == 1 && matches!(a.mime.as_str(), "audio/ogg" | "audio/webm") && a.size <= MAX_VOICE_SIZE && (1..=MAX_VOICE_MS).contains(&v.duration_ms) && v.peaks.len() <= MAX_PEAKS;
    if ok { Ok(()) } else { Err(MsgError::Invalid("message vocal")) }
}

fn poll_ok(p: &PollSpec, at: i64) -> Result<(), MsgError> {
    let text = |s: &str, max: usize| !s.trim().is_empty() && s.chars().count() <= max && crate::ids::clean_text(s);
    let ok = text(&p.question, MAX_QUESTION)
        && (2..=MAX_ANSWERS).contains(&p.options.len())
        && p.options.iter().all(|o| text(o, MAX_ANSWER))
        && p.ends_at.is_none_or(|e| POLL_MS.contains(&e.saturating_sub(at)));
    if ok { Ok(()) } else { Err(MsgError::Invalid("sondage")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post_ttl(id: &str, l: u64, author: &str, text: &str, ttl: Option<u64>) -> MsgOp {
        op(
            id,
            l,
            author,
            MsgOpKind::Post {
                content: text.into(),
                reply_to: None,
                attachments: vec![],
                mention_everyone: false,
                mentions: vec![],
                call: None,
                ttl,
                once: false,
                poll: None,
            },
        )
    }
    fn post(id: &str, l: u64, author: &str, text: &str) -> MsgOp {
        post_ttl(id, l, author, text, None)
    }
    fn op(id: &str, l: u64, author: &str, kind: MsgOpKind) -> MsgOp {
        MsgOp { id: id.into(), lamport: l, author: author.into(), at: l as i64 * 1000, srv: 0, salt: [0; 16], kind, extra: Default::default() }
    }
    fn heart() -> EmojiRef {
        EmojiRef { unicode: Some("\u{2764}\u{fe0f}".into()), custom_id: None, name: "heart".into() }
    }
    fn g() -> Grants {
        Grants::dm()
    }

    #[test]
    fn post_edit_react_delete() {
        let mut log = ChannelLog::default();
        assert!(log.insert(post("m1", 1, "a", "salut"), g()).unwrap().created);
        log.insert(op("e", 2, "a", MsgOpKind::Edit { msg: "m1".into(), content: "salut !".into(), expires: None }), g()).unwrap();
        log.insert(op("r", 3, "b", MsgOpKind::React { msg: "m1".into(), emoji: heart() }), g()).unwrap();
        assert_eq!(log.get("m1").unwrap().content, "salut !");
        assert_eq!(log.get("m1").unwrap().reactions[0].1.len(), 1);
        // b ne peut ni modifier ni supprimer le message de a dans un MP.
        log.insert(op("x", 4, "b", MsgOpKind::Edit { msg: "m1".into(), content: "pirate".into(), expires: None }), g()).unwrap();
        log.insert(op("y", 5, "b", MsgOpKind::Delete { msg: "m1".into(), of: None }), g()).unwrap();
        assert_eq!(log.get("m1").unwrap().content, "salut !");
        let fx = log.insert(op("z", 6, "a", MsgOpKind::Delete { msg: "m1".into(), of: None }), g()).unwrap();
        assert_eq!(fx.deleted.as_deref(), Some("m1"));
        assert!(fx.erase_ops.contains(&"m1".to_string()) && fx.erase_ops.contains(&"e".to_string()));
        assert!(log.get("m1").is_none());
        assert!(!format!("{log:?}").contains("salut"), "le texte supprimé ne doit rester nulle part");
        assert!(log.contains("m1"), "l'id reste connu pour ne pas être redemandé");
        assert!(log.ops().all(|o| o.id != "m1"), "un message supprimé n'est plus transmis");
    }

    #[test]
    fn delete_that_arrives_before_the_message_still_wins() {
        let mut log = ChannelLog::default();
        log.insert(op("d", 2, "a", MsgOpKind::Delete { msg: "m1".into(), of: None }), g()).unwrap();
        let fx = log.insert(post("m1", 1, "a", "trop tard"), g()).unwrap();
        assert!(!fx.created);
        assert_eq!(fx.erase_ops, vec!["m1".to_string()]);
        assert!(!format!("{log:?}").contains("trop tard"));
    }

    #[test]
    fn rejected_without_permission_and_order_converges() {
        let mut log = ChannelLog::default();
        assert!(log.insert(post("m0", 1, "m", "coucou"), Grants(0)).is_err());
        assert!(!log.contains("m0"));
        let ops = [post("m1", 1, "a", "1"), post("m2", 2, "b", "2"), post("m3", 3, "a", "3")];
        let (mut x, mut y) = (ChannelLog::default(), ChannelLog::default());
        for o in &ops {
            x.insert(o.clone(), g()).unwrap();
        }
        for o in ops.iter().rev() {
            y.insert(o.clone(), g()).unwrap();
        }
        let ids = |l: &ChannelLog| l.messages().map(|m| m.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&x), vec!["m1", "m2", "m3"]);
        assert_eq!(ids(&x), ids(&y));
    }

    #[test]
    fn ephemeral_messages_disappear_and_leave_no_text() {
        let mut log = ChannelLog::default();
        log.insert(post_ttl("m1", 1, "a", "secret", Some(60)), g()).unwrap();
        assert_eq!(log.page(None, 10, 30_000).0.len(), 1);
        assert_eq!(log.purge_expired(61_001), (vec!["m1".to_string()], vec!["m1".to_string()]));
        assert!(!format!("{log:?}").contains("secret"));
    }

    #[test]
    fn wipe_author_erases_messages_and_reactions_up_to_a_date() {
        let mut log = ChannelLog::default();
        log.insert(post("m1", 1, "a", "de a"), g()).unwrap();
        log.insert(post("m2", 2, "b", "de b"), g()).unwrap();
        log.insert(op("r", 3, "b", MsgOpKind::React { msg: "m1".into(), emoji: heart() }), g()).unwrap();
        log.insert(post("m4", 4, "b", "apres"), g()).unwrap();
        assert_eq!(log.wipe_author("b", 3000), vec!["m2".to_string()]);
        assert!(log.get("m2").is_none());
        assert!(log.get("m1").unwrap().reactions.is_empty());
        assert!(log.get("m4").is_some(), "l'ordre ne touche pas ce qui est plus récent");
    }

    #[test]
    fn reactions_keep_the_order_they_were_added_in() {
        let e = |c: &str| EmojiRef { unicode: Some(c.into()), custom_id: None, name: String::new() };
        let ops = [
            post("m1", 1, "a", "x"),
            op("r1", 2, "a", MsgOpKind::React { msg: "m1".into(), emoji: e("🔥") }),
            op("r2", 3, "b", MsgOpKind::React { msg: "m1".into(), emoji: e("👍") }),
            op("r3", 4, "b", MsgOpKind::React { msg: "m1".into(), emoji: e("🔥") }),
            op("r4", 5, "a", MsgOpKind::React { msg: "m1".into(), emoji: e("🎉") }),
        ];
        let read = |l: &ChannelLog| l.get("m1").unwrap().reactions.iter().map(|r| (r.0.unicode.clone().unwrap(), r.1.len())).collect::<Vec<_>>();
        let (mut x, mut y) = (ChannelLog::default(), ChannelLog::default());
        ops.iter().for_each(|o| drop(x.insert(o.clone(), g()).unwrap()));
        ops.iter().rev().for_each(|o| drop(y.insert(o.clone(), g()).unwrap()));
        assert_eq!(read(&x), [("🔥".to_string(), 2), ("👍".into(), 1), ("🎉".into(), 1)]);
        assert_eq!(read(&x), read(&y));
        x.insert(op("r5", 6, "b", MsgOpKind::Unreact { msg: "m1".into(), emoji: e("👍") }), g()).unwrap();
        assert_eq!(read(&x).len(), 2);
    }

    #[test]
    fn paging_around_and_pins() {
        let mut log = ChannelLog::default();
        for i in 1..=30u64 {
            log.insert(post(&format!("m{i:02}"), i, "a", "x"), g()).unwrap();
        }
        let (p1, more) = log.page(None, 10, 0);
        assert!(more);
        assert_eq!(p1.first().unwrap().id, "m21");
        assert_eq!(log.page(Some("m21"), 10, 0).0.last().unwrap().id, "m20");
        // Autour d'un vieux message, puis la suite jusqu'au présent : ni trou ni doublon.
        let (v, before, after) = log.around("m15", 10, 0);
        let mut seen: Vec<_> = v.iter().map(|m| m.id.clone()).collect();
        assert_eq!((seen[0].as_str(), seen[10].as_str(), before, after), ("m10", "m20", true, true));
        loop {
            let (v, more) = log.page_after(seen.last().unwrap(), 4, 0);
            seen.extend(v.iter().map(|m| m.id.clone()));
            if !more {
                break;
            }
        }
        assert_eq!(seen, (10..=30).map(|i| format!("m{i}")).collect::<Vec<_>>());
        assert_eq!(log.around("m30", 10, 0).2, false);
        assert!(log.page_after("m30", 10, 0).0.is_empty());
        log.insert(op("p", 40, "b", MsgOpKind::Pin { msg: "m05".into() }), g()).unwrap();
        assert_eq!(log.pinned().len(), 1);
    }

    fn picture(size: u64, side: u32) -> AttachmentMeta {
        AttachmentMeta { id: "a".into(), name: "autocollant.png".into(), size, mime: "image/png".into(), width: Some(side), height: Some(side), duration_ms: None, root: [0; 32], file_key: [0; 32], thumbnail: None, voice: None }
    }

    fn sent(id: &str, l: u64, content: &str, attachments: Vec<AttachmentMeta>, extra: declined_proto::extra::PostExtra) -> MsgOp {
        let kind = MsgOpKind::Post { content: content.into(), reply_to: None, attachments, mention_everyone: false, mentions: vec![], call: None, ttl: None, once: false, poll: None };
        MsgOp { extra, ..op(id, l, "alice", kind) }
    }

    #[test]
    fn what_follows_a_message_is_bounded() {
        use declined_proto::extra::{tail, PostExtra, Sticker};
        let with = |name: &str| PostExtra { sticker: Some(Sticker { name: name.into() }), tags: vec![3, 3, 1, 2, 4, 5, 6], ..Default::default() };
        let mut log = ChannelLog::default();
        let cases: [(&str, &str, Vec<AttachmentMeta>, PostExtra, bool); 7] = [
            ("m1", "", vec![picture(1000, 320)], with("Chat"), true),
            ("m2", "texte", vec![picture(1000, 320)], with("Chat"), false),
            ("m3", "", vec![picture(STICKER_SIZE + 1, 320)], with("Chat"), false),
            ("m4", "", vec![picture(1000, 321)], with("Chat"), false),
            ("m5", "", vec![picture(1000, 320), picture(1000, 320)], with("Chat"), false),
            ("m6", "", vec![picture(1000, 320)], with(&"x".repeat(33)), false),
            ("m7", "", vec![picture(1000, 320)], with("a\u{202e}b"), false),
        ];
        for (i, (id, content, files, extra, shown)) in cases.into_iter().enumerate() {
            log.insert(sent(id, i as u64 + 1, content, files, extra), Grants::dm()).unwrap();
            let m = log.get(id).unwrap();
            assert_eq!(m.sticker.is_some(), shown, "{id}");
            assert!(m.tags.len() <= MAX_POST_TAGS);
        }
        assert_eq!(log.get("m1").unwrap().tags, [3, 1, 2, 4, 5]);
        // Une version plus ancienne lit la même opération et ignore la suite.
        let new = sent("m1", 1, "", vec![picture(1000, 320)], with("Chat"));
        let body = [declined_proto::encode(&new).unwrap(), tail(&new.extra)].concat();
        let old: MsgOp = declined_proto::decode(&body).unwrap();
        assert!(old.kind == new.kind && old.extra == PostExtra::default());
    }
}
