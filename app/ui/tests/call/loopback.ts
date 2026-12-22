// Page d'essai : deux moteurs complets (A émet micro + caméra, B reçoit) reliés par un réseau simulé.
// Pilotée par tests/call/loopback.py (faux micro et fausse caméra de Chromium).
import { OpusSender } from "../../src/lib/call/audio";
import { MediaEngine, type EngineOptions, type Link } from "../../src/lib/call/engine";
import captureUrl from "../../src/lib/call/worklets/capture.js?url&no-inline";
import { CONTROL, HEADER_LEN, MEDIA, buildFrame } from "../../src/lib/call/frame";
import type { NoiseMode } from "../../src/lib/call/denoise";
import type { ScreenQuality } from "../../src/lib/call/codecs";

interface Net {
  loss: number; // audio perdu (0..1)
  base: number; // ms
  jitter: number; // ms, tirage uniforme : provoque aussi le désordre
  videoLoss: number; // images jetées par le cœur
  /** Débit d'image accordé (bit/s) : [caméra, écran], ce que ferait le cœur sur une liaison étroite. */
  grant?: [number, number];
  copies?: number;
  /** Plus rien ne passe (coupure). */
  cut?: boolean;
}

const idOf = (name: string) => {
  const b = new Uint8Array(32);
  b.set(new TextEncoder().encode(name));
  return b;
};
const nameOf = (b: Uint8Array) => new TextDecoder().decode(b.subarray(0, b.indexOf(0)));

class Hub {
  nodes = new Map<string, (f: Uint8Array) => void>();
  count = { audio: 0, audioLost: 0, video: 0, videoLost: 0, control: 0, maxAudio: 0, audioBytes: 0, videoBytes: 0 };
  net: Net;
  constructor(net: Net) {
    this.net = net;
  }
  /** Rôle du cœur : qui regarde quoi, débits accordés, mesures (voir engine/voice/media.rs). */
  private watching = new Map<string, number>();
  private core(from: string, f: Uint8Array): boolean {
    const v = new DataView(f.buffer, f.byteOffset);
    if (f[0] === MEDIA.local) {
      const others = [...this.nodes.keys()].filter((n) => n !== from);
      const wants = (kind: number) => others.filter((n) => (this.watching.get(`${n}>${from}`) ?? 3) & kind).length;
      const p = new Uint8Array(15 + 39 * others.length);
      const o = new DataView(p.buffer);
      const g = this.net.grant ?? [1e9, 1e9];
      o.setUint32(0, Math.min(g[0], v.getUint32(HEADER_LEN)));
      o.setUint32(4, Math.min(g[1], v.getUint32(HEADER_LEN + 4)));
      o.setUint32(8, 40_000);
      p.set([this.net.copies ?? 1, wants(1), wants(2)], 12);
      others.forEach((n, i) => {
        p.set(idOf(n), 15 + 39 * i);
        o.setUint16(47 + 39 * i, this.net.base * 2);
        const w = this.net.cut ? 0 : (this.watching.get(`${n}>${from}`) ?? 0);
        p[53 + 39 * i] = (this.net.cut ? 3 : 1) | (w & 3) << 2;
      });
      const b = buildFrame({ type: MEDIA.local, key: false, ts: 0, payload: p });
      const out = new Uint8Array(32 + b.length);
      out.set(b, 32);
      queueMicrotask(() => this.nodes.get(from)?.(out));
      return true;
    }
    const order = f[0] === MEDIA.control ? f[HEADER_LEN] & 0xf0 : 0;
    if (order !== CONTROL.watch && order !== CONTROL.unwatch) return false;
    const k = `${from}>${nameOf(f.subarray(HEADER_LEN + 1))}`;
    const bit = f[HEADER_LEN] & 15;
    const old = this.watching.get(k) ?? 0;
    this.watching.set(k, order === CONTROL.watch ? old | bit : old & ~bit);
    return true;
  }
  private sent = new Map<string, number>();
  send(from: string, f: Uint8Array) {
    if (this.core(from, f) || this.net.cut) return;
    const out = new Uint8Array(32 + f.length);
    out.set(idOf(from));
    out.set(f, 32);
    for (const [name, h] of this.nodes) {
      if (name === from) continue;
      const audio = f[0] === MEDIA.mic || f[0] === MEDIA.screenAudio;
      if (audio) {
        this.count.audio++;
        this.count.audioBytes += f.length;
        this.count.maxAudio = Math.max(this.count.maxAudio, f.length);
        if (Math.random() < this.net.loss) {
          this.count.audioLost++;
          continue;
        }
        if (f[HEADER_LEN + 2] & 16) continue; // remplissage : le cœur de l'autre le jette
      } else if (f[0] === MEDIA.control) this.count.control++;
      else {
        // Un partage que personne ne regarde : une image clé par minute, pas plus.
        if (!((this.watching.get(`${name}>${from}`) ?? 3) & f[0])) {
          const k = `${name}${f[0]}`;
          if (!(f[1] & 1) || performance.now() - (this.sent.get(k) ?? -1e9) < 60_000) continue;
          this.sent.set(k, performance.now());
        }
        this.count.video++;
        this.count.videoBytes += f.length;
        if (Math.random() < this.net.videoLoss) {
          this.count.videoLost++;
          continue;
        }
      }
      setTimeout(() => h(out), this.net.base + Math.random() * this.net.jitter);
    }
  }
}

const log: string[] = [];
const speaking: Record<string, number> = {};
const links: Record<string, Link> = {};
const viewers: Record<string, string[]> = {};

const options = (me: string): Omit<EngineOptions, "send" | "subscribe"> => ({
    me,
    decodeId: nameOf,
    encodeId: idOf,
    onSpeaking: (id, on) => {
      if (on) speaking[`${me} voit ${id}`] = (speaking[`${me} voit ${id}`] ?? 0) + 1;
    },
    onLocalVideo: () => {},
    onScreenThumb: (id, url) => url && log.push(`vignette de ${id}`),
    onError: (e) => log.push(`${me} : ${e.message}`),
    onEnded: (s) => log.push(`${me} : fin ${s}`),
    onLink: (l) => (links[me] = l),
    onViewers: (ids) => (viewers[me] = ids),
    onDenoiseFailed: () => log.push(`${me} : débruiteur arrêté`),
    onVoiceFailed: () => log.push(`${me} : voix modifiée arrêtée`),
    onWake: () => log.push(`${me} : réveil`),
});

function engine(hub: Hub, me: string, over: Partial<EngineOptions> = {}): MediaEngine {
  return new MediaEngine({
    ...options(me),
    send: (f) => hub.send(me, f),
    subscribe: (cb) => {
      hub.nodes.set(me, cb);
      return () => hub.nodes.delete(me);
    },
    ...over,
  });
}

const mic = { deviceId: null, echoCancellation: false, noiseSuppression: "off" as NoiseMode, voiceChange: "off" as const, autoGainControl: false, volume: 1 };
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function run(net: Net, seconds: number) {
  const hub = new Hub(net);
  const a = engine(hub, "alice");
  const b = engine(hub, "bob");
  await Promise.all([a.start({ mic, outputId: null, outputVolume: 0 }), b.start({ mic, outputId: null, outputVolume: 0 })]);
  b.audio.setLive(false); // B écoute seulement
  const peer = (userId: string, video: boolean) => ({ userId, serverMute: false, video, streaming: false });
  a.setPeers([peer("alice", true), peer("bob", false)]);
  b.setPeers([peer("alice", true), peer("bob", false)]);
  const cam = await a.startCamera(null);

  // Mesure du son qui SORT de la file de lecture de B, par fenêtres de 20 ms.
  const ctx = b.audio.ctx!;
  await ctx.audioWorklet.addModule(captureUrl).catch(() => {});
  const tap = new AudioWorkletNode(ctx, "declined-capture", { numberOfOutputs: 0, processorOptions: { channels: 1 } });
  b.audio.output!.connect(tap);
  const rms: number[] = [];
  let clicks = 0;
  let last = 0;
  tap.port.onmessage = (e) => {
    rms.push(e.data.rms);
    for (const x of e.data.pcm[0] as Float32Array) {
      if (Math.abs(x - last) > 0.25) clicks++;
      last = x;
    }
  };

  const v = document.getElementById("v") as HTMLVideoElement;
  v.srcObject = b.watch("alice", "camera");
  const t0 = performance.now();
  let firstImage = 0;
  let shown = 0;
  const onFrame = () => {
    shown++;
    firstImage ||= performance.now() - t0;
    v.requestVideoFrameCallback(onFrame);
  };
  v.requestVideoFrameCallback(onFrame);
  await wait(2500);
  const from = rms.length;
  const shown0 = shown;
  await wait(seconds * 1000);
  const heard = rms.slice(from);

  // L'image affichée n'est pas unie : la mire de Chromium est bien décodée.
  const cv = document.createElement("canvas");
  cv.width = 64;
  cv.height = 36;
  const g = cv.getContext("2d")!;
  g.drawImage(v, 0, 0, 64, 36);
  const colors = new Set<number>();
  const px = g.getImageData(0, 0, 64, 36).data;
  for (let i = 0; i < px.length; i += 4) colors.add((px[i] >> 4) * 256 + (px[i + 1] >> 4) * 16 + (px[i + 2] >> 4));

  const sb = b.stats();
  const audio = Object.values(sb.audio.receivers)[0];
  const offset = b.audio.playoutOffset("alice", "mic");
  const result = {
    cam,
    net,
    hub: hub.count,
    windows: heard.length,
    audible: heard.filter((x) => x > 0.01).length / Math.max(1, heard.length),
    meanRms: heard.reduce((s, x) => s + x, 0) / Math.max(1, heard.length),
    clicks,
    audio,
    // Horloge commune aux deux moteurs : l'horodatage donne le vrai retard capture → lecture.
    audioLatencyMs: offset === null ? null : Math.round(offset),
    outputLatencyMs: sb.audio.outputLatencyMs,
    video: sb.video["camera:alice"],
    sending: a.stats().sending.camera,
    shownFps: (shown - shown0) / seconds,
    firstImageMs: Math.round(firstImage),
    colors: colors.size,
    speaking: { ...speaking },
    log: [...log],
    teardown: {} as Record<string, unknown>,
  };
  await Promise.all([a.stop(), b.stop()]);
  await wait(300);
  const still = hub.count.video + hub.count.audio;
  await wait(500);
  result.teardown = { ctxA: a.audio.ctx, ctxB: b.audio.ctx, framesAfterStop: hub.count.video + hub.count.audio - still, track: (v.srcObject as MediaStream).getVideoTracks()[0].readyState };
  return result;
}

/** Partage d'écran : image immobile (image clé quand même) et son stéréo, regardé en cours de route. */
async function screen(quality: ScreenQuality) {
  const hub = new Hub({ loss: 0.05, base: 20, jitter: 60, videoLoss: 0 });
  const a = engine(hub, "alice");
  const b = engine(hub, "bob");
  await Promise.all([a.start({ mic, outputId: null, outputVolume: 0 }), b.start({ mic, outputId: null, outputVolume: 0 })]);
  a.audio.setLive(false);
  b.audio.setLive(false);
  const peers = ["alice", "bob"].map((userId) => ({ userId, serverMute: false, video: false, streaming: userId === "alice" }));
  a.setPeers(peers);
  b.setPeers(peers);
  const started = await a.startScreen(quality, true);
  await wait(2500);
  const thumb = log.includes("vignette de alice");
  const seenBefore = viewers.alice ?? [];
  const before = Object.keys(b.stats().video).length + Object.keys(b.stats().audio.receivers).length;
  const v = document.getElementById("v") as HTMLVideoElement;
  const t0 = performance.now();
  let first = 0;
  v.requestVideoFrameCallback(() => (first = performance.now() - t0));
  v.srcObject = b.watch("alice", "screen");
  await wait(4000);
  const s = b.stats();
  // L'œil : personne avant « Regarder », puis Bob, plus personne pendant une coupure, Bob, puis il ferme.
  const eye = [seenBefore, viewers.alice ?? []];
  hub.net.cut = true;
  await wait(700);
  eye.push(viewers.alice);
  hub.net.cut = false;
  await wait(700);
  eye.push(viewers.alice);
  b.unwatch("alice", "screen");
  await wait(1000);
  eye.push(viewers.alice);
  const out = { eye, started, thumb, before, firstImageMs: Math.round(first), size: `${v.videoWidth}x${v.videoHeight}`, sending: { ...a.stats().sending.screen }, video: s.video["screen:alice"], audio: Object.values(s.audio.receivers)[0] ?? null, log: [...log] };
  await Promise.all([a.stop(), b.stop()]);
  return out;
}

/** n personnes parlent en même temps : la voix d'Alice est reçue par Bob sous n identités. */
async function crowd(n: number, seconds: number) {
  const hub = new Hub({ loss: 0.05, base: 20, jitter: 60, videoLoss: 0 });
  const a = engine(hub, "alice");
  let deliver: (f: Uint8Array) => void = () => {};
  const b = engine(hub, "bob", { subscribe: (cb) => ((deliver = cb), () => {}) });
  hub.nodes.set("bob", (f) => {
    for (let i = 0; i < n; i++) {
      const c = f.slice();
      c.set(idOf(`p${i}`));
      deliver(c);
    }
  });
  await Promise.all([a.start({ mic, outputId: null, outputVolume: 0 }), b.start({ mic, outputId: null, outputVolume: 0 })]);
  b.audio.setLive(false);
  const peer = (userId: string) => ({ userId, serverMute: false, video: false, streaming: false });
  a.setPeers([peer("bob")]);
  b.setPeers(Array.from({ length: n }, (_, i) => peer(`p${i}`)));
  await wait(seconds * 1000);
  const rx = Object.values(b.stats().audio.receivers);
  await Promise.all([a.stop(), b.stop()]);
  return { sources: rx.length, received: Math.min(...rx.map((r) => r.received)), maxDelay: Math.max(...rx.map((r) => r.delay)), maxConcealed: Math.max(...rx.map((r) => r.concealed)) };
}

/** Écoute la sortie de B : niveau par 20 ms, plus grand saut entre deux échantillons. */
async function listen(b: MediaEngine) {
  const ctx = b.audio.ctx!;
  const tap = new AudioWorkletNode(ctx, "declined-capture", { numberOfOutputs: 0, processorOptions: { channels: 1 } });
  b.audio.output!.connect(tap);
  const h = { rms: [] as number[], clicks: 0 };
  let last = 0;
  tap.port.onmessage = (e) => {
    h.rms.push(e.data.rms);
    for (const x of e.data.pcm[0] as Float32Array) {
      if (Math.abs(x - last) > 0.25) h.clicks++;
      last = x;
    }
  };
  return h;
}
/** Plus long silence (ms) dans une suite de fenêtres de 20 ms. */
function longestGap(rms: number[]) {
  let n = 0;
  let max = 0;
  for (const x of rms) max = Math.max(max, (n = x > 0.01 ? 0 : n + 1));
  return max * 20;
}

/** Tout ce qui peut changer pendant un appel, sans le quitter : micro, bruit, sortie, caméra, débit, coupure. */
async function changes(noise = false) {
  const net: Net = { loss: 0, base: 20, jitter: 5, videoLoss: 0 };
  const hub = new Hub(net);
  const a = engine(hub, "alice");
  const b = engine(hub, "bob");
  await Promise.all([a.start({ mic, outputId: null, outputVolume: 0 }), b.start({ mic, outputId: null, outputVolume: 0 })]);
  b.audio.setLive(false);
  const peers = [
    { userId: "alice", serverMute: false, video: true, streaming: false },
    { userId: "bob", serverMute: false, video: false, streaming: false },
  ];
  a.setPeers(peers);
  b.setPeers(peers);
  await a.startCamera(null);
  const h = await listen(b);
  const v = document.getElementById("v") as HTMLVideoElement;
  v.srcObject = b.watch("alice", "camera");
  let shown: number[] = [];
  const onFrame = () => (shown.push(performance.now()), v.requestVideoFrameCallback(onFrame));
  v.requestVideoFrameCallback(onFrame);
  await wait(2500);
  const out: Record<string, unknown> = {};
  const during = async (name: string, act: () => unknown, ms = 1500) => {
    const from = h.rms.length;
    shown = [];
    const t = performance.now();
    await act();
    await wait(ms);
    const times = [t, ...shown, performance.now()];
    out[name] = { silence: longestGap(h.rms.slice(from)), gel: Math.round(Math.max(...times.slice(1).map((x, i) => x - times[i]))), fps: Math.round((shown.length / (performance.now() - t)) * 1000) };
  };
  await during("rien", () => {});
  await during("micro rouvert", () => a.openMic(mic));
  // La suppression de bruit s'essaie sur de la parole : elle efface, à raison, la tonalité des autres essais.
  if (noise) {
    for (const m of ["standard", "strong", "off", "strong"] as const) await during(`bruit ${m}`, () => a.audio.setNoise(m), 4000);
    for (const m of ["low", "neutral", "high", "off"] as const) await during(`voix ${m}`, () => a.audio.setVoice(m), 4000);
    await during("micro rouvert, bruit strong", () => a.openMic({ ...mic, noiseSuppression: "strong" }), 4000);
    await Promise.all([a.stop(), b.stop()]);
    return { ...out, log };
  }
  const speakers = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === "audiooutput" && d.deviceId !== "default");
  if (speakers.length) await during("autre sortie", () => b.audio.setSink(speakers[0].deviceId));
  await during("autre caméra", () => a.startCamera(null), 2500);
  const rate = () => ({ ...a.stats().sending.camera! });
  const keys = rate().keys;
  net.grant = [1_000_000, 0];
  await during("débit 1 Mbit/s", () => {}, 2000);
  out.at1000 = { ...rate(), newKeys: rate().keys - keys };
  net.grant = [200_000, 0];
  await during("débit 200 kbit/s", () => {}, 3000);
  out.at200 = rate();
  net.grant = [0, 0];
  await wait(600);
  const stop = rate().encoded;
  await during("image coupée, voix gardée", () => {}, 1000);
  out.encodedWithoutRoom = rate().encoded - stop;
  net.grant = undefined;
  await during("débit revenu", () => {}, 9000);
  out.atEnd = rate();
  net.cut = true;
  await wait(3000);
  out.stalledSeen = links.bob?.stalled === true;
  net.cut = false;
  a.audio.setLive(true);
  const from = h.rms.length;
  const t = performance.now();
  shown = [];
  await wait(1500);
  out.back = { voice: h.rms.slice(from).findIndex((x) => x > 0.01) * 20, image: Math.round((shown[0] ?? 1e9) - t) };
  b.unwatch("alice", "camera");
  await wait(900);
  const n = rate().encoded;
  await wait(1000);
  out.encodedUnwatched = rate().encoded - n;
  out.clicks = h.clicks;
  out.log = [...log];
  out.link = links.alice;
  await Promise.all([a.stop(), b.stop()]);
  return out;
}

/** Le PC sature pendant une longue phrase : le compteur audio d'Alice prend 300 ms de retard. L'heure de sa voix se recale-t-elle ? */
async function slip() {
  const hub = new Hub({ loss: 0, base: 5, jitter: 0, videoLoss: 0 });
  const late: number[] = [];
  const a = engine(hub, "alice", {
    send: (f) => {
      if (f[0] === MEDIA.mic) late.push(performance.now() - Number(new DataView(f.buffer, f.byteOffset).getBigUint64(2)) / 1000);
      hub.send("alice", f);
    },
  });
  const b = engine(hub, "bob");
  await Promise.all([a.start({ mic, outputId: null, outputVolume: 0 }), b.start({ mic, outputId: null, outputVolume: 0 })]);
  b.audio.setLive(false);
  const peers = ["alice", "bob"].map((userId) => ({ userId, serverMute: false, video: false, streaming: false }));
  a.setPeers(peers);
  b.setPeers(peers);
  const median = async (ms: number) => {
    late.length = 0;
    await wait(ms);
    return Math.round(late.sort((x, y) => x - y)[late.length >> 1]);
  };
  await wait(3000);
  const before = await median(1000);
  const { port } = (a.audio as unknown as { mic: { node: AudioWorkletNode } }).mic.node;
  const { onmessage } = port;
  port.onmessage = (e) => {
    e.data.frame -= 14_400;
    onmessage!.call(port, e);
  };
  const during = await median(800);
  await wait(7000);
  const h = await listen(b);
  const after = await median(1500);
  await Promise.all([a.stop(), b.stop()]);
  return { before, during, after, silence: longestGap(h.rms) };
}

/** Le micro et l'image restent-ils calés ? L'image affichée est comparée à la voix lue au même instant. */
async function sync(net: Net) {
  const hub = new Hub(net);
  const a = engine(hub, "alice");
  const b = engine(hub, "bob");
  await Promise.all([a.start({ mic, outputId: null, outputVolume: 0 }), b.start({ mic, outputId: null, outputVolume: 0 })]);
  b.audio.setLive(false);
  const peers = ["alice", "bob"].map((userId) => ({ userId, serverMute: false, video: userId === "alice", streaming: false }));
  a.setPeers(peers);
  b.setPeers(peers);
  await a.startCamera(null);
  const v = document.getElementById("v") as HTMLVideoElement;
  v.srcObject = b.watch("alice", "camera");
  await wait(4000);
  const d: number[] = [];
  for (let i = 0; i < 40; i++) {
    const voice = b.audio.playoutOffset("alice", "mic");
    const image = b.stats().video["camera:alice"]?.delayMs;
    if (voice !== null && image) d.push(image - voice);
    await wait(100);
  }
  await Promise.all([a.stop(), b.stop()]);
  d.sort((x, y) => x - y);
  return { median: Math.round(d[d.length >> 1]), min: Math.round(d[0]), max: Math.round(d[d.length - 1]) };
}

/** Vu de l'extérieur : paquets par seconde et tailles pendant qu'on parle, micro coupé, touche relâchée, sans micro. */
async function outside() {
  const seen: number[] = [];
  const a = new MediaEngine({ ...options("alice"), send: (f) => f[0] === MEDIA.mic && seen.push(f.length), subscribe: () => () => {} });
  await a.start({ mic, outputId: null, outputVolume: 0 });
  a.setPeers([{ userId: "bob", serverMute: false, video: false, streaming: false }]);
  await wait(1000);
  const out: Record<string, { parSeconde: number; tailles: number[] }> = {};
  const during = async (name: string, act: () => unknown) => {
    act();
    await wait(200);
    seen.length = 0;
    await wait(4000);
    out[name] = { parSeconde: seen.length / 4, tailles: [...new Set(seen)] };
  };
  await during("je parle, avec des silences", () => {});
  await during("micro coupé", () => a.audio.setLive(false));
  await during("appuyer pour parler, touche relâchée", () => (a.audio.setLive(true), a.audio.setPushToTalk(true)));
  await during("sans micro", () => a.audio.closeMic());
  await during("option éteinte, sans micro", () => a.audio.setConstant(false));
  await a.stop();
  return { ...out, log };
}

/** Taille des paquets selon le contenu, le débit et le nombre de copies : le contenu ne doit rien changer. */
async function sizes(speech: number[]) {
  const n = 960;
  const make: Record<string, (i: number) => number> = {
    parole: (i) => speech[i % speech.length] / 32768,
    silence: () => 0,
    bruit: () => Math.random() * 0.6 - 0.3,
    musique: (i) => [220, 277, 330, 440].reduce((s, f) => s + 0.12 * Math.sin((2 * Math.PI * f * i) / 48000) * (1 - ((i % 24000) / 24000)), 0),
    aigu: (i) => 0.5 * Math.sin((2 * Math.PI * 7000 * i) / 48000),
  };
  const out: Record<string, number[]> = {};
  for (const kind of ["mic", "screenAudio"] as const)
    for (const [bps, copies] of [[48_000, 1], [40_000, 2], [32_000, 0], [28_000, 4], [24_000, 1], [16_000, 0], [96_000, 1]]) {
      const seen = new Set<number>();
      for (const f of Object.values(make)) {
        const s = new OpusSender(kind, (_, __, p) => seen.add(p.length));
        s.setBitrate(bps);
        s.copies = copies;
        // Trois prises de parole : le début n'a pas encore de copies à répéter.
        for (let i = 0; i < 150; i++) {
          const pcm = Float32Array.from({ length: n }, (_, j) => f(i * n + j));
          s.push(kind === "mic" ? [pcm] : [pcm, pcm], (i + Math.floor(i / 50) * 20) * 20_000, 90, i % 50 === 0, i % 50 === 49);
          if (i % 25 === 24) await wait(5);
        }
        await wait(150);
        s.close();
      }
      out[`${kind} ${bps / 1000} kbit/s, ${copies} copie(s)`] = [...seen];
    }
  return out;
}

/** Débit relevé en pleine phrase : nombre de trames avant que la taille ne change (une pause ne doit rien montrer), et son. */
async function steps() {
  const until = async (constant: boolean) => {
    const seen: number[] = [];
    const s = new OpusSender("mic", (_, __, p) => seen.push(p.length));
    s.constant = constant;
    s.setBitrate(24_000);
    for (let i = 0; i < 100; i++) {
      if (i === 50) s.setBitrate(40_000);
      s.push([Float32Array.from({ length: 960 }, (_, j) => 0.2 * Math.sin((2 * Math.PI * 180 * (i * 960 + j)) / 48000))], i * 20_000, 90, i === 0, false);
    }
    await wait(300);
    s.close();
    return { change: seen.findIndex((x) => x > seen[10]), trames: seen.length, tailles: [...new Set(seen)] };
  };
  const out = { fixe: await until(true), libre: await until(false) };
  const hub = new Hub({ loss: 0, base: 5, jitter: 0, videoLoss: 0 });
  const [a, b] = [engine(hub, "alice"), engine(hub, "bob")];
  await Promise.all([a, b].map((e) => e.start({ mic, outputId: null, outputVolume: 0 })));
  b.audio.setLive(false);
  const peers = ["alice", "bob"].map((userId) => ({ userId, serverMute: false, video: false, streaming: false }));
  a.setPeers(peers);
  b.setPeers(peers);
  await wait(2500);
  const h = await listen(b);
  for (let i = 0; i < 12; i++) {
    a.audio.setVoicePlan(i % 2 ? 48_000 : 24_000, 1);
    await wait(400);
  }
  await Promise.all([a.stop(), b.stop()]);
  return { ...out, clicks: h.clicks, silence: longestGap(h.rms) };
}

/** Opus seul, pour comparer débit variable et constant : tailles et son décodé (16 bits). */
async function opus(pcm: number[], bitrate: number, bitrateMode: "constant" | "variable") {
  const chunks: EncodedAudioChunk[] = [];
  const enc = new AudioEncoder({ output: (c) => chunks.push(c), error: (e) => log.push(String(e)) });
  enc.configure({ codec: "opus", sampleRate: 48000, numberOfChannels: 1, bitrate, bitrateMode, opus: { application: "voip", signal: "voice", frameDuration: 20_000, usedtx: false, complexity: 9 } } as AudioEncoderConfig);
  for (let i = 0; i + 960 <= pcm.length; i += 960) {
    const d = new AudioData({ format: "f32-planar", sampleRate: 48000, numberOfFrames: 960, numberOfChannels: 1, timestamp: (i / 48000) * 1e6, data: Float32Array.from(pcm.slice(i, i + 960), (x) => x / 32768) });
    enc.encode(d);
    d.close();
  }
  await enc.flush();
  const back: number[] = [];
  const dec = new AudioDecoder({
    output: (d) => {
      const f = new Float32Array(d.numberOfFrames);
      d.copyTo(f, { planeIndex: 0, format: "f32-planar" });
      for (const x of f) back.push(Math.max(-32768, Math.min(32767, Math.round(x * 32768))));
      d.close();
    },
    error: (e) => log.push(String(e)),
  });
  dec.configure({ codec: "opus", sampleRate: 48000, numberOfChannels: 1 });
  chunks.forEach((c) => dec.decode(c));
  await dec.flush();
  return { sizes: chunks.map((c) => c.byteLength), pcm: back };
}

Object.assign(window, { __outside: outside, __sizes: sizes, __opus: opus, __run: run, __screen: screen, __crowd: crowd, __changes: changes, __sync: sync, __slip: slip, __steps: steps });
document.title = "prêt";
