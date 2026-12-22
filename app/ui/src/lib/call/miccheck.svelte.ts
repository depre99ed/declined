// Test du micro : je m'entends, avec exactement les effets d'un appel (suppression du bruit, voix modifiée, volume).
// Rien n'est enregistré ni envoyé. Pendant ce temps, mon micro et mon casque sont coupés pour l'appel en cours.
import { core } from "../state/core.svelte";
import { call } from "./call.svelte";
import { createDenoiser, type Denoiser, type NoiseMode } from "./denoise";
import { mediaError } from "./errors";
import voiceUrl from "./worklets/voice.js?url&no-inline";
import type { VoiceMode } from "./worklets/voice.js";

const RATE = 48_000;
type Sink = AudioContext & { setSinkId?(id: string): Promise<void> };

class MicCheck {
  running = $state(false);
  starting = $state(false);
  /** De 0 (silence) à 1 (saturation), après les effets : ce que les autres entendraient. */
  level = $state(0);
  error = $state<string | null>(null);

  private turn = 0;
  private ctx: AudioContext | null = null;
  private stream: MediaStream | null = null;
  private src: MediaStreamAudioSourceNode | null = null;
  private denoiser: Denoiser | null = null;
  private voice: AudioWorkletNode | null = null;
  private gain: GainNode | null = null;
  private out: GainNode | null = null;
  private frame = 0;
  private noise: NoiseMode = "off";
  private mode: VoiceMode = "off";

  async start() {
    this.stop();
    const me = ++this.turn;
    const s = core.settings;
    if (!s) return;
    this.starting = true;
    this.error = null;
    try {
      // Sans annulation d'écho : elle prendrait ma voix, rejouée ici, pour un écho, et l'effacerait à moitié.
      const want = (id: string | null): MediaStreamConstraints => ({
        audio: { deviceId: id ? { exact: id } : undefined, echoCancellation: false, noiseSuppression: false, autoGainControl: true, channelCount: 1, sampleRate: RATE },
      });
      const stream = await navigator.mediaDevices.getUserMedia(want(s.inputDeviceId)).catch((e: DOMException) => {
        if (s.inputDeviceId && (e.name === "OverconstrainedError" || e.name === "NotFoundError")) return navigator.mediaDevices.getUserMedia(want(null));
        throw e;
      });
      if (me !== this.turn) return stream.getTracks().forEach((t) => t.stop());
      this.stream = stream;
      const ctx = (this.ctx = new AudioContext({ sampleRate: RATE, latencyHint: "interactive" }));
      await ctx.audioWorklet.addModule(voiceUrl);
      if (s.outputDeviceId) await (ctx as Sink).setSinkId?.(s.outputDeviceId).catch(() => {});
      if (me !== this.turn) return;
      this.src = ctx.createMediaStreamSource(stream);
      this.gain = new GainNode(ctx, { gain: s.inputVolume });
      this.out = new GainNode(ctx, { gain: s.outputVolume });
      const meter = new AnalyserNode(ctx, { fftSize: 1024 });
      this.gain.connect(meter);
      this.gain.connect(this.out).connect(ctx.destination);
      stream.getAudioTracks()[0]?.addEventListener("ended", () => me === this.turn && this.stop());
      this.setVoice(s.voiceChange);
      await this.setNoise(s.noiseSuppression);
      if (me !== this.turn) return;
      call.hush(() => this.stop());
      this.running = true;
      const buf = new Float32Array(meter.fftSize);
      let loud = 0; // depuis quand ça sature
      const tick = () => {
        meter.getFloatTimeDomainData(buf);
        let sum = 0;
        for (const v of buf) sum += v * v;
        const rms = Math.sqrt(sum / buf.length);
        // Une voix ne sature pas sans pause : des haut-parleurs renvoient le son au micro.
        const now = performance.now();
        if (rms < 0.35) loud = 0;
        else if (!loud) loud = now;
        else if (now - loud > 900) {
          this.stop();
          this.error = "Le son tournait en boucle entre tes haut-parleurs et ton micro. Mets un casque, ou baisse le volume.";
          return;
        }
        // De -60 dB (silence) à 0 dB (saturation).
        const v = Math.max(0, Math.min(1, (20 * Math.log10(rms || 1e-6) + 60) / 60));
        this.level = v > this.level ? v : this.level * 0.9 + v * 0.1;
        this.frame = requestAnimationFrame(tick);
      };
      tick();
    } catch (e) {
      if (me !== this.turn) return;
      this.stop();
      this.error = (e instanceof DOMException ? mediaError("mic", e)?.message : null) ?? "Le test n'a pas pu se faire. Réessaie.";
      console.error("[micro] test", e);
    } finally {
      if (me === this.turn) this.starting = false;
    }
  }

  /** micro → [suppression du bruit] → [voix modifiée] → volume → casque : l'ordre d'un appel. */
  private wire() {
    if (!this.src || !this.gain) return;
    this.src.disconnect();
    this.denoiser?.node.disconnect();
    this.voice?.disconnect();
    let last: AudioNode = this.src;
    for (const n of [this.denoiser?.node, this.voice, this.gain]) if (n) last = last.connect(n);
  }

  /** Un réglage change pendant le test : je l'entends tout de suite. */
  apply() {
    const s = core.settings;
    if (!s || !this.running || !this.ctx) return;
    const t = this.ctx.currentTime;
    this.gain?.gain.setTargetAtTime(s.inputVolume, t, 0.02);
    this.out?.gain.setTargetAtTime(s.outputVolume, t, 0.02);
    if (s.voiceChange !== this.mode) this.setVoice(s.voiceChange);
    if (s.noiseSuppression !== this.noise) void this.setNoise(s.noiseSuppression);
  }

  private async setNoise(mode: NoiseMode) {
    this.noise = mode;
    const ctx = this.ctx;
    if (!ctx) return;
    if (!this.denoiser && mode !== "off") {
      const d = await createDenoiser(ctx, mode);
      if (this.ctx !== ctx || this.denoiser) return d.dispose();
      this.denoiser = d;
      d.onFailure = () => {
        this.denoiser = null;
        this.error = "La suppression du bruit s'est arrêtée : tu entends ton micro sans elle.";
        this.wire();
      };
    }
    await this.denoiser?.setMode(this.noise);
    this.wire();
  }

  private setVoice(mode: VoiceMode) {
    this.mode = mode;
    if (!this.ctx) return;
    if (mode !== "off" && this.voice) return this.voice.port.postMessage(mode);
    this.voice?.port.postMessage("stop");
    this.voice?.disconnect();
    this.voice = mode === "off" ? null : new AudioWorkletNode(this.ctx, "declined-voice", { outputChannelCount: [1], channelCount: 1, channelCountMode: "explicit", processorOptions: { mode } });
    this.wire();
  }

  stop() {
    this.turn++;
    cancelAnimationFrame(this.frame);
    this.stream?.getTracks().forEach((t) => t.stop());
    this.voice?.port.postMessage("stop");
    this.denoiser?.dispose();
    this.ctx?.close().catch(() => {});
    this.stream = this.ctx = this.src = this.denoiser = this.voice = this.gain = this.out = null;
    this.level = 0;
    this.starting = this.running = false;
    call.unhush();
  }
}
export const micCheck = new MicCheck();
