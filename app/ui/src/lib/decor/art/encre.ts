// Encre vive : pinceau sec, blanc os et noir de fumée, un seul rouge (vermillon).
import type { ArtModule, EffectArt } from "../types";
import { arcLine, at, banner, bez, blot, bob, brush, curve, el, frame, glow, lerp, ln, n, noise1, off, plate, polar, ribbon, rng, smooth, spin, sway, TAU, type Line, type Pt } from "./kit";

const OS = "#f3ecdf";
const NOIR = "#141210";
const ROUGE = "#d8371f";

const splash = (cx: number, cy: number, dir: number, count: number, reach: number, seed: number, color: string) => {
  const R = rng(seed);
  let d = "";
  for (let i = 0; i < count; i++) {
    const k = R() ** 1.7;
    const [x, y] = polar(cx, cy, reach * k, dir + R.r(-26, 26));
    d += blot(x, y, lerp(3.2, 0.7, k) * R.r(0.5, 1.2), R, 0.3, 7);
  }
  return el(d, color);
};

/** Petit sceau gravé. */
const seal = (x: number, y: number, s: number, rot = -6) =>
  at(x, y, rot, `<path d="M-10 -9.4C-4 -10.6 5 -9.8 9.6 -10.2 10.4 -4 9.8 4 10.2 9.8 4 10.4 -4 9.6 -9.8 10.3 -10.5 4 -9.7 -3 -10 -9.4Z" fill="${ROUGE}"/><path d="M-6 -6H1M-2.5 -6V6M-6 0H1M-6 6H1M4.5 -6.2V2M4.5 5.4V6.2" stroke="${OS}" stroke-width="1.9" stroke-linecap="square" fill="none"/>`, s);

/** Carpe vue du dessus, posée sur un arc de cercle. */
function koi(from: number, to: number, spots: [number, number, number, number][], seed: number): string {
  const R = rng(seed);
  const l = arcLine(160, 160, 139, from, to);
  const w = (t: number) => (t < 0.18 ? 5 + 16 * smooth(0.02, 0.2, t) : t < 0.7 ? lerp(18, 29, smooth(0.18, 0.55, t)) : 29 * Math.sqrt(Math.max(0, 1 - ((t - 0.66) / 0.35) ** 2.6)) + 0.5);
  const body = ribbon(l, w, 40, 0.1, 1);
  const tail = (side: number): string => {
    const tip = off(l, 0, 0);
    const a = off(l, 0.14, 0);
    const lobe: Line = bez(a, off(l, 0.06, side * 3), polar(160, 160, 139 - side * 9, from - 5), polar(160, 160, 139 - side * 17, from - 15));
    void tip;
    return ribbon(lobe, (t) => 4 + 13 * Math.sin(Math.PI * Math.min(1, t * 0.86 + 0.08)) * (0.4 + t * 0.7), 16);
  };
  const fin = (t0: number, side: number, len: number, back: number, wd: number): string => {
    const a = off(l, t0, side * w(t0) * 0.42);
    const b = off(l, t0 - back * 0.45, side * (w(t0) * 0.5 + len * 0.75));
    const c = off(l, t0 - back, side * (w(t0) * 0.5 + len));
    return ribbon(bez(a, b, b, c), (t) => wd * Math.sin(Math.PI * Math.min(1, t * 0.72 + 0.2)), 12);
  };
  const fins = [tail(1), tail(-1), fin(0.74, 1, 14, 0.13, 13), fin(0.74, -1, 13, 0.13, 13), fin(0.42, 1, 7, 0.09, 7), fin(0.42, -1, 7, 0.09, 7)];
  const id = `k${seed}`;
  let out = `<clipPath id="${id}"><path d="${body}"/></clipPath>`;
  out += el(fins.join(""), OS, `fill-opacity=".9" stroke="${NOIR}" stroke-width="1.3"`);
  // Nervures des nageoires et de la queue.
  for (const s of [1, -1]) for (let i = 1; i < 6; i++) out += ln(curve([off(l, 0.13, s * i * 0.7), polar(160, 160, 139 - s * (5 + i * 1.6), from - 4), polar(160, 160, 139 - s * (6 + i * 2.6), from - 11 + i * 0.6)]), "#8d867b", 0.8);
  out += el(body, OS, `stroke="${NOIR}" stroke-width="1.6"`);
  let spot = "";
  for (const [t, side, len, wd] of spots) {
    const pts: Pt[] = [];
    for (let i = 0; i < 11; i++) {
      const a = (i / 11) * TAU;
      const k = R.r(0.74, 1.2);
      pts.push(off(l, t + Math.cos(a) * len * k, side * 5 + Math.sin(a) * wd * k));
    }
    spot += curve(pts, true);
  }
  out += `<g clip-path="url(#${id})">${el(spot, ROUGE)}`;
  // Écailles : petits arcs le long du dos.
  let sc = "";
  for (let i = 0; i < 17; i++)
    for (const s of [-1, 0, 1]) {
      const t = 0.2 + i * 0.031;
      const o = s * w(t) * 0.24 + (i % 2 ? 1.8 : -1.8);
      sc += curve([off(l, t, o - 2.4), off(l, t + 0.017, o), off(l, t, o + 2.4)]);
    }
  out += ln(sc, NOIR, 0.7, 'stroke-opacity=".34"');
  out += el(ribbon(l, (t) => w(t) * 0.24, 20, 0.12, 0.92), "#000", 'fill-opacity=".1"');
  out += `</g>`;
  out += ln(curve([off(l, 0.2, 0), off(l, 0.45, 0.6), off(l, 0.66, 0)]), NOIR, 1.5, 'stroke-opacity=".7"');
  for (const s of [1, -1]) {
    const [x, y] = off(l, 0.905, s * 8.3);
    out += `<circle cx="${n(x)}" cy="${n(y)}" r="2.1" fill="${NOIR}"/>`;
    out += ln(curve([off(l, 0.985, s * 4), off(l, 1.01, s * 8), off(l, 1.0, s * 11)]), OS, 1.2);
  }
  return out;
}

const claw = (a: Pt, b: Pt, c: Pt, wd: number, seed: number, color: string) => {
  const l = bez(a, b, b, c);
  return (
    el(ribbon(l, (t) => wd * 1.24 * Math.sin(Math.PI * t ** 0.6) ** 0.9 + 0.3, 30), NOIR) +
    brush(l, (t) => wd * Math.sin(Math.PI * t ** 0.6) ** 0.9, { seed, color, hairs: 20, steps: 70, dry: (t) => 0.02 + 0.62 * t ** 2, grain: 12 })
  );
};

// ---------- Effet : gouttes d'encre claire qui s'étalent ----------
const goutte: EffectArt = {
  poster: 4.6,
  create(w, h) {
    const R = rng(41);
    const mk = (color: string, seed: number) => {
      const c = new OffscreenCanvas(420, 420);
      const x = c.getContext("2d")!;
      const Q = rng(seed);
      // Contour d'une goutte bue par le papier : grandes baies et franges fines.
      const big = noise1(seed * 9);
      const fine = noise1(seed * 31);
      const N = 150;
      const rim = (k: number, rough: number): Pt[] =>
        Array.from({ length: N }, (_, i) => {
          const u = (i / N) * 8;
          const b = lerp(big(u), big(u - 8), i / N);
          return polar(210, 210, 150 * k * (0.84 + 0.24 * b) + (fine(i * 0.9) - 0.5) * rough, (i / N) * 360);
        });
      const outline = new Path2D(curve(rim(1, 13), true));
      const g = x.createRadialGradient(210, 210, 10, 210, 210, 160);
      const [r, gg, b] = [1, 3, 5].map((k) => parseInt(color.slice(k, k + 2), 16));
      const c4 = (a: number) => `rgba(${r},${gg},${b},${a})`;
      g.addColorStop(0, c4(0.34));
      g.addColorStop(0.35, c4(0.16));
      g.addColorStop(0.72, c4(0.2));
      g.addColorStop(0.92, c4(0.5));
      g.addColorStop(1, c4(0.62));
      x.filter = "blur(1.4px)";
      x.fillStyle = g;
      x.fill(outline);
      x.filter = "none";
      // Bord chargé : le pigment se dépose là où l'encre s'arrête.
      x.save();
      x.clip(outline);
      x.strokeStyle = c4(0.5);
      x.lineWidth = 9;
      x.filter = "blur(3px)";
      x.stroke(outline);
      x.lineWidth = 2;
      x.filter = "blur(.6px)";
      x.stroke(new Path2D(curve(rim(0.8, 8), true)));
      x.strokeStyle = c4(0.28);
      x.stroke(new Path2D(curve(rim(0.52, 6), true)));
      x.restore();
      x.filter = "none";
      x.fillStyle = x.strokeStyle = c4(0.8);
      for (let i = 0; i < 24; i++) {
        const q = Q() ** 2;
        const [px, py] = polar(210, 210, 158 + q * 48, Q.r(0, 360));
        x.fill(new Path2D(blot(px, py, Q.r(0.8, 4.6) * (1.1 - q), Q, 0.3, 7)));
      }
      return c;
    };
    const tex = [mk(OS, 3), mk(OS, 8), mk(ROUGE, 5), mk(OS, 21)];
    const LOOP = 12;
    const drops = Array.from({ length: 8 }, (_, i) => ({
      at: (i / 8) * LOOP + R.r(0, 0.7),
      x: w * (i % 2 ? R.r(0.62, 0.97) : R.r(0.03, 0.4)),
      y: h * lerp(0.16, 0.94, ((i * 5) % 8) / 7),
      r: i % 4 === 2 ? R.r(0.32, 0.5) : R.r(0.5, 1.1),
      tex: i % 4 === 2 ? 2 : i % 4 === 0 ? 0 : i % 2 ? 1 : 3,
      rot: R.r(0, TAU),
    }));
    return (ctx, t) => {
      for (const d of drops) {
        const a = (((t - d.at) % LOOP) + LOOP) % LOOP;
        if (a < 0.42) {
          const y = d.y * (a / 0.42) ** 2;
          ctx.globalAlpha = 0.9;
          ctx.fillStyle = d.tex === 2 ? ROUGE : OS;
          ctx.beginPath();
          ctx.moveTo(d.x, y - 30);
          ctx.quadraticCurveTo(d.x + 5, y - 5, d.x, y);
          ctx.quadraticCurveTo(d.x - 5, y - 5, d.x, y - 30);
          ctx.fill();
          continue;
        }
        const u = (a - 0.42) / 7.4;
        if (u > 1) continue;
        const s = d.r * (0.35 + 0.65 * (1 - (1 - Math.min(1, u * 3.4)) ** 4)) * (1 + u * 0.12);
        ctx.save();
        ctx.translate(d.x, d.y);
        ctx.rotate(d.rot);
        ctx.scale(s, s);
        ctx.globalAlpha = (1 - smooth(0.45, 1, u)) * (d.tex === 2 ? 1 : 0.6);
        ctx.drawImage(tex[d.tex], -210, -210);
        ctx.restore();
      }
    };
  },
};

const bamboo = (x: number, y0: number, y1: number, wd: number, lean: number, seed: number, color: string) => {
  const R = rng(seed);
  let out = "";
  let y = y0;
  let k = 0;
  while (y > y1) {
    const h = R.r(40, 58);
    const xa = x + (y0 - y) * lean;
    const xb = x + (y0 - y + h) * lean;
    out += brush(bez([xa, y - 2], [xa - 1, y - h * 0.3], [xb + 1, y - h * 0.7], [xb, y - h + 3]), (t) => wd * (1 + 0.16 * Math.abs(t - 0.5) * 2), { seed: seed * 7 + k, color, hairs: 13, steps: 26, dry: () => 0.3, grain: 7 });
    out += ln(`M${n(xb - wd * 0.62)} ${n(y - h + 1)}q${n(wd * 0.6)} 2.6 ${n(wd * 1.24)} 0`, color, 1.7);
    y -= h;
    k++;
  }
  return out;
};
const bambooLeaf = (x: number, y: number, rot: number, len: number, seed: number, color: string) => {
  const l = bez([x, y], polar(x, y, len * 0.35, rot - 7), polar(x, y, len * 0.7, rot + 3), polar(x, y, len, rot + 9));
  return el(ribbon(l, (t) => len * 0.15 * Math.sin(Math.PI * t ** 0.62) + 0.3, 14), color, 'fill-opacity=".92"') + brush(l, (t) => len * 0.17 * Math.sin(Math.PI * t ** 0.62), { seed, color, hairs: 9, steps: 24, dry: (t) => t * 0.6 });
};

export default {
  layers: {
    enso: () => {
      const l: Line = (t) => polar(160, 160, lerp(135, 142, t) + 2.5 * Math.sin(t * 9), lerp(204, 548, t));
      const wd = (t: number) => 27 * smooth(-0.04, 0.05, t) * lerp(1, 0.5, t) * (1 + 0.16 * Math.sin(t * 7 + 1));
      return [
        frame(
          ln(curve(Array.from({ length: 60 }, (_, i) => l(i / 59))), NOIR, 21, 'stroke-opacity=".55"') +
            brush(l, wd, { seed: 12, color: OS, hairs: 46, steps: 190, dry: (t) => 0.12 + 0.62 * smooth(0.3, 1, t), grain: 15 }) +
            splash(...polar(160, 160, 142, 188), 214, 20, 26, 4, OS) +
            splash(...polar(160, 160, 146, 330), 20, 9, 13, 7, OS),
          spin(70),
        ),
        frame(seal(56, 262, 1.02)),
      ];
    },
    carpes: () => {
      const R = rng(9);
      let water = "";
      for (let i = 0; i < 22; i++) {
        const a = R.r(0, 360);
        const r = R.r(126, 153);
        water += curve(Array.from({ length: 6 }, (_, k) => polar(160, 160, r + (k % 2 ? 1.1 : -1.1), a + k * R.r(2.4, 3.6))));
      }
      const pose =
        koi(200, 322, [[0.86, 0.2, 0.06, 9], [0.62, -1, 0.09, 10], [0.36, 1, 0.07, 8], [0.18, 0, 0.03, 8]], 3) +
        koi(20, 142, [[0.75, 0.6, 0.11, 7], [0.5, -0.9, 0.05, 8], [0.3, 0.4, 0.07, 9]], 5);
      return [frame(ln(water, OS, 1.3, 'stroke-opacity=".5"')), frame(pose, spin(26))];
    },
    griffes: () => {
      const g = (seed: number, flip: number, color: string) => {
        let o = "";
        for (let i = 0; i < 4; i++) {
          const k = i - 1.5;
          o += claw([196 + k * 27 + 12, 1 + Math.abs(k) * 9 + i * 7], [238 + k * 19, 40 + i * 15], [262 + k * 15 - 4, 122 + i * 17 - Math.abs(k) * 12], 15 - Math.abs(k) * 2.4, seed + i, color);
        }
        return at(flip ? 320 : 0, flip ? 320 : 0, flip ? 180 : 0, o);
      };
      const l = arcLine(160, 160, 133, 128, 352);
      return [
        frame(brush(l, (t) => 17 * Math.sin(Math.PI * t) ** 0.5, { seed: 77, color: OS, hairs: 26, steps: 130, dry: (t) => 0.24 + 0.5 * Math.abs(t - 0.4), grain: 13 })),
        frame(g(31, 0, ROUGE), bob(0.35, 0.5, 3.4)),
        frame(at(44, 40, 0, g(51, 1, ROUGE), 0.86) + splash(76, 262, 205, 13, 34, 6, ROUGE), bob(-0.35, -0.45, 3.4, 0.2)),
      ];
    },
    "trait-sec": () => {
      const l = bez([40, 112], [230, 40], [420, 128], [628, 46]);
      return [
        plate(
          brush(l, (t) => 92 * smooth(-0.05, 0.12, t) * lerp(1, 0.72, t), { seed: 5, color: OS, hairs: 74, steps: 170, dry: (t) => 0.2 + 0.58 * smooth(0.2, 0.96, t), grain: 14 }) +
            splash(598, 54, 82, 24, 42, 9, OS) +
            splash(330, 128, 170, 10, 26, 19, OS),
        ),
        plate(seal(588, 122, 1.35), glow(0.86, 1, 4)),
      ];
    },
    sceau: () => {
      const disc = Array.from({ length: 13 }, (_, i) => {
        const y = -58 + i * 9.6;
        const half = Math.sqrt(Math.max(0, 62 * 62 - y * y));
        return brush((t) => [458 - half + 2 * half * t, 78 + y + 2 * Math.sin(t * 3 + i)], () => 12.4, { seed: 60 + i, color: ROUGE, hairs: 9, steps: 50, dry: (t) => 0.1 + 0.36 * t, grain: 9 });
      }).join("");
      const leaves: [number, number, number, number][] = [[520, 40, 214, 84], [520, 40, 186, 76], [521, 41, 244, 78], [560, 96, 228, 74], [560, 96, 200, 60], [562, 95, 256, 72], [600, 30, 206, 66], [600, 30, 236, 80], [600, 32, 170, 48]];
      return [
        plate(disc),
        plate(bamboo(536, 170, -20, 13, 0.06, 4, OS) + bamboo(604, 172, -20, 9, -0.05, 8, OS)),
        plate(leaves.map(([x, y, r, s], i) => bambooLeaf(x, y, r, s, 90 + i, OS)).join(""), sway(0.7, 5, "90% 20%")),
      ];
    },
    mont: () => {
      const R = rng(23);
      const ridge = (base: number, amp: number, seed: number, peak?: [number, number, number]) => {
        const Q = rng(seed);
        const pts: Pt[] = [];
        for (let x = -20; x <= 1050; x += 26) {
          const p = peak ? peak[1] * Math.max(0, 1 - Math.abs(x - peak[0]) / peak[2]) ** 1.35 : 0;
          pts.push([x, base - p - Q.r(0, amp)]);
        }
        return pts;
      };
      const wash = (pts: Pt[], op: number, id: string) => `<path d="${poly2(pts)}" fill="url(#${id})" fill-opacity="${op}"/>`;
      const poly2 = (pts: Pt[]) => curve(pts) + "L1050 540L-20 540Z";
      const far = ridge(300, 16, 2, [300, 60, 300]);
      const mid = ridge(352, 12, 5, [640, 196, 330]);
      const near = ridge(424, 20, 8, [60, 60, 260]);
      const face = (s: number, x0: number, y0: number, x1: number, y1: number, wd: number, dry: number) =>
        brush(bez([x0, y0], [lerp(x0, x1, 0.2), lerp(y0, y1, 0.42)], [lerp(x0, x1, 0.6), lerp(y0, y1, 0.66)], [x1, y1]), (t) => wd * (0.25 + 0.75 * t), { seed: s, color: NOIR, hairs: 34, steps: 90, dry: (t) => dry + 0.3 * t, grain: 10 });
      let birds = "";
      for (const [x, y, s] of [[300, 168, 1], [334, 150, 0.75], [262, 146, 0.6], [360, 176, 0.5]] as const) birds += `M${n(x - 15 * s)} ${n(y - 5 * s)}Q${n(x - 6 * s)} ${n(y - 9 * s)} ${x} ${y}Q${n(x + 7 * s)} ${n(y - 10 * s)} ${n(x + 17 * s)} ${n(y - 4 * s)}Q${n(x + 7 * s)} ${n(y - 6 * s)} ${x} ${n(y + 2.4)}Q${n(x - 6 * s)} ${n(y - 5 * s)} ${n(x - 15 * s)} ${n(y - 5 * s)}Z`;
      let pines = "";
      for (let i = 0; i < 9; i++) {
        const x = 846 + i * 21 + R.r(-6, 6);
        const h = R.r(50, 96);
        const b = 420 + R.r(-6, 14);
        pines += ln(`M${n(x)} ${n(b)}L${n(x + R.r(-3, 3))} ${n(b - h)}`, NOIR, 2);
        for (let k = 0; k < 9; k++) {
          const y = b - h + 6 + (k / 9) * h * 0.86;
          const s = 4 + k * 1.9;
          pines += ln(`M${n(x - s)} ${n(y + R.r(2, 6))}Q${n(x)} ${n(y - 4)} ${n(x + s)} ${n(y + R.r(2, 6))}`, NOIR, R.r(2.2, 4.4), 'stroke-opacity=".86"');
        }
      }
      const defs = `<filter id="p" x="0" y="0" width="1" height="1"><feTurbulence type="fractalNoise" baseFrequency=".012 .4" numOctaves="3" seed="4"/><feColorMatrix values="0 0 0 0 .35 0 0 0 0 .28 0 0 0 0 .2 0 0 0 -1.5 .82"/></filter><filter id="b"><feGaussianBlur stdDeviation="16"/></filter><linearGradient id="w1" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#6d655a"/><stop offset=".5" stop-color="#b8ac98" stop-opacity="0"/></linearGradient><linearGradient id="w2" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2a2622"/><stop offset=".72" stop-color="#8b8173" stop-opacity="0"/></linearGradient>`;
      return [
        banner(
          `<defs>${defs}</defs><rect width="1024" height="512" fill="#e6dccb"/>` +
            `<g filter="url(#b)" fill-opacity=".34">${el(blot(180, 150, 150, R, 0.3), "#c9bca6")}${el(blot(860, 110, 170, R, 0.3), "#cbbfab")}</g>` +
            Array.from({ length: 15 }, (_, i) => {
              const y = -74 + i * 10.6;
              const half = Math.sqrt(Math.max(0, 80 * 80 - y * y));
              return brush((t) => [786 - half + 2 * half * t, 158 + y + 2 * Math.sin(t * 4 + i)], () => 13.6, { seed: 160 + i, color: ROUGE, hairs: 10, steps: 60, dry: (t) => 0.08 + 0.22 * t, grain: 8 });
            }).join("") +
            wash(far, 0.55, "w1") +
            wash(mid, 0.72, "w2") +
            face(1, 640, 158, 452, 350, 92, 0.22) +
            face(2, 642, 156, 604, 356, 96, 0.44) +
            face(3, 644, 158, 760, 344, 84, 0.3) +
            face(4, 646, 162, 880, 352, 58, 0.36) +
            `<g filter="url(#b)"><path d="M-20 352C220 322 420 372 640 352S960 344 1060 356V404C800 388 620 424 420 402S120 398 -20 410Z" fill="#e6dccb" fill-opacity=".94"/></g>` +
            wash(near, 0.9, "w2") +
            brush(bez([-20, 452], [260, 404], [560, 486], [1050, 430]), (t) => 66 * (0.6 + 0.4 * Math.sin(t * 5)), { seed: 44, color: NOIR, hairs: 40, steps: 150, dry: (t) => 0.42 + 0.2 * Math.sin(t * 8), grain: 16 }) +
            pines +
            el(birds, NOIR) +
            seal(118, 330, 1.7) +
            `<rect width="1024" height="512" filter="url(#p)" opacity=".5"/>`,
        ),
      ];
    },
  },
  effects: { goutte },
} satisfies ArtModule;
