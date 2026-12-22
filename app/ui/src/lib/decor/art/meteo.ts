// Outils de la collection « Gros temps » : éclairs fractals, nuages, isobares, symboles de carte météo.
import { at, curve, el, lerp, ln, n, polar, rng, type Pt, type Rng } from "./kit";

export const NUIT = "#0b131a";
export const ACIER = "#5b7a90";
export const BRUME = "#a9c1cf";
export const BLANC = "#f2f7f8";
export const ARC = "#f4ff9c";
export const FROID = "#58a6e0";
export const CHAUD = "#e8664a";

export interface Bolt {
  trunk: Pt[];
  twigs: Pt[][];
}
/** Éclair fractal : subdivision d'un segment, avec des branches. */
export function bolt(a: Pt, b: Pt, rough: number, depth: number, R: Rng, branch = 0.32): Bolt {
  let pts: Pt[] = [a, b];
  const twigs: Pt[][] = [];
  for (let d = 0; d < depth; d++) {
    const out: Pt[] = [pts[0]];
    for (let i = 0; i < pts.length - 1; i++) {
      const [p, q] = [pts[i], pts[i + 1]];
      const L = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1;
      const o = (R() - 0.5) * L * rough;
      const m: Pt = [(p[0] + q[0]) / 2 - ((q[1] - p[1]) / L) * o, (p[1] + q[1]) / 2 + ((q[0] - p[0]) / L) * o];
      out.push(m, q);
      if (d > 0 && d < 4 && R() < branch) {
        const s = R() < 0.5 ? 1 : -1;
        const e: Pt = [m[0] + (q[0] - p[0]) * 1.2 - s * (q[1] - p[1]) * 0.8, m[1] + (q[1] - p[1]) * 1.2 + s * (q[0] - p[0]) * 0.8];
        twigs.push(bolt(m, e, rough, 3, R, 0).trunk);
      }
    }
    pts = out;
  }
  return { trunk: pts, twigs };
}

/** Trait d'éclair effilé : la largeur diminue vers la pointe. */
export const zap = (pts: Pt[], w0: number, w1: number): string => {
  const left: Pt[] = [];
  const right: Pt[] = [];
  pts.forEach((p, i) => {
    const a = pts[Math.max(0, i - 1)];
    const b = pts[Math.min(pts.length - 1, i + 1)];
    const m = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    const w = lerp(w0, w1, i / (pts.length - 1)) / 2;
    const [nx, ny] = [-(b[1] - a[1]) / m, (b[0] - a[0]) / m];
    left.push([p[0] + nx * w, p[1] + ny * w]);
    right.unshift([p[0] - nx * w, p[1] - ny * w]);
  });
  return "M" + [...left, ...right].map((p) => p.map(n).join(" ")).join("L") + "Z";
};
export const boltArt = (b: Bolt, w: number, edge = "#7fb4d8") => {
  const all = zap(b.trunk, w, w * 0.4) + b.twigs.map((t) => zap(t, w * 0.5, 0.3)).join("");
  return el(all, edge, `stroke="${edge}" stroke-width="${n(w * 0.9)}" stroke-opacity=".42" fill-opacity=".42" stroke-linejoin="round"`) + el(all, ARC, `stroke="${ARC}" stroke-width=".8" stroke-linejoin="round"`) + el(zap(b.trunk, w * 0.45, w * 0.15), "#fff");
};

/** Anneau d'éclairs : la foudre court autour de l'avatar. */
export function ringBolt(seed: number): string {
  const R = rng(seed);
  let o = "";
  for (let k = 0; k < 4; k++) {
    const a0 = k * 90 + R.r(-18, 18);
    const a1 = a0 + R.r(84, 118);
    const N = 9;
    const pts: Pt[] = [];
    for (let i = 0; i <= N; i++) pts.push(polar(160, 160, 134 + R.r(-9, 9), lerp(a0, a1, i / N)));
    const trunk: Pt[] = [];
    for (let i = 0; i < N; i++) trunk.push(...bolt(pts[i], pts[i + 1], 0.62, 2, R, 0).trunk.slice(0, -1));
    trunk.push(pts[N]);
    const twigs: Pt[][] = [];
    for (let i = 1; i < N; i++) {
      if (R() < 0.3) continue;
      const a = lerp(a0, a1, i / N);
      const out = R() < 0.74;
      twigs.push(bolt(pts[i], polar(160, 160, out ? R.r(148, 158) : R.r(106, 116), a + R.r(5, 15)), 0.7, 3, R, 0).trunk);
    }
    o += boltArt({ trunk, twigs }, 5.4);
  }
  return o;
}

/** Nuage bourgeonnant : trois passes de boules (ombre, corps, lumière) et un liseré. */
export function cloud(cx: number, cy: number, w: number, h: number, seed: number, c: [string, string, string, string]): string {
  const R = rng(seed);
  const puffs: [number, number, number][] = [];
  const N = Math.round(7 + w / 26);
  for (let i = 0; i < N; i++) {
    const u = (i / (N - 1)) * 2 - 1;
    const top = Math.sqrt(1 - u * u * 0.86);
    puffs.push([cx + u * w * 0.5, cy - h * 0.3 * top * R.r(0.5, 1), h * (0.24 + 0.24 * top) * R.r(0.9, 1.15)]);
  }
  for (let i = 0; i < 5; i++) puffs.push([cx + R.r(-0.24, 0.24) * w, cy - h * R.r(0.42, 0.62), h * R.r(0.26, 0.36)]);
  const pass = (dx: number, dy: number, k: number) => puffs.map(([x, y, r]) => `<circle cx="${n(x + dx * r)}" cy="${n(y + dy * r)}" r="${n(r * k)}"/>`).join("");
  const base = `<rect x="${n(cx - w * 0.52)}" y="${n(cy - h * 0.24)}" width="${n(w * 1.04)}" height="${n(h * 0.36)}" rx="${n(h * 0.18)}"/>`;
  const id = `cl${seed}`;
  return `<clipPath id="${id}">${pass(0, 0, 1)}${base}</clipPath><g fill="${c[3]}" stroke="${c[3]}" stroke-width="5">${pass(0, 0, 1)}${base}</g><g clip-path="url(#${id})"><rect x="${n(cx - w)}" y="${n(cy - h * 1.4)}" width="${n(w * 2)}" height="${n(h * 2)}" fill="${c[0]}"/><g fill="${c[1]}">${pass(-0.1, -0.24, 0.9)}</g><g fill="${c[2]}">${pass(-0.22, -0.46, 0.62)}</g></g>`;
}

export const rainLines = (x0: number, x1: number, y0: number, y1: number, count: number, R: Rng, slant: number, keep: (x: number, y: number) => boolean = () => true): string => {
  let d = "";
  for (let i = 0; i < count; i++) {
    const [x, y, l] = [R.r(x0, x1), R.r(y0, y1), R.r(9, 24)];
    if (keep(x, y) && keep(x - l * slant, y + l)) d += `M${n(x)} ${n(y)}l${n(-l * slant)} ${n(l)}`;
  }
  return d;
};

/** Lignes de niveau (marching squares) d'un champ, une chaîne SVG par niveau. */
export function contours(w: number, h: number, step: number, field: (x: number, y: number) => number, levels: number[]): string[] {
  const cols = Math.ceil(w / step);
  const rows = Math.ceil(h / step);
  const v = Array.from({ length: rows + 1 }, (_, j) => Array.from({ length: cols + 1 }, (_, i) => field(i * step, j * step)));
  return levels.map((lv) => {
    const links = new Map<string, string[]>();
    const pos = new Map<string, Pt>();
    const link = (a: string, b: string) => {
      links.set(a, [...(links.get(a) ?? []), b]);
      links.set(b, [...(links.get(b) ?? []), a]);
    };
    for (let j = 0; j < rows; j++)
      for (let i = 0; i < cols; i++) {
        const e: string[] = [];
        const cut = (p: number, q: number, x0: number, y0: number, x1: number, y1: number, key: string) => {
          if (p > lv === q > lv) return;
          const t = (lv - p) / (q - p);
          pos.set(key, [(x0 + (x1 - x0) * t) * step, (y0 + (y1 - y0) * t) * step]);
          e.push(key);
        };
        const [a, b, c, d] = [v[j][i], v[j][i + 1], v[j + 1][i + 1], v[j + 1][i]];
        cut(a, b, i, j, i + 1, j, `h${i},${j}`);
        cut(b, c, i + 1, j, i + 1, j + 1, `v${i + 1},${j}`);
        cut(d, c, i, j + 1, i + 1, j + 1, `h${i},${j + 1}`);
        cut(a, d, i, j, i, j + 1, `v${i},${j}`);
        for (let k = 0; k + 1 < e.length; k += 2) link(e[k], e[k + 1]);
      }
    // Chaînage des segments en courbes continues, en partant des bouts ouverts.
    const seen = new Set<string>();
    let out = "";
    for (const s of [...links.keys()].sort((p, q) => links.get(p)!.length - links.get(q)!.length)) {
      if (seen.has(s)) continue;
      seen.add(s);
      const line: Pt[] = [pos.get(s)!];
      let cur = s;
      for (;;) {
        const next = links.get(cur)!.find((k) => !seen.has(k));
        if (!next) break;
        seen.add(next);
        line.push(pos.get(next)!);
        cur = next;
      }
      const closed = line.length > 4 && links.get(cur)!.includes(s);
      if (line.length > 3) out += curve(line.filter((_, i) => i % 2 === 0 || i === line.length - 1), closed);
    }
    return out;
  });
}
/** Champ de pression : somme de bosses [x, y, rayon, force]. */
export const pressure = (cells: [number, number, number, number][]) => (x: number, y: number) =>
  cells.reduce((s, [cx, cy, r, a]) => s + a * Math.exp(-((x - cx) ** 2 + ((y - cy) * 1.25) ** 2) / (r * r)), 0) + x * 0.0009;

/** Front : ligne munie de triangles (froid) ou de demi-disques (chaud). */
export function front(pts: Pt[], warm: boolean, size: number): string {
  const c = warm ? CHAUD : FROID;
  const L: number[] = [0];
  for (let i = 1; i < pts.length; i++) L.push(L[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  let o = ln(curve(pts), c, size * 0.32);
  for (let s = size * 1.4; s < L[L.length - 1] - size; s += size * 2.9) {
    let i = 1;
    while (i < pts.length - 1 && L[i] < s) i++;
    const t = (s - L[i - 1]) / (L[i] - L[i - 1] || 1);
    const [p, q] = [pts[i - 1], pts[i]];
    const a = (Math.atan2(q[1] - p[1], q[0] - p[0]) * 180) / Math.PI;
    o += at(lerp(p[0], q[0], t), lerp(p[1], q[1], t), a, warm ? el(`M${n(-size * 0.8)} 0A${n(size * 0.8)} ${n(size * 0.8)} 0 0 1 ${n(size * 0.8)} 0Z`, c) : el(`M${n(-size * 0.8)} 0L0 ${n(-size * 1.35)}L${n(size * 0.8)} 0Z`, c));
  }
  return o;
}
export const spline = (pts: Pt[], k = 14): Pt[] => {
  const out: Pt[] = [];
  for (let i = 0; i < pts.length - 1; i++) {
    const [a, b, c, d] = [pts[Math.max(0, i - 1)], pts[i], pts[i + 1], pts[Math.min(pts.length - 1, i + 2)]];
    for (let j = 0; j < k; j++) {
      const t = j / k;
      out.push([0, 1].map((q) => 0.5 * (2 * b[q] + (c[q] - a[q]) * t + (2 * a[q] - 5 * b[q] + 4 * c[q] - d[q]) * t * t + (3 * b[q] - a[q] - 3 * c[q] + d[q]) * t ** 3)) as Pt);
    }
  }
  out.push(pts[pts.length - 1]);
  return out;
};
/** Barbule de vent. */
export const barb = (x: number, y: number, rot: number, k: number, s = 1) =>
  at(x, y, rot, `<circle r="3" fill="none" stroke="${BRUME}" stroke-width="1.4"/>` + ln("M0 -3V-28" + Array.from({ length: k }, (_, i) => `M0 ${-28 + i * 6}L${i === k - 1 ? 6 : 11} ${-32 + i * 6}`).join(""), BRUME, 1.4), s);
/** Centre de pression : A (anticyclone) ou D (dépression), tracés et non écrits. */
export const letter = (c: "A" | "D", x: number, y: number, s: number) => at(x, y, 0, ln(c === "A" ? "M-7 9L0 -9L7 9M-4.4 3H4.4" : "M-5 -9V9H0C10 9 10 -9 0 -9Z", c === "A" ? CHAUD : FROID, 3.4), s);
