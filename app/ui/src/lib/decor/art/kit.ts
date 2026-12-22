// Outils de dessin partagés par les collections : hasard reproductible, courbes, rubans, coups de pinceau.
import type { Layer, Motion } from "../types";

export type Pt = [number, number];
export const TAU = Math.PI * 2;

export interface Rng {
  (): number;
  /** Réel entre a et b. */
  r(a: number, b: number): number;
  /** Entier entre a et b compris. */
  i(a: number, b: number): number;
  pick<X>(list: readonly X[]): X;
}
export function rng(seed: number): Rng {
  let s = seed >>> 0;
  const f = (() => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  }) as Rng;
  f.r = (a, b) => a + (b - a) * f();
  f.i = (a, b) => Math.floor(a + (b - a + 1) * f());
  f.pick = (l) => l[Math.floor(f() * l.length)];
  return f;
}

/** Bruit 1D lisse, entre 0 et 1. */
export function noise1(seed: number): (x: number) => number {
  const v = (i: number) => {
    let h = Math.imul(i ^ seed, 0x27d4eb2d);
    h = Math.imul(h ^ (h >>> 15), 0x85ebca6b);
    return ((h ^ (h >>> 13)) >>> 0) / 4294967296;
  };
  return (x) => {
    const i = Math.floor(x);
    const u = x - i;
    const k = u * u * (3 - 2 * u);
    return v(i) * (1 - k) + v(i + 1) * k;
  };
}

export const n = (x: number): string => String(Math.round(x * 10) / 10);
/** Angle en degrés, 0 en haut, sens horaire. */
export const polar = (cx: number, cy: number, r: number, deg: number): Pt => {
  const a = ((deg - 90) * Math.PI) / 180;
  return [cx + r * Math.cos(a), cy + r * Math.sin(a)];
};
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const clamp = (x: number, a = 0, b = 1) => Math.max(a, Math.min(b, x));
export const smooth = (a: number, b: number, x: number) => {
  const t = clamp((x - a) / (b - a));
  return t * t * (3 - 2 * t);
};

export const poly = (pts: Pt[], close = true): string => "M" + pts.map((p) => n(p[0]) + " " + n(p[1])).join("L") + (close ? "Z" : "");

/** Courbe passant par tous les points (Catmull-Rom). */
export function curve(pts: Pt[], close = false, k = 1): string {
  const N = pts.length;
  const at = (i: number): Pt => (close ? pts[(i + N) % N] : pts[clamp(i, 0, N - 1)]);
  let d = `M${n(pts[0][0])} ${n(pts[0][1])}`;
  for (let i = 0; i < (close ? N : N - 1); i++) {
    const [a, b, c, e] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    d += `C${n(b[0] + ((c[0] - a[0]) / 6) * k)} ${n(b[1] + ((c[1] - a[1]) / 6) * k)} ${n(c[0] - ((e[0] - b[0]) / 6) * k)} ${n(c[1] - ((e[1] - b[1]) / 6) * k)} ${n(c[0])} ${n(c[1])}`;
  }
  return d + (close ? "Z" : "");
}

export type Line = (t: number) => Pt;
export const arcLine =
  (cx: number, cy: number, r: number, from: number, to: number): Line =>
  (t) =>
    polar(cx, cy, r, lerp(from, to, t));
/** Bézier cubique. */
export const bez =
  (a: Pt, b: Pt, c: Pt, d: Pt): Line =>
  (t) => {
    const u = 1 - t;
    const [w0, w1, w2, w3] = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
    return [a[0] * w0 + b[0] * w1 + c[0] * w2 + d[0] * w3, a[1] * w0 + b[1] * w1 + c[1] * w2 + d[1] * w3];
  };
export function normal(l: Line, t: number): Pt {
  const [a, b] = [l(Math.max(0, t - 0.004)), l(Math.min(1, t + 0.004))];
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const m = Math.hypot(dx, dy) || 1;
  return [-dy / m, dx / m];
}
/** Direction de la ligne, en degrés (0 = vers la droite). */
export function heading(l: Line, t: number): number {
  const [nx, ny] = normal(l, t);
  return (Math.atan2(-nx, ny) * 180) / Math.PI;
}
/** Point décalé perpendiculairement à la ligne. */
export const off = (l: Line, t: number, d: number): Pt => {
  const p = l(t);
  const m = normal(l, t);
  return [p[0] + m[0] * d, p[1] + m[1] * d];
};

/** Ruban d'épaisseur variable le long d'une ligne. */
export function ribbon(l: Line, width: (t: number) => number, steps = 24, t0 = 0, t1 = 1): string {
  const a: Pt[] = [];
  const b: Pt[] = [];
  for (let i = 0; i <= steps; i++) {
    const t = lerp(t0, t1, i / steps);
    const w = width(t) / 2;
    a.push(off(l, t, w));
    b.unshift(off(l, t, -w));
  }
  const c = curve(a);
  return c + "L" + curve(b).slice(1) + "Z";
}

/**
 * Coup de pinceau sec : des dizaines de poils parallèles qui se décollent du papier.
 * `dry(t)` de 0 (chargé) à 1 (à sec). Rend des <path> d'une seule couleur.
 */
export function brush(l: Line, width: (t: number) => number, o: { seed: number; color: string; hairs?: number; dry?: (t: number) => number; steps?: number; grain?: number }): string {
  const { seed, color, hairs = 34, dry = (t) => t * 0.7, steps = 90, grain = 9 } = o;
  const R = rng(seed);
  const groups = new Map<string, string>();
  for (let h = 0; h < hairs; h++) {
    const u = (h / (hairs - 1)) * 2 - 1;
    const nz = noise1(seed * 131 + h * 17);
    const wob = noise1(seed * 31 + h * 5);
    const load = R.r(-0.12, 0.2) + (1 - Math.abs(u)) * 0.12;
    const start = Math.abs(u) ** 3 * R.r(0, 0.02) + R.r(0, 0.012);
    const end = 1 - Math.abs(u) ** 2 * R.r(0, 0.05) - R.r(0, 0.03);
    let d = "";
    let pen = false;
    for (let i = 0; i <= steps; i++) {
      const t = i / steps;
      const w = width(t);
      const wet = t >= start && t <= end && nz(t * grain + h) + load > dry(t);
      if (wet) {
        const p = off(l, t, (u * w) / 2 + (wob(t * 7) - 0.5) * w * 0.05);
        d += (pen ? "L" : "M") + n(p[0]) + " " + n(p[1]);
      }
      pen = wet;
    }
    if (!d) continue;
    const mean = (width(0.3) + width(0.6)) / 2;
    const sw = n((mean / hairs) * R.pick([1.1, 1.6, 2.2]));
    groups.set(sw, (groups.get(sw) ?? "") + d);
  }
  return [...groups].map(([sw, d]) => `<path d="${d}" fill="none" stroke="${color}" stroke-width="${sw}" stroke-linecap="round" stroke-linejoin="round"/>`).join("");
}

/** Tache d'encre : contour irrégulier. */
export function blot(cx: number, cy: number, r: number, R: Rng, rough = 0.25, k = 9): string {
  const pts: Pt[] = [];
  for (let i = 0; i < k; i++) pts.push(polar(cx, cy, r * R.r(1 - rough, 1 + rough), (i / k) * 360));
  return curve(pts, true);
}

/** Feuille simple : base en (0,0), pointe en (0,-len). */
export const leaf = (len: number, w: number, bend = 0): string =>
  `M0 0C${n(-w)} ${n(-len * 0.25)} ${n(-w * 0.8 + bend)} ${n(-len * 0.72)} ${n(bend)} ${n(-len)}C${n(w * 0.8 + bend)} ${n(-len * 0.72)} ${n(w)} ${n(-len * 0.25)} 0 0Z`;

export const at = (x: number, y: number, rot: number, body: string, sx = 1, sy = sx): string =>
  `<g transform="translate(${n(x)} ${n(y)}) rotate(${n(rot)})${sx !== 1 || sy !== 1 ? ` scale(${Math.round(sx * 1000) / 1000} ${Math.round(sy * 1000) / 1000})` : ""}">${body}</g>`;

export const el = (d: string, fill: string, more = ""): string => `<path d="${d}" fill="${fill}" ${more}/>`;
export const ln = (d: string, stroke: string, w: number, more = ""): string => `<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round" ${more}/>`;
export const grad = (id: string, stops: [number, string, number?][], v: [number, number, number, number] = [0, 0, 0, 1]): string =>
  `<linearGradient id="${id}" x1="${v[0]}" y1="${v[1]}" x2="${v[2]}" y2="${v[3]}">${stops.map(([o, c, a]) => `<stop offset="${o}" stop-color="${c}"${a === undefined ? "" : ` stop-opacity="${a}"`}/>`).join("")}</linearGradient>`;
export const rgrad = (id: string, stops: [number, string, number?][], c: [number, number, number] = [0.5, 0.5, 0.5]): string =>
  `<radialGradient id="${id}" cx="${c[0]}" cy="${c[1]}" r="${c[2]}">${stops.map(([o, k, a]) => `<stop offset="${o}" stop-color="${k}"${a === undefined ? "" : ` stop-opacity="${a}"`}/>`).join("")}</radialGradient>`;

/** Tige épineuse. */
export const bramble = (l: Line, wd: number, seed: number, color: string, count: number) => {
  const R = rng(seed);
  let o = el(ribbon(l, (t) => (wd + 2.4) * (1 - t * 0.5), 40), "#120e0f") + el(ribbon(l, (t) => wd * (1 - t * 0.5), 40), color);
  for (let i = 0; i < count; i++) {
    const t = (i + R.r(0.2, 0.8)) / count;
    const side = i % 2 ? 1 : -1;
    const len = wd * R.r(2.1, 3.1) * (1 - t * 0.35);
    const a = off(l, t - 0.012, (side * wd * (1 - t * 0.5)) / 2.4);
    const b = off(l, t + 0.012, (side * wd * (1 - t * 0.5)) / 2.4);
    const tip = off(l, t + 0.02, side * len);
    o += el(`M${n(a[0])} ${n(a[1])}Q${n(lerp(a[0], tip[0], 0.6))} ${n(lerp(a[1], tip[1], 0.35))} ${n(tip[0])} ${n(tip[1])}Q${n(lerp(b[0], tip[0], 0.4))} ${n(lerp(b[1], tip[1], 0.3))} ${n(b[0])} ${n(b[1])}Z`, color, `stroke="${"#120e0f"}" stroke-width=".8"`);
  }
  return o + ln(curve(Array.from({ length: 20 }, (_, i) => off(l, i / 19, -wd * 0.2))), "#fff", 0.8, 'stroke-opacity=".35"');
};


const doc = (w: number, h: number) => (body: string, motion?: Motion, liveOnly?: boolean): Layer => ({
  svg: `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`,
  motion,
  liveOnly,
});
/** Calques aux gabarits officiels : cadre 320×320 (trou de 240), plaque 640×160, bannière 1024×512. */
export const frame = doc(320, 320);
export const plate = doc(640, 160);
export const banner = doc(1024, 512);

/** Anneau plein (couronne) entre deux rayons, centré sur le cadre. */
export const ring = (r1: number, r2: number, c = 160): string =>
  `M${c} ${n(c - r2)}A${n(r2)} ${n(r2)} 0 1 1 ${c - 0.01} ${n(c - r2)}ZM${c} ${n(c - r1)}A${n(r1)} ${n(r1)} 0 1 0 ${c + 0.01} ${n(c - r1)}Z`;

// ---------- Mouvements ----------
export const spin = (s: number, rev = false): Motion => ({ frames: [{ transform: "rotate(0deg)" }, { transform: `rotate(${rev ? -360 : 360}deg)` }], ms: s * 1000 });
export const sway = (deg: number, s: number, origin = "50% 50%", phase = 0): Motion => ({
  frames: [{ transform: `rotate(${-deg}deg)` }, { transform: `rotate(${deg}deg)` }],
  ms: s * 500,
  easing: "ease-in-out",
  alternate: true,
  origin,
  phase: phase + 0.5,
});
export const bob = (dx: number, dy: number, s: number, phase = 0): Motion => ({
  frames: [{ transform: `translate(${-dx}%, ${-dy}%)` }, { transform: `translate(${dx}%, ${dy}%)` }],
  ms: s * 500,
  easing: "ease-in-out",
  alternate: true,
  phase: phase + 0.5,
});
export const glow = (lo: number, hi: number, s: number, phase = 0): Motion => ({ frames: [{ opacity: lo }, { opacity: hi }], ms: s * 500, easing: "ease-in-out", alternate: true, phase });
/** Image `i` d'une animation image par image de `of` images. */
export const cel = (i: number, of: number, s: number): Motion => ({
  frames: Array.from({ length: of + 1 }, (_, k) => ({ opacity: k % of === i ? 1 : 0, easing: "steps(1, end)" })),
  ms: s * 1000,
});
