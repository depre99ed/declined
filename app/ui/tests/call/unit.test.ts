// Essais des parties pures du moteur d'appel. Lancer : node --test tests/call/unit.test.ts
import test from "node:test";
import assert from "node:assert/strict";
import * as F from "../../src/lib/call/frame.ts";
import { DelayEstimator, JitterBuffer, blend, conceal, retime, type JitterAction, type Packet } from "../../src/lib/call/jitter.ts";
import { FrameReorder } from "../../src/lib/call/reorder.ts";
import { VoiceGate } from "../../src/lib/call/gate.ts";
import { cameraPreset, candidates, fit, ladder, screenPreset, type VideoPreset } from "../../src/lib/call/codecs.ts";

import { Steady, diagnose, explain } from "../../src/lib/call/diagnose.ts";
import { Reframer } from "../../src/lib/audio/reframe.ts";
import { oggOpus } from "../../src/lib/audio/ogg.ts";
import { VOICE_LATENCY, VoiceShift, type VoiceMode } from "../../src/lib/call/worklets/voice.js";

const bytes = (...n: number[]) => Uint8Array.from(n);

test("trame : aller-retour, y compris avec un décalage dans le tampon", () => {
  const f = { type: 1, key: true, ts: 1_234_567_890_123, payload: bytes(9, 8, 7) };
  const b = F.buildFrame(f);
  assert.equal(b.length, 13);
  assert.deepEqual([b[0], b[1]], [1, 1]);
  const id = Uint8Array.from({ length: 32 }, (_, i) => i);
  const wire = new Uint8Array(5 + 32 + b.length);
  wire.set(id, 5);
  wire.set(b, 37);
  const r = F.parseReceived(wire.subarray(5))!;
  assert.equal(F.hexId(r.sender), "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f");
  assert.equal(r.frame.ts, f.ts);
  assert.equal(r.frame.key, true);
  assert.deepEqual([...r.frame.payload], [9, 8, 7]);
  assert.deepEqual([...F.hexToBytes(F.hexId(id))!], [...id]);
  assert.equal(F.hexToBytes("u_zephyr"), null);
});

test("trames tronquées ou absurdes : refusées sans exception", () => {
  assert.equal(F.parseFrame(bytes(1, 2, 3)), null);
  assert.equal(F.parseFrame(new Uint8Array(12).fill(255)), null);
  for (let n = 0; n < 400; n++) {
    const b = Uint8Array.from({ length: Math.floor(Math.random() * 60) }, () => Math.floor(Math.random() * 256));
    F.parseReceived(b);
    F.parseAudio(b);
    F.parseVideo(b);
    F.parseKeyRequest(b);
  }
});

test("audio : copies des trames précédentes et limite de 1000 octets", () => {
  const p = F.parseAudio(F.buildAudio({ seq: 65535, start: false, end: true, stereo: true, level: 90, data: bytes(1, 2), copies: [bytes(9), bytes(5, 6, 7)] }, 100))!;
  assert.deepEqual([p.seq, p.start, p.end, p.stereo, p.level], [65535, false, true, true, 90]);
  assert.deepEqual(p.copies.map((c) => [...c]), [[9], [5, 6, 7]]);
  assert.deepEqual([...p.data], [1, 2]);
  // Trop gros : la copie la plus ancienne saute la première.
  const big = F.buildAudio({ seq: 1, start: false, end: false, stereo: false, level: 1, data: new Uint8Array(500), copies: [new Uint8Array(400), new Uint8Array(300)] }, F.MAX_AUDIO_PAYLOAD);
  assert.ok(big.length <= F.MAX_AUDIO_PAYLOAD);
  assert.deepEqual(F.parseAudio(big)!.copies.map((c) => c.length), [300]);
  // Même taille avec ou sans copies disponibles, quelle que soit la longueur réelle des trames.
  const sizes = [[], [20], [120, 120], [3, 90]].map((l) => F.buildAudio({ seq: 1, start: !l.length, end: false, stereo: false, level: 1, data: new Uint8Array(1 + (l[0] ?? 0)).fill(1), copies: l.map((n) => new Uint8Array(n).fill(2)) }, F.audioSize(121, 2)).length);
  assert.deepEqual(new Set(sizes), new Set([F.audioSize(121, 2)]));
  // Remplissage : même taille, reconnu, rien à jouer.
  const fill = F.buildAudio({ seq: 7, start: false, end: false, stereo: false, filler: true, level: 0, data: new Uint8Array(0), copies: [] }, F.audioSize(121, 2));
  assert.equal(fill.length, F.audioSize(121, 2));
  assert.deepEqual([F.parseAudio(fill)!.filler, F.parseAudio(fill)!.data.length], [true, 0]);
  fill[2] = 0; // une vraie trame, elle, n'est jamais vide
  assert.equal(F.parseAudio(fill), null);
  assert.equal(F.levelOf(1), 127);
  assert.equal(F.levelOf(0), 0);
});

test("vidéo : configuration sur les images clés seulement", () => {
  const config = { codec: "avc1.64001F", width: 1280, height: 720, fps: 30, description: bytes(1, 2, 3, 4) };
  const k = F.parseVideo(F.buildVideo({ seq: 7, config, data: bytes(42) }))!;
  assert.deepEqual({ ...k.config, description: [...k.config!.description!] }, { ...config, description: [1, 2, 3, 4] });
  assert.deepEqual([...k.data], [42]);
  const d = F.parseVideo(F.buildVideo({ seq: 8, data: bytes(1, 2) }))!;
  assert.equal(d.config, undefined);
  assert.deepEqual([...d.data], [1, 2]);
  const evil = F.buildVideo({ seq: 1, config: { codec: "<b>x</b>", width: 10, height: 10, fps: 1 }, data: bytes(1) });
  assert.equal(F.parseVideo(evil), null);
});

test("demande d'image clé : identité visée facultative", () => {
  assert.deepEqual(F.parseKeyRequest(F.buildControl(F.CONTROL.key, 1, null)), { media: 1, target: null });
  assert.equal(F.parseKeyRequest(F.buildControl(F.CONTROL.key, 2, new Uint8Array(32).fill(3)))!.target!.length, 32);
  assert.equal(F.parseKeyRequest(bytes(0)), null);
  assert.equal(F.parseKeyRequest(F.buildControl(F.CONTROL.watch, 2, new Uint8Array(32))), null);
});

test("mesures du cœur : relues telles quelles, tailles fausses refusées", () => {
  const b = new Uint8Array(15 + 39);
  const v = new DataView(b.buffer);
  v.setUint32(0, 900_000);
  v.setUint32(4, 2_000_000);
  v.setUint32(8, 28_000);
  b.set([3, 1, 2], 12);
  b.fill(7, 15, 47);
  v.setUint16(47, 42);
  v.setUint16(49, 120);
  v.setUint16(51, 5);
  b[53] = 1;
  const r = F.parseReport(b)!;
  assert.deepEqual([r.camera, r.screen, r.voice, r.copies, r.viewers], [900_000, 2_000_000, 28_000, 3, { camera: 1, screen: 2 }]);
  assert.deepEqual({ ...r.peers[0], id: r.peers[0].id[0] }, { id: 7, rtt: 42, lossOut: 0.12, lossIn: 0.005, direct: true, stalled: false, seesCamera: false, seesScreen: false, relay: false, tor: false });
  b[53] = 9;
  assert.deepEqual([F.parseReport(b)!.peers[0].seesCamera, F.parseReport(b)!.peers[0].seesScreen], [false, true]);
  assert.equal(F.parseReport(b.subarray(0, 40)), null);
  assert.ok(F.isLocal(new Uint8Array(32)) && !F.isLocal(r.peers[0].id));
});

test("retard visé : reste entre 40 et 200 ms et suit la gigue", () => {
  const calm = new DelayEstimator();
  for (let i = 0; i < 200; i++) calm.add(1000 + Math.random() * 3);
  assert.equal(calm.target, 40);
  const rough = new DelayEstimator();
  for (let i = 0; i < 200; i++) rough.add(1000 + Math.random() * 80);
  assert.ok(rough.target > 75 && rough.target < 110, String(rough.target));
  const awful = new DelayEstimator();
  for (let i = 0; i < 200; i++) awful.add(1000 + Math.random() * 900);
  assert.equal(awful.target, 200);
});

/** Simule la lecture : file vidée en temps réel, battement toutes les 10 ms. */
function play(packets: { at: number; p: Packet }[], until: number) {
  const jb = new JitterBuffer();
  const log: { t: number; a: JitterAction }[] = [];
  let buf = 0;
  const run = (t: number, list: JitterAction[]) => {
    for (const a of list) {
      buf += a.kind === "conceal" ? 20 : a.ms;
      log.push({ t, a });
    }
  };
  const q = [...packets].sort((a, b) => a.at - b.at);
  let starved = 0;
  for (let t = 0; t < until; t++) {
    while (q.length && q[0].at <= t) run(t, jb.push(q.shift()!.p, t, buf));
    if (t % 10 === 0) run(t, jb.tick(t, buf));
    if (buf >= 1) buf -= 1;
    else starved++;
  }
  return { jb, log, starved, frames: log.filter((l) => l.a.kind === "frame").map((l) => (l.a as { packet: Packet }).packet.seq) };
}
const pk = (i: number, o: Partial<Packet> = {}): Packet => ({ seq: (65500 + i) & 0xffff, ts: 5000 + i * 20, start: i === 0, end: false, level: 100, data: bytes(1), ...o });

test("réseau parfait : tout est lu dans l'ordre, sans trou, passage de 65535 à 0 compris", () => {
  const r = play(Array.from({ length: 200 }, (_, i) => ({ at: 100 + i * 20, p: pk(i, { end: i === 199 }) })), 4400);
  assert.equal(r.frames.length, 200);
  assert.deepEqual(r.frames, Array.from({ length: 200 }, (_, i) => (65500 + i) & 0xffff));
  assert.equal(r.jb.stats.concealed, 0);
  assert.equal(r.jb.stats.lost, 0);
  assert.ok(r.jb.current >= 35 && r.jb.current <= 60, String(r.jb.current));
});

test("silences remplis (numéros sautés) : la reprise est entière, sans fausse perte", () => {
  for (const gap of [5, 100, 1500, 40_000]) {
    const at = (i: number) => (i < 50 ? i : i + gap);
    const r = play(Array.from({ length: 100 }, (_, i) => ({ at: 100 + at(i) * 20, p: pk(at(i), { start: i % 50 === 0, end: i % 50 === 49 }) })), 2500 + gap * 20);
    assert.equal(r.frames.length, 100, `silence de ${gap} trames`);
    assert.deepEqual([r.jb.stats.lost, r.jb.stats.late, r.jb.stats.concealed], [0, 0, 0]);
  }
});

test("5 % de pertes, 80 ms de gigue, désordre : ordre rétabli, pertes comblées", () => {
  let seed = 42;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
  const N = 1500;
  const sent = Array.from({ length: N }, (_, i) => ({ at: 100 + i * 20 + rnd() * 80, p: pk(i) })).filter(() => rnd() > 0.05);
  const r = play(sent, 100 + N * 20);
  const ext = r.frames.map((s) => (s - 65500 + 65536) % 65536);
  for (let i = 1; i < ext.length; i++) assert.ok(ext[i] > ext[i - 1], "ordre");
  assert.ok(r.frames.length > sent.length * 0.97, `${r.frames.length} lues sur ${sent.length}`);
  assert.ok(r.jb.stats.concealed >= (N - sent.length) * 0.8, "pertes comblées");
  assert.ok(r.starved < N * 20 * 0.03, `file vide ${r.starved} ms`);
  assert.ok(r.jb.current <= 200, String(r.jb.current));
});

test("copies : une rafale de 3 pertes ne s'entend pas avec 3 copies", () => {
  const jb = new JitterBuffer();
  let buf = 0;
  let conceals = 0;
  const seqs: number[] = [];
  const run = (l: JitterAction[]) => {
    for (const a of l) {
      buf += a.kind === "conceal" ? 20 : a.ms;
      if (a.kind === "conceal") conceals++;
      if (a.kind === "frame") seqs.push(a.packet.seq);
    }
  };
  const lost = (i: number) => i > 100 && i % 40 < 3;
  for (let t = 0; t < 12_000; t++) {
    const i = t / 20;
    if (Number.isInteger(i) && !lost(i)) {
      for (let k = Math.min(3, i); k > 0; k--) run(jb.push({ ...pk(i - k), start: false }, t, buf, true));
      run(jb.push(pk(i), t, buf));
    }
    if (t % 10 === 0) run(jb.tick(t, buf));
    buf = Math.max(0, buf - 1);
  }
  // Les toutes premières rafales apprennent au tampon à attendre les copies.
  assert.ok(conceals <= 8, `${conceals} trames comblées`);
  assert.ok(seqs.length >= 594, String(seqs.length));
});

test("retard en trop : rattrapé en moins de 2 s sans sauter de mots", () => {
  // 300 ms de blocage puis tout arrive d'un coup, réseau parfait ensuite.
  const sent = Array.from({ length: 500 }, (_, i) => ({ at: i >= 100 && i < 115 ? 100 + 115 * 20 : 100 + i * 20, p: pk(i) }));
  const r = play(sent, 10_100);
  assert.ok(r.jb.current <= 65, `retard final ${Math.round(r.jb.current)} ms`);
  assert.ok(r.log.some((l) => l.a.kind === "frame" && l.a.pace === 1));
});

test("raccourcir ou allonger une trame : même hauteur, aucun saut", () => {
  const f = 200;
  const x = Float32Array.from({ length: 960 }, (_, i) => 0.5 * Math.sin((2 * Math.PI * f * i) / 48000));
  const step = 0.5 * 2 * Math.PI * (f / 48000);
  for (const faster of [true, false]) {
    const [y] = retime([x], faster);
    assert.ok(faster ? y.length < 960 && y.length >= 480 : y.length > 960 && y.length <= 1440, String(y.length));
    for (let i = 1; i < y.length; i++) assert.ok(Math.abs(y[i] - y[i - 1]) < step * 1.6, `saut à ${i}`);
    assert.ok(Math.abs(y[0] - x[0]) < 1e-6 && Math.abs(y[y.length - 1] - x[959]) < 1e-6, "les bords se raccordent aux trames voisines");
  }
});

test("silence (l'émetteur se tait) : pas compté comme une perte", () => {
  const a = Array.from({ length: 50 }, (_, i) => ({ at: 100 + i * 20, p: pk(i, { end: i === 49 }) }));
  const b = Array.from({ length: 50 }, (_, i) => ({ at: 4100 + i * 20, p: pk(50 + i, { ts: 9000 + i * 20, start: i === 0, end: i === 49 }) }));
  const r = play([...a, ...b], 5200);
  assert.equal(r.frames.length, 100);
  assert.equal(r.jb.stats.lost, 0);
  assert.equal(r.jb.stats.concealed, 0);
  assert.ok(r.log.filter((l) => l.a.kind === "silence").length === 2);
});

test("l'émetteur redémarre avec un autre numéro : on repart sans bloquer", () => {
  const a = Array.from({ length: 20 }, (_, i) => ({ at: 100 + i * 20, p: pk(i, { seq: i }) }));
  const b = Array.from({ length: 20 }, (_, i) => ({ at: 900 + i * 20, p: pk(i, { seq: 30000 + i, ts: 100 + i * 20 }) }));
  assert.equal(play([...a, ...b], 1400).frames.length, 40);
});

test("masquage : prolonge le son sans saut puis s'éteint", () => {
  const f = 220;
  const last = Float32Array.from({ length: 960 }, (_, i) => 0.5 * Math.sin((2 * Math.PI * f * i) / 48000));
  const c = conceal(last, 0);
  const step = 0.5 * 2 * Math.PI * (f / 48000);
  assert.ok(Math.abs(c[0] - last[959]) < step * 4, "continuité");
  const c2 = conceal(last, 1);
  assert.ok(Math.abs(c2[0] - c[959]) < step * 4, "continuité entre deux trames comblées");
  const rms = (x: Float32Array) => Math.sqrt(x.reduce((s, v) => s + v * v, 0) / x.length);
  assert.ok(rms(c) > 0.25 && rms(conceal(last, 3)) < rms(c) * 0.3);
  assert.equal(rms(conceal(last, 4)), 0);
  const real = new Float32Array(960).fill(1);
  blend(new Float32Array(960), real);
  assert.ok(real[0] === 0 && real[300] === 1);
});

test("images vidéo dans le désordre : remises en ordre ; perte : image clé demandée", () => {
  const r = new FrameReorder<number>();
  const f = (seq: number, key = false) => ({ seq: seq & 0xffff, key, item: seq });
  assert.equal(r.push(f(65533), 0).needKey, true);
  assert.deepEqual(r.push(f(65534, true), 5).out.map((x) => x.item), [65534]);
  assert.deepEqual(r.push(f(65536), 10).out, []);
  assert.deepEqual(r.push(f(65537), 12).out, []);
  assert.deepEqual(r.push(f(65535), 20).out.map((x) => x.item), [65535, 65536, 65537]);
  r.push(f(65539), 40); // 65538 n'arrive jamais
  assert.equal(r.check(100), false);
  assert.equal(r.check(300), true);
  assert.deepEqual(r.push(f(65540), 310).out, []);
  assert.deepEqual(r.push(f(65541, true), 320).out.map((x) => x.item), [65541]);
  assert.deepEqual(r.push(f(65539), 330).out, []);
  // Autre caméra : la numérotation repart d'ailleurs, même plus bas.
  assert.deepEqual(r.push(f(50_000, true), 400).out.map((x) => x.item), [50_000]);
  assert.deepEqual(r.push(f(50_001), 433).out.map((x) => x.item), [50_001]);
});

test("débit qui baisse : le débit, puis la définition, puis les images par seconde", () => {
  const full = cameraPreset(1);
  const seen: VideoPreset[] = [];
  let now: VideoPreset | undefined;
  for (let b = 2_000_000; b > 60_000; b *= 0.9) seen.push((now = ladder("camera", false, full, b, now)));
  assert.deepEqual([seen[0].height, seen[0].fps, seen[0].bitrate], [720, 30, 1_800_000]);
  const drop = (k: "bitrate" | "height" | "fps") => seen.findIndex((p) => p[k] < full[k]);
  assert.ok(drop("bitrate") < drop("height") && drop("height") < drop("fps"), `${drop("bitrate")} ${drop("height")} ${drop("fps")}`);
  for (let i = 1; i < seen.length; i++) assert.ok(seen[i].height <= seen[i - 1].height && seen[i].fps <= seen[i - 1].fps);
  // Autour d'une marche, pas d'aller-retour : il faut 25 % de marge pour remonter.
  const low = ladder("camera", false, full, 790_000, full);
  assert.equal(low.height, 540);
  assert.equal(ladder("camera", false, full, 850_000, low).height, 540);
  assert.equal(ladder("camera", false, full, 1_100_000, low).height, 720);
  // Texte : la définition reste, ce sont les images par seconde qui cèdent.
  const text = ladder("screen", true, screenPreset("text", 1), 600_000);
  assert.deepEqual([text.height, text.fps], [1440, 8]);
  const game = ladder("screen", false, screenPreset("1080p60", 1), 1_500_000);
  assert.ok(game.height < 1080 && game.fps === 60, JSON.stringify(game));
});

test("détection de voix : s'ouvre sur la voix, ignore le bruit de fond, laisse 300 ms de fin", () => {
  const g = new VoiceGate();
  for (let i = 0; i < 200; i++) assert.equal(g.step(0.0008 + Math.random() * 0.0004).send, false);
  assert.deepEqual(g.step(0.05), { send: true, start: true, end: false });
  let n = 0;
  while (g.step(0.0008).send) n++;
  assert.ok(n >= 14 && n <= 17, String(n));
});

test("codecs et débits", () => {
  assert.deepEqual(fit(1920, 1200, 1280, 720), { width: 1152, height: 720 });
  assert.deepEqual(fit(641, 361, 1280, 720), { width: 642, height: 362 });
  assert.deepEqual(fit(1080, 2400, 1280, 720), { width: 576, height: 1280 });
  assert.equal(candidates("camera", 1280, 720, 30, false)[0].codec, "avc1.64001F");
  assert.equal(candidates("screen", 1920, 1080, 60, false)[0].codec, "avc1.64002A");
  assert.ok(candidates("screen", 1920, 1080, 15, true)[0].codec.startsWith("vp09"));
  let prev = Infinity;
  for (const n of [1, 2, 3, 5, 8, 19]) {
    const b = cameraPreset(n).bitrate;
    assert.ok(b <= prev);
    prev = b;
  }
  assert.ok(screenPreset("1080p60", 5).bitrate * 5 <= 14_000_000);
});

/** Voyelle de synthèse : impulsions à `f0`, une résonance vers `formant`. */
function vowel(f0: number, formant: number, n: number) {
  const x = new Float32Array(n);
  const r = Math.exp((-Math.PI * 90) / 48000);
  const [a, b] = [2 * r * Math.cos((2 * Math.PI * formant) / 48000), -r * r];
  for (let i = 2, p = 0; i < n; i++) {
    p += f0 / 48000;
    const kick = p >= 1 ? ((p -= 1), 0.05) : 0;
    x[i] = kick + a * x[i - 1] + b * x[i - 2];
  }
  return x;
}
function shift(x: Float32Array, mode: VoiceMode) {
  const v = new VoiceShift(mode, () => 0.5); // sans la part de hasard
  const y = new Float32Array(x.length);
  for (let i = 0; i + 128 <= x.length; i += 128) v.process(x.subarray(i, i + 128), y.subarray(i, i + 128));
  return y.subarray(24000);
}
function pitchOf(x: Float32Array) {
  const c = (l: number) => {
    let s = 0;
    for (let i = 0; i < 9600; i++) s += x[i] * x[i + l];
    return s;
  };
  const r = Array.from({ length: 700 }, (_, l) => (l < 130 ? -Infinity : c(l)));
  const top = Math.max(...r);
  return 48000 / r.findIndex((v, l) => v > 0.93 * top && v >= r[l - 1] && v >= (r[l + 1] ?? -Infinity));
}
/** Sommet de l'enveloppe, lu sur les harmoniques de `f0` et affiné entre voisins. */
function formantOf(x: Float32Array, f0: number) {
  const level = (h: number) => {
    let [re, im] = [0, 0];
    for (let i = 0; i < 19200; i++) {
      const a = (2 * Math.PI * h * f0 * i) / 48000;
      const w = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / 19200);
      re += x[i] * w * Math.cos(a);
      im += x[i] * w * Math.sin(a);
    }
    return Math.log(Math.hypot(re, im));
  };
  const l = Array.from({ length: Math.floor(1500 / f0) }, (_, h) => (h * f0 < 450 ? -99 : level(h)));
  const h = l.indexOf(Math.max(...l));
  const [a, b, c] = [l[h - 1], l[h], l[h + 1]];
  return (h + (0.5 * (a - c)) / (a - 2 * b + c)) * f0;
}

test("voix modifiée : deux crans nets de chaque côté", () => {
  assert.ok(VOICE_LATENCY / 48 <= 40);
  const x = vowel(120, 850, 48000);
  const near = (v: number, want: number, tol: number, what: string) => assert.ok(Math.abs(v / want - 1) < tol, `${what} : ${v} au lieu de ${want}`);
  for (const [mode, p, f] of [["very_low", 0.63, 0.78], ["low", 0.8, 0.9], ["high", 1.28, 1.12], ["very_high", 1.68, 1.28]] as const) {
    near(pitchOf(shift(x, mode)), 120 * p, 0.04, `hauteur ${mode}`);
    near(formantOf(shift(x, mode), 120 * p), 850 * f, 0.07, `timbre ${mode}`);
  }
});

const rms = (z: Float32Array) => Math.sqrt(z.reduce((s, v) => s + v * v, 0) / z.length);
/** Écart type relatif entre deux sons : 0 s'ils sont identiques. */
const gap = (a: Float32Array, b: Float32Array) => rms(a.map((v, i) => v - b[i])) / rms(a);

test("reportage : la hauteur émise ne suit pas la tienne", () => {
  const [a, b] = [100, 230].map((f) => shift(vowel(f, 850, 96000), "report"));
  for (const y of [a, b]) assert.ok(Math.abs(pitchOf(y.subarray(24000)) / 125 - 1) < 0.06, `${pitchOf(y.subarray(24000))} Hz`);
});

test("voix modifiée : « neutre » d'avant et valeur inconnue donnent « Reportage »", () => {
  const x = vowel(130, 850, 48000);
  for (const mode of ["neutral", "n'importe quoi"]) assert.equal(gap(shift(x, mode as VoiceMode), shift(x, "report")), 0, mode);
});

test("voix modifiée : un changement de mode ne laisse rien passer de la voix claire", () => {
  const x = vowel(130, 850, 144000);
  const modes = ["very_low", "low", "report", "high", "very_high", "report", "low"] as const;
  const v = new VoiceShift("high", () => 0.5);
  const out = new Float32Array(128);
  for (let i = 0, m = 0; i + 128 <= x.length; i += 128) {
    if (i % 19200 === 0) {
      v.setMode(modes[m++ % modes.length]);
      // Le bloc qui suit un changement est muet (mémoire vide).
      v.process(x.subarray(i, i + 128), out);
      assert.ok(out.every((s) => s === 0));
    } else v.process(x.subarray(i, i + 128), out);
    // Aucun bloc ne ressemble à la voix d'origine, retard compris.
    if (i > VOICE_LATENCY && rms(out) > 0.01) assert.ok(gap(x.subarray(i - VOICE_LATENCY, i - VOICE_LATENCY + 128), out) > 0.25, `bloc ${i}`);
  }
});

test("voix modifiée : silence, bruit et sons extrêmes sans valeur folle", () => {
  for (const mode of ["very_low", "low", "high", "very_high", "report"] as const) {
    assert.ok(shift(new Float32Array(48000), mode).every((v) => v === 0));
    const noise = Float32Array.from({ length: 48000 }, () => Math.random() * 0.4 - 0.2);
    const y = shift(noise, mode);
    assert.ok(rms(y) > 0.4 * rms(noise) && rms(y) < 1.3 * rms(noise), `${mode} ${rms(y)} ${rms(noise)}`);
    assert.ok(shift(vowel(40, 300, 48000), mode).every((v) => Number.isFinite(v) && Math.abs(v) < 4));
    const broken = vowel(120, 850, 48000);
    broken[30000] = NaN;
    assert.ok(shift(broken, mode).every((v) => Number.isFinite(v)));
  }
});

test("message vocal : fichier Ogg bien formé, même avec de gros paquets", () => {
  const packets = Array.from({ length: 130 }, (_, i) => new Uint8Array(i % 7 ? 80 : 510).fill(i));
  const b = oggOpus(packets, 1, 129 * 960, 312);
  const v = new DataView(b.buffer);
  const found: Uint8Array[] = [];
  let [at, n, granule] = [0, 0, 0];
  while (at < b.length) {
    assert.equal(String.fromCharCode(...b.subarray(at, at + 4)), "OggS");
    assert.equal(v.getUint32(at + 18, true), n++);
    granule = Number(v.getBigUint64(at + 6, true));
    let [data, len] = [at + 27 + b[at + 26], 0];
    for (const l of b.subarray(at + 27, at + 27 + b[at + 26])) {
      len += l;
      if (l === 255) continue;
      found.push(b.subarray(data, data + len));
      data += len;
      len = 0;
    }
    at = data;
  }
  assert.equal(at, b.length);
  assert.equal(granule, 129 * 960 + 312);
  assert.equal(found.length, 132);
  packets.forEach((p, i) => assert.deepEqual([...found[i + 2]], [...p]));
});

test("micro lu sans circuit : trames de 20 ms justes, quels que soient les morceaux et la fréquence", () => {
  for (const [rate, chunk] of [[48_000, 480], [48_000, 441], [44_100, 441], [16_000, 160]] as const) {
    const out: number[] = [];
    const levels: number[] = [];
    const cut = new Reframer(960, 48_000, 0.5, (pcm, rms) => (assert.equal(pcm.length, 960), out.push(...pcm), levels.push(rms)));
    for (let i = 0; i < rate; i += chunk) cut.push(Float32Array.from({ length: Math.min(chunk, rate - i) }, (_, k) => Math.sin((2 * Math.PI * 440 * (i + k)) / rate)), rate);
    assert.ok(out.length >= 47_000 && out.length <= 48_000, `${rate} Hz : ${out.length}`);
    const wrong = out.slice(100).reduce((m, v, i) => Math.max(m, Math.abs(v - 0.5 * Math.sin((2 * Math.PI * 440 * (i + 100)) / 48_000))), 0);
    assert.ok(wrong < 0.012, `${rate} Hz : écart ${wrong}`);
    assert.ok(Math.abs(levels[5] - 0.5 / Math.SQRT2) < 0.02);
  }
});

test("pourquoi ça coupe : la bonne personne est désignée, et jamais sans preuve", () => {
  const ok = { userId: "a", rtt: 40, lossOut: 0, lossIn: 0, direct: true, stalled: false, relay: false, tor: false };
  const p = (userId: string, o = {}) => ({ ...ok, userId, ...o });
  assert.equal(diagnose([p("a"), p("b")]), null);
  assert.equal(diagnose([]), null);
  assert.equal(diagnose([p("a", { tor: true, rtt: 900 }), p("b", { direct: false, stalled: true })]), null, "déjà dit ailleurs");
  const me = diagnose([p("a", { lossOut: 0.2 }), p("b", { lossOut: 0.15 })])!;
  assert.deepEqual([me.who, me.what, me.way], ["me", "choppy", "out"]);
  assert.match(explain(me, "Ana et Bob", true).text, /Ta connexion sature : ta voix arrive hachée chez tout le monde\. Coupe ta caméra/);
  const them = diagnose([p("a"), p("b", { lossIn: 0.2 }), p("c")])!;
  assert.deepEqual([them.who, them.ids, them.way], ["them", ["b"], "in"]);
  assert.match(explain(them, "Bob", false).text, /La connexion de Bob est instable : sa voix t'arrive hachée\. Ça ne vient pas de chez toi/);
  const pair = diagnose([p("a", { rtt: 500 })])!;
  assert.deepEqual([pair.who, pair.what], ["pair", "late"]);
  assert.doesNotMatch(explain(pair, "Ana", false).text, /chez toi|Ta connexion/, "à deux, on n'accuse personne");
  assert.equal(diagnose([p("a", { stalled: true }), p("b", { stalled: true })])!.what, "gone");
});

test("pourquoi ça coupe : ni pour un accroc, ni en clignotant", () => {
  const s = new Steady();
  const t = { who: "pair", ids: ["a"], what: "choppy", way: "both" } as const;
  const at = (now: number, on: boolean) => !!s.see(on ? { ...t, ids: ["a"] } : null, now);
  assert.deepEqual([1, 2, 3].map((n) => at(n, true)), [false, false, false]);
  assert.equal(at(4, false), false);
  assert.deepEqual([5, 6, 7, 8, 9].map((n) => at(n, true)), [false, false, false, false, true]);
  assert.deepEqual([10, 12, 15].map((n) => at(n, false)), [true, true, true]);
  assert.equal(at(16, false), false);
});
