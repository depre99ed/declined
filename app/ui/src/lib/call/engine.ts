// Moteur média d'un appel : relie capture, encodage, transport du cœur, décodage et lecture.
// Ne connaît ni Svelte ni l'interface ; tout sort par les rappels de EngineOptions.
import { listen } from "@tauri-apps/api/event";
import { vp } from "../state/viewport.svelte";
import { AudioEngine, type MicOptions } from "./audio";
import { videoChoice, cameraPreset, screenPreset, SCREEN_PRESETS, type ScreenQuality } from "./codecs";
import { CallError, mediaError, type MediaSource } from "./errors";
import { CONTROL, MEDIA, buildControl, buildFrame, buildRateRequest, isLocal, parseKeyRequest, parseReceived, parseReport, type LinkReport, type VideoKind } from "./frame";
import { openScreen, type ScreenSize } from "./nativeScreen";
import { PhoneScreenSender, selfCard } from "./phoneScreen";
import { isPhone } from "../util/platform";
import { VideoReceiver, VideoSender, keyframeThumb } from "./video";

export interface Peer {
  userId: string;
  /** Muet ou sourd par décision d'un modérateur : son micro est ignoré à la réception aussi. */
  serverMute: boolean;
  video: boolean;
  streaming: boolean;
}

export interface EngineOptions {
  send(frame: Uint8Array): void;
  subscribe(cb: (frame: Uint8Array) => void): () => void;
  /** 32 octets reçus → identifiant ; identifiant → 32 octets. */
  decodeId(bytes: Uint8Array): string;
  encodeId(userId: string): Uint8Array | null;
  me: string;
  onSpeaking(userId: string, on: boolean): void;
  onLocalVideo(kind: VideoKind, stream: MediaStream | null): void;
  onScreenThumb(userId: string, url: string | null): void;
  onError(e: CallError): void;
  /** La capture s'est arrêtée toute seule (caméra débranchée, « Arrêter le partage » de Windows). */
  onEnded(source: MediaSource): void;
  /** Mesures réelles de la liaison, environ une fois par seconde. */
  onLink(l: Link): void;
  /** Qui affiche mon partage d'écran en ce moment (dans l'ordre d'arrivée). Appelé à chaque changement. */
  onViewers(userIds: string[]): void;
  onDenoiseFailed(): void;
  onVoiceFailed(): void;
  /** Le PC sort de veille : rouvrir le micro. */
  onWake(): void;
}

/** État mesuré de l'appel. Pertes de 0 à 1. */
export interface Link {
  /** Aller-retour le plus long (ms), null si aucune liaison. */
  ping: number | null;
  loss: number;
  /** Une liaison ne répond plus (Wi-Fi perdu…) : reprise automatique en cours. */
  stalled: boolean;
  quality: "good" | "medium" | "bad";
  peers: { userId: string; rtt: number; lossOut: number; lossIn: number; direct: boolean; stalled: boolean; relay: boolean; tor: boolean }[];
}

export interface StartOptions {
  mic: MicOptions;
  outputId: string | null;
  outputVolume: number;
}

const THUMB_EVERY_MS = 60_000;
const ASK_EVERY_MS = 250;
const WATCH_EVERY_MS = 3000;
const KEY_ASK_GAP_MS = 400;

export class MediaEngine {
  readonly audio: AudioEngine;
  private o: EngineOptions;
  private unsubscribe: (() => void) | null = null;
  private peers = new Map<string, Peer>();
  private local: Partial<Record<VideoKind, { stream: MediaStream; sender: VideoSender | PhoneScreenSender; resize?: (s: ScreenSize) => void }>> = {};
  private watched = new Map<string, { rx: VideoReceiver; refs: number }>();
  private keyAsked = new Map<string, number>();
  private thumbs = new Map<string, { at: number; url: string | null }>();
  private stopped = false;
  private bytesOut = 0;
  private bytesIn = 0;
  private sendFailed = false;
  private askedAt = 0;
  private toldAt = 0;
  private linkAt = 0;
  private hidden = false;
  private viewers: string[] = [];
  /** Arrête l'ancienne caméra pendant un changement ; null hors changement. */
  private leaving: (() => void) | null = null;
  private onVisibility = () => this.visibility();
  /** Téléphone : autre appli devant ou écran éteint. La page, elle, se croit visible pendant un appel, pour garder le son. */
  private away = false;
  private offFront: (() => void) | null = null;

  constructor(o: EngineOptions) {
    this.o = o;
    this.audio = new AudioEngine({
      emit: (type, ts, payload) => this.emit(type, true, ts, payload),
      onSelfSpeaking: (on) => o.onSpeaking(o.me, on),
      onRemoteSpeaking: (id, on) => o.onSpeaking(id, on),
      onMicEnded: () => o.onEnded("mic"),
      onBeat: (now) => this.beat(now),
      onWake: () => o.onWake(),
      onDenoiseFailed: () => o.onDenoiseFailed(),
      onVoiceFailed: () => o.onVoiceFailed(),
    });
  }

  async start(s: StartOptions) {
    this.unsubscribe = this.o.subscribe((b) => this.receive(b));
    document.addEventListener("visibilitychange", this.onVisibility);
    if (isPhone) {
      const un = listen<boolean>("phone-front", (e) => {
        this.away = !e.payload;
        this.visibility();
      });
      this.offFront = () => void un.then((f) => f());
    }
    await this.audio.start(s.outputId, s.outputVolume);
    if (this.stopped) return this.audio.close();
    await this.openMic(s.mic);
  }

  /** Sans micro on reste dans l'appel : on entend les autres, et l'erreur est expliquée. */
  async openMic(m: MicOptions) {
    try {
      const stream = await this.audio.openMic(m);
      if (this.stopped) stream.getTracks().forEach((t) => t.stop());
    } catch (e) {
      if (!this.stopped) this.o.onError(e instanceof CallError ? e : mediaError("mic", e)!);
    }
  }

  // ---------- Participants ----------
  setPeers(list: Peer[]) {
    const next = new Map(list.filter((p) => p.userId !== this.o.me).map((p) => [p.userId, p]));
    let joined = false;
    for (const id of next.keys()) if (!this.peers.has(id)) joined = true;
    for (const [id, old] of this.peers) {
      const now = next.get(id);
      if (!now) this.audio.removePeer(id);
      if (!now?.streaming && old.streaming) {
        this.audio.removePeer(id, "screenAudio");
        this.clearThumb(id);
      }
    }
    this.peers = next;
    this.setViewers(this.viewers.filter((id) => next.has(id)));
    this.toldAt = 0; // dire tout de suite aux nouveaux ce que je regarde
    this.audio.setPeers(next.size);
    for (const l of Object.values(this.local)) {
      l.sender.setReceivers(next.size);
      if (joined) l.sender.requestKey();
    }
  }

  // ---------- Échanges réguliers avec le cœur ----------
  /** Tenu par le fil audio : ne ralentit pas quand la fenêtre est masquée. */
  private beat(now: number) {
    if (this.stopped || !this.peers.size) return;
    if (now - this.askedAt >= ASK_EVERY_MS) {
      this.askedAt = now;
      this.post(MEDIA.local, false, 0, buildRateRequest(this.local.camera?.sender.wish ?? 0, this.local.screen?.sender.wish ?? 0, this.audio.constant));
    }
    if (now - this.toldAt >= WATCH_EVERY_MS) {
      this.toldAt = now;
      for (const id of this.peers.keys()) for (const k of ["camera", "screen"] as const) this.tellWatch(id, k);
    }
  }

  /** Dit à cette personne si je regarde sa vidéo : sinon elle ne me l'envoie pas (ni ne l'encode). */
  private tellWatch(userId: string, kind: VideoKind) {
    const on = this.watched.has(`${kind}:${userId}`) && !this.hidden;
    this.post(MEDIA.control, false, 0, buildControl(on ? CONTROL.watch : CONTROL.unwatch, MEDIA[kind], this.o.encodeId(userId)));
  }

  /** Fenêtre réduite ou masquée : les vidéos des autres s'arrêtent, le son continue. */
  private visibility() {
    const hidden = document.hidden || this.away;
    if (hidden === this.hidden) return;
    this.hidden = hidden;
    for (const k of this.watched.keys()) {
      const i = k.indexOf(":");
      const [kind, id] = [k.slice(0, i) as VideoKind, k.slice(i + 1)];
      this.tellWatch(id, kind);
      if (!this.hidden) this.askKey(id, kind);
    }
  }

  private setViewers(now: string[]) {
    const ids = this.local.screen ? [...this.viewers.filter((id) => now.includes(id)), ...now.filter((id) => !this.viewers.includes(id))] : [];
    if (ids.join() === this.viewers.join()) return;
    this.viewers = ids;
    this.o.onViewers(ids);
  }

  private onReport(r: LinkReport) {
    this.audio.setVoicePlan(r.voice, r.copies);
    this.local.camera?.sender.setGrant(r.camera, r.viewers.camera);
    this.local.screen?.sender.setGrant(r.screen, r.viewers.screen);
    const peers = r.peers.map(({ id, ...p }) => ({ userId: this.o.decodeId(id), ...p })).filter((p) => this.peers.has(p.userId));
    this.setViewers(peers.filter((p) => p.seesScreen).map((p) => p.userId));
    for (const p of peers) for (const k of ["camera", "screen"]) this.watched.get(`${k}:${p.userId}`)?.rx.setRtt(p.rtt);
    const now = performance.now();
    if (now - this.linkAt < 1000) return;
    this.linkAt = now;
    const live = peers.filter((p) => p.direct);
    const ping = live.length ? Math.max(...live.map((p) => p.rtt)) : null;
    const loss = Math.max(0, ...live.map((p) => Math.max(p.lossIn, p.lossOut)));
    const stalled = live.some((p) => p.stalled);
    // Mêmes repères que Discord : on s'entend bien sous ~150 ms et 5 % de pertes, mal au-delà de 250 ms ou 10 %.
    const quality = stalled || (ping ?? 0) > 250 || loss > 0.1 ? "bad" : (ping ?? 0) > 150 || loss > 0.05 ? "medium" : "good";
    this.o.onLink({ ping, loss, stalled, quality, peers });
  }

  // ---------- Transport ----------
  private emit(type: number, key: boolean, ts: number, payload: Uint8Array) {
    if (this.stopped || !this.peers.size) return;
    this.bytesOut += (10 + payload.length) * this.peers.size;
    this.post(type, key, ts, payload);
  }

  private post(type: number, key: boolean, ts: number, payload: Uint8Array) {
    const f = buildFrame({ type, key, ts, payload });
    try {
      this.o.send(f);
      this.sendFailed = false;
    } catch (e) {
      if (!this.sendFailed) console.error("[appel] envoi impossible", e);
      this.sendFailed = true;
    }
  }

  private receive(b: Uint8Array) {
    if (this.stopped) return;
    const r = parseReceived(b);
    if (!r) return;
    if (isLocal(r.sender)) return this.fromCore(r.frame.type, r.frame.payload);
    this.bytesIn += b.length;
    const id = this.o.decodeId(r.sender);
    const peer = this.peers.get(id);
    if (!peer) return; // pas (ou plus) dans l'appel
    const { type, key, ts, payload } = r.frame;
    switch (type) {
      case MEDIA.mic:
        if (!peer.serverMute) this.audio.receive(id, "mic", payload, ts);
        break;
      case MEDIA.screenAudio:
        if (this.watched.has(`screen:${id}`)) this.audio.receive(id, "screenAudio", payload, ts);
        break;
      case MEDIA.camera:
        this.watched.get(`camera:${id}`)?.rx.receive(payload, key, ts);
        break;
      case MEDIA.screen: {
        const w = this.watched.get(`screen:${id}`);
        if (w) w.rx.receive(payload, key, ts);
        else if (key) this.thumb(id, payload);
        break;
      }
      case MEDIA.control: {
        const q = parseKeyRequest(payload);
        if (!q || (q.target && this.o.decodeId(q.target) !== this.o.me)) break;
        this.local[q.media === MEDIA.camera ? "camera" : "screen"]?.sender.requestKey();
        break;
      }
    }
  }

  /** Message de mon propre cœur : mesures, ou image clé à refaire (il a abandonné des images en retard). */
  private fromCore(type: number, payload: Uint8Array) {
    if (type === MEDIA.local) {
      const r = parseReport(payload);
      if (r) this.onReport(r);
    } else if (type === MEDIA.control) {
      const q = parseKeyRequest(payload);
      if (q) this.local[q.media === MEDIA.camera ? "camera" : "screen"]?.sender.requestKey();
    }
  }

  private askKey(userId: string, kind: VideoKind) {
    if (this.hidden || !(kind === "camera" ? this.peers.get(userId)?.video : this.peers.get(userId)?.streaming)) return;
    const k = `${kind}:${userId}`;
    const now = performance.now();
    if (now - (this.keyAsked.get(k) ?? -1e9) < KEY_ASK_GAP_MS) return;
    this.keyAsked.set(k, now);
    this.emit(MEDIA.control, false, now * 1000, buildControl(CONTROL.key, MEDIA[kind], this.o.encodeId(userId)));
  }

  // ---------- Regarder une vidéo ----------
  /** Une vidéo n'est décodée que tant qu'au moins une vignette l'affiche. */
  watch(userId: string, kind: VideoKind): MediaStream {
    const k = `${kind}:${userId}`;
    let w = this.watched.get(k);
    if (!w) {
      const rx = new VideoReceiver(
        () => this.askKey(userId, kind),
        () => this.audio.playoutOffset(userId, kind === "camera" ? "mic" : "screenAudio"),
      );
      w = { rx, refs: 0 };
      this.watched.set(k, w);
      this.keyAsked.delete(k);
      this.tellWatch(userId, kind);
      this.askKey(userId, kind);
    }
    w.refs++;
    return w.rx.stream;
  }

  unwatch(userId: string, kind: VideoKind) {
    const k = `${kind}:${userId}`;
    const w = this.watched.get(k);
    if (!w || --w.refs > 0) return;
    // Petit délai : passer de la grille au mode agrandi ne redémarre pas le décodage.
    setTimeout(() => {
      if (w.refs > 0 || this.watched.get(k) !== w) return;
      w.rx.close();
      this.watched.delete(k);
      if (!this.stopped) this.tellWatch(userId, kind);
      if (kind === "screen") this.audio.removePeer(userId, "screenAudio");
    }, 300);
  }

  private async thumb(userId: string, payload: Uint8Array) {
    const t = this.thumbs.get(userId);
    if (t && Date.now() - t.at < THUMB_EVERY_MS) return;
    this.thumbs.set(userId, { at: Date.now(), url: t?.url ?? null });
    const url = await keyframeThumb(payload.slice());
    const cur = this.thumbs.get(userId);
    if (!url) return;
    if (this.stopped || !cur) return URL.revokeObjectURL(url);
    if (cur.url) URL.revokeObjectURL(cur.url);
    cur.url = url;
    this.o.onScreenThumb(userId, url);
  }

  private clearThumb(userId: string) {
    const t = this.thumbs.get(userId);
    this.thumbs.delete(userId);
    if (t?.url) URL.revokeObjectURL(t.url);
    this.o.onScreenThumb(userId, null);
  }

  // ---------- Caméra ----------
  async startCamera(deviceId: string | null): Promise<boolean> {
    const base: MediaTrackConstraints = { width: { ideal: Math.round((videoChoice.camera.height * 16) / 9) }, height: { ideal: videoChoice.camera.height }, frameRate: { ideal: videoChoice.camera.fps, max: videoChoice.camera.fps } };
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ video: { ...base, deviceId: deviceId ? { exact: deviceId } : undefined } }).catch((e: DOMException) => {
        if (deviceId && (e.name === "OverconstrainedError" || e.name === "NotFoundError")) return navigator.mediaDevices.getUserMedia({ video: base });
        throw e;
      });
    } catch (e) {
      this.o.onError(mediaError("camera", e)!);
      return false;
    }
    if (this.stopped) {
      stream.getTracks().forEach((t) => t.stop());
      return false;
    }
    this.publish("camera", stream, cameraPreset, false);
    return true;
  }

  // ---------- Écran ----------
  /** Partage `source` (voir nativeScreen). Hors de l'appli, le sélecteur du navigateur. false : annulé ou refusé. */
  async startScreen(quality: ScreenQuality, withAudio: boolean, source: string | null): Promise<boolean> {
    if (isPhone) return this.startPhoneScreen(quality);
    const p = SCREEN_PRESETS[quality];
    let stream: MediaStream;
    let resize: ((s: ScreenSize) => void) | undefined;
    try {
      if (source) {
        const s = await openScreen(source, { width: p.width, height: p.height, fps: p.fps }, withAudio);
        ({ stream, resize } = s);
        if (s.silent) this.o.onError(new CallError("screen", "Le son n'a pas pu être capté : ton partage est muet."));
      } else stream = await navigator.mediaDevices.getDisplayMedia({ video: { frameRate: { max: p.fps } }, audio: withAudio });
    } catch (e) {
      const err = source ? new CallError("screen", e instanceof Error ? e.message : String(e)) : mediaError("screen", e);
      if (err) this.o.onError(err);
      return false;
    }
    if (this.stopped) {
      stream.getTracks().forEach((t) => t.stop());
      return false;
    }
    stream.getVideoTracks()[0].contentHint = quality === "text" ? "text" : "motion";
    this.publish("screen", stream, (n) => screenPreset(quality, n), quality === "text");
    this.local.screen!.resize = resize;
    this.local.screen!.sender.previews = videoChoice.previews;
    this.audio.openScreenAudio(stream);
    return true;
  }

  /** Android demande l'accord ; refuser n'est pas une erreur. */
  private async startPhoneScreen(quality: ScreenQuality): Promise<boolean> {
    this.stopVideo("screen");
    const sender = await PhoneScreenSender.open((n) => screenPreset(quality, n), quality === "text", () => this.local.screen?.sender === sender && this.o.onEnded("screen"));
    if (!sender) return false;
    if (this.stopped) {
      sender.stop();
      return false;
    }
    sender.setReceivers(this.peers.size);
    const stream = selfCard();
    this.local.screen = { stream, sender };
    this.o.onLocalVideo("screen", stream);
    return true;
  }

  /** Change la qualité du partage en cours. */
  setScreenQuality(quality: ScreenQuality) {
    const l = this.local.screen;
    if (!l) return;
    const p = SCREEN_PRESETS[quality];
    const track = l.stream.getVideoTracks()[0];
    track.contentHint = quality === "text" ? "text" : "motion";
    l.resize?.({ width: p.width, height: p.height, fps: p.fps });
    l.sender.setPreset((n) => screenPreset(quality, n), quality === "text");
  }

  private publish(kind: VideoKind, stream: MediaStream, preset: (n: number) => ReturnType<typeof cameraPreset>, text: boolean) {
    // Changement de caméra : l'ancienne continue jusqu'à la première image de la nouvelle.
    this.leaving?.();
    const old = kind === "camera" ? this.local.camera : undefined;
    if (old) {
      const late = setTimeout(() => this.leaving?.(), 2500); // son voyant ne reste jamais allumé pour rien
      this.leaving = () => {
        clearTimeout(late);
        this.leaving = null;
        old.sender.stop();
        old.stream.getTracks().forEach((t) => t.stop());
      };
    } else this.stopVideo(kind);
    const track = stream.getVideoTracks()[0];
    const sender: VideoSender = new VideoSender({
      track,
      kind,
      text,
      preset,
      emit: (type, key, ts, payload) => this.emit(type, key, ts, payload),
      onDead: () => {
        this.o.onError(new CallError(kind, vp.mobile ? "Aucun encodeur vidéo utilisable sur ce téléphone." : "Aucun encodeur vidéo utilisable sur ce PC. Mets à jour le pilote de ta carte graphique."));
        this.o.onEnded(kind);
      },
      onFirst: old
        ? () => {
            const seq = this.local.camera?.sender === sender ? old.sender.nextSeq : null;
            if (seq !== null) this.leaving?.();
            return seq;
          }
        : undefined,
    });
    sender.setReceivers(this.peers.size);
    this.local[kind] = { stream, sender };
    track.addEventListener("ended", (e) => {
      if (this.local[kind]?.stream !== stream) return;
      const why = (e as CustomEvent<string | undefined>).detail;
      if (typeof why === "string") this.o.onError(new CallError(kind, why));
      this.o.onEnded(kind);
    });
    this.o.onLocalVideo(kind, stream);
  }

  stopVideo(kind: VideoKind) {
    if (kind === "camera") this.leaving?.();
    const l = this.local[kind];
    if (!l) return;
    delete this.local[kind];
    l.sender.stop();
    if (kind === "screen") {
      this.audio.closeScreenAudio();
      this.setViewers([]);
    }
    l.stream.getTracks().forEach((t) => t.stop()); // éteint le voyant de la caméra
    this.o.onLocalVideo(kind, null);
  }

  // ---------- Mesures ----------
  stats() {
    const video: Record<string, ReturnType<VideoReceiver["stats"]>> = {};
    for (const [k, w] of this.watched) video[k] = w.rx.stats();
    return {
      audio: this.audio.stats(),
      video,
      sending: { camera: this.local.camera?.sender.stats ?? null, screen: this.local.screen?.sender.stats ?? null },
      bytesOut: this.bytesOut,
      bytesIn: this.bytesIn,
    };
  }

  async stop() {
    if (this.stopped) return;
    this.stopped = true;
    this.unsubscribe?.();
    document.removeEventListener("visibilitychange", this.onVisibility);
    this.offFront?.();
    this.stopVideo("camera");
    this.stopVideo("screen");
    for (const w of this.watched.values()) w.rx.close();
    this.watched.clear();
    for (const id of [...this.thumbs.keys()]) this.clearThumb(id);
    await this.audio.close();
  }
}
