// Enregistrement d'un message vocal : micro → suppression du bruit → voix modifiée → volume → Opus, comme en
// appel. Tout reste en mémoire. Le micro est rendu dès la fin, quelle que soit la façon dont ça finit.
//
// Le circuit du son dépend de la sortie audio, même muette : sur certains téléphones, ouvrir le micro la coupe, et plus
// rien n'arrive sans aucune erreur. On n'annonce donc « ça enregistre » qu'au premier son reçu, on surveille la suite, et
// en dernier recours on lit le micro sans passer par ce circuit.
import voiceUrl from "../call/worklets/voice.js?url&no-inline";
import { VOICE_LATENCY, type VoiceMode } from "../call/worklets/voice.js";
import captureUrl from "../call/worklets/capture.js?url&no-inline";
import { createDenoiser, type Denoiser, type NoiseMode } from "../call/denoise";
import { mediaError } from "../call/errors";
import { isPhone } from "../util/platform";
import { FRAME, OpusFile } from "./opus";
import { Reframer } from "./reframe";

const RATE = 48_000;
const FRAME_MS = 20;
export const MAX_MS = 10 * 60_000;
const MIN_MS = 300;
/** Sans une seule trame pendant ce temps, le circuit est mort (il en faut une toutes les 20 ms). */
const STUCK_MS = 1500;
const NO_SOUND = "Ton micro s'est ouvert, mais aucun son n'en arrive. Ferme les autres applis qui l'utilisent, puis réessaie.";

export interface Clip {
  bytes: Uint8Array;
  durationMs: number;
  peaks: number[];
}

export interface RecorderOptions {
  deviceId: string | null;
  echoCancellation: boolean;
  noiseSuppression: NoiseMode;
  voiceChange: VoiceMode;
  volume: number;
}

export interface RecorderEvents {
  /** Toutes les 20 ms : volume (0 à 1) et temps écoulé. */
  onLevel(level: number, ms: number): void;
  /** Arrêt sans qu'on l'ait demandé : durée maximale, micro débranché, ou voix modifiée en panne (rien n'est gardé). */
  onStop(why: "limit" | "device" | "voice"): void;
  /** La suppression du bruit demandée ne s'applique pas (ou plus) : le son est gardé tel quel. Une fois au plus. */
  onRaw(): void;
}

/** Volume affiché, en décibels comme l'oreille (-55 dB = 0, -10 dB = 1), creusé pour que les syllabes se voient. */
export const loudness = (rms: number) => Math.max(0, Math.min(1, (20 * Math.log10(rms || 1e-6) + 55) / 45)) ** 2.2;

/** 64 crêtes au plus, la plus forte de chaque tranche. */
export function peaksOf(levels: number[], n = 64): number[] {
  const count = Math.min(n, levels.length);
  const top = levels.reduce((m, v) => Math.max(m, v), 0.25);
  return Array.from({ length: count }, (_, i) => {
    let max = 0;
    for (let k = Math.floor((i * levels.length) / count); k < Math.floor(((i + 1) * levels.length) / count); k++) max = Math.max(max, levels[k]);
    return Math.round((255 * max) / top);
  });
}

type Reader = ReadableStreamDefaultReader<AudioData>;
type TrackProcessor = new (o: { track: MediaStreamTrack }) => { readable: ReadableStream<AudioData> };

export class VoiceRecorder {
  private levels: number[] = [];
  private opus = new OpusFile("voice");
  private done = false;
  private stream: MediaStream;
  private o: RecorderOptions;
  private ev: RecorderEvents;
  private ctx: AudioContext | null = null;
  private denoiser: Denoiser | null = null;
  private capture: AudioWorkletNode | null = null;
  private reader: Reader | null = null;
  private latency = 0;
  /** Heure de la dernière trame. */
  private at = 0;
  private first: (() => void) | null = null;
  private guard: ReturnType<typeof setInterval> | null = null;
  private repairing = false;
  private toldRaw = false;
  /** Par quel chemin le son arrive : utile aux essais. */
  path: "" | "circuit" | "direct" = "";

  private constructor(stream: MediaStream, o: RecorderOptions, ev: RecorderEvents) {
    this.stream = stream;
    this.o = o;
    this.ev = ev;
    stream.getAudioTracks()[0].addEventListener("ended", () => this.interrupt("device"));
  }

  /** `signal` : abandon pendant l'ouverture ; le micro ne reste jamais ouvert derrière. */
  static async open(o: RecorderOptions, ev: RecorderEvents, signal: AbortSignal): Promise<VoiceRecorder> {
    const want = (deviceId: string | null) =>
      navigator.mediaDevices.getUserMedia({
        // Rien ne joue pendant qu'on enregistre : sur un téléphone, l'annulation d'écho ne ferait que passer tout le son
        // en mode « appel », ce qui peut couper la sortie dont dépend le circuit.
        audio: { deviceId: deviceId ? { exact: deviceId } : undefined, echoCancellation: o.echoCancellation && !isPhone, noiseSuppression: false, autoGainControl: true, channelCount: 1, sampleRate: RATE },
      });
    // Le micro d'abord : le circuit démarre ensuite sur une sortie qui ne bougera plus.
    const stream = await want(o.deviceId)
      .catch((e: DOMException) => {
        if (o.deviceId && (e.name === "OverconstrainedError" || e.name === "NotFoundError")) return want(null);
        throw e;
      })
      .catch((e) => {
        throw mediaError("mic", e) ?? e;
      });
    let rec: VoiceRecorder | null = null;
    try {
      signal.throwIfAborted();
      rec = new VoiceRecorder(stream, o, ev);
      if (!(await rec.listen(signal))) throw new Error(NO_SOUND);
      return rec;
    } catch (e) {
      stream.getTracks().forEach((t) => t.stop());
      rec?.cancel();
      throw e;
    }
  }

  /** Ouvre un chemin qui donne vraiment du son. */
  private async listen(signal?: AbortSignal): Promise<boolean> {
    for (let i = 0; i < 2; i++) {
      const ok = await this.build().then(
        () => this.heard(),
        () => false,
      );
      signal?.throwIfAborted();
      if (this.done) return false;
      if (ok) return this.follow("circuit");
      this.dismantle();
    }
    const ok = await this.direct();
    signal?.throwIfAborted();
    return ok && !this.done && this.follow("direct");
  }

  private async build() {
    const { voiceChange, noiseSuppression, volume } = this.o;
    const ctx = (this.ctx = new AudioContext({ sampleRate: RATE, latencyHint: "interactive" }));
    await Promise.all([ctx.audioWorklet.addModule(captureUrl), voiceChange === "off" ? null : ctx.audioWorklet.addModule(voiceUrl)]);
    const denoiser = noiseSuppression === "off" ? null : await createDenoiser(ctx, noiseSuppression).catch(() => null);
    if (this.done || this.ctx !== ctx) return void denoiser?.dispose();
    this.plain = !denoiser;
    this.denoiser = denoiser;
    if (denoiser) {
      denoiser.onFailure = () => {
        // Comme en appel : le son continue, sans la suppression du bruit.
        this.denoiser = null;
        this.plain = true;
        this.raw();
      };
    }
    const voice = voiceChange === "off" ? null : new AudioWorkletNode(ctx, "declined-voice", { outputChannelCount: [1], channelCount: 1, channelCountMode: "explicit", processorOptions: { mode: voiceChange } });
    // La vraie voix ne part jamais à la place de la voix modifiée.
    if (voice) voice.onprocessorerror = () => this.interrupt("voice");
    this.latency = (denoiser?.latencyMs ?? 0) + (voice ? (VOICE_LATENCY / RATE) * 1000 : 0);
    const capture = (this.capture = new AudioWorkletNode(ctx, "declined-capture", { processorOptions: { channels: 1 } }));
    capture.port.onmessage = (e: MessageEvent<{ pcm: Float32Array[]; rms: number }>) => this.frame(e.data.pcm, e.data.rms);
    let last: AudioNode = ctx.createMediaStreamSource(this.stream);
    for (const n of [denoiser?.node, voice, new GainNode(ctx, { gain: volume }), capture]) if (n) last = last.connect(n);
    // Relié à la sortie, sans un bruit : un circuit qui n'y mène pas peut ne jamais tourner.
    capture.connect(new GainNode(ctx, { gain: 0 })).connect(ctx.destination);
    if (ctx.state !== "running") void ctx.resume().catch(() => {});
  }

  /** Sans circuit : les trames du micro, telles quelles. Jamais si la voix devait être modifiée. */
  private async direct(): Promise<boolean> {
    const P = (globalThis as { MediaStreamTrackProcessor?: TrackProcessor }).MediaStreamTrackProcessor;
    if (this.o.voiceChange !== "off" || !P || this.done) return false;
    try {
      this.latency = 0;
      const reader = (this.reader = new P({ track: this.stream.getAudioTracks()[0] }).readable.getReader());
      const cut = new Reframer(FRAME, RATE, this.o.volume, (pcm, rms) => this.frame([pcm], rms));
      void (async () => {
        for (;;) {
          const { value, done } = await reader.read();
          if (done || !value) return;
          const pcm = new Float32Array(value.numberOfFrames);
          value.copyTo(pcm, { planeIndex: 0, format: "f32-planar" });
          cut.push(pcm, value.sampleRate);
          value.close();
          if (this.done || this.reader !== reader) return;
        }
      })().catch(() => {});
      return await this.heard();
    } catch {
      return false;
    }
  }

  /** `true` dès la première trame. */
  private heard(ms = STUCK_MS): Promise<boolean> {
    return new Promise((r) => {
      const late = setTimeout(() => ((this.first = null), r(false)), ms);
      this.first = () => (clearTimeout(late), (this.first = null), r(true));
    });
  }

  /** Le son passe sans suppression du bruit. */
  private plain = false;
  private raw() {
    if (this.toldRaw || !this.plain || this.o.noiseSuppression === "off") return;
    this.toldRaw = true;
    this.ev.onRaw();
  }

  private follow(path: "circuit" | "direct") {
    this.path = path;
    if (path === "direct") this.plain = true;
    this.raw();
    this.guard ??= setInterval(() => void this.check(), 500);
    return true;
  }

  /** Le son s'est arrêté en route (casque branché, sortie changée) : on relance, puis on reconstruit. */
  private async check() {
    if (this.done || this.repairing || performance.now() - this.at < STUCK_MS) return;
    this.repairing = true;
    try {
      if (this.ctx && this.ctx.state !== "closed") {
        void this.ctx.resume().catch(() => {});
        if (await this.heard(700)) return;
      }
      if (this.done) return;
      this.dismantle();
      if (!(await this.listen())) this.interrupt("device");
    } finally {
      this.repairing = false;
    }
  }

  get ms() {
    return this.levels.length * FRAME_MS;
  }

  private frame(pcm: Float32Array[], rms: number) {
    if (this.done) return;
    this.at = performance.now();
    this.first?.();
    try {
      this.opus.push(pcm);
    } catch {
      return this.interrupt("device");
    }
    const level = loudness(rms);
    this.levels.push(level);
    this.ev.onLevel(level, this.ms);
    if (this.ms >= MAX_MS) this.interrupt("limit");
  }

  private interrupt(why: "limit" | "device" | "voice") {
    if (this.done) return;
    this.release();
    if (why === "voice") this.cancel();
    this.ev.onStop(why);
  }

  /** Défait le circuit ; le micro, lui, reste ouvert. */
  private dismantle() {
    if (this.capture) {
      this.capture.port.postMessage("stop");
      this.capture.port.onmessage = null;
    }
    this.capture = null;
    this.denoiser?.dispose();
    this.denoiser = null;
    void this.reader?.cancel().catch(() => {});
    this.reader = null;
    if (this.ctx && this.ctx.state !== "closed") void this.ctx.close().catch(() => {});
    this.ctx = null;
  }

  /** Rend le micro. Ce qui est déjà enregistré reste disponible pour `finish`. */
  private release() {
    this.done = true;
    if (this.guard) clearInterval(this.guard);
    this.guard = null;
    this.dismantle();
    this.stream.getTracks().forEach((t) => t.stop());
  }

  /** null : trop court pour être un message. */
  async finish(): Promise<Clip | null> {
    if (!this.done) {
      // La fin de la phrase est encore dans les traitements.
      await new Promise((r) => setTimeout(r, this.latency + FRAME_MS));
      if (!this.done) this.release();
    }
    if (this.ms < MIN_MS) {
      this.opus.close();
      return null;
    }
    return { bytes: await this.opus.finish(), durationMs: this.ms, peaks: peaksOf(this.levels) };
  }

  cancel() {
    if (!this.done) this.release();
    this.opus.close();
    this.levels = [];
  }
}
