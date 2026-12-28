// État global alimenté par le cœur (Backend) : données + événements poussés.
import { bursts } from "./bursts.svelte";
import { isPhone } from "../util/platform";
import type { Backend } from "../api/backend";
import type * as T from "../api/types";
import { createBackend } from "../api";
import { avatarOf, monogramAvatar } from "../util/avatar";
import { ui } from "./ui.svelte";
import { nav } from "./nav.svelte";
import { onboarding } from "./onboarding.svelte";
import { onDoor, onFriendRequest, onMessageForChime } from "./chime";
import { cues } from "./cues.svelte";
import { mySounds } from "./mySounds.svelte";
import { myStickers } from "./myStickers.svelte";
import { drafts } from "./drafts";

export interface ChannelMessages {
  messages: T.Message[];
  hasMoreBefore: boolean;
  /** On lit un vieux passage : il manque la suite, donc rien de neuf ne s'ajoute au bout. */
  hasMoreAfter: boolean;
  loading: boolean;
  loadingOlder: boolean;
  loadingNewer: boolean;
  /** Messages ajoutés au bout depuis l'ouverture (la liste descend alors, si on était en bas). */
  arrivals: number;
  error: string | null;
  loaded: boolean;
  /** Identifiant du premier message non lu à l'ouverture (séparateur « Nouveaux messages »). */
  unreadFromId: string | null;
}

export const PAGE = 50;

/** Même ordre que le cœur (channel_log.rs) : date, puis identifiant. */
const order = (a: T.Message, b: T.Message) => a.createdAt - b.createdAt || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

type MessageEvent = Extract<T.CoreEvent, { type: "message.created" | "message.updated" | "message.deleted" }>;

/** Message affiché comme accusé de lecture/erreur réseau lisible. */
export function errorText(e: unknown): string {
  const code = e instanceof Error ? e.message : String(e);
  const map: Record<string, string> = {
    invite_invalid: "Ce code d'invitation n'est pas valide.",
    invite_expired: "Ce code d'invitation a expiré.",
    invite_used: "Ce code d'invitation a déjà servi.",
    invite_dead: "Ce code ne marche plus. Demandes-en un nouveau.",
    invite_banned: "Tu as été banni de ce serveur.",
    invite_mine: "C'est ton propre code. Donne-le à la personne que tu veux inviter.",
    invite_again: "Tu as déjà utilisé ce code. Pour refaire une demande, il en faut un nouveau.",
    not_official: "Cette copie de l'appli n'est pas acceptée ici.",
    blocked: "Cette personne n'est pas joignable.",
    peer_unreachable: "Impossible de joindre cette personne pour l'instant. Vérifiez que Declined est ouvert et déverrouillé chez vous deux, puis réessaie.",
    invite_local: "Ce code ne marche que sur le même réseau : la personne qui l'a créé n'a pas de relais. Fais l'inverse : crée un code et envoie-le-lui.",
    offline: "Tu es hors ligne. Réessaie une fois la connexion revenue.",
    invalid_code: "Ce code d'invitation n'est pas valide.",
    expired_code: "Ce code d'invitation a expiré.",
    wrong_password: "Mot de passe incorrect.",
    unknown_user: "Personne introuvable.",
    same_password: "Choisis un autre mot de passe.",
    wrong_code: "Code incorrect.",
    bridges_missing: "Il manque encore le programme ou les ponts pour cacher Tor.",
    retry_later: "Trop d'essais. Attends un peu avant de recommencer.",
  };
  if (map[code]) return map[code];
  // Le cœur renvoie soit un code, soit une phrase française à afficher telle quelle.
  if (/\s/.test(code) && !/^\w*Error\b/.test(code)) return code;
  return "Une erreur est survenue. Réessaie dans un instant.";
}

/** Largeur des colonnes, avis déjà lus… : seules traces que l'interface garde hors du coffre. */
function forgetPreferences() {
  for (const k of Object.keys(localStorage)) if (k.startsWith("declined.")) localStorage.removeItem(k);
}

class CoreStore {
  backend!: Backend;
  ready = $state(false);
  loadError = $state<string | null>(null);
  appState = $state<T.AppState | null>(null);
  me = $state<T.Me | null>(null);
  users = $state<Record<T.Id, T.User>>({});
  dms = $state<T.DmChannel[]>([]);
  servers = $state<T.Server[]>([]);
  folders = $state<T.ServerFolder[]>([]);
  threads = $state<Record<T.Id, T.Thread>>({});
  channels = $state<Record<T.Id, ChannelMessages>>({});
  typing = $state<Record<T.Id, Record<T.Id, number>>>({});
  voice = $state<Record<T.Id, T.VoiceState[]>>({});
  call = $state<T.CallSession | null>(null);
  settings = $state<T.Settings | null>(null);
  /** Le programme de l'équipe Tor est-il dans cette copie ? Sans lui, Tor marche mais se reconnaît, quel que soit le réglage. */
  canHideTor = $state(true);
  hidesTor = $derived(!!this.settings?.hideTor && this.canHideTor);
  security = $state<T.SecurityStatus | null>(null);
  protection = $state<T.Protection | null>(null);
  devices = $state<T.DeviceView[]>([]);
  /** Ajout d'un appareil en cours, sur celui qui montre le code ou sur celui qui le lit. */
  link = $state<T.LinkState | null>(null);
  /** Appareil principal du compte : lui seul ajoute des amis, des serveurs et des appareils. */
  isMain = $derived(this.devices.find((d) => d.this)?.main ?? true);
  tor = $state<T.TorStatus>({ status: "off", error: null });
  /** Tout vient d'être effacé après trop de mots de passe faux : dit une fois sur l'écran d'accueil. */
  wiped = $state(false);
  /** Tor vient d'être activé : on propose, une fois, de cacher aussi son usage. */
  torHint = $state(false);
  /** Envois en préparation et dernier signe d'un fichier en route : le verrouillage automatique attend. */
  sending = 0;
  transferAt = 0;
  connection = $state<T.ConnectionState>("connecting");
  /** Horloge partagée (minuteurs vocaux, éphémères, « en train d'écrire ») : une seule minuterie pour toute l'appli. */
  now = $state(Date.now());
  private threadsLoaded = new Set<T.Id>();

  /** Clé USB et attente après des erreurs : relus par l'écran de verrouillage. */
  async refreshAppState() {
    const s = await this.backend.getAppState().catch(() => null);
    if (s && this.appState && s.phase === this.appState.phase) this.appState = s;
  }

  async init() {
    try {
      this.backend = await createBackend();
      this.backend.subscribe((e) => this.handle(e));
      this.appState = await this.backend.getAppState();
      // Filet de sécurité : une action refusée par le cœur est toujours dite à l'écran.
      window.addEventListener("unhandledrejection", (e) => {
        if (typeof e.reason !== "string" && !(e.reason instanceof Error)) return;
        ui.toast("error", errorText(e.reason));
      });
      setInterval(() => (this.now = Date.now()), 1000);
      if (this.appState.phase === "locked" && !this.appState.asksPassword) {
        // Ouverture sans mot de passe. En cas d'échec (autre compte Windows, clé USB absente), l'écran habituel.
        await this.backend.autoUnlock().catch(() => {});
        this.appState = await this.backend.getAppState();
      }
      if (this.appState.phase === "unlocked") await this.load();
    } catch (e) {
      this.loadError = errorText(e);
    }
  }

  /** Charge tout le contenu une fois le coffre ouvert. */
  private loading: Promise<void> | null = null;
  /** Ce qui arrive pendant le chargement est rejoué ensuite : les listes demandées juste avant l'effaceraient. */
  private late: T.CoreEvent[] = [];
  load(): Promise<void> {
    this.loading ??= this.loadAll().finally(() => {
      this.loading = null;
      for (const e of this.late.splice(0)) if (this.ready) this.handle(e);
    });
    return this.loading;
  }
  private async loadAll() {
    this.loadError = null;
    try {
      const [me, users, dms, servers, folders, voice, settings, security, connection, protection, tor, devices] = await Promise.all([
        this.backend.getMe(),
        this.backend.listUsers(),
        this.backend.listDms(),
        this.backend.listServers(),
        this.backend.getServerFolders(),
        this.backend.getVoiceStates(),
        this.backend.getSettings(),
        this.backend.getSecurityStatus(),
        this.backend.getConnectionState(),
        this.backend.getProtection(),
        this.backend.torStatus(),
        this.backend.listDevices(),
      ]);
      this.me = me;
      this.users = Object.fromEntries(users.map((u) => [u.userId, u]));
      this.dms = dms;
      this.servers = servers;
      this.folders = folders;
      this.voice = voice;
      this.settings = settings;
      this.security = security;
      this.connection = connection;
      this.protection = protection;
      this.tor = tor;
      this.devices = devices;
      this.canHideTor = await this.backend.torBridges().then((b) => b.program, () => true);
      // Compte tout neuf : aucune trace d'un usage précédent ne doit rester dans les préférences de la fenêtre.
      if (Date.now() - me.createdAt < 60_000) forgetPreferences();
      this.pruneNav();
      await cues.load().catch(() => {}); // avant le son d'ouverture
      await mySounds.load().catch(() => {});
      if (!this.ready) {
        onDoor(true);
        ui.micMuted = settings.micMuted;
        ui.deafened = settings.deafened;
        if (!settings.setupDone) onboarding.active = true; // fermée avant la fin du premier lancement
      }
      // Page rechargée en plein appel : le moteur du son est perdu, on raccroche au lieu d'y rester sans bouton.
      if (!this.call && Object.values(voice).some((l) => l.some((s) => s.userId === me.userId))) void this.backend.leaveVoice().catch(() => {});
      this.ready = true;
    } catch (e) {
      this.loadError = errorText(e);
    }
  }

  /** Téléphone revenu à l'écran : la page dormait et n'a rien reçu. Tout est relu, sans repasser par un écran vide. */
  async resync() {
    if (!this.ready) return;
    const shown = nav.channelId;
    for (const id of Object.keys(this.channels)) if (id !== shown) delete this.channels[id];
    await this.load();
    const ch = shown ? this.channels[shown] : undefined;
    if (shown && ch?.loaded && !ch.hasMoreAfter) await this.toPresent(shown);
  }

  /**
   * Téléphone : la page repart de zéro. Vider les variables ne suffit pas, le moteur d'affichage garde des morceaux de ce
   * qui était à l'écran (mesuré), et l'appli reste ouverte des jours. Pas pendant qu'on tape le mot de passe.
   */
  private fresh() {
    if (this.ready || this.loading) return;
    if ([...document.querySelectorAll("input")].some((i) => i.value)) return void setTimeout(() => this.fresh(), 5000);
    location.reload();
  }

  /** Coffre verrouillé ou effacé : plus rien de lisible ne reste en mémoire côté interface. */
  private clear() {
    this.ready = false;
    cues.clear();
    mySounds.clear();
    void import("./bots.svelte").then(({ bots }) => bots.clear());
    myStickers.clear();
    void this.backend.journal({ on: false }).catch(() => {}); // le journal ne survit pas au verrouillage
    this.me = null;
    this.devices = [];
    this.link = null;
    this.users = {};
    this.dms = [];
    this.servers = [];
    this.folders = [];
    this.threads = {};
    this.threadsLoaded.clear();
    this.channels = {};
    this.typing = {};
    this.voice = {};
    this.call = null;
    this.security = null;
    this.protection = null;
    onboarding.review = false;
    ui.reset();
    nav.reset();
    drafts.clear();
    this.pages.clear();
  }

  /** Réglages rendus par le cœur. */
  adopt(next: T.Settings, before = this.settings) {
    if (next.torEnabled && !before?.torEnabled && !next.hideTor) this.torHint = true;
    if (!next.torEnabled) this.torHint = false;
    // Le cœur rend la liste sans interroger les relais : l'état déjà mesuré reste affiché.
    next.relays = next.relays.map((r) => before?.relays.find((o) => o.url === r.url) ?? r);
    this.settings = next;
  }

  async refreshProtection() {
    this.protection = await this.backend.getProtection();
  }

  /** Conversations cachées ouvertes, refermées ou modifiées : ce qui n'est plus visible quitte aussi la mémoire de l'interface. */
  private async reloadHidden() {
    const [dms, servers, folders, protection] = await Promise.all([this.backend.listDms(), this.backend.listServers(), this.backend.getServerFolders(), this.backend.getProtection()]);
    if (!this.ready) return;
    this.dms = dms;
    this.servers = servers;
    this.folders = folders;
    this.protection = protection;
    const visible = (id: T.Id) => !!this.dm(id) || !!this.serverOfChannel(id);
    for (const id of Object.keys(this.channels)) if (!visible(id)) delete this.channels[id];
    drafts.prune(visible);
    for (const t of Object.values(this.threads)) {
      if (visible(t.parentChannelId)) continue;
      this.threadsLoaded.delete(t.parentChannelId);
      delete this.threads[t.id];
    }
    this.pruneNav();
  }
  private pruneNav() {
    nav.prune((r) => (r.view === "dm" ? !!this.dm(r.dmId) : r.view === "server" ? !!this.server(r.serverId) : true));
  }

  /** Enregistre un réglage : appliqué tout de suite, annulé si le cœur refuse. */
  /** Tous mes relais ne répondent qu'à travers Tor. */
  get onlyThroughTor(): boolean {
    const r = this.settings?.relays ?? [];
    return r.length > 0 && r.every((x) => /^https?:\/\/[a-z2-7]{56}\.onion(\/|$)/.test(x.url));
  }

  async setSettings(patch: Partial<T.Settings>) {
    if (!this.settings) return;
    const before = $state.snapshot(this.settings) as T.Settings;
    Object.assign(this.settings, patch);
    try {
      this.adopt(await this.backend.updateSettings({ patch }), before);
    } catch (e) {
      this.settings = before;
      ui.toast("error", errorText(e));
    }
  }

  // ---------- Événements ----------
  handle(e: T.CoreEvent) {
    if (this.loading && e.type !== "app.phase" && e.type !== "toast" && e.type !== "device.link") return void this.late.push(e);
    switch (e.type) {
      case "app.phase":
        if (this.appState) this.appState.phase = e.phase;
        if (e.phase === "unlocked") void this.load();
        else {
          const shown = this.ready;
          if (e.phase === "locked" && shown) onDoor(false);
          this.clear();
          if (isPhone && shown) setTimeout(() => this.fresh(), document.hidden ? 0 : 1500); // le temps du son
          // Effacement d'urgence : les réglages partent aussi. Verrouillage : seule l'apparence reste.
          if (e.phase === "no_vault") this.settings = null;
          else if (this.settings) this.settings.relays = [];
          if (e.phase === "no_vault") forgetPreferences();
          void this.refreshAppState();
        }
        break;
      case "me.updated":
        this.me = e.me;
        break;
      case "user.updated":
        if (this.ready && e.user.relationship === "pending_in" && this.users[e.user.userId]?.relationship !== "pending_in") onFriendRequest();
        this.users[e.user.userId] = e.user;
        break;
      case "dm.updated": {
        const i = this.dms.findIndex((d) => d.id === e.dm.id);
        if (i >= 0) this.dms[i] = e.dm;
        else this.dms.unshift(e.dm);
        this.ensureUsers(e.dm.memberIds);
        break;
      }
      case "dm.removed":
        this.dms = this.dms.filter((d) => d.id !== e.dmId);
        break;
      case "server.updated": {
        const i = this.servers.findIndex((s) => s.id === e.server.id);
        // Les fils d'un salon supprimé, ou que je ne vois plus, partent avec lui.
        const gone = new Set(this.servers[i]?.channels.map((c) => c.id));
        for (const c of e.server.channels) gone.delete(c.id);
        for (const t of Object.values(this.threads)) if (gone.has(t.parentChannelId)) delete this.threads[t.id];
        if (i >= 0) this.servers[i] = e.server;
        else this.servers.push(e.server);
        this.ensureUsers(e.server.members.map((m) => m.userId));
        break;
      }
      case "server.removed":
        this.servers = this.servers.filter((s) => s.id !== e.serverId);
        break;
      case "thread.updated":
        this.threads[e.thread.id] = e.thread;
        break;
      case "thread.removed":
        if (nav.openThread === e.threadId) nav.openThread = null;
        delete this.threads[e.threadId];
        break;
      case "message.created": {
        this.applyMessage(e);
        const t = this.typing[e.message.channelId];
        if (t) delete t[e.message.authorId];
        this.ensureUsers([e.message.authorId]);
        // Un message de service (épinglé, fil, arrivée) ne sonne pas.
        if (e.message.kind === "default" || e.message.kind === "call") onMessageForChime(e.message);
        break;
      }
      case "message.updated":
      case "message.deleted":
        this.applyMessage(e);
        break;
      case "typing":
        if (!this.typing[e.channelId]) this.typing[e.channelId] = {};
        this.typing[e.channelId][e.userId] = e.until;
        break;
      case "voice.updated":
        this.voice[e.channelId] = e.states;
        break;
      case "call.updated":
        // La position d'un film date de maintenant.
        if (e.call?.film) e.call.film.receivedAt = performance.now();
        this.call = e.call;
        break;
      case "call.incoming":
        // Affiché par components/call/CallHost (carte d'appel entrant et sonnerie).
        break;
      case "transfer.progress":
        this.transferAt = Date.now();
        for (const ch of Object.values(this.channels)) {
          for (const m of ch.messages) {
            const a = m.attachments.find((x) => x.id === e.attachmentId);
            if (a) {
              a.progress = e.progress;
              a.state = e.state;
            }
          }
        }
        break;
      case "tor.status":
        this.tor = { status: e.status, error: e.error };
        break;
      case "hidden.changed":
        void this.reloadHidden().catch((err) => ui.toast("error", errorText(err)));
        break;
      case "devices.changed":
        void this.backend.listDevices().then((d) => this.ready && (this.devices = d), () => {});
        break;
      case "device.link":
        this.link = e.link;
        break;
      case "settings.changed":
        void this.backend.getSettings().then((s) => this.ready && (this.settings = s), () => {});
        break;
      case "security.updated":
        this.security = e.status;
        break;
      case "bot.answer":
        void import("./bots.svelte").then(({ bots }) => bots.answer(e));
        break;
      case "toast":
        ui.toast(e.level, e.text);
        break;
      case "connection":
        this.connection = e.state;
        break;
    }
  }

  /** Un nouvel arrivant peut être cité avant que sa fiche soit poussée : on la demande. */
  private asked = new Set<T.Id>();
  private ensureUsers(ids: T.Id[]) {
    for (const id of ids) {
      if (this.isMe(id) || this.users[id] || this.asked.has(id)) continue;
      this.asked.add(id);
      this.backend
        .getUser({ userId: id })
        .then((u) => {
          this.users[u.userId] ??= u;
        })
        .catch(() => {})
        .finally(() => this.asked.delete(id));
    }
  }

  // ---------- Lecture ----------
  user(id: T.Id): T.User | undefined {
    return this.users[id];
  }

  isMe(id: T.Id) {
    return id === this.me?.userId;
  }

  /** Nom affiché : surnom de serveur > nom d'affichage > identifiant. */
  displayName(userId: T.Id, serverId?: T.Id | null): string {
    if (this.isMe(userId)) {
      const nick = serverId ? this.member(serverId, userId)?.nickname : undefined;
      return nick || this.me?.displayName || this.me?.username || "Moi";
    }
    const nick = serverId ? this.member(serverId, userId)?.nickname : undefined;
    const u = this.users[userId];
    return nick || u?.displayName || u?.username || "Utilisateur inconnu";
  }

  /** Moi, dans un serveur où j'ai une identité séparée : ni ma photo ni mes décorations ne m'y représentent. */
  asPersona(userId: T.Id, serverId?: T.Id | null): boolean {
    return this.isMe(userId) && !!this.server(serverId)?.separateIdentity;
  }

  avatarUrl(userId: T.Id, serverId?: T.Id | null): string | undefined {
    if (this.asPersona(userId, serverId)) return monogramAvatar(this.displayName(userId, serverId));
    // Photo propre à ce serveur.
    const own = serverId ? this.member(serverId, userId)?.avatar?.url : undefined;
    if (own) return own;
    if (this.isMe(userId)) return avatarOf(this.me);
    return avatarOf(this.users[userId]);
  }

  status(userId: T.Id): T.Status {
    if (this.isMe(userId)) return this.me?.status === "invisible" ? "offline" : (this.me?.status ?? "online");
    return this.users[userId]?.status ?? "offline";
  }

  server(id: T.Id | null | undefined): T.Server | undefined {
    return id ? this.servers.find((s) => s.id === id) : undefined;
  }

  member(serverId: T.Id, userId: T.Id): T.Member | undefined {
    return this.server(serverId)?.members.find((m) => m.userId === userId);
  }

  /** Fin de l'exclusion temporaire en cours, sinon null. */
  timeoutUntil(serverId: T.Id | null | undefined, userId: T.Id): T.Millis | null {
    const t = serverId ? this.member(serverId, userId)?.timeoutUntil : null;
    return t && t > this.now ? t : null;
  }

  /** Rôles d'un membre, du plus haut au plus bas. */
  memberRoles(serverId: T.Id, userId: T.Id): T.Role[] {
    const s = this.server(serverId);
    const m = s?.members.find((x) => x.userId === userId);
    if (!s || !m) return [];
    return s.roles.filter((r) => m.roleIds.includes(r.id)).sort((a, b) => b.position - a.position);
  }

  /** Couleur du nom : couleur du rôle coloré le plus haut. */
  roleColor(serverId: T.Id | null | undefined, userId: T.Id): string | null {
    if (!serverId) return null;
    return this.memberRoles(serverId, userId).find((r) => r.color)?.color ?? null;
  }
  /** Seconde couleur du même rôle, s'il est en dégradé. */
  roleColor2(serverId: T.Id | null | undefined, userId: T.Id): string | null {
    if (!serverId) return null;
    return this.memberRoles(serverId, userId).find((r) => r.color)?.color2 ?? null;
  }

  dm(id: T.Id | null | undefined): T.DmChannel | undefined {
    return id ? this.dms.find((d) => d.id === id) : undefined;
  }

  channel(id: T.Id | null | undefined): T.Channel | undefined {
    if (!id) return undefined;
    for (const s of this.servers) {
      const c = s.channels.find((x) => x.id === id);
      if (c) return c;
    }
    return undefined;
  }

  /** Un fil a les règles de son salon. */
  parentOf(channelId: T.Id): T.Id {
    return this.threads[channelId]?.parentChannelId ?? channelId;
  }

  serverOfChannel(channelId: T.Id): T.Server | undefined {
    const th = this.threads[channelId];
    const id = th ? th.parentChannelId : channelId;
    return this.servers.find((s) => s.channels.some((c) => c.id === id));
  }

  dmTitle(dm: T.DmChannel): string {
    if (dm.kind === "group_dm") {
      if (dm.name) return dm.name;
      return dm.memberIds
        .filter((id) => !this.isMe(id))
        .map((id) => this.displayName(id))
        .join(", ");
    }
    return this.displayName(dm.memberIds[0]);
  }

  dmOther(dm: T.DmChannel): T.User | undefined {
    return dm.kind === "dm" ? this.users[dm.memberIds[0]] : undefined;
  }

  /** Mes droits pour tout le serveur. Dans un salon, c'est `canIn` : ses exceptions peuvent tout changer. */
  can(serverId: T.Id | null | undefined, perm: T.Permission): boolean {
    const s = this.server(serverId);
    if (!s) return true;
    if (perm !== "VIEW_CHANNEL" && perm !== "READ_HISTORY" && this.me && this.timeoutUntil(s.id, this.me.userId)) return false;
    return s.myPermissions.includes("ADMINISTRATOR") || s.myPermissions.includes(perm);
  }

  /** Mes droits là où j'écris : un salon (avec ses exceptions), un fil (ceux de son salon), une conversation privée. */
  canIn(channelId: T.Id | null | undefined, perm: T.Permission): boolean {
    const th = channelId ? this.threads[channelId] : undefined;
    const c = this.channel(th ? th.parentChannelId : channelId);
    if (!c) return !!this.dm(channelId);
    if (perm !== "VIEW_CHANNEL" && perm !== "READ_HISTORY" && this.me && this.timeoutUntil(c.serverId, this.me.userId)) return false;
    return c.myPermissions.includes(th && perm === "SEND_MESSAGES" ? "SEND_IN_THREADS" : perm);
  }

  typingUsers(channelId: T.Id): T.Id[] {
    const t = this.typing[channelId];
    if (!t) return [];
    return Object.entries(t)
      .filter(([id, until]) => until > this.now && !this.isMe(id))
      .map(([id]) => id);
  }

  // ---------- Messages ----------
  ensureChannel(channelId: T.Id): ChannelMessages {
    // Attention : « a[k] ??= v » renverrait l'objet brut, pas le proxy réactif.
    if (!this.channels[channelId]) this.channels[channelId] = {
      messages: [],
      hasMoreBefore: true,
      hasMoreAfter: false,
      loading: false,
      loadingOlder: false,
      loadingNewer: false,
      arrivals: 0,
      error: null,
      loaded: false,
      unreadFromId: null,
    };
    return this.channels[channelId];
  }

  /** Pages demandées par conversation. `turn` change quand la liste est remplacée : une page d'avant ne s'y ajoute plus. */
  private pages = new Map<T.Id, { running: number; turn: number; late: MessageEvent[] }>();

  /** Demande une page. Ce qui arrive entre-temps est rejoué ensuite : ni oublié, ni écrasé par la page. */
  private async page(channelId: T.Id, ask: () => Promise<T.MessagePage>, apply: (ch: ChannelMessages, p: T.MessagePage) => void, replace = false): Promise<boolean> {
    const w = this.pages.get(channelId) ?? { running: 0, turn: 0, late: [] };
    this.pages.set(channelId, w);
    if (replace) w.turn++;
    const turn = w.turn;
    w.running++;
    try {
      const p = await ask();
      const ch = this.channels[channelId];
      if (!ch || w.turn !== turn || this.pages.get(channelId) !== w) return false;
      apply(ch, p);
      return true;
    } finally {
      w.running--;
      if (!w.running && this.pages.get(channelId) === w) for (const e of w.late.splice(0)) this.applyMessage(e);
    }
  }

  private applyMessage(e: MessageEvent) {
    const channelId = e.type === "message.deleted" ? e.channelId : e.message.channelId;
    const w = this.pages.get(channelId);
    if (w?.running) return void w.late.push(e);
    const ch = this.channels[channelId];
    if (!ch?.loaded) return;
    if (e.type === "message.created") this.place(ch, e.message);
    else if (e.type === "message.deleted") ch.messages = ch.messages.filter((m) => m.id !== e.messageId);
    else {
      const i = ch.messages.findIndex((m) => m.id === e.message.id);
      if (i >= 0) {
        bursts.changed(ch.messages[i], e.message);
        ch.messages[i] = e.message;
      }
    }
  }

  /** Range un message à sa place ; hors de la partie chargée, il viendra avec sa page. */
  private place(ch: ChannelMessages, m: T.Message) {
    const list = ch.messages;
    if (list.some((x) => x.id === m.id)) return;
    let i = list.length;
    while (i > 0 && order(list[i - 1], m) > 0) i--;
    if (i === list.length && ch.hasMoreAfter) return;
    if (i === 0 && list.length && ch.hasMoreBefore) return;
    if (i === list.length) ch.arrivals++;
    list.splice(i, 0, m);
  }

  /** Message que je viens d'envoyer : l'événement du cœur peut arriver avant ou après. Ramène au présent. */
  async sent(m: T.Message) {
    const ch = this.channels[m.channelId];
    if (!ch) return;
    if (ch.hasMoreAfter) {
      await this.toPresent(m.channelId);
      ch.arrivals++;
    } else this.applyMessage({ type: "message.created", message: m });
    ch.unreadFromId = null;
  }

  /** Premier message des autres après le dernier message lu. */
  private firstUnread(channelId: T.Id): T.Id | null {
    const c = this.dm(channelId) ?? this.channel(channelId);
    const ch = this.channels[channelId];
    if (!c?.unread || !ch) return null;
    const i = c.lastReadMessageId ? ch.messages.findIndex((m) => m.id === c.lastReadMessageId) : -1;
    // Repère plus ancien que la page chargée (i = -1) : tout ce qui est affiché est nouveau.
    return ch.messages.slice(i + 1).find((m) => !this.isMe(m.authorId) && (m.kind === "default" || m.kind === "call"))?.id ?? null;
  }

  async loadMessages(channelId: T.Id) {
    const ch = this.ensureChannel(channelId);
    if (ch.loading) return;
    if (ch.loaded && !ch.hasMoreAfter) {
      ch.unreadFromId = this.firstUnread(channelId) ?? ch.unreadFromId;
      return;
    }
    await this.toPresent(channelId);
  }

  private show(ch: ChannelMessages, p: T.MessagePage) {
    ch.messages = p.messages;
    ch.hasMoreBefore = p.hasMoreBefore;
    ch.hasMoreAfter = p.hasMoreAfter;
    ch.loaded = true;
    ch.error = null;
  }

  /** Les derniers messages, à la place du passage affiché. */
  async toPresent(channelId: T.Id) {
    const ch = this.ensureChannel(channelId);
    ch.loading = true;
    ch.error = null;
    try {
      await this.page(
        channelId,
        () => this.backend.listMessages({ channelId, limit: PAGE }),
        (c, p) => {
          this.show(c, p);
          c.unreadFromId = this.firstUnread(channelId);
        },
        true,
      );
    } catch (e) {
      if (ch.loaded) ui.toast("error", errorText(e));
      else ch.error = errorText(e);
    } finally {
      ch.loading = false;
    }
  }

  /** Le passage autour d'un vieux message. Faux : il n'existe plus, et ce sont les derniers messages qui s'affichent. */
  async loadAround(channelId: T.Id, messageId: T.Id): Promise<boolean> {
    this.ensureChannel(channelId);
    let found = true;
    await this.page(
      channelId,
      () => this.backend.getMessagesAround({ channelId, messageId, limit: PAGE }),
      (c, p) => {
        this.show(c, p);
        found = p.messages.some((m) => m.id === messageId);
      },
      true,
    );
    return found;
  }

  async reloadMessages(channelId: T.Id) {
    const ch = this.ensureChannel(channelId);
    ch.loaded = false;
    await this.loadMessages(channelId);
  }

  /** Vrai si des messages ont été ajoutés. */
  async loadOlder(channelId: T.Id): Promise<boolean> {
    const ch = this.channels[channelId];
    if (!ch || ch.loadingOlder || !ch.hasMoreBefore || !ch.messages.length) return false;
    ch.loadingOlder = true;
    try {
      const before = ch.messages[0].id;
      return await this.page(channelId, () => this.backend.listMessages({ channelId, before, limit: PAGE }), (c, p) => {
        c.messages = [...p.messages.filter((m) => !c.messages.some((x) => x.id === m.id)), ...c.messages];
        c.hasMoreBefore = p.hasMoreBefore;
      });
    } catch (e) {
      ui.toast("error", errorText(e));
      return false;
    } finally {
      ch.loadingOlder = false;
    }
  }

  async loadNewer(channelId: T.Id): Promise<boolean> {
    const ch = this.channels[channelId];
    if (!ch || ch.loadingNewer || !ch.hasMoreAfter || !ch.messages.length) return false;
    ch.loadingNewer = true;
    try {
      const after = ch.messages[ch.messages.length - 1].id;
      return await this.page(channelId, () => this.backend.listMessages({ channelId, after, limit: PAGE }), (c, p) => {
        c.messages = [...c.messages, ...p.messages.filter((m) => !c.messages.some((x) => x.id === m.id))];
        c.hasMoreAfter = p.hasMoreAfter;
      });
    } catch (e) {
      ui.toast("error", errorText(e));
      return false;
    } finally {
      ch.loadingNewer = false;
    }
  }

  async send(channelId: T.Id, content: string, opts: { replyTo?: T.Id; replyMention?: boolean; filePaths?: string[]; once?: boolean; voice?: T.VoiceInfo } = {}) {
    try {
      this.sending++;
      const m = await this.backend.sendMessage({ channelId, content, replyTo: opts.replyTo, replyMention: opts.replyMention, filePaths: opts.filePaths ?? [], once: opts.once ?? false, voice: opts.voice });
      void this.sent(m);
      return m;
    } catch (e) {
      ui.toast("error", errorText(e));
      return null;
    } finally {
      this.sending--;
    }
  }

  markRead(channelId: T.Id) {
    const ch = this.channels[channelId];
    const last = ch?.messages[ch.messages.length - 1];
    this.backend.markRead({ channelId, messageId: last?.id ?? "" }).catch(() => {});
  }

  async toggleReaction(m: T.Message, emoji: T.EmojiRef, burst = false) {
    const existing = m.reactions.find((r) => (emoji.customId ? r.emoji.customId === emoji.customId : r.emoji.unicode === emoji.unicode));
    try {
      const at = { channelId: m.channelId, messageId: m.id, emoji };
      // Une super réaction par-dessus une ordinaire la remplace ; la même deux fois l'enlève.
      const same = existing?.me && burst === existing.superIds.some((id) => this.isMe(id));
      if (existing?.me && (same || !burst)) await this.backend.removeReaction(at);
      else await this.backend.addReaction({ ...at, burst });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  async loadThreads(channelId: T.Id) {
    if (this.threadsLoaded.has(channelId)) return;
    this.threadsLoaded.add(channelId);
    try {
      for (const t of await this.backend.listThreads({ channelId })) this.threads[t.id] = t;
    } catch {
      this.threadsLoaded.delete(channelId);
    }
  }

  threadsOf(channelId: T.Id): T.Thread[] {
    return Object.values(this.threads)
      .filter((t) => t.parentChannelId === channelId)
      .sort((a, b) => (b.lastMessageAt ?? b.createdAt) - (a.lastMessageAt ?? a.createdAt));
  }

  customEmoji(id: T.Id): T.CustomEmoji | undefined {
    for (const s of this.servers) {
      const e = s.emojis.find((x) => x.id === id);
      if (e) return e;
    }
    return undefined;
  }

  friends(): T.User[] {
    return Object.values(this.users)
      .filter((u) => u.relationship === "friend")
      .sort((a, b) => a.displayName.localeCompare(b.displayName, "fr"));
  }
}

export const core = new CoreStore();
