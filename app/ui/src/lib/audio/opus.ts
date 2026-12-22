// Encodeur Opus de Chromium (WebCodecs), pour ce qui s'enregistre d'un bloc : message vocal, son de la table.
import { oggOpus } from "./ogg";

const RATE = 48_000;
export const FRAME = 960;
/** Retard d'Opus à 48 kHz, si l'encodeur ne le dit pas. */
const SKIP = 312;

export class OpusFile {
  private enc: AudioEncoder;
  private packets: Uint8Array[] = [];
  private frames = 0;
  private skip = SKIP;
  private failed: unknown = null;
  private channels: number;

  constructor(kind: "voice" | "sound", channels = 1) {
    this.channels = channels;
    this.enc = new AudioEncoder({
      output: (chunk, meta) => {
        const d = meta?.decoderConfig?.description;
        if (d) {
          const b = ArrayBuffer.isView(d) ? new DataView(d.buffer, d.byteOffset, d.byteLength) : new DataView(d);
          if (b.byteLength >= 12) this.skip = b.getUint16(10, true);
        }
        const data = new Uint8Array(chunk.byteLength);
        chunk.copyTo(data);
        this.packets.push(data);
      },
      error: (e) => (this.failed = e),
    });
    const voice = kind === "voice";
    this.enc.configure({
      codec: "opus",
      sampleRate: RATE,
      numberOfChannels: channels,
      bitrate: voice ? 32_000 : 96_000,
      opus: { application: voice ? "voip" : "audio", signal: voice ? "voice" : "music", frameDuration: 20_000, usedtx: false, complexity: 9 },
    } as AudioEncoderConfig);
  }

  /** 20 ms de son : 960 échantillons par voie. */
  push(pcm: Float32Array[]) {
    if (this.enc.state !== "configured") throw this.failed ?? new Error("Encodeur arrêté");
    const all = new Float32Array(FRAME * this.channels);
    for (let c = 0; c < this.channels; c++) all.set(pcm[c] ?? pcm[0], c * FRAME);
    const data = new AudioData({ format: "f32-planar", sampleRate: RATE, numberOfFrames: FRAME, numberOfChannels: this.channels, timestamp: this.frames++ * 20_000, data: all });
    this.enc.encode(data);
    data.close();
  }

  /** `samples` : longueur utile, si la dernière trame n'est pas pleine. */
  async finish(samples = this.frames * FRAME): Promise<Uint8Array> {
    this.push([new Float32Array(FRAME)]); // pousse dehors la fin du son, retenue par le retard d'Opus
    await this.enc.flush();
    this.close();
    if (this.failed) throw this.failed;
    return oggOpus(this.packets, this.channels, samples, this.skip);
  }

  close() {
    if (this.enc.state !== "closed") this.enc.close();
  }
}
