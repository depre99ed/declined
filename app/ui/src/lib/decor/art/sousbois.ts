// Sous-bois : planches d'herbier. Mousse, sauge, os, ocre et rouille ; trait brun fin.
import type { ArtModule, EffectArt, Layer } from "../types";
import { arcLine, at, banner, bez, blot, bob, bramble, curve, el, frame, glow, grad, heading, leaf, lerp, ln, n, normal, off, plate, polar, rgrad, ribbon, rng, smooth, sway, TAU, type Line, type Pt, type Rng } from "./kit";

const ENCRE = "#1b1a12";
const FORET = "#2d4a30";
const MOUSSE = "#5d8748";
const SAUGE = "#9dbd7c";
const PALE = "#dfe9bf";
const OS = "#f1e8d2";
const OCRE = "#d9963c";
const ROUILLE = "#a8482a";
const BAIE = "#3a2140";

/** Fronde de fougère : pennes découpées de part et d'autre d'une tige. */
function frond(l: Line, len: number, count: number, c: [string, string, string], inner = 1, tip = true): string {
  let back = "";
  let front = "";
  let veins = "";
  for (let i = 0; i < count; i++) {
    const t = 0.05 + (i / count) * 0.93;
    const [x, y] = l(t);
    const h = heading(l, t) + 90;
    const size = len * Math.sin(Math.PI * Math.min(1, 0.2 + t * 0.8)) ** 0.8;
    for (const s of [1, -1]) {
      const L = size * (s === -1 ? inner : 1);
      if (L < 3) continue;
      // Penne dentelée : lobes de plus en plus courts.
      const lobes = Math.max(3, Math.round(L / 4));
      let a = "M0 0";
      let b = "";
      for (let k = 0; k < lobes; k++) {
        const u0 = k / lobes;
        const u1 = (k + 1) / lobes;
        const w = L * 0.2 * (1 - u0 * 0.72);
        a += `Q${n(-w * 1.25)} ${n(-L * (u0 + 0.35 / lobes))} ${n(-w * 0.55 * (1 - u1 * 0.6))} ${n(-L * u1)}`;
        b = `Q${n(w * 1.25)} ${n(-L * (u0 + 0.75 / lobes))} ${n(w * 0.55 * (1 - u0 * 0.6))} ${n(-L * u0)}` + b;
      }
      const g = at(x, y, h + s * lerp(74, 44, t), el(a + `L0 ${n(-L * 1.03)}` + b + "Z", s === 1 ? c[0] : c[1]) + ln(`M0 0L0 ${n(-L * 0.86)}`, c[2], 0.7, 'stroke-opacity=".8"'));
      if (s === 1) front += g;
      else back += g;
    }
  }
  veins += el(ribbon(l, (t) => lerp(3.4, 1, t), 30), c[2]);
  if (tip) {
    // Crosse enroulée.
    const [x, y] = l(1);
    let d = "";
    for (let i = 0; i <= 30; i++) {
      const u = i / 30;
      const r = 7.4 * (1 - u * 0.82);
      const a = u * 9.4;
      d += `${i ? "L" : "M"}${n(7.4 - r * Math.cos(a))} ${n(-r * Math.sin(a))}`;
    }
    veins += at(x, y, heading(l, 1) + 90, ln(d, c[2], 4.4) + ln(d, c[0], 2.4));
  }
  return back + front + veins;
}

const petal5 = (x: number, y: number, r: number, rot: number, c = OS, core = OCRE) =>
  at(x, y, rot, Array.from({ length: 5 }, (_, i) => `<g transform="rotate(${i * 72})">${el(`M0 0C${n(-r * 0.7)} ${n(-r * 0.3)} ${n(-r * 0.55)} ${n(-r)} 0 ${n(-r * 0.92)}C${n(r * 0.55)} ${n(-r)} ${n(r * 0.7)} ${n(-r * 0.3)} 0 0Z`, c, `stroke="${ENCRE}" stroke-width=".9"`)}</g>`).join("") + `<circle r="${n(r * 0.24)}" fill="${core}" stroke="${ENCRE}" stroke-width=".7"/>`);

const moth = (x: number, y: number, rot: number, s: number): string => {
  const half = `${el("M2 -7C10 -20 27 -25 35 -20C36 -10 28 1 16 3C9 4 4 1 2 -2Z", "#c9b48a", `stroke="${ENCRE}" stroke-width="1.3"`)}${el("M2 0C10 2 22 3 24 10C22 18 12 20 6 14C3 10 2 5 2 0Z", "#e2d3ac", `stroke="${ENCRE}" stroke-width="1.3"`)}${el("M12 -14C18 -19 26 -21 32 -18C32 -14 30 -11 27 -8C22 -13 17 -14 12 -14Z", "#8a6a44")}<circle cx="21" cy="-9" r="4" fill="${ROUILLE}" stroke="${OS}" stroke-width="1.3"/><circle cx="21" cy="-9" r="1.5" fill="${ENCRE}"/><circle cx="15" cy="10" r="2.6" fill="${ROUILLE}"/>${ln("M5 -4L29 -15M5 -2L26 -5M4 3L19 13", ENCRE, 0.6, 'stroke-opacity=".5"')}`;
  return at(x, y, rot, half + `<g transform="scale(-1 1)">${half}</g>` + el("M0 -11C4 -9 4 -2 3 4C2.4 10 1.4 14 0 17C-1.4 14 -2.4 10 -3 4C-4 -2 -4 -9 0 -11Z", "#6b4a2c", `stroke="${ENCRE}" stroke-width="1.2"`) + ln("M-3 -1H3M-2.8 4H2.8M-2.2 9H2.2", ENCRE, 0.8) + ln("M-1 -11C-4 -18 -10 -21 -14 -21M1 -11C4 -18 10 -21 14 -21", ENCRE, 1.3) + ln("M-1 -11C-4 -18 -10 -21 -14 -21M1 -11C4 -18 10 -21 14 -21", OS, 0.6), s);
};

type Cap = "amanite" | "coprin" | "girolle" | "bolet" | "mycene";
function shroom(kind: Cap, h: number, R: Rng): string {
  const st = `stroke="${ENCRE}" stroke-width="1.3" stroke-linejoin="round"`;
  const b = R.r(-h * 0.1, h * 0.1);
  const stem = (w: number, c: string, top = h * 0.72) => el(`M${n(-w)} 2Q${n(-w * 0.62 + b)} ${n(-top * 0.5)} ${n(b - w * 0.6)} ${n(-top)}H${n(b + w * 0.6)}Q${n(w * 0.62 + b)} ${n(-top * 0.5)} ${n(w)} 2Z`, c, st);
  if (kind === "amanite")
    return stem(h * 0.11, OS) + el(`M${n(b - h * 0.17)} ${n(-h * 0.5)}Q${n(b)} ${n(-h * 0.38)} ${n(b + h * 0.17)} ${n(-h * 0.5)}L${n(b)} ${n(-h * 0.58)}Z`, PALE, st) + el(`M${n(b - h * 0.44)} ${n(-h * 0.66)}C${n(b - h * 0.42)} ${n(-h * 0.92)} ${n(b - h * 0.2)} ${n(-h * 1.05)} ${n(b)} ${n(-h * 1.05)}C${n(b + h * 0.2)} ${n(-h * 1.05)} ${n(b + h * 0.42)} ${n(-h * 0.92)} ${n(b + h * 0.44)} ${n(-h * 0.66)}Q${n(b)} ${n(-h * 0.54)} ${n(b - h * 0.44)} ${n(-h * 0.66)}Z`, ROUILLE, st) + `<g fill="${OS}"><ellipse cx="${n(b - h * 0.2)}" cy="${n(-h * 0.8)}" rx="${n(h * 0.06)}" ry="${n(h * 0.045)}"/><ellipse cx="${n(b + h * 0.06)}" cy="${n(-h * 0.92)}" rx="${n(h * 0.07)}" ry="${n(h * 0.045)}"/><ellipse cx="${n(b + h * 0.24)}" cy="${n(-h * 0.76)}" rx="${n(h * 0.055)}" ry="${n(h * 0.045)}"/><ellipse cx="${n(b + h * 0.02)}" cy="${n(-h * 0.73)}" rx="${n(h * 0.045)}" ry="${n(h * 0.035)}"/></g>`;
  if (kind === "coprin")
    return stem(h * 0.06, OS, h * 0.6) + el(`M${n(b - h * 0.17)} ${n(-h * 0.36)}C${n(b - h * 0.2)} ${n(-h * 0.8)} ${n(b - h * 0.08)} ${n(-h)} ${n(b)} ${n(-h)}C${n(b + h * 0.08)} ${n(-h)} ${n(b + h * 0.2)} ${n(-h * 0.8)} ${n(b + h * 0.17)} ${n(-h * 0.36)}L${n(b + h * 0.1)} ${n(-h * 0.42)}L${n(b + h * 0.04)} ${n(-h * 0.34)}L${n(b - h * 0.04)} ${n(-h * 0.42)}L${n(b - h * 0.1)} ${n(-h * 0.34)}Z`, "#cfc3a2", st) + ln(`M${n(b - h * 0.1)} ${n(-h * 0.44)}Q${n(b - h * 0.1)} ${n(-h * 0.7)} ${n(b - h * 0.03)} ${n(-h * 0.92)}M${n(b + h * 0.1)} ${n(-h * 0.46)}Q${n(b + h * 0.1)} ${n(-h * 0.7)} ${n(b + h * 0.03)} ${n(-h * 0.92)}M${n(b)} ${n(-h * 0.46)}V${n(-h * 0.88)}`, ENCRE, 0.8, 'stroke-opacity=".6"');
  if (kind === "girolle")
    return el(`M${n(-h * 0.09)} 2C${n(-h * 0.08)} ${n(-h * 0.4)} ${n(-h * 0.2)} ${n(-h * 0.7)} ${n(-h * 0.42)} ${n(-h * 0.92)}Q${n(-h * 0.24)} ${n(-h * 1.02)} ${n(-h * 0.1)} ${n(-h * 0.92)}Q${n(h * 0.06)} ${n(-h * 1.04)} ${n(h * 0.2)} ${n(-h * 0.93)}Q${n(h * 0.32)} ${n(-h)} ${n(h * 0.42)} ${n(-h * 0.88)}C${n(h * 0.2)} ${n(-h * 0.66)} ${n(h * 0.09)} ${n(-h * 0.4)} ${n(h * 0.1)} 2Z`, OCRE, st) + ln([-0.28, -0.14, 0, 0.14, 0.28].map((k) => `M${n(k * h * 0.24)} ${n(-h * 0.24)}Q${n(k * h * 0.4)} ${n(-h * 0.6)} ${n(k * h * 1.1)} ${n(-h * 0.86)}`).join(""), "#7d4c17", 0.9);
  if (kind === "bolet") return stem(h * 0.18, "#e0cc9c") + el(`M${n(b - h * 0.46)} ${n(-h * 0.6)}C${n(b - h * 0.48)} ${n(-h * 0.94)} ${n(b - h * 0.2)} ${n(-h * 1.02)} ${n(b)} ${n(-h * 1.02)}C${n(b + h * 0.24)} ${n(-h * 1.02)} ${n(b + h * 0.5)} ${n(-h * 0.92)} ${n(b + h * 0.46)} ${n(-h * 0.6)}Q${n(b)} ${n(-h * 0.5)} ${n(b - h * 0.46)} ${n(-h * 0.6)}Z`, "#7a4a28", st) + el(`M${n(b - h * 0.36)} ${n(-h * 0.76)}C${n(b - h * 0.3)} ${n(-h * 0.92)} ${n(b - h * 0.12)} ${n(-h * 0.96)} ${n(b)} ${n(-h * 0.95)}C${n(b - h * 0.14)} ${n(-h * 0.9)} ${n(b - h * 0.26)} ${n(-h * 0.84)} ${n(b - h * 0.36)} ${n(-h * 0.76)}Z`, "#b57f4e");
  return stem(h * 0.035, "#b9a67c", h * 0.8) + el(`M${n(b - h * 0.2)} ${n(-h * 0.7)}C${n(b - h * 0.18)} ${n(-h * 0.94)} ${n(b - h * 0.05)} ${n(-h)} ${n(b)} ${n(-h)}C${n(b + h * 0.05)} ${n(-h)} ${n(b + h * 0.18)} ${n(-h * 0.94)} ${n(b + h * 0.2)} ${n(-h * 0.7)}Z`, "#c98a58", st) + ln(`M${n(b - h * 0.08)} ${n(-h * 0.71)}L${n(b - h * 0.03)} ${n(-h * 0.94)}M${n(b + h * 0.08)} ${n(-h * 0.71)}L${n(b + h * 0.03)} ${n(-h * 0.94)}`, ENCRE, 0.7, 'stroke-opacity=".6"');
}

const tuft = (x: number, y: number, rot: number, R: Rng, c: string, h = 12) => at(x, y, rot, [-1, -0.4, 0.3, 0.9].map((k) => el(ribbon(bez([k * 2, 2], [k * 3, -h * 0.4], [k * 6, -h * 0.8], [k * h * 0.7, -h * R.r(0.8, 1.1)]), (t) => 2.4 * (1 - t) + 0.2, 8), c)).join(""));

const brambleLeaf = (x: number, y: number, rot: number, s: number, c: string) => {
  // Trois folioles dentées.
  const one = (L: number) => {
    let a = "M0 0";
    let b = "";
    for (let i = 0; i < 6; i++) {
      const u = (i + 1) / 6;
      const w = L * 0.36 * Math.sin(Math.PI * Math.min(1, u * 0.9 + 0.06));
      a += `L${n(-w - 1.4)} ${n(-L * (u - 0.05))}L${n(-w * 0.86)} ${n(-L * u)}`;
      b = `L${n(w * 0.86)} ${n(-L * u)}L${n(w + 1.4)} ${n(-L * (u - 0.05))}` + b;
    }
    return el(a + `L0 ${n(-L * 1.08)}` + b + "Z", c, `stroke="${ENCRE}" stroke-width="1" stroke-linejoin="round"`) + ln(`M0 0V${n(-L * 0.94)}M0 ${n(-L * 0.3)}l${n(-L * 0.2)} ${n(-L * 0.18)}M0 ${n(-L * 0.3)}l${n(L * 0.2)} ${n(-L * 0.18)}M0 ${n(-L * 0.56)}l${n(-L * 0.17)} ${n(-L * 0.17)}M0 ${n(-L * 0.56)}l${n(L * 0.17)} ${n(-L * 0.17)}`, PALE, 0.8, 'stroke-opacity=".75"');
  };
  return at(x, y, rot, `<g transform="rotate(-62)">${one(15)}</g><g transform="rotate(62)">${one(15)}</g>${one(20)}`, s);
};
const berry = (x: number, y: number, s: number, ripe: boolean) => {
  let g = "";
  const [c, d, hl] = ripe ? [BAIE, "#1f1024", "#b48ac0"] : ["#b03a34", "#641a1c", "#ffb09a"];
  for (const [bx, by] of [[-6, -5], [0, -7], [6, -5], [-8, 1], [-3, -1], [3, -1], [8, 1], [-5, 6], [0, 5], [5, 6], [-2, 10], [3, 10]]) g += `<circle cx="${bx}" cy="${by}" r="4.1" fill="${c}" stroke="${d}" stroke-width="1"/><circle cx="${bx - 1.2}" cy="${by - 1.4}" r="1" fill="${hl}"/>`;
  return at(x, y, 0, el("M0 -9L-8 -14L-3 -9L-4 -16L0 -11L4 -16L3 -9L8 -14Z", MOUSSE, `stroke="${ENCRE}" stroke-width=".9"`) + g, s);
};

// ---------- Effet : feuilles mortes ----------
const feuilles: EffectArt = {
  poster: 7,
  create(w, h) {
    const R = rng(15);
    const oak = "M0 34C-3 30 -8 30 -12 26C-9 24 -9 21 -14 18C-19 15 -16 8 -11 9C-16 5 -20 -2 -14 -6C-11 -8 -8 -6 -7 -5C-10 -12 -10 -20 -3 -25C-1 -28 1 -28 3 -25C10 -20 10 -12 7 -5C8 -6 11 -8 14 -6C20 -2 16 5 11 9C16 8 19 15 14 18C9 21 9 24 12 26C8 30 3 30 0 34Z";
    const birch = "M0 30L-4 24L-9 24L-9 19L-14 16L-12 11L-16 6L-13 2L-14 -5L-9 -8L-8 -15L-4 -18L0 -28L4 -18L8 -15L9 -8L14 -5L13 2L16 6L12 11L14 16L9 19L9 24L4 24Z";
    const ginkgo = "M0 24C-3 14 -12 4 -24 -2C-22 -12 -14 -20 -5 -21C-3 -18 -1 -13 0 -9C1 -13 3 -18 5 -21C14 -20 22 -12 24 -2C12 4 3 14 0 24Z";
    const kinds = [
      { d: new Path2D(oak), v: new Path2D("M0 40V-20M0 22L-9 16M0 22L9 16M0 8L-11 0M0 8L11 0M0 -6L-5 -14M0 -6L5 -14") },
      { d: new Path2D(birch), v: new Path2D("M0 37V-22M0 20L-9 13M0 20L9 13M0 10L-11 2M0 10L11 2M0 0L-9 -7M0 0L9 -7M0 -9L-5 -15M0 -9L5 -15") },
      { d: new Path2D(ginkgo), v: new Path2D("M0 38V22M0 22C-3 10 -8 0 -16 -8M0 22C-2 8 -5 -4 -9 -15M0 22C3 10 8 0 16 -8M0 22C2 8 5 -4 9 -15") },
    ];
    const pal: [string, string, string][] = [
      [OCRE, "#a96a1e", "#6b3d10"],
      [ROUILLE, "#7a2e18", "#e0a070"],
      ["#8c8a3c", "#5f5d24", "#d8d692"],
      ["#c9b48a", "#94805a", "#5a4726"],
      ["#7a4a28", "#4e2c16", "#c99a6a"],
    ];
    const ls = Array.from({ length: 24 }, (_, i) => {
      const z = (i / 24) ** 1.3;
      return { z, k: kinds[i % 3], c: R.pick(pal), x: R.r(-0.1, 1.1) * w, p: R(), T: lerp(19, 9.5, z) * R.r(0.9, 1.1), s: lerp(0.55, 1.45, z), a: R.r(0, TAU), am: R.r(34, 92), f: R.r(0.9, 1.5), r: R.r(-1, 1) };
    });
    return (ctx, t) => {
      for (const l of ls) {
        const u = (l.p + t / l.T) % 1;
        const q = t * l.f + l.a;
        // Va-et-vient : la feuille glisse, ralentit, bascule.
        const x = l.x + Math.sin(q) * l.am + Math.sin(t * 0.23) * 40 * l.z;
        const y = -60 + u * (h + 120) + Math.cos(q * 2) * 16;
        const tilt = Math.cos(q) * 0.75 + l.r * 0.5;
        const flip = Math.sin(q * 0.8 + l.a);
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(tilt + l.r * t * 0.24);
        ctx.scale(l.s * (0.22 + 0.78 * Math.abs(flip)), l.s);
        ctx.globalAlpha = lerp(0.42, 0.96, l.z);
        ctx.fillStyle = flip > 0 ? l.c[0] : l.c[1];
        ctx.fill(l.k.d);
        ctx.strokeStyle = l.c[2];
        ctx.lineWidth = 1.5;
        ctx.lineCap = "round";
        ctx.stroke(l.k.v);
        ctx.restore();
      }
    };
  },
};

const web = (cx: number, cy: number, r: number, R: Rng): { lines: string; drops: string } => {
  const A = Array.from({ length: 13 }, (_, i) => 178 + i * 8.6 + R.r(-2, 2));
  let lines = A.map((a) => `M${n(cx)} ${n(cy)}L${polar(cx, cy, r * 1.25, a).map(n).join(" ")}`).join("");
  let drops = "";
  for (let k = 1; k <= 9; k++) {
    const rr = r * (0.12 + k * 0.105);
    for (let i = 0; i < A.length - 1; i++) {
      const [p, q] = [polar(cx, cy, rr, A[i]), polar(cx, cy, rr, A[i + 1])];
      const m = polar(cx, cy, rr * 0.93, (A[i] + A[i + 1]) / 2);
      lines += `M${p.map(n).join(" ")}Q${m.map(n).join(" ")} ${q.map(n).join(" ")}`;
      for (const u of [0.25, 0.5, 0.75]) {
        if (R() < 0.3) continue;
        const x = (1 - u) ** 2 * p[0] + 2 * u * (1 - u) * m[0] + u * u * q[0];
        const y = (1 - u) ** 2 * p[1] + 2 * u * (1 - u) * m[1] + u * u * q[1];
        const s = R.r(1, 2.9);
        drops += `<circle cx="${n(x)}" cy="${n(y)}" r="${n(s)}" fill="#cfe6dc" fill-opacity=".85"/><circle cx="${n(x - s * 0.3)}" cy="${n(y - s * 0.35)}" r="${n(s * 0.36)}" fill="#fff"/>`;
      }
    }
  }
  return { lines, drops };
};

export default {
  layers: {
    fougeres: () => {
      const g = [SAUGE, MOUSSE, FORET] as [string, string, string];
      const d = [MOUSSE, "#3f6438", "#1d3222"] as [string, string, string];
      return [
        frame(frond(arcLine(160, 160, 135, 172, 62), 23, 24, d, 0.4)),
        frame(frond(arcLine(160, 160, 135, 188, 300), 23, 24, d, 0.4)),
        frame(frond(arcLine(160, 160, 138, 194, 340), 21, 30, g, 0.55), sway(-1.2, 6, "50% 95%")),
        frame(frond(arcLine(160, 160, 138, 166, 18), 21, 30, g, 0.55), sway(1.2, 6.6, "50% 95%", 0.2)),
        frame(petal5(160, 293, 15, 0) + petal5(136, 300, 10, 30) + petal5(185, 299, 11, 10) + at(118, 296, -60, el(leaf(17, 5), SAUGE, `stroke="${ENCRE}" stroke-width=".9"`)) + at(204, 294, 62, el(leaf(17, 5), SAUGE, `stroke="${ENCRE}" stroke-width=".9"`))),
        frame(moth(238, 52, 28, 1.08), { frames: [{ transform: "scaleX(1) rotate(0deg)" }, { transform: "scaleX(1) rotate(0deg)", offset: 0.8 }, { transform: "scaleX(.93) rotate(1deg)", offset: 0.86 }, { transform: "scaleX(1) rotate(0deg)", offset: 0.92 }, { transform: "scaleX(1) rotate(0deg)" }], ms: 3800, origin: "74% 16%" }),
      ];
    },
    ronces: () => {
      const wob = (r: number, a: number, f: number, p: number, from: number, to: number): Line => (t) => polar(160, 160, r + a * Math.sin(t * f + p), lerp(from, to, t));
      const st = "#a87a55";
      let o = bramble(wob(139, 9, 21, 0, 150, 520), 6.6, 3, "#7a5138", 34);
      o += bramble(wob(139, 9, 21, 3.14, -30, 335), 5.4, 7, st, 32);
      const R = rng(5);
      const leaves = [8, 52, 96, 137, 206, 249, 292, 331].map((a, i) => {
        const [x, y] = polar(160, 160, 141, a);
        return brambleLeaf(x, y, a + (i % 2 ? 52 : -46) + R.r(-12, 12), 1.22, i % 3 ? "#6f9d52" : MOUSSE);
      });
      const fruit = [[30, 1.1, 1], [38, 0.8, 1], [118, 1, 1], [180, 1.12, 1], [190, 0.82, 0], [229, 0.92, 1], [274, 1.08, 1], [313, 0.84, 0]].map(([a, s, r]) => berry(...polar(160, 160, 141, a), s * 1.3, !!r));
      const fl = [[73, 15], [161, 14], [350, 16]].map(([a, r]) => petal5(...polar(160, 160, 141, a), r, a, "#f7ecec"));
      return [frame(o + leaves.join("") + fl.join("")), frame(fruit.join(""), sway(0.5, 4))];
    },
    "cercle-de-fees": () => {
      const R = rng(11);
      let ground = "";
      for (let i = 0; i < 70; i++) {
        const a = (i / 70) * 360;
        ground += blot(...polar(160, 160, 125 + R.r(-1, 3), a), R.r(5, 7.6), R, 0.25, 8);
      }
      let speck = "";
      for (let i = 0; i < 130; i++) speck += blot(...polar(160, 160, R.r(122, 131), R.r(0, 360)), R.r(0.7, 1.8), R, 0.3, 6);
      // Deux touffes de grands chapeaux qui se répondent, des petits entre les deux.
      const spec: [Cap, number, number][] = [
        ["mycene", 0, 24], ["coprin", 14, 31], ["amanite", 33, 38], ["girolle", 54, 32], ["mycene", 70, 27], ["mycene", 76, 20], ["bolet", 92, 27], ["mycene", 110, 22],
        ["girolle", 128, 22], ["coprin", 147, 24], ["mycene", 160, 20], ["bolet", 176, 28], ["coprin", 194, 32], ["amanite", 213, 39], ["mycene", 230, 30], ["mycene", 236, 22], ["girolle", 252, 35], ["bolet", 273, 33], ["amanite", 293, 30], ["mycene", 309, 24], ["girolle", 325, 25], ["mycene", 343, 26], ["mycene", 349, 19],
      ];
      const items = spec.map(([kind, a, h]) => ({ a, g: at(...polar(160, 160, 124, a), a + R.r(-5, 5), shroom(kind, h, R)) }));
      const grass = Array.from({ length: 30 }, (_, k) => tuft(...polar(160, 160, 126, k * 12 + R.r(-4, 4)), k * 12, R, k % 3 ? MOUSSE : SAUGE, R.r(9, 15))).join("");
      const half = (r: number) => items.filter((_, k) => k % 2 === r).map((x) => x.g).join("");
      return [frame(grass), frame(half(0), sway(0.45, 4)), frame(half(1), sway(-0.45, 4.8, "50% 50%", 0.3)), frame(el(ground, "#3f6438", `stroke="${ENCRE}" stroke-width="1"`) + el(speck, SAUGE) + `<circle cx="160" cy="160" r="121" fill="none" stroke="${ENCRE}" stroke-width="2.4"/>`)];
    },
    rosee: () => {
      const R = rng(8);
      const w = web(612, -6, 176, R);
      const g = [SAUGE, MOUSSE, FORET] as [string, string, string];
      let blades = "";
      for (let i = 0; i < 26; i++) {
        const x = 260 + i * 15 + R.r(-6, 6);
        const h = R.r(34, 96) * (0.6 + 0.4 * smooth(260, 520, x));
        const b = R.r(-34, 34);
        blades += el(ribbon(bez([x, 170], [x, 170 - h * 0.5], [x + b * 0.4, 170 - h * 0.86], [x + b, 170 - h]), (t) => 6.4 * (1 - t) + 0.4, 12), R.pick([FORET, "#3f6438", MOUSSE]));
      }
      return [
        plate(ln(w.lines, "#b9cfc3", 0.9, 'stroke-opacity=".75"') + w.drops),
        plate(frond(bez([350, 176], [380, 90], [440, 60], [506, 66]), 34, 22, g, 0.9), sway(0.8, 5, "55% 100%")),
        plate(frond(bez([640, 178], [612, 120], [574, 100], [540, 112]), 30, 17, [MOUSSE, "#3f6438", "#1d3222"], 0.9)),
        plate(blades),
      ];
    },
    champignons: () => {
      const R = rng(21);
      const row: [Cap, number, number][] = [["mycene", 268, 52], ["mycene", 284, 40], ["girolle", 330, 58], ["coprin", 378, 84], ["amanite", 436, 108], ["mycene", 482, 66], ["mycene", 498, 50], ["bolet", 546, 88], ["girolle", 604, 74], ["coprin", 634, 92]];
      let moss = "M200 170V152";
      for (let x = 200; x <= 660; x += 14) moss += `Q${x + 7} ${n(R.r(132, 142))} ${x + 14} ${n(R.r(144, 150))}`;
      let sp = "";
      for (let i = 0; i < 90; i++) sp += blot(R.r(210, 640), R.r(148, 160), R.r(0.9, 2.4), R, 0.3, 6);
      const even = row.map(([k, x, h]) => at(x, 150, R.r(-6, 6), shroom(k, h, R)));
      return [
        plate(Array.from({ length: 22 }, (_, i) => tuft(230 + i * 19, 150, 0, R, i % 2 ? FORET : "#3f6438", R.r(24, 44))).join("")),
        plate(even.join("")),
        plate(el(moss + "V170Z", FORET, `stroke="${ENCRE}" stroke-width="1.4"`) + el(sp, SAUGE)),
        plate(`<g fill="${PALE}">${Array.from({ length: 16 }, () => `<circle cx="${n(R.r(240, 636))}" cy="${n(R.r(14, 120))}" r="${n(R.r(1.1, 2.6))}"/>`).join("")}</g>`, { frames: [{ transform: "translateY(6%)", opacity: 0 }, { opacity: 0.9, offset: 0.35 }, { transform: "translateY(-9%)", opacity: 0 }], ms: 5200 }),
      ];
    },
    clairiere: (): Layer[] => {
      const R = rng(37);
      let o = `<defs>${rgrad("air", [[0, "#f6efbe"], [0.28, "#c9d58d"], [0.62, "#5f8a5c"], [1, "#21402f"]], [0.55, 0.42, 0.72])}<filter id="s"><feGaussianBlur stdDeviation="1.6"/></filter></defs><rect width="1024" height="512" fill="url(#air)"/>`;
      const rows: [number, string, number, number, number][] = [
        [22, "#9fb878", 7, 12, 330],
        [15, "#6f9464", 13, 22, 352],
        [10, "#3f6a4b", 24, 36, 384],
        [7, "#1f4132", 40, 62, 430],
      ];
      rows.forEach(([count, c, w0, w1, ground], ri) => {
        let g = "";
        for (let i = 0; i < count; i++) {
          const x = ((i + R.r(0.1, 0.9)) / count) * 1100 - 40;
          // La clairière reste ouverte au centre droit.
          if (Math.abs(x - 560) < [0, 70, 170, 270][ri]) continue;
          const w = R.r(w0, w1);
          const lean = R.r(-14, 14);
          const l = bez([x, ground + 40], [x + lean * 0.2, 300], [x + lean * 0.7, 120], [x + lean, -20]);
          g += ribbon(l, (t) => w * (1.18 - 0.42 * t) + (t < 0.1 ? (0.1 - t) * w * 7 : 0), 20);
          const br = R.i(2, 5);
          for (let b = 0; b < br; b++) {
            const t = R.r(0.42, 0.95);
            const s = R() < 0.5 ? 1 : -1;
            const [bx, by] = off(l, t, 0);
            const L = R.r(50, 150) * (0.5 + ri * 0.24);
            const lb = bez([bx, by], [bx + s * L * 0.3, by - L * 0.12], [bx + s * L * 0.7, by - L * 0.34], [bx + s * L, by - L * R.r(0.24, 0.6)]);
            g += ribbon(lb, (q) => w * 0.34 * (1 - q) + 0.6, 10);
            for (const q of [0.45, 0.7]) {
              const [tx, ty] = lb(q);
              g += ribbon(bez([tx, ty], [tx + s * L * 0.1, ty + L * 0.05], [tx + s * L * 0.2, ty - L * 0.02], [tx + s * L * 0.34, ty - L * R.r(-0.1, 0.24)]), (v) => w * 0.13 * (1 - v) + 0.4, 6);
            }
          }
        }
        let gr = `M-20 540V${ground}`;
        for (let x = -20; x <= 1050; x += 42) gr += `Q${x + 21} ${n(ground - R.r(4, 20))} ${x + 42} ${n(ground - R.r(-6, 8))}`;
        o += `<g fill="${c}"${ri < 2 ? ' filter="url(#s)"' : ""}><path d="${g}"/><path d="${gr}V540Z"/></g>`;
        if (ri === 1) {
          // Un cerf, au bord de la lumière.
          o += at(566, 356, 0, el("M-34 0L-31 -34C-38 -40 -36 -54 -26 -56C-8 -60 10 -58 22 -60C28 -68 32 -78 38 -86L36 -94L42 -90C48 -92 54 -86 60 -80C62 -76 58 -74 53 -75C47 -74 46 -66 42 -58C40 -48 36 -40 30 -36L31 0H26L23 -30C10 -26 -6 -28 -18 -30L-24 -18L-28 0Z", "#2b4a37") + ln("M40 -90C34 -100 36 -112 30 -120M36 -104C30 -106 26 -112 25 -118M44 -91C48 -102 46 -112 54 -122M48 -104C55 -106 59 -112 60 -120M35 -112L40 -120M49 -113L46 -122", "#2b4a37", 2.8));
        }
      });
      const f = (x: number, y: number, dx: number, dy: number, c: [string, string, string], L: number) => frond(bez([x, y], [x + dx * 0.2, y + dy * 0.6], [x + dx * 0.6, y + dy], [x + dx, y + dy * 0.86]), L, 19, c, 1, false);
      const dk: [string, string, string] = ["#16301f", "#122819", "#0c1c12"];
      const lt: [string, string, string] = ["#2a5236", "#21432c", "#12281a"];
      const ferns = [f(60, 540, -110, -170, lt, 46), f(90, 540, 150, -170, lt, 48), f(240, 550, 120, -120, dk, 40), f(230, 550, -120, -110, dk, 40), f(930, 545, -150, -180, lt, 50), f(960, 545, 110, -190, lt, 48), f(790, 552, 110, -120, dk, 40), f(780, 552, -120, -104, dk, 38)].join("");
      const rays = `<defs>${grad("rg", [[0, "#fffbd8", 0.5], [1, "#fffbd8", 0]])}</defs>` + [[470, 46, -160], [560, 70, -60], [650, 40, 40]].map(([x, w, d]) => `<path d="M${x} -10h${w}l${d + w} 420h${-w * 2.6}Z" fill="url(#rg)"/>`).join("");
      const motes = Array.from({ length: 46 }, () => `<circle cx="${n(R.r(330, 830))}" cy="${n(R.r(60, 420))}" r="${n(R.r(1, 2.8))}"/>`).join("");
      return [banner(o), banner(rays, glow(0.45, 1, 8)), banner(`<g fill="#fffbd8">${motes}</g>`, bob(1.2, 1.6, 11)), banner(ferns)];
    },
    herbier: (): Layer[] => {
      const R = rng(52);
      let o = `<defs><filter id="p" x="0" y="0" width="1" height="1"><feTurbulence type="fractalNoise" baseFrequency=".035" numOctaves="4" seed="9"/><feColorMatrix values="0 0 0 0 .42 0 0 0 0 .31 0 0 0 0 .16 0 0 0 -1.1 .72"/></filter></defs><rect width="1024" height="512" fill="#ebe0c5"/><rect width="1024" height="512" filter="url(#p)" opacity=".34"/>`;
      const tapeP = (x: number, y: number, r: number) => at(x, y, r, `<path d="M-19 -5.5L-17 -3L-19 0L-17 3L-19 5.5H19L17 3L19 0L17 -3L19 -5.5Z" fill="#f7f0dc" fill-opacity=".9" stroke="#b7a57c" stroke-width=".8"/>`);
      const st = `stroke="${ENCRE}" stroke-width="1"`;
      // Sauge des bois : tige, feuilles opposées, épi.
      const sprig = (x: number, y0: number, y1: number, lean: number, kind: number) => {
        const l = bez([x, y0], [x + lean * 0.2, lerp(y0, y1, 0.35)], [x + lean * 0.8, lerp(y0, y1, 0.7)], [x + lean, y1]);
        let g = "";
        if (kind === 0) {
          for (let i = 0; i < 9; i++) {
            const t = 0.1 + i * 0.075;
            for (const s of [1, -1]) g += at(...l(t), heading(l, t) + 90 + s * (62 - i * 2), el(leaf(64 - i * 4.4, 15 - i), i % 2 ? "#6f8f52" : "#83a061", st) + ln(`M0 0V${-(56 - i * 4)}` + [0.3, 0.5, 0.7].map((q) => `M0 ${n(-(64 - i * 4.4) * q)}l${7 - i * 0.5} -7M0 ${n(-(64 - i * 4.4) * q)}l${-7 + i * 0.5} -7`).join(""), FORET, 0.7));
          }
          for (let i = 0; i < 15; i++) {
            const t = 0.74 + i * 0.018;
            for (const s of [1, -1]) g += at(...l(t), heading(l, t) + 90 + s * 52, el(leaf(15 - i * 0.5, 4.4), i % 3 ? "#8a5a86" : "#6d4269", st));
          }
        } else if (kind === 1) {
          for (let i = 0; i < 13; i++) {
            const t = 0.12 + i * 0.066;
            const s = i % 2 ? 1 : -1;
            const a = heading(l, t) + 90 + s * 58;
            const [px, py] = l(t);
            const e = polar(px, py, 30 - i, a);
            g += ln(`M${n(px)} ${n(py)}L${e.map(n).join(" ")}`, "#6b4a2c", 1.3) + `<ellipse cx="${n(e[0])}" cy="${n(e[1])}" rx="19" ry="14" transform="rotate(${n(a)} ${n(e[0])} ${n(e[1])})" fill="${i % 3 ? "#c79a48" : "#b07c30"}" ${st}/>` + ln(`M${n(e[0])} ${n(e[1])}m-9 0h18m-9 -8v16`, "#6b4316", 0.7);
          }
        } else {
          for (let i = 0; i < 5; i++) {
            const a = -44 + i * 22;
            const [px, py] = l(0.62);
            const e = polar(px, py, 96 - Math.abs(i - 2) * 10, a + heading(l, 0.6) + 90);
            g += ln(curve([[px, py], [lerp(px, e[0], 0.5), lerp(py, e[1], 0.62)], e]), "#54703c", 1.8) + petal5(e[0], e[1], 21, a, "#d56a4a", "#4a2415") + `<circle cx="${n(e[0])}" cy="${n(e[1])}" r="6" fill="#4a2415"/>`;
          }
          for (let i = 0; i < 6; i++) for (const s of [1, -1]) g += at(...l(0.1 + i * 0.08), heading(l, 0.1) + 90 + s * 48, el(leaf(58, 6), "#6f8f52", st));
        }
        return el(ribbon(l, (t) => 4.4 * (1 - t * 0.6), 24), "#54703c", st) + g;
      };
      const label = (x: number, y: number, w: number) => `<rect x="${x}" y="${y}" width="${w}" height="46" fill="#f7f0dc" stroke="#8d7a50" stroke-width="1.2"/>` + ln(`M${x + 12} ${y + 14}h${w * 0.5}M${x + 12} ${y + 24}h${w - 24}M${x + 12} ${y + 33}h${w * 0.66}`, "#8d7a50", 1.6);
      const gc: [string, string, string] = ["#7f9a58", "#688548", "#3b5230"];
      o += sprig(130, 450, 80, 40, 0) + frond(bez([330, 452], [320, 320], [350, 190], [420, 96]), 62, 27, gc, 1, true) + sprig(540, 452, 90, 24, 1) + sprig(730, 450, 110, -14, 2);
      o += moth(890, 176, -8, 2.1) + at(866, 330, 14, shroom("amanite", 96, R)) + at(938, 336, -8, shroom("girolle", 74, R));
      o += tapeP(134, 388, 14) + tapeP(331, 372, -12) + tapeP(543, 386, 8) + tapeP(729, 372, -10) + tapeP(150, 200, -18) + tapeP(362, 212, 24);
      o += label(196, 398, 96) + label(596, 398, 92) + label(858, 380, 100);
      return [banner(o)];
    },
  },
  effects: { feuilles },
} satisfies ArtModule;
void normal;
