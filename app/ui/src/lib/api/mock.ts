// Cœur simulé en mémoire pour développer l'interface dans un navigateur.
// Toutes les réponses sont des copies : l'interface ne partage jamais d'objet avec le « cœur ».
import type { Backend } from "./backend";
import type * as T from "./types";
import { PERMISSIONS } from "./types";
import { DAY, ME_ID, MEMBER_PERMS, MIN, newId, seedAudit, seedDms, seedMe, seedMessages, seedServers, seedThreads, seedUsers, seedVoice, tagFor, wordsFor } from "./mockData";
import { describePath, pickBrowserFiles, registerFile } from "../util/files";
import { fold } from "../util/composeText";
import { monogramAvatar } from "../util/avatar";
import { PRESETS } from "../privacy/presets";
import { DemoPeers } from "../call/demo";

const clone = <V>(v: V): V => structuredClone(v);
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const latency = () => wait(60 + Math.random() * 120);

function fail(code: string): never {
  throw new Error(code);
}

/** Même allure que les vrais codes (`dcl1` + base32, insensible à la casse) : longs, à copier-coller. */
function randomCode(server = false): string {
  const chars = "abcdefghijkmnpqrstuvwxyz23456789";
  return "dcl1" + (server ? "srv" : "ami") + Array.from({ length: 96 }, () => chars[Math.floor(Math.random() * chars.length)]).join("");
}

export class MockBackend implements Backend {
  private now = Date.now();
  private me = seedMe();
  private users = seedUsers(this.now);
  private servers = seedServers();
  private dms = seedDms(this.now);
  private messages = seedMessages(this.now);
  private threads = seedThreads(this.now);
  private voice = seedVoice(this.now);
  private invites: T.Invite[] = [];
  private connection: T.ConnectionState = "connecting";
  private handlers = new Set<(e: T.CoreEvent) => void>();
  private activeChannel: string | null = null;
  private settings: T.Settings = {
    ...PRESETS[1].values,
    ghostMode: false,
    hideTor: true,
    launchSound: true,
    closeToTray: true,
    autostart: false,
    shareRelay: true,
    communityRelay: false,
    openPort: false,
    theme: "black",
    fontScale: 1,
    compactMode: false,
    defaultEphemeralSeconds: null,
    panicHotkey: "Ctrl+Alt+Shift+X",
    autoUpdate: true,
    relays: [{ url: "https://mon-relais.example", label: "HomeLab", isMine: true, community: false, online: true, mailbox: { usedBytes: 48_300_000, quotaBytes: 1_073_741_824, waiting: 3 } }],
    inputDeviceId: null,
    outputDeviceId: null,
    videoDeviceId: null,
    inputVolume: 1,
    outputVolume: 1,
    soundboardVolume: 0.7,
    entranceSound: null,
    hearEntrySounds: true,
    micShareDeviceId: null,
    hideNameStyles: false,
    colorTheme: null,
    recentEmojis: [],
    screenPreviews: false,
    micMuted: false,
    deafened: false,
    setupDone: true,
    voiceBitrate: 0,
    voiceCopies: 0,
    voiceDelayMin: 0,
    autoGain: true,
    videoCodec: "auto",
    videoHardware: true,
    cameraHeight: 720,
    cameraFps: 30,
    udpPort: 0,
    mailboxSeconds: 0,
    parallelDownloads: 4,
    voiceFirst: true,
    webhooksLocal: false,
    webhookPort: 47321,
    offlineFileMaxMb: 1024,
    restInBackground: true,
    animations: true,
    noiseSuppression: "strong",
    callVolumes: {},
    echoCancellation: true,
    pushToTalk: false,
    pushToTalkKey: "",
    desktopNotifications: true,
    vibrations: true,
    notificationSounds: true,
    overlayEnabled: true,
    overlayCorner: "top-left",
    overlaySize: "medium",
    overlaySpeakingOnly: false,
    overlayOpacity: 0.9,
  };

  constructor() {
    // Lecture unique : le contenu reste dans le « cœur », l'interface reçoit un message vide.
    for (const m of Object.values(this.messages).flat()) if (m.once) this.seal(m);
    // Dernier message lu : juste avant les messages non lus de démonstration.
    for (const c of [...this.dms, ...this.servers.flatMap((s) => s.channels)]) {
      const list = this.messages[c.id] ?? [];
      c.lastReadMessageId = list[list.length - 1 - (c.unread ? c.mentionCount || 2 : 0)]?.id;
    }
    this.invites.push({ code: randomCode(), kind: "friend", maxUses: 1, uses: 0, expiresAt: this.now + 6 * DAY, revoked: false, createdAt: this.now - DAY, createdBy: ME_ID });
    // « ?tor » dans l'adresse : Tor met longtemps à se connecter.
    if (this.query.has("erreurs")) this.settings.wipeAfterErrors = true;
    if (this.query.has("exclu")) for (const s of this.servers) if (s.id === "s_lecture") for (const m of s.members) if (m.userId === ME_ID) m.timeoutUntil = this.now + 25 * MIN;
    if (this.query.has("tor")) Object.assign(this.settings, { torEnabled: true });
    setTimeout(() => this.setConnection("online"), 1200);
    if (this.query.has("tor")) void this.startTor(this.query.get("tor") === "echec" ? "failed" : "ready", 60_000);
    this.startSimulation();
    (window as unknown as { __declinedMock: unknown }).__declinedMock = {
      emit: (e: T.CoreEvent) => this.emit(e),
      setConnection: (s: T.ConnectionState) => this.setConnection(s),
      incomingMessage: (channelId?: string) => this.simulateIncoming(channelId ?? this.activeChannel ?? "dm_brindille"),
      incomingFriendRequest: () => this.simulateFriendRequest(),
      incomingCall: (dmId?: string, video?: boolean) => this.simulateCall(dmId, video),
      /** Qui regarde mon partage : liste d'identifiants, [] pour personne, null pour les arrivées automatiques. */
      viewers: (ids: string[] | null) => (this.peers.viewers = ids),
      /** Chemin des appels : 0 direct, 16 relais, 48 relais et Tor. */
      path: (bits: number) => (this.peers.path = bits),
      toast: (text: string) => this.emit({ type: "toast", level: "info", text }),
      /** Quelqu'un de mon appel me chuchote (ou arrête), ou s'en va. */
      whisperMe: (userId: T.Id, on = true) => this.patch(userId, { whisperingToMe: on }),
      /** Quelqu'un demande ma voix, puis la fait passer (ou arrête). */
      micAsk: (userId: T.Id) => this.mic((m) => m.asks.push(userId)),
      micUse: (userId: T.Id, on = true) => this.mic((m) => (m.used = on ? [userId] : [])),
      drop: (userId: T.Id) => this.call && void this.disconnectMember({ channelId: this.call.channelId, userId }),
      /** Clé USB branchée ou retirée ; logiciels de contrôle à distance actifs. */
      usb: (present: boolean) => this.setUsb(present),
      remote: (list: string[]) => {
        this.remote = list;
        void this.emitSecurity();
      },
    };
  }

  // ---------- Événements ----------
  private query = new URLSearchParams(location.search);
  private emit(e: T.CoreEvent) {
    if (this.concealed(e)) return;
    for (const h of this.handlers) h(clone(e));
  }
  subscribe(handler: (e: T.CoreEvent) => void): () => void {
    this.handlers.add(handler);
    return () => this.handlers.delete(handler);
  }
  private setConnection(s: T.ConnectionState) {
    this.connection = s;
    this.emit({ type: "connection", state: s });
  }

  // ---------- Simulation (frappe, présence, messages entrants) ----------
  private startSimulation() {
    const friends = () => Object.values(this.users).filter((u) => u.relationship === "friend");
    // Quelqu'un écrit dans le salon ouvert puis envoie parfois un message.
    setInterval(() => {
      const ch = this.activeChannel;
      if (!ch || document.hidden) return;
      const candidates = this.participantsOf(ch).filter((id) => id !== ME_ID && this.users[id]?.status !== "offline" && !this.servers.some((s) => s.channels.some((c) => c.id === ch) && s.members.some((m) => m.userId === id && m.timeoutUntil)));
      if (!candidates.length) return;
      const who = candidates[Math.floor(Math.random() * candidates.length)];
      this.emit({ type: "typing", channelId: ch, userId: who, until: Date.now() + 6000 });
      if (Math.random() < 0.45) setTimeout(() => this.simulateIncoming(ch, who), 4500);
    }, 14_000);
    // Changements de présence.
    setInterval(() => {
      const list = friends();
      const u = list[Math.floor(Math.random() * list.length)];
      const statuses: T.Status[] = ["online", "idle", "dnd", "offline"];
      u.status = statuses[Math.floor(Math.random() * statuses.length)];
      this.emit({ type: "user.updated", user: clone(u) });
    }, 25_000);
    // Les minuteurs des salons vocaux tournent ; un participant parle de temps en temps.
    setInterval(() => {
      const states = this.voice.v_general;
      if (!states?.length) return;
      for (const s of states) s.speaking = s.userId !== ME_ID && !s.selfMute && Math.random() < 0.35;
      this.emit({ type: "voice.updated", channelId: "v_general", states: clone(states) });
    }, 2500);
    // Messages éphémères expirés.
    setInterval(() => {
      const t = Date.now();
      for (const [cid, list] of Object.entries(this.messages)) {
        for (const m of [...list]) {
          if (m.expiresAt && m.expiresAt <= t) {
            this.messages[cid] = this.messages[cid].filter((x) => x.id !== m.id);
            this.emit({ type: "message.deleted", channelId: cid, messageId: m.id });
          }
        }
      }
    }, 5000);
  }

  private participantsOf(channelId: string): string[] {
    const dm = this.dms.find((d) => d.id === channelId);
    if (dm) return dm.memberIds;
    const th = this.threads.find((t) => t.id === channelId);
    if (th) return th.memberIds;
    const server = this.servers.find((s) => s.channels.some((c) => c.id === channelId));
    return server ? server.members.map((m) => m.userId) : [];
  }

  private simulateIncoming(channelId: string, authorId?: string) {
    const phrases = ["haha oui", "je suis d'accord", "on en reparle ce soir ?", "trop bien 😄", "attends je regarde", "ok ça marche", "merci !", "tu as vu ça ?"];
    const author = authorId ?? this.participantsOf(channelId).find((id) => id !== ME_ID) ?? "u_brindille";
    const msg: T.Message = {
      id: newId(),
      channelId,
      authorId: author,
      kind: "default",
      content: phrases[Math.floor(Math.random() * phrases.length)],
      createdAt: Date.now(),
      attachments: [],
      reactions: [],
      pinned: false,
      mentionsMe: false,
      mentionEveryone: false,
      delivery: "delivered",
      readBy: [],
      once: null,
    };
    (this.messages[channelId] ??= []).push(msg);
    this.emit({ type: "message.created", message: clone(msg) });
    const dm = this.dms.find((d) => d.id === channelId);
    if (dm && channelId !== this.activeChannel) {
      dm.unread = true;
      dm.mentionCount++;
      dm.lastMessageAt = msg.createdAt;
      this.emit({ type: "dm.updated", dm: clone(dm) });
    } else if (dm) {
      dm.lastMessageAt = msg.createdAt;
      this.emit({ type: "dm.updated", dm: clone(dm) });
    }
  }

  private simulateFriendRequest() {
    const id = newId("u");
    const name = ["Châtaigne", "Écume", "Pollen", "Sorbet"][Math.floor(Math.random() * 4)];
    const u: T.User = {
      userId: id,
      username: name.toLowerCase(),
      tag: tagFor(id),
      homonym: false,
      displayName: name,
      avatar: { id: "a_" + id, url: monogramAvatar(name), mime: "image/svg+xml" },
      bio: "",
      pronouns: "",
      status: "online",
      relationship: "pending_in",
      note: "",
      official: true,
      recordingDetected: false,
      keyChanged: false,
      verified: false,
      ghost: false,
      style: { custom: {} },
    };
    this.users[id] = u;
    this.emit({ type: "user.updated", user: clone(u) });
    this.emit({ type: "toast", level: "info", text: `${name} t'a envoyé une demande d'ami.` });
  }

  // ---------- Aides ----------
  private user(id: string): T.User {
    return this.users[id] ?? fail("unknown_user");
  }
  private server(id: string): T.Server {
    return this.servers.find((s) => s.id === id) ?? fail("unknown_server");
  }
  private channelById(id: string): { server: T.Server; channel: T.Channel } {
    for (const server of this.servers) {
      const channel = server.channels.find((c) => c.id === id);
      if (channel) return { server, channel };
    }
    fail("unknown_channel");
  }
  private emitServer(s: T.Server) {
    this.grant(s);
    this.emit({ type: "server.updated", server: clone(s) });
  }
  private findMessage(channelId: string, messageId: string): T.Message {
    return this.messages[channelId]?.find((m) => m.id === messageId) ?? fail("unknown_message");
  }
  private emitMessage(m: T.Message) {
    this.emit({ type: "message.updated", message: clone(m) });
  }
  private setRelationship(userId: string, rel: T.Relationship) {
    const u = this.user(userId);
    u.relationship = rel;
    if (rel === "friend") u.since = Date.now();
    this.emit({ type: "user.updated", user: clone(u) });
  }

  // ---------- Cycle de vie ----------
  // ?phase=no_vault ou ?phase=locked dans l'adresse : démarre sur ces écrans (démonstration).
  private phase: T.AppPhase = (new URLSearchParams(location.search).get("phase") as T.AppPhase | null) ?? "unlocked";
  private password = "declined-demo";
  private lastBackupAt: number | null = Date.now() - 12 * DAY;
  private setPhase(phase: T.AppPhase) {
    this.phase = phase;
    this.emit({ type: "app.phase", phase });
  }
  async getAppState(): Promise<T.AppState> {
    const usbKey = !this.usbKey ? "none" : this.usbPresent ? "present" : "missing";
    return { phase: this.phase, version: "0.1.0-demo", official: true, usbKey, asksPassword: this.asksPassword, retryAt: this.retryAt > Date.now() ? this.retryAt : null };
  }
  async createIdentity(a: { username: string; displayName: string; password: string }): Promise<T.Me> {
    await wait(900);
    this.password = a.password;
    this.lastBackupAt = null;
    this.settings.relays = []; // identité neuve : la proposition du relais de la communauté s'affiche
    this.me = { ...this.me, username: a.username, displayName: a.displayName, avatar: undefined, bio: "", customStatus: undefined, bannerColor: undefined, style: { custom: {} }, createdAt: Date.now() };
    this.setPhase("unlocked");
    return clone(this.me);
  }
  async unlock(a: { password: string }): Promise<void> {
    if (this.retryAt > Date.now()) fail("retry_later");
    await wait(700);
    if (this.duress && a.password === this.duress.password) {
      this.startEmpty(this.duress);
      return this.setPhase("unlocked");
    }
    if (a.password !== this.password) {
      this.errors++;
      if (this.errors >= 10 && this.settings.wipeAfterErrors) {
        this.setPhase("no_vault");
        fail("wiped");
      }
      if (this.errors >= 3) this.retryAt = Date.now() + Math.min(600, 5 * 2 ** (this.errors - 3)) * 1000;
      fail("wrong_password");
    }
    if (this.usbKey && !this.usbPresent) fail("usb_missing");
    this.errors = 0;
    this.setPhase("unlocked");
  }
  private asksPassword = true;
  async autoUnlock(): Promise<void> {
    this.setPhase("unlocked");
  }
  async setAskPassword(a: { ask: boolean; password: string }): Promise<void> {
    await wait(700);
    if (!a.ask && a.password !== this.password) fail("wrong_password");
    this.asksPassword = a.ask;
  }
  async lock(): Promise<void> {
    this.hiddenOpen = false;
    this.setPhase("locked");
  }
  async changePassword(a: { current: string; next: string }): Promise<void> {
    await wait(900);
    if (a.current !== this.password) fail("wrong_password");
    if (a.next === this.duress?.password) fail("same_password");
    this.password = a.next;
  }
  async exportBackup(): Promise<void> {
    await wait(1100);
    this.lastBackupAt = Date.now();
    this.emit({ type: "security.updated", status: await this.getSecurityStatus() });
  }
  private devices: T.DeviceView[] = [{ id: "d_pc", name: "Appareil principal", main: true, this: true, online: true, lastSeen: null, pending: false, detached: false }];
  private link: T.LinkState | null = null;
  private setLink(link: T.LinkState | null) {
    this.link = link;
    this.emit({ type: "device.link", link: clone(link) });
  }
  async listDevices(): Promise<T.DeviceView[]> {
    // « ?ajoute » : vu depuis un appareil ajouté. « ?appareils » : deux appareils de plus.
    const more: T.DeviceView[] = [
      { id: "d_tel", name: "Téléphone", main: false, this: false, online: true, lastSeen: Date.now(), pending: false, detached: false },
      { id: "d_port", name: "Portable du salon", main: false, this: false, online: false, lastSeen: Date.now() - 3 * DAY, pending: false, detached: false },
    ];
    if (this.query.has("ajoute")) return [{ ...this.devices[0], this: false }, { ...more[0], this: true }];
    if (this.query.has("appareils") && this.devices.length === 1) this.devices.push(...more);
    return clone(this.devices);
  }
  async startDeviceLink(a: { password: string }): Promise<T.LinkCode> {
    await wait(700);
    if (a.password !== this.password) fail("wrong_password");
    if (this.devices.length >= 5) fail("Cinq appareils au maximum : retires-en un d'abord.");
    // Un vrai QR code vient du cœur ; ici, un motif au hasard de la même forme.
    const size = 85;
    const eye = (x: number, y: number) => Math.max(Math.abs(x - 3), Math.abs(y - 3));
    const at = (x: number, y: number) => {
      for (const [ox, oy] of [[0, 0], [size - 7, 0], [0, size - 7]]) {
        const d = eye(x - ox, y - oy);
        if (d <= 4) return d !== 2 && d !== 4;
      }
      return Math.random() < 0.48;
    };
    let modules = "";
    for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) modules += at(x, y) ? "1" : "0";
    this.setLink({ phase: "waiting", name: "", words: [], progress: 0, error: null });
    setTimeout(() => this.link?.phase === "waiting" && this.setLink({ phase: "confirm", name: "Téléphone", words: ["cascade", "piment", "voilier"], progress: 0, error: null }), 4000);
    return { code: "DCLA" + "ABCDEFGHJKLMNPQRSTUVWXYZ234567".repeat(16), size, modules, expiresAt: Date.now() + 120_000 };
  }
  async getDeviceLink(): Promise<T.LinkState | null> {
    return clone(this.link);
  }
  async confirmDeviceLink(a: { accept: boolean }): Promise<void> {
    if (this.link?.phase !== "confirm") fail("Aucun appareil n'attend.");
    const base = this.link!;
    if (!a.accept) return this.setLink({ ...base, phase: "failed", error: "Ajout refusé. Rien n'a été envoyé." });
    for (let p = 0; p <= 10; p++) {
      this.setLink({ ...base, phase: "sending", progress: p / 10 });
      await wait(150);
    }
    this.devices.push({ id: "d_" + this.devices.length, name: base.name, main: false, this: false, online: true, lastSeen: Date.now(), pending: false, detached: false });
    this.setLink({ ...base, phase: "done", progress: 1 });
    this.emit({ type: "devices.changed" });
  }
  async cancelDeviceLink(): Promise<void> {
    this.setLink(null);
  }
  async removeDevice(a: { deviceId: T.Id }): Promise<void> {
    await wait(300);
    this.devices = this.devices.filter((d) => d.id !== a.deviceId);
    this.emit({ type: "devices.changed" });
  }
  async renameDevice(a: { name: string }): Promise<void> {
    await latency();
    this.devices[0].name = a.name;
    this.emit({ type: "devices.changed" });
  }
  async leaveAccount(a: { password: string }): Promise<void> {
    await wait(900);
    if (a.password !== this.password) fail("wrong_password");
    this.setPhase("no_vault");
  }
  async joinAccount(a: { code: string; deviceName: string; password: string }): Promise<T.Me> {
    await wait(900);
    if (!a.code.trim().toLowerCase().startsWith("dcla")) {
      const error = "Ce n'est pas un code d'ajout d'appareil, ou il est incomplet.";
      this.setLink({ phase: "failed", name: "", words: [], progress: 0, error });
      fail(error);
    }
    const words = ["cascade", "piment", "voilier"];
    this.setLink({ phase: "confirm", name: "", words, progress: 0, error: null });
    await wait(4000);
    for (let p = 0; p <= 10; p++) {
      if (!this.link) fail("annulé");
      this.setLink({ phase: "sending", name: "", words, progress: p / 10, error: null });
      await wait(200);
    }
    this.password = a.password;
    this.settings.relays = []; // chaque appareil a ses propres relais
    this.settings.communityRelay = false;
    this.settings.openPort = false;
    this.setLink(null);
    this.setPhase("unlocked");
    return clone(this.me);
  }
  async cancelJoin(): Promise<void> {
    this.setLink(null);
  }
  async checkBackup(a: { path: string; backupPassword: string }): Promise<T.BackupCheck> {
    await wait(900);
    if (a.backupPassword === "faux") fail("wrong_password");
    return { mine: true, username: this.me.username, friends: 12, servers: 3, messages: 0, newFriends: 1, newServers: 0 };
  }
  private kept: T.StorageUse[] | null = null;
  async getStorage(): Promise<T.StorageUse[]> {
    this.kept ??= [...this.dms.slice(0, 3).map((d) => d.id), ...this.servers.slice(0, 1).flatMap((s) => s.channels.filter((c) => c.kind === "text").slice(0, 2).map((c) => c.id)), ""].map((channelId, i) => ({ channelId, files: 40 - i * 5, bytes: 1.6e9 / (i * 2 + 1), freeFiles: channelId ? 30 - i * 5 : 0, freeBytes: channelId ? 1.2e9 / (i * 2 + 1) : 0 }));
    return structuredClone(this.kept);
  }
  async freeStorage(a: { channelId: T.Id }): Promise<number> {
    const u = this.kept?.find((x) => x.channelId === a.channelId);
    if (!u) return 0;
    const n = u.freeBytes;
    Object.assign(u, { files: u.files - u.freeFiles, bytes: u.bytes - n, freeFiles: 0, freeBytes: 0 });
    return n;
  }
  async importBackup(a: { path: string; backupPassword: string; newPassword: string }): Promise<T.Me> {
    await wait(1100);
    if (a.backupPassword === "faux") fail("wrong_password");
    this.password = a.newPassword;
    this.setPhase("unlocked");
    return clone(this.me);
  }
  async panic(): Promise<void> {
    this.setPhase("no_vault");
  }

  // ---------- Moi ----------
  async getMe(): Promise<T.Me> {
    await latency();
    return clone(this.me);
  }
  /** Image choisie (chemin blob, « staged: » ou système) -> référence affichable. */
  private imageRef(path: string): T.BlobRef {
    const f = describePath(path);
    return { id: newId("img"), url: f.previewUrl ?? path, mime: f.mime };
  }
  async updateProfile(a: Parameters<Backend["updateProfile"]>[0]): Promise<T.Me> {
    await latency();
    const { avatarPath, bannerPath, style, ...rest } = a;
    Object.assign(this.me, rest);
    if (avatarPath !== undefined) this.me.avatar = avatarPath ? this.imageRef(avatarPath) : undefined;
    if (bannerPath !== undefined) this.me.banner = bannerPath ? this.imageRef(bannerPath) : undefined;
    if (style) {
      if (style.nameLook) delete this.me.style.nameStyle;
      else if (style.nameStyle) delete this.me.style.nameLook;
      const next = this.me.style as unknown as Record<string, unknown>;
      for (const [k, v] of Object.entries(style)) {
        if (v === null) delete next[k];
        else if (v !== undefined) next[k] = v;
      }
      const custom: Record<T.Id, T.BlobRef> = {};
      for (const v of Object.values(this.me.style)) {
        const d = typeof v === "string" && v.startsWith("custom:") ? this.decorations.find((x) => "custom:" + x.id === v) : undefined;
        if (d) custom[d.id] = d.image;
      }
      this.me.style.custom = custom;
    }
    this.emit({ type: "me.updated", me: clone(this.me) });
    return clone(this.me);
  }
  private decorations: T.CustomDecoration[] = [];
  async listDecorations(): Promise<T.CustomDecoration[]> {
    await latency();
    return clone(this.decorations);
  }
  async importDecoration(a: { kind: T.DecorationKind; name: string; path: string }): Promise<T.CustomDecoration> {
    await wait(400);
    const d: T.CustomDecoration = { id: newId("deco"), kind: a.kind, name: a.name, image: this.imageRef(a.path) };
    this.decorations.unshift(d);
    return clone(d);
  }
  async deleteDecoration(a: { id: T.Id }): Promise<void> {
    this.decorations = this.decorations.filter((d) => d.id !== a.id);
  }
  private cues: T.CueSound[] = [];
  async getDiagnostics(): Promise<T.Diagnostics> {
    const people = Object.values(this.users).filter((u) => u.relationship === "friend").map(({ userId }, i) => ({ userId, online: i < 3, path: (["direct", "relay", "tor"] as const)[i] ?? null, address: ["203.0.113.7:7842", "https://relais.exemple/", "http://exemple.onion/"][i] ?? null, rttMs: [18, 41, 420][i] ?? null, waiting: i === 4 ? 2 : 0, deposited: i === 5 ? 1 : 0, mailbox: i % 2 === 0 }));
    return { deviceId: "ab".repeat(32), fingerprint: this.me.userId, sockets: ["0.0.0.0:50211", "[::]:50212"], localAddresses: ["192.168.1.20:50211"], homeRelays: ["https://relais.exemple/"], hidden: false, tor: false, state: "online", uptimeSeconds: 5400, databaseBytes: 3_400_000, filesBytes: 82_000_000, people };
  }
  async getDefaultSettings(): Promise<T.Settings> {
    return clone(this.settings);
  }
  private journalOn = false;
  async journal(a: { on?: boolean }): Promise<[boolean, T.JournalLine[]]> {
    if (a.on !== undefined) this.journalOn = a.on;
    return [this.journalOn, this.journalOn ? [{ at: Date.now(), level: "DEBUG", from: "declined_core::engine", text: "liaison directe ouverte" }] : []];
  }
  async listMentions(): Promise<T.Message[]> {
    return [];
  }
  async listCueSounds(): Promise<T.CueSound[]> {
    return clone(this.cues);
  }
  async setCueSound(a: { cue: T.CueName; name: string; path: string }): Promise<void> {
    this.cues = [...this.cues.filter((c) => c.cue !== a.cue), { cue: a.cue, name: a.name, data: "" }];
  }
  async resetCueSound(a: { cue: T.CueName }): Promise<void> {
    this.cues = this.cues.filter((c) => c.cue !== a.cue);
  }
  async setStatus(a: { status: T.Status }): Promise<void> {
    this.me.status = a.status;
    this.emit({ type: "me.updated", me: clone(this.me) });
  }
  async setCustomStatus(a: { customStatus: T.CustomStatus | null }): Promise<void> {
    this.me.customStatus = a.customStatus ?? undefined;
    this.emit({ type: "me.updated", me: clone(this.me) });
  }

  // ---------- Personnes ----------
  async listUsers(): Promise<T.User[]> {
    await latency();
    return clone(Object.values(this.users));
  }
  async getUser(a: { userId: T.Id }): Promise<T.User> {
    return clone(this.user(a.userId));
  }
  async createFriendInvite(a: { maxUses: number; expiresInSeconds: number | null }): Promise<T.Invite> {
    await latency();
    const inv: T.Invite = {
      code: randomCode(),
      kind: "friend",
      maxUses: a.maxUses,
      uses: 0,
      expiresAt: a.expiresInSeconds ? Date.now() + a.expiresInSeconds * 1000 : null,
      revoked: false,
      createdAt: Date.now(),
      createdBy: ME_ID,
    };
    this.invites.unshift(inv);
    return clone(inv);
  }
  async listFriendInvites(): Promise<T.Invite[]> {
    await latency();
    return clone(this.invites.filter((i) => i.kind === "friend"));
  }
  async revokeInvite(a: { code: string }): Promise<void> {
    const inv = this.invites.find((i) => i.code === a.code);
    if (inv) inv.revoked = true;
  }
  async inspectInvite(a: { code: string }): Promise<{ kind: "friend" | "server"; needsTor: boolean }> {
    const code = a.code.replace(/[\s-]/g, "").toLowerCase();
    if (!/^dcl1[a-z0-9]{12,}$/.test(code)) fail("invite_invalid");
    return { kind: code.startsWith("dcl1srv") ? "server" : "friend", needsTor: code.includes("onion") && !this.settings.torEnabled };
  }
  async previewInvite(a: { code: string; separateIdentity: T.SeparateIdentity | null }): Promise<T.InvitePreview> {
    await wait(500);
    const code = a.code.replace(/[\s-]/g, "").toLowerCase();
    // Démonstration : « srv » = serveur, « used », « homo » et « expire » dans le code déclenchent ces cas.
    if (!/^dcl1[a-z0-9]{12,}$/.test(code)) fail("invite_invalid");
    if (code.includes("expire")) fail("invite_expired");
    const isServer = code.startsWith("dcl1srv");
    const names = ["Cerf-Volant", "Nougat", "Ricochet", "Mirabelle", "Comète"];
    const name = names[code.length % names.length];
    return {
      kind: isServer ? "server" : "friend",
      inviter: { userId: "u_inv_" + code.slice(5, 9).toLowerCase(), username: name.toLowerCase(), tag: tagFor(code), homonym: code.includes("homo"), displayName: name, avatar: { id: "inv", url: monogramAvatar(name), mime: "image/svg+xml" } },
      server: isServer ? { id: "s_inv", name: "Atelier Céramique", memberCount: 9 } : undefined,
      verificationWords: wordsFor(code + (a.separateIdentity ? "separee:" + a.separateIdentity.username : ME_ID)),
      expiresAt: Date.now() + 2 * DAY,
      alreadyUsed: code.includes("used"),
    };
  }
  async sendFriendRequest(a: { code: string; wordsConfirmed: true }): Promise<T.User> {
    const p = await this.previewInvite({ code: a.code, separateIdentity: null });
    const u: T.User = {
      userId: p.inviter.userId,
      username: p.inviter.username,
      tag: p.inviter.tag,
      homonym: p.inviter.homonym,
      displayName: p.inviter.displayName,
      avatar: p.inviter.avatar,
      bio: "",
      pronouns: "",
      status: "offline",
      relationship: "pending_out",
      note: "",
      official: true,
      recordingDetected: false,
      keyChanged: false,
      verified: true,
      ghost: false,
      style: { custom: {} },
    };
    this.users[u.userId] = u;
    this.emit({ type: "user.updated", user: clone(u) });
    return clone(u);
  }
  async acceptFriendRequest(a: { userId: T.Id }): Promise<void> {
    await latency();
    this.setRelationship(a.userId, "friend");
  }
  async declineFriendRequest(a: { userId: T.Id }): Promise<void> {
    this.setRelationship(a.userId, "none");
  }
  async cancelFriendRequest(a: { userId: T.Id }): Promise<void> {
    this.setRelationship(a.userId, "none");
  }
  async removeFriend(a: { userId: T.Id }): Promise<void> {
    this.setRelationship(a.userId, "none");
  }
  async blockUser(a: { userId: T.Id }): Promise<void> {
    this.setRelationship(a.userId, "blocked");
  }
  async unblockUser(a: { userId: T.Id }): Promise<void> {
    this.setRelationship(a.userId, "none");
  }
  async setUserNote(a: { userId: T.Id; note: string }): Promise<void> {
    const u = this.user(a.userId);
    u.note = a.note;
    this.emit({ type: "user.updated", user: clone(u) });
  }
  async getVerificationWords(a: { userId: T.Id }): Promise<string[]> {
    await wait(250);
    const u = this.user(a.userId);
    return wordsFor(u.userId + (u.keyChanged ? ":nouvelle-cle" : "") + ME_ID);
  }
  async reverifyUser(a: { userId: T.Id }): Promise<void> {
    await latency();
    const u = this.user(a.userId);
    u.keyChanged = false;
    u.verified = true;
    this.emit({ type: "user.updated", user: clone(u) });
  }

  // ---------- MP ----------
  async listDms(): Promise<T.DmChannel[]> {
    await latency();
    return clone(this.dms.filter((d) => !d.hidden || this.hiddenOpen));
  }
  async openDm(a: { userId: T.Id; serverId?: T.Id | null }): Promise<T.DmChannel> {
    const own = this.servers.find((s) => s.id === a.serverId && s.separateIdentity);
    let dm = this.dms.find((d) => d.kind === "dm" && d.memberIds[0] === a.userId);
    if (!dm) {
      dm = { id: "dm_" + a.userId, kind: "dm", memberIds: [a.userId], unread: false, mentionCount: 0, ephemeralSeconds: this.settings.defaultEphemeralSeconds, isRequest: false, lastMessageAt: Date.now(), hidden: false, asIdentity: own?.members.find((m) => m.userId === ME_ID)?.nickname };
      this.dms.unshift(dm);
      this.messages[dm.id] = [];
      this.emit({ type: "dm.updated", dm: clone(dm) });
    }
    // Conversation cachée : elle a l'air toute neuve tant que le code n'est pas saisi.
    if (dm.hidden && !this.hiddenOpen) {
      this.fresh.set(dm.id, this.fresh.get(dm.id) ?? Date.now());
      return { ...clone(dm), hidden: false, unread: false, mentionCount: 0, lastMessageAt: Date.now(), lastReadMessageId: undefined };
    }
    return clone(dm);
  }
  async createGroupDm(a: { userIds: T.Id[]; name?: string }): Promise<T.DmChannel> {
    await latency();
    if (a.userIds.length === 1 && !a.name) return this.openDm({ userId: a.userIds[0] });
    const dm: T.DmChannel = { id: newId("dm"), kind: "group_dm", memberIds: [ME_ID, ...a.userIds], name: a.name, ownerId: ME_ID, unread: false, mentionCount: 0, ephemeralSeconds: this.settings.defaultEphemeralSeconds, isRequest: false, lastMessageAt: Date.now(), hidden: false };
    this.dms.unshift(dm);
    this.messages[dm.id] = [];
    this.emit({ type: "dm.updated", dm: clone(dm) });
    return clone(dm);
  }
  async updateGroupDm(a: { dmId: T.Id; name?: string; iconPath?: string | null }): Promise<T.DmChannel> {
    const dm = this.dms.find((d) => d.id === a.dmId) ?? fail("unknown_dm");
    if (a.name !== undefined) dm.name = a.name;
    if (a.iconPath !== undefined) dm.icon = a.iconPath ? this.imageRef(a.iconPath) : undefined;
    this.emit({ type: "dm.updated", dm: clone(dm) });
    return clone(dm);
  }
  async addToGroupDm(a: { dmId: T.Id; userIds: T.Id[] }): Promise<void> {
    const dm = this.dms.find((d) => d.id === a.dmId) ?? fail("unknown_dm");
    for (const id of a.userIds) if (!dm.memberIds.includes(id)) dm.memberIds.push(id);
    this.emit({ type: "dm.updated", dm: clone(dm) });
  }
  async leaveGroupDm(a: { dmId: T.Id }): Promise<void> {
    this.dms = this.dms.filter((d) => d.id !== a.dmId);
    this.emit({ type: "dm.removed", dmId: a.dmId });
  }
  async closeDm(a: { dmId: T.Id }): Promise<void> {
    this.dms = this.dms.filter((d) => d.id !== a.dmId);
    this.emit({ type: "dm.removed", dmId: a.dmId });
  }
  async acceptMessageRequest(a: { dmId: T.Id }): Promise<void> {
    const dm = this.dms.find((d) => d.id === a.dmId) ?? fail("unknown_dm");
    dm.isRequest = false;
    this.emit({ type: "dm.updated", dm: clone(dm) });
  }
  async declineMessageRequest(a: { dmId: T.Id }): Promise<void> {
    await this.closeDm(a);
  }
  async setDmEphemeral(a: { dmId: T.Id; seconds: number | null }): Promise<void> {
    const dm = this.dms.find((d) => d.id === a.dmId) ?? fail("unknown_dm");
    dm.ephemeralSeconds = a.seconds;
    this.emit({ type: "dm.updated", dm: clone(dm) });
  }

  // ---------- Serveurs ----------
  async listServers(): Promise<T.Server[]> {
    await latency();
    this.servers.forEach((s) => this.grant(s));
    return clone(this.servers.filter((s) => !s.hidden || this.hiddenOpen).sort((x, y) => x.position - y.position));
  }
  async createServer(a: { name: string; iconPath?: string; template?: "own" | "gaming" | "friends" | "study" | "club"; separateIdentity?: T.SeparateIdentity | null }): Promise<T.Server> {
    await latency();
    const id = newId("s");
    const extra: Record<string, string[]> = { own: [], gaming: ["parties", "astuces"], friends: ["photos", "sorties"], study: ["cours", "révisions"], club: ["annonces", "projets"] };
    const texts = ["général", ...(extra[a.template ?? "own"] ?? [])];
    const mk = (cid: string, kind: T.ChannelKind, name: string, cat: string, position: number): T.Channel => ({ id: cid, serverId: id, categoryId: cat, kind, name, topic: "", position, private: false, overwrites: [], ephemeralSeconds: null, slowmodeSeconds: 0, userLimit: 0, unread: false, mentionCount: 0, muted: false, mutedUntil: null, myPermissions: [], forum: false, forumTags: [] });
    const s: T.Server = {
      id,
      name: a.name,
      icon: a.iconPath ? this.imageRef(a.iconPath) : undefined,
      description: "",
      ownerId: ME_ID,
      allowUnofficialClients: false,
      unread: false,
      mentionCount: 0,
      position: this.servers.length,
      myPermissions: [...PERMISSIONS],
      hidden: false,
      separateIdentity: !!a.separateIdentity,
      muted: false,
      mutedUntil: null,
      roles: [{ id, name: "@everyone", color: null, hoist: false, mentionable: false, position: 0, permissions: [...MEMBER_PERMS] }],
      categories: [
        { id: id + "_k", serverId: id, name: "Salons textuels", position: 0, collapsed: false },
        { id: id + "_kv", serverId: id, name: "Salons vocaux", position: 1, collapsed: false },
      ],
      channels: [...texts.map((n, i) => mk(`${id}_c${i}`, "text", n, id + "_k", i)), mk(id + "_v", "voice", "Général", id + "_kv", 0)],
      members: [{ serverId: id, userId: ME_ID, roleIds: [], joinedAt: Date.now(), nickname: a.separateIdentity?.displayName, timeoutUntil: null }],
      emojis: [],
      stickers: [],
      webhooks: [],
      bots: [],
      events: [],
      sounds: [],
    };
    this.servers.push(s);
    for (const c of s.channels) this.messages[c.id] = [];
    this.emitServer(s);
    return clone(s);
  }
  async updateServer(a: Parameters<Backend["updateServer"]>[0]): Promise<T.Server> {
    const s = this.server(a.serverId);
    if (a.name !== undefined) s.name = a.name;
    if (a.description !== undefined) s.description = a.description;
    if (a.iconPath !== undefined) s.icon = a.iconPath ? this.imageRef(a.iconPath) : undefined;
    if (a.bannerPath !== undefined) s.banner = a.bannerPath ? this.imageRef(a.bannerPath) : undefined;
    if (a.allowUnofficialClients !== undefined) s.allowUnofficialClients = a.allowUnofficialClients;
    this.emitServer(s);
    return clone(s);
  }
  async deleteServer(a: { serverId: T.Id }): Promise<void> {
    this.servers = this.servers.filter((s) => s.id !== a.serverId);
    this.emit({ type: "server.removed", serverId: a.serverId });
  }
  async leaveServer(a: { serverId: T.Id }): Promise<void> {
    if (this.server(a.serverId).ownerId === ME_ID) fail("Ce serveur est à toi : cède-le à un membre ou supprime-le avant de partir.");
    await this.deleteServer(a);
  }
  async transferOwnership(a: { serverId: T.Id; userId: T.Id }): Promise<void> {
    await latency();
    const s = this.server(a.serverId);
    if (s.ownerId !== ME_ID) fail("Cette personne ou ce rôle est au-dessus de toi.");
    s.ownerId = a.userId;
    const mine = s.members.find((m) => m.userId === ME_ID)?.roleIds ?? [];
    s.myPermissions = [...new Set(s.roles.filter((r) => r.id === s.id || mine.includes(r.id)).flatMap((r) => r.permissions))];
    this.emitServer(s);
  }
  async setServerMuted(a: { serverId: T.Id; muted: boolean; seconds: number | null }): Promise<void> {
    const s = this.server(a.serverId);
    s.muted = a.muted;
    s.mutedUntil = a.muted && a.seconds ? Date.now() + a.seconds * 1000 : null;
    this.emitServer(s);
  }
  /** Mes droits dans chaque salon : ceux du serveur, puis les exceptions (@everyone, rôles, moi). */
  private grant(s: T.Server) {
    const mine = s.members.find((m) => m.userId === ME_ID)?.roleIds ?? [];
    for (const c of s.channels) {
      const p = new Set(s.myPermissions);
      if (s.ownerId !== ME_ID && !p.has("ADMINISTRATOR"))
        for (const list of [c.overwrites.filter((o) => o.targetId === s.id), c.overwrites.filter((o) => mine.includes(o.targetId)), c.overwrites.filter((o) => o.targetId === ME_ID)]) {
          list.flatMap((o) => o.deny).forEach((x) => p.delete(x));
          list.flatMap((o) => o.allow).forEach((x) => p.add(x));
        }
      c.myPermissions = [...p];
    }
  }
  async reorderServers(a: { serverIds: T.Id[] }): Promise<void> {
    a.serverIds.forEach((id, i) => {
      const s = this.servers.find((x) => x.id === id);
      if (s) s.position = i;
    });
  }
  private folders: T.ServerFolder[] = this.query.has("dossiers")
    ? [
        { id: "f_1", name: "", color: null, serverIds: ["s_homelab", "s_lecture"], open: false },
        { id: "f_2", name: "Jeux", color: "#e67e22", serverIds: ["s_pixel", "s_copains"], open: true },
      ]
    : [];
  async getServerFolders(): Promise<T.ServerFolder[]> {
    const seen = (id: T.Id) => this.servers.some((s) => s.id === id && (!s.hidden || this.hiddenOpen));
    return clone(this.folders.map((f) => ({ ...f, serverIds: f.serverIds.filter(seen) })).filter((f) => f.serverIds.length > 1));
  }
  async setServerFolders(a: { folders: T.ServerFolder[] }): Promise<void> {
    // Comme le cœur : un serveur caché garde sa place sans que l'interface en sache rien.
    const shown = new Set((await this.getServerFolders()).map((f) => f.id));
    const away = (id: T.Id) => !this.hiddenOpen && !!this.servers.find((s) => s.id === id)?.hidden;
    const taken = new Set(a.folders.flatMap((f) => f.serverIds));
    const next = clone(a.folders);
    for (const f of this.folders) {
      const n = next.find((x) => x.id === f.id);
      if (!n) {
        if (f.serverIds.some(away)) next.push({ ...f, serverIds: f.serverIds.filter((id) => away(id) || (!shown.has(f.id) && !taken.has(id))) });
        continue;
      }
      f.serverIds.forEach((id, i) => away(id) && n.serverIds.splice(n.serverIds.indexOf(f.serverIds[i - 1]) + 1, 0, id));
    }
    this.folders = next;
  }
  async markServerRead(a: { serverId: T.Id }): Promise<void> {
    const s = this.server(a.serverId);
    s.unread = false;
    s.mentionCount = 0;
    for (const c of s.channels) {
      c.unread = false;
      c.mentionCount = 0;
    }
    this.emitServer(s);
  }
  async createServerInvite(a: { serverId: T.Id; channelId?: T.Id; maxUses: number; expiresInSeconds: number | null }): Promise<T.Invite> {
    const inv: T.Invite = {
      code: randomCode(true),
      kind: "server",
      serverId: a.serverId,
      channelId: a.channelId,
      maxUses: a.maxUses,
      uses: 0,
      expiresAt: a.expiresInSeconds ? Date.now() + a.expiresInSeconds * 1000 : null,
      revoked: false,
      createdAt: Date.now(),
      createdBy: ME_ID,
    };
    this.invites.unshift(inv);
    return clone(inv);
  }
  async listServerInvites(a: { serverId: T.Id }): Promise<T.Invite[]> {
    return clone(this.invites.filter((i) => i.serverId === a.serverId));
  }
  async joinServer(a: { separateIdentity: T.SeparateIdentity | null }): Promise<T.Server> {
    return this.createServer({ name: "Atelier Céramique", separateIdentity: a.separateIdentity });
  }
  async setNickname(a: { serverId: T.Id; userId: T.Id; nickname: string | null }): Promise<void> {
    const s = this.server(a.serverId);
    const m = s.members.find((x) => x.userId === a.userId);
    if (m) m.nickname = a.nickname ?? undefined;
    this.emitServer(s);
  }

  // ---------- Salons ----------
  async createChannel(a: Parameters<Backend["createChannel"]>[0]): Promise<T.Channel> {
    const s = this.server(a.serverId);
    const c: T.Channel = { id: newId("c"), serverId: s.id, categoryId: a.categoryId, kind: a.kind, name: a.name, topic: "", position: s.channels.length, private: a.private, overwrites: [], ephemeralSeconds: null, slowmodeSeconds: 0, userLimit: 0, unread: false, mentionCount: 0, muted: false, mutedUntil: null, myPermissions: [], forum: !!a.forum, forumTags: [] };
    s.channels.push(c);
    this.messages[c.id] = [];
    this.emitServer(s);
    return clone(c);
  }
  async updateChannel(a: Parameters<Backend["updateChannel"]>[0]): Promise<T.Channel> {
    const { server, channel } = this.channelById(a.channelId);
    const { channelId: _id, tags, ...patch } = a;
    Object.assign(channel, patch);
    if (tags) {
      let next = Math.max(-1, ...channel.forumTags.map((t) => t.id));
      channel.forumTags = tags.map((t) => ({ id: t.id ?? ++next, name: t.name.trim() }));
    }
    this.emitServer(server);
    return clone(channel);
  }
  async deleteChannel(a: { channelId: T.Id }): Promise<void> {
    const { server } = this.channelById(a.channelId);
    server.channels = server.channels.filter((c) => c.id !== a.channelId);
    this.emitServer(server);
  }
  async createCategory(a: { serverId: T.Id; name: string }): Promise<T.Category> {
    const s = this.server(a.serverId);
    const k: T.Category = { id: newId("k"), serverId: s.id, name: a.name, position: s.categories.length, collapsed: false };
    s.categories.push(k);
    this.emitServer(s);
    return clone(k);
  }
  async updateCategory(a: { categoryId: T.Id; name?: string }): Promise<void> {
    for (const s of this.servers) {
      const k = s.categories.find((c) => c.id === a.categoryId);
      if (k) {
        if (a.name) k.name = a.name;
        this.emitServer(s);
      }
    }
  }
  async deleteCategory(a: { categoryId: T.Id }): Promise<void> {
    for (const s of this.servers) {
      if (s.categories.some((c) => c.id === a.categoryId)) {
        s.categories = s.categories.filter((c) => c.id !== a.categoryId);
        for (const c of s.channels) if (c.categoryId === a.categoryId) c.categoryId = null;
        this.emitServer(s);
      }
    }
  }
  async moveChannel(a: { channelId: T.Id; categoryId: T.Id | null; position: number }): Promise<void> {
    const { server, channel } = this.channelById(a.channelId);
    channel.categoryId = a.categoryId;
    channel.position = a.position;
    this.emitServer(server);
  }
  async moveCategory(a: { categoryId: T.Id; position: number }): Promise<void> {
    const s = this.servers.find((x) => x.categories.some((c) => c.id === a.categoryId));
    if (!s) return;
    const all = [...s.categories].sort((x, y) => x.position - y.position);
    const [k] = all.splice(all.findIndex((c) => c.id === a.categoryId), 1);
    all.splice(a.position, 0, k);
    all.forEach((c, i) => (c.position = i));
    this.emit({ type: "server.updated", server: structuredClone(s) });
  }
  async setCategoryCollapsed(a: { categoryId: T.Id; collapsed: boolean }): Promise<void> {
    for (const s of this.servers) {
      const k = s.categories.find((c) => c.id === a.categoryId);
      if (k) k.collapsed = a.collapsed;
    }
  }
  async setChannelMuted(a: { channelId: T.Id; muted: boolean; seconds: number | null }): Promise<void> {
    const { server, channel } = this.channelById(a.channelId);
    channel.muted = a.muted;
    channel.mutedUntil = a.muted && a.seconds ? Date.now() + a.seconds * 1000 : null;
    this.emitServer(server);
  }

  // ---------- Rôles et modération ----------
  async createRole(a: { serverId: T.Id; name: string }): Promise<T.Role> {
    const s = this.server(a.serverId);
    const r: T.Role = { id: newId("r"), name: a.name, color: null, hoist: false, mentionable: false, position: 1, permissions: [] };
    for (const x of s.roles) if (x.id !== s.id) x.position++;
    s.roles.push(r);
    this.emitServer(s);
    return clone(r);
  }
  async updateRole(a: Parameters<Backend["updateRole"]>[0]): Promise<T.Role> {
    const s = this.server(a.serverId);
    const r = s.roles.find((x) => x.id === a.roleId) ?? fail("unknown_role");
    const { serverId: _s, roleId: _r, ...patch } = a;
    Object.assign(r, patch);
    this.emitServer(s);
    return clone(r);
  }
  async deleteRole(a: { serverId: T.Id; roleId: T.Id }): Promise<void> {
    const s = this.server(a.serverId);
    s.roles = s.roles.filter((r) => r.id !== a.roleId);
    for (const m of s.members) m.roleIds = m.roleIds.filter((x) => x !== a.roleId);
    this.emitServer(s);
  }
  async reorderRoles(a: { serverId: T.Id; roleIds: T.Id[] }): Promise<void> {
    const s = this.server(a.serverId);
    a.roleIds.forEach((id, i) => {
      const r = s.roles.find((x) => x.id === id);
      if (r && r.id !== s.id) r.position = a.roleIds.length - i;
    });
    this.emitServer(s);
  }
  async setMemberRoles(a: { serverId: T.Id; userId: T.Id; roleIds: T.Id[] }): Promise<void> {
    const s = this.server(a.serverId);
    const m = s.members.find((x) => x.userId === a.userId);
    if (m) m.roleIds = a.roleIds;
    this.emitServer(s);
  }
  async kickMember(a: { serverId: T.Id; userId: T.Id }): Promise<void> {
    const s = this.server(a.serverId);
    s.members = s.members.filter((m) => m.userId !== a.userId);
    this.emitServer(s);
  }
  private bans: T.Ban[] = [{ serverId: "s_copains", userId: "u_ronchon", reason: "Messages répétés dans tous les salons", bannedAt: Date.now() - 40 * DAY, bannedBy: ME_ID }];
  async banMember(a: { serverId: T.Id; userId: T.Id; reason?: string; deleteMessagesSeconds: number }): Promise<void> {
    await this.kickMember(a);
    this.bans.unshift({ serverId: a.serverId, userId: a.userId, reason: a.reason ?? "", bannedAt: Date.now(), bannedBy: ME_ID });
  }
  async unbanMember(a: { serverId: T.Id; userId: T.Id }): Promise<void> {
    this.bans = this.bans.filter((b) => b.serverId !== a.serverId || b.userId !== a.userId);
  }
  /** « ?exclu » : je suis exclu du Club de lecture. */
  private timeoutTimers = new Map<string, ReturnType<typeof setTimeout>>();
  async timeoutMember(a: { serverId: T.Id; userId: T.Id; seconds: number | null }): Promise<void> {
    const s = this.server(a.serverId);
    const m = s.members.find((x) => x.userId === a.userId) ?? fail("Cette personne n'est pas membre.");
    if (s.ownerId === a.userId || s.roles.some((r) => m.roleIds.includes(r.id) && r.permissions.includes("ADMINISTRATOR"))) fail("Cette personne ou ce rôle est au-dessus de toi.");
    m.timeoutUntil = a.seconds ? Date.now() + a.seconds * 1000 : null;
    const key = `${a.serverId}/${a.userId}`;
    clearTimeout(this.timeoutTimers.get(key));
    if (a.seconds && a.seconds < 86_400)
      this.timeoutTimers.set(
        key,
        setTimeout(() => {
          m.timeoutUntil = null;
          this.emitServer(s);
        }, a.seconds * 1000),
      );
    this.audit.unshift({ id: newId("o"), at: Date.now(), userId: ME_ID, action: a.seconds ? "member_timeout" : "member_timeout_end", targetId: a.userId, targetName: this.users[a.userId]?.displayName, details: a.seconds ? [`Durée : ${a.seconds < 3600 ? `${Math.round(a.seconds / 60)} min` : a.seconds < 86_400 ? `${a.seconds / 3600} h` : `${a.seconds / 86_400} j`}`] : [] });
    this.emitServer(s);
  }
  private audit = seedAudit();
  async listAuditLog(a: { serverId: T.Id; userId?: T.Id; action?: string; before?: T.Id; limit: number }): Promise<{ entries: T.AuditEntry[]; hasMore: boolean }> {
    await latency();
    if (this.query.get("journal") === "erreur") fail("Le journal n'a pas pu être lu.");
    const all = (a.serverId === "s_copains" ? this.audit : []).filter((e) => (!a.userId || e.userId === a.userId) && (!a.action || e.action === a.action));
    const from = a.before ? all.findIndex((e) => e.id === a.before) + 1 : 0;
    return clone({ entries: all.slice(from, from + a.limit), hasMore: all.length > from + a.limit });
  }
  async listBans(a: { serverId: T.Id }): Promise<T.Ban[]> {
    await latency();
    return clone(this.bans.filter((b) => b.serverId === a.serverId));
  }

  // ---------- Emojis ----------
  async uploadEmoji(a: { serverId: T.Id; name: string; path: string }): Promise<T.CustomEmoji> {
    const s = this.server(a.serverId);
    const e: T.CustomEmoji = { id: newId("e"), serverId: s.id, name: a.name, image: this.imageRef(a.path), animated: describePath(a.path).mime === "image/gif", createdBy: ME_ID };
    s.emojis.push(e);
    this.emitServer(s);
    return clone(e);
  }
  async renameEmoji(a: { serverId: T.Id; emojiId: T.Id; name: string }): Promise<void> {
    const s = this.server(a.serverId);
    const e = s.emojis.find((x) => x.id === a.emojiId);
    if (e) e.name = a.name;
    this.emitServer(s);
  }
  async deleteEmoji(a: { serverId: T.Id; emojiId: T.Id }): Promise<void> {
    const s = this.server(a.serverId);
    s.emojis = s.emojis.filter((x) => x.id !== a.emojiId);
    this.emitServer(s);
  }

  // ---------- Autocollants ----------
  private stickers: T.MySticker[] = [];
  async listMyStickers(): Promise<T.MySticker[]> {
    return clone(this.stickers);
  }
  async addMySticker(a: { path: string; name: string }): Promise<T.Id> {
    await latency();
    if (this.stickers.length >= 60) fail("60 autocollants au plus : supprimes-en un d'abord.");
    const id = newId("st");
    this.stickers.push({ id, name: a.name.trim(), url: this.imageRef(a.path).url, animated: describePath(a.path).mime === "image/gif" });
    return id;
  }
  async keepSticker(a: { attachmentId: T.Id; name: string }): Promise<T.Id> {
    const att = Object.values(this.messages).flat().flatMap((m) => m.attachments).find((x) => x.id === a.attachmentId);
    const url = att?.preview?.url ?? fail("Ce fichier n'est pas encore arrivé.");
    if (this.stickers.some((s) => s.url === url)) fail("Cet autocollant est déjà dans les tiens.");
    const id = newId("st");
    this.stickers.push({ id, name: a.name, url, animated: false });
    return id;
  }
  async renameMySticker(a: { id: T.Id; name: string }): Promise<void> {
    const s = this.stickers.find((x) => x.id === a.id) ?? fail("Cet autocollant n'existe plus.");
    s.name = a.name.trim();
  }
  async deleteMySticker(a: { id: T.Id }): Promise<void> {
    this.stickers = this.stickers.filter((x) => x.id !== a.id);
  }
  async uploadSticker(a: { serverId: T.Id; path: string; name: string }): Promise<T.ServerSticker> {
    await latency();
    const s = this.server(a.serverId);
    if (s.stickers.length >= 50) fail("50 autocollants au plus sur un serveur.");
    const st: T.ServerSticker = { id: newId("e"), serverId: s.id, name: a.name.trim(), image: this.imageRef(a.path), animated: describePath(a.path).mime === "image/gif", createdBy: ME_ID };
    s.stickers.push(st);
    this.emitServer(s);
    return clone(st);
  }
  async sendSticker(a: { channelId: T.Id; stickerId: T.Id; fromServerId?: T.Id; replyTo?: T.Id }): Promise<T.Message> {
    const mine = a.fromServerId ? undefined : this.stickers.find((x) => x.id === a.stickerId);
    const theirs = a.fromServerId ? this.server(a.fromServerId).stickers.find((x) => x.id === a.stickerId) : undefined;
    const name = mine?.name ?? theirs?.name ?? fail("Cet autocollant n'existe plus.");
    const url = mine?.url ?? theirs!.image.url;
    const sent = await this.sendMessage({ channelId: a.channelId, content: "", replyTo: a.replyTo, filePaths: [], once: false });
    const msg = this.findMessage(a.channelId, sent.id);
    msg.sticker = { name };
    msg.attachments = [{ id: newId("at"), name: "autocollant.png", size: 40_000, mime: "image/png", width: 320, height: 320, state: "available", progress: 1, preview: { id: newId("b"), url, mime: "image/png" } }];
    this.emit({ type: "message.created", message: clone(msg) });
    return clone(msg);
  }

  // ---------- Table de sons ----------
  async uploadSound(a: { serverId: T.Id; name: string; path: string; emoji: string | null; volume: number }): Promise<T.ServerSound> {
    await wait(400);
    const s = this.server(a.serverId);
    if (s.sounds.length >= 24) fail("La table de sons est pleine : 24 au plus.");
    const snd: T.ServerSound = { id: newId("n"), serverId: s.id, name: a.name.trim(), audio: { ...this.imageRef(a.path), mime: "audio/ogg" }, emoji: a.emoji ?? undefined, volume: a.volume, createdBy: ME_ID, createdAt: Date.now() };
    s.sounds.push(snd);
    this.emitServer(s);
    return clone(snd);
  }
  async deleteSound(a: { serverId: T.Id; soundId: T.Id }): Promise<void> {
    const s = this.server(a.serverId);
    s.sounds = s.sounds.filter((x) => x.id !== a.soundId);
    this.emitServer(s);
  }
  // ---------- Bots ----------
  async createBotInvite(a: { serverId: T.Id; permissions: T.Permission[]; readChannelIds: T.Id[] }): Promise<T.Invite> {
    return this.createServerInvite({ serverId: a.serverId, maxUses: 1, expiresInSeconds: 86400 });
  }
  async createEvent({ serverId, ...e }: Parameters<Backend["createEvent"]>[0]): Promise<T.ServerEvent> {
    await wait(200);
    const s = this.server(serverId);
    const event: T.ServerEvent = { ...e, id: newId("v"), byUserId: ME_ID, goingIds: [] };
    s.events = [...s.events, event].sort((a, b) => a.startsAt - b.startsAt);
    this.emitServer(s);
    return clone(event);
  }
  async updateEvent({ serverId, eventId, ...e }: Parameters<Backend["updateEvent"]>[0]): Promise<T.ServerEvent> {
    const s = this.server(serverId);
    s.events = s.events.map((x) => (x.id === eventId ? { ...x, ...e } : x)).sort((a, b) => a.startsAt - b.startsAt);
    this.emitServer(s);
    return clone(s.events.find((x) => x.id === eventId) ?? fail("Cet événement n'existe plus."));
  }
  async deleteEvent(a: { serverId: T.Id; eventId: T.Id }): Promise<void> {
    const s = this.server(a.serverId);
    s.events = s.events.filter((x) => x.id !== a.eventId);
    this.emitServer(s);
  }
  async joinEvent(a: { serverId: T.Id; eventId: T.Id; going: boolean }): Promise<void> {
    const s = this.server(a.serverId);
    s.events = s.events.map((x) => (x.id === a.eventId ? { ...x, goingIds: [...x.goingIds.filter((u) => u !== ME_ID), ...(a.going ? [ME_ID] : [])] } : x));
    this.emitServer(s);
  }
  async moveMember(a: { channelId: T.Id; userId: T.Id; toChannelId: T.Id }): Promise<void> {
    await this.disconnectMember(a);
  }
  async getBotTraces(a: { botId: T.Id }): Promise<T.BotTrace[]> {
    const at = (min: number) => Date.now() - min * 60_000;
    return a.botId !== "u_robot" ? [] : [{ at: at(95), kind: "message", text: "", channelId: "c_general" }, { at: at(12), kind: "command", text: "/sondage question : Raclette ?", channelId: "c_general" }, { at: at(11), kind: "component", text: "oui", channelId: "c_general" }];
  }
  async setBot({ serverId, userId, ...more }: Parameters<Backend["setBot"]>[0]): Promise<T.Server> {
    await wait(200);
    const s = this.server(serverId);
    s.bots = s.bots.map((b) => (b.userId === userId ? { ...b, ...more, readingIds: more.readAll ? s.channels.map((c) => c.id) : (more.readChannelIds ?? b.readChannelIds) } : b));
    this.emitServer(s);
    return clone(s);
  }
  async askBot(a: { channelId: T.Id; botId: T.Id; data: any }): Promise<T.Id> {
    const interactionId = newId("i");
    const say = (answer: T.BotAnswer, ms = 350) => setTimeout(() => this.emit({ type: "bot.answer", interactionId, channelId: a.channelId, botId: a.botId, answer }), ms);
    const button = (id: string, label: string, style: "primary" | "secondary" | "success" | "danger" = "secondary"): T.RichPart => ({ type: "button", id, label, style, disabled: false });
    const d = a.data;
    if (d.kind === "autocomplete") say({ type: "choices", choices: ["Raclette ce soir ?", "On joue à quoi ?", "Qui vient samedi ?"].filter((x) => x.toLowerCase().includes(String(d.options.question ?? "").toLowerCase())).map((x) => ({ name: x, value: x })) }, 120);
    else if (d.name === "sondage") {
      setTimeout(() => {
        const msg: T.Message = {
          id: newId(), channelId: a.channelId, authorId: a.botId, kind: "default", content: "", createdAt: Date.now(), attachments: [], reactions: [], pinned: false, mentionsMe: false, mentionEveryone: false, delivery: "delivered", readBy: [], once: null,
          rich: {
            fallback: true,
            reply: { user: ME_ID, command: "/sondage" },
            embeds: [{ title: d.options.question, description: "Réponds avec les boutons, ou choisis dans le menu.", color: "#3b6ef5", fields: [{ name: "Oui", value: "**3** votes", inline: true }, { name: "Non", value: "**1** vote", inline: true }], footer: "Fin dans 24 heures" }],
            components: [
              { type: "row", components: [button("oui", "Oui", "success"), button("non", "Non", "danger"), button("avis", "Expliquer"), { type: "menu", items: [{ id: "fin", label: "Terminer", danger: true }] }] },
              { type: "row", components: [{ type: "select", id: "jour", placeholder: "Quel jour ?", min: 1, max: 2, disabled: false, options: ["Vendredi", "Samedi", "Dimanche"].map((x) => ({ label: x, value: x, default: false })) }] },
            ],
          },
        };
        (this.messages[a.channelId] ??= []).push(msg);
        this.emit({ type: "message.created", message: clone(msg) });
      }, 300);
      say({ type: "done" });
    } else if (d.name === "avis" || d.componentId === "avis")
      say({ type: "form", id: "f1", form: { id: "avis", title: "Ton avis", components: [
        { type: "label", label: "Qu'en penses-tu ?", description: "Le bot seul lira ta réponse.", component: { type: "input", id: "texte", multiline: true, min: 3, max: 500, required: true, placeholder: "Écris ici" } },
        { type: "label", label: "Ta note", component: { type: "radio", id: "note", required: true, options: ["Bien", "Moyen"].map((x) => ({ label: x, value: x, default: false })) } },
        { type: "label", label: "Avec qui ?", component: { type: "userSelect", id: "qui", min: 0, max: 3, disabled: false } },
      ] } });
    else if (d.kind === "form") say({ type: "message", id: newId(), content: "Merci, ton avis est **enregistré**." });
    else {
      say({ type: "wait" }, 150);
      say({ type: "message", id: newId(), content: d.commandKind === "user" ? "Cette personne a **120 points**." : d.commandKind === "message" ? "*Traduction :* bonjour tout le monde" : "C'est noté !", components: [{ type: "row", components: [button("annuler", "Annuler")] }] }, 1200);
    }
    return interactionId;
  }

  // ---------- Webhooks ----------
  private dmHooks: Record<T.Id, T.Webhook[]> = {};
  private hooksOf(a: T.WebhookPlace): T.Webhook[] {
    return a.dmId ? (this.dmHooks[a.dmId] ??= []) : this.server(a.serverId!).webhooks;
  }
  async createWebhook(a: T.WebhookPlace & { channelId?: T.Id; name: string; avatarPath?: string | null; everyone?: boolean; carrierId?: T.Id }): Promise<{ id: T.Id }> {
    await wait(300);
    const id = newId("w");
    this.hooksOf(a).push({ id, channelId: a.dmId ?? a.channelId!, name: a.name.trim(), avatar: a.avatarPath ? this.imageRef(a.avatarPath) : undefined, everyone: !!a.everyone, ownerId: a.carrierId ?? ME_ID, createdAt: Date.now() });
    if (a.serverId) this.emitServer(this.server(a.serverId));
    return { id };
  }
  async updateWebhook(a: T.WebhookPlace & { webhookId: T.Id; channelId?: T.Id; name: string; avatarPath?: string | null; everyone?: boolean }): Promise<{ id: T.Id }> {
    await wait(300);
    const w = this.hooksOf(a).find((x) => x.id === a.webhookId) ?? fail("Ce webhook n'existe plus.");
    Object.assign(w, { channelId: a.dmId ?? a.channelId, name: a.name.trim(), everyone: !!a.everyone });
    if (a.avatarPath !== undefined) w.avatar = a.avatarPath ? this.imageRef(a.avatarPath) : undefined;
    if (a.serverId) this.emitServer(this.server(a.serverId));
    return { id: w.id };
  }
  async deleteWebhook(a: T.WebhookPlace & { webhookId: T.Id }): Promise<void> {
    const all = this.hooksOf(a);
    all.splice(all.findIndex((x) => x.id === a.webhookId), 1);
    if (a.serverId) this.emitServer(this.server(a.serverId));
  }
  async listWebhooks(a: { dmId: T.Id }): Promise<T.Webhook[]> {
    return clone(this.dmHooks[a.dmId] ?? []);
  }
  async webhookAddress(a: T.WebhookPlace & { webhookId: T.Id }): Promise<string> {
    await latency();
    this.settings.webhooksLocal = true;
    return `http://127.0.0.1:${this.settings.webhookPort}/api/webhooks/${a.webhookId}/DEMONSTRATION`;
  }
  async renewWebhookAddress(a: T.WebhookPlace & { webhookId: T.Id }): Promise<string> {
    return this.webhookAddress(a);
  }
  private mine: T.MySound[] = [];
  async listMySounds(): Promise<T.MySound[]> {
    return clone(this.mine);
  }
  async addMySound(a: { name: string; path: string; emoji: string | null; volume: number }): Promise<T.Id> {
    await latency();
    const id = newId("mine");
    this.mine.push({ id, name: a.name, emoji: a.emoji, volume: a.volume, url: this.imageRef(a.path).url });
    return id;
  }
  async updateMySound(a: { id: T.Id; name?: string; emoji?: string | null; volume?: number }): Promise<void> {
    const s = this.mine.find((x) => x.id === a.id) ?? fail("Ce son n'existe plus.");
    if (a.name !== undefined) s.name = a.name;
    if (a.emoji !== undefined) s.emoji = a.emoji;
    if (a.volume !== undefined) s.volume = a.volume;
  }
  async deleteMySound(a: { id: T.Id }): Promise<void> {
    this.mine = this.mine.filter((x) => x.id !== a.id);
    if (this.settings.entranceSound === a.id) this.settings.entranceSound = null;
  }
  async setServerProfile(a: Parameters<Backend["setServerProfile"]>[0]): Promise<T.Server> {
    await latency();
    const s = this.server(a.serverId);
    const m = s.members.find((x) => x.userId === ME_ID) ?? fail("serveur introuvable");
    if (a.nickname !== undefined) m.nickname = a.nickname || undefined;
    if (a.avatarPath !== undefined) m.avatar = a.avatarPath ? this.imageRef(a.avatarPath) : undefined;
    if (a.bannerPath !== undefined) m.banner = a.bannerPath ? this.imageRef(a.bannerPath) : undefined;
    if (a.bio !== undefined) m.bio = a.bio || undefined;
    if (a.theme !== undefined) m.theme = a.theme ?? undefined;
    this.emitServer(s);
    return clone(s);
  }
  async playSound(a: { soundId: T.Id }): Promise<void> {
    if (!this.call) fail("Rejoins un appel pour jouer un son.");
    const me = this.voice[this.call.channelId]?.find((x) => x.userId === ME_ID);
    if (!me || me.selfMute || me.selfDeaf || me.serverMute) fail("Réactive ton micro et ton casque pour jouer un son.");
    const own = this.mine.find((x) => "mine:" + x.id === a.soundId);
    this.emit({ type: "voice.sound", channelId: this.call.channelId, userId: ME_ID, soundId: a.soundId, sound: own && { url: own.url, emoji: own.emoji, volume: own.volume, entry: false } });
  }

  // ---------- Capsule temporelle ----------
  async createCapsule(a: { channelId: T.Id; content: string; filePaths: string[]; opensAt: T.Millis; dateLabel: string }): Promise<T.Message> {
    if (a.opensAt < Date.now() + 4 * MIN) fail("Choisis une date au moins 5 minutes plus tard.");
    const m = await this.sendMessage({ channelId: a.channelId, content: `⏳ Capsule temporelle, à ouvrir le ${a.dateLabel}`, filePaths: [], once: false });
    const card = this.findMessage(a.channelId, m.id);
    const files = a.filePaths.map((p) => ({ name: describePath(p).name, size: describePath(p).size }));
    card.capsule = { opensAt: a.opensAt, opened: false, content: a.content, files };
    // En démonstration, elle s'ouvre si l'on attend (limite des minuteurs : 24 jours).
    setTimeout(async () => {
      const live = (this.messages[a.channelId] ?? []).find((x) => x.id === m.id);
      if (!live?.capsule) return;
      const opened = await this.sendMessage({ channelId: a.channelId, content: a.content, replyTo: m.id, filePaths: a.filePaths, once: false });
      this.findMessage(a.channelId, opened.id).opens = m.id;
      live.capsule = { opensAt: a.opensAt, opened: true };
      this.emitMessage(live);
    }, Math.min(a.opensAt - Date.now(), 2 ** 31 - 1));
    this.emitMessage(card);
    return clone(card);
  }
  async cancelCapsule(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    await this.deleteMessage(a);
  }

  // ---------- Album ----------
  async listMedia(a: { channelId: T.Id; before?: string; limit: number }): Promise<T.MediaPage> {
    await latency();
    const items: T.MediaItem[] = [];
    let nextBefore: string | null = null;
    for (const m of [...this.readable(a.channelId)].reverse()) {
      if (m.once || (a.before && `${m.createdAt}:${m.id}` >= a.before)) continue;
      const media = m.attachments.filter((x) => /^(image|video)\//.test(x.mime));
      if (!media.length) continue;
      if (items.length >= a.limit) {
        const last = items[items.length - 1];
        nextBefore = `${last.createdAt}:${last.messageId}`;
        break;
      }
      for (const x of media) items.push({ messageId: m.id, authorId: m.authorId, createdAt: m.createdAt, attachment: x, thumb: x.mime.startsWith("image/") ? (x.preview?.url ?? null) : null });
    }
    return clone({ items, nextBefore });
  }

  // ---------- Sondages ----------
  async sendPoll(a: { channelId: T.Id; question: string; options: string[]; multi: boolean; durationHours: number | null }): Promise<T.Message> {
    const m = await this.sendMessage({ channelId: a.channelId, content: "", filePaths: [], once: false });
    const real = this.findMessage(a.channelId, m.id);
    real.poll = {
      question: a.question.trim(),
      options: a.options.map((text) => ({ text: text.trim(), votes: 0, voterIds: [] })),
      multi: a.multi,
      endsAt: a.durationHours ? Date.now() + a.durationHours * 3_600_000 : null,
      closed: false,
      mine: [],
    };
    // Les autres répondent peu à peu.
    const others = this.participantsOf(a.channelId).filter((id) => id !== ME_ID);
    others.slice(0, 6).forEach((id, i) =>
      setTimeout(() => {
        if (!real.poll || !this.messages[a.channelId]?.includes(real)) return;
        const o = real.poll.options[i % real.poll.options.length];
        o.voterIds.push(id);
        o.votes++;
        this.emitMessage(real);
      }, 2500 + i * 1800),
    );
    return clone(real);
  }
  async votePoll(a: { channelId: T.Id; messageId: T.Id; choices: number[] }): Promise<void> {
    await latency();
    const m = this.findMessage(a.channelId, a.messageId);
    const p = m.poll ?? fail("Ce sondage n'existe plus.");
    if (p.endsAt && p.endsAt <= Date.now()) fail("Ce sondage est terminé.");
    p.options.forEach((o, i) => {
      o.voterIds = o.voterIds.filter((id) => id !== ME_ID);
      if (a.choices.includes(i)) o.voterIds.push(ME_ID);
      o.votes = o.voterIds.length;
    });
    p.mine = [...a.choices];
    this.emitMessage(m);
  }

  // ---------- Messages ----------
  async listMessages(a: { channelId: T.Id; before?: T.Id; after?: T.Id; limit: number }): Promise<T.MessagePage> {
    await wait(a.before || a.after ? 350 : 120);
    const all = this.readable(a.channelId);
    if (a.after) {
      const from = all.findIndex((m) => m.id === a.after) + 1;
      if (!from) fail("Ce message vient d'être supprimé.");
      return { messages: clone(all.slice(from, from + a.limit)), hasMoreBefore: true, hasMoreAfter: from + a.limit < all.length };
    }
    let end = all.length;
    if (a.before) {
      const idx = all.findIndex((m) => m.id === a.before);
      end = idx < 0 ? all.length : idx;
    }
    const start = Math.max(0, end - a.limit);
    return { messages: clone(all.slice(start, end)), hasMoreBefore: start > 0, hasMoreAfter: end < all.length };
  }
  async getMessagesAround(a: { channelId: T.Id; messageId: T.Id; limit: number }): Promise<T.MessagePage> {
    await latency();
    const all = this.readable(a.channelId);
    const idx = Math.max(0, all.findIndex((m) => m.id === a.messageId));
    const half = Math.floor(a.limit / 2);
    const start = Math.max(0, idx - half);
    return { messages: clone(all.slice(start, idx + half + 1)), hasMoreBefore: start > 0, hasMoreAfter: idx + half + 1 < all.length };
  }
  async sendMessage(a: { channelId: T.Id; content: string; replyTo?: T.Id; filePaths: string[]; silent?: boolean; once: boolean; voice?: T.VoiceInfo }): Promise<T.Message> {
    const list = (this.messages[a.channelId] ??= []);
    const reply = a.replyTo ? list.find((m) => m.id === a.replyTo) : undefined;
    // Durée de la conversation et durée de mes messages : la plus courte gagne.
    const delays = [this.ephemeralFor(a.channelId), this.settings.myMessagesExpire].filter((x) => x !== null);
    const ephemeral = delays.length ? Math.min(...delays) : null;
    const msg: T.Message = {
      id: newId(),
      channelId: a.channelId,
      authorId: ME_ID,
      kind: "default",
      content: a.content,
      createdAt: Date.now(),
      replyTo: reply ? { messageId: reply.id, authorId: reply.authorId, excerpt: reply.poll ? `Sondage : ${reply.poll.question}` : reply.attachments.some((x) => x.voice) ? "Message vocal" : reply.content.slice(0, 120), deleted: false } : undefined,
      attachments: a.filePaths.map((p) => {
        const f = describePath(p);
        if (a.voice) return { id: newId("at"), name: "message-vocal.ogg", size: f.size, mime: "audio/ogg", state: "available" as const, progress: 1, preview: { id: newId("b"), url: this.imageRef(p).url, mime: "audio/ogg" }, voice: clone(a.voice) };
        return {
          id: newId("at"),
          name: f.name,
          size: f.size,
          mime: f.mime,
          state: "uploading" as const,
          progress: 0,
          preview: f.previewUrl ? { id: newId("b"), url: f.previewUrl, mime: f.mime } : undefined,
        };
      }),
      reactions: [],
      pinned: false,
      mentionsMe: false,
      mentionEveryone: a.content.includes("@everyone"),
      expiresAt: ephemeral ? Date.now() + ephemeral * 1000 : undefined,
      delivery: "sending",
      readBy: [],
      once: a.once ? "sealed" : null,
    };
    if (a.once) this.seal(msg);
    list.push(msg);
    const failNow = /\béchec\b/i.test(a.content) || this.connection === "offline";
    setTimeout(() => {
      msg.delivery = failNow ? "failed" : "sent";
      this.emitMessage(msg);
      if (!failNow) setTimeout(() => this.markDelivered(msg), 900);
    }, 450 + (this.settings.delayMessages ? Math.random() * 2000 : 0));
    for (const att of msg.attachments) if (!att.voice) this.simulateTransfer(msg, att);
    const dm = this.dms.find((d) => d.id === a.channelId);
    if (dm) {
      dm.lastMessageAt = msg.createdAt;
      this.emit({ type: "dm.updated", dm: clone(dm) });
    }
    return clone(msg);
  }
  private ephemeralFor(channelId: string): number | null {
    const dm = this.dms.find((d) => d.id === channelId);
    if (dm) return dm.ephemeralSeconds;
    for (const s of this.servers) {
      const c = s.channels.find((x) => x.id === channelId);
      if (c) return c.ephemeralSeconds;
    }
    return null;
  }
  private markDelivered(msg: T.Message) {
    msg.delivery = "delivered";
    this.emitMessage(msg);
    const dm = this.dms.find((d) => d.id === msg.channelId && d.kind === "dm");
    if (dm && this.users[dm.memberIds[0]]?.status !== "offline") {
      setTimeout(() => {
        msg.delivery = "read";
        msg.readBy = [dm.memberIds[0]];
        if (msg.once) msg.once = "opened";
        this.emitMessage(msg);
      }, 2500);
    }
  }
  private simulateTransfer(msg: T.Message, att: T.Attachment) {
    const timer = setInterval(() => {
      att.progress = Math.min(1, att.progress + 0.2 + Math.random() * 0.2);
      if (att.progress >= 1) {
        att.state = "available";
        clearInterval(timer);
      }
      this.emit({ type: "transfer.progress", attachmentId: att.id, progress: att.progress, state: att.state });
      if (att.state === "available") this.emitMessage(msg);
    }, 300);
  }
  async editMessage(a: { channelId: T.Id; messageId: T.Id; content: string }): Promise<T.Message> {
    await latency();
    const m = this.findMessage(a.channelId, a.messageId);
    m.content = a.content;
    m.editedAt = Date.now();
    this.emitMessage(m);
    return clone(m);
  }
  async deleteMessage(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    this.messages[a.channelId] = (this.messages[a.channelId] ?? []).filter((m) => m.id !== a.messageId);
    for (const m of this.messages[a.channelId]) {
      if (m.replyTo?.messageId === a.messageId) {
        m.replyTo.deleted = true;
        this.emitMessage(m);
      }
    }
    this.emit({ type: "message.deleted", channelId: a.channelId, messageId: a.messageId });
  }
  private sameEmoji(x: T.EmojiRef, y: T.EmojiRef) {
    return x.customId ? x.customId === y.customId : x.unicode === y.unicode;
  }
  async addReaction(a: { channelId: T.Id; messageId: T.Id; emoji: T.EmojiRef; burst?: boolean }): Promise<void> {
    const m = this.findMessage(a.channelId, a.messageId);
    const r = m.reactions.find((x) => this.sameEmoji(x.emoji, a.emoji));
    if (r) {
      if (r.me) return;
      r.me = true;
      r.count++;
      r.userIds.push(ME_ID);
      if (a.burst) r.superIds.push(ME_ID);
    } else m.reactions.push({ emoji: a.emoji, count: 1, me: true, userIds: [ME_ID], superIds: a.burst ? [ME_ID] : [] });
    this.emitMessage(m);
  }
  async clearReactions(a: { channelId: T.Id; messageId: T.Id; emoji?: T.EmojiRef }): Promise<void> {
    const m = this.messages[a.channelId]?.find((x) => x.id === a.messageId);
    if (!m) return;
    m.reactions = a.emoji ? m.reactions.filter((r) => (r.emoji.customId ?? r.emoji.unicode) !== (a.emoji!.customId ?? a.emoji!.unicode)) : [];
    this.emit({ type: "message.updated", message: clone(m) });
  }
  async removeReaction(a: { channelId: T.Id; messageId: T.Id; emoji: T.EmojiRef }): Promise<void> {
    const m = this.findMessage(a.channelId, a.messageId);
    const r = m.reactions.find((x) => this.sameEmoji(x.emoji, a.emoji));
    if (!r || !r.me) return;
    r.me = false;
    r.count--;
    r.userIds = r.userIds.filter((u) => u !== ME_ID);
    r.superIds = r.superIds.filter((u) => u !== ME_ID);
    if (r.count <= 0) m.reactions = m.reactions.filter((x) => x !== r);
    this.emitMessage(m);
  }
  async pinMessage(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    const m = this.findMessage(a.channelId, a.messageId);
    m.pinned = true;
    this.emitMessage(m);
    const sys: T.Message = { id: newId(), channelId: a.channelId, authorId: ME_ID, kind: "pin", content: "", createdAt: Date.now(), attachments: [], reactions: [], pinned: false, mentionsMe: false, mentionEveryone: false, delivery: "sent", readBy: [], once: null };
    this.messages[a.channelId].push(sys);
    this.emit({ type: "message.created", message: clone(sys) });
  }
  async unpinMessage(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    const m = this.findMessage(a.channelId, a.messageId);
    m.pinned = false;
    this.emitMessage(m);
  }
  async listPins(a: { channelId: T.Id }): Promise<T.Message[]> {
    await wait(200);
    return clone(this.readable(a.channelId).filter((m) => m.pinned).reverse());
  }
  async searchMessages(q: T.SearchQuery): Promise<T.Message[]> {
    await wait(300);
    const text = fold(q.text.trim());
    let channels: string[];
    if (q.scope.channelId) channels = [q.scope.channelId];
    else if (q.scope.dmId) channels = [q.scope.dmId];
    else if (q.scope.serverId) channels = this.server(q.scope.serverId).channels.map((c) => c.id);
    else channels = Object.keys(this.messages);
    const out: T.Message[] = [];
    for (const c of channels) {
      for (const m of this.readable(c)) {
        if (m.kind !== "default" || m.once) continue;
        if (text && !fold(m.content).includes(text) && !m.attachments.some((x) => fold(x.name).includes(text))) continue;
        if (q.before && m.createdAt > q.before) continue;
        if (q.fromUserId && m.authorId !== q.fromUserId) continue;
        if (q.hasAttachment && !m.attachments.length) continue;
        if (q.pinnedOnly && !m.pinned) continue;
        out.push(m);
      }
    }
    return clone(out.sort((x, y) => y.createdAt - x.createdAt).slice(0, 100));
  }
  async markRead(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    this.activeChannel = a.channelId;
    const dm = this.dms.find((d) => d.id === a.channelId);
    if (dm && a.messageId) dm.lastReadMessageId = a.messageId;
    if (dm && (dm.unread || dm.mentionCount)) {
      dm.unread = false;
      dm.mentionCount = 0;
      this.emit({ type: "dm.updated", dm: clone(dm) });
      return;
    }
    for (const s of this.servers) {
      const c = s.channels.find((x) => x.id === a.channelId);
      if (c && a.messageId) c.lastReadMessageId = a.messageId;
      if (c && (c.unread || c.mentionCount)) {
        c.unread = false;
        c.mentionCount = 0;
        s.mentionCount = s.channels.reduce((n, x) => n + x.mentionCount, 0);
        s.unread = s.channels.some((x) => x.unread && !x.muted);
        this.emitServer(s);
      }
    }
  }
  async markUnread(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    const list = this.messages[a.channelId] ?? [];
    const i = list.findIndex((m) => m.id === a.messageId);
    if (i < 0) return;
    const before = list[i - 1]?.id;
    const mentions = list.slice(i).filter((m) => m.mentionsMe).length;
    const dm = this.dms.find((d) => d.id === a.channelId);
    if (dm) {
      Object.assign(dm, { unread: true, mentionCount: list.length - i, lastReadMessageId: before });
      this.emit({ type: "dm.updated", dm: clone(dm) });
      return;
    }
    for (const s of this.servers) {
      const c = s.channels.find((x) => x.id === a.channelId);
      if (!c) continue;
      Object.assign(c, { unread: true, mentionCount: mentions, lastReadMessageId: before });
      s.unread = true;
      s.mentionCount = s.channels.reduce((n, x) => n + x.mentionCount, 0);
      this.emitServer(s);
    }
  }
  async wipeMyMessages(a: { spaceId: T.Id }): Promise<void> {
    await wait(500);
    const ids = this.servers.find((s) => s.id === a.spaceId)?.channels.map((c) => c.id) ?? [a.spaceId];
    const threads = this.threads.filter((t) => ids.includes(t.parentChannelId)).map((t) => t.id);
    for (const cid of [...ids, ...threads])
      for (const m of (this.messages[cid] ?? []).filter((x) => x.authorId === ME_ID)) await this.deleteMessage({ channelId: cid, messageId: m.id });
  }
  async setTyping(): Promise<void> {}
  async resendMessage(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    const m = this.findMessage(a.channelId, a.messageId);
    m.delivery = "sending";
    this.emitMessage(m);
    setTimeout(() => {
      m.delivery = this.connection === "offline" ? "failed" : "sent";
      this.emitMessage(m);
      if (m.delivery === "sent") setTimeout(() => this.markDelivered(m), 900);
    }, 700);
  }

  // ---------- Forums ----------
  /** Étiquettes des sujets publiés pendant la démonstration. */
  private postTags = new Map<T.Id, number[]>();
  async listForumPosts(a: { channelId: T.Id }): Promise<T.ForumPost[]> {
    await latency();
    return this.threads
      .filter((t) => t.parentChannelId === a.channelId)
      .map((t) => {
        const root = this.messages[a.channelId]?.find((m) => m.id === t.rootMessageId);
        const replies = this.messages[t.id] ?? [];
        return {
          threadId: t.id,
          rootMessageId: root?.id ?? "",
          title: t.name,
          authorId: root?.authorId ?? t.ownerId,
          excerpt: root?.content.slice(0, 200) ?? "",
          thumbnail: root?.attachments.find((x) => x.mime.startsWith("image/")),
          replies: replies.length,
          createdAt: t.createdAt,
          lastActivityAt: replies.at(-1)?.createdAt ?? t.createdAt,
          unread: false,
          pinned: !!root?.pinned,
          archived: t.archived,
          tags: this.postTags.get(t.id) ?? [],
        };
      });
  }
  async createForumPost(a: { channelId: T.Id; title: string; content: string; filePaths: string[]; tags: number[] }): Promise<T.Id> {
    const root = await this.sendMessage({ channelId: a.channelId, content: a.content, filePaths: a.filePaths, once: false });
    const th = await this.createThread({ channelId: a.channelId, messageId: root.id, name: a.title.trim() });
    this.postTags.set(th.id, a.tags);
    return th.id;
  }

  // ---------- Fils ----------
  async createThread(a: { channelId: T.Id; messageId: T.Id | null; name: string }): Promise<T.Thread> {
    await latency();
    const th: T.Thread = { id: newId("t"), parentChannelId: a.channelId, rootMessageId: a.messageId ?? "", name: a.name, ownerId: ME_ID, archived: false, messageCount: 0, memberIds: [ME_ID], createdAt: Date.now(), lastMessageAt: Date.now() };
    this.threads.push(th);
    this.messages[th.id] = [];
    if (a.messageId) {
      const m = this.findMessage(a.channelId, a.messageId);
      m.threadId = th.id;
      this.emitMessage(m);
    }
    const sys: T.Message = { id: newId(), channelId: a.channelId, authorId: ME_ID, kind: "thread_created", content: a.name, threadId: th.id, createdAt: Date.now(), attachments: [], reactions: [], pinned: false, mentionsMe: false, mentionEveryone: false, delivery: "sent", readBy: [], once: null };
    this.messages[a.channelId].push(sys);
    this.emit({ type: "message.created", message: clone(sys) });
    this.emit({ type: "thread.updated", thread: clone(th) });
    return clone(th);
  }
  async listThreads(a: { channelId: T.Id }): Promise<T.Thread[]> {
    await latency();
    return clone(this.threads.filter((t) => t.parentChannelId === a.channelId));
  }
  async deleteThread(a: { threadId: T.Id }): Promise<void> {
    const t = this.threads.find((x) => x.id === a.threadId) ?? fail("Ce fil n'existe plus.");
    this.threads = this.threads.filter((x) => x !== t);
    this.emit({ type: "thread.removed", threadId: t.id, parentChannelId: t.parentChannelId });
  }
  async closePoll(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    const m = this.messages[a.channelId]?.find((x) => x.id === a.messageId);
    if (!m?.poll) return;
    m.poll = { ...m.poll, closed: true, endsAt: Date.now() };
    this.emit({ type: "message.updated", message: clone(m) });
  }
  async updateThread(a: { threadId: T.Id; name?: string; archived?: boolean }): Promise<T.Thread> {
    const th = this.threads.find((t) => t.id === a.threadId) ?? fail("unknown_thread");
    if (a.name !== undefined) th.name = a.name;
    if (a.archived !== undefined) th.archived = a.archived;
    this.emit({ type: "thread.updated", thread: clone(th) });
    return clone(th);
  }
  async joinThread(a: { threadId: T.Id }): Promise<void> {
    const th = this.threads.find((t) => t.id === a.threadId);
    if (th && !th.memberIds.includes(ME_ID)) {
      th.memberIds.push(ME_ID);
      this.emit({ type: "thread.updated", thread: clone(th) });
    }
  }
  async leaveThread(a: { threadId: T.Id }): Promise<void> {
    const th = this.threads.find((t) => t.id === a.threadId);
    if (th) {
      th.memberIds = th.memberIds.filter((x) => x !== ME_ID);
      this.emit({ type: "thread.updated", thread: clone(th) });
    }
  }

  // ---------- Mises à jour (démo : « ?maj » dans l'adresse) ----------
  async updateCheck(a: { manual: boolean }): Promise<T.UpdateInfo> {
    await new Promise((r) => setTimeout(r, 400));
    const there = new URLSearchParams(location.search).has("maj") && (a.manual || this.settings.autoUpdate);
    return { configured: true, current: "0.1.0", version: there ? "0.2.0" : null, notes: "- Partage d'écran plus net\n- Les fils archivés se rouvrent d'un clic\n- Correction du compteur de messages non lus", size: 24_600_000 };
  }
  async updateInstall(a: { onProgress: (v: number) => void }): Promise<void> {
    for (let i = 1; i <= 40; i++) {
      await new Promise((r) => setTimeout(r, 60));
      a.onProgress(i / 40);
    }
  }

  // ---------- Fichiers ----------
  async pickFiles(a: { multiple: boolean; images?: boolean }): Promise<string[]> {
    return pickBrowserFiles(a.multiple, a.images);
  }
  async pickSavePath(a: { defaultName: string }): Promise<string | null> {
    return `C:\\Users\\demo\\Documents\\${a.defaultName}`;
  }
  async clipboardFiles(): Promise<string[]> {
    return [];
  }
  async stageFile(a: { name: string; bytes: Uint8Array }): Promise<string> {
    const mime = describePath(a.name).mime;
    return registerFile(new File([a.bytes as BlobPart], a.name, { type: mime })).path;
  }
  async downloadAttachment(a: { attachmentId: T.Id }): Promise<void> {
    for (const list of Object.values(this.messages))
      for (const m of list) {
        const att = m.attachments.find((x) => x.id === a.attachmentId);
        if (!att) continue;
        att.state = "downloading";
        att.progress = 0;
        this.emitMessage(m);
        this.simulateTransfer(m, att);
      }
  }
  async openExternal(a: { url: string }): Promise<void> {
    window.open(a.url, "_blank", "noopener,noreferrer");
  }
  async saveAttachment(a: { attachmentId: T.Id }): Promise<string | null> {
    await wait(300);
    this.emit({ type: "toast", level: "info", text: "Fichier enregistré dans Téléchargements." });
    return `C:\\Users\\demo\\Downloads\\${a.attachmentId}`;
  }
  async cancelTransfer(a: { attachmentId: T.Id }): Promise<void> {
    this.emit({ type: "transfer.progress", attachmentId: a.attachmentId, progress: 0, state: "failed" });
  }

  // ---------- Vocal et appels ----------
  // Les autres participants sont simulés : leur image est dessinée puis encodée par le vrai moteur
  // (lib/call/demo.ts), pour exercer toute la chaîne de réception.
  private call: T.CallSession | null = null;
  private peers = new DemoPeers();
  private callTimers: ReturnType<typeof setTimeout>[] = [];

  private vs(userId: T.Id, channelId: T.Id, p: Partial<T.VoiceState> = {}): T.VoiceState {
    return { userId, channelId, selfMute: false, selfDeaf: false, serverMute: false, serverDeaf: false, video: false, streaming: false, speaking: false, joinedAt: Date.now(), directUnavailable: false, whisperingToMe: false, ...p };
  }
  private emitVoice(channelId: T.Id) {
    const states = this.voice[channelId] ?? [];
    this.emit({ type: "voice.updated", channelId, states: clone(states) });
    if (this.call?.channelId === channelId) {
      this.call.participants = clone(states);
      this.peers.update(states.filter((s) => s.userId !== ME_ID));
      this.whisperGone();
      this.micGone();
    }
  }
  async setWhisper(a: { userIds: T.Id[] }): Promise<void> {
    if (!this.call) fail("Rejoins un appel pour chuchoter.");
    const others = (this.voice[this.call.channelId] ?? []).filter((s) => s.userId !== ME_ID);
    if (!a.userIds.every((id) => others.some((s) => s.userId === id))) fail("Cette personne n'est plus dans l'appel.");
    if (!this.call.whisper.length && a.userIds.length && others.length < 2) fail("On chuchote à partir de trois dans l'appel.");
    this.call.whisper = [...new Set(a.userIds)];
    this.emit({ type: "call.updated", call: clone(this.call) });
  }
  private mic(change: (m: T.MicShare) => void) {
    if (!this.call) return;
    change(this.call.mic);
    this.emit({ type: "call.updated", call: clone(this.call) });
  }
  async micAsk(a: { userId: T.Id }): Promise<void> {
    if (!this.call) fail("Cette personne n'est plus dans l'appel.");
    const r = this.call.mic.borrow.find((x) => x.userId === a.userId);
    if (r?.state === "no") fail("Cette personne a refusé pour cet appel.");
    if (r) return;
    this.mic((m) => m.borrow.push({ userId: a.userId, state: "waiting" }));
    const refuse = this.query.has("refus");
    this.later(1500, () => this.mic((m) => m.borrow.forEach((x) => x.userId === a.userId && (x.state = refuse ? "no" : "yes"))));
  }
  async micAnswer(a: { userId: T.Id; accept: boolean }): Promise<void> {
    this.mic((m) => {
      m.asks = m.asks.filter((x) => x !== a.userId);
      m.lent = m.lent.filter((x) => x !== a.userId);
      if (a.accept) m.lent.push(a.userId);
      else m.used = m.used.filter((x) => x !== a.userId);
    });
  }
  async micPass(a: { userId: T.Id; on: boolean }): Promise<void> {
    if (a.on && this.call?.mic.borrow.find((x) => x.userId === a.userId)?.state !== "yes") fail("Il faut d'abord son accord.");
    this.mic((m) => {
      m.passing = m.passing.filter((x) => x !== a.userId);
      if (a.on) m.passing.push(a.userId);
    });
  }
  private film(f: T.FilmView | undefined) {
    if (!this.call) return;
    this.call.film = f;
    this.emit({ type: "call.updated", call: clone(this.call) });
  }
  async previewVideo(a: { path: string }): Promise<string> {
    return a.path;
  }
  async filmOpen(a: { messageId: T.Id; attachmentId: T.Id }): Promise<void> {
    if (!this.call) fail("Rejoins un appel pour lancer le cinéma.");
    const order = (this.call.film?.order ?? -1) + 2;
    this.film({ ...a, by: ME_ID, playing: false, positionMs: 0, order, joined: true, viewers: (this.voice[this.call.channelId] ?? []).map((s) => ({ userId: s.userId, percent: s.userId === ME_ID ? 0 : 100 })) });
  }
  async filmState(a: { attachmentId: T.Id; playing: boolean; positionMs: number }): Promise<void> {
    const f = this.call?.film;
    if (f?.attachmentId !== a.attachmentId) fail("Ce film n'est plus là.");
    this.film({ ...f, playing: a.playing, positionMs: a.positionMs, order: f.order + 1, by: ME_ID });
  }
  async filmReady(a: { attachmentId: T.Id; percent: number }): Promise<void> {
    const f = this.call?.film;
    if (f?.attachmentId !== a.attachmentId) return;
    this.film({ ...f, viewers: f.viewers.map((v) => (v.userId === ME_ID ? { ...v, percent: a.percent } : v)) });
  }
  async filmJoin(a: { attachmentId: T.Id; join: boolean }): Promise<void> {
    const f = this.call?.film;
    if (f?.attachmentId !== a.attachmentId) return;
    const others = f.viewers.filter((v) => v.userId !== ME_ID);
    this.film({ ...f, joined: a.join, viewers: a.join ? [...others, { userId: ME_ID, percent: 0 }] : others });
  }
  /** Comme le cœur : la personne visée part, le chuchotement s'arrête et le micro se coupe. */
  private whisperGone() {
    if (!this.call?.whisper.length) return;
    const here = new Set((this.voice[this.call.channelId] ?? []).map((s) => s.userId));
    const gone = this.call.whisper.find((id) => !here.has(id));
    if (!gone) return;
    this.call.whisper = this.call.whisper.filter((id) => here.has(id));
    if (!this.call.whisper.length) this.emit({ type: "voice.whisperStopped", userId: gone });
    this.emit({ type: "call.updated", call: clone(this.call) });
  }
  private micGone() {
    const m = this.call?.mic;
    if (!m) return;
    const here = new Set((this.voice[this.call!.channelId] ?? []).map((s) => s.userId));
    const keep = (l: T.Id[]) => l.filter((id) => here.has(id));
    this.call!.mic = { asks: keep(m.asks), lent: keep(m.lent), used: keep(m.used), passing: keep(m.passing), borrow: m.borrow.filter((r) => here.has(r.userId)) };
  }
  private patch(userId: T.Id, p: Partial<T.VoiceState>) {
    const s = this.call && this.voice[this.call.channelId]?.find((x) => x.userId === userId);
    if (!s) return;
    Object.assign(s, p);
    this.emitVoice(s.channelId);
  }
  private patchMe(p: Partial<T.VoiceState>) {
    if (!this.call) return;
    const s = this.voice[this.call.channelId]?.find((x) => x.userId === ME_ID);
    if (!s) return;
    Object.assign(s, p);
    this.emitVoice(this.call.channelId);
  }
  private later(ms: number, fn: () => void) {
    this.callTimers.push(setTimeout(fn, ms));
  }

  async joinVoice(a: { channelId: T.Id }): Promise<T.CallSession> {
    await wait(250);
    const states = (this.voice[a.channelId] ??= []);
    if (!states.some((s) => s.userId === ME_ID)) states.push(this.vs(ME_ID, a.channelId));
    this.call = { channelId: a.channelId, serverId: this.servers.find((s) => s.channels.some((c) => c.id === a.channelId))?.id, participants: clone(states), startedAt: Date.now(), ping: 32, quality: "good", ringing: [], declined: [], answered: states.length > 1, whisper: [], mic: { asks: [], lent: [], used: [], borrow: [], passing: [] }, passage: this.settings.openPort && !this.settings.relayCalls ? "open" : "off" };
    this.emit({ type: "call.updated", call: clone(this.call) });
    this.emitVoice(a.channelId);
    // Le ping bouge un peu, comme en vrai.
    const beat = () => {
      if (!this.call) return;
      this.call.ping = 26 + Math.round(Math.random() * 14);
      this.emit({ type: "call.updated", call: clone(this.call) });
      this.later(2000, beat);
    };
    this.later(2000, beat);
    return clone(this.call);
  }
  async startDmCall(a: { dmId: T.Id; video: boolean }): Promise<T.CallSession> {
    this.voice[a.dmId] = [];
    const session = await this.joinVoice({ channelId: a.dmId });
    // Les personnes appelées décrochent l'une après l'autre (« ?refus » : elles refusent).
    const others = this.participantsOf(a.dmId).filter((id) => id !== ME_ID);
    const live = this.call!;
    session.ringing = live.ringing = [...others];
    this.emit({ type: "call.updated", call: clone(live) });
    others.forEach((id, i) =>
      this.later(3000 + i * 1500, () => {
        live.ringing = live.ringing.filter((x) => x !== id);
        if (this.query.has("refus")) live.declined.push(id);
        else live.answered = true;
        this.emit({ type: "call.updated", call: clone(live) });
        if (this.query.has("refus")) return;
        this.voice[a.dmId].push(this.vs(id, a.dmId, { video: a.video }));
        this.emitVoice(a.dmId);
      }),
    );
    return session;
  }
  async acceptCall(a: { dmId: T.Id }): Promise<T.CallSession> {
    return this.joinVoice({ channelId: a.dmId });
  }
  async declineCall(a: { dmId: T.Id }): Promise<void> {
    this.voice[a.dmId] = [];
    this.emitVoice(a.dmId);
  }
  /** Simulation : quelqu'un m'appelle (window.__declinedMock.incomingCall). */
  private simulateCall(dmId = "dm_brindille", video = false) {
    const from = this.participantsOf(dmId).find((id) => id !== ME_ID)!;
    this.voice[dmId] = [this.vs(from, dmId, { video })];
    this.emitVoice(dmId);
    this.emit({ type: "call.incoming", dmId, fromUserId: from });
  }
  async leaveVoice(): Promise<void> {
    this.callTimers.forEach(clearTimeout);
    this.callTimers = [];
    this.peers.update([]);
    const left = this.call?.channelId;
    this.call = null;
    for (const [cid, states] of Object.entries(this.voice)) {
      if (!states.some((s) => s.userId === ME_ID)) continue;
      // Un appel privé s'arrête quand je pars ; un salon vocal continue sans moi.
      this.voice[cid] = this.dms.some((d) => d.id === cid) ? [] : states.filter((s) => s.userId !== ME_ID);
      this.emitVoice(cid);
    }
    if (left) this.emit({ type: "call.updated", call: null });
  }
  async setSelfMute(a: { muted: boolean }): Promise<void> {
    this.patchMe({ selfMute: a.muted });
  }
  async setSelfDeaf(a: { deafened: boolean }): Promise<void> {
    this.patchMe({ selfDeaf: a.deafened });
  }
  async setVideo(a: { enabled: boolean }): Promise<void> {
    this.patchMe({ video: a.enabled });
  }
  async setScreenShare(a: { enabled: boolean }): Promise<void> {
    this.patchMe({ streaming: a.enabled });
  }
  async listMediaDevices(): Promise<T.MediaDevice[]> {
    const list = (await navigator.mediaDevices?.enumerateDevices()) ?? [];
    return list.map((d) => ({ id: d.deviceId, label: d.label, kind: d.kind }));
  }
  async listScreenSources(): Promise<{ id: string; name: string; thumbnail?: string; kind: "screen" | "window" }[]> {
    return []; // le sélecteur du système (getDisplayMedia) s'en charge
  }
  async getVoiceStates(): Promise<Record<T.Id, T.VoiceState[]>> {
    await latency();
    return clone(this.voice);
  }
  async serverMuteMember(a: { channelId: T.Id; userId: T.Id; muted: boolean }): Promise<void> {
    const s = this.voice[a.channelId]?.find((x) => x.userId === a.userId);
    if (s) s.serverMute = a.muted;
    this.emitVoice(a.channelId);
  }
  async disconnectMember(a: { channelId: T.Id; userId: T.Id }): Promise<void> {
    this.voice[a.channelId] = (this.voice[a.channelId] ?? []).filter((s) => s.userId !== a.userId);
    this.emitVoice(a.channelId);
  }

  // ---------- Médias d'appel ----------
  sendMediaFrame(frame: Uint8Array): void {
    this.peers.onFrame(frame);
  }
  subscribeMedia(handler: (frame: Uint8Array) => void): () => void {
    return this.peers.subscribe(handler);
  }

  // ---------- Réglages ----------
  async getSettings(): Promise<T.Settings> {
    return clone(this.settings);
  }
  async updateSettings(a: { patch: Partial<T.Settings> }): Promise<T.Settings> {
    if (a.patch.hideTor && !this.lyrebird) fail("bridges_missing");
    const tor = this.settings.torEnabled;
    Object.assign(this.settings, a.patch);
    this.torChanged(tor);
    return clone(this.settings);
  }
  async addRelay(a: { ticket: string; label: string }): Promise<T.RelayConfig> {
    await wait(500);
    const ticket = a.ticket.trim();
    if (!/^declined-relais:.{8,}$/.test(ticket)) fail("Ce ticket n'est pas valide. Copie la ligne entière affichée par le relais.");
    const r: T.RelayConfig = { url: `https://relais-${ticket.length}.example`, label: a.label || "Relais", isMine: false, community: false, online: true, mailbox: null };
    this.settings.relays.push(r);
    return clone(r);
  }
  async removeRelay(a: { url: string }): Promise<void> {
    this.settings.relays = this.settings.relays.filter((r) => r.url !== a.url);
  }
  async testRelay(): Promise<{ ok: boolean; latencyMs: number | null; error?: string }> {
    await wait(600);
    return { ok: true, latencyMs: 28 };
  }
  // Démonstration dans l'adresse : « ?communaute=0 » (version sans ce relais), « ?communaute=ferme » (il refuse).
  private communityAt = 0;
  async getCommunityRelay(a: { retry?: boolean } = {}): Promise<T.CommunityRelay> {
    const demo = this.query.get("communaute");
    const s = this.settings;
    const mine = s.relays.find((r) => r.community);
    if (demo === "0") return { available: false, state: "off", error: null };
    if (!s.communityRelay || s.relays.some((r) => r.isMine && !r.community)) {
      this.communityAt = 0;
      s.relays = s.relays.filter((r) => !r.community);
      return { available: true, state: s.communityRelay ? "replaced" : "off", error: null };
    }
    if (mine) return { available: true, state: "ready", error: null };
    if (!s.torEnabled) return { available: true, state: "tor", error: null };
    if (!this.communityAt || a.retry) this.communityAt = Date.now();
    if (Date.now() - this.communityAt < 4000) return { available: true, state: "asking", error: null };
    if (demo === "ferme") return { available: true, state: "error", error: "Le relais de la communauté est fermé en ce moment." };
    s.relays.unshift({ url: `http://${"a".repeat(56)}.onion/`, label: "Relais de la communauté", isMine: true, community: true, online: true, mailbox: { usedBytes: 1_200_000, quotaBytes: 40 * 2 ** 20, waiting: 0 } });
    return { available: true, state: "ready", error: null };
  }
  async getSecurityStatus(): Promise<T.SecurityStatus> {
    return { captureProtection: true, recordingSoftware: [], official: true, fingerprint: this.me.fingerprint, vaultParams: "Argon2id 256 Mo, 3 passes", lastBackupAt: this.lastBackupAt, remoteControl: this.remote };
  }

  // ---------- Mode fantôme et protections ----------
  // Démonstration dans l'adresse : « ?usb=missing », « ?usb=present », « ?remote=AnyDesk »,
  // « ?erreurs=9 » : la prochaine erreur efface tout.
  private usbKey = this.query.has("usb");
  private usbPresent = this.query.get("usb") !== "missing";
  private remote: string[] = this.query.get("remote")?.split(",") ?? [];
  private errors = Number(this.query.get("erreurs") ?? 0);
  private retryAt = 0;
  private duress: { password: string; username: string; displayName: string } | null = null;
  private hiddenCode: string | null = null;
  private hiddenOpen = false;
  /** Conversation cachée rouverte depuis la liste d'amis : elle paraît neuve à partir de cet instant. */
  private fresh = new Map<T.Id, number>();
  private secrets = new Map<T.Id, { content: string; attachments: T.Attachment[] }>();
  private before: T.Settings | null = null;

  private async emitSecurity() {
    this.emit({ type: "security.updated", status: await this.getSecurityStatus() });
  }
  private setUsb(present: boolean) {
    this.usbPresent = present;
    if (this.usbKey && !present && this.phase === "unlocked") void this.lock();
  }
  /** Coffre neuf et vide ouvert par le mot de passe de contrainte. */
  private startEmpty(d: { password: string; username: string; displayName: string }) {
    this.password = d.password;
    this.duress = null;
    this.usbKey = false;
    this.hiddenCode = null;
    this.errors = 0;
    this.lastBackupAt = null;
    this.users = {};
    this.servers = [];
    this.dms = [];
    this.messages = {};
    this.threads = [];
    this.voice = {};
    this.invites = [];
    this.settings = { ...this.settings, ...PRESETS[1].values, ghostMode: false, relays: [] };
    this.me = { ...seedMe(), username: d.username, displayName: d.displayName, avatar: undefined, bio: "", customStatus: undefined, bannerColor: undefined, style: { custom: {} }, createdAt: Date.now() };
  }
  private hiddenChannel(id: T.Id): boolean {
    if (this.hiddenOpen) return false;
    const parent = this.threads.find((t) => t.id === id)?.parentChannelId ?? id;
    return !!this.dms.find((d) => d.id === parent)?.hidden || !!this.servers.find((s) => s.channels.some((c) => c.id === parent))?.hidden;
  }
  private readable(channelId: T.Id): T.Message[] {
    const all = this.messages[channelId] ?? [];
    if (!this.hiddenChannel(channelId)) return all;
    const since = this.fresh.get(channelId);
    return since ? all.filter((m) => m.createdAt >= since) : [];
  }
  /** Rien de ce qui concerne une conversation cachée ne sort du cœur tant qu'elle est fermée. */
  private concealed(e: T.CoreEvent): boolean {
    if (this.hiddenOpen) return false;
    if (e.type === "server.updated") return e.server.hidden;
    if (e.type === "dm.updated") return e.dm.hidden;
    const id = e.type === "message.created" || e.type === "message.updated" ? e.message.channelId : "channelId" in e ? e.channelId : e.type === "thread.updated" ? e.thread.parentChannelId : null;
    return !!id && !this.fresh.has(id) && this.hiddenChannel(id);
  }
  private seal(m: T.Message) {
    if (m.once === "sealed") this.secrets.set(m.id, { content: m.content, attachments: m.attachments });
    m.content = "";
    m.attachments = [];
  }

  async applyPreset(a: { preset: T.PresetId }): Promise<T.Settings> {
    await latency();
    const tor = this.settings.torEnabled;
    const voice = this.settings.voiceChange;
    Object.assign(this.settings, PRESETS.find((p) => p.id === a.preset)!.values);
    if (a.preset === "ghost" && voice !== "off") this.settings.voiceChange = "report";
    this.torChanged(tor);
    return clone(this.settings);
  }
  async setGhostMode(a: { on: boolean }): Promise<T.Settings> {
    await latency();
    const tor = this.settings.torEnabled;
    if (a.on && !this.settings.ghostMode) {
      this.before = clone(this.settings);
      this.settings = { ...this.settings, ...PRESETS[2].values, voiceChange: this.before.voiceChange === "off" ? "off" : "report", ghostMode: true };
    } else if (!a.on && this.settings.ghostMode) {
      this.settings = { ...(this.before ?? { ...this.settings, ...PRESETS[1].values }), relays: this.settings.relays, ghostMode: false };
      this.before = null;
    }
    this.torChanged(tor);
    return clone(this.settings);
  }
  // « ?tor » : connexion lente ; « ?tor=echec » : elle échoue ; « ?sanslyrebird » : programme des ponts absent.
  private tor: T.TorStatus = { status: "off", error: null };
  private torTimer?: ReturnType<typeof setTimeout>;
  private lyrebird = !this.query.has("sanslyrebird");
  private bridges: string[] = [];
  private setTor(status: T.TorStatus["status"], error: string | null = null) {
    this.tor = { status, error };
    this.emit({ type: "tor.status", status, error });
  }
  private startTor(end: "ready" | "failed" = "ready", ms = 4000) {
    this.setTor("connecting");
    clearTimeout(this.torTimer);
    this.torTimer = setTimeout(() => (end === "ready" ? this.setTor("ready") : this.setTor("failed", "Tor est injoignable. Ta connexion le bloque peut-être.")), end === "ready" ? ms : 1500);
  }
  private torChanged(before: boolean) {
    if (this.settings.torEnabled === before) return;
    if (this.settings.torEnabled) return this.startTor();
    clearTimeout(this.torTimer);
    this.setTor("off");
  }
  async rest(_: { on: boolean }): Promise<void> {}
  /** Pas de fenêtre dans le navigateur : le dernier contenu reste lisible pour les essais. */
  overlay: T.OverlayContent | null = null;
  async overlayUpdate(a: { content: T.OverlayContent | null }): Promise<{ missing: string[] }> {
    this.overlay = a.content;
    return { missing: [] };
  }
  async overlayAvatar(_: { url: string }): Promise<void> {}
  async idleMs(): Promise<number> {
    return 0;
  }
  private icon = "bleu";
  async appIcon(a: { name?: string }): Promise<string> {
    return (this.icon = a.name ?? this.icon);
  }
  async copyText(a: { text: string; guard: boolean }): Promise<void> {
    await navigator.clipboard.writeText(a.text);
  }
  // Téléphone : un PC n'a rien de tout cela.
  async softLock(): Promise<void> {
    return this.lock();
  }
  async phoneState(): Promise<T.PhoneState | null> {
    return null;
  }
  /** Démonstration dans l'adresse : « ?veille=1 » : un téléphone chargé, avec les noms longs qu'on y trouve. */
  async phoneWatch(): Promise<T.PhoneWatch | null> {
    if (!this.query.has("veille")) return null;
    return {
      accessibility: [{ name: "Gestionnaire de mots de passe", tool: false, trusted: false }, { name: "TalkBack", tool: true, trusted: true }],
      listeners: ["Galaxy Wearable", "Gestionnaire de batterie", "Android Auto"],
      builtinListeners: ["Lien avec Windows", "Modes et routines", "One UI Home"],
      keyboard: "Clavier Samsung",
      samsung: true,
      rooted: false,
      unlocked: false,
      screenLock: true,
      patchDays: 45,
    };
  }
  async phoneAsk(): Promise<boolean> {
    return false;
  }
  async phoneOpenMode(): Promise<void> {}
  async phonePhotos(): Promise<string[]> {
    return [];
  }
  async phoneCamera(): Promise<File | null> {
    return null;
  }
  async phoneRoutes(): Promise<T.AudioRoute[]> {
    return [];
  }
  async phoneRoute(): Promise<void> {}
  onPhoneRequest(): () => void {
    return () => {};
  }
  private firewall: T.FirewallState = "unset";
  async firewallStatus(): Promise<T.FirewallState> {
    return this.firewall;
  }
  async firewallAllow(): Promise<boolean> {
    await latency();
    this.firewall = "allowed";
    return true;
  }
  async torStatus(): Promise<T.TorStatus> {
    return clone(this.tor);
  }
  async torBridges(): Promise<T.TorBridges> {
    return { program: this.lyrebird, bridges: [...this.bridges] };
  }
  async torSetBridges(a: { text: string }): Promise<void> {
    await latency();
    const lines = a.text.split("\n").map((l) => l.trim().replace(/^Bridge /, "")).filter((l) => l && !l.startsWith("#"));
    const bad = lines.find((l) => !/^(obfs4|webtunnel|snowflake) /.test(l));
    if (bad) fail(`Ce pont n'est pas déguisé, il serait reconnu comme du Tor : « ${bad.slice(0, 40)} ». Il faut une ligne obfs4, webtunnel ou snowflake.`);
    this.bridges = lines;
  }
  async getProtection(): Promise<T.Protection> {
    const hidden = [...this.dms, ...this.servers].filter((x) => x.hidden).length;
    return { duress: !!this.duress, usbKey: this.usbKey, hiddenCount: this.hiddenOpen ? hidden : 0, hiddenOpen: this.hiddenOpen, hiddenCode: !!this.hiddenCode };
  }
  async setDuressPassword(a: { current: string; duress: string | null; username: string; displayName: string }): Promise<void> {
    await wait(900);
    if (a.current !== this.password) fail("wrong_password");
    if (a.duress === this.password) fail("same_password");
    this.duress = a.duress ? { password: a.duress, username: a.username, displayName: a.displayName } : null;
  }
  async listUsbDrives(): Promise<T.UsbDrive[]> {
    await latency();
    // « ?cles=0 » : aucune clé branchée.
    if (this.query.get("cles") === "0") return [];
    return [
      { path: "E:\\", label: "SANDISK", freeMb: 28_400 },
      { path: "F:\\", label: "", freeMb: 912 },
    ];
  }
  async enableUsbKey(a: { password: string; drive: string }): Promise<void> {
    await wait(900);
    if (a.password !== this.password) fail("wrong_password");
    this.usbKey = this.usbPresent = true;
  }
  async disableUsbKey(a: { password: string }): Promise<void> {
    await wait(900);
    if (a.password !== this.password) fail("wrong_password");
    this.usbKey = false;
  }
  async setHiddenCode(a: { current: string | null; code: string | null }): Promise<void> {
    await wait(500);
    if (this.hiddenCode !== a.current) fail("wrong_code");
    this.hiddenCode = a.code;
    if (a.code === null) {
      for (const x of [...this.dms, ...this.servers]) x.hidden = false;
      this.hiddenOpen = false;
      this.emit({ type: "hidden.changed" });
    }
  }
  async hideConversation(a: { id: T.Id; hidden: boolean; code?: string }): Promise<void> {
    await latency();
    if (a.code) {
      if (this.hiddenCode && this.hiddenCode !== a.code) fail("wrong_code");
      this.hiddenCode = a.code;
    }
    const x = this.dms.find((d) => d.id === a.id) ?? this.server(a.id);
    x.hidden = a.hidden;
    this.fresh.delete(a.id);
    this.emit({ type: "hidden.changed" });
  }
  async openHidden(a: { code: string }): Promise<void> {
    await wait(400);
    if (!this.hiddenCode || a.code !== this.hiddenCode) fail("wrong_code");
    this.hiddenOpen = true;
    this.fresh.clear();
    this.emit({ type: "hidden.changed" });
  }
  async closeHidden(): Promise<void> {
    this.hiddenOpen = false;
    this.emit({ type: "hidden.changed" });
  }
  async openOnce(a: { channelId: T.Id; messageId: T.Id }): Promise<T.Message> {
    await wait(300);
    const m = this.findMessage(a.channelId, a.messageId);
    const secret = this.secrets.get(m.id);
    if (!secret || m.once !== "sealed") fail("unknown_message");
    m.once = "opened";
    this.emitMessage(m);
    return clone({ ...m, ...secret });
  }
  async closeOnce(a: { channelId: T.Id; messageId: T.Id }): Promise<void> {
    this.secrets.delete(a.messageId);
  }
  async getConnectionState(): Promise<T.ConnectionState> {
    return this.connection;
  }
}

export { MIN };
