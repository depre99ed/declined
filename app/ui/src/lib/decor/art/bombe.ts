// Bombe : stickers détourés, peinture qui coule, ruban de chantier. Citron, framboise, bleu ciel, orange.
import type { ArtModule, EffectArt, Layer } from "../types";
import { at, banner, blot, bob, curve, el, frame, lerp, ln, n, noise1, plate, polar, rng, smooth, sway, TAU, type Pt, type Rng } from "./kit";

const CITRON = "#d9ff43";
const FRAMB = "#ff4b81";
const CIEL = "#39b5f5";
const ORANGE = "#ff8a2b";
const BLANC = "#fffaf0";
const NOIR = "#14110f";

/** Sticker : ombre courte, bord blanc de découpe, dessin. `sil` = silhouette de découpe. */
const sticker = (x: number, y: number, rot: number, s: number, sil: string, body: string): string =>
  at(x, y, rot, `<path d="${sil}" transform="translate(1.6 2.4)" fill="#000" fill-opacity=".5" stroke="#000" stroke-opacity=".5" stroke-width="7" stroke-linejoin="round"/><path d="${sil}" fill="${BLANC}" stroke="${BLANC}" stroke-width="6.4" stroke-linejoin="round"/>` + body, s);
const k = `stroke="${NOIR}" stroke-width="2" stroke-linejoin="round"`;

type Sticker = [sil: string, body: string];
const S = {
  eclair: ["M4 -19L-13 3H-3L-6 19L13 -5H3Z", el("M4 -19L-13 3H-3L-6 19L13 -5H3Z", CITRON, k) + ln("M2 -13L-7 0H-1", "#fff", 2)],
  crane: [
    "M0 -17C12 -17 17 -9 16 0C16 5 13 7 10 8V16H-10V8C-13 7 -16 5 -16 0C-17 -9 -12 -17 0 -17Z",
    el("M0 -17C12 -17 17 -9 16 0C16 5 13 7 10 8V16H-10V8C-13 7 -16 5 -16 0C-17 -9 -12 -17 0 -17Z", BLANC, k) + `<ellipse cx="-6.5" cy="-2" rx="4.6" ry="5.2" fill="${NOIR}"/><ellipse cx="6.5" cy="-2" rx="4.6" ry="5.2" fill="${NOIR}"/><circle cx="-6.5" cy="-1.4" r="1.8" fill="${FRAMB}"/><circle cx="6.5" cy="-1.4" r="1.8" fill="${FRAMB}"/>` + el("M0 3L-2.4 7H2.4Z", NOIR) + ln("M-4 10V16M0 10V16M4 10V16", NOIR, 1.8),
  ],
  cerise: [
    "M-9 1C-17 1 -18 15 -9 16C-3 17 -1 12 -1 9C0 15 5 18 10 15C17 11 14 0 6 1C5 -6 7 -12 15 -16C8 -19 0 -16 -3 -9C-4 -5 -4 -2 -9 1Z",
    ln("M-7 3C-4 -8 2 -13 10 -15M7 3C4 -5 6 -11 10 -15", "#2c7a37", 2.6) + el("M9 -15C2 -20 -6 -17 -8 -12C-1 -9 6 -10 9 -15Z", "#55c04f", k) + `<circle cx="-8" cy="9" r="7.6" fill="${FRAMB}" ${k}/><circle cx="7.6" cy="8.6" r="7.6" fill="${FRAMB}" ${k}/>` + ln("M-12 6.4Q-10.6 4.4 -8.6 4.4M4 6Q5.4 4 7.4 4", "#fff", 1.9),
  ],
  manette: [
    "M-12 -9H12C18 -9 21 9 17 12C13 14 10 5 6 5H-6C-10 5 -13 14 -17 12C-21 9 -18 -9 -12 -9Z",
    el("M-12 -9H12C18 -9 21 9 17 12C13 14 10 5 6 5H-6C-10 5 -13 14 -17 12C-21 9 -18 -9 -12 -9Z", CIEL, k) + ln("M-10 -5V1M-13 -2H-7", NOIR, 2.6) + `<circle cx="8" cy="-4.4" r="2.1" fill="${CITRON}"/><circle cx="12" cy="-0.6" r="2.1" fill="${FRAMB}"/><rect x="-2.6" y="-5.6" width="5.2" height="2.2" rx="1.1" fill="${NOIR}"/>`,
  ],
  de: ["M0 -17L15 -9V8L0 17L-15 8V-9Z", el("M0 -17L15 -9L0 -1L-15 -9Z", "#ffb36b", k) + el("M-15 -9L0 -1V17L-15 8Z", ORANGE, k) + el("M15 -9L0 -1V17L15 8Z", "#c75d12", k) + `<g fill="${NOIR}"><ellipse cx="0" cy="-9" rx="2.6" ry="1.6"/><ellipse cx="-10.6" cy="-1.6" rx="1.7" ry="2.3"/><ellipse cx="-7.4" cy="4.4" rx="1.7" ry="2.3"/><ellipse cx="-4.2" cy="10.4" rx="1.7" ry="2.3"/><ellipse cx="4.6" cy="9.6" rx="1.7" ry="2.3"/><ellipse cx="10.6" cy="-0.6" rx="1.7" ry="2.3"/></g>`],
  flamme: ["M0 18C-12 18 -16 9 -13 0C-11 -5 -8 -6 -8 -12C-3 -10 -2 -7 -1 -4C2 -8 2 -13 0 -19C10 -14 15 -4 14 5C13 13 8 18 0 18Z", el("M0 18C-12 18 -16 9 -13 0C-11 -5 -8 -6 -8 -12C-3 -10 -2 -7 -1 -4C2 -8 2 -13 0 -19C10 -14 15 -4 14 5C13 13 8 18 0 18Z", ORANGE, k) + el("M0 15C-6 15 -8 10 -6 5C-4 2 -1 2 0 -3C5 1 8 5 7 9C6 13 4 15 0 15Z", CITRON)],
  bulle: ["M-17 -11C-6 -17 10 -16 17 -9C20 0 14 8 3 9L-6 17L-5 9C-15 8 -21 -2 -17 -11Z", el("M-17 -11C-6 -17 10 -16 17 -9C20 0 14 8 3 9L-6 17L-5 9C-15 8 -21 -2 -17 -11Z", FRAMB, k) + ln("M-8 -9L-6.6 -1M0 -10V-2M8 -9L6.6 -1", BLANC, 3.6) + `<circle cx="-6" cy="4" r="2" fill="${BLANC}"/><circle cx="0" cy="3.4" r="2" fill="${BLANC}"/><circle cx="6" cy="4" r="2" fill="${BLANC}"/>`],
  champi: ["M0 -16C12 -16 18 -7 17 0C16 3 9 4 7 3V13C5 17 -5 17 -7 13V3C-9 4 -16 3 -17 0C-18 -7 -12 -16 0 -16Z", el("M-7 0H7V13C5 17 -5 17 -7 13Z", BLANC, k) + el("M0 -16C12 -16 18 -7 17 0C12 5 -12 5 -17 0C-18 -7 -12 -16 0 -16Z", CIEL, k) + `<g fill="${BLANC}"><ellipse cx="-8" cy="-6" rx="3.8" ry="3"/><ellipse cx="4" cy="-10.6" rx="3.6" ry="2.6"/><ellipse cx="10.4" cy="-3" rx="3" ry="2.4"/></g>` + ln("M-3 8V10M3 8V10", NOIR, 2)],
  etoile: ["M0 -18L5 -6L18 -5L8 3L12 16L0 9L-12 16L-8 3L-18 -5L-5 -6Z", el("M0 -18L5 -6L18 -5L8 3L12 16L0 9L-12 16L-8 3L-18 -5L-5 -6Z", CITRON, k) + ln("M-5 -1L-3 1M-3 -1L-5 1M3 -1L5 1M5 -1L3 1M-3 5Q0 3.4 3 5", NOIR, 1.7)],
  coeur: ["M0 16C-10 9 -18 3 -17 -6C-16 -15 -5 -16 0 -8C5 -16 16 -15 17 -6C18 3 10 9 0 16Z", el("M0 16C-10 9 -18 3 -17 -6C-16 -15 -5 -16 0 -8C5 -16 16 -15 17 -6C18 3 10 9 0 16Z", FRAMB, k) + ln("M0 -8L-4 -1L3 3L-1 9", NOIR, 2.4) + ln("M-13 -6Q-12.4 -10 -9 -10.6", "#fff", 2.2)],
} satisfies Record<string, Sticker>;

/** Brouillard de bombe : petits points plus denses au centre. */
const spray = (pts: Pt[], spread: number, count: number, R: Rng, color: string, size = 1.1) => {
  let d = "";
  for (let i = 0; i < count; i++) {
    const p = R.pick(pts);
    const [x, y] = polar(p[0], p[1], spread * R() ** 1.4, R.r(0, 360));
    const r = size * R.r(0.4, 1.3);
    d += `M${n(x - r)} ${n(y)}a${n(r)} ${n(r)} 0 1 0 ${n(r * 2)} 0a${n(r)} ${n(r)} 0 1 0 ${n(-r * 2)} 0`;
  }
  return el(d, color);
};
const drip = (x: number, y: number, len: number, w: number, color: string) => el(`M${n(x - w)} ${n(y)}C${n(x - w * 0.6)} ${n(y + len * 0.25)} ${n(x - w * 0.5)} ${n(y + len * 0.6)} ${n(x - w * 0.62)} ${n(y + len - w)}A${n(w * 0.66)} ${n(w * 0.72)} 0 1 0 ${n(x + w * 0.62)} ${n(y + len - w)}C${n(x + w * 0.5)} ${n(y + len * 0.6)} ${n(x + w * 0.6)} ${n(y + len * 0.25)} ${n(x + w)} ${n(y)}Z`, color);

// ---------- Effet : coulures ----------
const coulures: EffectArt = {
  poster: 5.5,
  create(w, h) {
    const R = rng(29);
    const N = 17;
    const cols = [CITRON, FRAMB, CIEL];
    const mk = (layer: number) =>
      Array.from({ length: N }, (_, i) => {
        const x = ((i + 0.5) / N) * w;
        const side = Math.abs(x / w - 0.5) * 2;
        // Long sur les bords, court au centre : le nom et la bio restent dégagés.
        const max = lerp(70, 190, R()) + smooth(0.72, 1, side) * h * R.r(0.12, 0.5);
        return { x: x + R.r(-9, 9), wd: R.r(13, 25), max: max * (layer ? 0.72 : 1), d: R.r(0, 1.8), v: R.r(1.6, 3.4) };
      });
    const layers = [2, 1, 0].map((l) => ({ c: cols[l], drops: mk(l), base: [26, 44, 64][l], d: l * 0.9 }));
    const LOOP = 15;
    const edge = noise1(4);
    return (ctx, t0) => {
      const t = t0 % LOOP;
      const out = smooth(12.6, 14.8, t);
      layers.forEach((L, li) => {
        const a = Math.max(0, t - L.d);
        const base = (L.base + 26) * (1 - Math.exp(-a * 1.7)) - 26;
        const path = new Path2D();
        path.moveTo(-10, -30);
        for (let x = -10; x <= w + 10; x += 20) path.lineTo(x, base + edge(x * 0.03 + li * 9) * 20);
        path.lineTo(w + 10, -30);
        path.closePath();
        const shine = new Path2D();
        for (const d of L.drops) {
          const q = Math.max(0, a - d.d);
          const len = d.max * (1 - Math.exp(-q / d.v)) + base;
          if (len < 6) continue;
          const wd = d.wd / 2;
          path.moveTo(d.x - wd * 2.2, base - 4);
          path.bezierCurveTo(d.x - wd * 0.9, base + 4, d.x - wd * 0.72, base + 22, d.x - wd * 0.72, Math.max(base + 24, len - wd));
          path.arc(d.x, Math.max(base + 24, len - wd * 0.4), wd * 0.98, Math.PI * 0.94, Math.PI * 0.06, true);
          path.bezierCurveTo(d.x + wd * 0.72, base + 22, d.x + wd * 0.9, base + 4, d.x + wd * 2.2, base - 4);
          path.closePath();
          shine.moveTo(d.x - wd * 0.3, Math.max(base + 12, len - wd * 3.4));
          shine.lineTo(d.x - wd * 0.42, Math.max(base + 16, len - wd * 0.7));
        }
        ctx.globalAlpha = (1 - out) * 0.96;
        ctx.save();
        ctx.translate(0, out * 40);
        ctx.fillStyle = "rgba(0,0,0,.35)";
        ctx.translate(3, 5);
        ctx.fill(path);
        ctx.translate(-3, -5);
        ctx.fillStyle = L.c;
        ctx.fill(path);
        ctx.strokeStyle = "#fff";
        ctx.lineCap = "round";
        ctx.lineWidth = 2.6;
        ctx.globalAlpha *= 0.75;
        ctx.stroke(shine);
        ctx.restore();
      });
    };
  },
};

// ---------- Plaques ----------
const tape = (id: string, w: number, h: number, bg: string, seed: number) => {
  const R = rng(seed);
  let o = `<clipPath id="${id}"><path d="M0 0H${w}V${h}H0Z"/></clipPath><path d="M-3 4H${w + 3}V${h + 5}H-3Z" fill="#000" fill-opacity=".45"/><g clip-path="url(#${id})"><rect width="${w}" height="${h}" fill="${bg}"/>`;
  for (let x = -40; x < w + 40; x += 46) o += el(`M${x} ${h}L${x + 25} 0H${x + 48}L${x + 23} ${h}Z`, NOIR);
  // Plis et reflets.
  for (let i = 0; i < 9; i++) {
    const x = R.r(0, w);
    o += ln(`M${n(x)} 0L${n(x + R.r(-9, 9))} ${h}`, "#fff", R.r(0.8, 2.4), 'stroke-opacity=".32"') + ln(`M${n(x + 3)} 0L${n(x + 3 + R.r(-9, 9))} ${h}`, "#000", R.r(1, 3), 'stroke-opacity=".28"');
  }
  return o + `<rect width="${w}" height="3" fill="#fff" fill-opacity=".45"/><rect y="${h - 4}" width="${w}" height="4" fill="#000" fill-opacity=".28"/></g>`;
};

const wig = (deg: number, s: number, x: number, y: number, ph: number) => sway(deg, s, `${n((x / 320) * 100)}% ${n((y / 320) * 100)}%`, ph);

export default {
  layers: {
    stickers: () => {
      const seq: [keyof typeof S, number, number, number][] = [
        ["manette", 178, 9, 1],
        ["champi", 214, 8, 1],
        ["de", 246, -14, 1.02],
        ["bulle", 280, 6, 1.02],
        ["etoile", 313, -12, 1.08],
        ["cerise", 24, 14, 1.06],
        ["eclair", 58, 12, 1.12],
        ["coeur", 90, 16, 1],
        ["flamme", 122, -6, 1.04],
        ["eclair", 150, -30, 0.84],
        ["crane", 349, -8, 1.18],
      ];
      const put = ([name, a, rot, s]: (typeof seq)[number]) => {
        const [x, y] = polar(160, 160, 135, a);
        return { x, y, g: sticker(x, y, rot, s * 1.3, S[name][0], S[name][1]) };
      };
      const all = seq.map(put);
      const moving = new Set([3, 6, 10]);
      return [
        frame(all.filter((_, i) => !moving.has(i)).map((p) => p.g).join("")),
        ...[...moving].map((i, j) => frame(all[i].g, wig(7, 2.2 + j * 0.5, all[i].x, all[i].y, j * 0.3))),
      ];
    },
    couronne: () => {
      const R = rng(14);
      const arcPts: Pt[] = Array.from({ length: 60 }, (_, i) => polar(160, 160, 137, 62 + (i / 59) * 236));
      let o = spray(arcPts, 24, 900, R, FRAMB, 0.95);
      // Trait de bombe : épais, bord doux par points, coulures.
      const line = curve(arcPts.map(([x, y], i) => [x + Math.sin(i * 0.5) * 1.6, y + Math.cos(i * 0.4) * 1.6] as Pt));
      o += ln(line, FRAMB, 19) + ln(line, "#ff7ea4", 5, 'stroke-opacity=".8"');
      const drips = [[74, 24, 5], [99, 36, 5.4], [122, 15, 4], [160, 18, 5], [184, 21, 4.4], [214, 26, 5.2], [246, 14, 4]].map(([x, len, w]) => drip(x, 160 + Math.sqrt(Math.max(0, 137 ** 2 - (x - 160) ** 2)) + 2, Math.min(len, 157 - Math.sqrt(Math.max(0, 137 ** 2 - (x - 160) ** 2))), w, FRAMB)).join("");
      const c = "M84 78L70 14L112 44L146 -2L186 41L236 6L236 74C190 62 134 62 84 78Z";
      const crown =
        spray([[90, 40], [150, 30], [220, 40], [160, 60]], 58, 420, R, CITRON, 0.9) +
        `<g transform="translate(3 4)">${el(c, "#000", 'fill-opacity=".45" stroke="#000" stroke-opacity=".45" stroke-width="13" stroke-linejoin="round"')}</g>` +
        el(c, NOIR, `stroke="${NOIR}" stroke-width="15" stroke-linejoin="round"`) + el(c, CITRON, `stroke="${CITRON}" stroke-width="5" stroke-linejoin="round"`) +
        ln("M82 26L108 52L146 10L183 50L226 20", "#fff", 3.4, 'stroke-opacity=".9"') +
        el("M93 72C138 58 190 58 230 68L231 57C188 48 136 48 90 61Z", ORANGE) +
        [[70, 13], [146, 5], [236, 9]].map(([x, y]) => `<circle cx="${x}" cy="${y}" r="7" fill="${CIEL}" stroke="${NOIR}" stroke-width="3.4"/>`).join("") +
        ln("M118 57l7 -6l7 5l-7 6zM156 53l8 -7l8 6l-8 7zM196 56l7 -6l7 6l-7 6z", NOIR, 2.2);
      return [frame(o + drips), frame(at(160, 65, -9, `<g transform="translate(-160 -55) scale(.94)">${crown}</g>`), sway(1.8, 3.4, "48% 24%"))];
    },
    ruban: () => [
      plate(at(150, 176, -19, tape("ta", 560, 44, "#ffc61a", 3)), bob(0, 1.4, 5)),
      plate(at(236, -8, 15, tape("tb", 520, 46, CITRON, 8)), bob(0, -1.4, 4.4, 0.2)),
      plate(sticker(560, 86, 10, 1.9, S.crane[0], S.crane[1]) + sticker(454, 40, -12, 1.25, S.flamme[0], S.flamme[1]), sway(2, 4, "88% 54%")),
    ],
    bombage: () => {
      const R = rng(6);
      const line = (pts: Pt[], c: string, w: number, seed: number) => {
        const Q = rng(seed);
        const dense: Pt[] = [];
        for (let i = 0; i < pts.length - 1; i++) for (let j = 0; j < 14; j++) dense.push([lerp(pts[i][0], pts[i + 1][0], j / 14), lerp(pts[i][1], pts[i + 1][1], j / 14)]);
        return spray(dense, w * 1.7, dense.length * 11, Q, c, 1) + ln(curve(pts), c, w);
      };
      const star: Pt[] = [[452, 132], [494, 22], [534, 134], [438, 64], [552, 62], [452, 132]];
      const starLine = star.map((p, i) => (i ? `L${p[0]} ${p[1]}` : `M${p[0]} ${p[1]}`)).join("");
      const dense: Pt[] = star.slice(0, -1).flatMap((p, i) => Array.from({ length: 20 }, (_, j): Pt => [lerp(p[0], star[i + 1][0], j / 20), lerp(p[1], star[i + 1][1], j / 20)]));
      return [
        plate(line([[230, 104], [262, 60], [292, 108], [326, 56], [356, 112], [392, 66]], FRAMB, 13, 2) + drip(292, 110, 34, 5, FRAMB) + drip(356, 114, 26, 4.6, FRAMB) + drip(231, 106, 22, 4, FRAMB)),
        plate(spray(dense, 20, 900, R, CITRON, 1.1) + ln(starLine, CITRON, 12) + ln(starLine, "#f4ffc0", 3, 'stroke-opacity=".9"') + drip(453, 134, 24, 5, CITRON) + drip(534, 136, 20, 5, CITRON) + drip(494, 72, 50, 4, CITRON)),
        plate(line([[592, 128], [592, 40]], CIEL, 13, 9) + line([[566, 68], [592, 34], [618, 68]], CIEL, 13, 10) + drip(592, 128, 28, 5, CIEL), bob(0, 1.4, 2.4)),
      ];
    },
    palissade: () => {
      const R = rng(31);
      let o = `<rect width="1024" height="512" fill="#1f1c1e"/>`;
      for (let i = 0; i < 12; i++) {
        const x = i * 88 - 10;
        o += `<rect x="${x}" width="86" height="512" fill="${["#2a2628", "#252124", "#2e2a2b"][i % 3]}"/>`;
        let g = "";
        for (let j = 0; j < 7; j++) g += `M${n(x + R.r(6, 80))} -10Q${n(x + R.r(0, 86))} 260 ${n(x + R.r(6, 80))} 520`;
        o += ln(g, "#000", 1.2, 'stroke-opacity=".34"') + `<circle cx="${x + 43}" cy="${R.i(24, 60)}" r="4" fill="#0f0d0e"/><circle cx="${x + 43}" cy="${R.i(450, 490)}" r="4" fill="#0f0d0e"/>`;
      }
      const torn = (x: number, y: number, w: number, h: number, seed: number): string => {
        const Q = rng(seed);
        const p: Pt[] = [];
        for (let i = 0; i <= 14; i++) p.push([x + (w * i) / 14, y + Q.r(-3, 3)]);
        for (let i = 1; i <= 16; i++) p.push([x + w + Q.r(-8, 4), y + (h * i) / 16]);
        for (let i = 13; i >= 0; i--) p.push([x + (w * i) / 14, y + h + Q.r(-16, 6)]);
        for (let i = 15; i >= 1; i--) p.push([x + Q.r(-3, 6), y + (h * i) / 16]);
        return "M" + p.map((q) => q.map(n).join(" ")).join("L") + "Z";
      };
      const poster = (id: string, x: number, y: number, w: number, h: number, rot: number, bg: string, art: string, seed: number) => {
        const d = torn(0, 0, w, h, seed);
        const Q = rng(seed + 1);
        let wr = "";
        for (let i = 0; i < 7; i++) wr += `M${n(Q.r(0, w))} ${n(Q.r(0, h))}l${n(Q.r(-50, 50))} ${n(Q.r(30, 110))}`;
        return at(x, y, rot, `<path d="${d}" transform="translate(5 7)" fill="#000" fill-opacity=".45"/><path d="${d}" fill="#efe8da" stroke="#efe8da" stroke-width="5" stroke-linejoin="round"/><clipPath id="${id}"><path d="${d}"/></clipPath><g clip-path="url(#${id})"><rect width="${w}" height="${h}" fill="${bg}"/>${art}${ln(wr, "#fff", 2.4, 'stroke-opacity=".2"')}${ln(wr, "#000", 1.2, 'stroke-opacity=".28" transform="translate(2.4 1)"')}</g>`);
      };
      let rays = "";
      for (let i = 0; i < 18; i++) {
        const [a, b] = [polar(120, 170, 340, i * 20), polar(120, 170, 340, i * 20 + 10)];
        rays += `M120 170L${a.map(n).join(" ")}L${b.map(n).join(" ")}Z`;
      }
      let half = "";
      for (let y = 0; y < 26; y++) for (let x = 0; x < 20; x++) half += ((r) => `M${n(x * 13 + (y % 2) * 6.5 - r)} ${n(y * 13)}a${n(r)} ${n(r)} 0 1 0 ${n(r * 2)} 0a${n(r)} ${n(r)} 0 1 0 ${n(-r * 2)} 0`)(0.4 + 6 * (y / 26));
      o += poster("pa", 60, 66, 230, 340, -4, CIEL, el(rays, "#1c7fc0") + `<g transform="translate(120 172) scale(4.7)">${S.crane[1]}</g>`, 4);
      o += poster("pb", 316, 40, 220, 330, 3, FRAMB, el(half, "#c81f56") + `<g transform="translate(110 160) scale(6)">${S.eclair[1]}</g>`, 9);
      o += poster("pc", 560, 92, 250, 320, -2, CITRON, Array.from({ length: 9 }, (_, i) => `<circle cx="125" cy="165" r="${200 - i * 22}" fill="${i % 2 ? CITRON : NOIR}"/>`).join("") + `<g transform="translate(125 165) scale(1.9)">${S.coeur[1]}</g>`, 15);
      o += poster("pd", 826, 40, 190, 300, 5, ORANGE, `<g transform="translate(95 150) scale(4.8) rotate(-8)">${S.manette[1]}</g>` + ln("M0 40H220M0 52H220M0 250H220M0 262H220", NOIR, 5), 21);
      // Lettrage de bombe, sans mot : un trait continu.
      const tag = "M96 372C150 250 196 262 188 330C180 392 126 402 148 344C172 286 268 262 286 312C300 356 238 400 262 350C290 296 380 254 392 306C402 352 340 394 366 346C404 286 470 262 486 304C500 344 452 378 474 338C508 286 610 262 640 300C672 342 560 390 610 402C690 416 760 330 900 322";
      const Q = rng(41);
      const cloud: Pt[] = Array.from({ length: 50 }, () => [Q.r(90, 900), Q.r(270, 400)]);
      o += spray(cloud, 50, 500, Q, BLANC, 1.2) + `<g transform="translate(4 6)">${ln(tag, "#000", 26, 'stroke-opacity=".4"')}</g>` + ln(tag, NOIR, 27) + ln(tag, BLANC, 16);
      for (const [x, y, l] of [[152, 388, 60], [262, 384, 90], [366, 374, 54], [474, 366, 100], [612, 408, 70], [838, 334, 88]]) o += drip(x, y - 6, l, 6, BLANC);
      o += sticker(726, 408, -10, 1.8, S.etoile[0], S.etoile[1]) + sticker(540, 96, 14, 1.5, S.cerise[0], S.cerise[1]) + sticker(300, 120, -16, 1.5, S.bulle[0], S.bulle[1]) + sticker(906, 392, 12, 1.7, S.champi[0], S.champi[1]) + sticker(58, 120, 10, 1.5, S.flamme[0], S.flamme[1]);
      let sp = "";
      for (let i = 0; i < 40; i++) sp += blot(R.r(0, 1024), R.r(0, 512), R.r(0.8, 4), R, 0.3, 7);
      o += el(sp, CITRON, 'fill-opacity=".8"');
      return [banner(o)] as Layer[];
    },
  },
  effects: { coulures },
} satisfies ArtModule;
void TAU;
