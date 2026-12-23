// Suppression de bruit locale. Tout se passe sur le PC : aucun son n'est envoyé pour être traité.
// Moteur : DeepFilterNet 3 réécrit en Rust (app/denoise), compilé en WebAssembly et exécuté dans le fil audio.
import workletUrl from "./worklet.js?url&no-inline";

export type NoiseMode = "off" | "standard" | "strong";

export interface Denoiser {
  /** Entrée et sortie : mono, 48 kHz. */
  readonly node: AudioNode;
  /** Retard ajouté en ce moment, en millisecondes. */
  readonly latencyMs: number;
  /** Le PC ne suivait pas : un filtre bien plus léger, moins efficace, a pris le relais. */
  readonly light: boolean;
  setMode(m: NoiseMode): Promise<void>;
  /** Le traitement s'est arrêté ; `node` laisse alors passer le son brut. */
  onFailure: ((e: unknown) => void) | null;
  dispose(): void;
}

const RATE = 48000;
/** 448 échantillons d'avance pour les blocs de 128, plus 1440 dans le moteur. */
const LATENCY_MS = (1888 / RATE) * 1000;
const MODE: Record<NoiseMode, number> = { off: 0, standard: 1, strong: 2 };

interface Exports {
  memory: WebAssembly.Memory;
  alloc(n: number): number;
  init(p: number, n: number): number;
  input(): number;
  output(): number;
  set_mode(mode: number, now: number): void;
  reset(): void;
  process(): void;
}
interface Engine {
  module: WebAssembly.Module;
  /** Mémoire du moteur, poids déjà lus : le fil audio n'a plus qu'à la copier. */
  memory: ArrayBuffer;
  input: number;
  output: number;
}

const pause = () => new Promise<void>((r) => setTimeout(r));

let engine: Promise<Engine> | null = null;

async function build(): Promise<Engine> {
  const { readWasm, readWeights } = await import("./assets");
  const module = await WebAssembly.compile(readWasm());
  await pause();
  const w = (await WebAssembly.instantiate(module, {})).exports as unknown as Exports;
  const weights = readWeights();
  const p = w.alloc(weights.length);
  new Uint8Array(w.memory.buffer, p, weights.length).set(weights);
  if (!w.init(p, weights.length)) throw new Error("Poids de la suppression de bruit illisibles");
  // Quelques tours à vide, par petits paquets : le navigateur compile alors la version rapide du code,
  // que le fil audio reçoit déjà prête.
  for (const mode of [2, 3]) {
    w.set_mode(mode, 1);
    for (let i = 0; i < 20; i++) {
      for (let k = 0; k < 5; k++) w.process();
      await pause();
    }
  }
  w.reset();
  return { module, memory: w.memory.buffer.slice(0), input: w.input(), output: w.output() };
}

/** Prépare le moteur une seule fois ; un échec n'empêche pas de réessayer. */
function load(): Promise<Engine> {
  clearTimeout(idle);
  engine ??= build().catch((e) => {
    engine = null;
    throw e;
  });
  return engine;
}

// Le moteur et ses poids pèsent une dizaine de Mo : rendus une minute après le dernier appel.
let used = 0;
let idle: ReturnType<typeof setTimeout> | undefined;
function done() {
  if (--used > 0) return;
  clearTimeout(idle);
  idle = setTimeout(() => {
    if (!used) engine = null;
  }, 60_000);
}

const added = new WeakMap<BaseAudioContext, Promise<void>>();

export async function createDenoiser(ctx: AudioContext, mode: NoiseMode): Promise<Denoiser> {
  return create(ctx, mode);
}

/** Même chose, ouvert aussi au calcul hors temps réel (test du micro, essais). */
export async function create(ctx: BaseAudioContext, mode: NoiseMode, test: { forceLoad?: number } = {}): Promise<Denoiser> {
  if (ctx.sampleRate !== RATE) throw new Error(`Suppression de bruit : 48 kHz attendu, reçu ${ctx.sampleRate} Hz`);
  let ready = added.get(ctx);
  if (!ready) added.set(ctx, (ready = ctx.audioWorklet.addModule(workletUrl)));
  const [e] = await Promise.all([load(), ready]);
  const node = new AudioWorkletNode(ctx, "declined-denoise", {
    numberOfInputs: 1,
    numberOfOutputs: 1,
    outputChannelCount: [1],
    channelCount: 1,
    channelCountMode: "explicit",
    channelInterpretation: "speakers",
    processorOptions: { ...e, mode: MODE[mode], ...test },
  });
  let current = mode;
  let light = false;
  let failed = false;
  let gone = false;
  used++;
  const fail = (e: unknown) => {
    if (failed) return;
    failed = true;
    d.onFailure?.(e);
  };
  node.port.onmessage = ({ data }: MessageEvent<{ error?: string; light?: number }>) => {
    if (data.error) return fail(new Error(data.error));
    light = true;
    console.warn(`[bruit] le PC ne suit pas (${Math.round((data.light ?? 0) * 100)} % du temps disponible) : passage au mode léger`);
  };
  node.onprocessorerror = () => fail(new Error("Le traitement du son s'est arrêté"));
  const d: Denoiser = {
    node,
    get latencyMs() {
      return current === "off" || failed ? 0 : LATENCY_MS;
    },
    get light() {
      return light;
    },
    async setMode(m) {
      if (m === current) return;
      current = m;
      light = false;
      node.port.postMessage(MODE[m]);
    },
    onFailure: null,
    dispose() {
      if (!gone) done();
      gone = true;
      failed = true; // plus aucun avis après la fermeture
      d.onFailure = null;
      node.port.postMessage("stop");
      node.port.onmessage = null;
      node.disconnect();
    },
  };
  return d;
}
