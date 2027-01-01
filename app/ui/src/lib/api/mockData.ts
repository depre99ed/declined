// Données de démonstration inventées (pseudos français fictifs, avatars monogrammes générés).
import type * as T from "./types";
import { customEmojiImage, hashString, monogramAvatar, sceneImage } from "../util/avatar";
import dropUrl from "../../assets/soundboard/goutte.ogg?url";
import springUrl from "../../assets/soundboard/ressort.ogg?url";
import rollUrl from "../../assets/soundboard/suspense.ogg?url";

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

export const ME_ID = "u_me";

const WORDS = (
  "abeille declinedcot acajou agrafe albatros alpaga ambre ananas ancre ardoise argile astuce atelier aurore baleine bambou " +
  "banquise basilic bergamote bivouac boussole cabane cactus canyon capuche carafe cascade castor cerise chamois chardon citron " +
  "clairière colibri comète corail coton cratère cygne dauphin delta dune écorce épicéa étoile falaise faucon fenouil fjord " +
  "flocon fougère framboise garrigue geyser girafe glacier granit grenade hamac hérisson horizon iceberg igloo jasmin jonquille " +
  "kayak lagune lavande luciole mangue mélèze mimosa myrtille narval noisette oasis olivier orage origami ouragan panda papyrus " +
  "pélican pivoine radeau renard roseau safran sapin sardine savane séquoia sorbet tamaris toucan toundra tulipe vanille verger volcan wapiti yuzu zèbre"
).split(" ");

export function wordsFor(seed: string, count = 10): string[] {
  const out: string[] = [];
  let h = hashString(seed);
  for (let i = 0; i < count; i++) {
    h = Math.imul(h ^ (h >>> 13), 2654435761) >>> 0;
    out.push(WORDS[h % WORDS.length]);
  }
  return out;
}

function blob(id: string, url: string, mime = "image/svg+xml", width?: number, height?: number): T.BlobRef {
  return { id, url, mime, width, height };
}

interface UserSeed {
  id: string;
  username: string;
  displayName: string;
  status: T.Status;
  rel: T.Relationship;
  bio?: string;
  pronouns?: string;
  custom?: string;
  customEmoji?: string;
  official?: boolean;
  recording?: boolean;
  keyChanged?: boolean;
  ghost?: boolean;
  bannerColor?: string;
  sinceDays?: number;
}

const USER_SEEDS: UserSeed[] = [
  { id: "u_brindille", username: "brindille", displayName: "Brindille", status: "online", rel: "friend", bio: "Grimpe le week-end, code la semaine.\nThé > café.", pronouns: "elle", custom: "En révision jusqu'à vendredi", customEmoji: "📚", bannerColor: "#2f6b4f", sinceDays: 410 },
  { id: "u_mistral", username: "mistral.vent", displayName: "Mistral", status: "idle", rel: "friend", bio: "Marseille ↔ Lyon", official: false, sinceDays: 220 },
  { id: "u_opaline", username: "opaline", displayName: "Opaline", status: "dnd", rel: "friend", bio: "Illustratrice. Pas de MP pro ici.", pronouns: "elle", recording: true, custom: "Concentrée", bannerColor: "#5b3a6e", sinceDays: 95 },
  { id: "u_pixel", username: "pixel_ours", displayName: "Pixel l'Ours", status: "online", rel: "friend", bio: "Jeux rétro et soudure.", pronouns: "il", sinceDays: 700 },
  { id: "u_capucine", username: "capucine", displayName: "Capucine", status: "offline", rel: "friend", bio: "", sinceDays: 30 },
  { id: "u_zephyr", username: "zephyr", displayName: "Zéphyr", status: "online", rel: "friend", bio: "Streams le mardi soir.", custom: "En direct sur le serveur", customEmoji: "🎮", sinceDays: 1200 },
  { id: "u_hibou", username: "hibou.nocturne", displayName: "Hibou", status: "idle", rel: "friend", bio: "Je dors le jour.", sinceDays: 60 },
  { id: "u_galet", username: "galet", displayName: "Galet", status: "online", rel: "friend", keyChanged: true, bio: "Plage, kayak, appareil photo.", sinceDays: 340 },
  { id: "u_neroli", username: "neroli", displayName: "Néroli", status: "offline", rel: "friend", bio: "", sinceDays: 12 },
  { id: "u_sirocco", username: "sirocco", displayName: "Sirocco", status: "online", rel: "friend", ghost: true, bio: "Admin réseau à mes heures.", pronouns: "il", sinceDays: 500 },
  { id: "u_tilleul", username: "tilleul", displayName: "Tilleul", status: "dnd", rel: "friend", bio: "", custom: "Au travail", sinceDays: 150 },
  { id: "u_velours", username: "velours", displayName: "Velours", status: "offline", rel: "friend", bio: "", sinceDays: 800 },
  { id: "u_ondine", username: "ondine", displayName: "Ondine", status: "online", rel: "friend", bio: "Nageuse, lectrice compulsive.", pronouns: "elle", sinceDays: 260 },
  { id: "u_robot", username: "robot", displayName: "Robot", status: "online", rel: "none", bio: "Sondages et accueil.", sinceDays: 1 },
  { id: "u_cassis", username: "cassis", displayName: "Cassis", status: "online", rel: "pending_in" },
  { id: "u_marmotte", username: "brindille", displayName: "Brindille", status: "idle", rel: "pending_in" },
  { id: "u_quartz", username: "quartz", displayName: "Quartz", status: "offline", rel: "pending_out" },
  { id: "u_basilic", username: "basilic", displayName: "Basilic", status: "offline", rel: "pending_out" },
  { id: "u_ronchon", username: "ronchon", displayName: "Ronchon", status: "offline", rel: "blocked" },
  { id: "u_inconnu", username: "voyageur_42", displayName: "Voyageur", status: "online", rel: "none", bio: "" },
  { id: "u_rascasse", username: "rascasse", displayName: "Rascasse", status: "online", rel: "none", bio: "Membre du club." },
  { id: "u_pasteque", username: "pasteque", displayName: "Pastèque", status: "offline", rel: "none" },
  { id: "u_lichen", username: "lichen", displayName: "Lichen", status: "idle", rel: "none" },
  { id: "u_azur", username: "azur", displayName: "Azur", status: "online", rel: "none" },
];

/** Code de 8 caractères dérivé de la clé (ici : de l'identifiant). */
export function tagFor(id: string): string {
  const chars = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
  let h = hashString("tag:" + id);
  return Array.from({ length: 8 }, () => chars[(h = Math.imul(h ^ (h >>> 15), 2246822519) >>> 0) % 32]).join("");
}

/** Décorations portées par quelques personnes de démonstration (catalogue : lib/decor). */
const STYLES: Record<string, Omit<T.ProfileStyle, "custom">> = {
  u_brindille: { avatarFrame: "builtin:brindilles-et-os", nameplate: "builtin:regards", nameStyle: "builtin:branche-morte", profileEffect: "builtin:racines", banner: "builtin:lisiere" },
  u_opaline: { avatarFrame: "builtin:couronne-mortuaire", nameplate: "builtin:main-de-marbre", nameStyle: "builtin:epitaphe", profileEffect: "builtin:brume", banner: "builtin:ange" },
  u_pixel: { avatarFrame: "builtin:cassette", nameplate: "builtin:judas", nameStyle: "builtin:temoin", profileEffect: "builtin:neige", banner: "builtin:salon" },
  u_zephyr: { avatarFrame: "builtin:braises", nameplate: "builtin:regard-du-bouc", nameStyle: "builtin:tison", profileEffect: "builtin:fosse-aux-mains", banner: "builtin:gueule" },
  u_hibou: { avatarFrame: "builtin:ossuaire", nameplate: "builtin:grimoire", nameStyle: "builtin:rubrique", profileEffect: "builtin:fumee-et-papillons", banner: "builtin:cabinet" },
  u_ondine: { avatarFrame: "builtin:vertebres", nameplate: "builtin:oeil-mecanique", nameStyle: "builtin:acier", profileEffect: "builtin:tuyaux", banner: "builtin:nef-vertebrale" },
  u_sirocco: { avatarFrame: "builtin:seringues", nameplate: "builtin:neon-mourant", nameStyle: "builtin:dossier" },
};

export function seedMe(): T.Me {
  return {
    userId: ME_ID,
    username: "lune.dor",
    tag: tagFor(ME_ID),
    displayName: "Lune d'Or",
    avatar: blob("a_me", monogramAvatar("Lune", "lune.dor")),
    bannerColor: "#1f3b73",
    bio: "Petit coin calme et chiffré.",
    pronouns: "",
    status: "online",
    customStatus: { text: "Tout est chiffré ici", emoji: { unicode: "🔒", name: "lock" } },
    fingerprint: "7F3A 91C2 0B6E D458",
    style: { avatarFrame: "builtin:lierre-et-corbeaux", nameStyle: "builtin:feu-follet", nameplate: "builtin:lune-et-croix", custom: {} },
    createdAt: Date.now() - 600 * DAY,
  };
}

export function seedUsers(now: number): Record<string, T.User> {
  const out: Record<string, T.User> = {};
  for (const s of USER_SEEDS) {
    out[s.id] = {
      userId: s.id,
      username: s.username,
      tag: tagFor(s.id),
      homonym: USER_SEEDS.some((o) => o.id !== s.id && o.username === s.username),
      displayName: s.displayName,
      avatar: blob("a_" + s.id, monogramAvatar(s.displayName, s.username)),
      bannerColor: s.bannerColor,
      bio: s.bio ?? "",
      pronouns: s.pronouns ?? "",
      status: s.status,
      customStatus: s.custom ? { text: s.custom, emoji: s.customEmoji ? { unicode: s.customEmoji, name: "" } : undefined } : undefined,
      relationship: s.rel,
      note: s.id === "u_pixel" ? "Me doit une raclette." : "",
      since: s.rel === "friend" ? now - (s.sinceDays ?? 100) * DAY : undefined,
      official: s.official ?? true,
      recordingDetected: s.recording ?? false,
      keyChanged: s.keyChanged ?? false,
      verified: s.rel === "friend" && !s.keyChanged,
      ghost: s.ghost ?? false,
      style: { custom: {}, ...STYLES[s.id] },
    };
  }
  return out;
}

// ---------- Serveurs ----------

const ALL_PERMS = [...(T_PERMS())];
function T_PERMS(): T.Permission[] {
  return [
    "ADMINISTRATOR", "VIEW_CHANNEL", "MANAGE_CHANNELS", "MANAGE_ROLES", "MANAGE_EXPRESSIONS", "MANAGE_SERVER", "CREATE_INVITE",
    "CHANGE_NICKNAME", "MANAGE_NICKNAMES", "KICK_MEMBERS", "BAN_MEMBERS", "SEND_MESSAGES", "SEND_IN_THREADS", "CREATE_THREADS",
    "ATTACH_FILES", "ADD_REACTIONS", "USE_EXTERNAL_EMOJIS", "MENTION_EVERYONE", "MANAGE_MESSAGES", "PIN_MESSAGES", "MANAGE_THREADS",
    "READ_HISTORY", "CONNECT", "SPEAK", "VIDEO", "MUTE_MEMBERS", "DEAFEN_MEMBERS", "MOVE_MEMBERS", "PRIORITY_SPEAKER", "ALLOW_UNOFFICIAL_CLIENTS",
    "MODERATE_MEMBERS", "VIEW_AUDIT_LOG",
  ];
}
export const MEMBER_PERMS: T.Permission[] = [
  "VIEW_CHANNEL", "CREATE_INVITE", "CHANGE_NICKNAME", "SEND_MESSAGES", "SEND_IN_THREADS", "CREATE_THREADS", "ATTACH_FILES",
  "ADD_REACTIONS", "USE_EXTERNAL_EMOJIS", "READ_HISTORY", "CONNECT", "SPEAK", "VIDEO",
];

function channel(serverId: string, id: string, name: string, categoryId: string | null, position: number, extra: Partial<T.Channel> = {}): T.Channel {
  return {
    id,
    serverId,
    categoryId,
    kind: "text",
    name,
    topic: "",
    position,
    private: false,
    overwrites: [],
    ephemeralSeconds: null,
    slowmodeSeconds: 0,
    userLimit: 0,
    forum: false,
    forumTags: [],
    unread: false,
    mentionCount: 0,
    muted: false,
    mutedUntil: null,
    myPermissions: [], // calculées par le cœur simulé
    ...extra,
  };
}

function member(serverId: string, userId: string, roleIds: string[], joinedDaysAgo: number, nickname?: string): T.Member {
  return { serverId, userId, roleIds, joinedAt: Date.now() - joinedDaysAgo * DAY, nickname, timeoutUntil: null };
}

/** Bot de la démonstration : ses réponses sont dans mock.ts (`askBot`). */
export const DEMO_BOT: T.ServerBot = {
  userId: "u_robot",
  ownerId: ME_ID,
  readChannelIds: ["c_regles"],
  voice: false,
  readingIds: ["c_regles"],
  readOwn: false,
  readAll: false,
  rules: [],
  addedAt: Date.now() - 86_400_000,
  commands: [
    { kind: "slash", name: "sondage", description: "Pose une question au salon", dm: true, options: [
      { type: "string", name: "question", description: "La question", required: true, autocomplete: true },
      { type: "integer", name: "durée", description: "En heures", required: false, autocomplete: false, min: 1, max: 48 },
      { type: "user", name: "pour", description: "Une personne", required: false, autocomplete: false },
      { type: "attachment", name: "image", description: "Une image", required: false, autocomplete: false },
    ] },
    { kind: "slash", name: "accueil", description: "Message de bienvenue", dm: false, permissions: ["MANAGE_SERVER"], options: [
      { type: "subcommand", name: "activer", description: "Accueille chaque nouveau membre", required: false, autocomplete: false, options: [{ type: "channel", name: "salon", description: "Où écrire", required: true, autocomplete: false }] },
      { type: "subcommand", name: "arrêter", description: "N'accueille plus personne", required: false, autocomplete: false },
    ] },
    { kind: "slash", name: "avis", description: "Donne ton avis en privé", dm: true },
    { kind: "message", name: "Traduire", description: "", dm: true },
    { kind: "user", name: "Voir ses points", description: "", dm: true },
  ],
};

export function seedServers(): T.Server[] {
  const s1 = "s_copains";
  const s2 = "s_homelab";
  const s3 = "s_lecture";
  const s4 = "s_pixel";

  const copains: T.Server = {
    id: s1,
    name: "Les Copains d'abord",
    description: "Le serveur de la bande. On s'organise, on rigole, on partage.",
    ownerId: ME_ID,
    webhooks: [],
    bots: [DEMO_BOT],
    events: [
      { id: "v_cs", name: "Soirée CS", text: "On se retrouve à 21 h. Débutants bienvenus, on fera deux équipes.", channelId: "v_jeux", place: "", startsAt: Date.now() + 5 * 3_600_000, endsAt: null, byUserId: ME_ID, goingIds: ["u_robot"] },
      { id: "v_raclette", name: "Raclette chez Emma", text: "Chacun apporte un fromage.", channelId: null, place: "Chez Emma", startsAt: Date.now() + 4 * 86_400_000, endsAt: Date.now() + 4 * 86_400_000 + 5 * 3_600_000, byUserId: "u_robot", goingIds: [] },
    ],
    allowUnofficialClients: true,
    unread: true,
    mentionCount: 2,
    position: 0,
    myPermissions: ALL_PERMS,
    hidden: false,
    separateIdentity: false,
    muted: false,
    mutedUntil: null,
    roles: [
      { id: "r_admin", name: "Admin", color: "#e67e22", hoist: true, mentionable: false, position: 4, permissions: ["ADMINISTRATOR"] },
      { id: "r_modo", name: "Modération", color: "#2ecc71", hoist: true, mentionable: true, position: 3, permissions: ["MANAGE_MESSAGES", "KICK_MEMBERS", "MUTE_MEMBERS", "PIN_MESSAGES"] },
      { id: "r_grimpe", name: "Grimpeurs", color: "#4aa3df", hoist: true, mentionable: true, position: 2, permissions: [] },
      { id: "r_jeux", name: "Joueurs", color: "#c27cdd", hoist: false, mentionable: true, position: 1, permissions: [] },
      { id: s1, name: "@everyone", color: null, hoist: false, mentionable: false, position: 0, permissions: MEMBER_PERMS },
    ],
    categories: [
      { id: "k_accueil", serverId: s1, name: "Accueil", position: 0, collapsed: false },
      { id: "k_textes", serverId: s1, name: "Salons textuels", position: 1, collapsed: false },
      { id: "k_vocaux", serverId: s1, name: "Salons vocaux", position: 2, collapsed: false },
    ],
    channels: [
      channel(s1, "c_regles", "règles", "k_accueil", 0, { topic: "À lire avant tout." }),
      channel(s1, "c_annonces", "annonces", "k_accueil", 1, { topic: "Les infos importantes de la bande." }),
      channel(s1, "c_general", "général", "k_textes", 0, { topic: "On parle de tout, sauf de travail.", unread: true, mentionCount: 1 }),
      channel(s1, "c_medias", "médias", "k_textes", 1, { topic: "Photos, vidéos, souvenirs.", unread: true }),
      channel(s1, "c_jeux", "jeux-vidéo", "k_textes", 2, { mentionCount: 1, unread: true }),
      channel(s1, "c_secret", "chuchotements", "k_textes", 3, { topic: "Codes et infos de passage.", ephemeralSeconds: 3600, slowmodeSeconds: 10 }),
      channel(s1, "c_bureau", "bureau-admins", "k_textes", 4, { private: true }),
      channel(s1, "v_general", "Général", "k_vocaux", 0, { kind: "voice" }),
      channel(s1, "v_jeux", "Soirée jeux", "k_vocaux", 1, { kind: "voice", userLimit: 6 }),
      channel(s1, "v_afk", "Calme", "k_vocaux", 2, { kind: "voice" }),
    ],
    members: [
      member(s1, ME_ID, ["r_admin"], 600),
      member(s1, "u_robot", [], 1),
      member(s1, "u_brindille", ["r_modo", "r_grimpe"], 590),
      member(s1, "u_pixel", ["r_jeux"], 580, "Pixou"),
      member(s1, "u_zephyr", ["r_jeux"], 500),
      member(s1, "u_sirocco", ["r_modo"], 450),
      member(s1, "u_ondine", ["r_grimpe"], 300),
      member(s1, "u_mistral", [], 200),
      member(s1, "u_opaline", [], 90),
      member(s1, "u_galet", ["r_grimpe"], 320),
      member(s1, "u_hibou", [], 50),
      member(s1, "u_capucine", [], 25),
      member(s1, "u_neroli", [], 10),
      member(s1, "u_rascasse", [], 8),
      member(s1, "u_pasteque", [], 5),
    ],
    stickers: [],
    emojis: [
      { id: "e_ouf", serverId: s1, name: "ouf", image: blob("e_ouf", customEmojiImage("ouf", "ouf")), animated: false, createdBy: ME_ID },
      { id: "e_gg", serverId: s1, name: "gg", image: blob("e_gg", customEmojiImage("gg", "GG")), animated: false, createdBy: "u_pixel" },
      { id: "e_raclette", serverId: s1, name: "raclette", image: blob("e_raclette", customEmojiImage("raclette", "R")), animated: false, createdBy: "u_brindille" },
      { id: "e_plus1", serverId: s1, name: "plusun", image: blob("e_plus1", customEmojiImage("plus", "+1")), animated: false, createdBy: ME_ID },
    ],
    sounds: [
      { id: "n_plouf", serverId: s1, name: "Plouf", audio: { id: "b_plouf", url: dropUrl, mime: "audio/ogg" }, emoji: "🌊", volume: 100, createdBy: ME_ID, createdAt: Date.now() - 9 * DAY },
      { id: "n_rebond", serverId: s1, name: "Rebond raté", audio: { id: "b_rebond", url: springUrl, mime: "audio/ogg" }, emoji: "🤸", volume: 80, createdBy: "u_pixel", createdAt: Date.now() - 4 * DAY },
      { id: "n_roulement", serverId: s1, name: "Et le gagnant est…", audio: { id: "b_roulement", url: rollUrl, mime: "audio/ogg" }, emoji: "🏅", volume: 90, createdBy: "u_brindille", createdAt: Date.now() - 2 * DAY },
      { id: "n_attente", serverId: s1, name: "Pas encore arrivé", emoji: "⏳", volume: 90, createdBy: "u_brindille", createdAt: Date.now() - DAY },
    ],
  };

  const homelab: T.Server = {
    id: s2,
    name: "HomeLab",
    description: "Mon infra perso.",
    ownerId: ME_ID,
    webhooks: [],
    bots: [],
    events: [],
    allowUnofficialClients: false,
    unread: false,
    mentionCount: 0,
    position: 1,
    myPermissions: ALL_PERMS,
    hidden: false,
    separateIdentity: false,
    muted: false,
    mutedUntil: null,
    roles: [
      { id: "r_hl_admin", name: "Admin", color: "#e74c3c", hoist: true, mentionable: false, position: 1, permissions: ["ADMINISTRATOR"] },
      { id: s2, name: "@everyone", color: null, hoist: false, mentionable: false, position: 0, permissions: MEMBER_PERMS },
    ],
    categories: [
      { id: "k_infra", serverId: s2, name: "Infrastructure", position: 0, collapsed: false },
      { id: "k_suivi", serverId: s2, name: "Suivi", position: 1, collapsed: true },
    ],
    channels: [
      channel(s2, "c_machine", "machine", "k_infra", 0, { topic: "État du serveur principal." }),
      channel(s2, "c_services", "services", "k_infra", 1),
      channel(s2, "c_reseau", "réseau", "k_infra", 2),
      channel(s2, "c_sauvegardes", "sauvegardes", "k_infra", 3),
      channel(s2, "c_journal", "journal", "k_suivi", 0),
      channel(s2, "c_alertes", "alertes", "k_suivi", 1),
    ],
    members: [member(s2, ME_ID, ["r_hl_admin"], 200), member(s2, "u_sirocco", [], 150)],
    stickers: [],
    emojis: [],
    sounds: [],
  };

  const lecture: T.Server = {
    id: s3,
    name: "Club de lecture",
    description: "Un livre par mois, une soirée pour en parler.",
    ownerId: "u_ondine",
    webhooks: [],
    bots: [],
    events: [],
    allowUnofficialClients: false,
    unread: true,
    mentionCount: 0,
    position: 2,
    myPermissions: MEMBER_PERMS,
    hidden: false,
    separateIdentity: false,
    muted: false,
    mutedUntil: null,
    roles: [
      { id: "r_lec_orga", name: "Organisation", color: "#1abc9c", hoist: true, mentionable: true, position: 1, permissions: ["MANAGE_MESSAGES", "PIN_MESSAGES"] },
      { id: s3, name: "@everyone", color: null, hoist: false, mentionable: false, position: 0, permissions: MEMBER_PERMS },
    ],
    categories: [{ id: "k_lec", serverId: s3, name: "Discussions", position: 0, collapsed: false }],
    channels: [
      channel(s3, "c_lec_general", "le-livre-du-mois", "k_lec", 0, { topic: "Ce mois-ci : un roman d'aventure maritime.", unread: true }),
      channel(s3, "c_lec_reco", "recommandations", "k_lec", 1),
      channel(s3, "v_lec", "Soirée lecture", "k_lec", 2, { kind: "voice" }),
    ],
    members: [
      member(s3, "u_ondine", ["r_lec_orga"], 400),
      member(s3, ME_ID, [], 120),
      member(s3, "u_brindille", [], 100),
      member(s3, "u_lichen", [], 80),
      member(s3, "u_azur", [], 40),
    ],
    stickers: [],
    emojis: [],
    sounds: [],
  };

  const pixel: T.Server = {
    id: s4,
    name: "Studio Pixel",
    description: "Création de jeux rétro.",
    ownerId: "u_pixel",
    webhooks: [],
    bots: [],
    events: [],
    allowUnofficialClients: false,
    unread: true,
    mentionCount: 3,
    position: 3,
    myPermissions: MEMBER_PERMS,
    hidden: false,
    separateIdentity: false,
    muted: false,
    mutedUntil: null,
    roles: [{ id: s4, name: "@everyone", color: null, hoist: false, mentionable: false, position: 0, permissions: MEMBER_PERMS }],
    categories: [],
    channels: [
      channel(s4, "c_px_general", "général", null, 0, { unread: true, mentionCount: 3 }),
      channel(s4, "c_px_art", "pixel-art", null, 1),
      channel(s4, "c_px_infos", "infos", null, 2, { topic: "Ici, seule l'équipe écrit.", overwrites: [{ targetId: s4, targetKind: "role", allow: [], deny: ["SEND_MESSAGES", "ADD_REACTIONS", "CREATE_THREADS"] }] }),
      channel(s4, "v_px_equipe", "Équipe", null, 3, { kind: "voice", overwrites: [{ targetId: s4, targetKind: "role", allow: [], deny: ["CONNECT"] }] }),
    ],
    members: [member(s4, "u_pixel", [], 300), member(s4, ME_ID, [], 100), member(s4, "u_zephyr", [], 90)],
    stickers: [],
    emojis: [],
    sounds: [],
  };

  return [copains, homelab, lecture, pixel];
}

/** Journal des actions des Copains, du plus récent au plus ancien. */
export function seedAudit(): T.AuditEntry[] {
  const now = Date.now();
  const e = (min: number, userId: string, action: string, targetId?: string, targetName?: string, details: string[] = []): T.AuditEntry => ({ id: newId("o"), at: now - min * MIN, userId, action, targetId, targetName, details });
  const list = [
    e(12, "u_brindille", "message_delete", "u_mistral", "Mistral", ["Salon : #général", "3 messages"]),
    e(14, "u_brindille", "member_timeout", "u_mistral", "Mistral", ["Durée : 10 min"]),
    e(95, ME_ID, "channel_update", "c_secret", "chuchotements", ["Sujet : aucun → Codes et infos de passage.", "Messages éphémères : aucun → 1 h", "Mode lent : aucun → 10 s"]),
    e(60 * 20, ME_ID, "role_update", "r_modo", "Modération", ["Couleur : #1abc9c → #2ecc71", "Permissions accordées : Épingler des messages, Rendre les membres muets", "Permissions retirées : Bannir des membres"]),
    e(60 * 26, ME_ID, "member_roles", "u_sirocco", "Sirocco", ["Rôles ajoutés : Modération"]),
    e(60 * 50, "u_sirocco", "member_kick", "u_lichen", "Lichen"),
    e(60 * 74, "u_brindille", "emoji_create", "e_raclette", "raclette"),
    e(60 * 98, "u_pixel", "member_nickname", "u_pixel", "Pixel", ["Pseudo : aucun → Pixou"]),
    e(60 * 24 * 6, ME_ID, "channel_create", "c_bureau", "bureau-admins", ["Type : textuel", "Catégorie : Salons textuels", "Salon privé"]),
    e(60 * 24 * 7, ME_ID, "channel_delete", "c_vieux", "vieux-trucs"),
    e(60 * 24 * 40, ME_ID, "member_ban", "u_ronchon", "Ronchon", ["Raison : Messages répétés dans tous les salons"]),
    e(60 * 24 * 90, ME_ID, "server_update", undefined, undefined, ["Nom : Les Copains → Les Copains d'abord", "Icône changée"]),
  ];
  for (const [i, u] of ["u_pasteque", "u_rascasse", "u_neroli", "u_capucine", "u_hibou", "u_opaline", "u_mistral", "u_ondine"].entries()) list.push(e(60 * 24 * (100 + i * 9), ME_ID, "member_add", u));
  return list;
}

// ---------- Conversations privées ----------

export function seedDms(now: number): T.DmChannel[] {
  return [
    { id: "dm_brindille", kind: "dm", memberIds: ["u_brindille"], lastMessageAt: now - 4 * MIN, unread: false, mentionCount: 0, ephemeralSeconds: null, isRequest: false, hidden: false },
    { id: "dm_pixel", kind: "dm", memberIds: ["u_pixel"], lastMessageAt: now - 30 * MIN, unread: true, mentionCount: 2, ephemeralSeconds: null, isRequest: false, hidden: false },
    { id: "dm_groupe", kind: "group_dm", memberIds: [ME_ID, "u_brindille", "u_ondine", "u_galet"], name: "Week-end à Annecy", ownerId: ME_ID, lastMessageAt: now - 2 * HOUR, unread: false, mentionCount: 0, ephemeralSeconds: null, isRequest: false, hidden: false },
    { id: "dm_galet", kind: "dm", memberIds: ["u_galet"], lastMessageAt: now - 5 * HOUR, unread: false, mentionCount: 0, ephemeralSeconds: null, isRequest: false, hidden: false },
    { id: "dm_mistral", kind: "dm", memberIds: ["u_mistral"], lastMessageAt: now - DAY, unread: false, mentionCount: 0, ephemeralSeconds: null, isRequest: false, hidden: false },
    { id: "dm_opaline", kind: "dm", memberIds: ["u_opaline"], lastMessageAt: now - 2 * DAY, unread: false, mentionCount: 0, ephemeralSeconds: 86400, isRequest: false, hidden: false },
    { id: "dm_zephyr", kind: "dm", memberIds: ["u_zephyr"], lastMessageAt: now - 3 * DAY, unread: false, mentionCount: 0, ephemeralSeconds: null, isRequest: false, hidden: false },
    { id: "dm_sirocco", kind: "dm", memberIds: ["u_sirocco"], lastMessageAt: now - 6 * DAY, unread: false, mentionCount: 0, ephemeralSeconds: null, isRequest: false, hidden: false },
    { id: "dm_inconnu", kind: "dm", memberIds: ["u_inconnu"], lastMessageAt: now - 40 * MIN, unread: true, mentionCount: 1, ephemeralSeconds: null, isRequest: true, hidden: false },
  ];
}

// ---------- Messages ----------

let seq = 0;
export function newId(prefix = "m"): string {
  seq++;
  return `${prefix}_${Date.now().toString(36)}${seq.toString(36)}`;
}

interface MsgSpec {
  a: string; // auteur
  c?: string; // contenu
  ago: number; // minutes
  edited?: boolean;
  reply?: number; // index du message cité dans la liste
  reactions?: [string, number, boolean][]; // emoji (unicode ou c:id:name), nombre, moi
  pinned?: boolean;
  att?: T.Attachment[];
  kind?: T.MessageKind;
  call?: { dur: number | null; missed?: boolean; who?: string[] };
  mentionsMe?: boolean;
  thread?: string;
  delivery?: T.DeliveryState;
  readBy?: string[];
  expiresIn?: number; // minutes
  once?: "sealed" | "opened";
  poll?: T.Poll;
}

function emojiRef(key: string): T.EmojiRef {
  if (key.startsWith("c:")) {
    const [, id, name] = key.split(":");
    return { customId: id, name };
  }
  return { unicode: key, name: "" };
}

function build(channelId: string, now: number, specs: MsgSpec[]): T.Message[] {
  const msgs: T.Message[] = [];
  specs.forEach((s, i) => {
    const id = `${channelId}_m${i}`;
    const createdAt = now - s.ago * MIN;
    const replyTarget = s.reply !== undefined ? msgs[s.reply] : undefined;
    msgs.push({
      id,
      channelId,
      authorId: s.a,
      kind: s.kind ?? (s.call ? "call" : "default"),
      content: s.c ?? "",
      createdAt,
      editedAt: s.edited ? createdAt + 2 * MIN : undefined,
      replyTo: replyTarget
        ? { messageId: replyTarget.id, authorId: replyTarget.authorId, excerpt: replyTarget.content.slice(0, 120), deleted: false }
        : undefined,
      attachments: s.att ?? [],
      reactions: (s.reactions ?? []).map(([e, count, me]) => ({ emoji: emojiRef(e), count, me, userIds: me ? [ME_ID] : [], superIds: [] })),
      pinned: s.pinned ?? false,
      mentionsMe: s.mentionsMe ?? (s.c ?? "").includes(`<@${ME_ID}>`),
      mentionEveryone: (s.c ?? "").includes("@everyone"),
      callInfo: s.call ? { durationMs: s.call.dur, participantIds: s.call.who ?? [s.a], missed: s.call.missed ?? false } : undefined,
      threadId: s.thread,
      expiresAt: s.expiresIn ? now + s.expiresIn * MIN : undefined,
      delivery: s.delivery ?? (s.a === ME_ID ? "read" : "delivered"),
      readBy: s.readBy ?? [],
      once: s.once ?? null,
      poll: s.poll,
    });
  });
  return msgs;
}

function img(id: string, name: string, w = 800, h = 450): T.Attachment {
  return { id, name, size: 180_000 + (hashString(id) % 900_000), mime: "image/png", width: w, height: h, state: "available", progress: 1, preview: blob(id, sceneImage(id, w, h), "image/svg+xml", w, h) };
}
function file(id: string, name: string, size: number, state: T.Attachment["state"] = "available", progress = 1): T.Attachment {
  return { id, name, size, mime: name.endsWith(".pdf") ? "application/pdf" : "application/zip", state, progress };
}
function video(id: string, name: string): T.Attachment {
  return { id, name, size: 24_500_000, mime: "video/mp4", width: 1280, height: 720, durationMs: 42_000, state: "available", progress: 1, preview: blob(id + "_p", sceneImage(id, 1280, 720), "image/svg+xml", 1280, 720) };
}

/** Petit son généré (1 s) pour essayer la lecture d'un message vocal. */
function voice(id: string, name: string): T.Attachment {
  const n = 8000;
  const b = new DataView(new ArrayBuffer(44 + n));
  const txt = (o: number, s: string) => [...s].forEach((c, i) => b.setUint8(o + i, c.charCodeAt(0)));
  txt(0, "RIFF");
  b.setUint32(4, 36 + n, true);
  txt(8, "WAVEfmt ");
  b.setUint32(16, 16, true);
  b.setUint16(20, 1, true);
  b.setUint16(22, 1, true);
  b.setUint32(24, n, true);
  b.setUint32(28, n, true);
  b.setUint16(32, 1, true);
  b.setUint16(34, 8, true);
  txt(36, "data");
  b.setUint32(40, n, true);
  for (let i = 0; i < n; i++) b.setUint8(44 + i, 128 + 20 * Math.sin(i / 6) * Math.sin((i / n) * Math.PI));
  const url = URL.createObjectURL(new Blob([b.buffer], { type: "audio/wav" }));
  return { id, name, size: 44 + n, mime: "audio/wav", durationMs: 1000, state: "available", progress: 1, preview: blob(id + "_p", url, "audio/wav") };
}

const FILLER: [string, string][] = [
  ["u_pixel", "quelqu'un a testé le nouveau jeu de plateforme ?"],
  ["u_zephyr", "oui, les niveaux de glace sont incroyables"],
  ["u_brindille", "je passe mon tour, trop de boulot cette semaine"],
  ["u_sirocco", "la box a encore redémarré cette nuit, je regarde ce soir"],
  ["u_ondine", "on fait une sortie piscine dimanche ?"],
  ["u_galet", "je suis partant si c'est le matin"],
  ["u_mistral", "il pleut des cordes ici"],
  [ME_ID, "pareil, journée parfaite pour lire"],
  ["u_hibou", "bonjour à ceux qui se lèvent"],
  ["u_pixel", "j'ai fini le sprite du héros, je le poste plus tard"],
  ["u_opaline", "trop hâte de voir ça"],
  ["u_brindille", "qui ramène les cordes samedi ?"],
  [ME_ID, "moi, j'en ai deux de 60 m"],
  ["u_zephyr", "stream demain 21h, venez"],
  ["u_capucine", "coucou tout le monde"],
  ["u_sirocco", "rappel : mettez à jour l'appli, la nouvelle version corrige le son"],
];

/** Message vocal : une phrase dessinée à la main, un vrai fichier derrière. */
function vocal(id: string, durationMs: number): T.Attachment {
  const peaks = Array.from({ length: 64 }, (_, i) => Math.round(30 + 210 * Math.abs(Math.sin(i * 0.9) * Math.sin(i * 0.23 + 0.4)) * (i % 17 > 13 ? 0.15 : 1)));
  return { id, name: "message-vocal.ogg", size: 24_000, mime: "audio/ogg", state: "available", progress: 1, preview: { id: "b_" + id, url: rollUrl, mime: "audio/ogg" }, voice: { durationMs, peaks } };
}

function poll(question: string, options: [string, string[]][], o: { multi?: boolean; endsAt?: number | null; closed?: boolean } = {}): T.Poll {
  return {
    question,
    options: options.map(([text, voterIds]) => ({ text, voterIds, votes: voterIds.length })),
    multi: o.multi ?? false,
    endsAt: o.endsAt ?? null,
    closed: o.closed ?? false,
    mine: options.flatMap(([, v], i) => (v.includes(ME_ID) ? [i] : [])),
  };
}

export function seedMessages(now: number): Record<string, T.Message[]> {
  const out: Record<string, T.Message[]> = {};

  // Salon « général » : historique long pour tester le défilement infini.
  const older: MsgSpec[] = [];
  for (let i = 0; i < 90; i++) {
    const [a, c] = FILLER[i % FILLER.length];
    older.push({ a, c, ago: (6 * DAY) / MIN - i * 45 });
  }
  const general: MsgSpec[] = [
    ...older,
    { a: "u_brindille", c: "Bon, on se fait cette **sortie escalade** samedi ? Je propose la falaise du Salève.", ago: 26 * 60, thread: "t_sortie", reactions: [["👍", 4, true], ["🧗", 2, false]] },
    { a: "u_pixel", c: "partant ! je ramène le matos de sécu", ago: 26 * 60 - 3 },
    { a: "u_sirocco", c: "Rappel : les règles sont dans <#c_regles>. Merci de les relire avant d'inviter quelqu'un.", ago: 25 * 60, pinned: true },
    { a: "u_ondine", c: "J'ai mis les photos de la dernière sortie dans <#c_medias> <:ouf:e_ouf>", ago: 24 * 60 },
    { a: ME_ID, c: "Merci !! Elles sont superbes <:ouf:e_ouf>", ago: 24 * 60 - 2, reactions: [["❤️", 3, false]] },
    { a: "u_zephyr", c: "petite question technique : `declined` garde les fichiers combien de temps chez les autres ?", ago: 3 * 60 },
    { a: ME_ID, c: "Tant que le bail est valide (30 jours par défaut). Si j'appuie sur panique, la copie devient illisible partout.", ago: 3 * 60 - 1, reply: 95, edited: true },
    { a: "u_zephyr", c: "ok trop bien", ago: 3 * 60 - 1 },
    { a: "u_mistral", c: "Voici le plan du parking :\n> Parking du téléphérique, niveau -1\n> Code portail : demandez-moi en MP", ago: 2 * 60 },
    { a: "u_pixel", c: "Liste du matériel :\n- baudrier\n- chaussons\n- casque (**obligatoire**)\n- 2 dégaines minimum", ago: 100 },
    { a: "u_galet", c: "Je teste un bout de config :\n```toml\n[relais]\nurl = \"https://mon-relais.example\"\ntor = false\n```", ago: 80 },
    { a: "u_opaline", c: "attention ||le film finit mal|| 😅", ago: 60, reactions: [["😂", 2, false], ["c:e_gg:gg", 1, true]] },
    { a: "u_brindille", c: "<@u_me> tu peux confirmer l'heure de départ ?", ago: 30, mentionsMe: true },
    { a: ME_ID, c: "8h30 devant chez Pixel, on part à 8h45 *pétantes*", ago: 28, reply: 102 },
    { a: "u_hibou", c: "https://exemple.org/topo-salève", ago: 12 },
    { a: "u_ondine", c: "🔥🔥🔥", ago: 5 },
  ];
  out.c_general = build("c_general", now, general);

  out.c_regles = build("c_regles", now, [
    { a: ME_ID, c: "# Bienvenue\nQuelques règles simples :\n1. Respect et bienveillance.\n2. Pas de captures d'écran des conversations privées.\n3. On n'invite que des gens qu'on connaît en vrai.\n-# Dernière mise à jour : décembre 2026", ago: 300 * 24 * 60, pinned: true },
  ]);
  out.c_annonces = build("c_annonces", now, [
    { a: ME_ID, c: "## Nouvelle version de Declined\nPensez à mettre à jour : les versions non officielles sont bloquées par défaut sur les autres serveurs. @everyone", ago: 3 * 24 * 60 },
  ]);
  out.c_medias = build("c_medias", now, [
    { a: "u_sirocco", c: "la vidéo complète, un peu lourde", ago: 3 * 24 * 60, att: [file("at_f5", "sortie-complete.zip", 734_003_200, "waiting_peer", 0)] },
    { a: "u_ondine", c: "Photos de la sortie du mois dernier", ago: 24 * 60 + 5, att: [img("at_p1", "falaise.png"), img("at_p2", "sommet.png", 600, 800), img("at_p3", "pause.png")] },
    { a: "u_galet", c: "et la vidéo de la descente en rappel", ago: 20 * 60, att: [video("at_v1", "rappel.mp4")] },
    { a: "u_pixel", ago: 10 * 60, att: [img("at_p4", "sprite-heros.png", 512, 512)] },
  ]);
  out.c_jeux = build("c_jeux", now, [
    { a: "u_zephyr", c: "soirée jeux vendredi ? <@u_me> tu ramènes la manette ?", ago: 50, mentionsMe: true },
    { a: "u_pixel", ago: 48, poll: poll("On joue à quoi samedi dernier ?", [["Course de karts", ["u_zephyr", ME_ID, "u_ondine"]], ["Jeu de cartes", ["u_pixel"]]], { endsAt: now - 20 * MIN, closed: true }) },
    { a: "u_zephyr", ago: 40, poll: poll("Vendredi, on commence à quelle heure ?", [["19 h", ["u_pixel"]], ["20 h 30, après manger", ["u_zephyr", "u_ondine", "u_galet"]], ["21 h", []]], { endsAt: now + 23 * HOUR }) },
    { a: "u_zephyr", ago: 12, att: [vocal("at_voc1", 2500)] },
  ]);
  out.c_secret = build("c_secret", now, [
    { a: "u_brindille", c: "ce message disparaîtra dans moins d'une heure", ago: 10, expiresIn: 50 },
    { a: ME_ID, c: "parfait pour les codes du portail", ago: 8, expiresIn: 52 },
  ]);
  out.c_bureau = build("c_bureau", now, [{ a: "u_sirocco", c: "On autorise les versions non officielles ici ? Mistral utilise une version compilée à la main.", ago: 2 * 24 * 60 }]);

  // HomeLab
  out.c_machine = build("c_machine", now, [
    { a: ME_ID, c: "Relais à jour, redémarrage à 4h.", ago: 2 * 24 * 60 },
    { a: "u_sirocco", c: "Les sauvegardes chiffrées tournent bien, 3 copies.", ago: 20 * 60 },
  ]);
  out.c_services = build("c_services", now, [{ a: ME_ID, c: "**Relais** : en ligne\n**Boîte aux lettres** : en ligne\n**Tor** : désactivé", ago: 300 }]);
  out.c_reseau = build("c_reseau", now, [{ a: "u_sirocco", c: "Port 443 seulement, le reste est fermé côté box.", ago: 900 }]);
  out.c_sauvegardes = build("c_sauvegardes", now, [{ a: ME_ID, c: "Sauvegarde du 20/12 :", ago: 1500, att: [file("at_f1", "sauvegarde-2026-12-20.zip", 524_288_000)] }]);
  out.c_journal = [];
  out.c_alertes = [];

  // Club de lecture
  out.c_lec_general = build("c_lec_general", now, [
    { a: "u_ondine", c: "Pour la séance de janvier, on lit jusqu'au chapitre 12.", ago: 3 * 60, pinned: true },
    { a: "u_lichen", c: "J'ai trouvé une édition annotée, je la conseille.", ago: 2 * 60, att: [file("at_f2", "notes-chapitres-1-12.pdf", 1_240_000)] },
    { a: "u_azur", c: "le chapitre 7 est magnifique", ago: 40 },
  ]);
  out.c_lec_reco = [];

  // Studio Pixel
  out.c_px_general = build("c_px_general", now, [
    { a: "u_pixel", c: "<@u_me> tu peux relire la palette ?", ago: 90, mentionsMe: true },
    { a: "u_pixel", c: "<@u_me> et le niveau 2 aussi si t'as le temps", ago: 85, mentionsMe: true },
    { a: "u_zephyr", c: "<@u_me> on t'attend pour le test !", ago: 20, mentionsMe: true },
  ]);
  out.c_px_art = [];

  // Fil « Sortie escalade samedi »
  out.t_sortie = build("t_sortie", now, [
    { a: "u_brindille", c: "Je crée le fil pour l'organisation", ago: 26 * 60 - 5 },
    { a: "u_pixel", c: "Je peux prendre 3 personnes dans ma voiture", ago: 25 * 60 },
    { a: "u_ondine", c: "Je prends le pique-nique", ago: 24 * 60, reactions: [["🥖", 3, true]] },
  ]);

  // MP Brindille
  out.dm_brindille = build("dm_brindille", now, [
    { a: ME_ID, c: "tu viens en vocal ce soir ?", ago: 6 * 24 * 60 },
    { a: "u_brindille", c: "oui vers 21h, je finis mes révisions avant", ago: 5 * 24 * 60 + 20 },
    { a: "u_brindille", c: "au fait, tu as vu le topo que je t'ai envoyé ?", ago: 5 * 24 * 60 + 19, pinned: true },
    { a: ME_ID, c: "pas encore, je regarde demain", ago: 5 * 24 * 60 },
    { a: ME_ID, ago: 3 * 24 * 60, call: { dur: 25_000, who: [ME_ID, "u_brindille"] } },
    { a: "u_brindille", c: "voilà le topo de la falaise", ago: 2 * 24 * 60, att: [file("at_f3", "topo-saleve.pdf", 3_480_000)], pinned: true },
    { a: "u_brindille", c: "et une photo de la voie qu'on vise", ago: 2 * 24 * 60 - 1, att: [img("at_p5", "voie-6a.png", 600, 900)] },
    { a: ME_ID, c: "elle a l'air **raide** quand même", ago: 2 * 24 * 60 - 5, reactions: [["😅", 1, false]] },
    { a: "u_brindille", c: "t'inquiète, il y a des relais tous les 10 mètres", ago: 2 * 24 * 60 - 6, reply: 7 },
    { a: "u_brindille", c: "et je t'assure depuis le bas", ago: 2 * 24 * 60 - 6 },
    { a: "u_brindille", ago: 24 * 60, call: { dur: 0, missed: true, who: ["u_brindille"] }, kind: "call" },
    { a: "u_brindille", ago: 23 * 60, call: { dur: 125_000, who: ["u_brindille", ME_ID] } },
    { a: "u_brindille", c: "tu as pensé à prendre tes chaussons ?", ago: 15, edited: true },
    { a: ME_ID, c: "oui ! et j'ai racheté une corde", ago: 10, readBy: ["u_brindille"] },
    { a: ME_ID, c: "la facture si tu veux la moitié 😇", ago: 9, att: [file("at_f4", "facture-corde.pdf", 182_000, "uploading", 0.62)], delivery: "sending" },
    { a: ME_ID, c: "et ce message n'est pas parti", ago: 5, delivery: "failed" },
    { a: "u_brindille", c: "haha ok je te fais un virement", ago: 4 },
  ]);
  out.dm_pixel = build("dm_pixel", now, [
    { a: "u_pixel", c: "salut ! tu as 5 min ?", ago: 35 },
    { a: "u_pixel", c: "j'ai un souci avec mon relais, il refuse les connexions", ago: 30 },
  ]);
  out.dm_groupe = build("dm_groupe", now, [
    { a: "u_galet", kind: "system", c: "a créé le groupe.", ago: 7 * 24 * 60 },
    { a: "u_ondine", c: "J'ai réservé le gîte pour 4 !", ago: 5 * 60, reactions: [["🎉", 3, true]] },
    { a: "u_galet", c: "Je m'occupe du kayak", ago: 3 * 60 },
    { a: "u_brindille", c: "trop bien, il faut que je trouve un sac étanche", ago: 2 * 60 },
  ]);
  out.dm_galet = build("dm_galet", now, [
    { a: "u_galet", c: "tu as reçu mes photos du lac ?", ago: 5 * 60 },
  ]);
  out.dm_mistral = build("dm_mistral", now, [{ a: "u_mistral", c: "j'ai compilé l'appli moi-même, ça marche nickel", ago: 24 * 60 }]);
  out.dm_opaline = build("dm_opaline", now, [{ a: "u_opaline", c: "voici le croquis, il disparaîtra demain", ago: 60, expiresIn: 23 * 60, att: [img("at_p6", "croquis.png", 700, 500)] }]);
  out.dm_zephyr = build("dm_zephyr", now, [{ a: "u_zephyr", c: "gg pour hier soir !", ago: 3 * 24 * 60 }]);
  out.dm_sirocco = build("dm_sirocco", now, [
    { a: "u_sirocco", c: "j'ai ouvert le port sur la box, seulement le 443", ago: 6 * 24 * 60 },
    { a: ME_ID, c: "le code du portail est 4471", ago: 6 * 24 * 60 - 3, once: "opened" },
    { a: ME_ID, c: "et celui de l'alarme : 90 12", ago: 6 * 24 * 60 - 4, once: "sealed" },
    { a: "u_sirocco", c: "bien reçu, voici le plan du local", ago: 6 * 24 * 60 - 9 },
    { a: "u_sirocco", c: "Le **double des clés** est sous la jardinière de gauche.", ago: 6 * 24 * 60 - 10, once: "sealed", att: [img("at_once", "plan-du-local.png", 900, 560)] },
    { a: "u_sirocco", c: "", ago: 6 * 24 * 60 - 11, once: "sealed", att: [voice("at_vocal", "message-vocal.wav")] },
    { a: "u_sirocco", c: "ancien code wifi", ago: 6 * 24 * 60 - 12, once: "opened" },
  ]);
  out.dm_inconnu = build("dm_inconnu", now, [{ a: "u_inconnu", c: "Bonjour ! On s'est croisés au club de lecture, je peux t'ajouter ?", ago: 40 }]);
  return out;
}

export function seedThreads(now: number): T.Thread[] {
  return [
    { id: "t_sortie", parentChannelId: "c_general", rootMessageId: "c_general_m90", name: "Sortie escalade samedi", ownerId: "u_brindille", archived: false, messageCount: 3, memberIds: ["u_brindille", "u_pixel", "u_ondine", ME_ID], lastMessageAt: now - 24 * HOUR, createdAt: now - 26 * HOUR },
    { id: "t_vieux", parentChannelId: "c_general", rootMessageId: "c_general_m10", name: "Idées de cadeau pour Hibou", ownerId: "u_ondine", archived: true, messageCount: 12, memberIds: ["u_ondine", ME_ID], lastMessageAt: now - 30 * DAY, createdAt: now - 32 * DAY },
  ];
}

export function seedVoice(now: number): Record<string, T.VoiceState[]> {
  const vs = (userId: string, channelId: string, p: Partial<T.VoiceState> = {}): T.VoiceState => ({
    userId,
    channelId,
    selfMute: false,
    selfDeaf: false,
    serverMute: false,
    serverDeaf: false,
    video: false,
    streaming: false,
    speaking: false,
    joinedAt: now - 4 * HOUR - 35 * MIN,
    directUnavailable: false,
    whisperingToMe: false,
    ...p,
  });
  return {
    v_general: [
      vs("u_zephyr", "v_general", { streaming: true, video: true, speaking: true }),
      vs("u_pixel", "v_general", { selfMute: true, selfDeaf: true }),
      vs("u_sirocco", "v_general", { video: true }),
      vs("u_ondine", "v_general", { directUnavailable: true }),
    ],
    v_jeux: [],
    v_afk: [],
    v_lec: [vs("u_lichen", "v_lec", { joinedAt: now - 20 * MIN })],
  };
}

export { MIN, HOUR, DAY };
