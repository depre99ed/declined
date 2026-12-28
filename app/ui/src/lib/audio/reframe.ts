/** Recoupe un son reçu par morceaux quelconques, à une fréquence quelconque, en trames égales à `rate`. */
export class Reframer {
  private buf: Float32Array<ArrayBuffer>;
  private n = 0;
  /** Position de la prochaine valeur voulue, comptée depuis `last` (le dernier échantillon reçu avant ce morceau). */
  private pos = 1;
  private last = 0;
  private size: number;
  private rate: number;
  private gain: number;
  private out: (pcm: Float32Array, rms: number) => void;

  constructor(size: number, rate: number, gain: number, out: (pcm: Float32Array, rms: number) => void) {
    this.size = size;
    this.rate = rate;
    this.gain = gain;
    this.out = out;
    this.buf = new Float32Array(size);
  }

  push(pcm: Float32Array, rate: number) {
    if (!pcm.length || !(rate > 0)) return;
    const step = rate / this.rate;
    const at = (i: number) => (i === 0 ? this.last : pcm[i - 1]);
    while (this.pos <= pcm.length) {
      const i = Math.floor(this.pos);
      const f = this.pos - i;
      this.add(f ? at(i) * (1 - f) + at(Math.min(i + 1, pcm.length)) * f : at(i));
      this.pos += step;
    }
    this.pos -= pcm.length;
    this.last = pcm[pcm.length - 1];
  }

  private add(v: number) {
    this.buf[this.n++] = v * this.gain;
    if (this.n < this.size) return;
    let sum = 0;
    for (const x of this.buf) sum += x * x;
    const full = this.buf;
    this.buf = new Float32Array(this.size);
    this.n = 0;
    this.out(full, Math.sqrt(sum / this.size));
  }
}
