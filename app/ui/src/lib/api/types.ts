// Contrat entre l'interface (Svelte) et le cœur (Rust, declined-core via Tauri).
// Les mêmes structures existent côté Rust (serde, camelCase). Toute modification
// ici doit être répercutée dans crates/declined-core/src/model.rs.

export type Id = string; // identifiant opaque (base32)
export type Millis = number; // horodatage Unix en millisecondes

// ---------- Cycle de vie ----------
export type AppPhase = "no_vault" | "locked" | "unlocked";
export interface AppState {
  phase: AppPhase;
  version: string;
  official: boolean; // cette copie est une version officielle signée
  /** Clé USB demandée en plus du mot de passe : aucune, absente, ou branchée. */
  usbKey: "none" | "missing" | "present";
  /** Mot de passe demandé au lancement. */
  asksPassword: boolean;
  /** Après plusieurs mots de passe faux : pas de nouvel essai avant cet instant. */
  retryAt: Millis | null;
}

// ---------- Présence ----------
export type Status = "online" | "idle" | "dnd" | "invisible" | "offline";
export interface CustomStatus {
  text: string;
  emoji?: EmojiRef;
  expiresAt?: Millis;
}

// ---------- Images et fichiers locaux ----------
/** Référence vers un fichier déchiffré à la volée par le cœur (protocole asset local). */
export interface BlobRef {
  id: Id;
  url: string; // URL locale servie par l'appli (jamais Internet)
  mime: string;
  width?: number;
  height?: number;
}

// ---------- Décorations de profil (« Boutique », tout est gratuit) ----------
export type DecorationKind = "avatar_frame" | "profile_effect" | "nameplate" | "name_style" | "banner";
/**
 * Décorations portées. Chaque valeur est :
 *  - "builtin:<id>" : décoration livrée avec l'appli (dessinée par l'interface, seul l'id voyage) ;
 *  - "custom:<id>"  : image importée par la personne ; son contenu est dans `custom[id]`.
 */
export interface ProfileStyle {
  avatarFrame?: string;
  profileEffect?: string;
  nameplate?: string;
  nameStyle?: string; // builtin uniquement (police / dégradé / contour du pseudo)
  banner?: string;
  custom: Record<Id, BlobRef>;
  /** Pseudo composé à la main : il remplace `nameStyle`. */
  nameLook?: NameLook;
  /** Couleurs principale et d'accent de la carte de profil. */
  theme?: [string, string];
}
export interface NameLook {
  font: number; // voir decor/looks.ts
  effect: number; // 0 uni, 1 dégradé, 2 néon, 3 toon, 4 pop, 5 gomme, 6 prisme
  colors: string[]; // « #rrggbb » ; autant que l'effet en demande
}
/** Changement de décorations : `null` retire. */
export type StylePatch = { [K in "avatarFrame" | "profileEffect" | "nameplate" | "nameStyle" | "banner"]?: string | null } & { nameLook?: NameLook | null; theme?: [string, string] | null };
/** Décoration importée par moi (reste sur mon PC tant qu'elle n'est pas portée). */
export interface CustomDecoration {
  id: Id;
  kind: DecorationKind;
  name: string;
  image: BlobRef;
}

export interface Diagnostics {
  deviceId: string;
  fingerprint: string;
  sockets: string[];
  localAddresses: string[];
  homeRelays: string[];
  hidden: boolean;
  tor: boolean;
  state: ConnectionState;
  uptimeSeconds: number;
  databaseBytes: number;
  filesBytes: number;
  people: { userId: Id; online: boolean; path: "direct" | "relay" | "tor" | "other" | null; address: string | null; rttMs: number | null; waiting: number; deposited: number; mailbox: boolean }[];
}
export interface JournalLine {
  at: Millis;
  level: "ERROR" | "WARN" | "INFO" | "DEBUG" | "TRACE";
  from: string;
  text: string;
}

export type CueName =
  | "message" | "mention" | "friend" | "ring_in" | "ring_out" | "join" | "leave" | "hangup" | "mute" | "unmute"
  | "deafen" | "undeafen" | "stream_start" | "stream_stop" | "launch" | "lock" | "unlock";
export interface CueSound {
  cue: CueName;
  name: string;
  data: string; // Ogg Opus en base64
}

// ---------- Moi et les autres ----------
export interface Me {
  userId: Id;
  /** Nom de compte : 2 à 32 caractères parmi a-z 0-9 . _ (le cœur le normalise et refuse le reste). */
  username: string;
  /** Code de 8 caractères dérivé de la clé : `username#tag` désigne une seule personne. Non modifiable. */
  tag: string;
  displayName: string;
  avatar?: BlobRef;
  banner?: BlobRef;
  bannerColor?: string;
  bio: string;
  pronouns: string;
  status: Status;
  customStatus?: CustomStatus;
  fingerprint: string; // empreinte courte de mon identité
  style: ProfileStyle;
  createdAt: Millis;
}

export type Relationship = "friend" | "pending_in" | "pending_out" | "blocked" | "none";

export interface User {
  userId: Id;
  username: string;
  tag: string; // voir Me.tag
  /** Une autre personne que je connais (ou moi) porte le même nom : risque de confusion ou d'usurpation. */
  homonym: boolean;
  displayName: string;
  avatar?: BlobRef;
  banner?: BlobRef;
  bannerColor?: string;
  bio: string;
  pronouns: string;
  status: Status; // "offline" si inconnu ou invisible
  customStatus?: CustomStatus;
  relationship: Relationship;
  note: string; // note privée, visible par moi seul
  since?: Millis; // ami depuis
  /** Faux si l'appli de cette personne n'est pas une version officielle signée. */
  official: boolean;
  /** Vrai si un logiciel d'enregistrement a été détecté chez cette personne. */
  recordingDetected: boolean;
  /** Clé d'identité changée de façon inattendue : conversation bloquée tant que non revérifiée. */
  keyChanged: boolean;
  /** Mots de vérification comparés avec cette personne. Faux pour un membre d'un serveur jamais vérifié. */
  verified: boolean;
  /** Cette personne a activé le mode fantôme. */
  ghost: boolean;
  style: ProfileStyle;
}

// ---------- Emojis ----------
export interface EmojiRef {
  unicode?: string; // ex. "❤️"
  customId?: Id; // emoji personnalisé d'un serveur
  name: string; // ex. "heart" ou "pepe_happy"
}
export interface CustomEmoji {
  id: Id;
  serverId: Id;
  name: string;
  image: BlobRef;
  animated: boolean;
  createdBy: Id;
}

/** Autocollant d'un serveur. Une version plus ancienne le voit comme un emoji. */
export interface ServerSticker {
  id: Id;
  serverId: Id;
  name: string;
  image: BlobRef;
  animated: boolean;
  createdBy: Id;
}

/** Un de mes autocollants : il reste chez moi tant que je ne l'envoie pas. */
export interface MySticker {
  id: Id; // empreinte de l'image
  name: string;
  url: string;
  animated: boolean;
}

/** Son de la table d'un serveur. */
export interface ServerSound {
  id: Id;
  serverId: Id;
  name: string;
  audio?: BlobRef; // absent tant que le fichier n'est pas arrivé
  emoji?: string; // emoji Unicode
  volume: number; // 0..100, choisi par la personne qui l'a ajouté
  createdBy: Id;
  createdAt: Millis;
}

// ---------- Conversations privées ----------
export type DmKind = "dm" | "group_dm";
export interface DmChannel {
  id: Id;
  kind: DmKind;
  memberIds: Id[]; // sans moi pour un MP, tous pour un groupe
  name?: string; // groupes seulement
  icon?: BlobRef;
  ownerId?: Id;
  lastMessageAt?: Millis;
  unread: boolean;
  mentionCount: number;
  ephemeralSeconds: number | null;
  /** Demande de message (personne qui n'est pas mon amie). */
  isRequest: boolean;
  lastReadMessageId?: Id; // dernier message lu (séparateur « Nouveau »)
  hidden: boolean; // conversation cachée (reçue seulement quand elles sont ouvertes)
  asIdentity?: string; // j'y parle sous une identité séparée : son nom
}

// ---------- Serveurs ----------
export const PERMISSIONS = [
  "ADMINISTRATOR",
  "VIEW_CHANNEL",
  "MANAGE_CHANNELS",
  "MANAGE_ROLES",
  "MANAGE_EXPRESSIONS",
  "MANAGE_SERVER",
  "CREATE_INVITE",
  "CHANGE_NICKNAME",
  "MANAGE_NICKNAMES",
  "KICK_MEMBERS",
  "BAN_MEMBERS",
  "SEND_MESSAGES",
  "SEND_IN_THREADS",
  "CREATE_THREADS",
  "ATTACH_FILES",
  "ADD_REACTIONS",
  "USE_EXTERNAL_EMOJIS",
  "MENTION_EVERYONE",
  "MANAGE_MESSAGES",
  "PIN_MESSAGES",
  "MANAGE_THREADS",
  "READ_HISTORY",
  "CONNECT",
  "SPEAK",
  "VIDEO",
  "MUTE_MEMBERS",
  "DEAFEN_MEMBERS",
  "MOVE_MEMBERS",
  "PRIORITY_SPEAKER",
  "ALLOW_UNOFFICIAL_CLIENTS",
  "MODERATE_MEMBERS",
  "VIEW_AUDIT_LOG",
] as const;
export type Permission = (typeof PERMISSIONS)[number];

export interface Role {
  id: Id; // le rôle @everyone a l'id du serveur
  name: string;
  color: string | null; // "#rrggbb" ou null
  /** Seconde couleur d'un dégradé. */
  color2?: string;
  hoist: boolean; // afficher séparément dans la liste des membres
  mentionable: boolean;
  position: number; // plus grand = plus haut
  permissions: Permission[];
}

export interface PermissionOverwrite {
  targetId: Id; // rôle ou membre
  targetKind: "role" | "member";
  allow: Permission[];
  deny: Permission[];
}

export interface Category {
  id: Id;
  serverId: Id;
  name: string;
  position: number;
  collapsed: boolean; // préférence locale
}

export type ChannelKind = "text" | "voice";
export interface Channel {
  id: Id;
  serverId: Id;
  categoryId: Id | null;
  kind: ChannelKind;
  name: string;
  topic: string;
  position: number;
  private: boolean;
  overwrites: PermissionOverwrite[];
  ephemeralSeconds: number | null; // messages éphémères (null = désactivé)
  slowmodeSeconds: number;
  userLimit: number; // vocal : 0 = illimité
  unread: boolean;
  mentionCount: number;
  muted: boolean; // préférence locale
  mutedUntil: Millis | null; // null : jusqu'à ce que je le réactive
  lastReadMessageId?: Id;
  myPermissions: Permission[]; // mes droits dans ce salon, exceptions comprises
  /** Salon texte dont chaque sujet est un fil. Une version plus ancienne y voit un salon texte. */
  forum: boolean;
  forumTags: ForumTag[];
}

export interface ForumTag {
  id: number;
  name: string;
}

/** Un sujet, tel que la vue d'un forum le montre. */
export interface ForumPost {
  threadId: Id;
  rootMessageId: Id; // vide : premier message supprimé
  title: string;
  authorId: Id;
  excerpt: string;
  thumbnail?: Attachment;
  replies: number;
  createdAt: Millis;
  lastActivityAt: Millis;
  unread: boolean;
  pinned: boolean;
  archived: boolean;
  tags: number[];
}

export interface Member {
  serverId: Id;
  userId: Id;
  nickname?: string;
  /** Profil propre à ce serveur. */
  avatar?: BlobRef;
  banner?: BlobRef;
  bio?: string;
  theme?: [string, string];
  roleIds: Id[];
  joinedAt: Millis;
  timeoutUntil: Millis | null; // exclusion temporaire en cours
}

export interface Server {
  id: Id;
  name: string;
  icon?: BlobRef;
  banner?: BlobRef;
  description: string;
  ownerId: Id;
  roles: Role[];
  categories: Category[];
  channels: Channel[];
  members: Member[];
  emojis: CustomEmoji[];
  sounds: ServerSound[];
  /** Vide pour qui ne gère pas le serveur. */
  webhooks: Webhook[];
  bots: ServerBot[];
  /** À venir ou en cours, du plus proche au plus lointain. */
  events: ServerEvent[];
  stickers: ServerSticker[];
  /** Les admins peuvent autoriser les versions non officielles. Faux par défaut. */
  allowUnofficialClients: boolean;
  unread: boolean;
  mentionCount: number;
  position: number; // ordre dans la colonne des serveurs
  myPermissions: Permission[]; // calculées au niveau serveur
  hidden: boolean; // voir DmChannel.hidden
  separateIdentity: boolean; // j'y suis sous une autre identité
  muted: boolean; // préférence locale : ni non-lus ni notifications
  mutedUntil: Millis | null;
}

export interface ServerEvent {
  id: Id;
  name: string;
  text: string;
  /** Salon du serveur ; `null` : ailleurs, dit par `place`. */
  channelId: Id | null;
  place: string;
  startsAt: Millis;
  endsAt: Millis | null;
  byUserId: Id;
  goingIds: Id[];
}

export interface Thread {
  id: Id;
  parentChannelId: Id;
  rootMessageId: Id;
  name: string;
  ownerId: Id;
  archived: boolean;
  messageCount: number;
  memberIds: Id[];
  lastMessageAt?: Millis;
  createdAt: Millis;
}

export interface Ban {
  serverId: Id;
  userId: Id;
  reason: string;
  bannedAt: Millis;
  bannedBy: Id;
}

/** Ligne du journal des actions d'un serveur. */
export interface AuditEntry {
  id: Id;
  at: Millis;
  userId: Id;
  action: string; // voir util/audit.ts
  targetId?: Id;
  targetName?: string; // nom au moment de l'action
  details?: string[]; // phrases prêtes à afficher
}

/** Dossier de la colonne des serveurs : sur ce PC seulement. */
export interface ServerFolder {
  id: Id;
  name: string; // vide : les noms des serveurs
  color: string | null;
  serverIds: Id[];
  open: boolean;
}

// ---------- Invitations ----------
export type InviteKind = "friend" | "server";
export interface Invite {
  code: string; // à transmettre hors de l'appli
  kind: InviteKind;
  serverId?: Id;
  channelId?: Id;
  maxUses: number; // 0 = illimité
  uses: number;
  expiresAt: Millis | null;
  revoked: boolean;
  createdAt: Millis;
  createdBy: Id;
}

/** Ce que l'appli affiche quand on colle un code. */
export interface InvitePreview {
  kind: InviteKind;
  inviter: Pick<User, "userId" | "username" | "tag" | "homonym" | "displayName" | "avatar">;
  server?: { id: Id; name: string; icon?: BlobRef; memberCount: number };
  /** Mots à comparer avec l'autre personne (obligatoire avant d'envoyer la demande). */
  verificationWords: string[];
  expiresAt: Millis | null;
  /** Vrai si ce code a déjà été utilisé par quelqu'un d'autre (interception possible). */
  alreadyUsed: boolean;
}

// ---------- Messages ----------
export type DeliveryState = "sending" | "sent" | "delivered" | "read" | "failed";
export type MessageKind = "default" | "call" | "system" | "thread_created" | "pin";

export interface Attachment {
  id: Id;
  name: string;
  size: number;
  mime: string;
  width?: number;
  height?: number;
  durationMs?: number;
  /** Disponible localement (déchiffré à la volée), en cours de transfert, ou introuvable. */
  state: "available" | "downloading" | "uploading" | "waiting_peer" | "failed";
  progress: number; // 0..1
  preview?: BlobRef; // vignette ou fichier lisible directement
  /** Attend qu'on le demande : trop lourd pour venir tout seul. */
  held?: boolean;
  paused?: boolean; // téléchargement annulé : ne reprend que sur demande
  voice?: VoiceInfo; // message vocal
}

/** Place prise par les fichiers d'une conversation (`channelId` vide : non nommées, dont les cachées). */
export interface StorageUse {
  channelId: Id;
  files: number;
  bytes: number;
  /** Reçus : effaçables d'ici, et redemandables tant que quelqu'un les a. */
  freeFiles: number;
  freeBytes: number;
}

export interface BackupCheck {
  /** C'est bien le compte ouvert ici. */
  mine: boolean;
  username: string;
  friends: number;
  servers: number;
  messages: number;
  /** Ajoutés depuis sa création : absents du fichier. */
  newFriends: number;
  newServers: number;
}

export interface VoiceInfo {
  durationMs: number;
  peaks: number[]; // 64 au plus, 0..255
}

export interface Poll {
  question: string;
  options: { text: string; votes: number; voterIds: Id[] }[];
  multi: boolean;
  endsAt: Millis | null; // null : sans fin
  closed: boolean;
  mine: number[]; // numéros de mes réponses
}

export interface Reaction {
  emoji: EmojiRef;
  count: number;
  me: boolean;
  userIds: Id[];
  superIds: Id[]; // parmi elles, les super réactions
}

export interface ReplyRef {
  messageId: Id;
  authorId: Id;
  excerpt: string;
  deleted: boolean;
}

export interface CallInfo {
  durationMs: number | null; // null = en cours
  participantIds: Id[];
  missed: boolean;
}

// ---------- Bots (docs/BOTS.md) ----------
export interface ServerBot {
  userId: Id;
  /** Personne qui l'a ajouté. */
  ownerId: Id;
  /** Salons qu'il lit en entier. Ailleurs, il ne reçoit que ce qui lui est adressé. */
  readChannelIds: Id[];
  /** Sait qui est en vocal et peut y jouer du son. Il n'entend jamais rien : personne ne lui donne la clé de l'appel. */
  voice: boolean;
  /** Tous ceux qu'il lit vraiment, toutes règles comprises. */
  readingIds: Id[];
  /** Lit aussi les salons qu'il crée ; lit tout ce qu'il voit, même les salons à venir. */
  readOwn: boolean;
  readAll: boolean;
  rules: BotRule[];
  addedAt: Millis;
  commands: BotCommand[];
}
/** Qui peut se servir d'une commande, et où. `command` vide : toutes. Listes vides : pas de limite. */
export interface BotRule {
  command: string;
  off: boolean;
  roleIds: Id[];
  channelIds: Id[];
}
/** Une chose que j'ai envoyée à un bot, notée sur cet appareil seulement. */
export interface BotTrace {
  at: Millis;
  kind: "command" | "component" | "form" | "message";
  text: string;
  channelId: Id;
}
export interface BotCommand {
  kind: "slash" | "user" | "message";
  name: string;
  description: string;
  options?: BotOption[];
  permissions?: Permission[];
  dm: boolean;
  /** Secondes entre deux usages par une même personne. */
  cooldown?: number;
}
export interface BotOption {
  type: "subcommand" | "group" | "string" | "integer" | "number" | "boolean" | "user" | "channel" | "role" | "mentionable" | "attachment";
  name: string;
  description: string;
  required: boolean;
  choices?: { name: string; value: string | number }[];
  autocomplete: boolean;
  min?: number;
  max?: number;
  minLength?: number;
  maxLength?: number;
  channelKinds?: ("text" | "voice" | "forum" | "category")[];
  /** « image », « video », « audio », ou une extension comme « .pdf ». */
  fileTypes?: string[];
  options?: BotOption[];
}
export interface Rich {
  embeds?: RichEmbed[];
  components?: RichPart[];
  reply?: { user: Id; command: string };
  /** Le texte du message n'est qu'un secours pour les versions plus anciennes : ne pas l'afficher. */
  fallback?: boolean;
}
export interface RichEmbed {
  title?: string;
  url?: string;
  description?: string;
  color?: string;
  author?: { name: string; url?: string };
  fields?: { name: string; value: string; inline: boolean }[];
  footer?: string;
  image?: string;
  thumbnail?: string;
  timestamp?: Millis;
}
export interface RichChoice {
  label: string;
  value: string;
  description?: string;
  emoji?: string;
  default: boolean;
}
export interface RichMedia {
  media: string;
  description?: string;
  spoiler: boolean;
}
export type SelectKind = "select" | "userSelect" | "roleSelect" | "mentionableSelect" | "channelSelect";
export interface RichSelect {
  type: SelectKind;
  id: string;
  options?: RichChoice[];
  placeholder?: string;
  min: number;
  max: number;
  values?: string[];
  disabled: boolean;
}
export type RichPart =
  | { type: "row"; components: RichPart[] }
  | { type: "button"; style: "primary" | "secondary" | "success" | "danger" | "link"; label?: string; emoji?: string; id?: string; url?: string; disabled: boolean }
  | { type: "menu"; items: { id: string; label: string; emoji?: string; danger: boolean }[] }
  | { type: "text"; content: string }
  | { type: "section"; texts: string[]; accessory: RichPart }
  | ({ type: "thumbnail" | "file" } & RichMedia)
  | { type: "gallery"; items: RichMedia[] }
  | { type: "separator"; line: boolean; large: boolean }
  | { type: "container"; color?: string; spoiler: boolean; components: RichPart[] }
  | { type: "collapsible"; label: string; open: boolean; components: RichPart[] }
  | RichSelect
  | { type: "label"; label: string; description?: string; component: RichPart }
  | { type: "input"; id: string; multiline: boolean; min: number; max: number; required: boolean; value?: string; placeholder?: string }
  | { type: "radio"; id: string; options: RichChoice[]; required: boolean }
  | { type: "checkboxes"; id: string; options: RichChoice[]; min: number; max: number }
  | { type: "checkbox"; id: string; checked: boolean }
  | { type: "upload"; id: string; max: number; required: boolean }
  | { type: "color"; id: string; value?: string };
export interface BotForm {
  id: string;
  title: string;
  components: RichPart[];
}
export type BotAnswer =
  | ({ type: "message"; id: Id; content: string; attachments?: Attachment[] } & Rich)
  | { type: "form"; id: Id; form: BotForm }
  | { type: "choices"; choices: { name: string; value: string | number }[] }
  | { type: "wait" }
  | { type: "done"; messageId?: Id }
  | { type: "delete"; id: Id }
  | { type: "address"; url: string }
  | { type: "error"; message: string };

/** Où vit un webhook : un serveur, ou un MP ou un groupe. */
export type WebhookPlace = { serverId: Id; dmId?: undefined } | { dmId: Id; serverId?: undefined };

/** Un logiciel qui poste dans un salon, avec un nom et une photo à lui (docs/WEBHOOKS-ET-BOTS.md). */
export interface Webhook {
  id: Id;
  channelId: Id;
  name: string;
  avatar?: BlobRef;
  /** Peut prévenir tout le monde, si la personne qui le porte en a le droit. */
  everyone: boolean;
  /** Compte qui signe et envoie ses messages. */
  ownerId: Id;
  createdAt: Millis;
}

export interface Message {
  id: Id;
  channelId: Id; // salon, MP ou fil
  threadId?: Id; // si ce message ouvre un fil
  authorId: Id;
  kind: MessageKind;
  content: string; // texte avec syntaxe Markdown façon Discord, mentions <@id>, <#id>, <:nom:id>
  createdAt: Millis;
  editedAt?: Millis;
  replyTo?: ReplyRef;
  attachments: Attachment[];
  reactions: Reaction[];
  pinned: boolean;
  mentionsMe: boolean;
  mentionEveryone: boolean;
  callInfo?: CallInfo;
  expiresAt?: Millis; // éphémère
  delivery: DeliveryState; // pour mes propres messages
  readBy: Id[]; // accusés de lecture (si activés)
  /** Lecture unique : scellé, le contenu reste vide jusqu'à `openOnce`. */
  once: null | "sealed" | "opened";
  poll?: Poll;
  /** Autocollant : la pièce jointe s'affiche seule, sans cadre. */
  sticker?: { name: string };
  /** Carte d'une capsule temporelle : son texte n'est là que pour les versions qui ne la connaissent pas. */
  capsule?: CapsuleView;
  /** Contenu d'une capsule : identifiant de sa carte. */
  opens?: Id;
  /** Posté par un webhook, porté par `authorId`. Vérifié par le cœur. */
  webhook?: { id: Id; name: string; avatar?: BlobRef };
  /** Encarts et composants d'un bot ou d'un webhook. Vérifiés par le cœur (`rich.rs`). */
  rich?: Rich;
  /** Envoyé sans avertir personne. */
  silent?: boolean;
}

export interface CapsuleView {
  opensAt: Millis;
  opened: boolean;
  /** Pour son auteur seulement, tant qu'elle attend. */
  content?: string;
  files?: { name: string; size: number }[];
}

/** Une photo ou une vidéo de l'album d'une conversation. */
export interface MediaItem {
  messageId: Id;
  authorId: Id;
  createdAt: Millis;
  attachment: Attachment;
  /** Adresse de la miniature, s'il y en a une. */
  thumb: string | null;
}

export interface MediaPage {
  items: MediaItem[]; // du plus récent au plus ancien
  /** À redonner à `listMedia` pour la suite ; null : c'est tout. */
  nextBefore: string | null;
}

export interface MessagePage {
  messages: Message[]; // du plus ancien au plus récent
  hasMoreBefore: boolean;
  hasMoreAfter: boolean; // faux : la page va jusqu'au présent
}

/** Fichier choisi, pas encore envoyé. */
export interface FileInfo {
  size: number;
  mime: string;
  preview: string | null; // image réduite, en adresse « data: »
}

export interface SearchQuery {
  text: string;
  scope: { serverId?: Id; channelId?: Id; dmId?: Id };
  fromUserId?: Id;
  hasAttachment?: boolean;
  pinnedOnly?: boolean;
  /** Suite d'une recherche : seulement les messages écrits à cette date ou avant. */
  before?: Millis;
}

// ---------- Vocal et appels ----------
export interface VoiceState {
  userId: Id;
  channelId: Id; // salon vocal ou MP
  selfMute: boolean;
  selfDeaf: boolean;
  serverMute: boolean;
  serverDeaf: boolean;
  video: boolean;
  streaming: boolean; // partage d'écran
  speaking: boolean;
  joinedAt: Millis;
  /** Pas de liaison avec cette personne : directe, ou par le relais si l'un des deux cache son adresse IP. */
  directUnavailable: boolean;
  /** Cette personne me chuchote (mon appel seulement). */
  whisperingToMe: boolean;
}

export interface CallSession {
  channelId: Id;
  serverId?: Id;
  participants: VoiceState[];
  startedAt: Millis;
  ping: number | null; // ms
  quality: "good" | "medium" | "bad";
  ringing: Id[]; // appel que j'ai lancé : qui n'a encore ni répondu ni refusé
  declined: Id[]; // qui a refusé
  answered: boolean; // quelqu'un d'autre est venu, même s'il est reparti
  whisper: Id[]; // à qui je chuchote (vide : tout le monde m'entend)
  mic: MicShare;
  film?: FilmView; // le film en cours dans l'appel
  /** Passage demandé à ma box (réglage openPort). shared : la box n'a pas d'adresse Internet à elle. */
  passage: "off" | "asking" | "open" | "shared" | "refused";
}

export interface FilmView {
  messageId: Id;
  attachmentId: Id;
  by: Id; // qui a donné le dernier ordre
  playing: boolean;
  positionMs: number; // au moment où cet état est reçu
  order: number;
  joined: boolean; // je le regarde (faux : je l'ai quitté)
  viewers: { userId: Id; percent: number }[];
  /** Posé par l'interface à la réception (performance.now) : ne vient pas du cœur. */
  receivedAt?: number;
}

/** « Ma voix dans son micro », pour l'appel en cours. */
export interface MicShare {
  asks: Id[]; // demandent ma voix et attendent ma réponse
  lent: Id[]; // ont mon accord
  used: Id[]; // font passer ma voix en ce moment
  borrow: { userId: Id; state: "waiting" | "yes" | "no" }[]; // les voix que j'ai demandées
  passing: Id[]; // les voix que je fais passer : les seules à mélanger
}

export interface MediaDevice {
  id: string;
  label: string;
  kind: "audioinput" | "audiooutput" | "videoinput";
}

// ---------- Mises à jour ----------
export interface UpdateInfo {
  configured: boolean; // faux : copie compilée soi-même, sans canal
  current: string;
  version: string | null; // plus récente que `current`, signature déjà vérifiée
  notes: string; // une ligne par nouveauté, « - » facultatif
  size: number; // octets
}

// ---------- Réglages ----------
export interface Settings {
  theme: "dark" | "black";
  fontScale: number; // 1 = 16 px
  compactMode: boolean;
  // Confidentialité
  sendTyping: boolean; // défaut vrai
  sendReadReceipts: boolean; // défaut vrai
  sharePresence: boolean; // défaut vrai
  defaultEphemeralSeconds: number | null; // défaut null
  leaseDays: number; // défaut 30 (bail de lecture de mes messages chez les autres)
  autoLockMinutes: number; // défaut 10
  panicHotkey: string; // ex. "Ctrl+Alt+Shift+X"
  allowMessageRequests: "everyone" | "friends_of_friends" | "nobody";
  // Mode fantôme et protections (docs/FANTOME.md) ; valeurs par défaut : préréglage « Équilibré »
  readonly ghostMode: boolean; // se change avec setGhostMode
  decoyEnabled: boolean; // faux messages
  decoyLevel: number; // 1 léger … 5 constant
  delayMessages: boolean;
  disguiseFiles: boolean;
  constantCallRate: boolean;
  relayCalls: boolean;
  voiceChange: "off" | "very_low" | "low" | "high" | "very_high" | "report";
  /** Volume choisi pour chaque personne (1 = normal), et personnes muettes pour moi. */
  callVolumes: { voice?: Record<Id, number>; stream?: Record<Id, number>; muted?: Record<Id, true>; streamMuted?: Record<Id, true> };
  hideTor: boolean; // défaut vrai ; refusé (« bridges_missing ») si le programme de l'équipe Tor n'est pas livré avec cette copie
  myMessagesExpire: number | null; // secondes
  lockWithWindows: boolean;
  discreetNotifications: boolean;
  vibrations: boolean; // téléphone seulement
  clipboardGuard: boolean;
  remoteControlAlert: boolean;
  wipeAfterErrors: boolean;
  // Réseau
  torEnabled: boolean; // défaut faux
  autoUpdate: boolean; // défaut vrai : recherche seulement, l'installation se fait à la demande
  relays: RelayConfig[];
  /** Offrir une boîte aux lettres sur mon relais à mes amis et aux membres de mes serveurs. Défaut vrai. */
  shareRelay: boolean;
  /** Une boîte sur le relais de la communauté, tant que je n'en ai pas d'autre. Ne se joint que par Tor. Défaut faux. */
  communityRelay: boolean;
  /** Demander à ma box de laisser entrer les liaisons directes, le temps de chaque appel. Défaut faux. */
  openPort: boolean;
  /** Téléchargement automatique des fichiers reçus jusqu'à cette taille (Mo). Défaut 25. */
  autoDownloadMaxMb: number;
  autoVideoMaxMb: number; // vidéo d'un ami, hors données mobiles
  // Voix et vidéo
  inputDeviceId: string | null;
  outputDeviceId: string | null;
  videoDeviceId: string | null;
  inputVolume: number; // 0..2
  outputVolume: number; // 0..2
  soundboardVolume: number; // 0..1, 0 = table de sons coupée
  /** Un de mes sons, joué quand j'entre dans un salon vocal (null : aucun). */
  entranceSound: string | null;
  /** Entendre les sons d'entrée des autres. */
  hearEntrySounds: boolean;
  /** Micro partagé : sortie (câble audio virtuel) où mon micro part en appel (null : désactivé). */
  micShareDeviceId: string | null;
  /** Voir les pseudos des autres sans leur style. */
  hideNameStyles: boolean;
  /** Couleurs de l'appli choisies ici (null : le noir d'origine). */
  colorTheme: ColorTheme | null;
  /** Aperçu de mon partage (une image par minute) chez ceux de l'appel qui ne le regardent pas. Défaut faux. */
  screenPreviews: boolean;
  micMuted: boolean; // un redémarrage ne rouvre jamais un micro coupé
  deafened: boolean;
  setupDone: boolean; // premier lancement terminé
  // Menu « Avancé » (0 : l'appli décide)
  voiceBitrate: number; // bit/s, 16 000 à 128 000
  voiceCopies: number; // 1 à 4
  voiceDelayMin: number; // ms, 0 à 180
  autoGain: boolean;
  videoCodec: "auto" | "h264" | "vp9" | "vp8";
  videoHardware: boolean;
  cameraHeight: number;
  cameraFps: number;
  udpPort: number;
  mailboxSeconds: number;
  parallelDownloads: number;
  webhooksLocal: boolean; // un logiciel de ce PC peut poster par une adresse locale
  webhookPort: number;
  voiceFirst: boolean; // pendant un appel qui souffre, les fichiers ralentissent
  offlineFileMaxMb: number;
  restInBackground: boolean;
  animations: boolean;
  recentEmojis: string[]; // caractère Unicode, ou « c:<id> » pour un emoji personnalisé
  /** Traitement local du micro (lib/call/denoise). Défaut « strong ». */
  noiseSuppression: "off" | "standard" | "strong";
  echoCancellation: boolean;
  pushToTalk: boolean;
  pushToTalkKey: string;
  // Notifications
  desktopNotifications: boolean;
  notificationSounds: boolean;
  launchSound: boolean; // défaut vrai ; muet en « Ne pas déranger » et en mode fantôme
  // Fenêtre
  closeToTray: boolean; // défaut vrai ; sans effet en mode fantôme, où fermer arrête tout
  autostart: boolean; // défaut faux
  showMessagePreviewInNotifications: boolean; // défaut faux (confidentialité)
  // Affichage en jeu
  overlayEnabled: boolean; // défaut vrai ; jamais en mode fantôme
  overlayCorner: "top-left" | "top-right" | "bottom-left" | "bottom-right";
  overlaySize: "small" | "medium" | "large";
  overlaySpeakingOnly: boolean;
  overlayOpacity: number; // 0.2 à 1
}

export interface OverlayPerson {
  name: string;
  color: string; // « #rrggbb » : fond de l'initiale sans photo
  avatar: string | null; // adresse de la photo, envoyée ensuite par overlayAvatar
  muted: boolean;
  deaf: boolean;
  speaking: boolean;
}

export interface OverlayContent {
  enabled: boolean;
  preview: boolean; // montré même quand Declined est devant, quelques secondes
  people: OverlayPerson[];
  corner: Settings["overlayCorner"];
  size: Settings["overlaySize"];
  speakingOnly: boolean;
  opacity: number;
}

export interface RelayConfig {
  url: string; // https://mon-nom.duckdns.org
  label: string;
  isMine: boolean; // ma boîte aux lettres est hébergée ici
  community: boolean; // ma petite boîte sur le relais de la communauté
  online: boolean | null;
  /** Occupation de ma boîte aux lettres sur ce relais (null si ce n'est pas le mien). */
  mailbox: { usedBytes: number; quotaBytes: number; waiting: number } | null;
}

/** Relais de la communauté de cette version de l'appli (`available` faux : elle n'en connaît pas). */
export interface CommunityRelay {
  available: boolean;
  /** tor : il faut activer Tor ; replaced : une autre boîte sert à sa place. */
  state: "off" | "tor" | "asking" | "ready" | "replaced" | "error";
  error: string | null;
}

export interface SecurityStatus {
  captureProtection: boolean; // fenêtre exclue des captures
  recordingSoftware: string[]; // logiciels d'enregistrement détectés sur MON PC
  official: boolean;
  fingerprint: string;
  vaultParams: string; // ex. "Argon2id 256 Mo, 3 passes"
  lastBackupAt: Millis | null;
  remoteControl: string[]; // logiciels de contrôle à distance actifs sur MON PC
}

// ---------- Mode fantôme ----------
export type PresetId = "comfort" | "balanced" | "ghost";
export interface Protection {
  duress: boolean; // un mot de passe de contrainte est défini
  usbKey: boolean;
  hiddenCount: number;
  hiddenOpen: boolean;
  hiddenCode: boolean;
}
export interface UsbDrive {
  path: string;
  label: string;
  freeMb: number;
}
/** Règle de Declined dans le pare-feu de Windows. `blocked` : une règle le refuse. */
export type FirewallState = "allowed" | "blocked" | "unset";
/** Ce que l'appli peut demander à Android. */
export type PhonePermission = "notifications" | "battery" | "fullscreen" | "install" | "microphone" | "camera";
export type OpenMode = "password" | "fingerprint" | "none";
export interface PhoneState extends Record<PhonePermission, boolean> {
  /** Lecteur d'empreinte : prêt, sans empreinte enregistrée, ou absent. */
  fingerprint: "ready" | "none" | "missing";
  openMode: OpenMode;
  /** L'empreinte ne suffit plus : trois jours sans mot de passe, ou téléphone redémarré. */
  fingerprintDue: boolean;
  /** L'écran est verrouillé, l'appli reçoit toujours. */
  veiled: boolean;
  /** Demandé par une notification, donné une seule fois : conversation à montrer, appel à décrocher. */
  open: Id | null;
  answer: Id | null;
}
/** Ce qui pourrait lire l'appli sur ce téléphone. `null` : Android ne le dit pas. */
export interface PhoneWatch {
  /** Services d'accessibilité allumés. `trusted` : lecteur d'écran du téléphone, ou outil venu d'un magasin d'applis. */
  accessibility: { name: string; tool: boolean; trusted: boolean }[];
  /** Applis ajoutées qui lisent les notifications. */
  listeners: string[];
  /** Celles livrées avec le téléphone. Absent : la partie Android est plus ancienne. */
  builtinListeners?: string[];
  samsung?: boolean;
  keyboard: string | null;
  rooted: boolean;
  unlocked: boolean | null;
  screenLock: boolean;
  patchDays: number | null;
}
/** Sortie du son pendant un appel. */
export interface AudioRoute {
  id: number;
  kind: "speaker" | "earpiece" | "headset" | "bluetooth";
  name: string;
  current: boolean;
}
/** Connexion de Tor : elle se fait en arrière-plan, l'appli reste utilisable. */
export interface TorStatus {
  status: "off" | "connecting" | "ready" | "failed";
  error: string | null;
}
/** Ce qu'il faut pour cacher l'usage de Tor. */
export interface TorBridges {
  program: boolean;
  bridges: string[];
}
/** Identité à part pour un seul serveur. */
export interface SeparateIdentity {
  username: string;
  displayName: string;
}

// ---------- Mes appareils ----------
export interface DeviceView {
  id: Id;
  name: string; // vide : jamais nommé
  main: boolean;
  this: boolean; // celui-ci
  online: boolean;
  lastSeen: Millis | null;
  pending: boolean; // ajouté, pas encore présenté
  detached: boolean; // cet appareil ne fait plus partie du compte
}
/** QR code à montrer (modules noirs ligne par ligne, « 1 » ou « 0 »), et le même contenu en texte. */
export interface LinkCode {
  code: string;
  size: number;
  modules: string;
  expiresAt: Millis;
}
export interface LinkState {
  phase: "waiting" | "confirm" | "sending" | "done" | "failed";
  name: string;
  words: string[];
  progress: number; // 0 à 1 pendant l'envoi
  error: string | null;
}

// ---------- Connexion ----------
/** État du réseau vu par le cœur (ajout UI : bandeau de connexion façon Discord). */
export type ConnectionState = "online" | "connecting" | "offline" | "relay_unreachable";

// ---------- Événements poussés par le cœur ----------
export type CoreEvent =
  | { type: "app.phase"; phase: AppPhase }
  | { type: "me.updated"; me: Me }
  | { type: "user.updated"; user: User }
  | { type: "dm.updated"; dm: DmChannel }
  | { type: "dm.removed"; dmId: Id }
  | { type: "server.updated"; server: Server }
  | { type: "server.removed"; serverId: Id }
  | { type: "thread.updated"; thread: Thread }
  | { type: "thread.removed"; threadId: Id; parentChannelId: Id }
  | { type: "message.created"; message: Message }
  | { type: "message.updated"; message: Message }
  | { type: "message.deleted"; channelId: Id; messageId: Id }
  | { type: "typing"; channelId: Id; userId: Id; until: Millis }
  | { type: "voice.updated"; channelId: Id; states: VoiceState[] }
  | { type: "call.updated"; call: CallSession | null }
  | { type: "call.incoming"; dmId: Id; fromUserId: Id } // fromUserId vide : ça ne sonne plus
  | { type: "voice.whisperStopped"; userId: Id } // la personne à qui je chuchotais est partie : micro coupé
  | { type: "voice.moved"; channelId: Id; toChannelId: Id; byUserId: Id } // la modération me déplace : j'y entre
  | { type: "voice.sound"; channelId: Id; userId: Id; soundId: Id; sound?: HeardSound } // quelqu'un (ou moi) joue un son dans mon appel
  | { type: "transfer.progress"; attachmentId: Id; progress: number; state: Attachment["state"] }
  | { type: "security.updated"; status: SecurityStatus }
  | { type: "hidden.changed" }
  | { type: "devices.changed" } // mes appareils : ajouté, retiré, connecté…
  | { type: "device.link"; link: LinkState | null } // ajout d'un appareil en cours, ici ou sur l'autre
  | { type: "settings.changed" } // réglages communs changés sur un autre de mes appareils
  | { type: "bot.answer"; interactionId: Id; channelId: Id; botId: Id; answer: BotAnswer }
  | ({ type: "tor.status" } & TorStatus)
  | { type: "toast"; level: "info" | "warning" | "error"; text: string }
  | { type: "connection"; state: ConnectionState };

// ---------- Mes sons (locaux) ----------
export interface MySound {
  id: Id; // empreinte du son
  name: string;
  emoji?: string | null;
  volume: number; // 0..100
  url: string;
}
/** Un son perso joué dans l'appel. */
export interface HeardSound {
  url: string;
  emoji?: string | null;
  volume: number;
  entry: boolean;
}

// ---------- Couleurs de l'appli ----------
export interface ColorTheme {
  from: string; // « #rrggbb »
  to: string;
  angle: number; // degrés
  strength: number; // 0..100
}
