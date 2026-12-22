// Enregistrement d'un message vocal : micro → suppression du bruit → voix modifiée → volume → Opus, comme en
// appel. Tout reste en mémoire. Le micro est rendu dès la fin, quelle que soit la façon dont ça finit.
import voiceUrl from "../call/worklets/voice.js?url&no-inline";
import { VOICE_LATENCY, type VoiceMode } from "../call/worklets/voice.js";
import captureUrl from "../call/worklets/capture.js?url&no-inline";
import { createDenoiser, type Denoiser, type NoiseMode } from "../call/denoise";
import { mediaError } from "../call/errors";
import { OpusFile } from "./opus";

const RATE = 48_000;
const FRAME_MS = 20;
export const MAX_MS = 10 * 60_000;
const MIN_MS = 300;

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

export class VoiceRecorder {
  private levels: number[] = [];
  private opus = new OpusFile("voice");
  private done = false;
  private stream: MediaStream;
  private ctx: AudioContext;
  private denoiser: Denoiser | null;
  private capture: AudioWorkletNode;
  private latency: number;
  private ev: RecorderEvents;

  private constructor(ctx: AudioContext, stream: MediaStream, denoiser: Denoiser | null, voice: AudioWorkletNode | null, capture: AudioWorkletNode, ev: RecorderEvents) {
    this.ev = ev;
    this.ctx = ctx;
    this.stream = stream;
    this.denoiser = denoiser;
    this.capture = capture;
    this.latency = (denoiser?.latencyMs ?? 0) + (voice ? (VOICE_LATENCY / RATE) * 1000 : 0);
    if (denoiser) {
      denoiser.onFailure = () => {
        // Comme en appel : le son continue, sans la suppression du bruit.
        this.denoiser = null;
      };
    }
    // La vraie voix ne part jamais à la place de la voix modifiée.
    if (voice) voice.onprocessorerror = () => this.interrupt("voice");
    stream.getAudioTracks()[0].addEventListener("ended", () => this.interrupt("device"));
    capture.port.onmessage = (e: MessageEvent<{ pcm: Float32Array[]; rms: number }>) => this.frame(e.data.pcm, e.data.rms);
  }

  /** `signal` : abandon pendant l'ouverture ; le micro ne reste jamais ouvert derrière. */
  static async open(o: RecorderOptions, ev: RecorderEvents, signal: AbortSignal): Promise<VoiceRecorder> {
    const ctx = new AudioContext({ sampleRate: RATE, latencyHint: "interactive" });
    let stream: MediaStream | null = null;
    let denoiser: Denoiser | null = null;
    try {
      await Promise.all([ctx.audioWorklet.addModule(captureUrl), o.voiceChange === "off" ? null : ctx.audioWorklet.addModule(voiceUrl)]);
      if (o.noiseSuppression !== "off") denoiser = await createDenoiser(ctx, o.noiseSuppression).catch(() => null);
      signal.throwIfAborted();
      const want = (deviceId: string | null) =>
        navigator.mediaDevices.getUserMedia({
          audio: { deviceId: deviceId ? { exact: deviceId } : undefined, echoCancellation: o.echoCancellation, noiseSuppression: false, autoGainControl: true, channelCount: 1, sampleRate: RATE },
        });
      stream = await want(o.deviceId)
        .catch((e: DOMException) => {
          if (o.deviceId && (e.name === "OverconstrainedError" || e.name === "NotFoundError")) return want(null);
          throw e;
        })
        .catch((e) => {
          throw mediaError("mic", e) ?? e;
        });
      signal.throwIfAborted();
      const voice = o.voiceChange === "off" ? null : new AudioWorkletNode(ctx, "declined-voice", { outputChannelCount: [1], channelCount: 1, channelCountMode: "explicit", processorOptions: { mode: o.voiceChange } });
      const gain = new GainNode(ctx, { gain: o.volume });
      const capture = new AudioWorkletNode(ctx, "declined-capture", { numberOfOutputs: 0, processorOptions: { channels: 1 } });
      const rec = new VoiceRecorder(ctx, stream, denoiser, voice, capture, ev);
      let last: AudioNode = ctx.createMediaStreamSource(stream);
      for (const n of [denoiser?.node, voice, gain, capture]) if (n) last = last.connect(n);
      if (ctx.state === "suspended") void ctx.resume();
      return rec;
    } catch (e) {
      stream?.getTracks().forEach((t) => t.stop());
      denoiser?.dispose();
      void ctx.close();
      throw e;
    }
  }

  get ms() {
    return this.levels.length * FRAME_MS;
  }

  private frame(pcm: Float32Array[], rms: number) {
    if (this.done) return;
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

  /** Rend le micro. Ce qui est déjà enregistré reste disponible pour `finish`. */
  private release() {
    this.done = true;
    this.capture.port.postMessage("stop");
    this.capture.port.onmessage = null;
    this.stream.getTracks().forEach((t) => t.stop());
    this.denoiser?.dispose();
    this.denoiser = null;
    if (this.ctx.state !== "closed") void this.ctx.close();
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
