// Fonctions appelées par run.py dans un vrai Chromium.
import { create, createDenoiser, type NoiseMode } from "../../src/lib/call/denoise";
import tapUrl from "../../src/lib/call/denoise/worklet.js?url&no-inline";

const RATE = 48000;
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const b64 = (x: Float32Array) => {
  const u = new Uint8Array(x.buffer, x.byteOffset, x.byteLength);
  let s = "";
  for (let i = 0; i < u.length; i += 32768) s += String.fromCharCode(...u.subarray(i, i + 32768));
  return btoa(s);
};
const biggestJump = (x: Float32Array) => {
  let m = 0;
  for (let i = 2; i < x.length; i++) m = Math.max(m, Math.abs(x[i] - 2 * x[i - 1] + x[i - 2]));
  return m;
};

/** Enregistre un nœud pendant l'appel (essai seulement). */
function tap(ctx: AudioContext, from: AudioNode) {
  const node = new AudioWorkletNode(ctx, "declined-tap", { numberOfOutputs: 0 });
  const parts: Float32Array[] = [];
  node.port.onmessage = (e) => parts.push(e.data);
  from.connect(node);
  return () => {
    node.port.postMessage("stop");
    const out = new Float32Array(parts.length * 4800);
    parts.forEach((p, i) => out.set(p, i * 4800));
    return out;
  };
}

const api = {
  /** Faux micro → suppression → enregistrement, en temps réel. */
  async mic(mode: NoiseMode, seconds: number) {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: 1, sampleRate: RATE } });
    const ctx = new AudioContext({ sampleRate: RATE, latencyHint: "interactive" });
    await ctx.audioWorklet.addModule(tapUrl);
    const t0 = performance.now();
    const d = await createDenoiser(ctx, mode);
    const loadMs = performance.now() - t0;
    const failures: string[] = [];
    d.onFailure = (e) => failures.push(String(e));
    const src = ctx.createMediaStreamSource(stream);
    src.connect(d.node).connect(ctx.destination);
    const a = tap(ctx, src);
    const b = tap(ctx, d.node);
    await wait(seconds * 1000);
    const raw = a();
    const out = b();
    const light = d.light;
    d.dispose();
    stream.getTracks().forEach((t) => t.stop());
    await ctx.close();
    return { loadMs, failures, light, latencyMs: d.latencyMs, raw: b64(raw), out: b64(out) };
  },

  /** Son fourni, calculé hors temps réel. Rend aussi le temps passé. */
  async offline(data: string, mode: NoiseMode) {
    const x = new Float32Array(Uint8Array.from(atob(data), (c) => c.charCodeAt(0)).buffer);
    const ctx = new OfflineAudioContext(1, x.length, RATE);
    const buffer = ctx.createBuffer(1, x.length, RATE);
    buffer.copyToChannel(x, 0);
    const src = new AudioBufferSourceNode(ctx, { buffer });
    const d = await create(ctx, mode);
    src.connect(d.node).connect(ctx.destination);
    src.start();
    const t = performance.now();
    const y = (await ctx.startRendering()).getChannelData(0);
    return { ms: performance.now() - t, seconds: x.length / RATE, out: b64(y) };
  },

  /** Son pur et changements de mode rapprochés : aucun saut ne doit apparaître. */
  async clicks() {
    const ctx = new AudioContext({ sampleRate: RATE });
    await ctx.audioWorklet.addModule(tapUrl);
    const osc = new OscillatorNode(ctx, { frequency: 200 });
    const gain = new GainNode(ctx, { gain: 0.3 });
    const d = await createDenoiser(ctx, "off");
    osc.connect(gain).connect(d.node).connect(ctx.destination);
    osc.start();
    await wait(200);
    const get = tap(ctx, d.node);
    for (const m of ["strong", "standard", "off", "strong", "off", "standard", "strong", "standard", "off"] as NoiseMode[]) {
      await d.setMode(m);
      await wait(700);
    }
    const x = get();
    d.dispose();
    await ctx.close();
    return { jump: biggestJump(x), pure: 0.3 * (2 * Math.PI * (200 / RATE)) ** 2, seconds: x.length / RATE };
  },

  /** Charge simulée : passage seul au mode léger, puis abandon propre avec le son brut. */
  async overload(load: number) {
    const ctx = new AudioContext({ sampleRate: RATE });
    await ctx.audioWorklet.addModule(tapUrl);
    const d = await create(ctx, "strong", { forceLoad: load });
    let failure: string | null = null;
    d.onFailure = (e) => (failure = String(e));
    const osc = new OscillatorNode(ctx, { frequency: 200 });
    osc.connect(d.node).connect(ctx.destination);
    osc.start();
    await wait(5000);
    const get = tap(ctx, d.node);
    await wait(500);
    const x = get();
    const r = { light: d.light, failure, rms: Math.sqrt(x.reduce((s, v) => s + v * v, 0) / x.length), latencyMs: d.latencyMs };
    d.dispose();
    await ctx.close();
    return r;
  },
};
export type Api = typeof api;
Object.assign(window, { __denoise: api });
document.title = "prêt";
