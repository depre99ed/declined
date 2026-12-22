// Suppression de bruit dans le fil audio : regroupe les blocs de 128 en trames de 480 pour le moteur WebAssembly.
// Rien n'est alloué après la création. Le moteur arrive déjà prêt : une copie de sa mémoire, faite hors du fil audio.
const HOP = 480;
/** Avance nécessaire pour que des blocs de 128 ne manquent jamais de sons : 480 - pgcd(128, 480). */
const LEAD = 448;
const RING = 1024; // puissance de 2
const FADE = 1 / 1440; // 30 ms
/** Trames jouées dans le vide avant de faire entendre le moteur : son retard, plus le temps de s'installer. */
const SETTLE = 12;
/** Charge moyenne au-delà de laquelle on allège, puis on renonce (part du temps réel, sur 2 s). */
const HEAVY = 0.35;
const TOO_HEAVY = 0.6;
/** Filtre classique de secours, presque gratuit. */
const LIGHT = 3;

class DeclinedDenoise extends AudioWorkletProcessor {
  constructor(o) {
    super();
    const { module, memory, input, output, mode, forceLoad } = o.processorOptions;
    const w = new WebAssembly.Instance(module, {}).exports;
    const missing = memory.byteLength - w.memory.buffer.byteLength;
    if (missing > 0) w.memory.grow(missing / 65536);
    new Uint8Array(w.memory.buffer).set(new Uint8Array(memory));
    this.w = w;
    this.in = new Float32Array(w.memory.buffer, input, HOP);
    this.out = new Float32Array(w.memory.buffer, output, HOP);
    this.ring = new Float32Array(RING);
    this.forceLoad = forceLoad ?? 0; // essais : charge simulée
    this.mode = 0; // 0 : aucune ; 1 : standard ; 2 : forte
    this.light = false;
    this.alive = true;
    this.mix = 0; // 0 : son direct ; 1 : son nettoyé
    this.idle();
    this.set(mode);
    this.port.onmessage = ({ data }) => {
      if (data === "stop") this.alive = false;
      else this.set(data);
    };
  }

  /** Remet le moteur et les files à zéro. */
  idle() {
    this.n = 0;
    this.read = 0;
    this.write = LEAD;
    this.ring.fill(0);
    this.frames = 0;
    this.spent = 0;
    this.counted = 0;
    this.fresh = true;
  }

  set(mode) {
    if (mode === this.mode) return;
    this.mode = mode;
    this.light = false;
    if (mode) this.w.set_mode(mode, this.fresh ? 1 : 0);
  }

  frame() {
    const t = Date.now();
    this.w.process();
    this.spent += Date.now() - t;
    const { out, ring } = this;
    // Une valeur illisible contaminerait tout le reste de l'appel.
    if (!Number.isFinite(out[0] + out[HOP - 1])) throw new Error("le moteur a rendu un son invalide");
    for (let i = 0; i < HOP; i++) ring[(this.write + i) & (RING - 1)] = out[i];
    this.write = (this.write + HOP) & (RING - 1);
    this.frames++;
    // L'horloge compte en millisecondes entières : la moyenne sur 2 s, elle, est juste.
    if (++this.counted < 200) return;
    const load = this.forceLoad || this.spent / (this.counted * 10);
    this.spent = this.counted = 0;
    if (load > TOO_HEAVY && this.light) throw new Error("processeur trop chargé");
    if (load > HEAVY && !this.light) {
      this.light = true;
      this.w.set_mode(LIGHT, 0);
      this.port.postMessage({ light: load });
    }
  }

  process(inputs, outputs) {
    const y = outputs[0][0];
    const x = inputs[0][0];
    if (!this.alive) return false;
    if (!this.w || (!this.mode && this.mix === 0)) {
      if (x) y.set(x);
      if (this.w && !this.fresh) {
        this.w.reset();
        this.idle();
      }
      return true;
    }
    try {
      this.fresh = false;
      const n = y.length;
      for (let i = 0; i < n; i++) {
        this.in[this.n++] = x ? x[i] : 0;
        if (this.n === HOP) {
          this.n = 0;
          this.frame();
        }
      }
      const to = this.mode && this.frames >= SETTLE ? 1 : 0;
      for (let i = 0; i < n; i++) {
        this.mix = to ? Math.min(1, this.mix + FADE) : Math.max(0, this.mix - FADE);
        const wet = this.ring[(this.read + i) & (RING - 1)];
        y[i] = wet * this.mix + (x ? x[i] : 0) * (1 - this.mix);
      }
      this.read = (this.read + n) & (RING - 1);
    } catch (e) {
      // Le son brut continue de passer ; l'appli est prévenue une seule fois.
      this.w = null;
      if (x) y.set(x);
      this.port.postMessage({ error: String(e?.message ?? e) });
    }
    return true;
  }
}

registerProcessor("declined-denoise", DeclinedDenoise);

/** Enregistreur du test du micro : envoie le son brut au fil principal, par paquets de 100 ms. En mémoire seulement. */
class DeclinedTap extends AudioWorkletProcessor {
  constructor() {
    super();
    this.alive = true;
    this.buf = new Float32Array(4800);
    this.n = 0;
    this.port.onmessage = () => (this.alive = false);
  }
  process(inputs) {
    const x = inputs[0][0];
    if (!this.alive) return false;
    if (!x) return true;
    for (let i = 0; i < x.length; i++) {
      this.buf[this.n++] = x[i];
      if (this.n === this.buf.length) {
        this.port.postMessage(this.buf);
        this.n = 0;
      }
    }
    return true;
  }
}

registerProcessor("declined-tap", DeclinedTap);
