// Passe les fichiers de <dossier>/w48 dans le code de l'appli (worklets/voice.js). Aucun son joué.
// Sept « appels » par voix et par mode, aux tirages sans rapport avec la voix (sinon la mesure se trompe).
import fs from "node:fs";
const { VoiceShift, VOICE_LATENCY } = await import(new URL("../../app/ui/src/lib/call/worklets/voice.js", import.meta.url));
const dir = process.argv[2];
const voices = [...new Set(fs.readdirSync(`${dir}/w48`).map((f) => f.split("_")[0]))].sort();
function mulberry(a) {
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
fs.mkdirSync(`${dir}/out`, { recursive: true });
let audio = 0;
let spent = 0;
for (const mode of ["very_low", "low", "high", "very_high", "report"])
  for (const [n, voice] of voices.entries())
    for (let call = 0; call < 7; call++) {
      const v = new VoiceShift(mode, mulberry(9001 + 7 * n + 101 * call));
      for (let i = 0; i < 6; i++) {
        const b = fs.readFileSync(`${dir}/w48/${voice}_${i}.f32`);
        const x = new Float32Array(b.buffer, b.byteOffset, b.length / 4);
        const y = new Float32Array(x.length + VOICE_LATENCY);
        const t = process.hrtime.bigint();
        for (let p = 0; p < y.length; p += 128) {
          const block = new Float32Array(128);
          const out = new Float32Array(128);
          block.set(x.subarray(p, p + 128));
          v.process(block, out);
          y.set(out.subarray(0, Math.min(128, y.length - p)), p);
        }
        if (mode === "report") {
          spent += Number(process.hrtime.bigint() - t) / 1e9;
          audio += y.length / 48000;
        }
        fs.writeFileSync(`${dir}/out/${mode}_${voice}_${call}_${i}.f32`, Buffer.from(y.slice(VOICE_LATENCY).buffer));
      }
    }
console.log(`Reportage sous Node : ${((100 * spent) / audio).toFixed(1)} % d'un cœur`);
