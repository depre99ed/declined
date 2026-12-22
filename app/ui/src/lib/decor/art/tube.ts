// Tube cathodique : gros pixels, phosphore ambre et vert, lignes de balayage.
import type { ArtModule, EffectArt, Layer } from "../types";
import { banner, bob, cel, curve, el, frame, glow, grad, lerp, ln, n, noise1, plate, rng, smooth, type Pt } from "./kit";

const AMBRE = "#ffb52e";
const AMBRE2 = "#b8701a";
const VERT = "#54dc86";
const VERT2 = "#1c8450";
const CLAIR = "#fff1c9";
const NUIT = "#0d1016";

/** Grille de pixels → SVG : une bande par suite de cases de même couleur (léger recouvrement contre les coutures). */
function pixels(w: number, h: number, s: number, color: (x: number, y: number) => string | null, ox = 0, oy = 0): string {
  const by = new Map<string, string>();
  for (let y = 0; y < h; y++) {
    let x = 0;
    while (x < w) {
      const c = color(x, y);
      let e = x + 1;
      while (e < w && color(e, y) === c) e++;
      if (c) by.set(c, (by.get(c) ?? "") + `M${n(ox + x * s)} ${n(oy + y * s)}h${n((e - x) * s + 0.4)}v${n(s + 0.4)}h${n(-(e - x) * s - 0.4)}z`);
      x = e;
    }
  }
  return [...by].map(([c, d]) => `<path d="${d}" fill="${c}"/>`).join("");
}
const sprite = (rows: string[], pal: Record<string, string>, s: number, x: number, y: number, flip = false) =>
  pixels(rows[0].length, rows.length, s, (i, j) => pal[rows[j][flip ? rows[0].length - 1 - i : i]] ?? null, x, y);

/** Entoure un dessin en pixels d'un liseré sombre, lisible sur tout avatar. */
const outlined = (w: number, h: number, f: (x: number, y: number) => string | null, edge: string) => (x: number, y: number) =>
  f(x, y) ?? (f(x - 1, y) || f(x + 1, y) || f(x, y - 1) || f(x, y + 1) ? edge : null);

// ---------- Cadres ----------
const G = 40; // 40 × 40 cases de 8 px
function snake(step: number): string {
  const head = 40 + step * 11.25;
  const len = 236;
  const f = (x: number, y: number): string | null => {
    const dx = x + 0.5 - G / 2;
    const dy = y + 0.5 - G / 2;
    const r = Math.hypot(dx, dy);
    const a = ((Math.atan2(dy, dx) * 180) / Math.PI + 450) % 360;
    const back = (((head - a) % 360) + 360) % 360; // degrés derrière la tête
    const front = (((a - head) % 360) + 360) % 360;
    // Pastilles à manger, devant.
    for (const p of [22, 45, 68, 91]) {
      const pa = ((head + p - 90) * Math.PI) / 180;
      const [px, py] = [Math.cos(pa) * 17.4, Math.sin(pa) * 17.4];
      const d = Math.max(Math.abs(dx - px), Math.abs(dy - py));
      if (d < (p === 91 ? 1.35 : 0.8)) return p === 91 ? "#ff5a3c" : AMBRE;
    }
    if (front < 8 && Math.abs(r - 17.4) < 2.5 - front * 0.12) return front < 5 && Math.abs(r - 18.3) < 0.7 ? NUIT : r > 17.6 ? VERT : VERT2; // museau et œil
    if (front < 13 && front >= 8 && Math.abs(r - 17.4) < 0.6) return "#ff5a3c"; // langue
    if (back > len) return null;
    const half = back < 10 ? 2.6 : back < 18 ? 1.7 : lerp(2.15, 0.5, smooth(0.45, 1, back / len));
    if (Math.abs(r - 17.4) > half) return null;
    const band = Math.floor((back + 4) / 11.25) % 2;
    if (r - 17.4 > half - 1) return band ? "#c8ffd2" : VERT;
    if (r - 17.4 < -half + 1) return VERT2;
    return band ? VERT : "#2fae69";
  };
  return pixels(G, G, 8, outlined(G, G, f, NUIT));
}
/** Le serpent avance image par image ; après un quart de tour la grille se superpose, donc 8 images suffisent. */
const snakeLayers = (): Layer[] =>
  Array.from({ length: 8 }, (_, i) =>
    frame(
      snake(i),
      {
        frames: Array.from({ length: 33 }, (_, k) => ({ opacity: k % 8 === i ? 1 : 0, transform: `rotate(${Math.floor((k % 32) / 8) * 90}deg)`, easing: "steps(1, end)" })),
        ms: 6400,
      },
      i > 0,
    ),
  );

function flames(phase: number): string {
  // Bruit périodique vers le haut : la boucle se referme après 6 images.
  const cols = Array.from({ length: 48 }, (_, i) => noise1(300 + i));
  const turb = (x: number, y: number) => {
    const v = (yy: number) => (cols[x + 2]((((yy % 12) + 12) % 12) * 0.5) + cols[x + 3]((((yy % 12) + 12) % 12) * 0.5)) / 2;
    return v(y + phase * 2);
  };
  const f = (x: number, y: number): string | null => {
    const dx = x + 0.5 - 20;
    const dy = y + 0.5 - 20;
    const r = Math.hypot(dx, dy);
    if (r < 14.9) return null;
    // Une flamme monte : on remonte à la braise qui se trouve dessous, sur l'anneau.
    let rise = 0;
    let yy = dy;
    while (rise < 9 && Math.hypot(dx, yy) > 16.6) {
      yy += 1;
      rise++;
    }
    const onRing = Math.hypot(dx, yy) <= 16.6;
    const under = dy > 0 ? Math.max(0, r - 16.4) * 2.4 : 0;
    const heat = (onRing ? 1.02 - rise * (dy < -6 ? 0.135 : 0.2) : -1) - under * 0.24 + (turb(x, y) - 0.5) * 0.95;
    if (r < 16) return heat > 0.75 ? CLAIR : heat > 0.35 ? AMBRE : "#f0692a";
    return heat > 1.0 ? CLAIR : heat > 0.72 ? AMBRE : heat > 0.46 ? "#f0692a" : heat > 0.26 ? "#a92b1c" : null;
  };
  return pixels(G, G, 8, outlined(G, G, f, "#2a0a0a"));
}

const tv = (): Layer[] => {
  const hole = "M160 41A119 119 0 1 0 160.01 41Z";
  const shell = "M44 34H276C294 34 303 43 304 62L308 246C308 268 298 278 278 279H42C22 278 12 268 12 246L16 62C17 43 26 34 44 34Z";
  return [
    frame(
      `<defs>${grad("c1", [[0, "#f0d9ac"], [0.5, "#dcbd83"], [1, "#a9844c"]])}${grad("c2", [[0, "#4b2f1c"], [1, "#2a180d"]])}</defs>` +
        // Antennes
        ln("M150 40L92 3M170 40L236 1", NUIT, 7) + ln("M150 40L92 3M170 40L236 1", "#c9ced4", 3.4) + `<circle cx="92" cy="4" r="4.6" fill="#ff5a3c" stroke="${NUIT}" stroke-width="1.5"/><circle cx="236" cy="4.6" r="4.6" fill="#ff5a3c" stroke="${NUIT}" stroke-width="1.5"/>` +
        el("M126 36Q160 16 194 36Z", "#4b2f1c", `stroke="${NUIT}" stroke-width="2"`) +
        // Pieds
        el("M58 276L44 314H58L78 278ZM262 276L276 314H262L242 278Z", "#6b4325", `stroke="${NUIT}" stroke-width="2"`) +
        el(shell + hole, "url(#c1)", `fill-rule="evenodd" stroke="${NUIT}" stroke-width="3"`) +
        el("M44 39H276C290 39 298 46 299 62L299.4 72C298 52 290 45 276 44H44C30 45 22 52 20.6 72L21 62C22 46 30 39 44 39Z", "#fff3d6", 'fill-opacity=".8"') +
        `<circle cx="160" cy="160" r="123.5" fill="none" stroke="url(#c2)" stroke-width="9"/><circle cx="160" cy="160" r="128.6" fill="none" stroke="${NUIT}" stroke-width="1.6"/><circle cx="160" cy="160" r="119.4" fill="none" stroke="${NUIT}" stroke-width="2"/>` +
        `<path d="M73 78A118 118 0 0 1 128 46" fill="none" stroke="#fff" stroke-opacity=".6" stroke-width="3" stroke-linecap="round"/>` +
        // Boutons
        `<g stroke="${NUIT}" stroke-width="1.8"><circle cx="284" cy="66" r="12" fill="#4b2f1c"/><circle cx="36" cy="66" r="12" fill="#4b2f1c"/></g><path d="M284 57V66M36 66L43 60" stroke="${AMBRE}" stroke-width="2.6" stroke-linecap="round"/>` +
        ln("M26 252h20M26 259h20M26 266h20M274 252h20M274 259h20M274 266h20", "#6b4325", 2.4) +
        `<circle cx="277" cy="240" r="4.6" fill="#5c1a10" stroke="${NUIT}" stroke-width="1.4"/>`,
    ),
    frame(`<circle cx="277" cy="240" r="3.6" fill="#ff6a45"/>`, { frames: [{ opacity: 1, easing: "steps(1, end)" }, { opacity: 0.1, easing: "steps(1, end)" }, { opacity: 1 }], ms: 1800 }),
  ];
};

// ---------- Effets ----------
const parasites: EffectArt = {
  poster: 2.35,
  create(w, h) {
    const R = rng(7);
    const tile = (kind: number) => {
      const c = new OffscreenCanvas(170, 40);
      const x = c.getContext("2d")!;
      for (let y = 0; y < 40; y++) {
        const edge = 1 - Math.abs(y - 20) / 20;
        let i = 0;
        while (i < 170) {
          const run = R.i(1, 9);
          const v = R();
          if (v < edge * 0.85) {
            x.fillStyle = v < 0.13 ? CLAIR : v < 0.32 ? AMBRE : v < 0.46 ? AMBRE2 : "#4a4238";
            x.globalAlpha = kind ? 0.9 : 0.75;
            x.fillRect(i, y, run, 1);
          }
          i += run;
        }
      }
      return c;
    };
    const tiles = [tile(0), tile(1), tile(0), tile(1)];
    const lines = new OffscreenCanvas(4, Math.ceil(h));
    const lx = lines.getContext("2d")!;
    lx.fillStyle = "#000";
    for (let y = 0; y < h; y += 7) lx.fillRect(0, y, 4, 2.6);
    const dust = Array.from({ length: 70 }, () => [R.r(0, w), R.r(0, h), R.i(6, 34), R()]);
    return (ctx, t) => {
      const f = Math.floor(t * 12);
      ctx.imageSmoothingEnabled = false;
      // Neige éparse, renouvelée douze fois par seconde.
      ctx.fillStyle = CLAIR;
      dust.forEach(([x, y, l], i) => {
        const k = (i * 7 + f * 13) % 70;
        if (k > 26) return;
        ctx.globalAlpha = 0.16 + (k % 5) * 0.08;
        ctx.fillRect((x + f * 97) % w, (y + f * 211) % h, l, 4);
      });
      // Bande de perte de synchro qui remonte.
      const y = h - ((t / 5.2) % 1) * (h + 340);
      ctx.globalAlpha = 0.72;
      ctx.drawImage(tiles[f % 4], ((f * 53) % 30) - 30, y, w + 60, 150);
      ctx.globalAlpha = 0.4;
      ctx.drawImage(tiles[(f + 1) % 4], ((f * 31) % 40) - 40, y + 220, w + 80, 46);
      ctx.globalAlpha = 0.1;
      ctx.fillStyle = AMBRE;
      ctx.fillRect(0, y - 40, w, 330);
      // Décrochage bref.
      const g = t % 3.7;
      if (g < 0.24) {
        ctx.globalAlpha = 0.9;
        for (let i = 0; i < 4; i++) ctx.drawImage(tiles[(f + i) % 4], ((f * 71 + i * 90) % 200) - 200, ((f * 37 + i * 311) % h) | 0, w + 200, 12 + i * 5);
      }
      ctx.globalAlpha = 0.3;
      ctx.drawImage(lines, 0, 0, w, h);
      ctx.imageSmoothingEnabled = true;
    };
  },
};

// Phalènes attirées par un téléviseur resté allumé : trois battements d'aile, trois teintes.
const AILES: string[][] = [
  ["xx.....xx", "xxx.o.xxx", ".xxxoxxx.", "..xxoxx..", "..x.o.x.."],
  [".........", ".xx.o.xx.", ".xxxoxxx.", "..xxoxx..", "...xox..."],
  ["...x.x...", "...xox...", "...xox...", "...xox...", "....o...."],
];
const POSTE = [
  "....#......#....",
  ".....#....#.....",
  "......#..#......",
  "################",
  "#..............#",
  "#.          .#.#",
  "#.          .###",
  "#.          .#.#",
  "#.          .###",
  "#.          .#.#",
  "#.          .###",
  "#..............#",
  "################",
  "..##........##..",
  "..#..........#..",
];
const phalenes: EffectArt = {
  poster: 3.4,
  create(w, h) {
    const s = 10;
    const g = 5;
    const teintes: [string, string][] = [["#ead9b0", "#7d6a48"], ["#6fd694", "#2d5a40"], ["#ff9d5f", "#8a4424"]];
    const sprites = teintes.map(([aile, corps]) =>
      AILES.map((rows) => {
        const c = new OffscreenCanvas(9, 5);
        const x = c.getContext("2d")!;
        rows.forEach((r, j) =>
          [...r].forEach((ch, i) => {
            if (ch === ".") return;
            x.fillStyle = ch === "x" ? aile : corps;
            x.fillRect(i, j, 1, 1);
          }),
        );
        return c;
      }),
    );
    const R = rng(12);
    const LOOP = 24;
    const q = (v: number) => Math.round(v / g) * g;
    const px = q(w * 0.6);
    const py = h - POSTE.length * s;
    const [cx, cy] = [px + 7 * s, py + 7.5 * s];
    const coque = new OffscreenCanvas(16, POSTE.length);
    const kx = coque.getContext("2d")!;
    POSTE.forEach((row, j) =>
      [...row].forEach((ch, i) => {
        if (ch === " " || (ch === "." && (j < 4 || j > 11))) return;
        kx.fillStyle = ch === "#" ? (j < 3 || j > 12 ? "#6d5a3c" : j === 3 ? "#d8a662" : "#b98a4e") : "#6a4a29";
        kx.fillRect(i, j, 1, 1);
      }),
    );
    // Vitesses entières sur la boucle : aucun raccord visible.
    const vol = Array.from({ length: 26 }, (_, i) => ({
      r: 130 + (i / 26) ** 1.2 * 400,
      n: (R() < 0.5 ? -1 : 1) * (i < 8 ? R.i(3, 5) : R.i(1, 2)),
      a: R.r(0, Math.PI * 2),
      m: R.i(5, 11),
      p: R.r(0, Math.PI * 2),
      c: i % 3,
      z: i % 4 === 0 ? 8 : i % 3 ? 6 : 5,
    }));
    return (ctx, t0) => {
      const t = (t0 % LOOP) / LOOP;
      const f = Math.floor(t0 * 12);
      const W = Math.PI * 2;
      ctx.imageSmoothingEnabled = false;
      // Lueur tramée au sol et autour de l'écran : des points, pas un flou.
      ctx.fillStyle = "#7fc4b0";
      const pulse = 0.8 + 0.2 * Math.sin(t * W * 9) * Math.sin(t * W * 5);
      for (let y = -34; y < 10; y++)
        for (let x = -38 + (y & 1); x < 38; x += 2) {
          const d = Math.hypot(x, y * 1.1);
          if (d < 11 || d > 36 || ((x * 7 + y * 13) & 7) > (36 - d) / 4) continue;
          ctx.globalAlpha = 0.42 * pulse * (1 - d / 40);
          ctx.fillRect(cx + x * 10, cy + y * 10, 5, 5);
        }
      // Écran : neige lente sur fond clair.
      ctx.globalAlpha = 0.9;
      ctx.fillStyle = "#17352f";
      ctx.fillRect(px + 2 * s, py + 5 * s, 10 * s, 6 * s);
      for (let y = 0; y < 6; y++)
        for (let x = 0; x < 10; x++) {
          const k = (x * 31 + y * 57 + f * 17 + ((x * y * 13) % 11)) % 9;
          if (k > 4) continue;
          ctx.fillStyle = k < 1 ? "#eafff4" : k < 3 ? "#8fd6bf" : "#4a8f7d";
          ctx.fillRect(px + (2 + x) * s, py + (5 + y) * s, s, s);
        }
      ctx.globalAlpha = 1;
      ctx.drawImage(coque, px, py, 16 * s, POSTE.length * s);
      for (const v of vol) {
        const a = v.a + v.n * t * W;
        const r = v.r * (1 + 0.16 * Math.sin(v.m * t * W + v.p));
        const x = q(cx + Math.cos(a) * r * 0.74);
        const y = q(cy - 90 - v.r * 0.42 + Math.sin(a) * r * 0.62 + 14 * Math.sin(v.m * 2 * t * W + v.p));
        if (y > h - 16) continue;
        const pose = [0, 1, 2, 1][(f + v.c * 2 + v.m) % 4];
        ctx.globalAlpha = Math.max(0.45, 1.05 - v.r / 900);
        ctx.drawImage(sprites[v.c][pose], x - 4.5 * v.z, y - 2.5 * v.z, 9 * v.z, 5 * v.z);
      }
      ctx.globalAlpha = 1;
      ctx.imageSmoothingEnabled = true;
    };
  },
};

// ---------- Plaques ----------
// Un petit robot-lanterne traverse des ruines, la nuit.
const HERO = ["....ss....", ".....s....", ".tttttttt.", "tthhhhhhtt", "tkkakkakkt", "tkkakkakkt", "tttttttttt", "..cttttc..", ".cctttt.cc", "..tt..tt..", "..kk..kk.."];
const niveau = (): Layer[] => {
  const s = 8;
  const hill = (a: number, b: number, c: number) => (x: number) => a + b * Math.sin(x / c) + b * 0.5 * Math.sin(x / (c * 0.4) + 2);
  const far = hill(10, 2.4, 9);
  const near = hill(14, 1.6, 6);
  const land = pixels(80, 20, s, (x, y) => {
    if (y >= 17) return y === 17 ? "#6fb7a4" : y === 18 ? "#2b5a5c" : "#1b3a42";
    // Arches en ruine au loin.
    const u = (x - 34) % 9;
    if (x > 34 && x < 76 && y > 8 && y < 17) {
      if (u < 2) return u === 0 ? "#4a5f7c" : "#33455f";
      if (y === 9 && x < 66 && !(x > 50 && x < 55)) return "#4a5f7c";
      if (y === 10 && x < 66 && (u === 2 || u === 8)) return "#33455f";
    }
    if (y >= near(x)) return y < near(x) + 1 ? "#3c7f7a" : "#245254";
    if (y >= far(x)) return y < far(x) + 1 ? "#2b3d58" : "#1e2c44";
    return null;
  });
  const cloud = sprite(["......cccc......", "..cccccccccc....", "cccccccccccccccc"], { c: "#33455f" }, 7, 0, 0);
  const ledge = (x: number, y: number, w: number) => pixels(w, 3, 8, (i, j) => (j === 0 ? "#6fb7a4" : j === 1 ? "#4a5f7c" : (i + 1) % 3 ? "#33455f" : null), x, y);
  const gem = (k: number) => sprite(["..aa..", ".acca.", "accaad", "acaadd", ".aadd.", "..dd.."], { a: k ? CLAIR : AMBRE, c: "#fff", d: k ? AMBRE : AMBRE2 }, 5, 0, 0);
  const gems = (k: number) => [[338, 46], [420, 22]].map(([x, y]) => `<g transform="translate(${x} ${y})">${gem(k)}</g>`).join("");
  let moon = "";
  moon += pixels(9, 9, 7, (x, y) => (Math.hypot(x - 4, y - 4) < 4.5 && Math.hypot(x - 6.4, y - 3) > 3.6 ? (x < 1 ? "#d9c48c" : CLAIR) : null), 566, 8);
  return [
    plate(`<g fill="${CLAIR}">${[[240, 22], [312, 14], [470, 12], [520, 34], [548, 66], [290, 56], [622, 60]].map(([x, y]) => `<rect x="${x}" y="${y}" width="4" height="4"/>`).join("")}</g>` + moon),
    plate(`<g transform="translate(470 40)">${cloud}</g><g transform="translate(230 30) scale(.75)">${cloud}</g>`, bob(2.4, 0, 14)),
    plate(land + ledge(320, 84, 9) + ledge(404, 60, 8)),
    plate(gems(0), cel(0, 2, 0.9)),
    plate(gems(1), cel(1, 2, 0.9), true),
    plate(sprite(HERO, { s: "#ff5a3c", t: "#d9e4e6", h: "#ffffff", k: "#1a2230", a: AMBRE, c: "#8fa3ac" }, 6, 508, 70), { frames: [{ transform: "translateY(0%)", easing: "cubic-bezier(.2,.6,.4,1)" }, { transform: "translateY(-30%)", offset: 0.22, easing: "cubic-bezier(.6,0,.8,.4)" }, { transform: "translateY(0%)", offset: 0.44 }, { transform: "translateY(0%)" }], ms: 1700 }),
  ];
};
const balayage = (): Layer[] => {
  const wave = (ph: number) => {
    const pts: Pt[] = [];
    for (let x = 0; x <= 640; x += 5) {
      const u = (x - 150) / 490;
      const pulse = Math.exp(-(((u - 0.62) * 9) ** 2));
      pts.push([x, 80 + Math.sin(u * 26 + ph) * 13 * Math.max(0.2, 0.4 + u) + Math.sin(u * 95 + ph * 3) * 50 * pulse + Math.sin(u * 61) * 5 * (u > 0 ? 1 : 0.4)]);
    }
    return curve(pts);
  };
  const g = Array.from({ length: 20 }, (_, i) => `M${24 + i * 32} 0V160`).join("") + Array.from({ length: 5 }, (_, i) => `M0 ${16 + i * 32}H640`).join("");
  const scan = Array.from({ length: 40 }, (_, i) => `M0 ${i * 4 + 1}H640`).join("");
  return [
    plate(ln(g, AMBRE2, 1, 'stroke-opacity=".5"') + ln("M0 80H640M376 0V160", AMBRE2, 1.8, 'stroke-opacity=".8"') + ln(wave(0.6), AMBRE, 9, 'stroke-opacity=".16"') + ln(wave(0.6), AMBRE, 5, 'stroke-opacity=".3"') + ln(wave(0.6), CLAIR, 2.4)),
    plate(`<defs>${grad("sw", [[0, AMBRE, 0], [0.93, AMBRE, 0.34], [0.97, CLAIR, 0.95], [1, CLAIR, 0]], [0, 0, 1, 0])}</defs><rect x="0" y="0" width="190" height="160" fill="url(#sw)"/>`, { frames: [{ transform: "translateX(0%)" }, { transform: "translateX(100%)" }], ms: 3200 }, true),
    plate(ln(scan, "#000", 1.5, 'stroke-opacity=".45"')),
  ];
};

// ---------- Bannières ----------
const relief = (): Layer[] => {
  // Terrain en fil de fer, faces cachées par le remplissage de chaque bande.
  const a = noise1(5);
  const b = noise1(9);
  const H = (x: number, z: number) => {
    const side = Math.abs(x) / 14;
    const mass = smooth(0.06, 0.5, side);
    const ridge = 1 - Math.abs(2 * a(x * 0.5 + z * 0.62 + 40) - 1);
    return mass * (430 * ridge ** 1.6 + 230 * b(x * 1.1 - z * 0.6 + 70)) * (0.5 + 0.5 * smooth(0, 9, z));
  };
  const P = (x: number, z: number): Pt => {
    const k = 300 / (z * 26 + 60);
    return [512 + x * 74 * k, 226 + (150 - H(x, z)) * k];
  };
  let o = `<defs>${grad("sky", [[0, "#120b04"], [0.42, "#2a1705"], [0.45, "#0c0804"], [1, "#070502"]])}</defs><rect width="1024" height="512" fill="url(#sky)"/>`;
  const R = rng(8);
  let stars = "";
  for (let i = 0; i < 90; i++) stars += `M${n(R.r(0, 1024))} ${n(R.r(8, 190))}h${R() < 0.15 ? 3.4 : 1.8}`;
  o += ln(stars, CLAIR, 1.8, 'stroke-opacity=".7"');
  // Planète en fil de fer et son anneau.
  const [cx, cy, pr] = [664, 146, 74];
  const ringOf = (from: number, to: number, k: number) => curve(Array.from({ length: 41 }, (_, i): Pt => {
    const t = lerp(from, to, i / 40);
    const [x, y] = [Math.cos(t) * pr * k, Math.sin(t) * pr * k * 0.24];
    return [cx + x * 0.94 - y * -0.34, cy + y * 0.94 - x * 0.34];
  }));
  for (const k of [1.55, 1.68, 1.9]) o += ln(ringOf(Math.PI, Math.PI * 2, k), AMBRE, 1.6, 'stroke-opacity=".6"');
  o += `<circle cx="${cx}" cy="${cy}" r="${pr}" fill="#1a0e03" stroke="${CLAIR}" stroke-width="2.4"/><g transform="rotate(-20 ${cx} ${cy})">`;
  for (let i = 1; i < 8; i++) {
    const y = -pr + (i / 8) * pr * 2;
    const half = Math.sqrt(pr * pr - y * y);
    o += `<path d="M${n(cx - half)} ${n(cy + y)}A${n(half)} ${n(half * 0.24)} 0 0 0 ${n(cx + half)} ${n(cy + y)}" fill="none" stroke="${AMBRE}" stroke-width="1.4"/>`;
  }
  for (let i = 0; i < 6; i++) o += `<ellipse cx="${cx}" cy="${cy}" rx="${n(pr * Math.abs(Math.cos((i / 6) * Math.PI + 0.2)))}" ry="${pr}" fill="none" stroke="${AMBRE}" stroke-width="1.2" stroke-opacity=".75"/>`;
  o += "</g>";
  for (const k of [1.55, 1.68, 1.9]) o += ln(ringOf(0, Math.PI, k), CLAIR, 2);
  for (let z = 17; z >= 0; z -= 1) {
    const row: Pt[] = [];
    const next: Pt[] = [];
    for (let x = -14; x <= 14; x++) {
      row.push(P(x, z));
      next.push(P(x, z + 1));
    }
    const c = lerp(0.95, 0.2, z / 17);
    for (let i = 0; i < 28; i++) {
      const [p, q, r, s] = [row[i], row[i + 1], next[i + 1], next[i]];
      const lit = (q[1] - p[1]) / (Math.abs(q[0] - p[0]) + 1);
      o += `<path d="M${p.map(n)}L${q.map(n)}L${r.map(n)}L${s.map(n)}Z" fill="${lit > 0.25 ? "#2b1604" : lit < -0.25 ? "#140b03" : "#0b0703"}" stroke="${lit > 0.25 ? "#ffd27a" : AMBRE}" stroke-opacity="${Math.round(c * 100) / 100}" stroke-width="${n(lerp(1.9, 0.7, z / 17))}" stroke-linejoin="round"/>`;
    }
  }
  o += ln(Array.from({ length: 128 }, (_, i) => `M0 ${i * 4 + 2}H1024`).join(""), "#000", 1.3, 'stroke-opacity=".26"');
  return [banner(o), banner(`<rect width="1024" height="70" fill="${AMBRE}" fill-opacity=".07"/><rect y="66" width="1024" height="3" fill="${CLAIR}" fill-opacity=".12"/>`, { frames: [{ transform: "translateY(-14%)" }, { transform: "translateY(100%)" }], ms: 7000 }, true)];
};
const mire = (): Layer[] => {
  const cols = ["#e9e2cf", "#e2a93b", "#58a89a", "#5f9e58", "#b3557a", "#c8432f", "#37507f"];
  let o = `<rect width="1024" height="512" fill="#1b1a1c"/>`;
  let grid = "";
  for (let x = 0; x <= 1024; x += 64) grid += `M${x} 0V512`;
  for (let y = 0; y <= 512; y += 64) grid += `M0 ${y}H1024`;
  o += ln(grid, "#e9e2cf", 1.6, 'stroke-opacity=".5"');
  // Damier de bord.
  for (let i = 0; i < 16; i++) o += `<rect x="${i * 64}" y="64" width="64" height="16" fill="${i % 2 ? "#e9e2cf" : "#0c0c0d"}"/><rect x="${i * 64}" y="432" width="64" height="16" fill="${i % 2 ? "#0c0c0d" : "#e9e2cf"}"/>`;
  o += `<clipPath id="dk"><circle cx="512" cy="256" r="172"/></clipPath><g clip-path="url(#dk)"><rect x="320" y="60" width="400" height="400" fill="#0c0c0d"/>`;
  cols.forEach((c, i) => (o += `<rect x="${340 + i * 49.2}" y="60" width="49.6" height="176" fill="${c}"/>`));
  for (let i = 0; i < 6; i++) o += `<rect x="${340 + i * 57.4}" y="236" width="57.8" height="40" fill="rgb(${i * 47},${i * 46},${i * 43})"/>`;
  for (let i = 0; i < 60; i++) o += `<rect x="${n(340 + i * (3 + i * 0.045))}" y="276" width="${n(1 + (60 - i) * 0.028)}" height="62" fill="#e9e2cf"/>`;
  o += `<rect x="320" y="338" width="400" height="100" fill="#c8432f"/><rect x="320" y="338" width="400" height="34" fill="#e2a93b"/><path d="M512 236V276M492 256H532" stroke="#fff" stroke-width="3"/></g>`;
  o += `<circle cx="512" cy="256" r="172" fill="none" stroke="#e9e2cf" stroke-width="5"/>`;
  for (const x of [140, 884]) o += `<circle cx="${x}" cy="256" r="54" fill="#1b1a1c" stroke="#e9e2cf" stroke-width="3"/>` + Array.from({ length: 24 }, (_, i) => `<path d="M${x} 256L${n(x + 52 * Math.cos((i * Math.PI) / 12))} ${n(256 + 52 * Math.sin((i * Math.PI) / 12))}L${n(x + 52 * Math.cos((i * Math.PI) / 12 + 0.13))} ${n(256 + 52 * Math.sin((i * Math.PI) / 12 + 0.13))}Z" fill="#e9e2cf"/>`).join("");
  // Décrochage : bandes décalées.
  const tear = (y: number, h: number, dx: number, id: string) => `<clipPath id="${id}"><rect y="${y}" width="1024" height="${h}"/></clipPath><g clip-path="url(#${id})" transform="translate(${dx} 0)">${o}</g>`;
  const scan = ln(Array.from({ length: 128 }, (_, i) => `M0 ${i * 4 + 2}H1024`).join(""), "#000", 1.4, 'stroke-opacity=".28"');
  return [
    banner(o + tear(170, 12, 26, "t1") + tear(300, 22, -34, "t2") + tear(326, 6, 60, "t3") + scan),
    banner(tear(196, 26, 44, "t4") + tear(388, 14, -52, "t5") + scan, { frames: [{ opacity: 0, easing: "steps(1, end)" }, { opacity: 1, offset: 0.8, easing: "steps(1, end)" }, { opacity: 0, offset: 0.83, easing: "steps(1, end)" }, { opacity: 1, offset: 0.9, easing: "steps(1, end)" }, { opacity: 0, offset: 0.92 }, { opacity: 0 }], ms: 4200 }, true),
  ];
};

export default {
  layers: {
    serpent: snakeLayers,
    brasier: () => Array.from({ length: 6 }, (_, i) => frame(flames(i), cel(i, 6, 0.72), i > 0)),
    poste: tv,
    "niveau-un": niveau,
    balayage,
    relief,
    mire,
  },
  effects: { parasites, phalenes },
} satisfies ArtModule;
void glow;
