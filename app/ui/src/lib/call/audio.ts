// Graphe audio de l'appel : UN AudioContext à 48 kHz pour la capture et la lecture.
//
// ANNULATION D'ÉCHO (vérifié dans les sources de Chromium, pas avec un vrai micro)
//  - Chromium annule l'écho dans son service audio : la référence est TOUT le son que le navigateur
//    joue sur un appareil de sortie donné, WebAudio compris (« Chrome-wide echo cancellation »).
//    Pas besoin du détour par une RTCPeerConnection locale.
//  - Appareil pris comme référence : la sortie par défaut, puis celle donnée à AudioContext.setSinkId()
//    (audio_context.cc, NotifySetSinkIdIsDone → SetOutputDeviceForAec ; Chrome ≥ 111).
//    L'option « sinkId » du constructeur n'offrait pas cette garantie à l'origine : on ne l'utilise pas.
//  - Donc : ne jamais jouer les voix dans un autre AudioContext réglé sur une AUTRE sortie, et ne pas
//    demander echoCancellation: "all" (il capte tout le son de Windows et retarde le micro d'environ 100 ms).
//  - Le partage d'écran avec son retire nos propres sorties par restrictOwnAudio (Chrome ≥ 141).

import voiceUrl from "./worklets/voice.js?url&no-inline";
import { VOICE_LATENCY, type VoiceMode } from "./worklets/voice.js";
import captureUrl from "./worklets/capture.js?url&no-inline";
import playoutUrl from "./worklets/playout.js?url&no-inline";
import { createDenoiser, type Denoiser, type NoiseMode } from "./denoise";
import { FRAME_MS, JitterBuffer, blend, conceal, retime, type JitterAction } from "./jitter";
import { MAX_AUDIO_PAYLOAD, MEDIA, audioSize, buildAudio, levelOf, parseAudio, type AudioKind } from "./frame";
import { VoiceGate } from "./gate";
import { mediaError } from "./errors";

const RATE = 48000;
const SPF = 960;
const HALF_US = 10_000;
/** WebCodecs recalcule les horodatages à partir des échantillons : 280000 µs peut revenir en 279999. */
const sameTime = (a: number, b: number) => Math.abs(a - b) < HALF_US;

interface CaptureMsg {
  pcm: Float32Array[];
  rms: number;
  frame: number;
}

function planar(pcm: Float32Array[]): Float32Array {
  if (pcm.length === 1) return pcm[0];
  const all = new Float32Array(SPF * pcm.length);
  pcm.forEach((c, i) => all.set(c, i * SPF));
  return all;
}

/** Paliers de débit d'Opus (bit/s) : la taille des paquets ne change que d'un palier à l'autre. */
const STEPS = [16_000, 24_000, 28_000, 32_000, 40_000, 48_000, 64_000, 96_000, 128_000];

const QUIET = new Float32Array(SPF);
/** Taille d'une trame Opus (octets) à ce débit. */
const slotOf = (bps: number) => (bps * FRAME_MS) / 8000;

/** Encode un flux de trames PCM en Opus et construit les charges utiles réseau. */
export class OpusSender {
  private enc: AudioEncoder | null = null;
  /**
   * Fiches des trames en cours d'encodage, dans l'ordre : une trame entre, une trame sort.
   * On ne se fie pas aux horodatages rendus par l'encodeur : celui de Chromium compte les échantillons
   * depuis la première trame, donc ignore nos silences. Et le DTX d'Opus reste coupé : il avale des trames
   * sans avancer ce compteur, ce qui décalerait tout. Le silence est géré ici, par la détection de voix.
   */
  private meta: { ts: number; level: number; start: boolean; end: boolean; filler: boolean; slot: number }[] = [];
  /** 1 : l'encodeur respecte le débit constant. Sinon, place réservée agrandie une fois pour toutes. */
  private room = 1;
  private clock = 0;
  private seq = Math.floor(Math.random() * 0xffff);
  /** Dernières trames encodées, à répéter dans les suivantes : une perte passe alors inaperçue. */
  private past: { data: Uint8Array; ts: number }[] = [];
  /** Nombre de copies et débit d'Opus : réglés par le cœur selon les pertes et la place disponible. */
  copies = 1;
  /** Débit fixe : un nouveau débit s'applique tout de suite. Attendre une pause montrerait quand on se tait. */
  constant = true;
  private bitrate: number;
  private applied = 0;
  private kind: AudioKind;
  private emit: (type: number, ts: number, payload: Uint8Array) => void;

  constructor(kind: AudioKind, emit: (type: number, ts: number, payload: Uint8Array) => void) {
    this.kind = kind;
    this.emit = emit;
    this.bitrate = kind === "mic" ? 40_000 : 96_000;
  }

  setBitrate(bps: number) {
    this.bitrate = STEPS.filter((s) => s <= bps).pop() ?? STEPS[0];
  }

  private configure(enc: AudioEncoder) {
    const voice = this.kind === "mic";
    this.applied = this.bitrate;
    enc.configure({
      codec: "opus",
      sampleRate: RATE,
      numberOfChannels: voice ? 1 : 2,
      bitrate: this.bitrate,
      // Débit constant : en débit variable, la taille des paquets suit les sons prononcés.
      bitrateMode: "constant",
      opus: { application: voice ? "voip" : "audio", signal: voice ? "voice" : "music", frameDuration: 20_000, usedtx: false, complexity: voice ? 9 : 7 },
    } as AudioEncoderConfig);
  }

  private open(): AudioEncoder {
    const voice = this.kind === "mic";
    const enc = new AudioEncoder({
      output: (chunk) => {
        const m = this.meta.shift();
        if (!m) return;
        const data = new Uint8Array(chunk.byteLength);
        chunk.copyTo(data);
        const { start } = m;
        if (start || (this.past.length && m.ts - this.past[this.past.length - 1].ts > 30_000)) this.past = [];
        // Trame déjà en route quand le débit a monté : elle sort au nouveau débit, ce n'est pas un dépassement.
        const due = data.length > m.slot ? Math.max(m.slot, slotOf(this.applied)) : m.slot;
        this.room = Math.max(this.room, Math.ceil(data.length / due));
        const slot = due * this.room;
        let k = this.copies;
        while (k && audioSize(slot, k) > MAX_AUDIO_PAYLOAD) k--;
        if (m.filler) {
          this.past = [];
          this.emit(MEDIA[this.kind], m.ts, buildAudio({ seq: this.seq, start: false, end: false, stereo: !voice, filler: true, level: 0, data: new Uint8Array(0), copies: [] }, audioSize(slot, k)));
          this.seq = (this.seq + 1) & 0xffff; // l'autre mesure les pertes même quand on se tait
          return;
        }
        const copies = k ? this.past.slice(-k).map((p) => p.data) : [];
        this.emit(MEDIA[this.kind], m.ts, buildAudio({ seq: this.seq, start, end: m.end, stereo: !voice, level: m.level, data, copies }, audioSize(slot, k)));
        this.past.push({ data, ts: m.ts });
        if (this.past.length > 4) this.past.shift();
        this.seq = (this.seq + 1) & 0xffff;
      },
      error: () => {
        this.enc = null; // recréé à la prochaine trame
        this.meta = [];
      },
    });
    this.configure(enc);
    return enc;
  }

  /**
   * Trame de remplissage : même chemin, même taille, même cadence qu'une vraie, mais sans aucun son.
   * On encode du silence (et pas ce que capte le micro) pour que rien ne puisse sortir par erreur.
   */
  fill(ts: number) {
    this.push(this.kind === "mic" ? [QUIET] : [QUIET, QUIET], ts, 0, false, false, true);
  }

  push(pcm: Float32Array[], ts: number, level: number, start: boolean, end: boolean, filler = false) {
    if (this.enc?.state === "closed") this.enc = null;
    if (!this.enc) {
      this.clock = 0;
      this.enc = this.open();
    } else if (this.bitrate !== this.applied && (this.constant || start || this.bitrate < this.applied * 0.8)) {
      // Entre deux phrases, ou tout de suite si la liaison se dégrade.
      this.configure(this.enc);
    }
    const t = (this.clock += FRAME_MS * 1000);
    this.meta.push({ ts, level, start, end, filler, slot: slotOf(this.applied) });
    const data = new AudioData({ format: "f32-planar", sampleRate: RATE, numberOfFrames: SPF, numberOfChannels: pcm.length, timestamp: t, data: planar(pcm) as Float32Array<ArrayBuffer> });
    this.enc.encode(data);
    data.close();
  }

  close() {
    if (this.enc && this.enc.state !== "closed") this.enc.close();
    this.enc = null;
    this.meta = [];
  }
}

/** Rattrapage de l'horloge en pleine phrase : 2 ms par trame de 20 ms, inaudible et sans faux trou. */
const SLEW_US = 2000;

/**
 * Date une capture audio sur l'horloge de la page, pour caler la voix sur l'image. Le compteur d'échantillons
 * s'arrête quand le PC sature : sans rattrapage, une longue prise de parole gardait ce retard jusqu'à sa fin.
 */
class SoundClock {
  private offsets = [Infinity, Infinity];
  private at = 0;
  private base = 0;

  /** Écart entre l'horloge de la page et le compteur d'échantillons : le plus petit des 2 à 4 dernières
   *  secondes. Une trame lue en retard (interface occupée) ne décale donc pas la voix de l'image. */
  offset(t: number) {
    const now = performance.now() * 1000;
    if (now - this.at > 2_000_000) {
      this.offsets = [Infinity, this.offsets[0]];
      this.at = now;
    }
    this.offsets[0] = Math.min(this.offsets[0], now - FRAME_MS * 1000 - t);
    return Math.min(...this.offsets);
  }

  /** Heure de capture (µs) de la trame t ; start : début de phrase, l'horloge est recalée d'un coup. */
  stamp(t: number, start: boolean) {
    const offset = this.offset(t);
    if (start || !this.base) this.base = offset;
    else this.base += Math.max(-SLEW_US, Math.min(SLEW_US, offset - this.base));
    return this.base + t;
  }

  reset() {
    this.offsets = [Infinity, Infinity];
    this.base = 0;
  }
}

let serial = 0;

/** Reçoit les paquets d'une source, les remet en ordre, les décode et les envoie à la file de lecture. */
class AudioReceiver {
  readonly jitter = new JitterBuffer();
  private dec: AudioDecoder | null = null;
  private channels = 1;
  private ops: { t: number; pcm: Float32Array[] | null; conceal: boolean; pace?: -1 | 0 | 1 }[] = [];
  private clock = 0;
  private last: Float32Array[] | null = null;
  private concealed = 0;
  private posted = 0; // échantillons envoyés au worklet
  private written = 0; // échantillons que le worklet dit avoir reçus
  private level = 0;
  /** Unique par instance : un battement tardif d'une ancienne file ne concerne jamais la nouvelle. */
  readonly id: string;
  private port: MessagePort;

  constructor(key: string, port: MessagePort) {
    this.id = `${key}#${++serial}`;
    this.port = port;
  }

  private get bufferedMs(): number {
    let ms = (this.level + this.posted - this.written) / 48;
    for (const o of this.ops) ms += o.pcm ? o.pcm[0].length / 48 : FRAME_MS;
    return ms;
  }

  receive(payload: Uint8Array, tsUs: number): { level: number; end: boolean } | null {
    const p = parseAudio(payload);
    if (!p || p.filler) return null;
    const now = performance.now();
    const ts = tsUs / 1000;
    const ch = p.stereo ? 2 : 1;
    if (ch !== this.channels) {
      this.channels = ch;
      this.closeDecoder();
    }
    const k = p.copies.length;
    p.copies.forEach((data, i) => {
      const back = k - i;
      this.run(this.jitter.push({ seq: (p.seq - back) & 0xffff, ts: ts - back * FRAME_MS, start: false, end: false, level: p.level, data }, now, this.bufferedMs, true));
    });
    this.run(this.jitter.push({ seq: p.seq, ts, start: p.start, end: p.end, level: p.level, data: p.data }, now, this.bufferedMs));
    return p;
  }

  tick(state: [number, number] | undefined) {
    if (state) [this.written, this.level] = state;
    this.run(this.jitter.tick(performance.now(), this.bufferedMs));
  }

  private run(actions: JitterAction[]) {
    for (const a of actions) {
      if (a.kind === "silence") {
        this.ops.push({ t: -1, pcm: [new Float32Array(Math.round(a.ms * 48))], conceal: false });
      } else if (a.kind === "conceal") {
        this.ops.push({ t: -1, pcm: null, conceal: true });
      } else {
        const t = (this.clock += FRAME_MS * 1000);
        this.ops.push({ t, pcm: null, conceal: false, pace: a.pace });
        this.decoder().decode(new EncodedAudioChunk({ type: "key", timestamp: t, data: a.packet.data as Uint8Array<ArrayBuffer> }));
      }
    }
    if (actions.length) this.flush();
  }

  private decoder(): AudioDecoder {
    if (this.dec && this.dec.state !== "closed") return this.dec;
    const dec = new AudioDecoder({
      output: (d) => {
        const pcm: Float32Array[] = [];
        for (let c = 0; c < Math.min(2, d.numberOfChannels); c++) {
          const x = new Float32Array(d.numberOfFrames);
          d.copyTo(x, { planeIndex: c, format: "f32-planar" });
          pcm.push(x);
        }
        for (const o of this.ops) {
          if (o.t < 0 || o.pcm) continue;
          if (sameTime(o.t, d.timestamp)) o.pcm = pcm;
          else if (o.t < d.timestamp) o.conceal = true; // trame avalée par le décodeur : comblée
          else break;
        }
        d.close();
        this.flush();
      },
      error: () => {
        // Trame illisible : les décodages en attente sont comblés, le décodeur est recréé.
        this.dec = null;
        for (const o of this.ops) if (!o.pcm) o.conceal = true;
        this.flush();
      },
    });
    dec.configure({ codec: "opus", sampleRate: RATE, numberOfChannels: this.channels });
    return (this.dec = dec);
  }

  private flush() {
    while (this.ops.length) {
      const o = this.ops[0];
      if (o.conceal) {
        const from = this.last ?? [new Float32Array(SPF)];
        o.pcm = from.map((c) => conceal(c, this.concealed));
        this.concealed++;
        this.post(o.pcm);
      } else if (!o.pcm) return;
      else if (o.t < 0) {
        this.post(o.pcm);
        this.concealed = 0;
        this.last = null;
      } else {
        if (this.concealed && this.last) for (let c = 0; c < o.pcm.length; c++) blend(conceal(this.last[c] ?? this.last[0], this.concealed), o.pcm[c]);
        this.concealed = 0;
        this.last = o.pcm.map((c) => c.slice());
        this.post(o.pace ? retime(o.pcm, o.pace > 0) : o.pcm);
      }
      this.ops.shift();
    }
  }

  private post(pcm: Float32Array[]) {
    this.posted += pcm[0].length;
    this.port.postMessage({ t: "pcm", id: this.id, l: pcm[0], r: pcm[1] ?? null });
  }

  private closeDecoder() {
    if (this.dec && this.dec.state !== "closed") this.dec.close();
    this.dec = null;
    for (const o of this.ops) if (!o.pcm) o.conceal = true;
  }

  stats() {
    return { ...this.jitter.stats, target: Math.round(this.jitter.delay.target), delay: Math.round(this.jitter.current) };
  }

  close() {
    this.closeDecoder();
    this.ops = [];
    this.port.postMessage({ t: "remove", id: this.id });
  }
}

export interface MicOptions {
  deviceId: string | null;
  echoCancellation: boolean;
  noiseSuppression: NoiseMode;
  voiceChange: VoiceMode;
  autoGainControl: boolean;
  volume: number;
}

export interface AudioCallbacks {
  emit(type: number, ts: number, payload: Uint8Array): void;
  onSelfSpeaking(on: boolean): void;
  onRemoteSpeaking(userId: string, on: boolean): void;
  onMicEnded(): void;
  /** Battement régulier (~10 ms) tenu par le fil audio : il ne ralentit pas quand la fenêtre est masquée. */
  onBeat(now: number): void;
  /** Le PC sort de veille, ou la sortie audio s'était arrêtée. */
  onWake(): void;
  onDenoiseFailed(): void;
  /** La modification de la voix s'est arrêtée : plus aucun son ne part, jamais la vraie voix à la place. */
  onVoiceFailed(): void;
}

const SPEAK_LEVEL = 127 - 48; // au-dessus de -48 dBFS
const SPEAK_HOLD = 260;

export class AudioEngine {
  ctx: AudioContext | null = null;
  /** Sortie du mélange : utile aux essais (analyseur). */
  output: AudioWorkletNode | null = null;
  private master: GainNode | null = null;
  private receivers = new Map<string, AudioReceiver>(); // « type:utilisateur »
  private volumes = new Map<string, number>();
  private speakingAt = new Map<string, number>();
  private speaking = new Set<string>();

  private mic: { stream: MediaStream; src: MediaStreamAudioSourceNode; gain: GainNode; node: AudioWorkletNode } | null = null;
  private denoiser: Denoiser | null = null;
  private noise: NoiseMode = "off";
  private voice: AudioWorkletNode | null = null;
  private voiceFailed = false;
  private micTurn = 0;
  private lastBeat = 0;
  private checkedAt = 0;
  private silentChecks = 0;
  private guard: ReturnType<typeof setInterval> | null = null;
  private screen: { src: MediaStreamAudioSourceNode; node: AudioWorkletNode } | null = null;
  /** Micro partagé : mon micro et les voix choisies, joués vers une autre sortie (le câble virtuel). */
  private share: { id: string; dest: MediaStreamAudioDestinationNode; mic: GainNode; voice: GainNode; out: HTMLAudioElement } | null = null;
  private shareTurn = 0;
  private shareMic = true;
  /** Personnes dont la voix passe dans le micro partagé. */
  private tapped = new Set<string>();
  private micSender: OpusSender;
  private screenSender: OpusSender;
  private gate = new VoiceGate();
  private clock = new SoundClock();
  private selfSpeaking = false;

  /** Micro réellement transmis : false si coupé, ou si la touche « appuyer pour parler » est relâchée. */
  private live = true;
  private pushToTalk = false;
  private talkKey = false;
  private tail = 0;
  private hasPeers = false;
  /** Même débit qu'on parle ou non, micro coupé compris : de l'extérieur, on ne voit pas qui parle. */
  constant = true;
  private filledAt = 0;
  deafened = false;
  private cb: AudioCallbacks;

  constructor(cb: AudioCallbacks) {
    this.cb = cb;
    this.micSender = new OpusSender("mic", cb.emit);
    this.screenSender = new OpusSender("screenAudio", cb.emit);
  }

  async start(sinkId: string | null, volume: number) {
    const ctx = new AudioContext({ sampleRate: RATE, latencyHint: "interactive" });
    this.ctx = ctx;
    await Promise.all([ctx.audioWorklet.addModule(captureUrl), ctx.audioWorklet.addModule(playoutUrl), ctx.audioWorklet.addModule(voiceUrl)]);
    if (ctx.state === "closed") return;
    this.output = new AudioWorkletNode(ctx, "declined-playout", { numberOfInputs: 0, numberOfOutputs: 2, outputChannelCount: [2, 2] });
    this.master = new GainNode(ctx, { gain: volume });
    this.output.connect(this.master).connect(ctx.destination);
    this.output.port.onmessage = (e: MessageEvent<Record<string, [number, number]>>) => this.beat(e.data);
    if (sinkId) await this.setSink(sinkId);
    if (ctx.state === "suspended") void ctx.resume();
    this.lastBeat = this.checkedAt = Date.now();
    this.guard = setInterval(() => this.check(), 1000);
  }

  /**
   * Veille du PC (la page elle-même s'est arrêtée longtemps) ou sortie audio arrêtée (la page tourne, la
   * file de lecture ne bat plus) : on relance, puis on prévient. Un PC surchargé quelques secondes n'est ni l'un ni l'autre.
   */
  private check() {
    const ctx = this.ctx;
    const now = Date.now();
    const slept = now - this.checkedAt > 15_000;
    this.checkedAt = now;
    this.silentChecks = now - this.lastBeat < 1000 ? 0 : this.silentChecks + 1;
    if (!ctx || (!slept && this.silentChecks < 4)) return;
    this.silentChecks = 0;
    this.clock.reset();
    void ctx
      .resume()
      .catch(() => {})
      .then(() => this.ctx === ctx && this.cb.onWake());
  }

  /** Renvoie false si la sortie demandée n'existe plus (on reste alors sur la sortie par défaut). */
  async setSink(id: string | null): Promise<boolean> {
    const ctx = this.ctx as (AudioContext & { setSinkId?(id: string): Promise<void>; sinkId?: string }) | null;
    if (!ctx?.setSinkId || (ctx.sinkId ?? "") === (id ?? "")) return true;
    try {
      await ctx.setSinkId(id ?? "");
      return true;
    } catch {
      if (id && ctx.sinkId) await ctx.setSinkId("").catch(() => {});
      return false;
    }
  }

  setMasterVolume(v: number) {
    if (this.master && this.ctx) this.master.gain.setTargetAtTime(this.deafened ? 0 : v, this.ctx.currentTime, 0.02);
  }

  // ---------- Micro ----------
  /**
   * Ouvre le micro, ou en change : le nouveau est prêt avant que l'ancien ne se ferme, sans trou.
   * La suppression de bruit du navigateur reste coupée : la nôtre s'en charge (jamais deux l'une sur l'autre).
   */
  async openMic(o: MicOptions): Promise<MediaStream> {
    const turn = ++this.micTurn;
    let stream: MediaStream;
    const want = (deviceId: string | null): MediaStreamConstraints => ({
      audio: {
        deviceId: deviceId ? { exact: deviceId } : undefined,
        echoCancellation: o.echoCancellation,
        noiseSuppression: false,
        autoGainControl: o.autoGainControl,
        channelCount: 1,
        sampleRate: RATE,
      },
    });
    try {
      stream = await navigator.mediaDevices.getUserMedia(want(o.deviceId)).catch((e: DOMException) => {
        // Le micro choisi a été débranché : on prend celui par défaut.
        if (o.deviceId && (e.name === "OverconstrainedError" || e.name === "NotFoundError")) return navigator.mediaDevices.getUserMedia(want(null));
        throw e;
      });
    } catch (e) {
      if (turn === this.micTurn) this.closeMic();
      throw mediaError("mic", e);
    }
    const ctx = this.ctx;
    if (turn !== this.micTurn || !ctx || ctx.state === "closed" || !this.output) {
      stream.getTracks().forEach((t) => t.stop()); // une demande plus récente a pris la place, ou l'appel est fini
      return stream;
    }
    this.closeMic(true);
    const src = ctx.createMediaStreamSource(stream);
    const gain = new GainNode(ctx, { gain: o.volume });
    const node = new AudioWorkletNode(ctx, "declined-capture", { numberOfOutputs: 0, processorOptions: { channels: 1 } });
    gain.connect(node);
    node.port.onmessage = (e: MessageEvent<CaptureMsg>) => this.micFrame(e.data);
    stream.getAudioTracks()[0].addEventListener("ended", () => this.mic?.stream === stream && this.cb.onMicEnded());
    this.mic = { stream, src, gain, node };
    this.setVoice(o.voiceChange); // avant le premier son : la vraie voix ne part jamais
    this.wire();
    this.applyLive();
    await this.setNoise(o.noiseSuppression);
    return stream;
  }

  /** micro → [suppression de bruit] → [voix modifiée] → volume → capture. */
  private wire() {
    const m = this.mic;
    if (!m) return;
    m.src.disconnect();
    this.denoiser?.node.disconnect();
    this.voice?.disconnect();
    let last: AudioNode = m.src;
    for (const n of [this.denoiser?.node, this.voice, m.gain]) if (n) last = last.connect(n);
    if (this.share) m.gain.connect(this.share.mic);
  }

  /** Modifie la voix pendant l'appel. Si le module s'arrête, le micro se tait : c'est le but de ce réglage. */
  setVoice(mode: VoiceMode) {
    const ctx = this.ctx;
    if (!ctx || !this.output) return;
    this.voiceFailed = false;
    if (mode !== "off" && this.voice) this.voice.port.postMessage(mode);
    else if (mode !== "off") {
      const node = new AudioWorkletNode(ctx, "declined-voice", { outputChannelCount: [1], channelCount: 1, channelCountMode: "explicit", processorOptions: { mode } });
      node.onprocessorerror = () => {
        if (this.voice !== node) return;
        // On ne rebranche rien : le micro est coupé jusqu'au prochain choix de voix.
        this.voice = null;
        this.voiceFailed = true;
        this.applyLive();
        this.cb.onVoiceFailed();
      };
      this.voice = node;
      this.wire();
    } else {
      this.voice?.port.postMessage("stop");
      this.voice?.disconnect();
      this.voice = null;
      this.wire();
    }
    this.applyLive();
  }

  private get open() {
    return this.live && !this.voiceFailed;
  }

  /** Change la suppression de bruit pendant l'appel. En cas d'échec, le son brut continue de passer. */
  async setNoise(mode: NoiseMode) {
    this.noise = mode;
    const ctx = this.ctx;
    if (!ctx || !this.mic) return;
    try {
      if (this.denoiser) return await this.denoiser.setMode(mode);
      if (mode === "off") return;
      const d = await createDenoiser(ctx, mode);
      if (this.ctx !== ctx || this.denoiser) return d.dispose();
      this.denoiser = d;
      d.onFailure = (e) => this.dropDenoiser(d, e);
      this.wire();
      if (this.noise !== mode) await d.setMode(this.noise); // changé pendant le chargement
    } catch (e) {
      this.dropDenoiser(this.denoiser, e);
    }
  }

  private dropDenoiser(d: Denoiser | null, e: unknown) {
    if (d !== this.denoiser) return;
    console.error("[appel] suppression de bruit arrêtée", e);
    this.denoiser = null;
    this.wire();
    d?.dispose();
    this.cb.onDenoiseFailed();
  }

  /** swap : un autre micro prend la suite, la phrase en cours n'est pas interrompue. */
  closeMic(swap = false) {
    if (!this.mic) return;
    this.mic.node.port.postMessage("stop");
    this.mic.node.port.onmessage = null;
    this.mic.src.disconnect();
    this.mic.gain.disconnect();
    this.mic.stream.getTracks().forEach((t) => t.stop());
    this.mic = null;
    if (swap) return;
    this.gate.close();
    this.setSelfSpeaking(false);
  }

  setMicVolume(v: number) {
    if (this.mic && this.ctx) this.mic.gain.gain.setTargetAtTime(v, this.ctx.currentTime, 0.02);
  }

  setLive(on: boolean) {
    this.live = on;
    this.applyLive();
  }
  setPushToTalk(on: boolean) {
    this.pushToTalk = on;
    this.applyLive();
  }
  setTalkKey(down: boolean) {
    if (this.talkKey && !down) this.tail = 10; // 200 ms de fin de phrase
    this.talkKey = down;
  }
  setPeers(n: number) {
    this.hasPeers = n > 0;
  }
  /** Choix de la personne dans le menu « Avancé » ; 0 : celui du cœur. */
  private own = { bps: 0, copies: 0, floor: 0 };
  setVoiceOverride(bps: number, copies: number, floor: number) {
    this.own = { bps, copies, floor };
    for (const r of this.receivers.values()) r.jitter.delay.floor(floor);
  }
  /** Débit et copies décidés par le cœur (pertes constatées chez les autres, place disponible). */
  setVoicePlan(bps: number, copies: number) {
    bps = this.own.bps || bps;
    copies = this.own.copies || copies;
    this.micSender.setBitrate(bps);
    this.micSender.copies = copies;
    this.screenSender.copies = Math.min(1, copies);
    this.screenSender.setBitrate(bps < 24_000 ? 48_000 : 96_000);
  }

  private applyLive() {
    if (!this.mic) return;
    // Micro coupé : la piste est désactivée (silence à la source) et le worklet n'envoie plus rien.
    this.mic.stream.getAudioTracks().forEach((t) => (t.enabled = this.open));
    this.mic.node.port.postMessage({ active: this.open || this.constant });
    if (!this.open) {
      this.gate.close();
      this.setSelfSpeaking(false);
    }
  }

  setConstant(on: boolean) {
    this.constant = this.micSender.constant = this.screenSender.constant = on;
    this.applyLive();
  }

  private micFrame(m: CaptureMsg) {
    const t = (m.frame / RATE) * 1e6;
    if (!this.open) return this.fill(this.clock.offset(t) + t);
    let send: boolean;
    let start: boolean;
    let end: boolean;
    if (this.pushToTalk) {
      const was = this.gate.open;
      const on = this.talkKey || this.tail-- > 0;
      if (this.tail < 0) this.tail = 0;
      this.gate.open = on;
      send = on || was;
      start = on && !was;
      end = was && !on;
    } else {
      ({ send, start, end } = this.gate.step(m.rms));
    }
    this.setSelfSpeaking(this.gate.open);
    if (!send || !this.hasPeers) return this.fill(this.clock.offset(t) + t);
    // Le retard propre à la suppression de bruit et à la voix modifiée est retiré, pour que l'image reste
    // calée sur la voix.
    const ts = this.clock.stamp(t, start) - ((this.denoiser?.latencyMs ?? 0) + (this.voice ? VOICE_LATENCY / 48 : 0)) * 1000;
    this.micSender.push(m.pcm, ts, levelOf(m.rms), start, end);
  }

  private fill(ts: number) {
    this.filledAt = performance.now();
    if (this.constant && this.hasPeers) this.micSender.fill(ts);
  }

  private setSelfSpeaking(on: boolean) {
    if (on === this.selfSpeaking) return;
    this.selfSpeaking = on;
    this.cb.onSelfSpeaking(on);
  }

  // ---------- Micro partagé ----------
  /**
   * Envoie mon micro (traité comme pour l'appel) et les voix choisies vers la sortie `id` ; null : arrêt.
   * Un élément <audio> et non un second AudioContext : dans Chromium, changer la sortie d'un AudioContext
   * déplace aussi la référence de l'annulation d'écho (audio_context / SetOutputDeviceForAec), qui partirait
   * alors sur le câble. false : sortie inutilisable ; rien ne joue ailleurs à la place.
   */
  async setMicShare(id: string | null): Promise<boolean> {
    if ((this.share?.id ?? null) === id) return true;
    this.closeShare();
    const turn = this.shareTurn;
    const ctx = this.ctx;
    if (!id || !ctx || !this.output) return true;
    const dest = ctx.createMediaStreamDestination();
    const out = new Audio() as HTMLAudioElement & { setSinkId?(id: string): Promise<void> };
    try {
      if (!out.setSinkId) return false;
      await out.setSinkId(id); // avant tout son : jamais sur la sortie par défaut
      out.srcObject = dest.stream;
      await out.play();
    } catch {
      out.srcObject = null;
      return false;
    }
    if (turn !== this.shareTurn || this.ctx !== ctx || !this.output) {
      out.pause();
      out.srcObject = null;
      return true;
    }
    const mic = new GainNode(ctx, { gain: this.shareMic ? 1 : 0 });
    const voice = new GainNode(ctx);
    mic.connect(dest);
    voice.connect(dest);
    this.output.connect(voice, 1);
    this.share = { id, dest, mic, voice, out };
    this.wire();
    return true;
  }

  closeShare() {
    this.shareTurn++;
    const s = this.share;
    if (!s) return;
    this.share = null;
    s.out.pause();
    s.out.srcObject = null;
    this.mic?.gain.disconnect(s.mic);
    this.output?.disconnect(s.voice);
    s.voice.disconnect();
    s.mic.disconnect();
    s.dest.stream.getTracks().forEach((t) => t.stop());
  }

  /** Pendant un chuchotement, mon micro ne sort pas de Declined. */
  setShareMic(on: boolean) {
    this.shareMic = on;
    if (this.share) this.share.mic.gain.value = on ? 1 : 0;
  }

  /** Les voix qui passent dans le micro partagé, prises avant mon volume. */
  setTapped(userIds: string[]) {
    const next = new Set(userIds);
    for (const id of new Set([...this.tapped, ...next])) {
      const r = this.receivers.get(`mic:${id}`);
      if (r) this.output?.port.postMessage({ t: "tap", id: r.id, v: next.has(id) });
      if (this.deafened && !next.has(id)) this.drop(`mic:${id}`);
    }
    this.tapped = next;
  }

  // ---------- Son de l'écran partagé ----------
  openScreenAudio(stream: MediaStream) {
    this.closeScreenAudio();
    const ctx = this.ctx;
    if (!ctx || !stream.getAudioTracks().length) return;
    const src = ctx.createMediaStreamSource(new MediaStream(stream.getAudioTracks()));
    const node = new AudioWorkletNode(ctx, "declined-capture", { numberOfOutputs: 0, channelCount: 2, channelCountMode: "explicit", processorOptions: { channels: 2 } });
    src.connect(node);
    const clock = new SoundClock();
    let quiet = 99;
    node.port.onmessage = (e: MessageEvent<CaptureMsg>) => {
      const m = e.data;
      const t = (m.frame / RATE) * 1e6;
      const was = quiet < 25;
      quiet = m.rms > 0.0003 ? 0 : quiet + 1;
      const on = quiet < 25;
      if (!this.hasPeers) return;
      if (!on && !was) return void (this.constant && this.screenSender.fill(clock.offset(t) + t));
      this.screenSender.push(m.pcm, clock.stamp(t, on && !was), levelOf(m.rms), on && !was, was && !on);
    };
    this.screen = { src, node };
  }

  closeScreenAudio() {
    if (!this.screen) return;
    this.screen.node.port.postMessage("stop");
    this.screen.node.port.onmessage = null;
    this.screen.src.disconnect();
    this.screen = null;
    this.screenSender.close();
  }

  // ---------- Réception ----------
  receive(userId: string, kind: AudioKind, payload: Uint8Array, tsUs: number) {
    if (!this.output) return;
    const key = `${kind}:${userId}`;
    let r = this.receivers.get(key);
    if (this.deafened && !(kind === "mic" && this.tapped.has(userId))) {
      // Casque coupé : ni décodage ni lecture, mais on lit encore le niveau pour l'anneau vert.
      const p = parseAudio(payload);
      if (p && !p.filler && kind === "mic") this.noteLevel(userId, p.level, p.end);
      return;
    }
    if (!r) {
      r = new AudioReceiver(key, this.output.port);
      r.jitter.delay.floor(this.own.floor);
      this.receivers.set(key, r);
      this.output.port.postMessage({ t: "gain", id: r.id, v: this.volumes.get(key) ?? 1 });
      if (kind === "mic" && this.tapped.has(userId)) this.output.port.postMessage({ t: "tap", id: r.id, v: true });
    }
    const p = r.receive(payload, tsUs);
    if (p && kind === "mic") this.noteLevel(userId, p.level, p.end);
  }

  private noteLevel(userId: string, level: number, end: boolean) {
    if (end || level <= SPEAK_LEVEL) return;
    this.speakingAt.set(userId, performance.now());
    if (!this.speaking.has(userId)) {
      this.speaking.add(userId);
      this.cb.onRemoteSpeaking(userId, true);
    }
  }

  private beat(state: Record<string, [number, number]>) {
    this.lastBeat = Date.now();
    for (const r of this.receivers.values()) r.tick(state[r.id]);
    const now = performance.now();
    this.cb.onBeat(now);
    // Pas de micro du tout (refusé, débranché) : le remplissage suit la file de lecture.
    if (!this.mic && this.constant)
      for (this.filledAt = Math.max(this.filledAt, now - 200); now - this.filledAt >= FRAME_MS; this.filledAt += FRAME_MS) if (this.hasPeers) this.micSender.fill(now * 1000);
    if (!this.speaking.size) return;
    for (const id of this.speaking) {
      if (now - (this.speakingAt.get(id) ?? 0) > SPEAK_HOLD) {
        this.speaking.delete(id);
        this.cb.onRemoteSpeaking(id, false);
      }
    }
  }

  setVolume(userId: string, kind: AudioKind, v: number) {
    const key = `${kind}:${userId}`;
    this.volumes.set(key, v);
    const r = this.receivers.get(key);
    if (r) this.output?.port.postMessage({ t: "gain", id: r.id, v });
  }

  setDeafened(on: boolean, volume: number) {
    this.deafened = on;
    if (on) for (const key of [...this.receivers.keys()]) if (!(key.startsWith("mic:") && this.tapped.has(key.slice(4)))) this.drop(key);
    this.setMasterVolume(volume);
  }

  removePeer(userId: string, kind?: AudioKind) {
    for (const k of kind ? [kind] : (["mic", "screenAudio"] as const)) this.drop(`${k}:${userId}`);
    if (kind !== "screenAudio" && this.speaking.delete(userId)) this.cb.onRemoteSpeaking(userId, false);
  }

  private drop(key: string) {
    this.receivers.get(key)?.close();
    this.receivers.delete(key);
  }

  /** Retard de lecture total (ms) au-dessus du transit minimal ; null si la personne ne parle pas. */
  playoutOffset(userId: string, kind: AudioKind): number | null {
    const r = this.receivers.get(`${kind}:${userId}`);
    return r && r.jitter.stats.received ? r.jitter.delay.base + r.jitter.current : null;
  }

  stats() {
    const o: Record<string, ReturnType<AudioReceiver["stats"]>> = {};
    for (const [k, r] of this.receivers) o[k] = r.stats();
    return { receivers: o, outputLatencyMs: this.ctx ? Math.round((this.ctx.outputLatency + this.ctx.baseLatency) * 1000) : 0 };
  }

  async close() {
    this.micTurn++;
    if (this.guard) clearInterval(this.guard);
    this.closeShare();
    this.closeMic();
    this.denoiser?.dispose();
    this.denoiser = null;
    this.voice?.port.postMessage("stop");
    this.voice?.disconnect();
    this.voice = null;
    this.closeScreenAudio();
    this.micSender.close();
    for (const k of [...this.receivers.keys()]) this.drop(k);
    this.output?.port.postMessage({ t: "stop" });
    if (this.output) this.output.port.onmessage = null;
    this.output?.disconnect();
    const ctx = this.ctx;
    this.ctx = null;
    this.output = null;
    if (ctx && ctx.state !== "closed") await ctx.close();
  }
}
