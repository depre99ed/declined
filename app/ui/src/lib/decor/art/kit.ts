// Petits outils partagés : hasard reproductible, courbes de lissage, mouvements simples.
import type { Motion } from "../types";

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
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const clamp = (x: number, a = 0, b = 1) => Math.max(a, Math.min(b, x));
export const smooth = (a: number, b: number, x: number) => {
  const t = clamp((x - a) / (b - a));
  return t * t * (3 - 2 * t);
};
export const rgrad = (id: string, stops: [number, string, number?][]): string =>
  `<radialGradient id="${id}">${stops.map(([o, k, a]) => `<stop offset="${o}" stop-color="${k}"${a === undefined ? "" : ` stop-opacity="${a}"`}/>`).join("")}</radialGradient>`;

// ---------- Mouvements ----------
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
