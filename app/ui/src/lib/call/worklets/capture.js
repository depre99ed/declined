// Capture : regroupe le son en trames de 20 ms (960 échantillons à 48 kHz) et les envoie au fil principal.
class DeclinedCapture extends AudioWorkletProcessor {
  constructor(o) {
    super();
    this.ch = o.processorOptions?.channels ?? 1;
    this.on = true;
    this.fill();
    this.port.onmessage = (e) => {
      if (e.data === "stop") this.on = null;
      else this.on = !!e.data.active;
    };
  }
  fill() {
    this.buf = Array.from({ length: this.ch }, () => new Float32Array(960));
    this.n = 0;
  }
  process(inputs) {
    if (this.on === null) return false;
    const input = inputs[0];
    if (!this.on) {
      this.n = 0;
      return true;
    }
    const len = input[0]?.length ?? 128;
    let i = 0;
    while (i < len) {
      const k = Math.min(len - i, 960 - this.n);
      for (let c = 0; c < this.ch; c++) {
        const src = input[c] ?? input[0];
        if (src) this.buf[c].set(src.subarray(i, i + k), this.n);
        else this.buf[c].fill(0, this.n, this.n + k);
      }
      this.n += k;
      i += k;
      if (this.n === 960) {
        let sum = 0;
        for (const x of this.buf[0]) sum += x * x;
        const pcm = this.buf;
        this.port.postMessage({ pcm, rms: Math.sqrt(sum / 960), frame: currentFrame + i - 960 }, pcm.map((b) => b.buffer));
        this.fill();
      }
    }
    return true;
  }
}
registerProcessor("declined-capture", DeclinedCapture);
