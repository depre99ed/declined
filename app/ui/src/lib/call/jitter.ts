// Tampon de gigue audio : remet les paquets dans l'ordre, choisit le retard de lecture (40 à 200 ms
// selon la gigue mesurée), décide quand une perte est définitive. Module pur, testé hors navigateur.
//
// Principe : les trames qui se suivent sont transmises tout de suite au décodeur ; c'est la file de
// lecture (worklet) qui porte le retard. Au début d'une prise de parole on y ajoute du silence
// pour que la première trame soit lue à « horodatage + transit minimal + retard visé ». En cours de
// phrase, le retard se corrige en retirant ou en doublant une période de la voix : la hauteur ne change pas.

export const FRAME_MS = 20;
export const MIN_DELAY = 40;
export const MAX_DELAY = 200;

/** Mesure la gigue : temps de transit relatif au plus rapide des paquets récents (~4 s). */
export class DelayEstimator {
  private transits: number[] = [];
  private i = 0;
  private count = 0;
  private lo: number;
  private hi: number;
  private margin: number;
  private window: number;
  /** Transit minimal récent (horloges différentes : sa valeur absolue n'a pas de sens). */
  base = 0;
  target: number;

  constructor(lo = MIN_DELAY, hi = MAX_DELAY, margin = 15, window = 200) {
    this.lo = lo;
    this.hi = hi;
    this.margin = margin;
    this.window = window;
    this.target = lo;
  }

  /** Attente la plus courte acceptée (ms) ; 0 : celle d'origine. */
  floor(ms: number) {
    this.lo = Math.min(this.hi, Math.max(MIN_DELAY, ms));
    this.target = Math.max(this.target, this.lo);
  }

  add(transit: number) {
    this.transits[this.i] = transit;
    this.i = (this.i + 1) % this.window;
    this.count++;
    if (this.count === 1 || transit < this.base) this.base = transit;
    if (this.count < 10 || this.count % 10 === 0) {
      const sorted = [...this.transits].sort((a, b) => a - b);
      this.base = sorted[0];
      const p = sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.98))] - this.base;
      const want = Math.min(this.hi, Math.max(this.lo, p + this.margin));
      // Monte tout de suite, redescend lentement.
      this.target = want > this.target ? want : this.target + (want - this.target) * 0.2;
    }
  }

  reset() {
    this.transits = [];
    this.i = this.count = 0;
    this.target = this.lo;
  }
}

export interface Packet {
  seq: number; // 16 bits
  ts: number; // ms, horloge de l'émetteur
  start: boolean;
  end: boolean;
  level: number;
  data: Uint8Array;
}

/** pace : 1 raccourcir la trame, -1 l'allonger (d'une période de voix, voir retime). */
export type JitterAction = { kind: "silence"; ms: number } | { kind: "frame"; packet: Packet; pace: -1 | 0 | 1; ms: number } | { kind: "conceal" };

/** Au-delà, on arrête de combler : la voix est considérée comme interrompue. */
const MAX_CONCEAL = 4;
/** Niveau de la file de lecture sous lequel un paquet manquant est déclaré perdu. */
const DEADLINE_MS = 22;

export class JitterBuffer {
  readonly delay = new DelayEstimator();
  readonly stats = { received: 0, lost: 0, late: 0, concealed: 0, skipped: 0 };
  /** Retard réel lissé entre le transit minimal et la lecture. */
  current = 0;
  private waiting = new Map<number, Packet>();
  private next = -1; // prochain numéro étendu attendu
  private lastExt = -1;
  private lastTs = 0;
  private talking = false;
  private concealed = 0;
  private lostExt = -1;

  private extend(seq: number): number {
    if (this.lastExt < 0) return seq + 0x10000;
    let ext = this.lastExt - (this.lastExt & 0xffff) + seq;
    if (ext - this.lastExt > 0x8000) ext -= 0x10000;
    else if (this.lastExt - ext > 0x8000) ext += 0x10000;
    return ext;
  }

  /** bufferedMs : son déjà prêt dans la file de lecture (décodage en cours compris). */
  push(p: Packet, now: number, bufferedMs: number, repeated = false): JitterAction[] {
    const ext = this.extend(p.seq);
    if (this.lastExt >= 0 && Math.abs(ext - this.lastExt) > 500) {
      // Long silence (les trames de remplissage prennent des numéros) : on garde le retard appris.
      // Autre horloge : la personne est repartie de zéro.
      if (this.talking || Math.abs(now - p.ts - this.delay.base) > 1000) this.reset();
      else {
        this.waiting.clear();
        this.next = this.lastExt = -1;
      }
      return this.push(p, now, bufferedMs, repeated);
    }
    if (!repeated) this.stats.received++;
    if (this.next >= 0 && ext < this.next) {
      if (!repeated) {
        this.stats.late++;
        this.delay.add(now - p.ts);
      } else if (ext === this.lostExt) {
        // La copie arrive juste trop tard : attendre un peu plus la prochaine fois.
        this.lostExt = -1;
        this.delay.add(now - p.ts);
      }
      return [];
    }
    // Une trame sauvée par sa copie compte avec l'heure de la copie : le retard s'adapte aux pertes.
    if (!repeated || (ext > this.next - 1 && !this.waiting.has(ext))) this.delay.add(now - p.ts);
    if (ext > this.lastExt) this.lastExt = ext;
    if (p.start && !this.talking && !this.waiting.size) this.next = ext;
    if (!this.waiting.has(ext)) this.waiting.set(ext, p);
    return this.drain(now, bufferedMs);
  }

  /** À appeler à chaque battement de la file de lecture (~10 ms). */
  tick(now: number, bufferedMs: number): JitterAction[] {
    if (!this.talking && !this.waiting.size) return [];
    const out: JitterAction[] = [];
    let buf = bufferedMs;
    while (buf < DEADLINE_MS) {
      if (this.waiting.size) {
        // Un paquet manque alors que la suite est là : il est perdu.
        const first = Math.min(...this.waiting.keys());
        const missing = first - this.next;
        if (missing > 0) {
          if (this.talking) this.stats.lost += missing > MAX_CONCEAL ? missing : 1;
          if (missing > MAX_CONCEAL || !this.talking) {
            this.next = first;
            this.talking = false;
          } else {
            this.lostExt = this.next++;
            this.lastTs += FRAME_MS;
            this.stats.concealed++;
            this.concealed++;
            out.push({ kind: "conceal" });
            buf += FRAME_MS;
          }
        }
        const more = this.drain(now, buf);
        if (!more.length && missing <= 0) break;
        for (const a of more) buf += a.kind === "conceal" ? FRAME_MS : a.ms;
        out.push(...more);
      } else if (this.talking) {
        // Rien n'est arrivé : on comble un peu, puis on se tait jusqu'à la prochaine trame.
        if (this.concealed >= MAX_CONCEAL) {
          this.talking = false;
          break;
        }
        this.concealed++;
        this.stats.concealed++;
        out.push({ kind: "conceal" });
        buf += FRAME_MS;
      } else break;
    }
    return out;
  }

  reset() {
    this.waiting.clear();
    this.next = this.lastExt = -1;
    this.talking = false;
    this.concealed = 0;
    this.delay.reset();
  }

  private drain(now: number, bufferedMs: number): JitterAction[] {
    const out: JitterAction[] = [];
    let buf = bufferedMs;
    if (this.next < 0 && this.waiting.size) this.next = Math.min(...this.waiting.keys());
    for (;;) {
      const p = this.waiting.get(this.next);
      if (!p) break;
      this.waiting.delete(this.next);
      this.next++;
      const jump = p.ts - this.lastTs;
      const fresh = !this.talking || p.start || jump > FRAME_MS * 1.6 || jump <= 0;
      let pace: -1 | 0 | 1 = 0;
      if (fresh) {
        const wait = p.ts + this.delay.base + this.delay.target - (now + buf);
        if (wait > 1) {
          const ms = Math.min(wait, MAX_DELAY + 100);
          out.push({ kind: "silence", ms });
          buf += ms;
        }
        this.current = now + buf - (p.ts + this.delay.base);
      } else {
        const d = now + buf - (p.ts + this.delay.base);
        this.current += (d - this.current) * 0.1;
        // Beaucoup trop de retard : sauter une trame (de préférence silencieuse).
        const excess = d - this.delay.target;
        if ((excess > 120 && p.level < 77) || excess > 300) {
          this.lastTs = p.ts;
          this.stats.skipped++;
          continue;
        }
        if (excess > (this.next & 1 ? 20 : 45)) pace = 1;
        else if (excess < -15 && this.next & 1) pace = -1;
      }
      this.lastTs = p.ts;
      this.concealed = 0;
      this.talking = !p.end;
      const ms = FRAME_MS - pace * 7;
      out.push({ kind: "frame", packet: p, pace, ms });
      buf += ms;
    }
    return out;
  }
}

// ---------- Masquage de perte ----------

/** Période dominante du signal (en échantillons), par autocorrélation normalisée. */
function pitchLag(x: Float32Array, lo: number, hi: number): number {
  const n = x.length;
  const win = Math.min(480, n - hi);
  if (win <= 0) return Math.min(n, hi);
  let best = -Infinity;
  let lag = hi;
  for (let l = lo; l <= hi; l += 2) {
    let c = 0;
    let e = 1e-9;
    for (let i = n - win; i < n; i += 2) {
      c += x[i] * x[i - l];
      e += x[i - l] * x[i - l];
    }
    const s = c > 0 ? (c * c) / e : 0;
    if (s > best) {
      best = s;
      lag = l;
    }
  }
  return lag;
}

/**
 * Retire (faster) ou répète une période de la voix dans une trame, avec un fondu : la durée change
 * de 2,5 à 10 ms sans changer la hauteur du son.
 */
export function retime(pcm: Float32Array[], faster: boolean): Float32Array[] {
  const n = pcm[0].length;
  const lag = pitchLag(pcm[0], 120, 480);
  const at = Math.max(0, (n - 2 * lag) >> 1);
  return pcm.map((x) => {
    const y = new Float32Array(faster ? n - lag : n + lag);
    const cut = faster ? at : at + lag;
    y.set(x.subarray(0, cut));
    for (let i = 0; i < lag; i++) {
      const k = i / lag;
      y[cut + i] = faster ? x[at + i] * (1 - k) + x[at + lag + i] * k : (x[at + lag + i] ?? x[at + i]) * (1 - k) + x[at + i] * k;
    }
    y.set(faster ? x.subarray(at + 2 * lag) : x.subarray(at + lag), cut + lag);
    return y;
  });
}

/**
 * Prolonge le dernier son connu : répète sa dernière période en baissant le volume.
 * n = rang de la trame comblée d'affilée (0, 1, 2…) : le son s'éteint en ~80 ms.
 */
export function conceal(last: Float32Array, n: number): Float32Array {
  const len = last.length;
  const out = new Float32Array(len);
  if (n >= MAX_CONCEAL) return out;
  const lag = pitchLag(last, 120, Math.min(720, len - 1));
  const g0 = 1 - n / MAX_CONCEAL;
  const g1 = 1 - (n + 1) / MAX_CONCEAL;
  // n * len : la répétition continue là où la trame comblée précédente s'est arrêtée.
  for (let i = 0; i < len; i++) out[i] = last[len - lag + ((n * len + i) % lag)] * (g0 + ((g1 - g0) * i) / len);
  return out;
}

/** Fondu entre le son comblé et la vraie trame qui revient (5 ms). */
export function blend(tail: Float32Array, real: Float32Array, n = 240) {
  for (let i = 0; i < n && i < real.length; i++) {
    const k = i / n;
    real[i] = real[i] * k + tail[i] * (1 - k);
  }
}
