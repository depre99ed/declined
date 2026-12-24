// Lecture : une file par source (une personne, ou le son de son écran), mélange, volume lissé, fondus de 5 ms quand une file se vide ou reprend.
// Un battement toutes les ~10 ms indique au fil principal l'état des files.
const CAP = 48000 * 2;
const RAMP = 240;

class Source {
  constructor() {
    this.l = new Float32Array(CAP);
    this.r = null;
    this.w = 0; // échantillons écrits (total)
    this.p = 0; // position de lecture (total)
    this.gain = 1;
    this.g = 1;
    this.env = 0;
    this.tap = false; // recopiée aussi vers le micro partagé
  }
  write(l, r) {
    if (r && !this.r) this.r = Float32Array.from(this.l);
    if (this.w + l.length - this.p > CAP - 8) this.p = this.w; // débordement : on repart au plus récent
    for (let i = 0; i < l.length; i++) {
      const k = (this.w + i) % CAP;
      this.l[k] = l[i];
      if (this.r) this.r[k] = r ? r[i] : l[i];
    }
    this.w += l.length;
  }
  silence(n) {
    this.write(new Float32Array(n), null);
  }
  /** `tap` : seconde sortie (micro partagé), sans le volume choisi ici. */
  mix(outL, outR, tapL, tapR) {
    for (let i = 0; i < outL.length; i++) {
      const left = this.w - this.p;
      if (left < 1) {
        this.env = 0;
        this.g = this.gain;
        return;
      }
      this.env = left > RAMP ? Math.min(1, this.env + 1 / RAMP) : Math.min(this.env, left / RAMP);
      this.g += (this.gain - this.g) * 0.002;
      const k = this.p++ % CAP;
      const a = this.env * this.g;
      outL[i] += this.l[k] * a;
      if (outR) outR[i] += (this.r ?? this.l)[k] * a;
      if (tapL) tapL[i] += this.l[k] * this.env;
      if (tapR) tapR[i] += (this.r ?? this.l)[k] * this.env;
    }
  }
}

class DeclinedPlayout extends AudioWorkletProcessor {
  constructor() {
    super();
    this.src = new Map();
    this.quanta = 0;
    this.alive = true;
    this.port.onmessage = ({ data: m }) => {
      if (m.t === "stop") {
        this.alive = false;
        return;
      }
      if (m.t === "remove") {
        this.src.delete(m.id);
        return;
      }
      let s = this.src.get(m.id);
      if (!s) this.src.set(m.id, (s = new Source()));
      if (m.t === "pcm") s.write(m.l, m.r);
      else if (m.t === "silence") s.silence(m.n);
      else if (m.t === "gain") s.gain = m.v;
      else if (m.t === "tap") s.tap = m.v;
    };
  }
  process(_in, outputs) {
    const [l, r] = outputs[0];
    const [tapL, tapR] = outputs[1] ?? [];
    for (const s of this.src.values()) s.mix(l, r, s.tap ? tapL : null, s.tap ? tapR : null);
    // Limiteur doux : plusieurs voix fortes ne saturent pas.
    for (const ch of outputs.flat()) for (let i = 0; i < ch.length; i++) if (ch[i] > 0.8 || ch[i] < -0.8) ch[i] = Math.sign(ch[i]) * (0.8 + 0.2 * Math.tanh((Math.abs(ch[i]) - 0.8) / 0.2));
    if (++this.quanta % 4 === 0) {
      const b = {};
      for (const [id, s] of this.src) b[id] = [s.w, Math.max(0, s.w - s.p)];
      this.port.postMessage(b);
    }
    return this.alive;
  }
}
registerProcessor("declined-playout", DeclinedPlayout);
