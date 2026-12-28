// Interface du cœur vue par l'interface. Deux implémentations :
//  - TauriBackend (invoke vers declined-core) — l'appli réelle ;
//  - MockBackend (données de démonstration en mémoire) — développement de l'interface dans un navigateur.
// Côté Tauri, tout passe par UNE commande `core({ method, args })` (App::dispatch, nom camelCase).
// Les erreurs sont des chaînes : soit un code (« wrong_password », « offline », « invite_expired »,
// « invite_used », « invite_invalid », « invite_dead », « invite_banned », « invite_mine », « invite_again », « not_official », « blocked »), soit un message en français à afficher.

import type * as T from "./types";

export type EventInput = Pick<T.ServerEvent, "name" | "text" | "channelId" | "place" | "startsAt" | "endsAt">;

export interface Backend {
  // Cycle de vie et coffre
  getAppState(): Promise<T.AppState>;
  createIdentity(a: { username: string; displayName: string; password: string }): Promise<T.Me>;
  unlock(a: { password: string }): Promise<void>; // rejette "wrong_password", "retry_later", "usb_missing" ou "wiped"
  lock(): Promise<void>;
  /** Téléphone, après inactivité : l'écran se verrouille mais messages et appels arrivent toujours. */
  softLock(): Promise<void>;
  /** Au lancement, quand le mot de passe n'est plus demandé. */
  autoUnlock(): Promise<void>;
  /** Ne plus demander le mot de passe au lancement exige de le donner une dernière fois. */
  setAskPassword(a: { ask: boolean; password: string }): Promise<void>;
  changePassword(a: { current: string; next: string }): Promise<void>;
  exportBackup(a: { path: string; backupPassword: string; includeMessages: boolean }): Promise<void>;
  /** Ouvre un fichier de secours en mémoire pour vérifier qu'il marche. Rien n'est changé ni écrit. */
  checkBackup(a: { path: string; backupPassword: string }): Promise<T.BackupCheck>;
  /** Place prise par les fichiers, conversation par conversation. */
  getStorage(): Promise<T.StorageUse[]>;
  /** Efface d'ici les fichiers reçus dans une conversation. Rend les octets libérés. */
  freeStorage(a: { channelId: T.Id }): Promise<number>;
  importBackup(a: { path: string; backupPassword: string; newPassword: string }): Promise<T.Me>;
  // Même compte sur plusieurs appareils
  listDevices(): Promise<T.DeviceView[]>;
  /** Prépare un QR code valable deux minutes, une seule fois (appareil principal). La suite arrive par « device.link ». */
  startDeviceLink(a: { password: string }): Promise<T.LinkCode>;
  getDeviceLink(): Promise<T.LinkState | null>;
  /** Les trois mots sont les mêmes sur les deux écrans, ou non. Rien ne part avant un « oui ». */
  confirmDeviceLink(a: { accept: boolean }): Promise<void>;
  cancelDeviceLink(): Promise<void>;
  /** Il s'efface à sa prochaine connexion (appareil principal). */
  removeDevice(a: { deviceId: T.Id }): Promise<void>;
  renameDevice(a: { name: string }): Promise<void>;
  /** Cet appareil quitte le compte et s'efface (appareil ajouté). */
  leaveAccount(a: { password: string }): Promise<void>;
  /** Nouvel appareil : rejoint le compte montré par le code. Se termine quand tout est enregistré, ou échoue sans rien laisser. */
  joinAccount(a: { code: string; deviceName: string; password: string }): Promise<T.Me>;
  cancelJoin(): Promise<void>;
  /** Bouton panique : révoque les baux, ordonne l'effacement chez les autres, efface tout ici, verrouille. */
  panic(): Promise<void>;

  // Moi
  getMe(): Promise<T.Me>;
  updateProfile(a: Partial<Pick<T.Me, "displayName" | "username" | "bio" | "pronouns">> & {
    bannerColor?: string | null; // null = couleur par défaut
    avatarPath?: string | null;
    bannerPath?: string | null;
    /** Décorations portées (null = retirer). « custom » est rempli par le cœur. */
    style?: T.StylePatch;
  }): Promise<T.Me>;
  // Décorations importées (fichiers image/animation : PNG, APNG, GIF, WebP, 1 Mo max après réduction)
  listDecorations(): Promise<T.CustomDecoration[]>;
  importDecoration(a: { kind: T.DecorationKind; name: string; path: string }): Promise<T.CustomDecoration>;
  deleteDecoration(a: { id: T.Id }): Promise<void>;
  /** Dernières mentions, dans tous mes serveurs. */
  listMentions(): Promise<T.Message[]>;
  // Sons de l'appli remplacés par la personne, chez elle seulement
  listCueSounds(): Promise<T.CueSound[]>;
  setCueSound(a: { cue: T.CueName; name: string; path: string }): Promise<void>;
  resetCueSound(a: { cue: T.CueName }): Promise<void>;
  setStatus(a: { status: T.Status }): Promise<void>;
  setCustomStatus(a: { customStatus: T.CustomStatus | null }): Promise<void>;

  // Personnes, amis, demandes
  listUsers(): Promise<T.User[]>;
  getUser(a: { userId: T.Id }): Promise<T.User>;
  createFriendInvite(a: { maxUses: number; expiresInSeconds: number | null }): Promise<T.Invite>;
  listFriendInvites(): Promise<T.Invite[]>;
  revokeInvite(a: { code: string }): Promise<void>;
  /** Récupère l'identité derrière un code et calcule les mots de vérification (ceux de l'identité séparée s'il y en a une). */
  /** Lu dans le code, sans se connecter à personne. `needsTor` : le relais de cette personne est caché dans Tor, et Tor est coupé ici. */
  inspectInvite(a: { code: string }): Promise<{ kind: "friend" | "server"; needsTor: boolean }>;
  previewInvite(a: { code: string; separateIdentity: T.SeparateIdentity | null }): Promise<T.InvitePreview>;
  /** Uniquement après que l'utilisateur a confirmé que les mots correspondent. */
  sendFriendRequest(a: { code: string; wordsConfirmed: true }): Promise<T.User>;
  acceptFriendRequest(a: { userId: T.Id; wordsConfirmed: true }): Promise<void>;
  declineFriendRequest(a: { userId: T.Id }): Promise<void>;
  cancelFriendRequest(a: { userId: T.Id }): Promise<void>;
  removeFriend(a: { userId: T.Id }): Promise<void>;
  blockUser(a: { userId: T.Id }): Promise<void>;
  unblockUser(a: { userId: T.Id }): Promise<void>;
  setUserNote(a: { userId: T.Id; note: string }): Promise<void>;
  getVerificationWords(a: { userId: T.Id }): Promise<string[]>;
  /** Après un changement de clé : l'utilisateur a recomparé les mots. */
  reverifyUser(a: { userId: T.Id; wordsConfirmed: true }): Promise<void>;

  // Conversations privées et demandes de message
  listDms(): Promise<T.DmChannel[]>;
  /** `serverId` : la conversation part de l'identité que j'ai sur ce serveur. */
  openDm(a: { userId: T.Id; serverId?: T.Id | null }): Promise<T.DmChannel>;
  createGroupDm(a: { userIds: T.Id[]; name?: string }): Promise<T.DmChannel>;
  updateGroupDm(a: { dmId: T.Id; name?: string; iconPath?: string | null }): Promise<T.DmChannel>;
  addToGroupDm(a: { dmId: T.Id; userIds: T.Id[] }): Promise<void>;
  leaveGroupDm(a: { dmId: T.Id }): Promise<void>;
  closeDm(a: { dmId: T.Id }): Promise<void>;
  acceptMessageRequest(a: { dmId: T.Id }): Promise<void>;
  declineMessageRequest(a: { dmId: T.Id }): Promise<void>;
  setDmEphemeral(a: { dmId: T.Id; seconds: number | null }): Promise<void>;

  // Serveurs
  listServers(): Promise<T.Server[]>;
  createServer(a: { name: string; iconPath?: string; template: "own" | "gaming" | "friends" | "study" | "club"; separateIdentity: T.SeparateIdentity | null }): Promise<T.Server>;
  updateServer(a: { serverId: T.Id; name?: string; description?: string; iconPath?: string | null; bannerPath?: string | null; allowUnofficialClients?: boolean }): Promise<T.Server>;
  deleteServer(a: { serverId: T.Id }): Promise<void>;
  /** Refusé à la personne propriétaire : elle doit d'abord céder le serveur, ou le supprimer. */
  leaveServer(a: { serverId: T.Id }): Promise<void>;
  /** Propriétaire seulement. `userId` : un membre. */
  transferOwnership(a: { serverId: T.Id; userId: T.Id }): Promise<void>;
  /** `seconds` null : jusqu'à ce que je le réactive. */
  setServerMuted(a: { serverId: T.Id; muted: boolean; seconds: number | null }): Promise<void>;
  reorderServers(a: { serverIds: T.Id[] }): Promise<void>;
  markServerRead(a: { serverId: T.Id }): Promise<void>;
  /** Dossiers d'au moins deux serveurs visibles. Rien n'y trahit un serveur caché. */
  getServerFolders(): Promise<T.ServerFolder[]>;
  setServerFolders(a: { folders: T.ServerFolder[] }): Promise<void>;
  createServerInvite(a: { serverId: T.Id; channelId?: T.Id; maxUses: number; expiresInSeconds: number | null }): Promise<T.Invite>;
  listServerInvites(a: { serverId: T.Id }): Promise<T.Invite[]>;
  /** Rejoindre avec un code : previewInvite d'abord (mots de vérification), puis ceci. */
  joinServer(a: { code: string; wordsConfirmed: true; separateIdentity: T.SeparateIdentity | null }): Promise<T.Server>;
  setNickname(a: { serverId: T.Id; userId: T.Id; nickname: string | null }): Promise<void>;

  // Salons et catégories
  createChannel(a: { serverId: T.Id; name: string; kind: T.ChannelKind; categoryId: T.Id | null; private: boolean; forum?: boolean }): Promise<T.Channel>;
  updateChannel(a: { channelId: T.Id; name?: string; topic?: string; ephemeralSeconds?: number | null; slowmodeSeconds?: number; userLimit?: number; overwrites?: T.PermissionOverwrite[]; private?: boolean; tags?: { id: number | null; name: string }[] }): Promise<T.Channel>;
  deleteChannel(a: { channelId: T.Id }): Promise<void>;
  createCategory(a: { serverId: T.Id; name: string }): Promise<T.Category>;
  updateCategory(a: { categoryId: T.Id; name?: string }): Promise<void>;
  deleteCategory(a: { categoryId: T.Id }): Promise<void>;
  moveChannel(a: { channelId: T.Id; categoryId: T.Id | null; position: number }): Promise<void>;
  moveCategory(a: { categoryId: T.Id; position: number }): Promise<void>;
  setCategoryCollapsed(a: { categoryId: T.Id; collapsed: boolean }): Promise<void>;
  setChannelMuted(a: { channelId: T.Id; muted: boolean; seconds: number | null }): Promise<void>;

  // Rôles et modération
  createRole(a: { serverId: T.Id; name: string }): Promise<T.Role>;
  updateRole(a: { serverId: T.Id; roleId: T.Id; name?: string; color?: string | null; color2?: string | null; hoist?: boolean; mentionable?: boolean; permissions?: T.Permission[] }): Promise<T.Role>;
  deleteRole(a: { serverId: T.Id; roleId: T.Id }): Promise<void>;
  reorderRoles(a: { serverId: T.Id; roleIds: T.Id[] }): Promise<void>;
  setMemberRoles(a: { serverId: T.Id; userId: T.Id; roleIds: T.Id[] }): Promise<void>;
  kickMember(a: { serverId: T.Id; userId: T.Id; reason?: string }): Promise<void>;
  banMember(a: { serverId: T.Id; userId: T.Id; reason?: string; deleteMessagesSeconds: number }): Promise<void>;
  unbanMember(a: { serverId: T.Id; userId: T.Id }): Promise<void>;
  listBans(a: { serverId: T.Id }): Promise<T.Ban[]>;
  /** Exclusion temporaire, 28 jours au plus. `seconds` null : la lève. */
  timeoutMember(a: { serverId: T.Id; userId: T.Id; seconds: number | null }): Promise<void>;
  /** Du plus récent au plus ancien ; `before` : dernière ligne déjà reçue. */
  listAuditLog(a: { serverId: T.Id; userId?: T.Id; action?: string; before?: T.Id; limit: number }): Promise<{ entries: T.AuditEntry[]; hasMore: boolean }>;

  // Emojis personnalisés
  uploadEmoji(a: { serverId: T.Id; name: string; path: string }): Promise<T.CustomEmoji>;
  renameEmoji(a: { serverId: T.Id; emojiId: T.Id; name: string }): Promise<void>;
  deleteEmoji(a: { serverId: T.Id; emojiId: T.Id }): Promise<void>;

  // Autocollants
  listMyStickers(): Promise<T.MySticker[]>;
  /** `path` : PNG, WebP, GIF ou APNG. Le cœur le réduit à 320 px et 512 Kio, sans métadonnées. */
  addMySticker(a: { path: string; name: string }): Promise<T.Id>;
  /** Un autocollant reçu rejoint les miens. */
  keepSticker(a: { attachmentId: T.Id; name: string }): Promise<T.Id>;
  renameMySticker(a: { id: T.Id; name: string }): Promise<void>;
  deleteMySticker(a: { id: T.Id }): Promise<void>;
  uploadSticker(a: { serverId: T.Id; path: string; name: string }): Promise<T.ServerSticker>;
  /** `fromServerId` absent : un des miens. */
  sendSticker(a: { channelId: T.Id; stickerId: T.Id; fromServerId?: T.Id; replyTo?: T.Id }): Promise<T.Message>;

  // Forums
  listForumPosts(a: { channelId: T.Id }): Promise<T.ForumPost[]>;
  /** Le premier message et son fil, d'un seul geste. Renvoie l'identifiant du fil. */
  createForumPost(a: { channelId: T.Id; title: string; content: string; filePaths: string[]; tags: number[] }): Promise<T.Id>;

  // Table de sons
  /** `path` : Opus dans Ogg, 5 s et 512 Kio au plus (voir lib/audio/importSound). Le cœur le réécrit sans métadonnées. */
  uploadSound(a: { serverId: T.Id; name: string; path: string; emoji: string | null; volume: number }): Promise<T.ServerSound>;
  deleteSound(a: { serverId: T.Id; soundId: T.Id }): Promise<void>;
  // Événements (droit : gérer le serveur ou les salons)
  createEvent(a: { serverId: T.Id } & EventInput): Promise<T.ServerEvent>;
  updateEvent(a: { serverId: T.Id; eventId: T.Id } & EventInput): Promise<T.ServerEvent>;
  deleteEvent(a: { serverId: T.Id; eventId: T.Id }): Promise<void>;
  joinEvent(a: { serverId: T.Id; eventId: T.Id; going: boolean }): Promise<void>;

  // Bots
  /** Ligne à donner au programme du bot (une fois, 24 h). Ses droits sont ceux de `permissions`. */
  createBotInvite(a: { serverId: T.Id; permissions: T.Permission[]; readChannelIds: T.Id[]; voice?: boolean; readOwn?: boolean; readAll?: boolean }): Promise<T.Invite>;
  /** Ce qui est absent ne change pas. */
  setBot(a: { serverId: T.Id; userId: T.Id; readChannelIds?: T.Id[]; voice?: boolean; readOwn?: boolean; readAll?: boolean; rules?: T.BotRule[] }): Promise<T.Server>;
  /** Ce que j'ai envoyé à ce bot depuis cet appareil : 100 choses au plus, 30 jours au plus. */
  getBotTraces(a: { botId: T.Id }): Promise<T.BotTrace[]>;
  /** Va au bot seul. La réponse arrive par « bot.answer ». Dans `data`, « $0 » désigne le premier de `filePaths`. */
  askBot(a: { channelId: T.Id; botId: T.Id; data: unknown; filePaths?: string[] }): Promise<T.Id>;

  // Webhooks : je porte ceux que je crée, et leur adresse n'est connue que de moi. Dans un serveur (`serverId`), la liste
  // est commune à ceux qui le gèrent ; dans un MP ou un groupe (`dmId`), moi seul la vois.
  /** `carrierId` : le bot passerelle qui le porte à ma place. Son adresse se demande à lui (`askBot`, kind « webhook »). */
  createWebhook(a: T.WebhookPlace & { channelId?: T.Id; name: string; avatarPath?: string | null; everyone?: boolean; carrierId?: T.Id }): Promise<{ id: T.Id }>;
  updateWebhook(a: T.WebhookPlace & { webhookId: T.Id; channelId?: T.Id; name: string; avatarPath?: string | null; everyone?: boolean }): Promise<{ id: T.Id }>;
  deleteWebhook(a: T.WebhookPlace & { webhookId: T.Id }): Promise<void>;
  listWebhooks(a: { dmId: T.Id }): Promise<T.Webhook[]>;
  /** Ouvre aussi la réception sur ce PC, si elle était fermée. */
  webhookAddress(a: T.WebhookPlace & { webhookId: T.Id }): Promise<string>;
  /** L'ancienne adresse cesse de marcher. */
  renewWebhookAddress(a: T.WebhookPlace & { webhookId: T.Id }): Promise<string>;
  /** Dans mon appel en cours : un son livré (« builtin:… ») ou du serveur de l'appel. Revient par « voice.sound ». */
  playSound(a: { soundId: T.Id }): Promise<void>;
  /** Dans mon appel : ma voix ne part plus qu'à ces personnes (liste vide : à tout le monde). */
  setWhisper(a: { userIds: T.Id[] }): Promise<void>;
  /** Micro partagé : demander la voix de quelqu'un, répondre, puis la faire passer ou non. */
  micAsk(a: { userId: T.Id }): Promise<void>;
  micAnswer(a: { userId: T.Id; accept: boolean }): Promise<void>;
  micPass(a: { userId: T.Id; on: boolean }): Promise<void>;
  /** Cinéma : lancer une vidéo de la conversation, la commander pour tous, dire où en est mon
   *  téléchargement, la quitter ou y revenir. */
  filmOpen(a: { messageId: T.Id; attachmentId: T.Id }): Promise<void>;
  filmState(a: { attachmentId: T.Id; playing: boolean; positionMs: number }): Promise<void>;
  filmReady(a: { attachmentId: T.Id; percent: number }): Promise<void>;
  filmJoin(a: { attachmentId: T.Id; join: boolean }): Promise<void>;
  /** Adresse où essayer de lire une vidéo choisie, avant de l'envoyer. */
  previewVideo(a: { path: string }): Promise<string>;
  // Mes sons : locaux ; joués dans un appel avec l'identifiant « mine:<id> ».
  listMySounds(): Promise<T.MySound[]>;
  /** Même format que `uploadSound`. Renvoie l'identifiant. */
  addMySound(a: { name: string; path: string; emoji: string | null; volume: number }): Promise<T.Id>;
  updateMySound(a: { id: T.Id; name?: string; emoji?: string | null; volume?: number }): Promise<void>;
  deleteMySound(a: { id: T.Id }): Promise<void>;
  /** Mon profil dans un seul serveur. Champ absent : inchangé ; null : celui de partout. */
  setServerProfile(a: { serverId: T.Id; nickname?: string | null; avatarPath?: string | null; bannerPath?: string | null; bio?: string | null; theme?: [string, string] | null }): Promise<T.Server>;

  // Messages
  /** Les derniers messages ; `before` / `after` : la page juste avant ou juste après ce message.
   *  Les messages de service (kind « pin », « thread_created », « system ») s'y ajoutent, sans compter dans `limit`. */
  listMessages(a: { channelId: T.Id; before?: T.Id; after?: T.Id; limit: number }): Promise<T.MessagePage>;
  getMessagesAround(a: { channelId: T.Id; messageId: T.Id; limit: number }): Promise<T.MessagePage>;
  sendMessage(a: { channelId: T.Id; content: string; replyTo?: T.Id; filePaths: string[]; replyMention?: boolean; silent?: boolean; once: boolean; voice?: T.VoiceInfo }): Promise<T.Message>;
  sendPoll(a: { channelId: T.Id; question: string; options: string[]; multi: boolean; durationHours: number | null }): Promise<T.Message>;
  /** Publie une carte scellée ; le contenu part à la date (`dateLabel` : la date écrite dans la carte). */
  createCapsule(a: { channelId: T.Id; content: string; filePaths: string[]; opensAt: T.Millis; dateLabel: string }): Promise<T.Message>;
  /** Annule une capsule en attente : sa carte est supprimée partout. */
  cancelCapsule(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;
  /** Photos et vidéos de la conversation, du plus récent au plus ancien. */
  listMedia(a: { channelId: T.Id; before?: string; limit: number }): Promise<T.MediaPage>;
  /** Remplace mon vote ; liste vide : le retire. */
  /** Plus de vote possible ; ceux déjà reçus restent. */
  closePoll(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;
  votePoll(a: { channelId: T.Id; messageId: T.Id; choices: number[] }): Promise<void>;
  /** Contenu d'un message à lecture unique : ne marche qu'une fois. */
  openOnce(a: { channelId: T.Id; messageId: T.Id }): Promise<T.Message>;
  /** Fenêtre du message refermée : le cœur efface le contenu tout de suite. */
  closeOnce(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;
  editMessage(a: { channelId: T.Id; messageId: T.Id; content: string }): Promise<T.Message>;
  deleteMessage(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;
  addReaction(a: { channelId: T.Id; messageId: T.Id; emoji: T.EmojiRef; burst?: boolean }): Promise<void>;
  /** `userId` : la réaction d'un autre (droit : gérer les messages). */
  removeReaction(a: { channelId: T.Id; messageId: T.Id; emoji: T.EmojiRef; userId?: T.Id }): Promise<void>;
  /** Toutes les réactions du message, ou celles de cet emoji. */
  clearReactions(a: { channelId: T.Id; messageId: T.Id; emoji?: T.EmojiRef }): Promise<void>;
  pinMessage(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;
  unpinMessage(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;
  listPins(a: { channelId: T.Id }): Promise<T.Message[]>;
  /** Du plus récent au plus ancien, 100 au plus (voir `before`). Sans tenir compte des majuscules ni des accents. */
  searchMessages(a: T.SearchQuery): Promise<T.Message[]>;
  markRead(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;
  /** Recule le repère de lecture juste avant ce message (« Marquer comme non lu »). */
  markUnread(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;
  /** Efface tous MES messages de cette conversation, chez moi et chez tous les autres (MP, groupe ou serveur entier). */
  wipeMyMessages(a: { spaceId: T.Id }): Promise<void>;
  setTyping(a: { channelId: T.Id }): Promise<void>;
  resendMessage(a: { channelId: T.Id; messageId: T.Id }): Promise<void>;

  // Fils de discussion
  createThread(a: { channelId: T.Id; messageId: T.Id | null; name: string }): Promise<T.Thread>;
  listThreads(a: { channelId: T.Id }): Promise<T.Thread[]>;
  /** Avec tous ses messages, pour tout le monde. */
  deleteThread(a: { threadId: T.Id }): Promise<void>;
  updateThread(a: { threadId: T.Id; name?: string; archived?: boolean }): Promise<T.Thread>;
  joinThread(a: { threadId: T.Id }): Promise<void>;
  leaveThread(a: { threadId: T.Id }): Promise<void>;

  // Fichiers
  /** Ouvre la boîte de dialogue native et renvoie les chemins choisis. */
  pickFiles(a: { multiple: boolean; images?: boolean }): Promise<string[]>;
  /** Boîte de dialogue « Enregistrer sous » (null si annulée). */
  pickSavePath(a: { defaultName: string }): Promise<string | null>;
  /** Fichiers copiés dans l'Explorateur et présents dans le presse-papiers (chemins ; vide sinon). */
  clipboardFiles(): Promise<string[]>;
  /** Contenu collé ou déposé sans chemin : gardé en mémoire, renvoie un pseudo-chemin « staged:… » utilisable partout où un chemin est attendu. */
  stageFile(a: { name: string; bytes: Uint8Array }): Promise<string>;
  /** Télécharge une pièce jointe au-dessus du seuil automatique (progression par « transfer.progress »). */
  downloadAttachment(a: { attachmentId: T.Id }): Promise<void>;
  /** Ouvre un lien http(s) dans le navigateur par défaut (après confirmation dans l'interface). */
  openExternal(a: { url: string }): Promise<void>;
  saveAttachment(a: { attachmentId: T.Id }): Promise<string | null>; // chemin choisi ou null
  cancelTransfer(a: { attachmentId: T.Id }): Promise<void>;

  // Vocal, appels, partage d'écran
  joinVoice(a: { channelId: T.Id }): Promise<T.CallSession>;
  startDmCall(a: { dmId: T.Id; video: boolean }): Promise<T.CallSession>;
  acceptCall(a: { dmId: T.Id }): Promise<T.CallSession>;
  declineCall(a: { dmId: T.Id }): Promise<void>;
  leaveVoice(): Promise<void>;
  setSelfMute(a: { muted: boolean }): Promise<void>;
  setSelfDeaf(a: { deafened: boolean }): Promise<void>;
  setVideo(a: { enabled: boolean }): Promise<void>;
  setScreenShare(a: { enabled: boolean; sourceId?: string }): Promise<void>;
  getVoiceStates(): Promise<Record<T.Id, T.VoiceState[]>>; // par salon vocal
  serverMuteMember(a: { channelId: T.Id; userId: T.Id; muted: boolean }): Promise<void>;
  moveMember(a: { channelId: T.Id; userId: T.Id; toChannelId: T.Id }): Promise<void>;
  disconnectMember(a: { channelId: T.Id; userId: T.Id }): Promise<void>;

  // Réglages, relais, sécurité
  getSettings(): Promise<T.Settings>;
  updateSettings(a: { patch: Partial<T.Settings> }): Promise<T.Settings>;
  /** `ticket` : ligne « declined-relais:… » affichée par la commande d'appairage du relais. */
  addRelay(a: { ticket: string; label: string }): Promise<T.RelayConfig>;
  removeRelay(a: { url: string }): Promise<void>;
  testRelay(a: { url: string }): Promise<{ ok: boolean; latencyMs: number | null; error?: string }>;
  /** `retry` : redemande tout de suite, sans attendre le prochain essai. */
  getCommunityRelay(a: { retry?: boolean }): Promise<T.CommunityRelay>;
  getSecurityStatus(): Promise<T.SecurityStatus>;

  // Mode fantôme et protections (docs/FANTOME.md)
  applyPreset(a: { preset: T.PresetId }): Promise<T.Settings>;
  setGhostMode(a: { on: boolean }): Promise<T.Settings>;
  getProtection(): Promise<T.Protection>;
  /** `duress` null : le retire. Rejette "wrong_password" ou "same_password". */
  setDuressPassword(a: { current: string; duress: string | null; username: string; displayName: string }): Promise<void>;
  listUsbDrives(): Promise<T.UsbDrive[]>;
  enableUsbKey(a: { password: string; drive: string }): Promise<void>;
  disableUsbKey(a: { password: string }): Promise<void>;
  /** `code` null : le supprime et rend tout visible. Rejette "wrong_code". */
  setHiddenCode(a: { current: string | null; code: string | null }): Promise<void>;
  /** `code` : vérifié, ou choisi la première fois, sans rien rouvrir. Inutile quand elles sont ouvertes. */
  hideConversation(a: { id: T.Id; hidden: boolean; code?: string }): Promise<void>;
  openHidden(a: { code: string }): Promise<void>; // rejette "wrong_code"
  closeHidden(): Promise<void>;
  /** `guard` : hors de l'historique de Windows, et effacé au bout d'une minute. */
  /** Millisecondes depuis le dernier geste sur ce PC, toutes applis confondues. */
  idleMs(): Promise<number>;
  /** Menu « Avancé » : état réel du réseau et du stockage. */
  getDiagnostics(): Promise<T.Diagnostics>;
  getDefaultSettings(): Promise<T.Settings>;
  /** Journal en mémoire ; sans `on`, lecture seule. */
  journal(a: { on?: boolean }): Promise<[boolean, T.JournalLine[]]>;
  /** Affichage en jeu (coque) : qui est dans l'appel, ou `null`. Rend les photos qui lui manquent. */
  overlayUpdate(a: { content: T.OverlayContent | null }): Promise<{ missing: string[] }>;
  overlayAvatar(a: { url: string }): Promise<void>;
  /** Rendre la mémoire que le moteur d'affichage garde en réserve (l'appli n'est pas devant). */
  rest(a: { on: boolean }): Promise<void>;
  /** Icône de l'appli : la change si `name` est donné, et rend celle qui est choisie. */
  appIcon(a: { name?: string }): Promise<string>;
  copyText(a: { text: string; guard: boolean }): Promise<void>;
  // Téléphone (coque Android ; `null`, `[]` ou refus sur PC)
  phoneState(): Promise<T.PhoneState | null>;
  phoneWatch(): Promise<T.PhoneWatch | null>;
  /** Ouvre la demande d'Android. Rend `true` si c'est accordé. */
  phoneAsk(a: { what: T.PhonePermission }): Promise<boolean>;
  /** Comment l'appli s'ouvre. Rejette "wrong_password". */
  phoneOpenMode(a: { mode: T.OpenMode; password: string }): Promise<void>;
  /** Photos et vidéos du téléphone : chemins à joindre, liste vide si annulé. */
  phonePhotos(): Promise<string[]>;
  /** Photo prise maintenant (JPEG), `null` si annulé. */
  phoneCamera(): Promise<File | null>;
  phoneRoutes(): Promise<T.AudioRoute[]>;
  phoneRoute(a: { id: number }): Promise<void>;
  /** Notification touchée (`phoneState` dit quoi montrer), ou retour à l'écran après des événements manqués (`stale`). */
  onPhoneRequest(handler: (r: { stale: boolean }) => void): () => void;
  // Pare-feu de Windows (coque)
  firewallStatus(): Promise<T.FirewallState>;
  /** Ouvre la demande administrateur de Windows. `false` : elle a été refusée. */
  firewallAllow(): Promise<boolean>;
  // Tor (coque)
  torStatus(): Promise<T.TorStatus>;
  torBridges(): Promise<T.TorBridges>;
  /** Remplace les ponts, une ligne chacun. Rejette une phrase à afficher si une ligne n'est pas utilisable. */
  torSetBridges(a: { text: string }): Promise<void>;

  /** `manual` : clic sur « Rechercher ». Sinon rien n'est demandé au réseau si le réglage est coupé. */
  updateCheck(a: { manual: boolean }): Promise<T.UpdateInfo>;
  /** Télécharge (progression de 0 à 1), vérifie, puis ferme l'appli : l'installeur la relance. */
  updateInstall(a: { onProgress: (v: number) => void }): Promise<void>;
  /** Ajout UI : état courant du réseau (les changements arrivent par l'événement "connection"). */
  getConnectionState(): Promise<T.ConnectionState>;

  // Médias d'appel (voir lib/call) : trames DÉJÀ encodées ; le cœur les chiffre et les transporte.
  // Envoi : [type u8 : 0 audio, 1 caméra, 2 écran, 3 son de l'écran][drapeaux u8 : bit0 image clé][horodatage µs u64 BE][données]
  // Réception : [32 octets : identité de l'émetteur][même format]
  sendMediaFrame(frame: Uint8Array): void;
  subscribeMedia(handler: (frame: Uint8Array) => void): () => void;

  // Événements
  subscribe(handler: (e: T.CoreEvent) => void): () => void;
}
