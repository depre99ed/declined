// Modification de la voix, en direct et sur ce PC : hauteur ET timbre (formants), réglés séparément.
//
// Méthode (PSOLA) : on repère chaque période de la voix, on en découpe un grain, et on repose ces grains
// plus ou moins serrés (hauteur) après les avoir étirés ou comprimés (timbre). Le son reste celui d'une
// voix : pas de spectre reconstruit, donc pas de résonance métallique. Les consonnes sourdes gardent leur
// rythme et ne changent que de timbre.
//
// Les deux réglages dérivent lentement au hasard, autour d'un point tiré à chaque appel : appliquer le
// changement inverse ne rend pas exactement la voix d'origine. Ce n'est PAS un anonymat : le débit, l'accent,
// les tournures et les outils de police scientifique restent.
//
// Aucun import : ce fichier est chargé tel quel dans le fil audio, et comme module pour l'essai du micro.

const RATE = 48000;
/** Retard ajouté : 24 ms. */
export const VOICE_LATENCY = 1152;
const SIZE = 8192;
const MASK = SIZE - 1;
const HOP = 240;
const DEC = 4;
const LAG_MIN = 30; // 400 Hz, à 12 kHz
const LAG_MAX = 171; // 70 Hz
const WIN = 200;
/** Période de découpe des sons sans hauteur (souffle, consonnes). */
const FLAT = 288;
const NEUTRAL_HZ = 160;

const PRESETS = { low: [0.8, 0.87], high: [1.3, 1.15], neutral: [1, 1] };
const clamp = (x, a, b) => Math.min(b, Math.max(a, x));

export class VoiceShift {
  /** random : tirage entre 0 et 1, remplaçable dans les essais. */
  constructor(mode, random = Math.random) {
    this.random = random;
    this.x = new Float32Array(SIZE);
    this.low = new Float32Array(SIZE); // filtré et réduit à 12 kHz
    this.y = new Float32Array(SIZE);
    this.w = new Float32Array(SIZE);
    this.t = SIZE; // échantillons reçus
    this.lt = SIZE / DEC;
    this.acc = 0;
    this.lp = [0, 0, 0];
    this.next = this.t + HOP;
    this.period = FLAT;
    this.voiced = false;
    this.marks = [{ at: this.t - VOICE_LATENCY, period: FLAT, voiced: false }];
    this.c = this.t - VOICE_LATENCY;
    this.meanLog = Math.log(NEUTRAL_HZ);
    this.heard = 0;
    this.offset = [this.spread(), this.spread()];
    // Neutre : le timbre s'éloigne toujours nettement du vrai, jamais d'autant d'un appel à l'autre.
    this.side = this.random() < 0.5 ? -1 : 1;
    this.tilt = 0.11 + 0.05 * this.random();
    this.drift = [0, 0];
    this.aim = [0, 0];
    this.mode = "neutral";
    this.setMode(mode);
    [this.pitch, this.formant] = this.goal();
  }

  spread() {
    return this.random() * 2 - 1;
  }

  setMode(mode) {
    if (PRESETS[mode]) this.mode = mode;
  }

  /** Réglages visés en ce moment : [hauteur, timbre]. */
  goal() {
    let [p, f] = PRESETS[this.mode];
    if (this.mode === "neutral") {
      // Même hauteur moyenne pour tout le monde, et une mélodie de phrase à moitié aplatie.
      const mean = Math.exp(this.meanLog);
      const now = this.voiced ? RATE / this.period : mean;
      p = (NEUTRAL_HZ / mean) * Math.sqrt(mean / now);
      // Voix grave : timbre remonté, voix aiguë : timbre descendu, comme la hauteur.
      if (Math.abs(mean / NEUTRAL_HZ - 1) > 0.08) this.side = mean < NEUTRAL_HZ ? 1 : -1;
      f = 1 + this.side * this.tilt;
    }
    return [clamp(p * (1 + 0.04 * this.offset[0] + 0.035 * this.drift[0]), 0.55, 1.8), clamp(f * (1 + 0.04 * this.offset[1] + 0.02 * this.drift[1]), 0.8, 1.25)];
  }

  process(input, output) {
    const n = output.length;
    for (let i = 0; i < n; i++) {
      const s = input ? input[i] : 0;
      this.x[this.t & MASK] = s;
      // Passe-bas à ~900 Hz avant de réduire : la hauteur se lit dans le bas de la voix.
      this.lp[0] += (s - this.lp[0]) * 0.11;
      this.lp[1] += (this.lp[0] - this.lp[1]) * 0.11;
      this.lp[2] += (this.lp[1] - this.lp[2]) * 0.11;
      if (++this.acc === DEC) {
        this.acc = 0;
        this.low[this.lt++ & MASK] = this.lp[2];
      }
      if (++this.t === this.next) {
        this.next += HOP;
        this.analyse();
      }
    }
    const from = this.t - n - VOICE_LATENCY;
    this.synth(from + n);
    for (let i = 0; i < n; i++) {
      const k = (from + i) & MASK;
      output[i] = this.w[k] > 0.05 ? this.y[k] / this.w[k] : this.y[k] * 20;
      this.y[k] = this.w[k] = 0;
    }
  }

  /** Toutes les 5 ms : hauteur de la voix, puis un repère par période. */
  analyse() {
    const { low, lt } = this;
    const r = new Float32Array(LAG_MAX + 2);
    const start = lt - WIN;
    let e0 = 1e-9;
    for (let i = start; i < lt; i++) e0 += low[i & MASK] ** 2;
    let best = 0;
    let lag = 0;
    if (e0 / WIN > 1e-7) {
      let e1 = 1e-9;
      for (let i = start - LAG_MIN + 1; i < lt - LAG_MIN + 1; i++) e1 += low[i & MASK] ** 2;
      for (let l = LAG_MIN; l <= LAG_MAX; l++) {
        e1 += low[(start - l) & MASK] ** 2 - low[(lt - l) & MASK] ** 2;
        let c = 0;
        for (let i = start; i < lt; i++) c += low[i & MASK] * low[(i - l) & MASK];
        r[l] = c / Math.sqrt(e0 * Math.max(e1, 1e-9));
        // Un peu d'avance à la hauteur précédente et aux périodes courtes : évite les sauts d'octave.
        const near = this.voiced && Math.abs(l * DEC - this.period) < this.period * 0.15 ? 0.06 : 0;
        const score = r[l] + near - l * 0.0004;
        if (l > LAG_MIN && score > best) {
          best = score;
          lag = l;
        }
      }
      // Le sommet peut être un multiple de la vraie période.
      for (const k of [3, 2]) {
        const l = Math.round(lag / k);
        if (l < LAG_MIN + 1) continue;
        for (let j = l - 1; j <= l + 1; j++)
          if (r[j] > 0.9 * r[lag] && r[j] >= r[j - 1] && r[j] >= r[j + 1]) {
            lag = j;
            break;
          }
      }
    }
    this.voiced = lag > 0 && r[lag] > (this.voiced ? 0.45 : 0.6);
    if (this.voiced) {
      const [a, b, c] = [r[lag - 1], r[lag], r[lag + 1]];
      const d = a - 2 * b + c;
      this.period = clamp((lag + (d < 0 ? clamp((a - c) / (2 * d), -0.5, 0.5) : 0)) * DEC, 120, 686);
      // Hauteur moyenne de la personne : vite au début, puis très lentement.
      this.heard++;
      this.meanLog += (Math.log(RATE / this.period) - this.meanLog) * Math.max(0.002, 1 / (this.heard + 4));
    } else this.period = FLAT;

    for (let i = 0; i < 2; i++) {
      if (this.random() < 0.008) this.aim[i] = this.spread(); // un nouveau cap toutes les ~0,6 s
      this.drift[i] += (this.aim[i] - this.drift[i]) * 0.012;
    }
    const [p, f] = this.goal();
    this.pitch += (p - this.pitch) * 0.2;
    this.formant += (f - this.formant) * 0.08;
    this.place();
  }

  /** Repères : un par période, toujours au même endroit de la période. */
  place() {
    for (;;) {
      const m = this.marks[this.marks.length - 1];
      const T = this.period;
      if (m.at + T * 1.25 + 60 > this.t) return;
      let at = m.at + T;
      if (this.voiced) at = m.voiced ? this.align(m.at, T) : this.peak(m.at + T * 0.5, T);
      this.marks.push({ at, period: T, voiced: this.voiced });
      if (this.marks.length > 64) this.marks.splice(0, 32);
    }
  }

  /** Instant le plus fort d'une période : le grain y est centré. */
  peak(from, T) {
    let top = -1;
    let at = from;
    for (let i = Math.round(from); i < from + T; i++) {
      let e = 0;
      for (let j = -12; j <= 12; j += 4) e += Math.abs(this.x[(i + j) & MASK]);
      if (e > top) {
        top = e;
        at = i;
      }
    }
    return at;
  }

  /** Position qui ressemble le plus au repère précédent, à une période près. */
  align(prev, T) {
    const { x } = this;
    const p = Math.round(prev);
    const half = Math.min(200, Math.round(T * 0.45));
    const like = (d, step) => {
      let c = 0;
      let e = 1e-9;
      for (let i = -half; i <= half; i += step) {
        const v = x[(p + d + i) & MASK];
        c += x[(p + i) & MASK] * v;
        e += v * v;
      }
      return c / Math.sqrt(e);
    };
    const span = Math.min(Math.round(T * 0.12), this.t - p - Math.ceil(T) - half - 8);
    const mid = Math.round(T);
    let best = -Infinity;
    let d = mid;
    for (let k = -span; k <= span; k += 3) {
      const s = like(mid + k, 3);
      if (s > best) {
        best = s;
        d = mid + k;
      }
    }
    best = -Infinity;
    const c = d;
    for (let k = -2; k <= 2; k++) {
      const s = like(c + k, 1);
      if (s > best) {
        best = s;
        d = c + k;
      }
    }
    return p + d;
  }

  /** Pose les grains dont le début tombe avant `end`. */
  synth(end) {
    const { x, y, w } = this;
    let k = this.marks.length - 1;
    for (;;) {
      while (k > 0 && this.marks[k].at > this.c) k--;
      while (k < this.marks.length - 1 && this.marks[k + 1].at <= this.c) k++;
      const m = this.marks[k];
      const f = this.formant;
      const half = Math.min(m.voiced ? m.period : FLAT, (VOICE_LATENCY - 4) / (1 + f));
      if (this.c - half >= end) return;
      const c0 = Math.ceil(this.c - half);
      const c1 = Math.floor(this.c + half);
      for (let o = c0; o <= c1; o++) {
        const i = o - this.c;
        const g = 0.5 + 0.5 * Math.cos((Math.PI * i) / half);
        const at = m.at + i * f;
        const b = Math.floor(at);
        const q = at - b;
        const p0 = x[(b - 1) & MASK];
        const p1 = x[b & MASK];
        const p2 = x[(b + 1) & MASK];
        const p3 = x[(b + 2) & MASK];
        const v = p1 + 0.5 * q * (p2 - p0 + q * (2 * p0 - 5 * p1 + 4 * p2 - p3 + q * (3 * (p1 - p2) + p3 - p0)));
        y[o & MASK] += v * g;
        w[o & MASK] += g;
      }
      // L'écart réel entre deux repères : les grains voisins restent en phase jusque dans les aigus.
      const step = k < this.marks.length - 1 ? this.marks[k + 1].at - m.at : m.period;
      this.c += m.voiced ? step / this.pitch : step;
    }
  }
}

if (typeof registerProcessor === "function")
  registerProcessor(
    "declined-voice",
    class extends AudioWorkletProcessor {
      constructor(o) {
        super();
        this.shift = new VoiceShift(o.processorOptions.mode);
        this.port.onmessage = (e) => (e.data === "stop" ? (this.shift = null) : this.shift?.setMode(e.data));
      }
      process(inputs, outputs) {
        if (!this.shift) return false;
        this.shift.process(inputs[0][0], outputs[0][0]);
        return true;
      }
    },
  );
