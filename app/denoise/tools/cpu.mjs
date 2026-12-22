// Temps de calcul par trame de 10 ms, seul sur un cœur.  node cpu.mjs <module.wasm> <poids.bin> <son.wav>
import { load, readWav } from "./run.mjs";
const [wasm, weights, file] = process.argv.slice(2);
const x = readWav(file), HOP = 480;
for (const [name, mode] of [["forte", 2], ["standard", 1], ["secours", 3]]) {
  const w = await load(wasm, weights);
  w.set_mode(mode, 1);
  w.reset();
  const input = new Float32Array(w.memory.buffer, w.input(), HOP), t = [];
  for (let i = 0; i < 9000; i++) {
    const a = (i % Math.floor(x.length / HOP)) * HOP;
    input.set(x.subarray(a, a + HOP));
    const s = performance.now();
    w.process();
    if (i >= 3000) t.push(performance.now() - s); // le début sert à la compilation rapide
  }
  t.sort((a, b) => a - b);
  const mean = t.reduce((a, b) => a + b) / t.length;
  console.log(`${name.padEnd(9)} moyenne ${mean.toFixed(3)} ms = ${(mean * 10).toFixed(2)} % d'un cœur, médiane ${t[t.length >> 1].toFixed(3)}, 99 % sous ${t[Math.floor(t.length * 0.99)].toFixed(3)}, max ${t.at(-1).toFixed(2)} ms ; mémoire ${(w.memory.buffer.byteLength / 1048576).toFixed(1)} Mo`);
}
