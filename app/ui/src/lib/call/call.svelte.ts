// État de l'appel pour l'interface : relie le cœur (qui est là, muet, vidéo…), le moteur média et l'écran.
import { diagnose, Steady, type Trouble } from "./diagnose";
import { haptic } from "../util/haptics";
import { SvelteSet } from "svelte/reactivity";
import type * as T from "../api/types";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../api";
import { core, errorText } from "../state/core.svelte";
import { nav } from "../state/nav.svelte";
import { ui } from "../state/ui.svelte";
import { videoChoice, SCREEN_PRESETS, type ScreenQuality } from "./codecs";
import { devices } from "./devices.svelte";
import type { NoiseMode } from "./denoise";
import { MediaEngine, type Link } from "./engine";
import { hexId, hexToBytes, type VideoKind } from "./frame";
import { sounds } from "./sounds";
import { isPhone } from "../util/platform";

const NOTICE_KEY = "declined.callIpNotice2"; // 2 : vaut aussi avec Tor, depuis que les appels peuvent passer en direct
const RING_MS = 45_000;

interface Volumes {
  voice: Record<T.Id, number>;
  stream: Record<T.Id, number>;
  muted: Record<T.Id, true>;
  streamMuted: Record<T.Id, true>;
}

// Ancien emplacement, en clair sur le disque, avec les identifiants des contacts : effacé sans être relu.
// Les volumes sont maintenant dans les réglages chiffrés.
localStorage.removeItem("declined.callVolumes");

/** Une vignette : la personne (caméra ou avatar) ou son partage d'écran. */
export interface Tile {
  key: string;
  kind: VideoKind;
  state: T.VoiceState;
}

/** Conversion identité ↔ 32 octets ; remplacée par demo.ts hors de l'appli. */
interface Ids {
  decode(b: Uint8Array): string;
  encode(id: string): Uint8Array | null;
}

class CallStore {
  readonly channelId = $derived(core.call?.channelId ?? null);
  readonly participants = $derived<T.VoiceState[]>(core.call ? (core.voice[core.call.channelId] ?? core.call.participants) : []);
  readonly mine = $derived(this.participants.find((s) => core.isMe(s.userId)));
  readonly dm = $derived(core.dm(this.channelId));
  readonly server = $derived(this.channelId ? core.serverOfChannel(this.channelId) : undefined);
  /** Pourquoi ça coupe, s'il y a de quoi le dire. */
  trouble = $state.raw<Trouble | null>(null);
  private steady = new Steady();
  readonly title = $derived(this.dm ? core.dmTitle(this.dm) : (core.channel(this.channelId)?.name ?? "Appel"));
  readonly hasVideo = $derived(this.participants.some((s) => s.video || s.streaming));
  readonly tiles = $derived.by<Tile[]>(() => {
    const p = this.participants;
    const user = (state: T.VoiceState): Tile => ({ key: `camera:${state.userId}`, kind: "camera", state });
    return [...p.filter((s) => s.streaming).map((state): Tile => ({ key: `screen:${state.userId}`, kind: "screen", state })), ...p.filter((s) => s.video).map(user), ...p.filter((s) => !s.video).map(user)];
  });

  /** Appel privé où je suis seul : ça sonne encore, refusé, sans réponse, ou l'autre n'y est plus. */
  readonly alone = $derived.by<"ringing" | "declined" | "unanswered" | "left" | null>(() => {
    const c = core.call;
    if (!c || !this.dm || this.participants.length > 1) return null;
    if (c.answered) return "left";
    if (c.ringing.length) return core.now - (this.mine?.joinedAt ?? c.startedAt) < RING_MS ? "ringing" : "unanswered";
    return c.declined.length ? "declined" : "left";
  });

  /** À qui je chuchote. */
  readonly whisper = $derived<T.Id[]>(core.call?.whisper ?? []);

  speaking = new SvelteSet<T.Id>();
  watching = new SvelteSet<T.Id>();
  camera = $state.raw<MediaStream | null>(null);
  screen = $state.raw<MediaStream | null>(null);
  thumbs = $state<Record<T.Id, string>>({});
  /** Caméras que je ne veux pas voir, le temps de l'appel. */
  hidden = new SvelteSet<T.Id>();
  /** L'appel occupe tout l'écran. */
  full = $state(false);
  /** Vignette agrandie. */
  focus = $state<string | null>(null);
  joining = $state<T.Id | null>(null);
  /** Dernières mesures de ping (60 au plus), pour la courbe des détails. */
  pings = $state.raw<number[]>([]);
  /** État mesuré de la liaison (ping, pertes), rafraîchi chaque seconde ; null avant la première mesure. */
  link = $state.raw<Link | null>(null);
  /** Qui regarde mon partage d'écran. En mémoire seulement, et connu de moi seul. */
  viewers = $state.raw<T.Id[]>([]);
  /** Moteur prêt : tant que c'est faux, le panneau affiche « Connexion ». */
  ready = $state(false);
  micError = $state<string | null>(null);
  incoming = $state<{ dmId: T.Id; fromUserId: T.Id } | null>(null);
  quality = $state<ScreenQuality>("1080p30");
  /** Ouvre l'avertissement « adresse IP » ; posé par CallHost. */
  askNotice: ((then: () => void) => void) | null = null;
  /** Avertissements fermés pendant cet appel (CallNotices). */
  closedNotices = $state<string[]>([]);

  /** Téléphone : sorties possibles du son (écouteur, haut-parleur, casque, Bluetooth). */
  routes = $state.raw<T.AudioRoute[]>([]);

  engine: MediaEngine | null = null;
  /** Volumes choisis pendant qu'un curseur bouge ; sinon, ceux des réglages. */
  private edited = $state.raw<Volumes | null>(null);
  private volumes = $derived<Volumes>({ voice: {}, stream: {}, muted: {}, streamMuted: {}, ...(this.edited ?? core.settings?.callVolumes) });
  private volumeTimer: ReturnType<typeof setTimeout> | null = null;
  /** Micro coupé avant de couper le casque. Inconnu après un redémarrage : on le garde coupé, jamais l'inverse. */
  private wasMuted = true;
  private ringTimer: ReturnType<typeof setTimeout> | null = null;
  private known = new Map<T.Id, { streaming: boolean }>();
  private attached: T.Id | null = null;
  /** Caméra demandée avant que le moteur soit prêt (« appel vidéo »). */
  private wantCamera = false;
  /** Partage à ouvrir dès que je suis dans l'appel. */
  private wantStream: T.Id | null = null;

  // ---------- Entrer et sortir ----------
  isIn(channelId: T.Id): boolean {
    return this.channelId === channelId;
  }

  /** Parle-t-elle ? Mesuré ici dans mon appel ; ailleurs, on suit ce que dit le cœur. */
  isSpeaking(s: T.VoiceState): boolean {
    if (s.selfMute || s.serverMute || (s.directUnavailable && !core.isMe(s.userId))) return false;
    return s.speaking || (this.channelId === s.channelId && this.speaking.has(s.userId));
  }

  private withNotice(then: () => void) {
    // Adresse IP déjà cachée : rien à annoncer.
    if (localStorage.getItem(NOTICE_KEY) || !this.askNotice || core.settings?.relayCalls) then();
    else
      this.askNotice(() => {
        localStorage.setItem(NOTICE_KEY, "1");
        then();
      });
  }

  /** Je suis en appel, mais sur un autre de mes appareils. */
  get elsewhere(): { channelId: T.Id; serverId: T.Id | null; title: string; state: T.VoiceState } | null {
    if (core.call || this.joining) return null;
    for (const [id, people] of Object.entries(core.voice)) {
      const state = people.find((p) => core.isMe(p.userId));
      if (!state) continue;
      const dm = core.dm(id);
      const server = core.servers.find((s) => s.channels.some((c) => c.id === id));
      if (dm || server) return { channelId: id, serverId: server?.id ?? null, title: dm ? core.dmTitle(dm) : `${core.channel(id)?.name ?? "Salon vocal"} / ${server!.name}`, state };
    }
    return null;
  }

  /** Continue ici cet appel ; en m'entendant arriver, l'autre appareil raccroche. */
  takeOver() {
    const e = this.elsewhere;
    if (!e) return;
    // Coupé là-bas, coupé ici : changer d'appareil n'ouvre jamais un micro.
    if (e.state.selfMute) ui.micMuted = true;
    if (e.state.selfDeaf) ui.deafened = true;
    if (e.serverId) {
      nav.openChannel(e.serverId, e.channelId);
      this.joinChannel(e.channelId);
    } else {
      nav.openDm(e.channelId);
      this.joinDm(e.channelId);
    }
  }

  joinChannel(channelId: T.Id) {
    this.enter(channelId, () => core.backend.joinVoice({ channelId }));
  }

  startDm(dmId: T.Id, video: boolean) {
    nav.openDm(dmId);
    this.enter(dmId, () => core.backend.startDmCall({ dmId, video }), video);
  }

  joinDm(dmId: T.Id) {
    this.enter(dmId, () => core.backend.joinVoice({ channelId: dmId }));
  }

  accept(video: boolean) {
    const c = this.incoming;
    if (!c) return;
    this.withNotice(() => {
      this.clearIncoming();
      nav.openDm(c.dmId);
      this.enter(c.dmId, () => core.backend.acceptCall({ dmId: c.dmId }), video);
    });
  }

  decline() {
    const c = this.incoming;
    this.clearIncoming();
    if (c) core.backend.declineCall({ dmId: c.dmId }).catch((e) => ui.toast("error", errorText(e)));
  }

  private enter(id: T.Id, connect: () => Promise<T.CallSession>, video = false) {
    if (this.isIn(id) || this.joining) return;
    this.withNotice(async () => {
      this.joining = id;
      // Avant d'entrer : Android ne laisse le micro ouvert en arrière-plan que s'il est déjà autorisé.
      if (isPhone) await core.backend.phoneAsk({ what: "microphone" }).catch(() => {});
      this.closedNotices = [];
      if (this.incoming?.dmId === id) this.clearIncoming(); // rejoint par un autre bouton que « Répondre »
      try {
        if (core.call) await core.backend.leaveVoice();
        const session = await connect();
        if (core.call?.channelId !== session.channelId) core.call = session;
        this.wantCamera = video;
        this.attach(id);
        if (ui.deafened) await core.backend.setSelfDeaf({ deafened: true });
        if (ui.micMuted) await core.backend.setSelfMute({ muted: true });
      } catch (e) {
        ui.toast("error", errorText(e));
      } finally {
        this.joining = null;
      }
    });
  }

  async hangUp() {
    haptic("raccrocher");
    try {
      await core.backend.leaveVoice();
    } catch (e) {
      ui.toast("error", errorText(e));
    }
    core.call = null; // quoi qu'il arrive, le micro et la caméra se ferment
    this.attach(null);
  }

  /** Démarre ou arrête le moteur selon l'appel vu par le cœur (idempotent). */
  attach(id: T.Id | null) {
    if (id && this.incoming?.dmId === id) this.clearIncoming(); // on y est : plus rien à décrocher
    if (id === this.attached) return;
    const old = this.engine;
    if (this.attached) sounds.play("hangup");
    this.attached = id;
    this.engine = null;
    this.ready = false;
    this.speaking.clear();
    this.watching.clear();
    this.hidden.clear();
    this.focus = null;
    this.camera = this.screen = null;
    this.thumbs = {};
    this.micError = null;
    this.known.clear();
    this.pings = [];
    this.link = null;
    this.trouble = null;
    this.steady = new Steady();
    this.viewers = [];
    this.picked = null;
    this.shareError = "";
    sounds.stopRing();
    void old?.stop();
    const s = core.settings;
    if (!id || !s || !core.me) return;
    void this.boot(id, s, core.me.userId);
  }

  private async boot(id: T.Id, s: T.Settings, me: T.Id) {
    let ids: Ids = { decode: hexId, encode: hexToBytes };
    if (!isTauri) {
      const d = await import("./demo");
      ids = { decode: d.demoIdFrom, encode: d.demoIdBytes };
    }
    if (this.attached !== id) return;
    const engine = new MediaEngine({
      me,
      send: (f) => core.backend.sendMediaFrame(f),
      subscribe: (cb) => core.backend.subscribeMedia(cb),
      decodeId: ids.decode,
      encodeId: ids.encode,
      onSpeaking: (u, on) => {
        if (on) this.speaking.add(u);
        else this.speaking.delete(u);
      },
      onLocalVideo: (kind, stream) => (this[kind] = stream),
      onScreenThumb: (u, url) => {
        if (url) this.thumbs[u] = url;
        else delete this.thumbs[u];
      },
      onError: (e) => {
        if (e.source === "mic") this.micError = e.message;
        // Dans l'écran d'appel, l'avertissement permanent suffit.
        if (e.source !== "mic" || nav.channelId !== id) ui.toast("error", e.message, 8000);
      },
      onEnded: (source) => this.ended(source),
      onLink: (l) => {
        this.link = l;
        this.trouble = this.steady.see(diagnose(l.peers), performance.now() / 1000);
        if (l.ping !== null) this.pings = [...this.pings.slice(-59), l.ping];
      },
      onViewers: (ids) => (this.viewers = ids),
      onDenoiseFailed: () => ui.toast("error", "La suppression du bruit s'est arrêtée. Ton micro continue sans elle.", 8000),
      onVoiceFailed: () => {
        this.micError = "La modification de ta voix s'est arrêtée. Ton micro est coupé pour ne pas laisser passer ta vraie voix. Choisis une autre voix dans le menu du micro.";
        ui.toast("error", this.micError, 8000);
      },
      onWake: () => void this.reopenMic(),
    });
    this.engine = engine;
    engine.audio.setConstant(s.constantCallRate);
    this.applyMute();
    this.syncShare();
    this.syncPeers();
    try {
      await engine.start({ mic: this.micOptions(s), outputId: s.outputDeviceId, outputVolume: s.outputVolume });
    } catch {
      if (this.engine === engine) ui.toast("error", "Le son de l'appel n'a pas pu démarrer. Vérifie ta sortie audio, puis rejoins l'appel.", 8000);
      return;
    }
    if (this.engine !== engine) return;
    engine.audio.setDeafened(ui.deafened, s.outputVolume);
    this.applyMute();
    this.pushVolumes();
    this.ready = true;
    void this.useShare();
    if (isPhone) void this.refreshRoutes();
    void devices.refresh(); // les noms des appareils ne sont lisibles qu'après l'autorisation
    sounds.play("join");
    const stream = this.wantStream;
    this.wantStream = null;
    if (stream && this.participants.some((p) => p.userId === stream && p.streaming)) this.watch(stream);
    if (this.wantCamera) {
      this.wantCamera = false;
      void this.toggleCamera();
    }
  }

  // ---------- Sortie du son (téléphone) ----------
  async refreshRoutes() {
    this.routes = await core.backend.phoneRoutes().catch(() => []);
  }

  async setRoute(id: number) {
    try {
      await core.backend.phoneRoute({ id });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
    await this.refreshRoutes();
  }

  // ---------- Participants ----------
  /** À chaque changement du salon : moteur, sons d'arrivée et de départ. */
  syncPeers() {
    const list = this.participants;
    this.engine?.setPeers(list);
    const next = new Map(list.map((p) => [p.userId, { streaming: p.streaming }]));
    if (this.known.size && this.ready) {
      let cue: "join" | "leave" | "streamStart" | "streamStop" | null = null;
      for (const [id, p] of next) {
        const before = this.known.get(id);
        if (!before) cue = "join";
        else if (before.streaming !== p.streaming) cue ??= p.streaming ? "streamStart" : "streamStop";
      }
      for (const id of this.known.keys()) if (!next.has(id)) cue ??= "leave";
      if (cue) sounds.play(cue);
    }
    this.known = next;
    for (const id of this.watching) if (!next.get(id)?.streaming) this.watching.delete(id);
    if (this.focus && !this.tiles.some((t) => t.key === this.focus)) this.focus = null;
    // Un modérateur m'a rendu muet ou sourd.
    this.applyMute();
  }

  // ---------- Micro et casque ----------
  private applyMute() {
    this.engine?.audio.setLive(!ui.micMuted && !this.mine?.serverMute);
    const deaf = ui.deafened || !!this.mine?.serverDeaf;
    if (this.engine && this.engine.audio.deafened !== deaf) this.engine.audio.setDeafened(deaf, core.settings?.outputVolume ?? 1);
  }

  /** Avant le test du micro : ce qu'il faudra remettre ensuite, et de quoi l'arrêter. */
  private hushed: { mic: boolean; deaf: boolean; stop: () => void } | null = null;
  /** Test du micro : je m'écoute, l'appel ne m'entend plus et je ne l'entends plus. */
  hush(stop: () => void) {
    if (!core.call || this.hushed) return;
    this.hushed = { mic: ui.micMuted, deaf: ui.deafened, stop };
    ui.micMuted = ui.deafened = true;
    this.commitMute(null, true);
  }
  unhush() {
    const h = this.hushed;
    this.hushed = null;
    if (!h) return;
    ui.micMuted = h.mic;
    ui.deafened = h.deaf;
    this.commitMute(null, true);
  }
  /** Le téléphone prend le son (appel ordinaire) : personne ne m'entend et je n'entends personne, puis tout revient. */
  hold(on: boolean) {
    if (on) this.hush(() => this.unhush());
    else this.unhush();
  }
  /** Un vrai clic sur le micro ou le casque met fin au test, qui remet d'abord les choses en place. */
  private endTest() {
    this.hushed?.stop();
  }

  toggleMute() {
    if (this.hushed) return this.endTest();
    if (this.mine?.serverMute && ui.micMuted) ui.toast("info", "Un modérateur a coupé ton micro dans ce salon.");
    haptic("micro");
    const wasDeaf = ui.deafened;
    ui.micMuted = wasDeaf ? false : !ui.micMuted;
    ui.deafened = false;
    this.commitMute(ui.micMuted ? "mute" : "unmute", wasDeaf);
  }

  toggleDeafen() {
    if (this.hushed) return this.endTest();
    haptic("micro");
    ui.deafened = !ui.deafened;
    if (ui.deafened) {
      this.wasMuted = ui.micMuted;
      ui.micMuted = true;
    } else ui.micMuted = this.wasMuted;
    this.commitMute(ui.deafened ? "deafen" : "undeafen", true);
  }

  private commitMute(cue: "mute" | "unmute" | "deafen" | "undeafen" | null, deafToo: boolean) {
    this.applyMute();
    void core.setSettings({ micMuted: ui.micMuted, deafened: ui.deafened });
    if (cue && (core.settings?.notificationSounds !== false || this.channelId)) sounds.play(cue);
    if (!core.call) return;
    const fail = (e: unknown) => ui.toast("error", errorText(e));
    core.backend.setSelfMute({ muted: ui.micMuted }).catch(fail);
    if (deafToo) core.backend.setSelfDeaf({ deafened: ui.deafened }).catch(fail);
  }

  // ---------- Chuchoter ----------
  /** Ajoute cette personne à ceux à qui je chuchote, ou l'en retire. */
  toggleWhisper(userId: T.Id) {
    const now = this.whisper;
    this.whisperTo(now.includes(userId) ? now.filter((id) => id !== userId) : [...now, userId]);
  }
  whisperTo(userIds: T.Id[]) {
    core.backend.setWhisper({ userIds }).catch((e) => ui.toast("error", errorText(e)));
  }
  /** La personne visée est partie : le cœur a déjà coupé le micro, l'écran suit. */
  whisperLost(userId: T.Id) {
    this.hushed?.stop();
    if (!ui.micMuted) {
      ui.micMuted = true;
      this.commitMute("mute", false);
    }
    ui.toast("warning", `${core.displayName(userId, this.server?.id)} n'est plus dans l'appel : tu ne chuchotes plus, et ton micro est coupé.`, 8000);
  }

  // ---------- Micro partagé ----------
  /** La personne choisie dans la barre d'appel (null : la seule autre, ou aucune). */
  private picked = $state<T.Id | null>(null);
  readonly shareTarget = $derived.by<T.Id | null>(() => {
    const others = this.participants.filter((s) => !core.isMe(s.userId)).map((s) => s.userId);
    return this.picked && others.includes(this.picked) ? this.picked : others.length === 1 ? others[0] : null;
  });
  pickShare(userId: T.Id) {
    this.picked = userId;
  }
  answerState(userId: T.Id) {
    return core.call?.mic.borrow.find((r) => r.userId === userId)?.state ?? null;
  }
  askVoice(userId: T.Id) {
    core.backend.micAsk({ userId }).catch((e) => ui.toast("error", errorText(e)));
  }
  answerVoice(userId: T.Id, accept: boolean) {
    core.backend.micAnswer({ userId, accept }).catch((e) => ui.toast("error", errorText(e)));
  }
  passVoice(userId: T.Id, on: boolean) {
    core.backend.micPass({ userId, on }).catch((e) => ui.toast("error", errorText(e)));
  }
  /** Ce que le mélange doit contenir, d'après le cœur (à chaque changement). */
  syncShare() {
    this.engine?.audio.setTapped([...(core.call?.mic.passing ?? [])]);
    this.engine?.audio.setShareMic(!this.whisper.length);
  }
  private async useShare() {
    const audio = this.engine?.audio;
    const s = core.settings;
    if (!audio || !s) return;
    let id = s.micShareDeviceId;
    let why = "";
    if (id && id === s.outputDeviceId) why = "Le micro partagé ne peut pas sortir sur ta sortie audio habituelle. Choisis un câble virtuel.";
    else if (id && !(await navigator.mediaDevices?.enumerateDevices().catch(() => []))?.some((d) => d.kind === "audiooutput" && d.deviceId === id)) why = "Le câble du micro partagé n'est plus là.";
    if (why) id = null;
    const ok = await audio.setMicShare(id);
    if (!ok) why = "La sortie du micro partagé ne s'ouvre pas.";
    if (why && this.shareError !== why) ui.toast("warning", why, 8000);
    this.shareError = why;
    // Rien ne peut passer : la personne ne doit pas croire que sa voix passe.
    if (why || !s.micShareDeviceId) for (const u of core.call?.mic.passing ?? []) this.passVoice(u, false);
  }
  shareError = $state("");

  // ---------- Vidéo et écran ----------
  private busyCamera = false;
  async toggleCamera() {
    const engine = this.engine;
    if (!engine || this.busyCamera) return;
    this.busyCamera = true;
    try {
      if (this.camera) {
        engine.stopVideo("camera");
        await core.backend.setVideo({ enabled: false });
      } else if (await engine.startCamera(core.settings?.videoDeviceId ?? null)) {
        void devices.refresh();
        await core.backend.setVideo({ enabled: true });
      }
    } catch (e) {
      engine.stopVideo("camera");
      ui.toast("error", errorText(e));
    } finally {
      this.busyCamera = false;
    }
  }

  async startScreen(quality: ScreenQuality, withAudio: boolean, source: string | null) {
    const engine = this.engine;
    if (!engine || !(await engine.startScreen(quality, withAudio, source))) return;
    this.quality = quality;
    try {
      await core.backend.setScreenShare({ enabled: true });
      sounds.play("streamStart");
    } catch (e) {
      engine.stopVideo("screen");
      ui.toast("error", errorText(e));
    }
  }

  setScreenQuality(q: ScreenQuality) {
    this.quality = q;
    this.engine?.setScreenQuality(q);
    ui.toast("info", `Partage en ${SCREEN_PRESETS[q].label}.`);
  }

  stopScreen() {
    this.engine?.stopVideo("screen");
    sounds.play("streamStop");
    core.backend.setScreenShare({ enabled: false }).catch((e) => ui.toast("error", errorText(e)));
  }

  private ended(source: "mic" | "camera" | "screen") {
    if (source === "screen") this.stopScreen();
    else if (source === "camera") {
      this.engine?.stopVideo("camera");
      core.backend.setVideo({ enabled: false }).catch(() => {});
      ui.toast("info", "La caméra s'est déconnectée.");
    } else setTimeout(() => this.reopenMic(), 500); // micro débranché : on reprend celui par défaut
  }

  watch(userId: T.Id) {
    this.watching.add(userId);
    this.focus = `screen:${userId}`;
  }
  /** Va voir un partage, d'où qu'on soit : ouvre l'appel, et y entre s'il le faut. */
  openStream(s: T.VoiceState) {
    const server = core.serverOfChannel(s.channelId);
    if (server) nav.openChannel(server.id, s.channelId);
    else nav.openDm(s.channelId);
    if (this.isIn(s.channelId)) return this.watch(s.userId);
    this.wantStream = s.userId;
    if (server) this.joinChannel(s.channelId);
    else this.joinDm(s.channelId);
  }
  unwatch(userId: T.Id) {
    this.watching.delete(userId);
    if (this.focus === `screen:${userId}`) this.focus = null;
  }

  toggleHidden(userId: T.Id) {
    if (!this.hidden.delete(userId)) this.hidden.add(userId);
  }

  async toggleFull() {
    try {
      if (this.full) await document.exitFullscreen();
      else {
        // Toute la page, pas seulement la vidéo : sinon les menus s'ouvrent derrière elle.
        await document.documentElement.requestFullscreen();
      }
    } catch {
      ui.toast("error", "Le plein écran n'est pas disponible.");
    }
  }

  // ---------- Volumes ----------
  volumeOf(userId: T.Id, what: "voice" | "stream" = "voice"): number {
    return this.volumes[what][userId] ?? 1;
  }
  isLocallyMuted(userId: T.Id): boolean {
    return !!this.volumes.muted[userId];
  }
  isStreamMuted(userId: T.Id): boolean {
    return !!this.volumes.streamMuted[userId];
  }
  /** Remonter le curseur rend aussi le son, comme on s'y attend. */
  setVolume(userId: T.Id, v: number, what: "voice" | "stream" = "voice") {
    this.editVolumes((o) => {
      o[what][userId] = v;
      if (v > 0) delete (what === "voice" ? o.muted : o.streamMuted)[userId];
    }, userId);
  }
  toggleStreamMute(userId: T.Id) {
    this.editVolumes((o) => {
      if (o.streamMuted[userId]) delete o.streamMuted[userId];
      else o.streamMuted[userId] = true;
      if (!o.streamMuted[userId] && o.stream[userId] === 0) delete o.stream[userId]; // curseur à zéro : on rend un son audible
    }, userId);
  }
  toggleLocalMute(userId: T.Id) {
    this.editVolumes((o) => {
      if (o.muted[userId]) delete o.muted[userId];
      else o.muted[userId] = true;
    }, userId);
  }
  /** Effet immédiat, enregistrement une seule fois quand le curseur s'arrête. */
  private editVolumes(change: (v: Volumes) => void, userId: T.Id) {
    const v = $state.snapshot(this.volumes) as Volumes;
    change(v);
    for (const m of [v.voice, v.stream]) if (m[userId] === 1) delete m[userId];
    this.edited = v;
    this.pushVolume(userId);
    if (this.volumeTimer) clearTimeout(this.volumeTimer);
    this.volumeTimer = setTimeout(async () => {
      await core.setSettings({ callVolumes: v });
      if (this.edited === v) this.edited = null;
    }, 400);
  }
  private pushVolume(userId: T.Id) {
    this.engine?.audio.setVolume(userId, "mic", this.isLocallyMuted(userId) ? 0 : this.volumeOf(userId));
    this.engine?.audio.setVolume(userId, "screenAudio", this.isStreamMuted(userId) ? 0 : this.volumeOf(userId, "stream"));
  }
  private pushVolumes() {
    for (const id of new Set([...Object.keys(this.volumes.voice), ...Object.keys(this.volumes.stream), ...Object.keys(this.volumes.muted), ...Object.keys(this.volumes.streamMuted)])) this.pushVolume(id);
  }

  // ---------- Réglages et appareils ----------
  private micOptions(s: T.Settings) {
    return { deviceId: s.inputDeviceId, echoCancellation: s.echoCancellation, noiseSuppression: s.noiseSuppression, voiceChange: s.voiceChange, autoGainControl: s.autoGain, volume: s.inputVolume };
  }

  async reopenMic() {
    const s = core.settings;
    if (!this.engine || !this.ready || !s) return;
    this.micError = null;
    await this.engine.openMic(this.micOptions(s));
    this.applyMute();
  }

  private micKey = "";
  private noise: NoiseMode = "off";
  private voice: T.Settings["voiceChange"] = "off";
  private cameraId: string | null | undefined;
  /** Appelé dès qu'un réglage « Voix et vidéo » change. */
  applySettings(s: T.Settings) {
    sounds.setSink(s.outputDeviceId);
    sounds.volume = s.outputVolume;
    videoChoice.codec = s.videoCodec;
    videoChoice.hardware = s.videoHardware;
    videoChoice.previews = s.screenPreviews;
    videoChoice.camera = { height: s.cameraHeight, fps: s.cameraFps };
    const key = JSON.stringify([s.inputDeviceId, s.echoCancellation, s.autoGain]);
    const micChanged = key !== this.micKey;
    this.micKey = key;
    const camChanged = this.cameraId !== undefined && this.cameraId !== s.videoDeviceId;
    this.cameraId = s.videoDeviceId;
    const e = this.engine;
    if (!e) return;
    // Sans touche choisie, le micro resterait muet sans le dire : la détection de la voix prend le relais.
    e.audio.setPushToTalk(s.pushToTalk && !!s.pushToTalkKey);
    e.audio.setVoiceOverride(s.voiceBitrate, s.voiceCopies, s.voiceDelayMin);
    e.audio.setConstant(s.constantCallRate);
    if (!this.ready) return;
    e.audio.setMicVolume(s.inputVolume);
    e.audio.setMasterVolume(s.outputVolume);
    void this.useSink(s.outputDeviceId);
    void this.useShare();
    if (micChanged) void this.reopenMic();
    else if (s.noiseSuppression !== this.noise) void e.audio.setNoise(s.noiseSuppression);
    this.noise = s.noiseSuppression;
    if (!micChanged && s.voiceChange !== this.voice) {
      e.audio.setVoice(s.voiceChange);
      this.micError = null;
    }
    this.voice = s.voiceChange;
    if (camChanged && this.camera) void e.startCamera(s.videoDeviceId);
  }

  private async useSink(id: string | null) {
    if ((await this.engine?.audio.setSink(id)) === false) ui.toast("info", "La sortie audio choisie n'est plus branchée. Le son passe par la sortie par défaut.");
  }

  private deviceTimer: ReturnType<typeof setTimeout> | null = null;
  /** Appareil branché ou débranché : Windows envoie plusieurs signaux à la suite, on attend qu'ils finissent. */
  devicesChanged() {
    if (this.deviceTimer) clearTimeout(this.deviceTimer);
    this.deviceTimer = setTimeout(() => {
      const s = core.settings;
      if (!s || !this.ready) return;
      void this.useSink(s.outputDeviceId && devices.of("audiooutput").some((d) => d.id === s.outputDeviceId) ? s.outputDeviceId : null);
      void this.reopenMic();
      void this.useShare();
    }, 600);
  }

  // ---------- Sonnerie ----------
  ringIncoming(dmId: T.Id, fromUserId: T.Id) {
    if (this.isIn(dmId)) return;
    this.incoming = { dmId, fromUserId };
    // Téléphone, appli derrière une autre : c'est Android qui sonne.
    if (core.me?.status !== "dnd" && !(isPhone && document.hidden)) sounds.ring("incoming");
    if (this.ringTimer) clearTimeout(this.ringTimer);
    this.ringTimer = setTimeout(() => this.clearIncoming(), RING_MS);
  }

  clearIncoming() {
    if (this.ringTimer) clearTimeout(this.ringTimer);
    this.ringTimer = null;
    if (this.incoming) sounds.stopRing();
    this.incoming = null;
  }
}

export const call = new CallStore();
document.addEventListener("fullscreenchange", () => {
  // L'appel met toute la page en plein écran. Une vidéo reçue s'y met seule : la page ne doit pas se cacher pour elle.
  call.full = document.fullscreenElement === document.documentElement;
  document.documentElement.toggleAttribute("data-call-full", call.full);
});

if (isPhone && isTauri) void listen<boolean>("phone-hold", (e) => call.hold(e.payload));

// Accès pour les essais automatiques : dans un navigateur, ou dans une appli construite avec « --mode essai »
// (absent de la version livrée).
if (!isTauri || import.meta.env.MODE === "essai") Object.assign(window, { __declinedCall: call, __declinedCore: core });
