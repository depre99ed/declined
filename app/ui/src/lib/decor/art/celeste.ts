// Cabinet céleste : laiton gravé, émail bleu nuit, ivoire. Tout est mesuré, gradué, centré.
import type { ArtModule, EffectArt, Layer } from "../types";
import { at, banner, curve, el, frame, glow, grad, lerp, ln, n, plate, polar, rgrad, ribbon, ring, rng, smooth, spin, sway, TAU, type Pt } from "./kit";

const NUIT = "#0d1322";
const EMAIL = "#17233f";
const IVOIRE = "#f3ead2";
const LAITON = "#d2a550";
const CLAIR = "#ffe9b0";
const SOMBRE = "#7a5520";

const metal = `<linearGradient id="br" gradientUnits="userSpaceOnUse" x1="20" y1="10" x2="300" y2="310"><stop offset="0" stop-color="#fff0c0"/><stop offset=".25" stop-color="#d2a550"/><stop offset=".42" stop-color="#8d6428"/><stop offset=".55" stop-color="#f1d083"/><stop offset=".78" stop-color="#b3843a"/><stop offset="1" stop-color="#6d4a1c"/></linearGradient>`;

const ticks = (c: number, r: (i: number) => [number, number], count: number, from = 0, to = 360) => {
  let d = "";
  for (let i = 0; i < count; i++) {
    const a = lerp(from, to, i / count);
    const [r1, r2] = r(i);
    d += `M${polar(c, c, r1, a).map(n).join(" ")}L${polar(c, c, r2, a).map(n).join(" ")}`;
  }
  return d;
};

/** Phase de lune gravée. p : 0 nouvelle, .5 pleine, 1 nouvelle. */
function moon(x: number, y: number, r: number, p: number, rot = 0, line = 1.2): string {
  const lit = p <= 0.5 ? p * 2 : (1 - p) * 2; // 0..1
  const k = 1 - lit * 2; // 1 = nouvelle, -1 = pleine
  const dir = p <= 0.5 ? 1 : 0;
  const d = `M0 ${n(-r)}A${n(r)} ${n(r)} 0 0 ${dir} 0 ${n(r)}A${n(Math.abs(k) * r)} ${n(r)} 0 0 ${k > 0 ? 1 - dir : dir} 0 ${n(-r)}Z`;
  let o = `<circle r="${n(r)}" fill="${EMAIL}"/>`;
  if (lit > 0.02) {
    const id = `m${Math.round(x * 10)}_${Math.round(y * 10)}`;
    o += el(d, IVOIRE) + `<clipPath id="${id}"><path d="${d}"/></clipPath><g clip-path="url(#${id})" fill="#cdbf9b"><circle cx="${n(-r * 0.3)}" cy="${n(-r * 0.3)}" r="${n(r * 0.24)}"/><circle cx="${n(r * 0.34)}" cy="${n(r * 0.1)}" r="${n(r * 0.17)}"/><circle cx="${n(-r * 0.1)}" cy="${n(r * 0.46)}" r="${n(r * 0.21)}"/><circle cx="${n(r * 0.2)}" cy="${n(-r * 0.56)}" r="${n(r * 0.11)}"/></g>`;
  }
  // Hachures de la partie dans l'ombre.
  if (r > 8) {
    let h = "";
    for (let yy = -r + 3; yy < r - 1; yy += Math.max(2.4, r / 7)) {
      const half = Math.sqrt(r * r - yy * yy);
      const edge = k * half;
      const [a, b] = dir ? [-half + 1, edge - 1] : [-edge + 1, half - 1];
      if (b - a > 1.5) h += `M${n(a)} ${n(yy)}H${n(b)}`;
    }
    o += ln(h, "#4b6290", 0.8);
  }
  o += `<circle r="${n(r)}" fill="none" stroke="${LAITON}" stroke-width="${line}"/>`;
  return at(x, y, rot, o);
}

const sun = (r: number, c1 = LAITON, c2 = CLAIR): string => {
  let o = "";
  for (let i = 0; i < 12; i++) {
    const L = i % 2 ? r * 1.9 : r * 1.7;
    o += at(0, 0, i * 30, i % 2 ? el(`M${n(-r * 0.2)} ${n(-r * 0.9)}L0 ${n(-L)}L${n(r * 0.2)} ${n(-r * 0.9)}Z`, c1) : ln(`M0 ${n(-r * 1.06)}Q${n(r * 0.22)} ${n(-r * 1.28)} 0 ${n(-r * 1.46)}Q${n(-r * 0.2)} ${n(-r * 1.6)} 0 ${n(-L)}`, c1, Math.max(0.8, r * 0.13)));
  }
  return o + `<circle r="${n(r)}" fill="${c2}" stroke="${SOMBRE}" stroke-width="${n(Math.max(0.7, r * 0.1))}"/>`;
};

// ---------- Effet : ciel qui tourne ----------
// Figures inventées : une clé, un renard, une lanterne, une barque, un arc, une plume.
const FIGURES: { p: Pt[]; e: [number, number][] }[] = [
  { p: [[0, 0], [34, -18], [62, 0], [54, 34], [16, 36], [92, 56], [128, 84], [142, 66], [156, 104]], e: [[0, 1], [1, 2], [2, 3], [3, 4], [4, 0], [3, 5], [5, 6], [6, 7], [6, 8]] },
  { p: [[0, 40], [22, 0], [44, 34], [66, 4], [84, 46], [42, 82], [120, 74], [164, 60], [190, 88]], e: [[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 0], [4, 6], [6, 7], [7, 8]] },
  { p: [[40, 0], [10, 30], [70, 30], [4, 90], [76, 90], [40, 120], [40, 62]], e: [[0, 1], [0, 2], [1, 3], [2, 4], [3, 5], [4, 5], [1, 2], [6, 5]] },
  { p: [[0, 60], [40, 90], [110, 92], [150, 56], [70, 60], [74, -10], [122, 38]], e: [[0, 1], [1, 2], [2, 3], [3, 4], [4, 0], [4, 5], [5, 6], [6, 4]] },
  { p: [[0, 0], [46, 20], [70, 62], [60, 110], [22, 142], [96, 74], [140, 84]], e: [[0, 1], [1, 2], [2, 3], [3, 4], [4, 0], [2, 5], [5, 6]] },
];
const constellations: EffectArt = {
  poster: 5,
  create(w, h) {
    const R = rng(48);
    const [ox, oy] = [w * 0.8, h * 0.2];
    const far = Math.hypot(ox, h - oy) + 60;
    const stars = Array.from({ length: 330 }, () => ({ r: far * Math.sqrt(R()), a: R.r(0, TAU), m: R() ** 5, p: R.r(0, TAU) }));
    // Position des figures en coordonnées polaires, réparties sur le disque.
    const figs = Array.from({ length: 20 }, (_, i) => {
      const f = FIGURES[i % FIGURES.length];
      const s = R.r(1.2, 1.7);
      const rr = [230, 560, 820, 1060][i % 4];
      const aa = (Math.floor(i / 4) / 5) * TAU + [0.4, 1.2, 0.1, 0.75][i % 4];
      const rot = R.r(0, TAU);
      const pts = f.p.map(([x, y]): [number, number] => {
        const [px, py] = [(x - 70) * s, (y - 50) * s];
        const gx = Math.cos(aa) * rr + px * Math.cos(rot) - py * Math.sin(rot);
        const gy = Math.sin(aa) * rr + px * Math.sin(rot) + py * Math.cos(rot);
        return [Math.hypot(gx, gy), Math.atan2(gy, gx)];
      });
      return { pts, e: f.e, ph: (i * 0.37) % 1 };
    });
    return (ctx, t) => {
      const rot = t * 0.0125;
      const P = (r: number, a: number): Pt => [ox + r * Math.cos(a + rot), oy + r * Math.sin(a + rot)];
      ctx.strokeStyle = LAITON;
      // Réseau de la carte : parallèles et méridiens.
      ctx.lineWidth = 1.2;
      for (let i = 1; i < 8; i++) {
        ctx.globalAlpha = i % 2 ? 0.2 : 0.34;
        ctx.beginPath();
        ctx.arc(ox, oy, i * 165, 0, TAU);
        ctx.stroke();
      }
      ctx.beginPath();
      for (let i = 0; i < 24; i++) {
        const a = (i / 24) * TAU;
        ctx.moveTo(...P(i % 2 ? 330 : 60, a));
        ctx.lineTo(...P(far, a));
      }
      ctx.globalAlpha = 0.14;
      ctx.stroke();
      ctx.beginPath();
      for (let i = 0; i < 180; i++) {
        const a = (i / 180) * TAU;
        ctx.moveTo(...P(495, a));
        ctx.lineTo(...P(i % 5 ? 503 : 512, a));
      }
      ctx.globalAlpha = 0.4;
      ctx.stroke();
      ctx.fillStyle = IVOIRE;
      for (const s of stars) {
        const [x, y] = P(s.r, s.a);
        if (x < -5 || y < -5 || x > w + 5 || y > h + 5) continue;
        ctx.globalAlpha = 0.32 + 0.4 * s.m + 0.2 * Math.sin(t * 1.3 + s.p);
        ctx.beginPath();
        ctx.arc(x, y, 1.1 + s.m * 2.6, 0, TAU);
        ctx.fill();
      }
      // Les figures se tracent puis s'effacent, chacune à son tour.
      for (const f of figs) {
        const u = (t / 16 + f.ph) % 1;
        const draw = smooth(0.02, 0.3, u) * f.e.length;
        const vis = 1 - smooth(0.86, 0.98, u);
        ctx.strokeStyle = CLAIR;
        ctx.lineWidth = 2.4;
        ctx.globalAlpha = 0.85 * vis;
        ctx.beginPath();
        f.e.forEach(([a, b], i) => {
          const k = Math.min(1, draw - i);
          if (k <= 0) return;
          const [p, q] = [P(...f.pts[a]), P(...f.pts[b])];
          ctx.moveTo(...p);
          ctx.lineTo(lerp(p[0], q[0], k), lerp(p[1], q[1], k));
        });
        ctx.stroke();
        for (const s of f.pts) {
          const [x, y] = P(...s);
          ctx.globalAlpha = 0.95;
          ctx.fillStyle = NUIT;
          ctx.beginPath();
          ctx.arc(x, y, 7, 0, TAU);
          ctx.fill();
          ctx.fillStyle = CLAIR;
          ctx.beginPath();
          ctx.arc(x, y, 3.6, 0, TAU);
          ctx.fill();
          ctx.globalAlpha = 0.5 * vis;
          ctx.lineWidth = 1.1;
          ctx.beginPath();
          ctx.arc(x, y, 8.4, 0, TAU);
          ctx.stroke();
        }
      }
    };
  },
};

const gear = (r: number, teeth: number, c = "url(#br)"): string => {
  let d = "";
  for (let i = 0; i < teeth; i++) {
    const s = 360 / teeth;
    const a = i * s;
    d += `${i ? "L" : "M"}${polar(0, 0, r * 0.9, a).map(n).join(" ")}L${polar(0, 0, r, a + s * 0.18).map(n).join(" ")}L${polar(0, 0, r, a + s * 0.46).map(n).join(" ")}L${polar(0, 0, r * 0.9, a + s * 0.64).map(n).join(" ")}`;
  }
  let holes = "";
  for (let i = 0; i < 5; i++) {
    const p = (q: number, a: number) => polar(0, 0, q, i * 72 + a).map(n).join(" ");
    holes += `M${p(r * 0.36, 8)}L${p(r * 0.72, 6)}A${n(r * 0.72)} ${n(r * 0.72)} 0 0 1 ${p(r * 0.72, 66)}L${p(r * 0.36, 64)}A${n(r * 0.36)} ${n(r * 0.36)} 0 0 0 ${p(r * 0.36, 8)}Z`;
  }
  return `<path d="${d}Z${holes}" fill="${c}" fill-rule="evenodd" stroke="${SOMBRE}" stroke-width="1.4"/><circle r="${n(r * 0.8)}" fill="none" stroke="${SOMBRE}" stroke-width="1" stroke-opacity=".7"/><circle r="${n(r * 0.2)}" fill="${NUIT}" stroke="${CLAIR}" stroke-width="1.6"/>`;
};

export default {
  layers: {
    astrolabe: (): Layer[] => {
      // Limbe gradué, araignée à flèches qui tourne, soleil et lune sur leurs bras.
      const limb =
        `<defs>${metal}</defs>` + el(ring(120, 142), "url(#br)", `stroke="${NUIT}" stroke-width="2"`) + el(ring(124.5, 134), NUIT) +
        ln(ticks(160, (i) => [134.6, i % 5 ? 137.4 : 140.4], 180), "#3b270c", 1) + ln(ticks(160, (i) => [125.4, i % 6 ? 128 : 133], 72), LAITON, 1.1) +
        Array.from({ length: 12 }, (_, i) => at(...polar(160, 160, 129.4, i * 30 + 15), i * 30 + 15, [`<circle r="2.6" fill="none" stroke="${IVOIRE}" stroke-width="1.2"/>`, ln("M-2.6 2.4L0 -2.8L2.6 2.4Z", IVOIRE, 1.2), ln("M-2.6 0H2.6M0 -2.8V2.8", IVOIRE, 1.2), ln("M-2.4 -2.2Q0 3.8 2.4 -2.2", IVOIRE, 1.2)][i % 4])).join("") +
        `<circle cx="160" cy="160" r="121.6" fill="none" stroke="${CLAIR}" stroke-width="1.2"/>`;
      let rete = `<defs>${metal}</defs>` + el(ring(144.5, 149), "url(#br)", `stroke="${NUIT}" stroke-width="1.4"`);
      const names = 14;
      for (let i = 0; i < names; i++) {
        const a = (i / names) * 360 + (i % 3) * 4;
        const L = i % 2 ? 11.5 : 8;
        // Flèche en flamme, pointe d'étoile.
        rete += at(...polar(160, 160, 148, a), a, el(`M-5 1C-4 ${n(-L * 0.4)} 1 ${n(-L * 0.4)} -2 ${n(-L * 0.8)}Q-2 ${n(-L * 1.02)} 1 ${n(-L * 1.08)}Q0 ${n(-L * 0.7)} 3.4 ${n(-L * 0.42)}Q5.6 ${n(-L * 0.2)} 4 1Z`, "url(#br)", `stroke="${NUIT}" stroke-width="1"`));
        if (i % 2 === 0) rete += at(...polar(160, 160, 141, a + 13), a + 13, `<circle r="2" fill="${CLAIR}" stroke="${NUIT}" stroke-width="1"/>`);
      }
      const hand = (body: string) => frame(`<g transform="translate(160 11)">${body}</g>`, undefined);
      return [
        frame(limb),
        { ...frame(rete), motion: spin(90, true) },
        { ...hand(`<circle cy="7" r="9.6" fill="${NUIT}"/><g transform="translate(0 7)">${sun(6.4)}</g>`), motion: { ...spin(48), phase: 0.12 } },
        { ...frame(moon(160, 17, 9.4, 0.2, -30, 1.6)), motion: { ...spin(31), phase: 0.62 } },
      ].map((l) => rotatedRest(l as Layer));
    },
    phases: (): Layer[] => {
      const N = 14;
      let base = `<defs>${metal}</defs>` + el(ring(120.4, 153), NUIT, `stroke="${LAITON}" stroke-width="1.6"`) + `<circle cx="160" cy="160" r="137" fill="none" stroke="${SOMBRE}" stroke-width="1"/>` + ln(ticks(160, (i) => [121.4, i % 4 ? 123.4 : 126], 112), LAITON, 0.9) + ln(ticks(160, (i) => [152, i % 4 ? 150.4 : 148], 112), LAITON, 0.9);
      let moons = "";
      for (let i = 0; i < N; i++) {
        const a = (i / N) * 360;
        const p = (i / N + 0.5) % 1;
        const big = 1 - Math.min(i, N - i) / (N / 2);
        const r = lerp(8.4, 15.4, big ** 1.5);
        if (i) moons += moon(...polar(160, 160, 137, a), r, p, a, 1.3);
      }
      const R = rng(2);
      let st = "";
      for (let i = 0; i < 60; i++) st += `<circle cx="${polar(160, 160, R.r(126, 148), R.r(0, 360)).map(n).join('" cy="')}" r="${n(R.r(0.5, 1.2))}"/>`;
      base += `<g fill="${IVOIRE}" fill-opacity=".8">${st}</g>`;
      return [frame(base, spin(120)), frame(moons), frame(`<circle cx="160" cy="23" r="21" fill="${NUIT}"/>` + moon(160, 23, 18.6, 0.5, 0, 2.2)), frame(`<circle cx="160" cy="23" r="21.4" fill="none" stroke="${CLAIR}" stroke-width="1.6" stroke-dasharray="1.4 3.4"/>`, { ...spin(20), origin: "50% 7.2%" })];
    },
    ecliptique: (): Layer[] => {
      const [cx, cy] = [566, 190];
      let o = "";
      const rs = [54, 84, 116, 150, 188, 230, 276];
      rs.forEach((r, i) => (o += `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="${i % 2 ? SOMBRE : LAITON}" stroke-width="${i === 3 ? 2.6 : 1.4}"/>`));
      const tk = (r1: number, r2: number, c: number, every: number) => {
        let d = "";
        for (let i = 0; i < c; i++) {
          const a = -100 + (i / c) * 200;
          d += `M${polar(cx, cy, r1, a).map(n).join(" ")}L${polar(cx, cy, i % every ? lerp(r1, r2, 0.5) : r2, a).map(n).join(" ")}`;
        }
        return d;
      };
      o += ln(tk(150, 160, 120, 5), LAITON, 1.3) + ln(tk(230, 240, 150, 6), LAITON, 1.1) + ln(tk(84, 78, 60, 4), LAITON, 1.1);
      const R = rng(6);
      let st = "";
      for (let i = 0; i < 50; i++) st += `<circle cx="${n(R.r(230, 640))}" cy="${n(R.r(4, 156))}" r="${n(R.r(0.7, 1.8))}"/>`;
      const planet = (r: number, a: number, s: number, c: string, d: string, more = "") => {
        const [x, y] = polar(cx, cy, r, a);
        return `<g transform="translate(${n(x)} ${n(y)})"><circle r="${s + 3}" fill="${NUIT}"/><circle r="${s}" fill="${c}"/><path d="M${n(-s * 0.3)} ${n(-s * 0.95)}A${s} ${s} 0 1 0 ${n(s * 0.95)} ${n(s * 0.3)}A${n(s * 1.2)} ${n(s * 1.2)} 0 0 1 ${n(-s * 0.3)} ${n(-s * 0.95)}Z" fill="${d}"/>${more}<circle r="${s}" fill="none" stroke="${CLAIR}" stroke-width="1.4"/></g>`;
      };
      const saturn = ln("M-21 5C-26 -1 20 -12 23 -6C25 0 -14 11 -21 5", CLAIR, 2);
      return [
        plate(`<g fill="${IVOIRE}" fill-opacity=".85">${st}</g>` + o + `<g transform="translate(${cx} ${cy - 40})">${sun(20)}</g>`),
        plate(planet(116, -22, 9, "#7fa3a0", "#3f6466") + planet(188, 14, 11, "#c96f46", "#7d3a22"), sway(3, 14, "88.4% 118.7%")),
        plate(planet(150, -47, 13, "#5577a8", "#2b4270", ln("M-9 -3Q0 -6 10 -2M-11 3Q0 0 11 4", "#a9c0dd", 1.4)) + planet(230, -20, 12, "#d8b677", "#94712f", saturn), sway(-2.4, 19, "88.4% 118.7%")),
      ];
    },
    lunaison: (): Layer[] => {
      const xs = [250, 296, 350, 418, 500, 568, 622];
      const rs = [12, 17, 24, 32, 44, 26, 18];
      const ps = [0.06, 0.14, 0.23, 0.35, 0.5, 0.68, 0.8];
      let o = ln("M40 80H640", SOMBRE, 1.2) + ln(Array.from({ length: 75 }, (_, i) => `M${44 + i * 8} ${i % 5 ? 136 : 130}V142`).join("") + "M40 142H640", LAITON, 1.2, 'stroke-opacity=".9"') + ln("M40 18H640", LAITON, 1.2, 'stroke-opacity=".9"');
      xs.forEach((x, i) => (o += ln(`M${x} 80V130`, SOMBRE, 1) + `<circle cx="${x}" cy="80" r="${rs[i] + 4}" fill="${NUIT}"/>` + (i === 4 ? "" : moon(x, 80, rs[i], ps[i], 0, 1.8))));
      const halo = Array.from({ length: 36 }, (_, i) => `M${polar(500, 80, 50, i * 10).map(n).join(" ")}L${polar(500, 80, i % 3 ? 54 : 59, i * 10).map(n).join(" ")}`).join("");
      return [plate(o), plate(moon(500, 80, 44, 0.5, 0, 2.4)), plate(ln(halo, CLAIR, 1.8), { ...spin(60), origin: "78.125% 50%" })];
    },
    planetaire: (): Layer[] => {
      const R = rng(77);
      const [cx, cy] = [512, 268];
      let bg = `<defs>${metal.replace('x1="20" y1="10" x2="300" y2="310"', 'x1="200" y1="60" x2="820" y2="460"')}${rgrad("sk", [[0, "#22304f"], [0.6, "#121a30"], [1, "#0a0f1d"]], [0.5, 0.5, 0.62])}${rgrad("sb", [[0, "#fff8dc"], [0.45, "#f3cd75"], [1, "#8d6428"]], [0.36, 0.32, 0.7])}</defs><rect width="1024" height="512" fill="url(#sk)"/>`;
      let st = "";
      for (let i = 0; i < 150; i++) st += `<circle cx="${n(R.r(0, 1024))}" cy="${n(R.r(0, 512))}" r="${n(0.6 + 1.7 * R() ** 4)}"/>`;
      bg += `<g fill="${IVOIRE}" fill-opacity=".7">${st}</g>`;
      // Cercles gradués vus de biais.
      const k = 0.34;
      const rs = [120, 178, 244, 320, 408];
      const E = (r: number, a: number): Pt => [cx + r * Math.sin((a * Math.PI) / 180), cy - r * k * Math.cos((a * Math.PI) / 180)];
      const half = (r: number, front: boolean) => `<path d="M${n(cx - r)} ${cy}A${r} ${n(r * k)} 0 0 ${front ? 0 : 1} ${n(cx + r)} ${cy}"`;
      let back = "";
      let front = "";
      rs.forEach((r, i) => {
        const w = i === 4 ? 9 : 3.4;
        for (const f of [false, true]) {
          const s = half(r, f) + ` fill="none" stroke="${NUIT}" stroke-width="${w + 3}"/>` + half(r, f) + ` fill="none" stroke="url(#br)" stroke-width="${w}"/>`;
          if (f) front += s;
          else back += s;
        }
      });
      let tk = "";
      for (let i = 0; i < 144; i++) {
        const a = i * 2.5;
        const [x, y] = E(404, a);
        const [x2, y2] = E(i % 6 ? 409 : 413, a);
        tk += `M${n(x)} ${n(y)}L${n(x2)} ${n(y2)}`;
      }
      front += ln(tk, "#3b270c", 1.2);
      // Socle et colonne.
      const base = `<defs>${metal.replace('x1="20" y1="10" x2="300" y2="310"', 'x1="430" y1="390" x2="590" y2="512"')}</defs>` + el("M452 512C458 486 474 474 490 470V396H534V470C550 474 566 486 572 512Z", "url(#br)", `stroke="${NUIT}" stroke-width="2.4"`) + ln("M484 408H540M484 418H540M476 478H548", SOMBRE, 2.4) + ln("M500 398V470", CLAIR, 2, 'stroke-opacity=".8"');
      const ball = (r: number, a: number, s: number, c: string, d: string, extra = "") => {
        const [x, y] = E(r, a);
        return ln(`M${n(x)} ${n(y)}V${n(y - s * 0.9)}`, LAITON, 3) + `<g transform="translate(${n(x)} ${n(y - s * 1.5)})"><circle r="${s + 2}" fill="${NUIT}"/><circle r="${s}" fill="${c}"/>${extra}<path d="M${n(-s * 0.4)} ${n(-s * 0.91)}A${s} ${s} 0 1 0 ${n(s * 0.91)} ${n(s * 0.4)}A${n(s * 1.24)} ${n(s * 1.24)} 0 0 1 ${n(-s * 0.4)} ${n(-s * 0.91)}Z" fill="${d}" fill-opacity=".72"/><ellipse cx="${n(-s * 0.36)}" cy="${n(-s * 0.42)}" rx="${n(s * 0.2)}" ry="${n(s * 0.13)}" transform="rotate(-40 ${n(-s * 0.36)} ${n(-s * 0.42)})" fill="#fff" fill-opacity=".85"/></g>`;
      };
      const rod = (r: number, a: number) => ln(`M${cx} ${cy}L${E(r, a).map(n).join(" ")}`, NUIT, 7) + ln(`M${cx} ${cy}L${E(r, a).map(n).join(" ")}`, LAITON, 3.4);
      const pl: [number, number, number, string, string, string][] = [
        [120, 248, 11, "#b9aa8b", "#5d5038", ""],
        [178, 62, 17, "#e0b06a", "#7d5520", ln("M-14 -4Q0 -9 15 -3M-16 4Q0 0 16 5", "#f6d9a4", 1.8)],
        [244, 306, 20, "#4f7fa8", "#1c3558", el("M-12 -10C-4 -16 6 -12 4 -5C2 0 -8 -2 -12 -10ZM2 4C10 2 16 6 12 12C6 14 0 10 2 4Z", "#8fb58a")],
        [320, 118, 15, "#c4623c", "#662a16", ""],
        [408, 236, 34, "#d9b98a", "#7a5a30", ln("M-30 -12Q0 -20 31 -11M-33 2Q0 -6 33 3M-29 15Q0 8 29 16", "#a87848", 4)],
        [408, 66, 24, "#cdb676", "#6d5722", ln("M-42 12C-52 0 40 -24 46 -12C50 0 -28 24 -42 12", CLAIR, 3.6)],
      ];
      const b = pl.filter(([, a]) => Math.cos((a * Math.PI) / 180) > 0);
      const f = pl.filter(([, a]) => Math.cos((a * Math.PI) / 180) <= 0);
      const draw = (l: typeof pl) => l.map((p) => ball(...p)).join("");
      const gearDef = `<defs>${metal.replace('x1="20" y1="10" x2="300" y2="310"', 'x1="-90" y1="-90" x2="90" y2="90"')}</defs>`;
      const solar = `<g transform="translate(${cx} ${cy - 66})">${Array.from({ length: 24 }, (_, i) => at(0, 0, i * 15, el(`M-3 -46L0 ${i % 2 ? -62 : -76}L3 -46Z`, "url(#br)"))).join("")}<circle r="48" fill="${NUIT}"/><circle r="45" fill="url(#sb)"/>${ln("M-44 -4Q0 12 44 -4M-38 -22Q0 -8 38 -22M-38 18Q0 32 38 18", SOMBRE, 1.6, 'stroke-opacity=".5"')}<ellipse cx="-16" cy="-20" rx="10" ry="6" transform="rotate(-38 -16 -20)" fill="#fff" fill-opacity=".9"/></g>`;
      return [
        banner(bg + back + rs.map((r, i) => (i < 5 ? pl.filter((p) => p[0] === r).map((p) => (Math.cos((p[1] * Math.PI) / 180) > 0 ? rod(p[0], p[1]) : "")).join("") : "")).join("") + draw(b)),
        banner(base),
        banner(`<g transform="translate(${cx} ${cy + 118})">${gearDef}${gear(48, 24)}</g>`, { ...spin(26), origin: `50% ${((cy + 118) / 512) * 100}%` }),
        banner(`<g transform="translate(${cx + 66} ${cy + 156})">${gearDef}${gear(30, 15)}</g>`, { ...spin(16.25, true), origin: `${((cx + 66) / 1024) * 100}% ${((cy + 156) / 512) * 100}%` }),
        banner(`<defs>${metal.replace('x1="20" y1="10" x2="300" y2="310"', 'x1="200" y1="60" x2="820" y2="460"')}${rgrad("sb", [[0, "#fff8dc"], [0.45, "#f3cd75"], [1, "#8d6428"]], [0.36, 0.32, 0.7])}</defs>` + front + solar + f.map((p) => rod(p[0], p[1])).join("") + draw(f)),
      ];
    },
    "carte-du-ciel": (): Layer[] => {
      const R = rng(90);
      const [cx, cy] = [512, 256];
      const P = (r: number, a: number) => polar(cx, cy, r, a);
      let o = "";
      for (const r of [90, 180, 270, 372]) o += `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="${LAITON}" stroke-opacity="${r === 270 ? 0.9 : 0.45}" stroke-width="${r === 270 ? 2 : 1.2}"/>`;
      let mer = "";
      for (let i = 0; i < 24; i++) mer += `M${P(i % 2 ? 90 : 14, i * 15).map(n).join(" ")}L${P(640, i * 15).map(n).join(" ")}`;
      o += ln(mer, LAITON, 1, 'stroke-opacity=".3"');
      let tk = "";
      for (let i = 0; i < 180; i++) tk += `M${P(372, i * 2).map(n).join(" ")}L${P(i % 5 ? 379 : 386, i * 2).map(n).join(" ")}M${P(270, i * 2).map(n).join(" ")}L${P(i % 5 ? 274 : 279, i * 2).map(n).join(" ")}`;
      o += ln(tk, LAITON, 1.2, 'stroke-opacity=".8"');
      // Écliptique décentrée et Voie lactée en pointillé.
      o += `<circle cx="${cx + 58}" cy="${cy - 34}" r="224" fill="none" stroke="#c9604a" stroke-width="1.8" stroke-dasharray="9 5"/>`;
      let milk = "";
      for (let i = 0; i < 1500; i++) {
        const u = R.r(-1, 1);
        const v = (R() + R() + R() - 1.5) * 74 * (1 + 0.5 * Math.sin(u * 7));
        const x = cx + u * 640;
        const y = cy + u * 210 + Math.sin(u * 3.4) * 66 + v;
        milk += `<circle cx="${n(x)}" cy="${n(y)}" r="${n(R.r(0.5, 1.3))}"/>`;
      }
      o += `<g fill="#9fb2d6" fill-opacity=".62">${milk}</g>`;
      let st = "";
      for (let i = 0; i < 160; i++) {
        const [x, y] = P(620 * Math.sqrt(R()), R.r(0, 360));
        st += `<circle cx="${n(x)}" cy="${n(y)}" r="${n(0.8 + 2 * R() ** 4)}"/>`;
      }
      o += `<g fill="${IVOIRE}">${st}</g>`;
      const spots: [number, number, number, number][] = [[150, 74, 1.15, 0], [330, 118, 1.05, 1], [612, 60, 1.2, 2], [742, 230, 1.15, 3], [420, 300, 1.05, 4], [880, 90, 1, 1], [110, 300, 1.1, 2], [600, 340, 0.9, 0], [900, 370, 1, 4]];
      for (const [x, y, s, f] of spots) {
        const g = FIGURES[f];
        const pt = g.p.map(([a, b]): Pt => [x + (a - 70) * s, y + (b - 50) * s]);
        o += ln(g.e.map(([a, b]) => `M${pt[a].map(n).join(" ")}L${pt[b].map(n).join(" ")}`).join(""), CLAIR, 1.7, 'stroke-opacity=".9"');
        pt.forEach(([a, b], i) => (o += `<circle cx="${n(a)}" cy="${n(b)}" r="${i % 3 ? 6 : 8}" fill="${EMAIL}"/>` + (i % 3 ? `<circle cx="${n(a)}" cy="${n(b)}" r="3" fill="${IVOIRE}"/>` : el(Array.from({ length: 8 }, (_, q) => `${q ? "L" : "M"}${polar(a, b, q % 2 ? 2.4 : 7.4, q * 45).map(n).join(" ")}`).join("") + "Z", CLAIR))));
      }
      return [
        banner(`<defs>${rgrad("ck", [[0, "#213257"], [0.7, "#142040"], [1, "#0b1226"]], [0.5, 0.5, 0.62])}</defs><rect width="1024" height="512" fill="url(#ck)"/>`),
        banner(o, { frames: [{ transform: "scale(1.07) rotate(-1.7deg)" }, { transform: "scale(1.07) rotate(1.7deg)" }], ms: 26000, easing: "ease-in-out", alternate: true, phase: 0.5 }),
        banner(`<g transform="translate(${cx} ${cy})">${sun(11)}</g>`),
      ];
    },
  },
  effects: { constellations },
} satisfies ArtModule;

/** Pose fixe d'un calque qui tourne : le tourner aussi dans la version sans mouvement. */
function rotatedRest(l: Layer): Layer {
  const ph = l.motion?.phase;
  if (!ph) return l;
  const a = n(ph * 360);
  return { ...l, svg: l.svg.replace(/(<svg[^>]*>)([\s\S]*)<\/svg>/, `$1<g transform="rotate(${a} 160 160)">$2</g></svg>`), motion: { ...l.motion!, phase: 0 } };
}
void [curve, glow, grad, ribbon];
