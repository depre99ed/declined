// Modification de la voix, en direct et sur ce PC. Deux méthodes.
//
// « Très grave », « grave », « aiguë », « très aiguë » (PSOLA) : on repère chaque période de la voix, on en
// découpe un grain, et on repose ces grains plus ou moins serrés (hauteur) après les avoir étirés ou
// comprimés (timbre). Le son reste celui d'une voix, mais le changement se défait en grande partie en
// transposant dans l'autre sens.
//
// « Reportage » (vocodeur) : rien du son d'origine n'est rejoué. On n'en garde, toutes les 5 ms, que la
// puissance dans 21 larges bandes et un « voisé ou non ». De ces bandes, on retire le timbre moyen de la
// personne et les détails (10 coefficients), puis on les pose sur un timbre commun ; l'écart de force entre
// les sons est réduit. La voix émise est fabriquée à neuf : impulsions à une hauteur qui ne suit pas la
// tienne, mêlées de bruit, filtrées par cette forme grossière et déplacée. La mélodie, le grain et le
// souffle d'origine ne sont plus dans le signal.
//
// Ce n'est PAS un anonymat : les mots, l'accent, le débit et les tournures restent, et un logiciel spécialisé
// peut encore chercher à les rapprocher.
//
// Aucun import : ce fichier est chargé tel quel dans le fil audio, et comme module pour l'essai du micro.

const RATE = 48000;
/** Retard ajouté, le même dans tous les modes : 24 ms. */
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
/** Repères gardés (puissance de deux). */
const MARKS = 64;
/** Périodes cherchées pour « voisé ou non » (Reportage) : de 80 à 400 Hz. */
const LAG_LOW = 120;
const LAG_HIGH = 600;

/** [hauteur, timbre] : deux crans nets de chaque côté. */
const PRESETS = { very_low: [0.63, 0.78], low: [0.8, 0.9], high: [1.28, 1.12], very_high: [1.68, 1.28] };
const clamp = (x, a, b) => Math.min(b, Math.max(a, x));

class Psola {
  constructor(mode, random) {
    this.random = random;
    this.x = new Float32Array(SIZE);
    this.low = new Float32Array(SIZE); // filtré et réduit à 12 kHz
    this.y = new Float32Array(SIZE);
    this.w = new Float32Array(SIZE);
    this.r = new Float32Array(LAG_MAX + 2);
    this.t = SIZE; // échantillons reçus
    this.lt = SIZE / DEC;
    this.acc = 0;
    this.lp0 = this.lp1 = this.lp2 = 0;
    this.next = this.t + HOP;
    this.period = FLAT;
    this.voiced = false;
    // Repères, en anneau : position, période, voisé.
    this.at = new Float64Array(MARKS);
    this.per = new Float64Array(MARKS);
    this.voi = new Uint8Array(MARKS);
    this.head = 0; // dernier repère posé
    this.count = 1;
    this.at[0] = this.t - VOICE_LATENCY;
    this.per[0] = FLAT;
    this.c = this.t - VOICE_LATENCY;
    this.offset0 = random() * 2 - 1;
    this.offset1 = random() * 2 - 1;
    this.drift0 = this.drift1 = this.aim0 = this.aim1 = 0;
    this.base = PRESETS[mode];
    this.pitch = this.goalPitch();
    this.formant = this.goalFormant();
  }

  goalPitch() {
    return clamp(this.base[0] * (1 + 0.03 * this.offset0 + 0.025 * this.drift0), 0.55, 1.85);
  }
  goalFormant() {
    return clamp(this.base[1] * (1 + 0.025 * this.offset1 + 0.015 * this.drift1), 0.74, 1.34);
  }

  process(input, output) {
    const n = output.length;
    for (let i = 0; i < n; i++) {
      const s = input ? input[i] || 0 : 0; // jamais de NaN dans la mémoire
      this.x[this.t & MASK] = s;
      // Passe-bas à ~900 Hz avant de réduire : la hauteur se lit dans le bas de la voix.
      this.lp0 += (s - this.lp0) * 0.11;
      this.lp1 += (this.lp0 - this.lp1) * 0.11;
      this.lp2 += (this.lp1 - this.lp2) * 0.11;
      if (++this.acc === DEC) {
        this.acc = 0;
        this.low[this.lt++ & MASK] = this.lp2;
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
    const { low, lt, r } = this;
    r.fill(0);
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
      for (let k = 3; k >= 2; k--) {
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
      const a = r[lag - 1];
      const b = r[lag];
      const c = r[lag + 1];
      const d = a - 2 * b + c;
      this.period = clamp((lag + (d < 0 ? clamp((a - c) / (2 * d), -0.5, 0.5) : 0)) * DEC, 120, 686);
    } else this.period = FLAT;

    // Un nouveau cap toutes les ~0,6 s.
    if (this.random() < 0.008) this.aim0 = this.random() * 2 - 1;
    if (this.random() < 0.008) this.aim1 = this.random() * 2 - 1;
    this.drift0 += (this.aim0 - this.drift0) * 0.012;
    this.drift1 += (this.aim1 - this.drift1) * 0.012;
    this.pitch += (this.goalPitch() - this.pitch) * 0.2;
    this.formant += (this.goalFormant() - this.formant) * 0.08;
    this.place();
  }

  /** Repères : un par période, toujours au même endroit de la période. */
  place() {
    for (;;) {
      const last = this.head;
      const prev = this.at[last];
      const T = this.period;
      if (prev + T * 1.25 + 60 > this.t) return;
      let at = prev + T;
      if (this.voiced) at = this.voi[last] ? this.align(prev, T) : this.peak(prev + T * 0.5, T);
      this.head = (last + 1) & (MARKS - 1);
      this.at[this.head] = at;
      this.per[this.head] = T;
      this.voi[this.head] = this.voiced ? 1 : 0;
      if (this.count < MARKS) this.count++;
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

  /** Ressemblance entre le signal autour de `p` et `d` échantillons plus loin. */
  like(p, d, half, step) {
    const { x } = this;
    let c = 0;
    let e = 1e-9;
    for (let i = -half; i <= half; i += step) {
      const v = x[(p + d + i) & MASK];
      c += x[(p + i) & MASK] * v;
      e += v * v;
    }
    return c / Math.sqrt(e);
  }

  /** Position qui ressemble le plus au repère précédent, à une période près. */
  align(prev, T) {
    const p = Math.round(prev);
    const half = Math.min(200, Math.round(T * 0.45));
    const span = Math.min(Math.round(T * 0.12), this.t - p - Math.ceil(T) - half - 8);
    const mid = Math.round(T);
    let best = -Infinity;
    let d = mid;
    for (let k = -span; k <= span; k += 3) {
      const s = this.like(p, mid + k, half, 3);
      if (s > best) {
        best = s;
        d = mid + k;
      }
    }
    best = -Infinity;
    const c = d;
    for (let k = -2; k <= 2; k++) {
      const s = this.like(p, c + k, half, 1);
      if (s > best) {
        best = s;
        d = c + k;
      }
    }
    return p + d;
  }

  /** Pose les grains dont le début tombe avant `end`. */
  synth(end) {
    const { x, y, w, at: marks } = this;
    const LAST = MARKS - 1;
    let back = 0; // nombre de repères depuis le dernier
    for (;;) {
      while (back < this.count - 1 && marks[(this.head - back) & LAST] > this.c) back++;
      while (back > 0 && marks[(this.head - back + 1) & LAST] <= this.c) back--;
      const k = (this.head - back) & LAST;
      const voiced = this.voi[k];
      const f = this.formant;
      const half = Math.min(voiced ? this.per[k] : FLAT, (VOICE_LATENCY - 4) / (1 + f));
      if (this.c - half >= end) return;
      const c0 = Math.ceil(this.c - half);
      const c1 = Math.floor(this.c + half);
      for (let o = c0; o <= c1; o++) {
        const i = o - this.c;
        const g = 0.5 + 0.5 * Math.cos((Math.PI * i) / half);
        const at = marks[k] + i * f;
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
      const step = back > 0 ? marks[(k + 1) & LAST] - marks[k] : this.per[k];
      this.c += voiced ? step / this.pitch : step;
    }
  }
}

// ---------- « Reportage » ----------

const N = 1024; // fenêtre d'analyse et de synthèse : 21 ms
const STEP = 256;
const BINS = N / 2 + 1;
const BIN_HZ = RATE / N;
/** Centres des bandes (Hz). Assez larges pour que la hauteur de la voix n'y soit pas lisible. */
const BANDS = [200, 350, 500, 650, 800, 950, 1150, 1350, 1600, 1850, 2150, 2500, 2900, 3350, 3900, 4500, 5300, 6300, 7500, 9000, 11000];
/** Spectre moyen de la parole, en dB par bande : le timbre propre à la personne est ramené vers lui. */
const AVERAGE_DB = [0, 1, 1, -1, -4, -6, -8, -9, -11, -12, -13, -14, -16, -18, -19, -21, -23, -24, -26, -29, -32];
/** Fréquences (Hz) où le timbre est déplacé, chacune de sa propre quantité. */
const KNOTS = [0, 500, 1500, 3000, 6000, RATE / 2];
const NB = BANDS.length;
/** Détail gardé de l'enveloppe : moins, et les mots se perdent ; plus, et la personne se reconnaît mieux. */
const SHAPE = 10;
const GENERIC = AVERAGE_DB.map((d) => (d * Math.LN10) / 10);
const GENERIC_MEAN = GENERIC.reduce((a, b) => a + b) / NB;

class Report {
  constructor(random) {
    this.x = new Float32Array(SIZE);
    this.pulses = new Float32Array(SIZE);
    this.hiss = new Float32Array(SIZE);
    this.y = new Float32Array(SIZE);
    this.t = SIZE;
    this.next = this.t + STEP;

    this.win = Float32Array.from({ length: N }, (_, i) => 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / N));
    this.cos = Float32Array.from({ length: N / 2 }, (_, i) => Math.cos((2 * Math.PI * i) / N));
    this.sin = Float32Array.from({ length: N / 2 }, (_, i) => Math.sin((2 * Math.PI * i) / N));
    this.rev = new Uint16Array(N);
    for (let i = 1; i < N; i++) this.rev[i] = (this.rev[i >> 1] >> 1) | (i & 1 ? N / 2 : 0);
    // Autocorrélation de la fenêtre : corrige celle du signal pour juger la périodicité.
    this.winAc = new Float32Array(LAG_HIGH + 1);
    for (let l = 0; l <= LAG_HIGH; l++) for (let i = l; i < N; i++) this.winAc[l] += this.win[i] * this.win[i - l];

    this.re = new Float32Array(N);
    this.im = new Float32Array(N);
    this.ere = new Float32Array(N);
    this.eim = new Float32Array(N);
    this.power = new Float32Array(BINS);
    this.sum = new Float64Array(BINS + 1); // cumul de la puissance
    this.smooth = new Float32Array(BINS);
    this.env = new Float32Array(BINS); // puissance voulue, bin par bin
    this.band = new Float32Array(NB);
    this.shaped = new Float32Array(NB);
    this.speaker = Float32Array.from(GENERIC); // spectre moyen de la personne, appris en parlant
    this.heard = 0;
    this.level = 0; // force habituelle de sa voix (logarithme)
    this.cosines = Float32Array.from({ length: SHAPE * NB }, (_, i) => Math.cos((Math.PI * Math.floor(i / NB) * ((i % NB) + 0.5)) / NB));
    this.coef = new Float32Array(SHAPE);

    // Bandes triangulaires : pour chaque bin, la bande du dessous et sa part dans celle du dessus.
    this.lower = new Uint8Array(BINS);
    this.share = new Float32Array(BINS);
    this.weight = new Float32Array(NB);
    for (let k = 0; k < BINS; k++) {
      const f = k * BIN_HZ;
      let b = 0;
      while (b < NB - 2 && f >= BANDS[b + 1]) b++;
      this.lower[k] = b;
      this.share[k] = clamp((f - BANDS[b]) / (BANDS[b + 1] - BANDS[b]), 0, 1);
      if (f >= 90 && f <= 13000) {
        this.weight[b] += 1 - this.share[k];
        this.weight[b + 1] += this.share[k];
      }
    }

    // Tirages de cet appel : ce qui le distingue d'un autre.
    let seed = (Math.floor(random() * 0xffffffff) ^ 0x9e3779b9) >>> 0 || 1;
    this.noise = () => {
      seed ^= seed << 13;
      seed ^= seed >>> 17;
      seed ^= seed << 5;
      return (seed >>> 0) / 0x100000000;
    };
    const side = random() < 0.5 ? -1 : 1;
    const amount = (a, b) => a + (b - a) * random();
    // Les trois zones du timbre bougent en sens contraires : aucune transposition ne les remet toutes en place.
    this.move = Float32Array.of(1 + side * amount(0.07, 0.12), 1 - side * amount(0.06, 0.1), 1 + side * amount(0.03, 0.08));
    this.base = amount(108, 142); // hauteur fabriquée (Hz), sans rapport avec la vraie
    this.tilt = amount(-1, 1);
    this.drift = new Float32Array(5); // hauteur, trois zones, pente
    this.aim = new Float32Array(5);
    this.knotOut = Float32Array.from(KNOTS);
    this.knotIn = Float32Array.from(KNOTS);
    this.voicing = 0;
    this.voiced = 0; // voisé ou non, sans les degrés (le souffle d'une voix est un indice)
    this.gate = 0;
    this.phase = 0;
    this.f0 = this.base;
    // Deux filtres passe-tout : les impulsions sont étalées (moins de bourdonnement), spectre intact.
    this.ap1 = new Float32Array(23);
    this.ap2 = new Float32Array(57);
    this.i1 = this.i2 = 0;
  }

  process(input, output) {
    const { x, y, pulses, hiss, ap1, ap2 } = this;
    for (let i = 0; i < output.length; i++) {
      x[this.t & MASK] = input ? input[i] || 0 : 0;

      // Source neuve, de puissance 1 : impulsions d'un côté, bruit de l'autre.
      let p = 0;
      this.phase += this.f0 / RATE;
      if (this.phase >= 1) {
        this.phase -= 1;
        p = Math.sqrt(RATE / this.f0);
      }
      const d1 = ap1[this.i1];
      const v1 = p - 0.55 * d1;
      ap1[this.i1] = v1;
      p = d1 + 0.55 * v1;
      this.i1 = (this.i1 + 1) % ap1.length;
      const d2 = ap2[this.i2];
      const v2 = p - 0.45 * d2;
      ap2[this.i2] = v2;
      this.i2 = (this.i2 + 1) % ap2.length;
      pulses[this.t & MASK] = d2 + 0.45 * v2;
      hiss[this.t & MASK] = (this.noise() - 0.5) * 3.464;

      const out = (this.t - VOICE_LATENCY) & MASK;
      output[i] = y[out];
      y[out] = 0;
      if (++this.t === this.next) {
        this.next += STEP;
        this.frame();
      }
    }
  }

  /** Transformée de Fourier sur place (N points). */
  fft(re, im) {
    const { rev, cos, sin } = this;
    for (let i = 0; i < N; i++) {
      const j = rev[i];
      if (j > i) {
        const a = re[i];
        re[i] = re[j];
        re[j] = a;
        const b = im[i];
        im[i] = im[j];
        im[j] = b;
      }
    }
    for (let size = 2; size <= N; size *= 2) {
      const half = size / 2;
      const stride = N / size;
      for (let start = 0; start < N; start += size)
        for (let j = 0; j < half; j++) {
          const a = start + j;
          const b = a + half;
          const c = cos[j * stride];
          const s = sin[j * stride];
          const tr = re[b] * c + im[b] * s;
          const ti = im[b] * c - re[b] * s;
          re[b] = re[a] - tr;
          im[b] = im[a] - ti;
          re[a] += tr;
          im[a] += ti;
        }
    }
  }

  /** Toutes les 5 ms : lit l'enveloppe des 21 dernières millisecondes et la rejoue sur la source neuve. */
  frame() {
    const { re, im, win, x, power } = this;
    const from = this.t - N;
    let energy = 0;
    for (let i = 0; i < N; i++) {
      const v = x[(from + i) & MASK] * win[i];
      re[i] = v;
      im[i] = 0;
      energy += v * v;
    }
    this.wander();
    const rms = Math.sqrt(energy / (N * 0.375));
    // Sous -64 dB : silence. Le souffle de la pièce n'est pas refabriqué.
    const open = clamp((rms - 0.0006) / 0.0012, 0, 1);
    this.gate += (open - this.gate) * (open > this.gate ? 0.8 : 0.3);
    if (this.gate < 0.001) return;
    this.fft(re, im);
    for (let k = 0; k < BINS; k++) power[k] = re[k] * re[k] + im[k] * im[k];
    const f0 = this.periodicity();
    this.envelope(f0, rms);
    this.say();
  }

  /** Voisé ou non. Renvoie la hauteur entendue (0 sinon) : elle sert à l'effacer de l'enveloppe, jamais à la reproduire. */
  periodicity() {
    const { re, im, power, winAc } = this;
    const top = Math.round(1000 / BIN_HZ);
    re.fill(0);
    im.fill(0);
    for (let k = 2; k <= top; k++) re[k] = re[N - k] = power[k];
    this.fft(re, im);
    let best = 0;
    let lag = 0;
    if (re[0] > 0)
      for (let l = LAG_LOW; l < LAG_HIGH; l++) {
        if (re[l] < re[l - 1] || re[l] < re[l + 1]) continue;
        const r = (re[l] / re[0]) * (winAc[0] / winAc[l]);
        // Préférence aux périodes courtes : évite de prendre le double de la vraie.
        if (r > best * 1.08) {
          best = r;
          lag = l;
        }
      }
    const v = clamp((best - 0.3) / 0.35, 0, 1);
    this.voicing += (v - this.voicing) * 0.6;
    if (best < 0.5) return 0;
    return RATE / lag;
  }

  /** La puissance voulue à chaque fréquence : grossière, ramenée vers un timbre moyen, puis déplacée. */
  envelope(f0, rms) {
    const { power, sum, smooth, band, shaped, speaker, env, lower, share, weight } = this;
    // Lissage sur la largeur d'un écart entre harmoniques : il efface exactement leur dessin.
    for (let k = 0; k < BINS; k++) sum[k + 1] = sum[k] + power[k];
    const half = (f0 ? clamp(f0, 80, 420) : 200) / BIN_HZ / 2;
    for (let k = 0; k < BINS; k++) {
      // Aux bords, le spectre se replie.
      const a = k + 0.5 - half;
      const b = Math.min(BINS, k + 0.5 + half);
      smooth[k] = Math.max(0, this.upTo(b) - (a < 0 ? -this.upTo(-a) : this.upTo(a))) / (b - a);
    }
    band.fill(0);
    let total = 1e-12;
    for (let k = 2; k <= 277; k++) {
      const b = lower[k];
      band[b] += smooth[k] * (1 - share[k]);
      band[b + 1] += smooth[k] * share[k];
      total += power[k];
    }
    for (let b = 0; b < NB; b++) band[b] = Math.log(band[b] / weight[b] + 1e-12);

    let level = 0;
    for (let b = 0; b < NB; b++) level += band[b] / NB;
    // Un creux très profond ne dit rien du son : il est borné, pour ne pas fausser les moyennes.
    for (let b = 0; b < NB; b++) band[b] = Math.max(band[b], level - 8);
    // Le timbre moyen de la personne s'apprend en une ou deux secondes de parole, puis suit lentement.
    const speaking = rms > 0.006;
    if (speaking) {
      this.heard++;
      const rate = Math.max(0.002, 1 / (this.heard + 15));
      for (let b = 0; b < NB; b++) speaker[b] += (band[b] - speaker[b]) * rate;
    }
    let mean = 0;
    for (let b = 0; b < NB; b++) mean += speaker[b] / NB;
    this.shape(level - mean);

    // Force resserrée : les sons faibles remontent (5 dB au plus), les forts descendent.
    const force = Math.log(total);
    if (speaking) this.level += (force - this.level) * Math.max(0.002, 1 / Math.min(this.heard, 500));
    if (this.heard) total = Math.exp(force + 0.4 * Math.min(this.level - force, 3));

    // Timbre déplacé : la fréquence `f` émise reprend l'enveloppe de la fréquence `g` entendue.
    const { knotIn, knotOut, move, drift } = this;
    for (let i = 1; i <= 4; i++) {
      const z = Math.min(i - 1, 2);
      knotOut[i] = KNOTS[i] * (move[z] + 0.04 * drift[1 + z]);
      knotIn[i] = KNOTS[i];
    }
    let out = 1e-12;
    let n = 1;
    for (let k = 2; k < BINS; k++) {
      const f = k * BIN_HZ;
      if (f > 13000) {
        env[k] = 0;
        continue;
      }
      while (n < knotOut.length - 1 && f > knotOut[n]) n++;
      const g = knotIn[n - 1] + ((f - knotOut[n - 1]) / (knotOut[n] - knotOut[n - 1])) * (knotIn[n] - knotIn[n - 1]);
      const at = clamp(g / BIN_HZ, 0, BINS - 1.001);
      const j = at | 0;
      const lo = lower[j];
      const hi = lower[j + 1];
      const a = shaped[lo] + share[j] * (shaped[lo + 1] - shaped[lo]);
      const b = shaped[hi] + share[j + 1] * (shaped[hi + 1] - shaped[hi]);
      let e = Math.exp(a + (at - j) * (b - a));
      if (g < 120) e *= g / 120;
      env[k] = e;
      if (k <= 277) out += e;
    }
    // Même force qu'à l'entrée (jusqu'à 13 kHz).
    const gain = clamp(total / out, 0.05, 20);
    env[0] = env[1] = 0;
    for (let k = 2; k < BINS; k++) env[k] *= gain;
  }

  /** La forme du son du moment, sans le timbre de la personne ni les détails, posée sur un timbre commun. */
  shape(offset) {
    const { band, shaped, speaker, cosines, coef } = this;
    for (let b = 0; b < NB; b++) shaped[b] = band[b] - speaker[b] - offset;
    for (let k = 0; k < SHAPE; k++) {
      let s = 0;
      for (let b = 0; b < NB; b++) s += shaped[b] * cosines[k * NB + b];
      coef[k] = (s * (k ? 2 : 1)) / NB;
    }
    const tilt = this.tilt + 0.6 * this.drift[4];
    let mean = 0;
    for (let b = 0; b < NB; b++) mean += speaker[b] / NB;
    for (let b = 0; b < NB; b++) {
      let s = 0;
      for (let k = 0; k < SHAPE; k++) s += coef[k] * cosines[k * NB + b];
      shaped[b] = mean + offset + GENERIC[b] - GENERIC_MEAN + s + 0.25 * tilt * (b / NB - 0.5);
    }
  }

  /** Cumul de la puissance jusqu'à la position `p` (en bins, à virgule). */
  upTo(p) {
    const i = Math.min(BINS - 1, p | 0);
    return this.sum[i] + (p - i) * (this.sum[i + 1] - this.sum[i]);
  }

  /** Filtre la source neuve par l'enveloppe et l'ajoute à la sortie. */
  say() {
    const { re, im, ere, eim, env, win, pulses, hiss, y } = this;
    const from = this.t - N;
    // Les deux sources passent dans une seule transformée (réelle et imaginaire), puis on les sépare.
    for (let i = 0; i < N; i++) {
      ere[i] = pulses[(from + i) & MASK] * win[i];
      eim[i] = hiss[(from + i) & MASK] * win[i];
    }
    this.fft(ere, eim);
    this.voiced += ((this.voicing > 0.45 ? 1 : 0) - this.voiced) * 0.5;
    const voiced = this.voiced;
    const level = this.gate / Math.sqrt(N * 0.375);
    re.fill(0);
    im.fill(0);
    for (let k = 2; k < BINS - 1; k++) {
      const f = k * BIN_HZ;
      // Toujours un peu de bruit ; dans les aigus surtout du bruit, pour les « s » et les « ch ».
      const v = voiced * 0.88 * (f < 1800 ? 1 : f > 5000 ? 0.15 : 1 - (0.85 * (f - 1800)) / 3200);
      const a = Math.sqrt(v) * 0.5;
      const b = Math.sqrt(1 - v) * 0.5;
      const g = Math.sqrt(env[k]) * level;
      const sr = a * (ere[k] + ere[N - k]) + b * (eim[k] + eim[N - k]);
      const si = a * (eim[k] - eim[N - k]) + b * (ere[N - k] - ere[k]);
      re[k] = re[N - k] = g * sr;
      // Signe inversé : la transformée directe du conjugué donne l'inverse.
      im[k] = -g * si;
      im[N - k] = g * si;
    }
    this.fft(re, im);
    const scale = 1 / (N * 1.5);
    for (let i = 0; i < N; i++) y[(from + i) & MASK] += re[i] * win[i] * scale;
  }

  /** Petites variations tirées au hasard, qui changent lentement. */
  wander() {
    const { drift, aim } = this;
    for (let i = 0; i < 5; i++) {
      if (this.noise() < 0.008) aim[i] = this.noise() * 2 - 1;
      drift[i] += (aim[i] - drift[i]) * 0.012;
    }
    this.f0 = this.base * (1 + 0.07 * drift[0]) * (1 + 0.016 * (this.noise() - 0.5));
  }
}

/** Voix modifiée. Un changement de mode repart d'une mémoire vide : un court silence, jamais la voix claire. */
export class VoiceShift {
  /** random : tirage entre 0 et 1, remplaçable dans les essais. */
  constructor(mode, random = Math.random) {
    this.random = random;
    this.mode = "";
    this.setMode(mode);
  }

  setMode(mode) {
    // Valeur inconnue (ancienne « neutre » comprise) : le mode le plus masquant.
    const next = Object.hasOwn(PRESETS, mode) ? mode : "report";
    if (next === this.mode) return;
    this.mode = next;
    this.engine = next === "report" ? new Report(this.random) : new Psola(next, this.random);
  }

  /** Mono, 48 kHz. La sortie a VOICE_LATENCY échantillons de retard. */
  process(input, output) {
    this.engine.process(input, output);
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
