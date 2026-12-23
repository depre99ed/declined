// Vidéo de l'appel : envoi (piste → WebCodecs → trames) et réception (trames → WebCodecs → <video>).
import { MEDIA, buildVideo, parseVideo, type VideoConfig, type VideoKind } from "./frame";
import { banKey, fit, ladder, pickEncoder, type VideoPreset } from "./codecs";
import { FrameReorder, type Ordered } from "./reorder";
import { DelayEstimator } from "./jitter";

/** Les images clés, lourdes, ne partent que sur demande (arrivée d'un spectateur, image perdue). */
const KEY_MIN_GAP_MS = 500;
/** Sans spectateur, une image par minute suffit : la vignette « Regarder le stream ». */
const THUMB_EVERY_MS = 60_000;
/** Une définition plus haute n'est retentée qu'après ce délai. */
const UP_AFTER_MS = 6000;

// API de Chromium absentes des types standard de TypeScript.
interface TrackProcessor {
  readable: ReadableStream<VideoFrame>;
}
declare const MediaStreamTrackProcessor: { new (o: { track: MediaStreamTrack; maxBufferSize?: number }): TrackProcessor } | undefined;
declare const MediaStreamTrackGenerator: { new (o: { kind: "video" }): MediaStreamTrack & { writable: WritableStream<VideoFrame> } } | undefined;

/** Lit les images d'une piste ; repli sur un <video> caché si MediaStreamTrackProcessor manque. */
async function* framesOf(track: MediaStreamTrack, stopped: () => boolean): AsyncGenerator<VideoFrame> {
  if (typeof MediaStreamTrackProcessor !== "undefined") {
    const reader = new MediaStreamTrackProcessor({ track, maxBufferSize: 2 }).readable.getReader();
    try {
      for (;;) {
        const { value, done } = await reader.read();
        if (done || !value) return;
        if (stopped()) {
          value.close();
          return;
        }
        yield value;
      }
    } finally {
      void reader.cancel().catch(() => {});
    }
  } else {
    const v = document.createElement("video");
    v.muted = true;
    v.srcObject = new MediaStream([track]);
    await v.play();
    while (!stopped() && track.readyState === "live") {
      await new Promise((r) => v.requestVideoFrameCallback(r));
      yield new VideoFrame(v, { timestamp: performance.now() * 1000 });
    }
    v.srcObject = null;
  }
}

export interface VideoSenderStats {
  codec: string;
  hardware: boolean;
  width: number;
  height: number;
  encoded: number;
  skipped: number;
  keys: number;
  bitrate: number;
  fps: number;
}

export class VideoSender {
  readonly stats: VideoSenderStats = { codec: "", hardware: false, width: 0, height: 0, encoded: 0, skipped: 0, keys: 0, bitrate: 0, fps: 0 };
  private enc: VideoEncoder | null = null;
  private config: VideoEncoderConfig | null = null;
  private srcW = 0;
  private srcH = 0;
  private seq = Math.floor(Math.random() * 0xffff);
  private onFirst: (() => number | null) | null;
  private wantKey = true;
  private lastKey = -1e9;
  private lastFrameAt = 0;
  private nextDue = 0;
  private last: VideoFrame | null = null;
  private banned = new Set<string>();
  /** Dernière panne de l'encodeur, et moment où l'on peut réessayer. */
  private failedAt = -1e9;
  private retryAt = 0;
  private configuring = false;
  private stopped = false;
  private receivers = 0;
  /** Débit accordé par le cœur (bit/s) et spectateurs ; null tant qu'il n'a rien dit. */
  private grant: { bps: number; viewers: number } | null = null;
  private plan: VideoPreset | null = null;
  private planAt = -1e9;
  private applied: VideoPreset | null = null;
  private timer: ReturnType<typeof setInterval>;
  private track: MediaStreamTrack;
  private kind: VideoKind;
  private preset: (receivers: number) => VideoPreset;
  private text: boolean;
  private emit: (type: number, key: boolean, ts: number, payload: Uint8Array) => void;
  private onDead: () => void;

  constructor(o: { track: MediaStreamTrack; kind: VideoKind; text?: boolean; preset: (receivers: number) => VideoPreset; emit: (type: number, key: boolean, ts: number, payload: Uint8Array) => void; onDead: () => void; onFirst?: () => number | null }) {
    this.track = o.track;
    this.kind = o.kind;
    this.preset = o.preset;
    this.text = !!o.text;
    this.emit = o.emit;
    this.onDead = o.onDead;
    this.onFirst = o.onFirst ?? null;
    // Un écran immobile ne produit plus d'images : on réencode la dernière si une image clé est attendue.
    this.timer = setInterval(() => this.refresh(), 250);
    void this.loop();
  }

  private async loop() {
    try {
      for await (const f of framesOf(this.track, () => this.stopped)) {
        const now = performance.now();
        const p = this.replan(now);
        this.apply(p);
        // Cadence : on laisse passer les images en avance.
        if (now < this.nextDue - 4) {
          f.close();
          continue;
        }
        this.nextDue = Math.max(now - 1000 / p.fps, this.nextDue) + 1000 / p.fps;
        this.lastFrameAt = now;
        this.last?.close();
        this.last = this.kind === "screen" ? f.clone() : null;
        if (this.wanted(now)) await this.encode(f, now);
        else f.close();
      }
    } catch {
      // piste arrêtée pendant la lecture
    }
  }

  /** Débit que l'émetteur aimerait avoir, demandé au cœur. */
  get wish(): number {
    return this.receivers ? this.preset(this.receivers).bitrate : 0;
  }

  /** Débit accordé par le cœur, plusieurs fois par seconde. */
  setGrant(bps: number, viewers: number) {
    const was = this.grant;
    this.grant = { bps, viewers };
    if ((was && !was.bps && bps) || (was && !was.viewers && viewers)) this.wantKey = true;
    this.apply(this.replan(performance.now()));
  }

  /** Met l'encodeur en accord avec le plan : comparé à ce qui est réellement réglé, pas au plan précédent. */
  private apply(p: VideoPreset) {
    const old = this.applied;
    if (!this.enc || this.enc.state !== "configured" || !this.config || !old || this.configuring) return;
    if (p.width !== old.width || p.height !== old.height) this.srcW = 0; // autre définition : nouvel encodeur à la prochaine image
    else if (Math.abs(p.bitrate - (this.config.bitrate ?? 0)) > (this.config.bitrate ?? 0) * 0.08 || p.fps !== this.config.framerate) {
      // Même définition : l'encodeur change de débit sans produire d'image clé.
      this.config = { ...this.config, bitrate: p.bitrate, framerate: p.fps };
      try {
        this.enc.configure(this.config);
      } catch {
        this.enc = null;
      }
      this.stats.bitrate = p.bitrate;
      this.stats.fps = p.fps;
    }
  }

  private replan(now: number): VideoPreset {
    const full = this.preset(this.receivers);
    if (!this.grant || !this.grant.bps) return (this.plan ??= full);
    const p = ladder(this.kind, this.text, full, this.grant.bps, this.plan ?? undefined);
    const old = this.plan;
    if (old && p.height > old.height && now - this.planAt < UP_AFTER_MS) return (this.plan = { ...old, bitrate: p.bitrate });
    if (!old || p.height !== old.height) this.planAt = now;
    return (this.plan = p);
  }

  /** Aperçu pour ceux qui ne regardent pas : au choix de la personne qui partage. */
  previews = false;

  /** Rien n'est encodé si personne ne regarde (sauf cet aperçu) ou si la liaison n'a plus de place. */
  private wanted(now: number): boolean {
    if (!this.receivers) return false;
    if (!this.grant || (this.grant.viewers && this.grant.bps)) return true;
    if (this.previews && this.kind === "screen" && !this.grant.viewers && now - this.lastKey > THUMB_EVERY_MS) {
      this.wantKey = true;
      return true;
    }
    return false;
  }

  private refresh() {
    const now = performance.now();
    if (this.stopped || !this.last || now - this.lastFrameAt < 250 || !this.wanted(now)) return;
    if (this.wantKey && now - this.lastKey >= KEY_MIN_GAP_MS) void this.encode(this.last.clone(), now);
  }

  private async encode(f: VideoFrame, now: number) {
    if (this.configuring || now < this.retryAt) {
      f.close();
      return;
    }
    if (!this.enc || this.enc.state === "closed" || f.displayWidth !== this.srcW || f.displayHeight !== this.srcH) {
      if (!(await this.configure(f.displayWidth, f.displayHeight))) {
        f.close();
        return;
      }
    }
    const enc = this.enc;
    if (!enc || enc.state !== "configured") {
      f.close();
      return;
    }
    // Contre-pression : l'encodeur ne suit pas, on saute l'image au lieu d'empiler du retard.
    if (enc.encodeQueueSize > 2) {
      this.stats.skipped++;
      f.close();
      return;
    }
    const key = this.wantKey && now - this.lastKey >= KEY_MIN_GAP_MS;
    if (key) {
      this.wantKey = false;
      this.lastKey = now;
    }
    // Horodatage sur l'horloge de la page, la même que celle du micro (synchro voix/image).
    const stamped = new VideoFrame(f, { timestamp: Math.round(now * 1000) });
    f.close();
    try {
      enc.encode(stamped, { keyFrame: key });
    } catch {
      this.enc = null;
    }
    stamped.close();
  }

  private async configure(w: number, h: number): Promise<boolean> {
    this.configuring = true;
    try {
      const p = this.replan(performance.now());
      const size = fit(w, h, p.width, p.height);
      const config = await pickEncoder(this.kind, size.width, size.height, p, this.text, this.banned);
      if (this.stopped) return false;
      if (!config) {
        if (this.stats.encoded) {
          // Il marchait : la carte graphique a décroché (jeu qui se lance, pilote relancé). On les réessaie tous bientôt.
          this.banned.clear();
          this.retryAt = performance.now() + 1000;
          return false;
        }
        this.stop();
        this.onDead();
        return false;
      }
      if (this.enc && this.enc.state !== "closed") this.enc.close();
      const enc = new VideoEncoder({
        output: (chunk, meta) => this.output(chunk, meta),
        error: () => {
          // Échec en route : une première panne peut être passagère, on reprend le même ; s'il recommence, au suivant.
          if (this.enc === enc) {
            const now = performance.now();
            if (!this.stats.encoded || now - this.failedAt < 5000) this.banned.add(banKey(config));
            this.failedAt = now;
            this.enc = null;
            this.wantKey = true;
            this.lastKey = -1e9;
          }
        },
      });
      enc.configure(config);
      this.enc = enc;
      this.config = config;
      this.applied = p;
      this.srcW = w;
      this.srcH = h;
      this.wantKey = true;
      this.lastKey = -1e9;
      Object.assign(this.stats, { codec: config.codec, hardware: config.hardwareAcceleration === "prefer-hardware", width: size.width, height: size.height, bitrate: config.bitrate, fps: p.fps });
      return true;
    } finally {
      this.configuring = false;
    }
  }

  private output(chunk: EncodedVideoChunk, meta?: EncodedVideoChunkMetadata) {
    if (this.stopped || !this.config) return;
    const data = new Uint8Array(chunk.byteLength);
    chunk.copyTo(data);
    const key = chunk.type === "key";
    let config: VideoConfig | undefined;
    if (key) {
      this.stats.keys++;
      const d = meta?.decoderConfig?.description;
      config = {
        codec: meta?.decoderConfig?.codec ?? this.config.codec,
        width: this.config.width,
        height: this.config.height,
        fps: this.config.framerate ?? 30,
        description: d ? new Uint8Array(ArrayBuffer.isView(d) ? d.buffer.slice(d.byteOffset, d.byteOffset + d.byteLength) as ArrayBuffer : (d as ArrayBuffer).slice(0)) : undefined,
      };
    }
    this.stats.encoded++;
    if (this.onFirst) {
      // Relève d'une autre caméra : sa numérotation continue, les autres ne voient qu'une image de plus.
      this.seq = this.onFirst() ?? this.seq;
      this.onFirst = null;
    }
    this.emit(MEDIA[this.kind], key, chunk.timestamp, buildVideo({ seq: this.seq, config, data }));
    this.seq = (this.seq + 1) & 0xffff;
  }

  /** Nouvelle qualité sans rouvrir le sélecteur d'écran. */
  setPreset(preset: (receivers: number) => VideoPreset, text: boolean) {
    this.preset = preset;
    this.text = text;
    this.plan = null;
    this.srcW = 0;
  }

  /** Une image clé dès que possible (au plus deux par seconde). */
  requestKey() {
    this.wantKey = true;
  }

  setReceivers(n: number) {
    if (n === this.receivers) return;
    const before = this.preset(this.receivers);
    this.receivers = n;
    const p = this.preset(n);
    if (this.config && (p.bitrate !== before.bitrate || p.width !== before.width || p.fps !== before.fps)) {
      this.plan = null;
      this.srcW = 0; // reconfigure à la prochaine image
    }
  }

  /** Numéro de la prochaine image. */
  get nextSeq(): number {
    return this.seq;
  }

  stop() {
    if (this.stopped) return;
    this.stopped = true;
    clearInterval(this.timer);
    if (this.enc && this.enc.state !== "closed") this.enc.close();
    this.enc = null;
    this.last?.close();
    this.last = null;
  }
}

/** Sortie d'images décodées sous forme de MediaStream (repli : canvas.captureStream). */
class FrameSink {
  readonly stream: MediaStream;
  private writer: WritableStreamDefaultWriter<VideoFrame> | null = null;
  private track: MediaStreamTrack;
  private canvas: HTMLCanvasElement | null = null;

  constructor() {
    if (typeof MediaStreamTrackGenerator !== "undefined") {
      const g = new MediaStreamTrackGenerator({ kind: "video" });
      this.writer = g.writable.getWriter();
      this.track = g;
      this.stream = new MediaStream([g]);
    } else {
      this.canvas = document.createElement("canvas");
      this.stream = this.canvas.captureStream();
      this.track = this.stream.getVideoTracks()[0];
    }
  }

  write(f: VideoFrame) {
    if (this.writer) {
      this.writer.write(f).catch(() => f.close());
      return;
    }
    const c = this.canvas!;
    if (c.width !== f.displayWidth) c.width = f.displayWidth;
    if (c.height !== f.displayHeight) c.height = f.displayHeight;
    c.getContext("2d")!.drawImage(f, 0, 0);
    f.close();
  }

  close() {
    void this.writer?.close().catch(() => {});
    this.track.stop();
  }
}

export interface VideoReceiverStats {
  codec: string;
  decoded: number;
  rendered: number;
  dropped: number;
  keyRequests: number;
  delayMs: number;
  width: number;
  height: number;
}

type Chunk = { data: Uint8Array; config?: VideoConfig; ts: number };

export class VideoReceiver {
  readonly stream: MediaStream;
  private sink = new FrameSink();
  private order = new FrameReorder<Chunk>();
  private dec: VideoDecoder | null = null;
  private config = "";
  private pace = new DelayEstimator(10, 200, 8, 120);
  private queue: { f: VideoFrame; due: number }[] = [];
  private timer: ReturnType<typeof setTimeout> | null = null;
  private watchdog: ReturnType<typeof setInterval>;
  private counts = { codec: "", decoded: 0, rendered: 0, overload: 0, delayMs: 0, width: 0, height: 0 };
  private closed = false;
  private requestKey: () => void;
  private audioOffset: () => number | null;

  constructor(requestKey: () => void, audioOffset: () => number | null) {
    this.requestKey = requestKey;
    this.audioOffset = audioOffset;
    this.stream = this.sink.stream;
    // Une demande d'image clé peut se perdre : répétée tant que rien n'est décodable.
    this.watchdog = setInterval(() => (this.order.check(performance.now()) || this.order.lost) && this.requestKey(), 100);
  }

  /** Aller-retour avec l'émetteur (ms) : le temps à laisser aux renvois avant d'abandonner une image. */
  setRtt(ms: number) {
    this.order.waitMs = Math.min(900, Math.max(220, 200 + 4 * ms));
  }

  receive(payload: Uint8Array, key: boolean, tsUs: number) {
    const p = parseVideo(payload);
    if (!p || this.closed) return;
    const now = performance.now();
    this.pace.add(now - tsUs / 1000);
    const { out, needKey } = this.order.push({ seq: p.seq, key: key && !!p.config, item: { data: p.data, config: p.config, ts: tsUs } }, now);
    for (const f of out) this.decode(f);
    if (needKey) this.requestKey();
  }

  private decode(o: Ordered<Chunk>) {
    const c = o.item;
    if (c.config) {
      const id = `${c.config.codec}|${c.config.width}x${c.config.height}|${c.config.description?.join() ?? ""}`;
      if (id !== this.config || !this.dec || this.dec.state !== "configured") {
        this.openDecoder(c.config);
        this.config = id;
      }
    }
    const dec = this.dec;
    if (!dec || dec.state !== "configured") {
      this.fail();
      return;
    }
    if (dec.decodeQueueSize > 12) {
      // Décodage trop lent : repartir d'une image clé plutôt que d'accumuler du retard.
      this.counts.overload += dec.decodeQueueSize;
      this.fail();
      return;
    }
    try {
      dec.decode(new EncodedVideoChunk({ type: o.key ? "key" : "delta", timestamp: c.ts, data: c.data as Uint8Array<ArrayBuffer> }));
    } catch {
      this.fail();
    }
  }

  private openDecoder(c: VideoConfig) {
    if (this.dec && this.dec.state !== "closed") this.dec.close();
    const dec = new VideoDecoder({
      output: (f) => this.show(f),
      error: () => {
        if (this.dec === dec) this.fail();
      },
    });
    dec.configure({ codec: c.codec, codedWidth: c.width, codedHeight: c.height, optimizeForLatency: true, hardwareAcceleration: "no-preference", description: c.description as Uint8Array<ArrayBuffer> | undefined });
    this.dec = dec;
    this.counts.codec = c.codec;
    this.counts.width = c.width;
    this.counts.height = c.height;
  }

  private fail() {
    if (this.closed) return;
    this.order.lose();
    if (this.dec && this.dec.state !== "closed") this.dec.close();
    this.dec = null;
    this.config = "";
    this.requestKey();
  }

  private show(f: VideoFrame) {
    this.counts.decoded++;
    const now = performance.now();
    const ts = f.timestamp / 1000;
    // Lissage : même retard que la voix de cette personne si on l'entend, sinon celui de la gigue vidéo.
    const own = this.pace.base + this.pace.target;
    const voice = this.audioOffset();
    const due = ts + Math.min(voice === null ? own : Math.max(own, voice), this.pace.base + 300);
    if (document.hidden || due <= now + 2) {
      this.flush(now);
      this.render(f, now);
      return;
    }
    this.queue.push({ f, due });
    this.schedule(now);
  }

  private schedule(now: number) {
    if (this.timer || !this.queue.length) return;
    this.timer = setTimeout(
      () => {
        this.timer = null;
        const t = performance.now();
        while (this.queue.length && this.queue[0].due <= t + 2) {
          const q = this.queue.shift()!;
          // Deux images échues en même temps : seule la plus récente est utile.
          if (this.queue.length && this.queue[0].due <= t + 2) q.f.close();
          else this.render(q.f, t);
        }
        this.schedule(t);
      },
      Math.max(0, this.queue[0].due - now),
    );
  }

  private flush(_now: number) {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    for (const q of this.queue) q.f.close();
    this.queue = [];
  }

  private render(f: VideoFrame, now: number) {
    this.counts.rendered++;
    this.counts.delayMs += (now - f.timestamp / 1000 - this.counts.delayMs) * 0.1;
    this.sink.write(f);
  }

  stats(): VideoReceiverStats {
    const { overload, delayMs, ...c } = this.counts;
    return { ...c, delayMs: Math.round(delayMs), dropped: this.order.stats.dropped + overload, keyRequests: this.order.stats.keyRequests };
  }

  close() {
    if (this.closed) return;
    this.closed = true;
    clearInterval(this.watchdog);
    this.flush(0);
    if (this.dec && this.dec.state !== "closed") this.dec.close();
    this.dec = null;
    this.sink.close();
  }
}

/** Décode UNE image clé en vignette (aperçu sombre d'un partage que l'on ne regarde pas encore). */
export async function keyframeThumb(payload: Uint8Array): Promise<string | null> {
  const p = parseVideo(payload);
  if (!p?.config) return null;
  const c = p.config;
  return new Promise((resolve) => {
    let done = false;
    const end = (v: string | null) => {
      if (done) return;
      done = true;
      if (dec.state !== "closed") dec.close();
      resolve(v);
    };
    const dec = new VideoDecoder({
      output: (f) => {
        if (done) return f.close();
        const size = fit(f.displayWidth, f.displayHeight, 640, 360);
        const cv = document.createElement("canvas");
        cv.width = size.width;
        cv.height = size.height;
        cv.getContext("2d")!.drawImage(f, 0, 0, size.width, size.height);
        f.close();
        cv.toBlob((b) => end(b && URL.createObjectURL(b)), "image/webp", 0.7);
      },
      error: () => end(null),
    });
    try {
      dec.configure({ codec: c.codec, codedWidth: c.width, codedHeight: c.height, optimizeForLatency: true, description: c.description as Uint8Array<ArrayBuffer> | undefined });
      dec.decode(new EncodedVideoChunk({ type: "key", timestamp: 0, data: p.data as Uint8Array<ArrayBuffer> }));
      // flush() garantit la sortie même si le décodeur retient l'image ; toBlob finit après.
      dec.flush().catch(() => end(null));
      setTimeout(() => end(null), 3000);
    } catch {
      end(null);
    }
  });
}
