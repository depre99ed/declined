// Vérifie le moteur livré (WebAssembly + poids).  node --test tests/denoise/engine.test.mjs
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { load, run } from "../../../denoise/tools/run.mjs";

const at = (p) => fileURLToPath(new URL(p, import.meta.url));
const ENGINE = "../../src/lib/call/denoise/engine/";
const open = () => load(at(ENGINE + "declined_denoise.wasm"), at(ENGINE + "strong.bin"));
const S = 48000;
const db = (x) => 10 * Math.log10(x.reduce((s, v) => s + v * v, 0) / x.length + 1e-12);
let seed = 1;
const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 2 - 1;
const noise = (s, a) => Float32Array.from({ length: s * S }, () => rnd() * a);

test("les fichiers livrés ont les empreintes annoncées", () => {
  for (const line of readFileSync(at("../../../denoise/SHA256SUMS"), "utf8").trim().split("\n")) {
    const [sum, name] = line.split(/\s+/);
    assert.equal(createHash("sha256").update(readFileSync(at(ENGINE + name))).digest("hex"), sum, name);
  }
});

test("silence : reste du silence", async () => {
  const w = await open();
  assert.ok(run(w, new Float32Array(3 * S)).every((v) => Math.abs(v) < 1e-6));
});

test("souffle : presque effacé en mode fort, seulement adouci en standard", async () => {
  const w = await open();
  const x = noise(6, 0.05);
  w.set_mode(2, 1);
  w.reset();
  const strong = db(x) - db(run(w, x).subarray(3 * S));
  w.set_mode(1, 1);
  w.reset();
  const soft = db(x) - db(run(w, x).subarray(3 * S));
  assert.ok(strong > 25, `fort : ${strong.toFixed(1)} dB`);
  assert.ok(soft > 8 && soft < strong, `standard : ${soft.toFixed(1)} dB`);
});

test("valeurs folles à l'entrée : le moteur s'en remet", async () => {
  const w = await open();
  const x = noise(4, 0.05);
  x[S] = NaN;
  x[S + 1] = Infinity;
  x[S + 2] = -1e30;
  const y = run(w, x);
  assert.ok(y.every(Number.isFinite));
  assert.ok(db(y.subarray(3 * S)) < -45);
});

test("la mémoire ne grandit pas et remise à zéro = résultat identique", async () => {
  const w = await open();
  const x = noise(3, 0.1);
  const a = run(w, x);
  const size = w.memory.buffer.byteLength;
  for (let i = 0; i < 5; i++) run(w, x);
  w.reset();
  const b = run(w, x);
  assert.equal(w.memory.buffer.byteLength, size);
  assert.deepEqual(a, b);
});

test("poids abîmés : refusés sans planter", async () => {
  const { instance } = await WebAssembly.instantiate(readFileSync(at(ENGINE + "declined_denoise.wasm")), {});
  const w = instance.exports;
  assert.equal(w.init(w.alloc(1000), 1000), 0);
});
