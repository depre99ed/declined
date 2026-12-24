// Prépare un son pour la table : n'importe quel fichier lisible par Windows devient 5 secondes d'Opus au plus,
// à un niveau raisonnable, sans rien garder du fichier d'origine.
import type { CueName } from "../api/types";
import { core } from "../state/core.svelte";
import { FRAME, OpusFile } from "./opus";
import { peaksOf, loudness } from "./recorder";

const RATE = 48_000;
export const MAX_SOUND_MS = 5_000;
const MAX_FILE = 50 << 20;
/** Crête et niveau moyen visés : un son trop fort est baissé, un son faible un peu relevé. */
const PEAK = 0.7;
const RMS = 0.14;

export interface Source {
  name: string;
  buffer: AudioBuffer;
  durationMs: number;
  peaks: number[];
}

export async function readSound(file: File): Promise<Source> {
  if (file.size > MAX_FILE) throw new Error("Ce fichier est trop lourd : 50 Mo au plus.");
  const ctx = new OfflineAudioContext(2, 1, RATE);
  const buffer = await ctx.decodeAudioData(await file.arrayBuffer()).catch(() => {
    throw new Error("Ce fichier audio n'est pas lisible. Essaie un MP3, un WAV ou un OGG.");
  });
  const x = buffer.getChannelData(0);
  const step = Math.max(FRAME, Math.floor(x.length / 64));
  const levels: number[] = [];
  for (let i = 0; i + step <= x.length && levels.length < 64; i += step) {
    let sum = 0;
    for (let k = i; k < i + step; k++) sum += x[k] * x[k];
    levels.push(loudness(Math.sqrt(sum / step)));
  }
  return { name: file.name.replace(/\.[^.]+$/, "").slice(0, 32), buffer, durationMs: buffer.duration * 1000, peaks: peaksOf(levels.length ? levels : [0]) };
}

/** Extrait à partir de `startMs`, au bon niveau, avec un fondu aux coupures. */
export function cut(src: Source, startMs: number, maxMs = MAX_SOUND_MS): Float32Array<ArrayBuffer>[] {
  const from = Math.round((startMs / 1000) * RATE);
  const n = Math.min(src.buffer.length - from, (maxMs / 1000) * RATE);
  const pcm = Array.from({ length: Math.min(2, src.buffer.numberOfChannels) }, (_, c) => src.buffer.getChannelData(c).slice(from, from + n));
  let peak = 0;
  let sum = 0;
  for (const c of pcm)
    for (const v of c) {
      peak = Math.max(peak, Math.abs(v));
      sum += v * v;
    }
  const rms = Math.sqrt(sum / (n * pcm.length || 1));
  const gain = peak ? Math.min(4, PEAK / peak, RMS / rms) : 1;
  const fade = Math.min(480, n >> 1);
  const [cutIn, cutOut] = [from > 0, from + n < src.buffer.length];
  for (const c of pcm)
    for (let i = 0; i < n; i++) {
      let g = gain;
      if (cutIn && i < fade) g *= i / fade;
      if (cutOut && i >= n - fade) g *= (n - 1 - i) / fade;
      c[i] *= g;
    }
  return pcm;
}

export async function encodeSound(pcm: Float32Array[]): Promise<Uint8Array> {
  const n = pcm[0].length;
  const file = new OpusFile("sound", pcm.length);
  for (let i = 0; i < n; i += FRAME) {
    file.push(
      pcm.map((c) => {
        const f = new Float32Array(FRAME);
        f.set(c.subarray(i, i + FRAME));
        return f;
      }),
    );
  }
  return file.finish(n);
}

/** Remplace un son de l'appli, chez soi seulement. Le volume choisi est mis dans le son lui-même. */
export async function uploadCue(cue: CueName, src: Source, a: { startMs: number; maxMs: number; volume: number }) {
  const pcm = cut(src, a.startMs, a.maxMs);
  for (const c of pcm) for (let i = 0; i < c.length; i++) c[i] *= a.volume / 100;
  const path = await core.backend.stageFile({ name: "son.ogg", bytes: await encodeSound(pcm) });
  return core.backend.setCueSound({ cue, name: src.name || "Mon son", path });
}

export async function uploadSound(serverId: string, src: Source, a: { name: string; startMs: number; emoji: string | null; volume: number }) {
  const bytes = await encodeSound(cut(src, a.startMs));
  const path = await core.backend.stageFile({ name: "son.ogg", bytes });
  return core.backend.uploadSound({ serverId, name: a.name, path, emoji: a.emoji, volume: a.volume });
}

/** Ajoute à « Mes sons », gardés chez moi. */
export async function uploadMySound(src: Source, a: { name: string; startMs: number; emoji: string | null; volume: number }) {
  const path = await core.backend.stageFile({ name: "son.ogg", bytes: await encodeSound(cut(src, a.startMs)) });
  return core.backend.addMySound({ name: a.name, path, emoji: a.emoji, volume: a.volume });
}
