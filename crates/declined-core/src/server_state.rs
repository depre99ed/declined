//! État d'un serveur sans serveur central.
//!
//! Chaque changement (salon, rôle, membre…) est une opération signée par son auteur
//! (la signature est vérifiée AVANT d'arriver ici). Chaque opération nomme ses `parents` : les
//! dernières que son auteur connaissait. Tous les membres qui ont les mêmes opérations les
//! rejouent dans le même ordre et obtiennent donc le même état.
//!
//! Règles :
//! - **Chaque opération est jugée d'après ses seuls ancêtres**, donc une fois pour toutes et
//!   pareil chez tout le monde. Celle que son auteur n'avait pas le droit d'écrire n'entre pas.
//! - **Un retrait de droits l'emporte.** Si quelqu'un est expulsé ou perd un droit, ce qu'il
//!   présente comme « en même temps » et qui utilise ce droit est annulé : antidater ne sert à
//!   rien. Exception : une action ordinaire (inviter, créer un salon) sur laquelle un autre
//!   membre s'est appuyé sans connaître le retrait a vraiment eu lieu, elle reste.
//! - Personne n'annule ce qu'a fait quelqu'un d'aussi haut placé que soi.
//!
//! Changer ces règles séparerait les anciennes versions des nouvelles : toute modification
//! demande un nouveau numéro de protocole.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use declined_proto::extra::{self, BotOp, ChannelExtra, EmojiExtra, Event, EventOp, ForumTag, HookOp, MemberMore, RoleExtra, ServerExtra, ServerProfile};
use serde::{Deserialize, Serialize};

use crate::ids::child;
use crate::model::{
    perms_from_slice, ChannelKind, OverwriteTarget, Permission, PermissionOverwrite,
};

pub type UserId = String;
pub type ObjId = String;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerOpKind {
    /// Toujours la première opération ; son auteur devient propriétaire.
    CreateServer { name: String },
    /// Groupe privé : un seul salon (même id que le groupe), tout le monde peut le renommer,
    /// ajouter quelqu'un ou régler les messages éphémères.
    CreateGroup { name: String, members: Vec<UserId> },
    UpdateServer {
        name: Option<String>,
        description: Option<String>,
        icon_blob: Option<Option<String>>,
        banner_blob: Option<Option<String>>,
        allow_unofficial_clients: Option<bool>,
    },
    TransferOwnership { to: UserId },
    DeleteServer,

    /// Les objets créés portent un identifiant dérivé de l'opération (`ids::child`).
    CreateRole { name: String },
    UpdateRole {
        id: ObjId,
        name: Option<String>,
        color: Option<Option<String>>,
        hoist: Option<bool>,
        mentionable: Option<bool>,
        permissions: Option<u64>,
    },
    DeleteRole { id: ObjId },
    /// Du plus haut au plus bas (sans @everyone).
    ReorderRoles { ids: Vec<ObjId> },

    CreateCategory { name: String },
    UpdateCategory { id: ObjId, name: String },
    DeleteCategory { id: ObjId },
    MoveCategory { id: ObjId, position: i32 },

    CreateChannel { name: String, kind: ChannelKind, category_id: Option<ObjId>, private: bool },
    UpdateChannel {
        id: ObjId,
        name: Option<String>,
        topic: Option<String>,
        ephemeral_seconds: Option<Option<u64>>,
        slowmode_seconds: Option<u32>,
        user_limit: Option<u32>,
        overwrites: Option<Vec<WireOverwrite>>,
    },
    DeleteChannel { id: ObjId },
    MoveChannel { id: ObjId, category_id: Option<ObjId>, position: i32 },

    /// Un membre ajoute quelqu'un qui a présenté une invitation valide de ce membre.
    AddMember { user: UserId, invite_code_hash: String },
    Leave,
    SetMemberRoles { user: UserId, roles: Vec<ObjId> },
    SetNickname { user: UserId, nickname: Option<String> },
    Kick { user: UserId, reason: String },
    Ban { user: UserId, reason: String },
    Unban { user: UserId },

    CreateEmoji { name: String, blob: String, animated: bool },
    RenameEmoji { id: ObjId, name: String },
    DeleteEmoji { id: ObjId },

    /// Exclusion temporaire jusqu'à `until` (ms), ou levée (`None`).
    Timeout { user: UserId, until: Option<i64> },

    /// Son de la table : `volume` de 0 à 100.
    CreateSound { name: String, blob: String, emoji: Option<String>, volume: u8 },
    DeleteSound { id: ObjId },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WireOverwrite {
    pub target: String,
    pub is_role: bool,
    pub allow: u64,
    pub deny: u64,
}

impl From<&PermissionOverwrite> for WireOverwrite {
    fn from(o: &PermissionOverwrite) -> Self {
        WireOverwrite {
            target: o.target_id.clone(),
            is_role: o.target_kind == OverwriteTarget::Role,
            allow: perms_from_slice(&o.allow),
            deny: perms_from_slice(&o.deny),
        }
    }
}

/// Opération déjà authentifiée (signature hybride vérifiée par la couche au-dessus).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerOp {
    /// Calculé à partir du contenu (voir `ids`), jamais transmis.
    #[serde(skip)]
    pub id: ObjId,
    /// Exactement 1 + la plus grande horloge des parents.
    pub lamport: u64,
    pub parents: Vec<ObjId>,
    /// Aléa : l'identifiant ne permet pas de deviner le contenu.
    pub salt: [u8; 16],
    pub author: UserId,
    pub at: i64,
    pub kind: ServerOpKind,
    /// Ajouts depuis la 1.0.5, à la suite de l'opération (voir `declined_proto::extra`) : lus des mêmes
    /// octets signés, ignorés par les versions plus anciennes. Jamais un droit n'en dépend.
    #[serde(skip)]
    pub extra: Vec<u8>,
}

impl ServerOpKind {
    pub fn is_genesis(&self) -> bool {
        matches!(self, ServerOpKind::CreateServer { .. } | ServerOpKind::CreateGroup { .. })
    }
}

impl ServerOp {
    fn order_key(&self) -> (u64, &str, &str) {
        (self.lamport, self.author.as_str(), self.id.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoleState {
    pub id: ObjId,
    pub name: String,
    pub color: Option<String>,
    pub hoist: bool,
    pub mentionable: bool,
    pub permissions: u64,
    /// Seconde couleur d'un dégradé.
    pub color2: Option<[u8; 3]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoryState {
    pub id: ObjId,
    pub name: String,
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelState {
    pub id: ObjId,
    pub name: String,
    pub topic: String,
    pub kind: ChannelKind,
    pub category_id: Option<ObjId>,
    pub position: i32,
    pub private: bool,
    pub ephemeral_seconds: Option<u64>,
    pub slowmode_seconds: u32,
    pub user_limit: u32,
    pub overwrites: Vec<WireOverwrite>,
    pub forum: bool,
    pub tags: Vec<ForumTag>,
    /// Plus petit numéro jamais donné à une étiquette : un numéro retiré ne ressert pas.
    pub next_tag: u8,
    pub created_by: UserId,
}

impl ChannelState {
    fn set_tags(&mut self, tags: Vec<ForumTag>) {
        let mut seen = BTreeSet::new();
        self.tags = tags
            .into_iter()
            .filter(|t| !t.name.trim().is_empty() && t.name.chars().count() <= MAX_TAG_NAME && crate::ids::clean_text(&t.name) && seen.insert(t.id))
            .take(MAX_TAGS)
            .collect();
        self.next_tag = self.tags.iter().map(|t| t.id.saturating_add(1)).fold(self.next_tag, u8::max);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberState {
    pub user: UserId,
    pub nickname: Option<String>,
    pub roles: BTreeSet<ObjId>,
    pub joined_at: i64,
    /// Profil choisi pour ce serveur seulement.
    pub profile: Option<MemberProfile>,
    /// Commandes annoncées, si c'est un bot (JSON, relu par `rich::commands`).
    pub commands: Option<String>,
    /// Rendez-vous où cette personne compte venir.
    pub going: BTreeSet<ObjId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventState {
    pub id: ObjId,
    pub event: Event,
    pub by: UserId,
}

/// Membre déclaré bot par quelqu'un qui gère le serveur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BotState {
    /// Personne qui l'a ajouté.
    pub owner: UserId,
    /// Salons qu'il lit en entier.
    pub read: BTreeSet<ObjId>,
    /// Sait qui est en vocal, et peut y jouer du son.
    pub voice: bool,
    pub rules: Vec<extra::BotRule>,
    /// Lit aussi les salons qu'il crée ; lit tout ce qu'il voit.
    pub own: bool,
    pub all: bool,
    pub added_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberProfile {
    /// Empreintes d'images, en hexadécimal.
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub bio: Option<String>,
    pub theme: Option<[[u8; 3]; 2]>,
}

/// Un profil de serveur reçu : ce qui est hors bornes n'existe pas. Tout vide : retour au profil normal.
fn member_profile(p: ServerProfile) -> Option<MemberProfile> {
    let bio = p.bio.filter(|b| !b.trim().is_empty() && b.chars().count() <= 190 && crate::ids::clean_text(&b.replace('\n', " ")));
    let out = MemberProfile { avatar: p.avatar.map(hex::encode), banner: p.banner.map(hex::encode), bio, theme: p.theme };
    (out.avatar.is_some() || out.banner.is_some() || out.bio.is_some() || out.theme.is_some()).then_some(out)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmojiState {
    pub id: ObjId,
    pub name: String,
    pub blob: String,
    pub animated: bool,
    pub created_by: UserId,
    /// Nom d'autocollant : cette image n'est alors pas proposée comme emoji.
    pub sticker: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundState {
    pub id: ObjId,
    pub name: String,
    pub blob: String,
    pub emoji: Option<String>,
    pub volume: u8,
    pub created_by: UserId,
    pub created_at: i64,
}

/// Webhook déclaré. Retiré, il reste connu : ses anciens messages gardent leur nom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookState {
    pub id: ObjId,
    pub channel: ObjId,
    pub name: String,
    pub avatar: Option<String>,
    /// Peut prévenir tout le monde (si la personne qui le porte en a le droit).
    pub everyone: bool,
    /// Compte qui signe et envoie ses messages : il n'a jamais plus de droits que lui.
    pub owner: UserId,
    pub created_at: i64,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BanState {
    pub reason: String,
    pub at: i64,
    pub by: UserId,
}

/// Exclusion temporaire, en cours ou passée : les anciennes servent à juger un message qui
/// arrive après coup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeoutState {
    /// Opération qui l'a décidée.
    pub id: ObjId,
    pub lamport: u64,
    pub from: i64,
    /// Fin réelle : ramenée à la date de la levée ou de l'exclusion qui la remplace.
    pub until: i64,
    /// Ni levée, ni remplacée.
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServerState {
    pub id: ObjId,
    pub name: String,
    pub description: String,
    pub icon_blob: Option<String>,
    pub banner_blob: Option<String>,
    pub owner: UserId,
    pub deleted: bool,
    pub is_group: bool,
    pub allow_unofficial_clients: bool,
    /// Rôles hors @everyone, ordonnés du plus haut au plus bas.
    pub roles: Vec<RoleState>,
    pub everyone_permissions: u64,
    pub categories: BTreeMap<ObjId, CategoryState>,
    pub channels: BTreeMap<ObjId, ChannelState>,
    pub members: BTreeMap<UserId, MemberState>,
    pub bans: BTreeMap<UserId, BanState>,
    pub emojis: BTreeMap<ObjId, EmojiState>,
    pub used_invites: BTreeSet<String>,
    /// Anciens membres (pour vérifier l'auteur d'anciens messages).
    pub former: BTreeSet<UserId>,
    /// Salons supprimés volontairement (et non disparus parce que leur création a été annulée).
    pub deleted_channels: BTreeSet<ObjId>,
    /// Opérations annulées (id → raison), utiles pour le débogage et le journal d'audit.
    pub rejected: BTreeMap<ObjId, String>,
    /// Incrémenté à chaque départ/expulsion/bannissement : signal de rotation des clés de groupe.
    pub membership_epoch: u64,
    pub max_lamport: u64,
    /// Exclusions temporaires. Partir puis revenir n'en efface aucune.
    pub timeouts: BTreeMap<UserId, Vec<TimeoutState>>,
    pub sounds: BTreeMap<ObjId, SoundState>,
    pub hooks: BTreeMap<ObjId, HookState>,
    pub bots: BTreeMap<UserId, BotState>,
    pub events: BTreeMap<ObjId, EventState>,
}

/// Webhooks en service, puis connus en tout (retirés compris).
pub const MAX_HOOKS: usize = 30;
const HOOKS_KEPT: usize = 300;
pub const MAX_BOTS: usize = 10;
pub const MAX_EVENTS: usize = 100;
/// Un rendez-vous sans fin annoncée est passé trois heures après son début.
pub const EVENT_LENGTH: i64 = 3 * 3_600_000;

pub const MAX_NAME: usize = 100;
pub const MAX_TOPIC: usize = 1024;
/// Chaque message est chiffré séparément pour chaque membre : au-delà, l'envoi deviendrait lourd.
pub const MAX_MEMBERS: usize = 50;
pub const MAX_GROUP: usize = 20;
pub const MAX_OVERWRITES: usize = 100;
/// Bits de permission qui existent.
pub const ALL_BITS: u64 = (1 << Permission::ALL.len()) - 1;
pub const MAX_ROLES: usize = 250;
pub const MAX_CHANNELS: usize = 500;
pub const MAX_EMOJIS: usize = 100;
/// Parmi les emojis (une version plus ancienne les compte comme tels).
pub const MAX_SERVER_STICKERS: usize = 50;
/// Étiquettes d'un forum.
pub const MAX_TAGS: usize = 20;
pub const MAX_TAG_NAME: usize = 20;
pub const MAX_SOUNDS: usize = 24;
/// Durée maximale d'une exclusion temporaire (celle de Discord).
pub const MAX_TIMEOUT_MS: i64 = 28 * DAY_MS;
const DAY_MS: i64 = 86_400_000;
/// Exclusions gardées par personne.
const TIMEOUTS_KEPT: usize = 32;
/// Un message parti au moment même de l'exclusion, ou d'un PC dont l'horloge avance un peu.
const TIMEOUT_GRACE_MS: i64 = 2 * 60_000;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum OpError {
    #[error("{}", .0.refusal())]
    Missing(Permission),
    #[error("Cette personne ou ce rôle est au-dessus de toi.")]
    Hierarchy,
    #[error("Cet élément n'existe plus.")]
    NotFound,
    #[error("{}", explain(.0))]
    Invalid(&'static str),
    #[error("Ce serveur a été supprimé.")]
    Deleted,
    #[error("Cette personne n'est pas membre.")]
    NotMember,
    #[error("Tu es exclu temporairement de ce serveur.")]
    TimedOut,
}

fn explain(what: &str) -> &'static str {
    match what {
        "nom" => "Ce nom ne convient pas : de 1 à 100 caractères.",
        "pseudo" => "Ce pseudo est trop long.",
        "description" | "sujet" => "Ce texte est trop long.",
        "banni" => "Cette personne est bannie de ce serveur.",
        "déjà membre" => "Cette personne est déjà membre.",
        "complet" => "Il n'y a plus de place : le nombre maximal de membres est atteint.",
        "invitation déjà utilisée" => "Cette invitation a déjà servi à cette personne.",
        "déjà propriétaire" => "Ce serveur est déjà à cette personne.",
        "le propriétaire doit transférer le serveur" => "Ce serveur est à toi : cède-le à un membre ou supprime-le avant de partir.",
        "la table de sons est pleine" => "La table de sons est pleine.",
        "trop d'exceptions" => "Ce salon a trop d'exceptions de permissions.",
        "durée" => "Cette durée n'est pas possible : 28 jours au plus.",
        "couleur" => "Cette couleur n'est pas valable.",
        "emoji" => "Cet émoji ne peut pas être ajouté : nom déjà pris, ou limite atteinte.",
        "son" => "Ce son n'est pas valable.",
        "sans objet dans un groupe" => "Cette action n'existe pas dans un groupe.",
        _ => "Cette action n'est pas possible.",
    }
}

pub const MAX_PARENTS: usize = 32;
pub const MAX_OPS: usize = 20_000;
/// Places gardées à la propriétaire et aux modérateurs quand le journal est presque plein.
const RESERVE: usize = 5_000;
/// Actions gardées par personne : assez pour des années, trop peu pour remplir le journal.
const MEMBER_OPS: usize = 500;
const STAFF_OPS: usize = 5_000;
/// États intermédiaires gardés sous la main pendant l'ajout d'un lot.
const CACHE: usize = 32;

/// Ce qu'une opération change exactement par rapport à ce que son auteur voyait. Deux
/// changements simultanés du même objet s'additionnent au lieu que l'un efface l'autre.
#[derive(Debug, Clone, PartialEq)]
enum Delta {
    None,
    Roles { add: BTreeSet<ObjId>, remove: BTreeSet<ObjId> },
    Perms { add: u64, remove: u64 },
    Overwrites(Vec<(WireOverwrite, bool)>),
    /// Exclusions que l'auteur voyait en cours : lui seul les lève ou les remplace. Une autre
    /// décidée au même moment reste donc, quel que soit l'ordre d'arrivée.
    Timeouts(BTreeSet<ObjId>),
}

/// Verdict sur une opération, d'après ses SEULS ancêtres : il ne change donc jamais et il est
/// le même chez tout le monde, quel que soit l'ordre d'arrivée.
#[derive(Debug, Clone)]
struct Judged {
    /// Rang de l'auteur quand il a décidé (0 = propriétaire).
    rank: usize,
    /// Droits que l'action utilise ou accorde.
    uses: u64,
    delta: Delta,
    cut: Option<Cut>,
}

/// Retrait de droits : il annule ce que les personnes visées présentent comme simultané.
#[derive(Debug, Clone)]
struct Cut {
    transfer: bool,
    /// Personne → (droits perdus, exclue ou descendue dans la hiérarchie).
    lost: BTreeMap<UserId, (u64, bool)>,
    /// Membres connus de l'auteur : eux seuls peuvent témoigner.
    members: BTreeSet<UserId>,
}

/// Journal d'opérations + état matérialisé.
#[derive(Debug, Clone, Default)]
pub struct ServerLog {
    /// Triées par (horloge, auteur, id) : les parents viennent toujours avant.
    ops: Vec<ServerOp>,
    index: HashMap<ObjId, u64>,
    judged: HashMap<ObjId, Arc<Judged>>,
    /// Opérations dont aucune autre ne dépend encore.
    tips: BTreeSet<ObjId>,
    counts: HashMap<UserId, usize>,
    /// Opérations annulées par un retrait de droits concurrent.
    dead: BTreeSet<ObjId>,
    /// Opérations qui s'appuient sur une annulée sans connaître le retrait : elles sont revérifiées.
    tainted: BTreeSet<ObjId>,
    state: ServerState,
}

#[derive(Default)]
struct Cache(Vec<(String, Arc<ServerState>)>);

impl Cache {
    fn get(&mut self, k: &str) -> Option<Arc<ServerState>> {
        let i = self.0.iter().position(|e| e.0 == k)?;
        let e = self.0.remove(i);
        let s = e.1.clone();
        self.0.push(e);
        Some(s)
    }

    fn put(&mut self, k: String, s: Arc<ServerState>) {
        if self.0.len() >= CACHE {
            self.0.remove(0);
        }
        self.0.push((k, s));
    }
}

fn key(parents: &[ObjId]) -> String {
    let p: BTreeSet<&str> = parents.iter().map(String::as_str).collect();
    p.into_iter().collect::<Vec<_>>().join(" ")
}

impl ServerLog {
    pub fn new(server_id: &str) -> Self {
        ServerLog { state: ServerState { id: server_id.into(), ..Default::default() }, ..Default::default() }
    }

    pub fn state(&self) -> &ServerState {
        &self.state
    }

    pub fn ops(&self) -> &[ServerOp] {
        &self.ops
    }

    pub fn contains(&self, op_id: &str) -> bool {
        self.index.contains_key(op_id)
    }

    pub fn op_ids(&self) -> BTreeSet<ObjId> {
        self.index.keys().cloned().collect()
    }

    /// Ces opérations et toutes celles dont elles dépendent : de quoi les vérifier de zéro.
    pub fn with_ancestors(&self, ids: impl IntoIterator<Item = ObjId>) -> BTreeSet<ObjId> {
        let mut out: BTreeSet<ObjId> = ids.into_iter().collect();
        for o in self.ops.iter().rev().filter(|_| !out.is_empty()).collect::<Vec<_>>() {
            if out.contains(&o.id) {
                out.extend(o.parents.iter().cloned());
            }
        }
        out
    }

    pub fn next_lamport(&self) -> u64 {
        self.ops.last().map_or(0, |o| o.lamport) + 1
    }

    /// Les parents de la prochaine opération : la dernière de chaque personne d'abord, pour que
    /// quelqu'un qui en fabrique des dizaines ne cache pas le travail des autres.
    pub fn heads(&self) -> Vec<ObjId> {
        let mut seen = BTreeSet::new();
        let (mut first, mut rest) = (Vec::new(), Vec::new());
        for o in self.ops.iter().rev().filter(|o| self.tips.contains(&o.id)) {
            if seen.insert(o.author.as_str()) { &mut first } else { &mut rest }.push(o.id.clone());
        }
        first.append(&mut rest);
        first.truncate(MAX_PARENTS);
        first
    }

    /// L'opération (que je viens d'écrire, après toutes les autres) est-elle permise ?
    pub fn check(&self, op: &ServerOp) -> Result<(), OpError> {
        judge(&self.state, op).map(|_| ())
    }

    /// Place cohérente dans le graphe : parents connus, horloge exacte, une seule création.
    fn fits(&self, op: &ServerOp) -> bool {
        if op.kind.is_genesis() {
            return self.ops.is_empty() && op.parents.is_empty() && op.lamport == 1;
        }
        !op.parents.is_empty()
            && op.parents.len() <= MAX_PARENTS
            && op.parents.iter().map(|p| self.index.get(p).copied()).try_fold(0u64, |m, l| l.map(|l| m.max(l))).and_then(|m| m.checked_add(1)) == Some(op.lamport)
    }

    /// Reste-t-il de la place pour une opération de plus de cette personne ?
    fn room(&self, author: &str) -> bool {
        use Permission::*;
        let staff = perms_from_slice(&[Administrator, ManageServer, ManageRoles, ManageChannels, KickMembers, BanMembers, ModerateMembers]);
        let n = self.counts.get(author).copied().unwrap_or(0);
        if self.state.owner.is_empty() || author == self.state.owner {
            self.ops.len() < MAX_OPS
        } else if self.state.base_permissions(author) & staff != 0 && !self.state.is_group {
            self.ops.len() < MAX_OPS && n < STAFF_OPS
        } else {
            self.ops.len() < MAX_OPS - RESERVE && n < MEMBER_OPS
        }
    }

    /// Ajoute des opérations dans n'importe quel ordre. Renvoie celles qui sont entrées.
    /// N'entrent pas : celles dont un parent manque (elles seront redemandées) et celles que
    /// leur auteur n'avait pas le droit d'écrire d'après ce qu'il connaissait lui-même.
    pub fn extend(&mut self, mut new: Vec<ServerOp>) -> Vec<ObjId> {
        new.sort_by(|a, b| a.order_key().cmp(&b.order_key()));
        let (mut added, mut cache, mut stale) = (Vec::new(), Cache::default(), false);
        let mut excess: HashMap<ObjId, ServerOp> = HashMap::new();
        for op in new {
            if self.contains(&op.id) {
                continue;
            }
            if !self.room(&op.author) {
                excess.insert(op.id.clone(), op);
                continue;
            }
            // Quelqu'un d'autre s'est appuyé sur une opération en trop : elle devient nécessaire.
            let (mut need, mut todo) = (Vec::new(), op.parents.clone());
            while let Some(p) = todo.pop() {
                if let Some(o) = excess.remove(&p) {
                    todo.extend(o.parents.iter().cloned());
                    need.push(o);
                }
            }
            need.sort_by(|a, b| a.order_key().cmp(&b.order_key()));
            for o in need.into_iter().chain([op]) {
                if self.ops.len() < MAX_OPS && self.fits(&o) {
                    self.admit(o, &mut added, &mut cache, &mut stale);
                }
            }
        }
        if stale {
            self.refresh();
        }
        added
    }

    fn admit(&mut self, op: ServerOp, added: &mut Vec<ObjId>, cache: &mut Cache, stale: &mut bool) {
        // Cas courant : l'auteur connaissait tout ce que je connais.
        let on_top = op.parents.iter().collect::<BTreeSet<_>>().len() == self.tips.len() && op.parents.iter().all(|p| self.tips.contains(p));
        if on_top && *stale {
            self.refresh();
            *stale = false;
        }
        let judged = if on_top { judge(&self.state, &op) } else { judge(&self.before(&op.parents, cache), &op) };
        let Ok(judged) = judged else { return };
        if on_top {
            let _ = apply(&mut self.state, &op, Some(&judged), true);
            self.state.max_lamport = op.lamport;
        } else {
            *stale = true;
        }
        for p in &op.parents {
            self.tips.remove(p);
        }
        self.tips.insert(op.id.clone());
        self.index.insert(op.id.clone(), op.lamport);
        self.judged.insert(op.id.clone(), Arc::new(judged));
        *self.counts.entry(op.author.clone()).or_default() += 1;
        added.push(op.id.clone());
        let at = self.ops.partition_point(|o| o.order_key() < op.order_key());
        self.ops.insert(at, op);
    }

    /// État que voyait quelqu'un qui connaissait exactement ces opérations et leurs ancêtres.
    fn before(&self, parents: &[ObjId], cache: &mut Cache) -> Arc<ServerState> {
        let k = key(parents);
        if let Some(s) = cache.get(&k) {
            return s;
        }
        let parent = match parents {
            [p] => self.find(p),
            _ => None,
        };
        let s = match parent.and_then(|p| Some((p, cache.get(&key(&p.parents))?))) {
            Some((p, s)) => {
                let mut s = (*s).clone();
                let _ = apply(&mut s, p, self.judged.get(&p.id).map(Arc::as_ref), true);
                s.max_lamport = p.lamport;
                s
            }
            None => self.resolve(Some(parents)).0,
        };
        let s = Arc::new(s);
        cache.put(k, s.clone());
        s
    }

    fn find(&self, id: &str) -> Option<&ServerOp> {
        let l = *self.index.get(id)?;
        let from = self.ops.partition_point(|o| o.lamport < l);
        self.ops[from..].iter().take_while(|o| o.lamport == l).find(|o| o.id == id)
    }

    fn refresh(&mut self) {
        let (state, dead, tainted) = self.resolve(None);
        (self.state, self.dead, self.tainted) = (state, dead, tainted);
    }

    /// Rejoue le journal (entier, ou seulement ces opérations et leurs ancêtres) :
    /// 1. les retraits de droits, de la personne la plus haut placée à la plus basse, annulent
    ///    ce que les personnes visées présentent comme simultané ;
    /// 2. le reste s'applique dans l'ordre commun.
    fn resolve(&self, only: Option<&[ObjId]>) -> (ServerState, BTreeSet<ObjId>, BTreeSet<ObjId>) {
        let n = self.ops.len();
        let at: HashMap<&str, usize> = self.ops.iter().enumerate().map(|(i, o)| (o.id.as_str(), i)).collect();
        let par: Vec<Vec<usize>> = self.ops.iter().map(|o| o.parents.iter().filter_map(|p| at.get(p.as_str()).copied()).collect()).collect();
        let up = |mut seen: Vec<bool>| {
            for i in (0..n).rev().filter(|i| !par[*i].is_empty()) {
                if seen[i] {
                    par[i].iter().for_each(|p| seen[*p] = true);
                }
            }
            seen
        };
        let down = |mut seen: Vec<bool>| {
            for i in 0..n {
                seen[i] = seen[i] || par[i].iter().any(|p| seen[*p]);
            }
            seen
        };
        let set = match only {
            None => vec![true; n],
            Some(ids) => {
                let mut s = vec![false; n];
                ids.iter().filter_map(|i| at.get(i.as_str())).for_each(|i| s[*i] = true);
                up(s)
            }
        };
        let judged: Vec<&Judged> = self.ops.iter().map(|o| self.judged[&o.id].as_ref()).collect();

        // Une opération que toutes les autres connaissent, ou qui les connaît toutes, n'annule rien.
        let mut alone = vec![true; n];
        let mut open: BTreeSet<usize> = BTreeSet::new();
        for i in (0..n).filter(|i| set[*i]) {
            par[i].iter().for_each(|p| {
                open.remove(p);
            });
            alone[i] = open.is_empty();
            open.insert(i);
        }
        let mut low = usize::MAX;
        for i in (0..n).rev().filter(|i| set[*i]) {
            alone[i] &= low >= i;
            low = low.min(par[i].iter().copied().max().unwrap_or(0));
        }

        let mut cuts: Vec<(usize, &Cut)> = (0..n).filter(|i| set[*i] && !alone[*i]).filter_map(|i| Some((i, judged[i].cut.as_ref()?))).collect();
        cuts.sort_by_key(|(i, c)| (judged[*i].rank, !c.transfer, *i));
        let (mut dead, mut tainted, mut done) = (vec![false; n], vec![false; n], vec![false; n]);
        for &(c, cut) in &cuts {
            // Un retrait annulé, ou décidé grâce à un droit annulé depuis, n'annule rien.
            if dead[c] || (tainted[c] && judged[c].rank > 0) {
                continue;
            }
            let me = &self.ops[c].author;
            let one = |i: usize| {
                let mut v = vec![false; n];
                v[i] = true;
                v
            };
            let (anc, desc) = (up(one(c)), down(one(c)));
            let apart = |i: usize| set[i] && i != c && !anc[i] && !desc[i];
            let mut killed = vec![false; n];

            // Deux cessions du serveur par la même personne : celle sur laquelle le plus de
            // membres se sont appuyés est la vraie.
            if cut.transfer {
                let rival = cuts.iter().find(|(r, k)| k.transfer && apart(*r) && !dead[*r] && self.ops[*r].author == *me && {
                    let theirs = down(one(*r));
                    let trust = |a: &[bool], b: &[bool]| {
                        let who: BTreeSet<&str> = (0..n).filter(|i| set[*i] && a[*i] && !b[*i]).map(|i| self.ops[i].author.as_str()).filter(|a| a != me && cut.members.contains(*a) && k.members.contains(*a)).collect();
                        who.len()
                    };
                    (trust(&theirs, &desc), &self.ops[c].id) > (trust(&desc, &theirs), &self.ops[*r].id)
                });
                if let Some(&(r, _)) = rival {
                    dead[c] = true;
                    let (mine, theirs) = (down(one(c)), down(one(r)));
                    (0..n).filter(|i| mine[*i] && !theirs[*i]).for_each(|i| tainted[i] = true);
                    continue;
                }
            }
            done[c] = true;

            // Ce que l'auteur du retrait a prouvé connaître par ailleurs n'est pas « simultané » :
            // antidater un retrait ne défait pas le passé des autres.
            let mut known = anc.clone();
            (0..n).filter(|i| apart(*i) && self.ops[*i].author == *me).for_each(|i| known[i] = true);
            let known = up(known);
            // Une action ordinaire sur laquelle un tiers s'est appuyé sans connaître le retrait
            // a vraiment eu lieu avant : elle reste.
            let mut seen = vec![false; n];
            for i in (0..n).rev().filter(|i| apart(*i)) {
                let a = &self.ops[i].author;
                if seen[i] || (cut.members.contains(a) && !cut.lost.contains_key(a)) {
                    par[i].iter().for_each(|p| seen[*p] = true);
                }
            }
            for x in (0..n).filter(|x| apart(*x)) {
                if dead[x] || done[x] {
                    continue;
                }
                let op = &self.ops[x];
                let Some((bits, fell)) = cut.lost.get(&op.author) else { continue };
                let own = op.author == *me;
                if !privileged(op) || (!own && (known[x] || judged[x].rank == 0)) {
                    continue;
                }
                let strong = grants(&op.kind);
                if (bits & judged[x].uses != 0 || (strong && *fell)) && (strong || !seen[x]) {
                    dead[x] = true;
                    killed[x] = true;
                }
            }
            if killed.iter().any(|k| *k) {
                let after = down(killed);
                (0..n).filter(|i| after[*i] && !desc[*i]).for_each(|i| tainted[i] = true);
            }
        }

        let ids = |v: &[bool]| self.ops.iter().zip(v).filter(|x| *x.1).map(|x| x.0.id.clone()).collect::<BTreeSet<_>>();
        let (dead, tainted) = (ids(&dead), ids(&tainted));
        let st = self.replay(self.ops.iter().zip(&set).filter(|x| *x.1).map(|x| x.0), &dead, &tainted);
        (st, dead, tainted)
    }

    fn replay<'a>(&self, ops: impl Iterator<Item = &'a ServerOp>, dead: &BTreeSet<ObjId>, tainted: &BTreeSet<ObjId>) -> ServerState {
        let mut st = ServerState { id: self.state.id.clone(), ..Default::default() };
        for op in ops {
            st.max_lamport = op.lamport;
            if dead.contains(&op.id) {
                st.rejected.insert(op.id.clone(), "annulée par un retrait de droits".into());
                continue;
            }
            // Le droit a été jugé une fois pour toutes ; seul l'effet peut encore être sans objet.
            let _ = apply(&mut st, op, self.judged.get(&op.id).map(Arc::as_ref), !tainted.contains(&op.id));
        }
        st
    }

    /// Relit l'histoire : `f` reçoit chaque opération et l'état juste avant elle. Celles qui ont été
    /// annulées, ou qui n'ont rien changé, sont laissées de côté.
    pub fn walk<T>(&self, mut f: impl FnMut(&ServerOp, &ServerState) -> Option<T>) -> Vec<T> {
        let mut st = ServerState { id: self.state.id.clone(), ..Default::default() };
        let mut out = Vec::new();
        for op in self.ops.iter().filter(|o| !self.dead.contains(&o.id)) {
            let v = f(op, &st);
            let done = apply(&mut st, op, self.judged.get(&op.id).map(Arc::as_ref), !self.tainted.contains(&op.id)).is_ok();
            st.max_lamport = op.lamport;
            out.extend(v.filter(|_| done));
        }
        out
    }

    /// État tel qu'il était à l'horloge `lamport` (pour juger un ancien message transmis par
    /// un tiers : son auteur avait-il le droit d'écrire à ce moment-là ?).
    pub fn state_at(&self, lamport: u64) -> ServerState {
        self.replay(self.ops.iter().take_while(|o| o.lamport <= lamport), &self.dead, &self.tainted)
    }
}

/// L'auteur avait-il le droit, dans l'état qu'il voyait ? Et à qui cela retire-t-il des droits ?
fn judge(st: &ServerState, op: &ServerOp) -> Result<Judged, OpError> {
    use ServerOpKind::*;
    let a = op.author.as_str();
    let mut after = st.clone();
    apply(&mut after, op, None, false)?;
    let mut j = Judged { rank: st.top_rank(a), uses: uses(&op.kind), delta: Delta::None, cut: None };
    match &op.kind {
        SetMemberRoles { user, roles } => {
            let old = &st.members[user].roles;
            let new: BTreeSet<ObjId> = roles.iter().cloned().collect();
            let add: BTreeSet<ObjId> = new.difference(old).cloned().collect();
            j.uses |= add.iter().filter_map(|r| st.role(r)).fold(0, |p, r| p | r.permissions);
            j.delta = Delta::Roles { remove: old.difference(&new).cloned().collect(), add };
        }
        UpdateRole { id, permissions: Some(p), .. } => {
            let old = if *id == st.id { st.everyone_permissions } else { st.role(id).map_or(0, |r| r.permissions) };
            let p = p & ALL_BITS;
            j.uses |= p & !old;
            j.delta = Delta::Perms { add: p & !old, remove: old & !p };
        }
        UpdateChannel { id, overwrites: Some(_), .. } => {
            let (old, new) = (&st.channels[id].overwrites, &after.channels[id].overwrites);
            let same = |w: &WireOverwrite, v: &[WireOverwrite]| v.iter().any(|o| o == w);
            let mut d: Vec<_> = new.iter().filter(|w| !same(w, old)).map(|w| (w.clone(), true)).collect();
            d.extend(old.iter().filter(|w| !new.iter().any(|o| o.is_role == w.is_role && o.target == w.target)).map(|w| (w.clone(), false)));
            j.uses |= d.iter().fold(0, |p, (w, _)| p | w.allow | w.deny);
            j.delta = Delta::Overwrites(d);
        }
        Timeout { user, .. } => {
            j.delta = Delta::Timeouts(st.timeouts.get(user).into_iter().flatten().filter(|t| t.open).map(|t| t.id.clone()).collect());
        }
        _ => {}
    }
    if let Timeout { user, until: Some(_) } = &op.kind {
        // Comme un retrait de droits : prétendre ne pas savoir qu'on est exclu ne sert à rien.
        let lost = BTreeMap::from([(user.clone(), (u64::MAX, false))]);
        j.cut = Some(Cut { transfer: false, lost, members: st.members.keys().cloned().collect() });
        return Ok(j);
    }
    let transfer = matches!(op.kind, TransferOwnership { .. }) || (op.kind == Leave && a == st.owner);
    let channel = match &op.kind {
        UpdateChannel { id, overwrites: Some(_), .. } => Some(id),
        Kick { .. } | Ban { .. } | SetMemberRoles { .. } | DeleteRole { .. } | ReorderRoles { .. } | UpdateRole { permissions: Some(_), .. } => None,
        _ if transfer => None,
        _ => return Ok(j),
    };
    let mut lost = BTreeMap::new();
    for u in st.members.keys() {
        // Personne ne retire de droits à quelqu'un d'aussi haut placé que soi.
        if u != a && above(st, a, u).is_err() {
            continue;
        }
        if !after.is_member(u) {
            lost.insert(u.clone(), (u64::MAX, true));
            continue;
        }
        let mut bits = st.base_permissions(u) & !after.base_permissions(u);
        if let Some(c) = channel {
            bits |= st.channel_permissions(u, c) & !after.channel_permissions(u, c);
        }
        let fell = after.top_rank(u) > st.top_rank(u);
        if bits != 0 || fell {
            lost.insert(u.clone(), (bits, fell));
        }
    }
    if !lost.is_empty() {
        j.cut = Some(Cut { transfer, lost, members: st.members.keys().cloned().collect() });
    }
    Ok(j)
}

/// Droits nécessaires à l'action.
fn uses(k: &ServerOpKind) -> u64 {
    use Permission as P;
    use ServerOpKind::*;
    match k {
        CreateServer { .. } | CreateGroup { .. } | Leave => 0,
        TransferOwnership { .. } | DeleteServer => u64::MAX,
        UpdateServer { allow_unofficial_clients: u, .. } => P::ManageServer.bit() | if u.is_some() { P::AllowUnofficialClients.bit() } else { 0 },
        CreateRole { .. } | UpdateRole { .. } | DeleteRole { .. } | ReorderRoles { .. } | SetMemberRoles { .. } => P::ManageRoles.bit(),
        CreateCategory { .. } | UpdateCategory { .. } | DeleteCategory { .. } | MoveCategory { .. } | CreateChannel { .. } | DeleteChannel { .. } | MoveChannel { .. } => P::ManageChannels.bit(),
        UpdateChannel { overwrites: o, .. } => P::ManageChannels.bit() | if o.is_some() { P::ManageRoles.bit() } else { 0 },
        AddMember { .. } => P::CreateInvite.bit(),
        SetNickname { .. } => P::ManageNicknames.bit(),
        Kick { .. } => P::KickMembers.bit(),
        Ban { .. } | Unban { .. } => P::BanMembers.bit(),
        Timeout { .. } => P::ModerateMembers.bit(),
        CreateEmoji { .. } | RenameEmoji { .. } | DeleteEmoji { .. } | CreateSound { .. } | DeleteSound { .. } => P::ManageExpressions.bit(),
    }
}

/// Action qui donne ou retire un droit, ou qui détruit : jamais épargnée par un retrait.
fn grants(k: &ServerOpKind) -> bool {
    use ServerOpKind::*;
    matches!(
        k,
        TransferOwnership { .. } | DeleteServer | Kick { .. } | Ban { .. } | Unban { .. } | Timeout { .. } | SetMemberRoles { .. } | DeleteRole { .. } | ReorderRoles { .. }
            | DeleteChannel { .. } | DeleteCategory { .. } | DeleteEmoji { .. } | DeleteSound { .. } | UpdateRole { permissions: Some(_), .. }
            | UpdateChannel { overwrites: Some(_), .. } | UpdateServer { allow_unofficial_clients: Some(_), .. }
    )
}

/// Action qui demande un droit (partir ou changer son propre surnom n'en demande pas).
fn privileged(op: &ServerOp) -> bool {
    match &op.kind {
        ServerOpKind::Leave => false,
        ServerOpKind::SetNickname { user, .. } => *user != op.author,
        _ => true,
    }
}

// ---------------------------------------------------------------- permissions

impl ServerState {
    fn apply_hook(&mut self, h: HookOp, op: &ServerOp) {
        let fits = |st: &Self, channel: &str, name: &str| extra::hook_name_ok(name) && st.channels.get(channel).is_some_and(|c| c.kind == ChannelKind::Text && !c.forum);
        match h {
            HookOp::Create { channel, name, avatar, everyone, carrier } => {
                let id = child('w', &op.id);
                let owner = match carrier {
                    None => op.author.clone(),
                    Some(b) if self.bots.contains_key(&b) => b,
                    Some(_) => return,
                };
                if !fits(self, &channel, &name) || self.live_hooks().count() >= MAX_HOOKS || self.hooks.len() >= HOOKS_KEPT {
                    return;
                }
                self.hooks.insert(id.clone(), HookState { id, channel, name: name.trim().into(), avatar: avatar.map(hex::encode), everyone, owner, created_at: op.at, removed: false });
            }
            HookOp::Update { id, channel, name, avatar, everyone } => {
                if !fits(self, &channel, &name) {
                    return;
                }
                if let Some(w) = self.hooks.get_mut(&id).filter(|w| !w.removed) {
                    (w.channel, w.name, w.avatar, w.everyone) = (channel, name.trim().into(), avatar.map(hex::encode), everyone);
                }
            }
            HookOp::Remove { id } => {
                if let Some(w) = self.hooks.get_mut(&id) {
                    w.removed = true;
                }
            }
        }
    }

    /// Un bot le reste : redevenir un membre ordinaire lui rendrait tout ce qu'on ne lui envoie pas.
    /// Déclaré juste avant d'entrer : personne ne le prend un instant pour un membre ordinaire.
    fn apply_bot(&mut self, b: BotOp, op: &ServerOp) {
        let BotOp::Put { user, read, voice, rules, own, all } = b;
        if !crate::ids::valid_uid(&user) || user == self.owner || self.bots.len() >= MAX_BOTS && !self.bots.contains_key(&user) {
            return;
        }
        let read = read.into_iter().filter(|c| self.channels.contains_key(c)).take(MAX_CHANNELS).collect();
        self.bots.entry(user.clone()).or_insert_with(|| BotState { owner: op.author.clone(), read: BTreeSet::new(), voice: false, rules: Vec::new(), own: false, all: false, added_at: op.at });
        if let Some(b) = self.bots.get_mut(&user) {
            let short = |l: &Vec<String>| l.len() <= 25 && l.iter().all(|i| i.len() <= 40);
            b.rules = rules.into_iter().filter(|r| r.command.chars().count() <= 32 && short(&r.roles) && short(&r.channels)).take(130).collect();
            (b.read, b.voice, b.own, b.all) = (read, voice, own, all);
        }
    }

    /// Rendez-vous : à qui gère le serveur ou ses salons. Tout le reste est ignoré.
    fn apply_event(&mut self, e: EventOp, op: &ServerOp) {
        let a = op.author.as_str();
        if !self.has(a, Permission::ManageServer) && !self.has(a, Permission::ManageChannels) {
            return;
        }
        let fits = |st: &Self, e: &Event| {
            let line = |s: &str, max: usize| s.chars().count() <= max && crate::ids::clean_text(&s.replace('\n', " "));
            !e.name.trim().is_empty() && line(&e.name, 100) && line(&e.text, 1000) && line(&e.place, 100) && e.start > 0 && e.end.is_none_or(|x| x > e.start) && e.channel.as_ref().is_none_or(|c| st.channels.contains_key(c))
        };
        match e {
            EventOp::Create(event) if fits(self, &event) => {
                self.events.retain(|_, x| x.event.end.unwrap_or(x.event.start + EVENT_LENGTH) > op.at - 7 * 86_400_000);
                if self.events.len() < MAX_EVENTS {
                    let id = child('v', &op.id);
                    self.events.insert(id.clone(), EventState { id, event, by: a.into() });
                }
            }
            EventOp::Update { id, event } if fits(self, &event) => {
                if let Some(x) = self.events.get_mut(&id) {
                    x.event = event;
                }
            }
            EventOp::Remove { id } => drop(self.events.remove(&id)),
            _ => {}
        }
    }

    pub fn is_bot(&self, user: &str) -> bool {
        self.bots.contains_key(user)
    }

    /// Cette personne peut-elle se servir ici de cette commande ? Qui gère le serveur le peut toujours.
    pub fn may_use(&self, bot: &str, command: &str, user: &str, channel: &str) -> bool {
        let Some(b) = self.bots.get(bot) else { return false };
        let roles = self.members.get(user).map(|m| &m.roles);
        self.has(user, Permission::ManageServer)
            || b.rules.iter().filter(|r| r.command.is_empty() || r.command == command).all(|r| {
                !r.off && (r.roles.is_empty() || roles.is_some_and(|m| r.roles.iter().any(|x| m.contains(x)))) && (r.channels.is_empty() || r.channels.iter().any(|c| c == channel))
            })
    }

    /// Ce bot lit-il ce salon en entier ?
    pub fn bot_reads(&self, user: &str, channel: &str) -> bool {
        self.bots.get(user).is_some_and(|b| b.all || b.read.contains(channel) || b.own && self.channels.get(channel).is_some_and(|c| c.created_by == user))
    }

    pub fn live_hooks(&self) -> impl Iterator<Item = &HookState> {
        self.hooks.values().filter(|w| !w.removed)
    }

    /// Le webhook dont se réclame un message, s'il existe et s'il est bien porté par cet auteur.
    pub fn hook_of(&self, id: &str, author: &str) -> Option<&HookState> {
        self.hooks.get(id).filter(|w| w.owner == author)
    }

    pub fn is_member(&self, user: &str) -> bool {
        self.members.contains_key(user)
    }

    fn role(&self, id: &str) -> Option<&RoleState> {
        self.roles.iter().find(|r| r.id == id)
    }

    /// Rang du rôle le plus haut (0 = le plus haut). @everyone seul = usize::MAX.
    pub fn top_rank(&self, user: &str) -> usize {
        if user == self.owner {
            return 0;
        }
        let Some(m) = self.members.get(user) else { return usize::MAX };
        self.roles
            .iter()
            .position(|r| m.roles.contains(&r.id))
            .map(|p| p + 1)
            .unwrap_or(usize::MAX)
    }

    pub fn role_rank(&self, role_id: &str) -> usize {
        self.roles.iter().position(|r| r.id == role_id).map(|p| p + 1).unwrap_or(usize::MAX)
    }

    /// Permissions au niveau du serveur (bits).
    pub fn base_permissions(&self, user: &str) -> u64 {
        if user == self.owner {
            return u64::MAX;
        }
        let Some(m) = self.members.get(user) else { return 0 };
        let mut p = self.everyone_permissions;
        for r in &m.roles {
            if let Some(role) = self.role(r) {
                p |= role.permissions;
            }
        }
        if p & Permission::Administrator.bit() != 0 {
            return u64::MAX;
        }
        p
    }

    /// Permissions dans un salon, avec les surcharges, dans l'ordre de Discord :
    /// @everyone, puis rôles (refus puis autorisations cumulés), puis membre.
    pub fn channel_permissions(&self, user: &str, channel_id: &str) -> u64 {
        let base = self.base_permissions(user);
        if base == u64::MAX {
            return base;
        }
        let Some(ch) = self.channels.get(channel_id) else { return 0 };
        let mut p = base;
        if let Some(o) = ch.overwrites.iter().find(|o| o.is_role && o.target == self.id) {
            p = (p & !o.deny) | o.allow;
        }
        if let Some(m) = self.members.get(user) {
            let (mut allow, mut deny) = (0u64, 0u64);
            for o in ch.overwrites.iter().filter(|o| o.is_role && m.roles.contains(&o.target)) {
                allow |= o.allow;
                deny |= o.deny;
            }
            p = (p & !deny) | allow;
        }
        if let Some(o) = ch.overwrites.iter().find(|o| !o.is_role && o.target == user) {
            p = (p & !o.deny) | o.allow;
        }
        if p & Permission::ViewChannel.bit() == 0 {
            return 0;
        }
        p
    }

    pub fn has(&self, user: &str, perm: Permission) -> bool {
        self.base_permissions(user) & perm.bit() != 0
    }

    pub fn has_in(&self, user: &str, channel: &str, perm: Permission) -> bool {
        self.channel_permissions(user, channel) & perm.bit() != 0
    }

    /// Fin de l'exclusion en cours. Jamais la personne propriétaire ni un administrateur.
    /// (La date de début vient de l'horloge d'un autre PC : elle peut être un peu en avance.)
    pub fn timeout_until(&self, user: &str, now: i64) -> Option<i64> {
        let all = self.timeouts.get(user)?;
        if self.has(user, Permission::Administrator) {
            return None;
        }
        all.iter().filter(|t| t.open && t.from.saturating_sub(DAY_MS) <= now && now < t.until).map(|t| t.until).max()
    }

    /// Ce message, d'après sa propre date, a-t-il été écrit pendant une exclusion de son auteur ?
    /// `srv` : horloge du serveur que l'auteur dit avoir vue.
    /// `trusted` : apporté par quelqu'un qui gère les messages. S'il dit que l'auteur ignorait l'exclusion, on
    /// le croit : sinon, antidater une exclusion effacerait tout ce qui a été écrit depuis.
    pub fn during_timeout(&self, user: &str, at: i64, srv: u64, trusted: bool) -> bool {
        self.timeouts.get(user).into_iter().flatten().any(|t| {
            let unaware = srv < t.lamport && (trusted || at < t.from.saturating_add(TIMEOUT_GRACE_MS));
            t.from <= at && at < t.until && !unaware
        })
    }

    /// Date à donner à ce que j'écris juste après une levée, si mon horloge retarde sur celle de la
    /// personne qui l'a décidée : sinon le message semblerait écrit pendant l'exclusion.
    pub fn after_timeout(&self, user: &str, now: i64) -> i64 {
        let ended = self.timeouts.get(user).into_iter().flatten().filter(|t| !t.open && t.from <= now && t.until > now && t.until - now < DAY_MS / 24);
        ended.map(|t| t.until).max().unwrap_or(now)
    }

    /// Images et sons dont ce serveur a besoin.
    pub fn blobs(&self) -> impl Iterator<Item = &String> {
        let profiles = self.members.values().filter_map(|m| m.profile.as_ref()).flat_map(|p| p.avatar.iter().chain(&p.banner));
        self.icon_blob.iter().chain(&self.banner_blob).chain(self.emojis.values().map(|e| &e.blob)).chain(self.sounds.values().map(|s| &s.blob)).chain(self.hooks.values().filter_map(|w| w.avatar.as_ref())).chain(profiles)
    }

    /// Membres qui peuvent lire un salon : ce sont eux qui reçoivent les clés de ce salon.
    pub fn readers(&self, channel_id: &str) -> Vec<UserId> {
        self.members
            .keys()
            .filter(|u| self.has_in(u, channel_id, Permission::ViewChannel))
            .cloned()
            .collect()
    }
}

fn need(st: &ServerState, user: &str, perm: Permission) -> Result<(), OpError> {
    if st.has(user, perm) { Ok(()) } else { Err(OpError::Missing(perm)) }
}

fn check_name(s: &str) -> Result<(), OpError> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > MAX_NAME {
        return Err(OpError::Invalid("nom"));
    }
    Ok(())
}

/// L'auteur peut-il agir sur `target` (rang strictement supérieur) ?
fn above(st: &ServerState, author: &str, target: &str) -> Result<(), OpError> {
    if target == st.owner {
        return Err(OpError::Hierarchy);
    }
    if author == st.owner || st.top_rank(author) < st.top_rank(target) {
        Ok(())
    } else {
        Err(OpError::Hierarchy)
    }
}

/// Un rôle est-il gérable par l'auteur (strictement en dessous de son rôle le plus haut) ?
fn role_below(st: &ServerState, author: &str, role_id: &str) -> Result<(), OpError> {
    if author == st.owner || st.top_rank(author) < st.role_rank(role_id) {
        Ok(())
    } else {
        Err(OpError::Hierarchy)
    }
}

// ---------------------------------------------------------------- application

/// `trust` : le droit a déjà été jugé, seul l'effet compte. `j` : ce que l'auteur changeait
/// exactement, pour additionner deux changements simultanés.
fn apply(st: &mut ServerState, op: &ServerOp, j: Option<&Judged>, trust: bool) -> Result<(), OpError> {
    let a = op.author.as_str();
    let delta = j.map(|j| &j.delta);
    let need = |st: &ServerState, user: &str, perm| if trust { Ok(()) } else { need(st, user, perm) };
    let role_below = |st: &ServerState, author: &str, id: &str| if trust { Ok(()) } else { role_below(st, author, id) };
    // La personne propriétaire reste intouchable même quand le droit est acquis.
    let above = |st: &ServerState, author: &str, target: &str| if trust && target != st.owner { Ok(()) } else { above(st, author, target) };
    use ServerOpKind::*;

    if let CreateServer { name } = &op.kind {
        if !st.owner.is_empty() {
            return Err(OpError::Invalid("serveur déjà créé"));
        }
        check_name(name)?;
        st.name = name.trim().into();
        st.owner = a.into();
        st.everyone_permissions = Permission::everyone_defaults();
        st.members.insert(a.into(), MemberState { user: a.into(), nickname: None, roles: BTreeSet::new(), joined_at: op.at, profile: None, commands: None, going: BTreeSet::new() });
        return Ok(());
    }
    if let CreateGroup { name, members } = &op.kind {
        if !st.owner.is_empty() {
            return Err(OpError::Invalid("groupe déjà créé"));
        }
        if name.chars().count() > MAX_NAME || members.len() > MAX_GROUP {
            return Err(OpError::Invalid("groupe"));
        }
        st.is_group = true;
        st.name = name.trim().into();
        st.owner = a.into();
        st.everyone_permissions = Permission::everyone_defaults()
            | perms_from_slice(&[Permission::ManageServer, Permission::ManageChannels, Permission::PinMessages]);
        for u in std::iter::once(a).chain(members.iter().map(String::as_str)) {
            st.members.insert(u.into(), MemberState { user: u.into(), nickname: None, roles: BTreeSet::new(), joined_at: op.at, profile: None, commands: None, going: BTreeSet::new() });
        }
        let id = st.id.clone();
        st.channels.insert(id.clone(), ChannelState {
            id, name: String::new(), topic: String::new(), kind: ChannelKind::Text, category_id: None, position: 0,
            private: false, ephemeral_seconds: None, slowmode_seconds: 0, user_limit: 0, overwrites: Vec::new(), forum: false, tags: Vec::new(), next_tag: 0, created_by: a.into(),
        });
        return Ok(());
    }
    if st.owner.is_empty() {
        return Err(OpError::Invalid("serveur pas encore créé"));
    }
    if st.deleted {
        return Err(OpError::Deleted);
    }
    // Les opérations d'un non-membre ne sont acceptées que pour… aucune. (AddMember est écrit par un membre.)
    if !trust && !st.is_member(a) {
        return Err(OpError::NotMember);
    }
    // Une personne exclue ne gère plus rien, et ne fait entrer personne (ce serait elle, sous un autre nom).
    if !trust && op.kind != Leave && st.timeout_until(a, op.at).is_some() {
        return Err(OpError::TimedOut);
    }

    if st.is_group
        && !matches!(&op.kind, UpdateServer { .. } | UpdateChannel { overwrites: None, .. } | AddMember { .. } | Leave | Kick { .. } | TransferOwnership { .. })
    {
        return Err(OpError::Invalid("sans objet dans un groupe"));
    }

    match &op.kind {
        CreateServer { .. } | CreateGroup { .. } => return Err(OpError::Invalid("déjà créé")),
        UpdateServer { name, description, icon_blob, banner_blob, allow_unofficial_clients } => {
            need(st, a, Permission::ManageServer)?;
            if let Some(n) = name {
                if !st.is_group {
                    check_name(n)?;
                }
                st.name = n.trim().into();
            }
            if let Some(d) = description {
                if d.chars().count() > MAX_TOPIC {
                    return Err(OpError::Invalid("description"));
                }
                st.description = d.clone();
            }
            if let Some(i) = icon_blob {
                st.icon_blob = i.clone();
            }
            if let Some(b) = banner_blob {
                st.banner_blob = b.clone();
            }
            if let Some(u) = allow_unofficial_clients {
                need(st, a, Permission::AllowUnofficialClients)?;
                st.allow_unofficial_clients = *u;
            }
            // Ce qui n'est pas valable est ignoré, jamais refusé : une version plus ancienne, qui ne lit pas
            // cette suite, doit juger l'opération de la même façon.
            if let Some(x) = extra::read::<ServerExtra>(&op.extra).filter(|_| !st.is_group) {
                if let Some(h) = x.hook {
                    st.apply_hook(h, op);
                }
                if let Some(b) = x.bot {
                    st.apply_bot(b, op);
                }
            }
        }
        TransferOwnership { to } => {
            if !trust && a != st.owner {
                return Err(OpError::Hierarchy);
            }
            if to == a {
                return Err(OpError::Invalid("déjà propriétaire"));
            }
            if !st.is_member(to) {
                if !trust {
                    return Err(OpError::NotMember);
                }
                // Expulsée « en même temps » par quelqu'un de moins haut placé : la cession gagne.
                st.bans.remove(to);
                st.members.insert(to.clone(), MemberState { user: to.clone(), nickname: None, roles: BTreeSet::new(), joined_at: op.at, profile: None, commands: None, going: BTreeSet::new() });
            }
            st.owner = to.clone();
        }
        DeleteServer => {
            if !trust && a != st.owner {
                return Err(OpError::Hierarchy);
            }
            st.deleted = true;
            st.membership_epoch += 1;
        }

        CreateRole { name } => {
            let id = &child('r', &op.id);
            need(st, a, Permission::ManageRoles)?;
            check_name(name)?;
            if st.roles.len() >= MAX_ROLES || st.role(id).is_some() || id == &st.id {
                return Err(OpError::Invalid("rôle"));
            }
            // Nouveau rôle placé tout en bas, comme Discord.
            st.roles.push(RoleState { id: id.clone(), name: name.trim().into(), color: None, hoist: false, mentionable: false, permissions: Permission::everyone_defaults(), color2: None });
        }
        UpdateRole { id, name, color, hoist, mentionable, permissions } => {
            need(st, a, Permission::ManageRoles)?;
            let is_everyone = id == &st.id;
            if !is_everyone {
                role_below(st, a, id)?;
            }
            let author_perms = st.base_permissions(a);
            let permissions = &permissions.map(|p| p & ALL_BITS);
            if let Some(p) = permissions {
                // On ne peut pas accorder une permission qu'on n'a pas.
                let p = match delta {
                    Some(Delta::Perms { add, .. }) => add,
                    _ => p,
                };
                if !trust && p & !author_perms != 0 {
                    return Err(OpError::Hierarchy);
                }
            }
            let merged = |old: u64, p: u64| match delta {
                Some(Delta::Perms { add, remove }) => (old | add) & !remove,
                _ => p,
            };
            if is_everyone {
                if let Some(p) = permissions {
                    st.everyone_permissions = merged(st.everyone_permissions, *p) & !Permission::Administrator.bit();
                }
                return Ok(());
            }
            if let Some(n) = name {
                check_name(n)?;
            }
            if let Some(Some(c)) = color {
                if !(c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())) {
                    return Err(OpError::Invalid("couleur"));
                }
            }
            let r = st.roles.iter_mut().find(|r| &r.id == id).ok_or(OpError::NotFound)?;
            if let Some(n) = name {
                r.name = n.trim().into();
            }
            if let Some(c) = color {
                r.color = c.clone();
            }
            // Dégradé. Une couleur changée sans lui (version plus ancienne) revient à l'uni.
            let second = extra::read::<RoleExtra>(&op.extra);
            if color.is_some() || second.is_some() {
                r.color2 = second.and_then(|x| x.color2).filter(|_| r.color.is_some());
            }
            if let Some(h) = hoist {
                r.hoist = *h;
            }
            if let Some(m) = mentionable {
                r.mentionable = *m;
            }
            if let Some(p) = permissions {
                r.permissions = merged(r.permissions, *p);
            }
        }
        DeleteRole { id } => {
            need(st, a, Permission::ManageRoles)?;
            role_below(st, a, id)?;
            let before = st.roles.len();
            st.roles.retain(|r| &r.id != id);
            if st.roles.len() == before {
                return Err(OpError::NotFound);
            }
            for m in st.members.values_mut() {
                m.roles.remove(id);
            }
            for c in st.channels.values_mut() {
                c.overwrites.retain(|o| !(o.is_role && &o.target == id));
            }
        }
        ReorderRoles { ids } => {
            need(st, a, Permission::ManageRoles)?;
            let current: BTreeSet<_> = st.roles.iter().map(|r| r.id.clone()).collect();
            let proposed: BTreeSet<_> = ids.iter().cloned().collect();
            if trust {
                // Des rôles ont pu apparaître ou disparaître : les autres gardent leur place.
                let mut order = ids.iter().filter(|i| current.contains(*i)).cloned().collect::<Vec<_>>().into_iter();
                let mut by_id: BTreeMap<_, _> = st.roles.iter().map(|r| (r.id.clone(), r.clone())).collect();
                for r in st.roles.iter_mut().filter(|r| proposed.contains(&r.id)) {
                    if let Some(next) = order.next().and_then(|i| by_id.remove(&i)) {
                        *r = next;
                    }
                }
                return Ok(());
            }
            if current != proposed || ids.len() != current.len() {
                return Err(OpError::Invalid("ordre des rôles"));
            }
            // Les rôles au-dessus (ou égaux) du rôle le plus haut de l'auteur ne bougent pas.
            if a != st.owner {
                let my = st.top_rank(a);
                for (i, r) in st.roles.iter().enumerate() {
                    if i + 1 <= my && ids.get(i) != Some(&r.id) {
                        return Err(OpError::Hierarchy);
                    }
                }
            }
            let mut by_id: BTreeMap<_, _> = st.roles.drain(..).map(|r| (r.id.clone(), r)).collect();
            st.roles = ids.iter().filter_map(|i| by_id.remove(i)).collect();
        }

        CreateCategory { name } => {
            let id = &child('k', &op.id);
            need(st, a, Permission::ManageChannels)?;
            check_name(name)?;
            if st.categories.contains_key(id) {
                return Err(OpError::Invalid("catégorie"));
            }
            let position = st.categories.len() as i32;
            st.categories.insert(id.clone(), CategoryState { id: id.clone(), name: name.trim().into(), position });
        }
        UpdateCategory { id, name } => {
            need(st, a, Permission::ManageChannels)?;
            check_name(name)?;
            st.categories.get_mut(id).ok_or(OpError::NotFound)?.name = name.trim().into();
        }
        MoveCategory { id, position } => {
            need(st, a, Permission::ManageChannels)?;
            st.categories.get_mut(id).ok_or(OpError::NotFound)?.position = *position;
        }
        DeleteCategory { id } => {
            need(st, a, Permission::ManageChannels)?;
            st.categories.remove(id).ok_or(OpError::NotFound)?;
            for c in st.channels.values_mut() {
                if c.category_id.as_ref() == Some(id) {
                    c.category_id = None;
                }
            }
        }

        CreateChannel { name, kind, category_id, private } => {
            let id = &child('c', &op.id);
            need(st, a, Permission::ManageChannels)?;
            check_name(name)?;
            if st.channels.len() >= MAX_CHANNELS || st.channels.contains_key(id) {
                return Err(OpError::Invalid("salon"));
            }
            if let Some(c) = category_id {
                if !st.categories.contains_key(c) {
                    return Err(OpError::NotFound);
                }
            }
            let position = st.channels.values().filter(|c| &c.category_id == category_id).count() as i32;
            let name = if *kind == ChannelKind::Text { normalize_text_channel(name) } else { name.trim().to_string() };
            let mut overwrites = Vec::new();
            if *private {
                // Salon privé : @everyone ne voit pas, le créateur voit.
                overwrites.push(WireOverwrite { target: st.id.clone(), is_role: true, allow: 0, deny: Permission::ViewChannel.bit() });
                overwrites.push(WireOverwrite { target: a.into(), is_role: false, allow: Permission::ViewChannel.bit(), deny: 0 });
            }
            let forum = extra::read::<ChannelExtra>(&op.extra).filter(|x| x.forum && *kind == ChannelKind::Text);
            let mut channel = ChannelState {
                    id: id.clone(),
                    name,
                    topic: String::new(),
                    kind: *kind,
                    category_id: category_id.clone(),
                    position,
                    private: *private,
                    ephemeral_seconds: None,
                    slowmode_seconds: 0,
                    user_limit: 0,
                    overwrites,
                    forum: forum.is_some(),
                    tags: Vec::new(),
                    next_tag: 0,
                    created_by: a.into(),
                };
            if let Some(x) = forum {
                channel.set_tags(x.tags);
            }
            st.channels.insert(id.clone(), channel);
        }
        UpdateChannel { id, name, topic, ephemeral_seconds, slowmode_seconds, user_limit, overwrites } => {
            if !st.channels.contains_key(id) {
                return Err(OpError::NotFound);
            }
            if !trust && !st.has_in(a, id, Permission::ManageChannels) {
                return Err(OpError::Missing(Permission::ManageChannels));
            }
            if !trust && overwrites.is_some() && !st.has(a, Permission::ManageRoles) {
                return Err(OpError::Missing(Permission::ManageRoles));
            }
            if let Some(n) = name {
                check_name(n)?;
            }
            if let Some(t) = topic {
                if t.chars().count() > MAX_TOPIC {
                    return Err(OpError::Invalid("sujet"));
                }
            }
            let mut merged = None;
            if let Some(new) = overwrites {
                if new.len() > MAX_OVERWRITES {
                    return Err(OpError::Invalid("trop d'exceptions"));
                }
                let now = &st.channels[id].overwrites;
                merged = Some(match delta {
                    Some(Delta::Overwrites(d)) => {
                        let mut v = now.clone();
                        for (w, set) in d {
                            v.retain(|o| !(o.is_role == w.is_role && o.target == w.target));
                            if *set {
                                v.push(w.clone());
                            }
                        }
                        v
                    }
                    _ => new.clone(),
                });
                let new = merged.as_ref().expect("rempli");
                // On ne touche qu'aux droits qu'on possède soi-même (comme pour un rôle).
                let mine = st.base_permissions(a);
                let old = &st.channels[id].overwrites;
                let bits = |v: &[WireOverwrite], w: &WireOverwrite| v.iter().find(|o| o.is_role == w.is_role && o.target == w.target).map_or((0, 0), |o| (o.allow, o.deny));
                for w in new.iter().chain(old) {
                    let ((a1, d1), (a2, d2)) = (bits(old, w), bits(new, w));
                    if !trust && ((a1 ^ a2) | (d1 ^ d2)) & !mine != 0 {
                        return Err(OpError::Hierarchy);
                    }
                }
            }
            let ch = st.channels.get_mut(id).ok_or(OpError::NotFound)?;
            if let Some(x) = extra::read::<ChannelExtra>(&op.extra).filter(|_| ch.forum) {
                ch.set_tags(x.tags);
            }
            if let Some(n) = name {
                ch.name = if ch.kind == ChannelKind::Text { normalize_text_channel(n) } else { n.trim().into() };
            }
            if let Some(t) = topic {
                ch.topic = t.clone();
            }
            if let Some(e) = ephemeral_seconds {
                ch.ephemeral_seconds = *e;
            }
            if let Some(s) = slowmode_seconds {
                ch.slowmode_seconds = (*s).min(21_600);
            }
            if let Some(u) = user_limit {
                ch.user_limit = (*u).min(99);
            }
            if let Some(o) = &merged {
                // Les bits inconnus sont retirés ; une même cible n'apparaît qu'une fois.
                let mut seen = BTreeSet::new();
                ch.overwrites = o
                    .iter()
                    .filter(|w| seen.insert((w.is_role, w.target.clone())))
                    .map(|w| WireOverwrite { allow: w.allow & ALL_BITS, deny: w.deny & ALL_BITS, ..w.clone() })
                    .collect();
                ch.private = o.iter().any(|w| w.is_role && w.target == st.id && w.deny & Permission::ViewChannel.bit() != 0);
                // Changer qui peut lire un salon change les destinataires de ses clés.
                st.membership_epoch += 1;
            }
        }
        DeleteChannel { id } => {
            // Gérer un salon suppose de le voir : sinon on pourrait détruire ou déplacer un
            // salon privé dont on est exclu.
            if !trust && !st.has_in(a, id, Permission::ManageChannels) {
                return Err(OpError::Missing(Permission::ManageChannels));
            }
            st.channels.remove(id).ok_or(OpError::NotFound)?;
            st.deleted_channels.insert(id.clone());
        }
        MoveChannel { id, category_id, position } => {
            if !trust && !st.has_in(a, id, Permission::ManageChannels) {
                return Err(OpError::Missing(Permission::ManageChannels));
            }
            if let Some(c) = category_id {
                if !st.categories.contains_key(c) {
                    return Err(OpError::NotFound);
                }
            }
            let ch = st.channels.get_mut(id).ok_or(OpError::NotFound)?;
            ch.category_id = category_id.clone();
            ch.position = *position;
        }

        AddMember { user, invite_code_hash } => {
            need(st, a, Permission::CreateInvite)?;
            if st.bans.contains_key(user) {
                return Err(OpError::Invalid("banni"));
            }
            if st.is_member(user) {
                return Err(OpError::Invalid("déjà membre"));
            }
            if st.members.len() >= if st.is_group { MAX_GROUP } else { MAX_MEMBERS } {
                return Err(OpError::Invalid("complet"));
            }
            // Le nombre d'utilisations est compté par l'appli de la personne qui invite.
            if !invite_code_hash.is_empty() && !st.used_invites.insert(format!("{invite_code_hash}:{user}")) {
                return Err(OpError::Invalid("invitation déjà utilisée"));
            }
            st.members.insert(user.clone(), MemberState { user: user.clone(), nickname: None, roles: BTreeSet::new(), joined_at: op.at, profile: None, commands: None, going: BTreeSet::new() });
        }
        Leave => {
            if a == st.owner {
                if !st.is_group {
                    return Err(OpError::Invalid("le propriétaire doit transférer le serveur"));
                }
                // Groupe : le plus ancien membre restant prend la suite.
                let next = st.members.values().filter(|m| m.user != a).min_by_key(|m| (m.joined_at, m.user.clone()));
                match next.map(|m| m.user.clone()) {
                    Some(n) => st.owner = n,
                    None => st.deleted = true,
                }
            }
            st.members.remove(a);
            st.former.insert(a.into());
            st.membership_epoch += 1;
        }
        SetMemberRoles { user, roles } => {
            need(st, a, Permission::ManageRoles)?;
            let current = st.members.get(user).ok_or(OpError::NotMember)?.roles.clone();
            let next: BTreeSet<_> = match delta {
                // Un rôle supprimé entre-temps ne bloque pas le reste de la décision.
                Some(Delta::Roles { add, remove }) => current.iter().chain(add).filter(|r| !remove.contains(*r) && st.role(r).is_some()).cloned().collect(),
                _ => roles.iter().cloned().collect(),
            };
            for changed in current.symmetric_difference(&next) {
                if st.role(changed).is_none() {
                    return Err(OpError::NotFound);
                }
                role_below(st, a, changed)?;
            }
            if user != a {
                above(st, a, user)?;
            }
            st.members.get_mut(user).ok_or(OpError::NotMember)?.roles = next;
            st.membership_epoch += 1; // les salons lisibles peuvent changer
        }
        SetNickname { user, nickname } => {
            if user == a {
                need(st, a, Permission::ChangeNickname)?;
            } else {
                need(st, a, Permission::ManageNicknames)?;
                above(st, a, user)?;
            }
            if let Some(n) = nickname {
                if n.chars().count() > 32 {
                    return Err(OpError::Invalid("pseudo"));
                }
            }
            let own = user == a;
            let m = st.members.get_mut(user).ok_or(OpError::NotMember)?;
            m.nickname = nickname.clone().filter(|n| !n.trim().is_empty());
            // Personne ne choisit le profil d'un autre : un modérateur ne change que le pseudo.
            if let Ok((p, rest)) = postcard::take_from_bytes::<ServerProfile>(&op.extra) {
                if own {
                    let more = extra::read::<MemberMore>(rest).unwrap_or_default();
                    m.profile = member_profile(p);
                    m.commands = more.commands.filter(|c| crate::rich::commands(c).is_some());
                    m.going = more.going.into_iter().filter(|e| crate::ids::valid(e, "v")).take(MAX_EVENTS).collect();
                    if let Some(e) = more.event {
                        st.apply_event(e, op);
                    }
                }
            }
        }
        Kick { user, .. } => {
            need(st, a, Permission::KickMembers)?;
            above(st, a, user)?;
            st.members.remove(user).ok_or(OpError::NotMember)?;
            st.former.insert(user.clone());
            st.membership_epoch += 1;
        }
        Ban { user, reason } => {
            need(st, a, Permission::BanMembers)?;
            if st.is_member(user) {
                above(st, a, user)?;
            } else if user == &st.owner {
                return Err(OpError::Hierarchy);
            }
            if st.members.remove(user).is_some() {
                st.former.insert(user.clone());
            }
            st.bans.insert(user.clone(), BanState { reason: reason.chars().take(512).collect(), at: op.at, by: a.into() });
            st.membership_epoch += 1;
        }
        Unban { user } => {
            need(st, a, Permission::BanMembers)?;
            st.bans.remove(user).ok_or(OpError::NotFound)?;
        }

        CreateEmoji { name, blob, animated } => {
            let id = &child('e', &op.id);
            need(st, a, Permission::ManageExpressions)?;
            if st.emojis.len() >= MAX_EMOJIS || st.emojis.contains_key(id) || !valid_emoji_name(name) {
                return Err(OpError::Invalid("emoji"));
            }
            // Au-delà de la limite, ou nom refusé : un emoji ordinaire. Refuser l'opération la ferait juger
            // autrement que par une version plus ancienne.
            let full = st.emojis.values().filter(|e| e.sticker.is_some()).count() >= MAX_SERVER_STICKERS;
            let sticker = extra::read::<EmojiExtra>(&op.extra).and_then(|x| x.sticker).map(|s| s.name).filter(|n| !full && crate::channel_log::sticker_name_ok(n));
            st.emojis.insert(id.clone(), EmojiState { id: id.clone(), name: name.clone(), blob: blob.clone(), animated: *animated, created_by: a.into(), sticker });
        }
        RenameEmoji { id, name } => {
            need(st, a, Permission::ManageExpressions)?;
            if !valid_emoji_name(name) {
                return Err(OpError::Invalid("emoji"));
            }
            st.emojis.get_mut(id).ok_or(OpError::NotFound)?.name = name.clone();
        }
        DeleteEmoji { id } => {
            need(st, a, Permission::ManageExpressions)?;
            st.emojis.remove(id).ok_or(OpError::NotFound)?;
        }
        CreateSound { name, blob, emoji, volume } => {
            let id = &child('n', &op.id);
            need(st, a, Permission::ManageExpressions)?;
            if st.sounds.len() >= MAX_SOUNDS {
                return Err(OpError::Invalid("la table de sons est pleine"));
            }
            if st.sounds.contains_key(id) || name.trim().is_empty() || *volume > 100 {
                return Err(OpError::Invalid("son"));
            }
            st.sounds.insert(id.clone(), SoundState { id: id.clone(), name: name.trim().into(), blob: blob.clone(), emoji: emoji.clone(), volume: *volume, created_by: a.into(), created_at: op.at });
        }
        DeleteSound { id } => {
            need(st, a, Permission::ManageExpressions)?;
            st.sounds.remove(id).ok_or(OpError::NotFound)?;
        }

        Timeout { user, until } => {
            need(st, a, Permission::ModerateMembers)?;
            if !trust && !st.is_member(user) {
                return Err(OpError::NotMember);
            }
            above(st, a, user)?;
            if !trust && st.has(user, Permission::Administrator) {
                return Err(OpError::Hierarchy);
            }
            if until.is_some_and(|u| u <= op.at || u.saturating_sub(op.at) > MAX_TIMEOUT_MS) {
                return Err(OpError::Invalid("durée"));
            }
            if !trust && until.is_none() && st.timeout_until(user, op.at).is_none() {
                return Err(OpError::NotFound);
            }
            let all = st.timeouts.entry(user.clone()).or_default();
            for t in all.iter_mut().filter(|t| t.open && !matches!(delta, Some(Delta::Timeouts(seen)) if !seen.contains(&t.id))) {
                t.open = false;
                t.until = t.until.min(op.at).max(t.from);
            }
            if let Some(u) = until {
                all.push(TimeoutState { id: op.id.clone(), lamport: op.lamport, from: op.at, until: *u, open: true });
                if all.len() > TIMEOUTS_KEPT {
                    all.remove(0);
                }
            }
        }
    }
    Ok(())
}

/// Comme Discord : minuscules, espaces → tirets.
pub fn normalize_text_channel(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| if c.is_whitespace() { '-' } else { c.to_lowercase().next().unwrap_or(c) })
        .collect();
    s.chars().take(MAX_NAME).collect()
}

fn valid_emoji_name(n: &str) -> bool {
    (2..=32).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use ServerOpKind as K;

    /// Écrit une opération comme le ferait l'appli de `author`, à partir de ce qu'elle connaît.
    fn op(log: &ServerLog, n: u8, author: &str, kind: K) -> ServerOp {
        let genesis = kind.is_genesis();
        ServerOp {
            id: format!("o{n}-{author}"),
            lamport: if genesis { 1 } else { log.next_lamport() },
            parents: log.heads(),
            salt: [n; 16],
            author: author.into(),
            at: n as i64,
            kind,
            extra: Vec::new(),
        }
    }

    fn put(log: &mut ServerLog, n: u8, author: &str, kind: K) -> Result<String, OpError> {
        let o = op(log, n, author, kind);
        log.check(&o)?;
        let id = o.id.clone();
        log.extend(vec![o]);
        Ok(id)
    }

    fn base() -> ServerLog {
        let mut log = ServerLog::new("S");
        put(&mut log, 1, "alice", K::CreateServer { name: "Potes".into() }).unwrap();
        put(&mut log, 2, "alice", K::AddMember { user: "bob".into(), invite_code_hash: "h1".into() }).unwrap();
        put(&mut log, 3, "alice", K::AddMember { user: "carol".into(), invite_code_hash: "h2".into() }).unwrap();
        log
    }

    fn role(log: &mut ServerLog, n: u8, perms: u64, who: &[&str]) -> String {
        let id = child('r', &put(log, n, "alice", K::CreateRole { name: "Modo".into() }).unwrap());
        put(log, n + 1, "alice", K::UpdateRole { id: id.clone(), name: None, color: None, hoist: None, mentionable: None, permissions: Some(perms) }).unwrap();
        for (i, w) in who.iter().enumerate() {
            put(log, n + 2 + i as u8, "alice", K::SetMemberRoles { user: (*w).into(), roles: vec![id.clone()] }).unwrap();
        }
        id
    }

    fn hook(log: &mut ServerLog, n: u8, author: &str, h: HookOp) -> Result<String, OpError> {
        let mut o = op(log, n, author, K::UpdateServer { name: None, description: None, icon_blob: None, banner_blob: None, allow_unofficial_clients: None });
        o.extra = extra::tail(&ServerExtra { hook: Some(h), ..Default::default() });
        log.check(&o)?;
        log.extend(vec![o.clone()]);
        Ok(child('w', &o.id))
    }

    #[test]
    fn webhooks_need_the_right_and_never_change_what_older_versions_compute() {
        let mut log = base();
        let text = child('c', &put(&mut log, 10, "alice", K::CreateChannel { name: "clips".into(), kind: ChannelKind::Text, category_id: None, private: false }).unwrap());
        let voice = child('c', &put(&mut log, 11, "alice", K::CreateChannel { name: "Vocal".into(), kind: ChannelKind::Voice, category_id: None, private: false }).unwrap());
        let new = |c: &str, n: &str| HookOp::Create { channel: c.into(), name: n.into(), avatar: Some([7; 32]), everyone: false, carrier: None };
        assert_eq!(hook(&mut log, 12, "bob", new(&text, "Pirate")), Err(OpError::Missing(Permission::ManageServer)));
        let id = hook(&mut log, 13, "alice", new(&text, "Rewind")).unwrap();
        // Hors bornes : l'opération passe (une version plus ancienne la juge pareil), sans rien créer.
        for (n, c, name) in [(14, voice.as_str(), "x"), (15, "cinconnu", "x"), (16, text.as_str(), "  "), (17, text.as_str(), "a\u{202e}b")] {
            let bad = hook(&mut log, n, "alice", new(c, name)).unwrap();
            assert!(!log.state().hooks.contains_key(&bad), "{name:?}");
        }
        let st = log.state();
        assert_eq!(st.live_hooks().map(|w| (w.name.as_str(), w.owner.as_str())).collect::<Vec<_>>(), [("Rewind", "alice")]);
        assert!(st.blobs().any(|b| *b == hex::encode([7; 32])), "la photo est gardée");
        assert!(st.hook_of(&id, "alice").is_some() && st.hook_of(&id, "bob").is_none(), "porté par une seule personne");

        // Un autre administrateur le modifie et le retire, sans en devenir le porteur.
        role(&mut log, 20, Permission::everyone_defaults() | Permission::ManageServer.bit(), &["bob"]);
        hook(&mut log, 30, "bob", HookOp::Update { id: id.clone(), channel: text.clone(), name: "Clips".into(), avatar: None, everyone: true }).unwrap();
        let w = &log.state().hooks[&id];
        assert_eq!((w.name.as_str(), w.owner.as_str(), w.everyone, w.avatar.is_none()), ("Clips", "alice", true, true));
        hook(&mut log, 31, "bob", HookOp::Remove { id: id.clone() }).unwrap();
        assert_eq!(log.state().live_hooks().count(), 0);
        assert!(log.state().hook_of(&id, "alice").is_some(), "les anciens messages gardent leur nom");
        hook(&mut log, 32, "alice", HookOp::Update { id: id.clone(), channel: text, name: "Retour".into(), avatar: None, everyone: false }).unwrap();
        assert!(log.state().hooks[&id].removed, "un webhook retiré ne revient pas");

        // Le même journal lu par une version qui ne connaît pas la suite : tout le reste est identique.
        let mut old = ServerLog::new("S");
        old.extend(log.ops().iter().cloned().map(|mut o| { o.extra.clear(); o }).collect());
        let (mut a, b) = (log.state().clone(), old.state().clone());
        a.hooks.clear();
        assert_eq!(a, b);
    }

    #[test]
    fn a_server_has_a_bounded_number_of_webhooks() {
        let mut log = base();
        let c = child('c', &put(&mut log, 10, "alice", K::CreateChannel { name: "clips".into(), kind: ChannelKind::Text, category_id: None, private: false }).unwrap());
        for n in 0..MAX_HOOKS as u8 + 5 {
            hook(&mut log, 20 + n, "alice", HookOp::Create { channel: c.clone(), name: "x".into(), avatar: None, everyone: false, carrier: None }).unwrap();
        }
        assert_eq!(log.state().live_hooks().count(), MAX_HOOKS);
    }

    #[test]
    fn owner_is_all_powerful_and_members_have_defaults() {
        let log = base();
        assert_eq!(log.state().base_permissions("alice"), u64::MAX);
        assert!(log.state().has("bob", Permission::SendMessages));
        assert!(!log.state().has("bob", Permission::KickMembers));
    }

    #[test]
    fn hierarchy_is_respected() {
        let mut log = base();
        assert_eq!(put(&mut log, 9, "bob", K::Kick { user: "carol".into(), reason: String::new() }), Err(OpError::Missing(Permission::KickMembers)));
        let id = role(&mut log, 10, Permission::everyone_defaults() | Permission::KickMembers.bit(), &["bob", "carol"]);
        assert_eq!(put(&mut log, 20, "bob", K::Kick { user: "carol".into(), reason: String::new() }), Err(OpError::Hierarchy));
        assert_eq!(put(&mut log, 21, "bob", K::Kick { user: "alice".into(), reason: String::new() }), Err(OpError::Hierarchy));
        assert!(put(&mut log, 22, "bob", K::UpdateRole { id, name: None, color: None, hoist: None, mentionable: None, permissions: Some(u64::MAX) }).is_err());
    }

    #[test]
    fn delivery_order_does_not_matter() {
        let mut log = base();
        put(&mut log, 4, "alice", K::CreateChannel { name: "Général Chat".into(), kind: ChannelKind::Text, category_id: None, private: false }).unwrap();
        put(&mut log, 5, "bob", K::Leave).unwrap();
        put(&mut log, 6, "alice", K::CreateRole { name: "R".into() }).unwrap();
        let mut other = ServerLog::new("S");
        let mut ops: Vec<_> = log.ops().to_vec();
        ops.reverse();
        // Une par une à l'envers : celles dont le parent manque attendent d'être redemandées.
        for _ in 0..ops.len() {
            for o in &ops {
                other.extend(vec![o.clone()]);
            }
        }
        assert_eq!(log.state(), other.state());
        assert_eq!(log.state().channels.values().next().unwrap().name, "général-chat");
        assert!(!log.state().is_member("bob"));
    }

    #[test]
    fn a_second_creation_is_impossible() {
        let mut log = base();
        let mut other = ServerLog::new("S");
        let forged = op(&other, 99, "mallory", K::CreateServer { name: "À moi".into() });
        other.extend(vec![forged.clone()]);
        assert!(log.extend(vec![forged]).is_empty());
        assert_eq!(log.state().owner, "alice");
    }

    /// Une admin expulsée présente une opération « d'avant » : elle est annulée partout, quel
    /// que soit l'ordre d'arrivée, et ce qu'elle avait vraiment fait avant reste valable.
    #[test]
    fn removal_wins_over_backdated_actions() {
        let mut log = base();
        let admin = role(&mut log, 10, Permission::Administrator.bit(), &["bob"]);
        put(&mut log, 20, "bob", K::CreateChannel { name: "vrai".into(), kind: ChannelKind::Text, category_id: None, private: false }).unwrap();
        let old = log.clone(); // ce que Bob connaissait
        put(&mut log, 21, "alice", K::Kick { user: "bob".into(), reason: String::new() }).unwrap();
        let backdated = vec![
            op(&old, 30, "bob", K::Kick { user: "carol".into(), reason: String::new() }),
            op(&old, 31, "bob", K::CreateRole { name: "Porte dérobée".into() }),
        ];
        let mut a = log.clone();
        a.extend(backdated.clone());
        let mut b = old.clone();
        b.extend(backdated);
        b.extend(log.ops().to_vec());
        assert_eq!(a.state(), b.state());
        assert!(a.state().is_member("carol") && !a.state().is_member("bob"));
        assert_eq!(a.state().roles.len(), 1);
        assert_eq!(a.state().channels.len(), 1);
        let _ = admin;
    }

    /// Deux modératrices de rangs différents s'expulsent en même temps : la plus haute gagne.
    #[test]
    fn the_higher_rank_wins_a_duel() {
        let mut log = base();
        let kick = Permission::everyone_defaults() | Permission::KickMembers.bit();
        role(&mut log, 10, kick, &["bob"]);
        role(&mut log, 20, kick, &["carol"]);
        let x = op(&log, 40, "bob", K::Kick { user: "carol".into(), reason: String::new() });
        let y = op(&log, 41, "carol", K::Kick { user: "bob".into(), reason: String::new() });
        let (mut p, mut q) = (log.clone(), log.clone());
        p.extend(vec![x.clone()]);
        p.extend(vec![y.clone()]);
        q.extend(vec![y]);
        q.extend(vec![x]);
        assert_eq!(p.state(), q.state());
        assert!(p.state().is_member("bob") && !p.state().is_member("carol"));
    }

    #[test]
    fn strangers_and_wrong_clocks_leave_no_trace() {
        let mut log = base();
        let n = log.ops().len();
        let mut late = op(&log, 50, "bob", K::SetNickname { user: "bob".into(), nickname: None });
        late.lamport = u64::MAX;
        assert!(log.extend(vec![op(&log, 51, "mallory", K::Leave), late]).is_empty());
        assert_eq!((log.ops().len(), log.next_lamport()), (n, 4));
    }

    #[test]
    fn private_channel_and_overwrites() {
        let mut log = base();
        let id = child('c', &put(&mut log, 4, "alice", K::CreateChannel { name: "secret".into(), kind: ChannelKind::Text, category_id: None, private: true }).unwrap());
        assert_eq!(log.state().readers(&id), vec!["alice".to_string()]);
        let view = Permission::ViewChannel.bit();
        let ow = vec![
            WireOverwrite { target: "S".into(), is_role: true, allow: 0, deny: view },
            WireOverwrite { target: "bob".into(), is_role: false, allow: view | Permission::ManageChannels.bit(), deny: 0 },
        ];
        let set = |o| K::UpdateChannel { id: id.clone(), name: None, topic: None, ephemeral_seconds: None, slowmode_seconds: None, user_limit: None, overwrites: Some(o) };
        put(&mut log, 5, "alice", set(ow.clone())).unwrap();
        assert!(log.state().has_in("bob", &id, Permission::ViewChannel));
        assert!(!log.state().has_in("carol", &id, Permission::ViewChannel));
        // Un salon qu'on ne voit pas ne se supprime pas, même avec le droit général.
        role(&mut log, 10, Permission::everyone_defaults() | Permission::ManageChannels.bit() | Permission::ManageRoles.bit(), &["carol", "bob"]);
        assert!(put(&mut log, 30, "carol", K::DeleteChannel { id: id.clone() }).is_err());
        // Et on n'accorde pas un droit qu'on n'a pas.
        let mut more = ow;
        more.push(WireOverwrite { target: "carol".into(), is_role: false, allow: u64::MAX, deny: 0 });
        assert_eq!(put(&mut log, 31, "bob", set(more)), Err(OpError::Hierarchy));
    }

    #[test]
    fn bans_block_rejoin() {
        let mut log = base();
        put(&mut log, 4, "alice", K::Ban { user: "bob".into(), reason: "spam".into() }).unwrap();
        assert!(put(&mut log, 5, "carol", K::AddMember { user: "bob".into(), invite_code_hash: "z".into() }).is_err());
    }
}
