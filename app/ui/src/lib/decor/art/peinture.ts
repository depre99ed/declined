// Donner vie à une peinture : on en découpe des morceaux (masques fondus) et on les anime par-dessus l'original.
// Toutes les positions sont dans l'unité du gabarit : cadre 320×320, plaque 640×160, bannière 1024×512.
import type { Layer, Motion } from "../types";
import { n, rgrad, rng } from "./kit";

/** Adresse d'une image d'après son identifiant, à partir de `import.meta.glob("../img/<collection>/*.webp")`. */
export const gallery = (found: Record<string, string>) => {
  const by = new Map(Object.entries(found).map(([path, url]) => [path.slice(path.lastIndexOf("/") + 1, -5), url]));
  return (id: string): string => by.get(id) ?? "";
};

/** Tache de masque aux bords fondus : x, y, rayons, part pleine (0 à 1). */
export type Spot = [x: number, y: number, rx: number, ry?: number, hard?: number];

const sheet = (w: number, h: number) => {
  const doc = (body: string) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`;
  const blobs = (list: Spot[], color: string) => {
    const hard = [...new Set(list.map((s) => s[4] ?? 0.3))];
    return (
      `<defs>${hard.map((k, i) => rgrad("s" + i, [[0, color], [k, color], [1, color, 0]])).join("")}</defs>` +
      list.map(([x, y, rx, ry = rx, k = 0.3]) => `<ellipse cx="${n(x)}" cy="${n(y)}" rx="${n(rx)}" ry="${n(ry)}" fill="url(#s${hard.indexOf(k)})"/>`).join("")
    );
  };
  const spots = (list: Spot[]) => doc(blobs(list, "#fff"));
  const without = (list: Spot[]) => doc(`<mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="${w}" height="${h}"><rect width="${w}" height="${h}" fill="#fff"/>${blobs(list, "#000")}</mask><rect width="${w}" height="${h}" fill="#fff" mask="url(#m)"/>`);
  const rects = (list: [x: number, y: number, w: number, h: number][]) => doc(list.map(([x, y, a, b]) => `<rect x="${x}" y="${y}" width="${a}" height="${b}" fill="#fff"/>`).join(""));
  return {
    rects,
    spots,
    /** Lumière qui monte et descend : la même image, plus claire, dans les zones données. */
    light: (src: string, k: number, list: Spot[], motion: Motion): Layer => ({ src, filter: `brightness(${k})`, mask: spots(list), motion, liveOnly: true }),
    /** Morceau posé par-dessus l'original, sans trou dessous : pour ce qui grossit ou bouge de très peu. */
    over: (src: string, list: Spot[], motion: Motion): Layer => ({ src, mask: spots(list), motion, liveOnly: true }),
    /** Morceaux détachés de l'image : le fond est évidé sous chacun, un peu moins large que le morceau. */
    parts: (src: string, list: [Spot[], Motion][]): Layer[] => [
      { src, mask: without(list.flatMap(([s]) => s.map(([x, y, rx, ry = rx, k]): Spot => [x, y, rx * 0.86, ry * 0.86, k]))) },
      ...list.map(([s, motion]): Layer => ({ src, mask: spots(s), motion })),
    ],
    /** Bandes franches de l'image, pour un décrochage : [y, hauteur]. */
    bands: (src: string, list: [number, number][], motion: Motion, filter?: string): Layer => ({ src, filter, mask: rects(list.map(([y, k]) => [0, y, w, k])), motion, liveOnly: true }),
    /** Gouttes : [x, y, rayon]. */
    drops: (list: [number, number, number][], color: string, shine: string, motion: Motion): Layer => ({
      svg: doc(list.map(([x, y, r]) => `<path d="M${n(x)} ${n(y - r * 3.6)}C${n(x + r * 0.3)} ${n(y - r * 1.8)} ${n(x + r)} ${n(y - r * 0.9)} ${n(x + r)} ${n(y)}A${n(r)} ${n(r)} 0 0 1 ${n(x - r)} ${n(y)}C${n(x - r)} ${n(y - r * 0.9)} ${n(x - r * 0.3)} ${n(y - r * 1.8)} ${n(x)} ${n(y - r * 3.6)}Z" fill="${color}"/><circle cx="${n(x - r * 0.35)}" cy="${n(y - r * 0.1)}" r="${n(r * 0.28)}" fill="${shine}"/>`).join("")),
      motion,
      liveOnly: true,
    }),
    /** Nappe de brume : [x, y, rx, ry, opacité]. Chaque nappe s'éteint avant le bord du dessin. */
    mist: (list: [number, number, number, number, number][], motion: Motion): Layer => ({
      svg: doc(list.map(([x, y, rx, ry, a], i) => `<defs>${rgrad("f" + i, [[0, "#cfd6da", a], [0.5, "#cfd6da", a * 0.45], [1, "#cfd6da", 0]])}</defs><ellipse cx="${x}" cy="${y}" rx="${rx}" ry="${ry}" fill="url(#f${i})"/>`).join("")),
      motion,
      liveOnly: true,
    }),
    /** Halos de couleur : [x, y, rayon]. */
    halos: (list: [number, number, number][], color: string, a: number, motion: Motion): Layer => ({
      svg: doc(`<defs>${rgrad("h", [[0, color, a], [0.4, color, a * 0.35], [1, color, 0]])}</defs>` + list.map(([x, y, r]) => `<circle cx="${x}" cy="${y}" r="${r}" fill="url(#h)"/>`).join("")),
      motion,
      liveOnly: true,
    }),
    /** Braises semées dans une zone. */
    sparks: (seed: number, count: number, [x0, y0, x1, y1]: [number, number, number, number], size: number, motion: Motion): Layer => {
      const R = rng(seed);
      return {
        svg: doc(Array.from({ length: count }, () => `<circle cx="${n(R.r(x0, x1))}" cy="${n(R.r(y0, y1))}" r="${n(size * R.r(0.5, 1.2))}" fill="${R.pick(["#ffd27a", "#ff9a40", "#f2662a"])}"/>`).join("")),
        motion,
        liveOnly: true,
      };
    },
  };
};
export const onFrame = sheet(320, 320);
export const onPlate = sheet(640, 160);
export const onBanner = sheet(1024, 512);

// ---------- Mouvements ----------
const hold = "steps(1, end)";

/** Coupures d'un tube en fin de vie : calque sombre, absent presque tout le temps, trois passages espacés (moins de trois par seconde). */
export const blackout = (s: number, a = 0.9, phase = 0): Motion => ({
  frames: [
    { opacity: 0, offset: 0 },
    { opacity: 0, offset: 0.5 },
    { opacity: a, offset: 0.515 },
    { opacity: a * 0.25, offset: 0.545 },
    { opacity: a * 0.15, offset: 0.6 },
    { opacity: a, offset: 0.615 },
    { opacity: a * 0.8, offset: 0.68 },
    { opacity: 0, offset: 0.7 },
    { opacity: 0, offset: 0.86 },
    { opacity: a * 0.5, offset: 0.875 },
    { opacity: 0, offset: 0.9 },
    { opacity: 0, offset: 1 },
  ],
  ms: Math.max(8, s) * 1000,
  phase,
});
/** Flamme : se tord et s'étire depuis sa mèche. */
export const flame = (origin: string, s = 1.7, phase = 0): Motion => ({
  frames: [
    { transform: "rotate(-2deg) scale(1, 0.95)" },
    { transform: "rotate(1.5deg) scale(0.97, 1.07)" },
    { transform: "rotate(-0.5deg) scale(1.02, 0.98)" },
    { transform: "rotate(2.5deg) scale(0.98, 1.04)" },
    { transform: "rotate(-2deg) scale(1, 0.95)" },
  ],
  ms: s * 1000,
  easing: "ease-in-out",
  origin,
  phase,
});
/** Goutte qui se forme, glisse de `dy` % du dessin puis disparaît. */
export const drip = (dy: number, s: number, phase = 0): Motion => ({
  frames: [
    { transform: "translateY(0)", opacity: 0, offset: 0 },
    { transform: "translateY(0)", opacity: 1, offset: 0.15 },
    { transform: `translateY(${dy * 0.15}%)`, opacity: 1, offset: 0.5, easing: "ease-in" },
    { transform: `translateY(${dy}%)`, opacity: 1, offset: 0.7 },
    { transform: `translateY(${dy * 1.1}%)`, opacity: 0, offset: 0.76 },
    { transform: "translateY(0)", opacity: 0, offset: 1 },
  ],
  ms: s * 1000,
  phase,
});
/** Décrochage d'image : un tiers de seconde, puis plus rien pendant plusieurs secondes. */
export const slip = (dx: number, s: number, phase = 0): Motion => ({
  frames: [
    { transform: "translateX(0)", opacity: 0, offset: 0, easing: hold },
    { transform: `translateX(${dx}%)`, opacity: 1, offset: 0.9, easing: hold },
    { transform: `translateX(${-dx * 0.6}%)`, opacity: 1, offset: 0.918, easing: hold },
    { transform: `translateX(${dx * 0.45}%)`, opacity: 1, offset: 0.934, easing: hold },
    { transform: "translateX(0)", opacity: 0, offset: 0.95 },
    { transform: "translateX(0)", opacity: 0, offset: 1 },
  ],
  ms: Math.max(5, s) * 1000,
  phase,
});
/** Regard qui se déplace, s'attarde, revient. En % du dessin. */
export const glance = (dx: number, dy: number, s: number, phase = 0): Motion => ({
  frames: [
    { transform: "translate(0, 0)", offset: 0 },
    { transform: "translate(0, 0)", offset: 0.38, easing: "ease-out" },
    { transform: `translate(${dx}%, ${dy}%)`, offset: 0.41 },
    { transform: `translate(${dx}%, ${dy}%)`, offset: 0.62, easing: "ease-out" },
    { transform: `translate(${-dx * 0.7}%, ${dy * 0.4}%)`, offset: 0.65 },
    { transform: `translate(${-dx * 0.7}%, ${dy * 0.4}%)`, offset: 0.86, easing: "ease-out" },
    { transform: "translate(0, 0)", offset: 0.9 },
    { transform: "translate(0, 0)", offset: 1 },
  ],
  ms: s * 1000,
  phase,
});
/** Paupières : le calque qui les ferme n'est là qu'un quart de seconde. */
export const blink = (s: number, phase = 0): Motion => ({
  frames: [
    { opacity: 0, offset: 0 },
    { opacity: 0, offset: 0.9 },
    { opacity: 1, offset: 0.92 },
    { opacity: 1, offset: 0.95 },
    { opacity: 0, offset: 0.97 },
    { opacity: 0, offset: 1 },
  ],
  ms: Math.max(4, s) * 1000,
  phase,
});
/** Respiration, ou quelque chose qui approche : grossit de `k`, puis revient. */
export const swell = (k: number, s: number, origin: string): Motion => ({ frames: [{ transform: "scale(1)" }, { transform: `scale(${1 + k})` }], ms: s * 500, easing: "ease-in-out", alternate: true, origin });
/** Tête qui se penche d'un coup, attend, se redresse. */
export const tilt = (deg: number, s: number, origin: string, phase = 0): Motion => ({
  frames: [
    { transform: "rotate(0deg)", offset: 0 },
    { transform: "rotate(0deg)", offset: 0.45, easing: "ease-out" },
    { transform: `rotate(${deg}deg)`, offset: 0.48 },
    { transform: `rotate(${deg}deg)`, offset: 0.78, easing: "ease-in-out" },
    { transform: "rotate(0deg)", offset: 0.84 },
    { transform: "rotate(0deg)", offset: 1 },
  ],
  ms: s * 1000,
  origin,
  phase,
});
/** Battement de cœur, en deux temps. */
export const beat = (k: number, s: number, origin: string): Motion => ({
  frames: [
    { transform: "scale(1)", offset: 0 },
    { transform: `scale(${1 + k})`, offset: 0.12 },
    { transform: "scale(1.004)", offset: 0.26 },
    { transform: `scale(${1 + k * 0.6})`, offset: 0.38 },
    { transform: "scale(1)", offset: 0.58 },
    { transform: "scale(1)", offset: 1 },
  ],
  ms: s * 1000,
  easing: "ease-in-out",
  origin,
});
/** Monte en s'éteignant (braises), de `dy` % du dessin. */
export const lift = (dx: number, dy: number, s: number, phase = 0): Motion => ({
  frames: [
    { transform: "translate(0, 0)", opacity: 0, offset: 0 },
    { transform: `translate(${dx * 0.3}%, ${-dy * 0.2}%)`, opacity: 1, offset: 0.2 },
    { transform: `translate(${dx}%, ${-dy}%)`, opacity: 0, offset: 1 },
  ],
  ms: s * 1000,
  phase,
});
/** Grain d'écran : petits sauts sur place, sans changer la luminosité. */
export const jitter = (k: number, s = 0.6): Motion => ({
  frames: [[0, 0], [k, -k], [-k, k * 0.6], [k * 0.5, k], [-k, -k * 0.8], [0, 0]].map(([x, y]) => ({ transform: `translate(${x}%, ${y}%)`, easing: hold })),
  ms: s * 1000,
});
