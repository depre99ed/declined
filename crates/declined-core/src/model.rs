//! Vue exposée à l'interface. Miroir exact de app/ui/src/lib/api/types.ts (serde camelCase).
//! Ces structures sont calculées à partir de l'état local ; elles ne voyagent jamais sur le réseau.

use serde::{Deserialize, Serialize};

pub type Id = String;
pub type Millis = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppPhase {
    NoVault,
    Locked,
    Unlocked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub phase: AppPhase,
    pub version: String,
    pub official: bool,
    /// Clé USB du coffre : « none » s'il n'en demande pas, sinon « missing » ou « present ».
    pub usb_key: String,
    /// Mot de passe demandé à l'ouverture de l'appli (sinon, elle s'ouvre seule dans ce compte Windows).
    pub asks_password: bool,
    /// Trop d'erreurs de mot de passe : prochain essai permis à cette heure.
    pub retry_at: Option<Millis>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Online,
    Idle,
    Dnd,
    Invisible,
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EmojiRef {
    pub unicode: Option<String>,
    pub custom_id: Option<Id>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomStatus {
    pub text: String,
    pub emoji: Option<EmojiRef>,
    pub expires_at: Option<Millis>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobRef {
    pub id: Id,
    pub url: String,
    pub mime: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub height: Option<u32>,
}

/// Décorations portées, avec les images importées déjà reçues.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStyle {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub avatar_frame: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub profile_effect: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub nameplate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub banner: Option<String>,
    pub custom: std::collections::BTreeMap<Id, BlobRef>,
    /// Pseudo composé à la main : il remplace `name_style`.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name_look: Option<NameLookView>,
    /// Couleurs principale et d'accent de la carte de profil.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub theme: Option<[String; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NameLookView {
    pub font: u8,
    pub effect: u8,
    pub colors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomDecoration {
    pub id: Id,
    pub kind: String,
    pub name: String,
    pub image: BlobRef,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Me {
    pub user_id: Id,
    pub username: String,
    pub tag: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub avatar: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub banner: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub banner_color: Option<String>,
    pub bio: String,
    pub pronouns: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub custom_status: Option<CustomStatus>,
    pub fingerprint: String,
    pub style: ProfileStyle,
    pub created_at: Millis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relationship {
    Friend,
    PendingIn,
    PendingOut,
    Blocked,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub user_id: Id,
    pub username: String,
    pub tag: String,
    pub homonym: bool,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub avatar: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub banner: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub banner_color: Option<String>,
    pub bio: String,
    pub pronouns: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub custom_status: Option<CustomStatus>,
    pub relationship: Relationship,
    pub note: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub since: Option<Millis>,
    pub official: bool,
    pub recording_detected: bool,
    pub key_changed: bool,
    /// Mots de vérification comparés avec cette personne, et sa clé n'a pas changé depuis.
    #[serde(default)]
    pub verified: bool,
    /// Mode fantôme actif chez cette personne.
    pub ghost: bool,
    pub style: ProfileStyle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSticker {
    pub id: Id,
    pub server_id: Id,
    pub name: String,
    pub image: BlobRef,
    pub animated: bool,
    pub created_by: Id,
}

/// Le message est un autocollant : sa pièce jointe s'affiche seule, sans cadre.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StickerTag {
    pub name: String,
}

/// Un de mes autocollants.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MyStickerView {
    pub id: String,
    pub name: String,
    pub url: String,
    pub animated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEmoji {
    pub id: Id,
    pub server_id: Id,
    pub name: String,
    pub image: BlobRef,
    pub animated: bool,
    pub created_by: Id,
}

/// Son de la table d'un serveur. `audio` : absent tant que le fichier n'est pas arrivé.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSound {
    pub id: Id,
    pub server_id: Id,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub audio: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub emoji: Option<String>,
    pub volume: u8,
    pub created_by: Id,
    pub created_at: Millis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DmKind {
    Dm,
    GroupDm,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DmChannel {
    pub id: Id,
    pub kind: DmKind,
    pub member_ids: Vec<Id>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub icon: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub owner_id: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub last_message_at: Option<Millis>,
    pub unread: bool,
    pub mention_count: u32,
    pub ephemeral_seconds: Option<u64>,
    pub is_request: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub last_read_message_id: Option<Id>,
    pub hidden: bool,
    /// J'y parle sous une identité séparée : son nom.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub as_identity: Option<String>,
}

/// Permissions façon Discord. L'ordre est stable : il sert de numéro de bit dans le format réseau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Permission {
    Administrator,
    ViewChannel,
    ManageChannels,
    ManageRoles,
    ManageExpressions,
    ManageServer,
    CreateInvite,
    ChangeNickname,
    ManageNicknames,
    KickMembers,
    BanMembers,
    SendMessages,
    SendInThreads,
    CreateThreads,
    AttachFiles,
    AddReactions,
    UseExternalEmojis,
    MentionEveryone,
    ManageMessages,
    PinMessages,
    ManageThreads,
    ReadHistory,
    Connect,
    Speak,
    Video,
    MuteMembers,
    DeafenMembers,
    MoveMembers,
    PrioritySpeaker,
    AllowUnofficialClients,
    ModerateMembers,
    ViewAuditLog,
}

impl Permission {
    pub const ALL: [Permission; 32] = [
        Permission::Administrator,
        Permission::ViewChannel,
        Permission::ManageChannels,
        Permission::ManageRoles,
        Permission::ManageExpressions,
        Permission::ManageServer,
        Permission::CreateInvite,
        Permission::ChangeNickname,
        Permission::ManageNicknames,
        Permission::KickMembers,
        Permission::BanMembers,
        Permission::SendMessages,
        Permission::SendInThreads,
        Permission::CreateThreads,
        Permission::AttachFiles,
        Permission::AddReactions,
        Permission::UseExternalEmojis,
        Permission::MentionEveryone,
        Permission::ManageMessages,
        Permission::PinMessages,
        Permission::ManageThreads,
        Permission::ReadHistory,
        Permission::Connect,
        Permission::Speak,
        Permission::Video,
        Permission::MuteMembers,
        Permission::DeafenMembers,
        Permission::MoveMembers,
        Permission::PrioritySpeaker,
        Permission::AllowUnofficialClients,
        Permission::ModerateMembers,
        Permission::ViewAuditLog,
    ];

    pub fn bit(self) -> u64 {
        1u64 << (self as u64)
    }

    /// Ce qu'on lit quand ce droit manque.
    pub fn refusal(self) -> &'static str {
        use Permission::*;
        match self {
            ViewChannel => "Tu n'as pas accès à ce salon.",
            SendMessages | SendInThreads => "Tu n'as pas la permission d'écrire dans ce salon.",
            CreateThreads => "Tu n'as pas la permission de créer un fil dans ce salon.",
            AttachFiles => "Tu n'as pas la permission d'envoyer des fichiers dans ce salon.",
            AddReactions => "Tu n'as pas la permission de réagir dans ce salon.",
            PinMessages => "Tu n'as pas la permission d'épingler dans ce salon.",
            ManageMessages => "Tu n'as pas la permission de gérer les messages des autres dans ce salon.",
            ManageThreads => "Tu n'as pas la permission de gérer les fils des autres.",
            ManageChannels => "Tu n'as pas la permission de gérer les salons.",
            ManageRoles => "Tu n'as pas la permission de gérer les rôles.",
            ManageServer => "Tu n'as pas la permission de modifier ce serveur.",
            ManageExpressions => "Tu n'as pas la permission de gérer les émojis et les sons.",
            CreateInvite => "Tu n'as pas la permission d'inviter sur ce serveur.",
            ChangeNickname | ManageNicknames => "Tu n'as pas la permission de changer ce pseudo.",
            KickMembers => "Tu n'as pas la permission d'expulser des membres.",
            BanMembers => "Tu n'as pas la permission de bannir des membres.",
            ModerateMembers => "Tu n'as pas la permission d'exclure des membres.",
            Connect => "Tu n'as pas la permission de rejoindre ce salon vocal.",
            Video => "La vidéo n'est pas autorisée dans ce salon.",
            _ => "Tu n'as pas la permission de faire cela.",
        }
    }

    /// Permissions accordées à @everyone à la création d'un serveur (comme Discord).
    pub fn everyone_defaults() -> u64 {
        use Permission::*;
        [
            ViewChannel, CreateInvite, ChangeNickname, SendMessages, SendInThreads, CreateThreads,
            AttachFiles, AddReactions, UseExternalEmojis, ReadHistory, Connect, Speak, Video,
        ]
        .iter()
        .fold(0, |acc, p| acc | p.bit())
    }
}

pub fn perms_to_vec(bits: u64) -> Vec<Permission> {
    Permission::ALL.iter().copied().filter(|p| bits & p.bit() != 0).collect()
}

pub fn perms_from_slice(perms: &[Permission]) -> u64 {
    perms.iter().fold(0, |acc, p| acc | p.bit())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Role {
    pub id: Id,
    pub name: String,
    pub color: Option<String>,
    /// Seconde couleur d'un dégradé.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub color2: Option<String>,
    pub hoist: bool,
    pub mentionable: bool,
    pub position: i32,
    pub permissions: Vec<Permission>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverwriteTarget {
    Role,
    Member,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionOverwrite {
    pub target_id: Id,
    pub target_kind: OverwriteTarget,
    pub allow: Vec<Permission>,
    pub deny: Vec<Permission>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: Id,
    pub server_id: Id,
    pub name: String,
    pub position: i32,
    pub collapsed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Text,
    Voice,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForumTagView {
    pub id: u8,
    pub name: String,
}

/// Un sujet, tel que la vue d'un forum le montre.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForumPost {
    pub thread_id: Id,
    /// Vide : le premier message a été supprimé, ou le fil n'en avait pas.
    pub root_message_id: Id,
    pub title: String,
    pub author_id: Id,
    pub excerpt: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub thumbnail: Option<Attachment>,
    pub replies: u32,
    pub created_at: Millis,
    pub last_activity_at: Millis,
    pub unread: bool,
    pub pinned: bool,
    pub archived: bool,
    pub tags: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: Id,
    pub server_id: Id,
    pub category_id: Option<Id>,
    pub kind: ChannelKind,
    pub name: String,
    pub topic: String,
    pub position: i32,
    pub private: bool,
    pub overwrites: Vec<PermissionOverwrite>,
    pub ephemeral_seconds: Option<u64>,
    pub slowmode_seconds: u32,
    pub user_limit: u32,
    pub unread: bool,
    pub mention_count: u32,
    pub muted: bool,
    /// Muet jusqu'à cette heure ; absent : jusqu'à ce que je le réactive.
    pub muted_until: Option<Millis>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub last_read_message_id: Option<Id>,
    /// Mes droits dans ce salon, exceptions comprises.
    pub my_permissions: Vec<Permission>,
    /// Salon texte dont chaque sujet est un fil.
    pub forum: bool,
    pub forum_tags: Vec<ForumTagView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub server_id: Id,
    pub user_id: Id,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub nickname: Option<String>,
    pub role_ids: Vec<Id>,
    pub joined_at: Millis,
    /// Profil propre à ce serveur.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub avatar: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub banner: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub theme: Option<[String; 2]>,
    /// Fin de l'exclusion temporaire en cours.
    pub timeout_until: Option<Millis>,
}

/// Ligne du journal des actions d'un serveur.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: Id,
    pub at: Millis,
    pub user_id: Id,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub target_id: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub target_name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditPage {
    pub entries: Vec<AuditEntry>,
    pub has_more: bool,
}

/// Dossier de la colonne des serveurs : sur ce PC seulement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerFolder {
    pub id: Id,
    pub name: String,
    pub color: Option<String>,
    pub server_ids: Vec<Id>,
    pub open: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: Id,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub icon: Option<BlobRef>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub banner: Option<BlobRef>,
    pub description: String,
    pub owner_id: Id,
    pub roles: Vec<Role>,
    pub categories: Vec<Category>,
    pub channels: Vec<Channel>,
    pub members: Vec<Member>,
    pub emojis: Vec<CustomEmoji>,
    pub stickers: Vec<ServerSticker>,
    pub sounds: Vec<ServerSound>,
    /// Vide pour qui ne gère pas le serveur.
    pub webhooks: Vec<Webhook>,
    pub bots: Vec<BotView>,
    pub events: Vec<EventView>,
    pub allow_unofficial_clients: bool,
    pub hidden: bool,
    /// J'y suis sous une identité à part.
    pub separate_identity: bool,
    pub muted: bool,
    pub muted_until: Option<Millis>,
    pub unread: bool,
    pub mention_count: u32,
    pub position: i32,
    pub my_permissions: Vec<Permission>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    pub id: Id,
    pub parent_channel_id: Id,
    pub root_message_id: Id,
    pub name: String,
    pub owner_id: Id,
    pub archived: bool,
    pub message_count: u32,
    pub member_ids: Vec<Id>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub last_message_at: Option<Millis>,
    pub created_at: Millis,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ban {
    pub server_id: Id,
    pub user_id: Id,
    pub reason: String,
    pub banned_at: Millis,
    pub banned_by: Id,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteKind {
    Friend,
    Server,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invite {
    pub code: String,
    pub kind: InviteKind,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub server_id: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub channel_id: Option<Id>,
    pub max_uses: u32,
    pub uses: u32,
    pub expires_at: Option<Millis>,
    pub revoked: bool,
    pub created_at: Millis,
    pub created_by: Id,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InviterPreview {
    pub user_id: Id,
    pub username: String,
    pub tag: String,
    pub homonym: bool,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub avatar: Option<BlobRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPreview {
    pub id: Id,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub icon: Option<BlobRef>,
    pub member_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitePreview {
    pub kind: InviteKind,
    pub inviter: InviterPreview,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub server: Option<ServerPreview>,
    pub verification_words: Vec<String>,
    pub expires_at: Option<Millis>,
    pub already_used: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    Sending,
    Sent,
    Delivered,
    Read,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    Default,
    Call,
    System,
    ThreadCreated,
    Pin,
}

/// Place prise par les fichiers d'une conversation. `channel_id` vide : ce qu'on ne nomme pas (conversations cachées…).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUse {
    pub channel_id: Id,
    pub files: u32,
    pub bytes: u64,
    /// Reçus d'autres personnes : effaçables d'ici, et redemandables tant que quelqu'un les a.
    pub free_files: u32,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferState {
    Available,
    Downloading,
    Uploading,
    WaitingPeer,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: Id,
    pub name: String,
    pub size: u64,
    pub mime: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub duration_ms: Option<u64>,
    pub state: TransferState,
    pub progress: f32,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub preview: Option<BlobRef>,
    /// Téléchargement annulé par la personne : il ne reprendra que si elle le demande.
    #[serde(default)]
    pub paused: bool,
    /// Trop lourd pour venir tout seul : attend qu'on le demande.
    #[serde(default)]
    pub held: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub voice: Option<VoiceInfo>,
}

/// Message vocal : durée et volume au fil du temps (0 à 255).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub duration_ms: u64,
    pub peaks: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollOption {
    pub text: String,
    pub votes: u32,
    pub voter_ids: Vec<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Poll {
    pub question: String,
    pub options: Vec<PollOption>,
    pub multi: bool,
    pub ends_at: Option<Millis>,
    pub closed: bool,
    /// Mes réponses (numéros).
    pub mine: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    pub emoji: EmojiRef,
    pub count: u32,
    pub me: bool,
    pub user_ids: Vec<Id>,
    /// Parmi elles, les super réactions.
    #[serde(default)]
    pub super_ids: Vec<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyRef {
    pub message_id: Id,
    pub author_id: Id,
    pub excerpt: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallInfo {
    pub duration_ms: Option<u64>,
    pub participant_ids: Vec<Id>,
    pub missed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: Id,
    pub channel_id: Id,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub thread_id: Option<Id>,
    pub author_id: Id,
    pub kind: MessageKind,
    pub content: String,
    pub created_at: Millis,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub edited_at: Option<Millis>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub reply_to: Option<ReplyRef>,
    pub attachments: Vec<Attachment>,
    pub reactions: Vec<Reaction>,
    pub pinned: bool,
    pub mentions_me: bool,
    pub mention_everyone: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub call_info: Option<CallInfo>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub expires_at: Option<Millis>,
    pub delivery: DeliveryState,
    pub read_by: Vec<Id>,
    /// Lecture unique : « sealed » (contenu vide) ou « opened ».
    pub once: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub poll: Option<Poll>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub sticker: Option<StickerTag>,
    /// Carte d'une capsule temporelle.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub capsule: Option<CapsuleView>,
    /// Contenu d'une capsule : identifiant de sa carte.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub opens: Option<Id>,
    /// Posté par un webhook, porté par l'auteur du message.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub webhook: Option<WebhookTag>,
    /// Encarts et composants d'un bot ou d'un webhook (`rich::Rich`), déjà contrôlés.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub rich: Option<serde_json::Value>,
    /// Envoyé sans avertir personne.
    #[serde(default)]
    pub silent: bool,
}

/// Qui peut se servir d'une commande, et où (`declined_proto::extra::BotRule`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotRuleView {
    pub command: String,
    #[serde(default)]
    pub off: bool,
    #[serde(default)]
    pub role_ids: Vec<Id>,
    #[serde(default)]
    pub channel_ids: Vec<Id>,
}

/// Une chose que j'ai envoyée à un bot, notée chez moi seulement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotTrace {
    pub at: Millis,
    /// « command », « component », « form », « message »…
    pub kind: String,
    pub text: String,
    pub channel_id: Id,
}

/// Rendez-vous d'un serveur.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventView {
    pub id: Id,
    pub name: String,
    pub text: String,
    pub channel_id: Option<Id>,
    pub place: String,
    pub starts_at: Millis,
    pub ends_at: Option<Millis>,
    pub by_user_id: Id,
    pub going_ids: Vec<Id>,
}

/// Bot d'un serveur.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotView {
    pub user_id: Id,
    /// Personne qui l'a ajouté.
    pub owner_id: Id,
    /// Salons qu'il lit en entier.
    pub read_channel_ids: Vec<Id>,
    /// Tous ceux qu'il lit vraiment, toutes règles comprises.
    pub reading_ids: Vec<Id>,
    /// Sait qui est en vocal et peut y jouer du son, sans rien entendre.
    pub voice: bool,
    /// Lit aussi les salons qu'il crée ; lit tout ce qu'il voit, même les salons à venir.
    pub read_own: bool,
    pub read_all: bool,
    pub rules: Vec<BotRuleView>,
    pub added_at: Millis,
    pub commands: Vec<crate::rich::Command>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookTag {
    pub id: Id,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub avatar: Option<BlobRef>,
}

/// Un webhook, tel que le voient les personnes qui gèrent le serveur.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Webhook {
    pub id: Id,
    pub channel_id: Id,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub avatar: Option<BlobRef>,
    pub everyone: bool,
    pub owner_id: Id,
    pub created_at: Millis,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsuleView {
    pub opens_at: Millis,
    pub opened: bool,
    /// Pour son auteur seulement, tant qu'elle attend : ce qu'elle contient.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub files: Vec<CapsuleFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsuleFile {
    pub name: String,
    pub size: u64,
}

/// Une photo ou une vidéo de l'album d'une conversation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub message_id: Id,
    pub author_id: Id,
    pub created_at: Millis,
    pub attachment: Attachment,
    /// Miniature (jamais le fichier entier), s'il y en a une.
    pub thumb: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaPage {
    pub items: Vec<MediaItem>,
    /// Repère à redonner pour la suite ; `None` : c'est tout.
    pub next_before: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagePage {
    pub messages: Vec<Message>,
    pub has_more_before: bool,
    pub has_more_after: bool,
}

/// Fichier choisi, pas encore envoyé.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub size: u64,
    pub mime: String,
    /// Image réduite, en adresse `data:`.
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceState {
    pub user_id: Id,
    pub channel_id: Id,
    pub self_mute: bool,
    pub self_deaf: bool,
    pub server_mute: bool,
    pub server_deaf: bool,
    pub video: bool,
    pub streaming: bool,
    pub speaking: bool,
    pub joined_at: Millis,
    pub direct_unavailable: bool,
    /// Cette personne me chuchote (mon appel seulement).
    #[serde(default)]
    pub whispering_to_me: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallSession {
    pub channel_id: Id,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub server_id: Option<Id>,
    pub participants: Vec<VoiceState>,
    pub started_at: Millis,
    pub ping: Option<u32>,
    pub quality: String,
    /// Appel que j'ai lancé : personnes qui n'ont encore ni répondu ni refusé.
    pub ringing: Vec<Id>,
    /// Personnes qui ont refusé cet appel.
    pub declined: Vec<Id>,
    /// Quelqu'un d'autre est venu, même s'il est reparti.
    pub answered: bool,
    /// À qui je chuchote (vide : tout le monde m'entend).
    #[serde(default)]
    pub whisper: Vec<Id>,
    #[serde(default)]
    pub mic: MicShare,
    /// Le film en cours dans l'appel.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub film: Option<FilmView>,
    /// Passage demandé à ma box pour cet appel : off, asking, open, shared ou refused.
    #[serde(default)]
    pub passage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilmView {
    pub message_id: Id,
    pub attachment_id: Id,
    /// Qui a donné le dernier ordre.
    pub by: Id,
    pub playing: bool,
    /// Position au moment où cet état est envoyé à l'interface.
    pub position_ms: u64,
    pub order: u32,
    /// Je le regarde (faux : je l'ai quitté).
    pub joined: bool,
    pub viewers: Vec<FilmViewer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilmViewer {
    pub user_id: Id,
    pub percent: u8,
}

/// « Ma voix dans son micro », pour l'appel en cours.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MicShare {
    /// Demandent ma voix et attendent ma réponse.
    pub asks: Vec<Id>,
    /// Ont mon accord.
    pub lent: Vec<Id>,
    /// Font passer ma voix en ce moment.
    pub used: Vec<Id>,
    /// Les voix que j'ai demandées.
    pub borrow: Vec<MicRequest>,
    /// Les voix que je fais passer : l'interface ne mélange que celles-là.
    pub passing: Vec<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicRequest {
    pub user_id: Id,
    /// « waiting », « yes » ou « no ».
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayConfig {
    pub url: String,
    pub label: String,
    pub is_mine: bool,
    /// Ma petite boîte sur le relais de la communauté.
    pub community: bool,
    pub online: Option<bool>,
    pub mailbox: Option<MailboxUsage>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailboxUsage {
    pub used_bytes: u64,
    pub quota_bytes: u64,
    pub waiting: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchScope {
    pub server_id: Option<Id>,
    pub channel_id: Option<Id>,
    pub dm_id: Option<Id>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    #[serde(default)]
    pub scope: SearchScope,
    pub from_user_id: Option<Id>,
    pub has_attachment: Option<bool>,
    pub pinned_only: Option<bool>,
    /// Suite d'une recherche : seulement les messages écrits à cette date ou avant.
    pub before: Option<Millis>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoiseSuppression {
    Off,
    Standard,
    Strong,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub font_scale: f32,
    pub compact_mode: bool,
    pub send_typing: bool,
    pub send_read_receipts: bool,
    pub share_presence: bool,
    pub default_ephemeral_seconds: Option<u64>,
    pub lease_days: u32,
    pub auto_lock_minutes: u32,
    pub panic_hotkey: String,
    pub allow_message_requests: String,
    pub tor_enabled: bool,
    pub auto_update: bool,
    pub relays: Vec<RelayConfig>,
    pub auto_download_max_mb: u32,
    /// Vidéo d'un ami, hors données mobiles.
    pub auto_video_max_mb: u32,
    pub input_device_id: Option<String>,
    pub output_device_id: Option<String>,
    pub video_device_id: Option<String>,
    pub input_volume: f32,
    pub output_volume: f32,
    pub noise_suppression: NoiseSuppression,
    pub echo_cancellation: bool,
    pub push_to_talk: bool,
    pub push_to_talk_key: String,
    pub desktop_notifications: bool,
    pub notification_sounds: bool,
    pub show_message_preview_in_notifications: bool,
    // Confidentialité poussée (docs/FANTOME.md)
    pub ghost_mode: bool,
    pub decoy_enabled: bool,
    pub decoy_level: u8,
    pub delay_messages: bool,
    pub disguise_files: bool,
    pub constant_call_rate: bool,
    pub relay_calls: bool,
    pub voice_change: String,
    pub hide_tor: bool,
    pub my_messages_expire: Option<u64>,
    pub lock_with_windows: bool,
    pub discreet_notifications: bool,
    /// Téléphone : vibrer au toucher, pour les appels et les messages.
    pub vibrations: bool,
    pub clipboard_guard: bool,
    pub remote_control_alert: bool,
    pub wipe_after_errors: bool,
    /// Volumes par personne en appel (interface seulement) : ici plutôt que dans un fichier en clair.
    pub call_volumes: serde_json::Value,
    /// Son à l'ouverture et au verrouillage.
    pub launch_sound: bool,
    /// Fermer la fenêtre laisse l'appli en fond.
    pub close_to_tray: bool,
    pub autostart: bool,
    /// Offrir une boîte aux lettres sur mon relais à mes amis et aux membres de mes serveurs.
    pub share_relay: bool,
    /// Une boîte sur le relais de la communauté, tant que je n'en ai pas une à moi ou prêtée. Passe par Tor.
    pub community_relay: bool,
    /// Demander à ma box de laisser entrer les appels directs, le temps de chaque appel.
    pub open_port: bool,
    /// Volume de la table de sons (0 : coupée).
    pub soundboard_volume: f32,
    /// Emojis utilisés récemment : ici, donc chiffrés, plutôt que dans le stockage du moteur d'affichage.
    pub recent_emojis: Vec<String>,
    /// Montrer un aperçu de mon partage (une image par minute) à ceux de l'appel qui ne le regardent pas.
    pub screen_previews: bool,
    /// Micro et casque coupés au dernier usage : un redémarrage ne rouvre jamais un micro.
    pub mic_muted: bool,
    pub deafened: bool,
    /// Premier lancement terminé (fichier de secours, questionnaire).
    pub setup_done: bool,
    // Menu « Avancé ». 0 : l'appli décide.
    pub voice_bitrate: u32,
    pub voice_copies: u8,
    pub voice_delay_min: u32,
    pub auto_gain: bool,
    pub video_codec: String,
    pub video_hardware: bool,
    pub camera_height: u32,
    pub camera_fps: u32,
    pub udp_port: u16,
    pub mailbox_seconds: u32,
    pub parallel_downloads: u8,
    /// Pendant un appel qui souffre, les fichiers ralentissent.
    pub voice_first: bool,
    /// Un logiciel de ce PC peut poster par une adresse locale (webhooks).
    pub webhooks_local: bool,
    pub webhook_port: u16,
    pub offline_file_max_mb: u32,
    pub rest_in_background: bool,
    pub animations: bool,
    /// Un de mes sons, joué quand j'entre dans un salon vocal (`None` : aucun).
    pub entrance_sound: Option<String>,
    /// Entendre les sons d'entrée des autres.
    pub hear_entry_sounds: bool,
    /// « Micro partagé » : la sortie (câble audio virtuel) vers laquelle mon micro part en appel.
    pub mic_share_device_id: Option<String>,
    /// Voir les pseudos des autres sans leur style.
    pub hide_name_styles: bool,
    /// Couleurs de l'appli choisies ici (`null` : le noir d'origine). Lu par l'interface seulement.
    pub color_theme: serde_json::Value,
    /// Affichage en jeu : un petit cadre par-dessus les autres fenêtres pendant un appel.
    pub overlay_enabled: bool,
    /// top-left, top-right, bottom-left ou bottom-right.
    pub overlay_corner: String,
    /// small, medium ou large.
    pub overlay_size: String,
    pub overlay_speaking_only: bool,
    /// De 0.2 à 1.
    pub overlay_opacity: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "black".into(),
            font_scale: 1.0,
            compact_mode: false,
            send_typing: true,
            send_read_receipts: true,
            share_presence: true,
            default_ephemeral_seconds: None,
            lease_days: 30,
            auto_lock_minutes: 10,
            panic_hotkey: "Ctrl+Alt+Shift+X".into(),
            allow_message_requests: "friends_of_friends".into(),
            tor_enabled: false,
            auto_update: true,
            relays: Vec::new(),
            auto_download_max_mb: 25,
            auto_video_max_mb: 200,
            input_device_id: None,
            output_device_id: None,
            video_device_id: None,
            input_volume: 1.0,
            output_volume: 1.0,
            noise_suppression: NoiseSuppression::Strong,
            echo_cancellation: true,
            push_to_talk: false,
            push_to_talk_key: String::new(),
            desktop_notifications: true,
            notification_sounds: true,
            show_message_preview_in_notifications: false,
            ghost_mode: false,
            decoy_enabled: true,
            decoy_level: 3,
            delay_messages: false,
            disguise_files: true,
            constant_call_rate: true,
            relay_calls: false,
            voice_change: "off".into(),
            hide_tor: true,
            my_messages_expire: None,
            lock_with_windows: !cfg!(target_os = "android"), // un téléphone verrouillé doit encore recevoir
            discreet_notifications: false,
            vibrations: true,
            clipboard_guard: true,
            remote_control_alert: true,
            wipe_after_errors: false,
            call_volumes: serde_json::json!({}),
            launch_sound: true,
            close_to_tray: true,
            autostart: cfg!(target_os = "android"),
            share_relay: true,
            community_relay: false,
            open_port: false,
            soundboard_volume: 0.7,
            recent_emojis: Vec::new(),
            screen_previews: false,
            mic_muted: false,
            deafened: false,
            setup_done: true,
            voice_bitrate: 0,
            voice_copies: 0,
            voice_delay_min: 0,
            auto_gain: true,
            video_codec: "auto".into(),
            video_hardware: true,
            camera_height: 720,
            camera_fps: 30,
            udp_port: 0,
            mailbox_seconds: 0,
            parallel_downloads: 4,
            voice_first: true,
            webhooks_local: false,
            webhook_port: 47_321,
            offline_file_max_mb: 1024,
            rest_in_background: true,
            animations: true,
            entrance_sound: None,
            hear_entry_sounds: true,
            mic_share_device_id: None,
            hide_name_styles: false,
            color_theme: serde_json::Value::Null,
            overlay_enabled: true,
            overlay_corner: "top-left".into(),
            overlay_size: "medium".into(),
            overlay_speaking_only: false,
            overlay_opacity: 0.9,
        }
    }
}

/// Un son perso joué dans l'appel : où le lire, et comment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeardSound {
    pub url: String,
    pub emoji: Option<String>,
    pub volume: u8,
    /// Son d'entrée.
    pub entry: bool,
}

/// Un de mes sons, tel que l'interface le liste.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MySoundView {
    pub id: String,
    pub name: String,
    pub emoji: Option<String>,
    pub volume: u8,
    pub url: String,
}

/// Son de l'appli remplacé par un fichier de la personne (Ogg Opus, en base64).
#[derive(Debug, Clone, Serialize)]
pub struct CueSound {
    pub cue: String,
    pub name: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityStatus {
    pub capture_protection: bool,
    pub recording_software: Vec<String>,
    pub official: bool,
    pub fingerprint: String,
    pub vault_params: String,
    pub last_backup_at: Option<Millis>,
    /// Logiciels de contrôle à distance ouverts en ce moment.
    pub remote_control: Vec<String>,
}

/// Un de mes appareils.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub id: Id,
    /// Vide : jamais nommé.
    pub name: String,
    pub main: bool,
    /// Celui-ci.
    pub this: bool,
    pub online: bool,
    pub last_seen: Option<Millis>,
    /// Ajouté, mais il ne s'est pas encore présenté.
    pub pending: bool,
    /// Cet appareil ne fait plus partie du compte : plus rien ne part d'ici ni n'arrive.
    pub detached: bool,
}

/// QR code à montrer, et le même contenu en texte.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkCodeView {
    pub code: String,
    /// Côté du carré, en modules, et ses modules noirs ligne par ligne (« 1 » ou « 0 »).
    pub size: u32,
    pub modules: String,
    pub expires_at: Millis,
}

/// Ajout d'un appareil en cours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkState {
    /// « waiting » (personne n'a lu le code), « confirm » (mots à comparer), « sending », « done » ou « failed ».
    pub phase: String,
    /// Nom de l'autre appareil.
    pub name: String,
    pub words: Vec<String>,
    /// De 0 à 1 pendant l'envoi.
    pub progress: f32,
    pub error: Option<String>,
}

/// Événements poussés vers l'interface (canal Tauri "core-event").
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type")]
pub enum CoreEvent {
    #[serde(rename = "app.phase")]
    AppPhase { phase: AppPhase },
    #[serde(rename = "me.updated")]
    MeUpdated { me: Me },
    #[serde(rename = "user.updated")]
    UserUpdated { user: User },
    #[serde(rename = "dm.updated")]
    DmUpdated { dm: DmChannel },
    #[serde(rename = "dm.removed", rename_all = "camelCase")]
    DmRemoved { dm_id: Id },
    #[serde(rename = "server.updated")]
    ServerUpdated { server: Server },
    #[serde(rename = "server.removed", rename_all = "camelCase")]
    ServerRemoved { server_id: Id },
    #[serde(rename = "thread.updated")]
    ThreadUpdated { thread: Thread },
    #[serde(rename = "thread.removed", rename_all = "camelCase")]
    ThreadRemoved { thread_id: Id, parent_channel_id: Id },
    #[serde(rename = "message.created")]
    MessageCreated { message: Message },
    #[serde(rename = "message.updated")]
    MessageUpdated { message: Message },
    #[serde(rename = "message.deleted", rename_all = "camelCase")]
    MessageDeleted { channel_id: Id, message_id: Id },
    #[serde(rename = "typing", rename_all = "camelCase")]
    Typing { channel_id: Id, user_id: Id, until: Millis },
    #[serde(rename = "voice.updated", rename_all = "camelCase")]
    VoiceUpdated { channel_id: Id, states: Vec<VoiceState> },
    #[serde(rename = "call.updated")]
    CallUpdated { call: Option<CallSession> },
    #[serde(rename = "call.incoming", rename_all = "camelCase")]
    CallIncoming { dm_id: Id, from_user_id: Id },
    /// La personne à qui je chuchotais est partie : mon micro est coupé.
    #[serde(rename = "voice.whisperStopped", rename_all = "camelCase")]
    WhisperStopped { user_id: Id },
    /// Quelqu'un (ou moi) joue un son dans mon appel.
    #[serde(rename = "voice.sound", rename_all = "camelCase")]
    SoundPlayed { channel_id: Id, user_id: Id, sound_id: Id, #[serde(skip_serializing_if = "Option::is_none")] sound: Option<HeardSound> },
    #[serde(rename = "transfer.progress", rename_all = "camelCase")]
    TransferProgress { attachment_id: Id, progress: f32, state: TransferState },
    /// Conversations cachées montrées ou refermées : tout relire.
    #[serde(rename = "hidden.changed")]
    HiddenChanged,
    #[serde(rename = "security.updated")]
    SecurityUpdated { status: SecurityStatus },
    #[serde(rename = "toast")]
    Toast { level: String, text: String },
    #[serde(rename = "connection")]
    Connection { state: &'static str },
    /// Mes appareils : ajouté, retiré, connecté… L'interface relit la liste.
    #[serde(rename = "devices.changed")]
    DevicesChanged,
    /// Où en est l'ajout d'un appareil, ici ou sur celui qui l'ajoute.
    #[serde(rename = "device.link")]
    DeviceLink { link: Option<LinkState> },
    /// Des réglages communs ont été changés sur un autre de mes appareils.
    #[serde(rename = "settings.changed")]
    SettingsChanged,
    /// Un bot répond à une de mes demandes. `answer` est déjà contrôlé (`engine::bots::check_answer`).
    #[serde(rename = "bot.answer", rename_all = "camelCase")]
    BotAnswer { interaction_id: String, channel_id: Id, bot_id: Id, answer: serde_json::Value },
    /// Pour le programme d'un bot seulement : une demande vérifiée.
    #[serde(rename = "bot.interaction")]
    BotInteraction { interaction: serde_json::Value },
    /// La modération me déplace vers cet autre salon vocal : l'interface y entre.
    #[serde(rename = "voice.moved", rename_all = "camelCase")]
    VoiceMoved { channel_id: Id, to_channel_id: Id, by_user_id: Id },
    /// Pour le programme d'un bot seulement : le son qu'il joue est fini, ou arrêté.
    #[serde(rename = "bot.audioEnd", rename_all = "camelCase")]
    BotAudioEnd { id: Id, channel_id: Id, finished: bool },
    /// Pour la coque seulement : notification Windows.
    #[serde(rename = "notify", rename_all = "camelCase")]
    Notify { title: String, body: String, channel_id: Id },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_bits_are_unique_and_serialize_like_ts() {
        let all = Permission::ALL.iter().fold(0u64, |a, p| {
            assert_eq!(a & p.bit(), 0);
            a | p.bit()
        });
        assert_eq!(perms_to_vec(all).len(), 32);
        assert_eq!(serde_json::to_string(&Permission::ManageRoles).unwrap(), "\"MANAGE_ROLES\"");
        assert_eq!(serde_json::to_string(&AppPhase::NoVault).unwrap(), "\"no_vault\"");
    }

    #[test]
    fn events_are_tagged_like_ts() {
        let e = CoreEvent::MessageDeleted { channel_id: "c".into(), message_id: "m".into() };
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"type":"message.deleted","channelId":"c","messageId":"m"}"#
        );
    }
}
