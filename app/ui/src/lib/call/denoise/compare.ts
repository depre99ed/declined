// Test du micro : enregistrer quelques secondes, puis passer d'une version à l'autre pendant l'écoute.
// Le son reste en mémoire ; clear() l'efface.
import { create, type NoiseMode } from "./index";
import { VOICE_LATENCY, VoiceShift, type VoiceMode } from "../worklets/voice.js";
import workletUrl from "./worklet.js?url&no-inline";

const RATE = 48000;
const DELAY = 1888;

/** Enregistre `seconds` secondes au plus. `signal` arrête plus tôt en gardant ce qui est pris. */
export async function record(stream: MediaStream, seconds: number, signal: AbortSignal, onProgress: (done: number, level: number) => void): Promise<Float32Array<ArrayBuffer>> {
  const ctx = new AudioContext({ sampleRate: RATE, latencyHint: "interactive" });
  try {
    await ctx.audioWorklet.addModule(workletUrl);
    const src = ctx.createMediaStreamSource(stream);
    const tap = new AudioWorkletNode(ctx, "declined-tap", { numberOfOutputs: 0, channelCount: 1, channelCountMode: "explicit" });
    const all = new Float32Array(RATE * seconds);
    let n = 0;
    await new Promise<void>((done) => {
      const end = () => done();
      signal.addEventListener("abort", end, { once: true });
      stream.getAudioTracks()[0]?.addEventListener("ended", end, { once: true });
      tap.port.onmessage = ({ data }: MessageEvent<Float32Array>) => {
        const part = data.subarray(0, all.length - n);
        all.set(part, n);
        n += part.length;
        let sum = 0;
        for (const v of part) sum += v * v;
        onProgress(n / all.length, Math.sqrt(sum / (part.length || 1)));
        if (n >= all.length) done();
      };
      if (signal.aborted) return done();
      src.connect(tap);
    });
    tap.port.postMessage("stop");
    src.disconnect();
    const out = all.slice(0, n);
    all.fill(0);
    return out;
  } finally {
    void ctx.close();
  }
}

/** Calcule la version nettoyée, plus vite que le temps réel, avec exactement le code des appels. */
export async function clean(raw: Float32Array<ArrayBuffer>, mode: NoiseMode): Promise<Float32Array<ArrayBuffer>> {
  const ctx = new OfflineAudioContext(1, raw.length + DELAY, RATE);
  const src = ctx.createBufferSource();
  src.buffer = toBuffer(raw);
  const d = await create(ctx, mode);
  let error: unknown = null;
  d.onFailure = (e) => (error = e);
  src.connect(d.node).connect(ctx.destination);
  src.start();
  const done = await ctx.startRendering();
  d.dispose();
  if (error) throw error;
  return done.getChannelData(0).slice(DELAY, DELAY + raw.length);
}

function toBuffer(x: Float32Array<ArrayBuffer>) {
  const b = new AudioBuffer({ length: Math.max(1, x.length), sampleRate: RATE });
  b.copyToChannel(x, 0);
  return b;
}

/** Voix modifiée, avec exactement le code des appels. */
export function disguise(x: Float32Array<ArrayBuffer>, mode: VoiceMode): Float32Array<ArrayBuffer> {
  const v = new VoiceShift(mode);
  const out = new Float32Array(x.length + VOICE_LATENCY);
  for (let i = 0; i < out.length; i += 128) {
    const block = new Float32Array(Math.min(128, out.length - i));
    block.set(x.subarray(i, i + block.length));
    v.process(block, out.subarray(i, i + block.length));
  }
  return out.slice(VOICE_LATENCY);
}

/** Joue les versions ensemble, une seule audible : on bascule sans perdre le fil. */
export class Player {
  private ctx: AudioContext | null = null;
  private gains: GainNode[] = [];
  private start = 0;
  constructor(
    private versions: Float32Array<ArrayBuffer>[],
    private onEnd: () => void,
  ) {}

  async play(which: number, sink: string | null, volume: number) {
    this.stop();
    const ctx = (this.ctx = new AudioContext({ sampleRate: RATE }));
    if (sink) await (ctx as AudioContext & { setSinkId(id: string): Promise<void> }).setSinkId(sink).catch(() => {});
    if (this.ctx !== ctx) return;
    this.start = ctx.currentTime + 0.05;
    this.gains = this.versions.map((x, i) => {
      const src = new AudioBufferSourceNode(ctx, { buffer: toBuffer(x) });
      const g = new GainNode(ctx, { gain: i === which ? 1 : 0 });
      src.connect(g).connect(new GainNode(ctx, { gain: volume })).connect(ctx.destination);
      src.start(this.start);
      if (i === 0) src.onended = () => this.ctx === ctx && (this.stop(), this.onEnd());
      return g;
    });
  }

  choose(which: number) {
    const t = this.ctx?.currentTime ?? 0;
    this.gains.forEach((g, i) => g.gain.setTargetAtTime(i === which ? 1 : 0, t, 0.01));
  }

  /** Avancement de la lecture, de 0 à 1. */
  get progress() {
    return this.ctx ? Math.max(0, Math.min(1, (this.ctx.currentTime - this.start) / (this.versions[0].length / RATE))) : 0;
  }

  stop() {
    void this.ctx?.close();
    this.ctx = null;
    this.gains = [];
  }

  clear() {
    this.stop();
    this.versions.forEach((x) => x.fill(0));
  }
}
