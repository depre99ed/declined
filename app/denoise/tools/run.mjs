// Fait passer des fichiers WAV (mono, 48 kHz) dans le module livré, hors temps réel. Pour les mesures.
//   node run.mjs <module.wasm> <poids.bin> <dossier entrée> <dossier sortie> [strong|standard|light] [clé=valeur…] [filtre=texte]
// Le retard du moteur (30 ms) est retiré pour comparer échantillon par échantillon.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const HOP = 480;
const DELAY = 3 * HOP;
const KEYS = { aim: 0, max: 1, min: 2, release: 3, search: 4 };

export function readWav(file) {
  const b = readFileSync(file);
  let at = 12, fmt = 0, bits = 0, ch = 1;
  while (at < b.length) {
    const id = b.toString("latin1", at, at + 4), n = b.readUInt32LE(at + 4), p = at + 8;
    if (id === "fmt ") {
      fmt = b.readUInt16LE(p);
      ch = b.readUInt16LE(p + 2);
      bits = b.readUInt16LE(p + 14);
      if (b.readUInt32LE(p + 4) !== 48000 || ch !== 1) throw new Error(`${file} : mono 48 kHz attendu`);
    } else if (id === "data") {
      const count = Math.floor(n / (bits / 8)), x = new Float32Array(count);
      for (let i = 0; i < count; i++) x[i] = bits === 32 ? b.readFloatLE(p + 4 * i) : bits === 16 ? b.readInt16LE(p + 2 * i) / 32768 : NaN;
      return x;
    }
    at = p + n + (n & 1);
  }
  throw new Error(`${file} : WAV illisible (${fmt})`);
}

export function writeWav(file, x) {
  const h = Buffer.alloc(44);
  h.write("RIFF"); h.writeUInt32LE(36 + 4 * x.length, 4); h.write("WAVEfmt ", 8);
  h.writeUInt32LE(16, 16); h.writeUInt16LE(3, 20); h.writeUInt16LE(1, 22);
  h.writeUInt32LE(48000, 24); h.writeUInt32LE(192000, 28); h.writeUInt16LE(4, 32); h.writeUInt16LE(32, 34);
  h.write("data", 36); h.writeUInt32LE(4 * x.length, 40);
  writeFileSync(file, Buffer.concat([h, Buffer.from(x.buffer, x.byteOffset, x.byteLength)]));
}

export async function load(wasm, weights) {
  const { instance } = await WebAssembly.instantiate(readFileSync(wasm), {});
  const w = instance.exports, bytes = readFileSync(weights), p = w.alloc(bytes.length);
  new Uint8Array(w.memory.buffer, p, bytes.length).set(bytes);
  if (!w.init(p, bytes.length)) throw new Error("poids refusés");
  return w;
}

export function run(w, x) {
  const y = new Float32Array(x.length);
  const input = new Float32Array(w.memory.buffer, w.input(), HOP), output = new Float32Array(w.memory.buffer, w.output(), HOP);
  for (let i = 0; i < x.length + DELAY; i += HOP) {
    input.fill(0);
    if (i < x.length) input.set(x.subarray(i, i + HOP));
    w.process();
    const o = i - DELAY;
    for (let k = 0; k < HOP; k++) if (o + k >= 0 && o + k < y.length) y[o + k] = output[k];
  }
  return y;
}

if (process.argv[1]?.endsWith("run.mjs")) {
  const [wasm, weights, src, dst, ...opts] = process.argv.slice(2);
  const w = await load(wasm, weights);
  const only = opts.find((o) => o.startsWith("filtre="))?.slice(7) ?? "";
  const mode = opts.includes("light") ? 3 : opts.includes("standard") ? 1 : 2;
  mkdirSync(dst, { recursive: true });
  let ms = 0, n = 0;
  for (const f of readdirSync(src).filter((f) => f.endsWith(".wav") && !f.endsWith(".ref.wav") && f.includes(only))) {
    const x = readWav(join(src, f));
    w.set_mode(mode, 1);
    for (const o of opts) { const [k, v] = o.split("="); if (k in KEYS) w.tune(KEYS[k], +v); }
    w.reset();
    const t = performance.now();
    const y = run(w, x);
    ms += performance.now() - t;
    n += x.length;
    writeWav(join(dst, f), y);
  }
  console.log(`${dst} : ${(n / 48000).toFixed(0)} s de son en ${(ms / 1000).toFixed(2)} s, ${((ms / 10) / (n / 48000)).toFixed(2)} % d'un cœur`);
}
