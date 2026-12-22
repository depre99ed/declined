// Vêpres : gothique au trait, blanc os sur noir, métal froid, un seul rouge sombre.
import type { ArtModule, EffectArt } from "../types";
import { at, banner, bez, bob, bramble, curve, el, frame, glow, grad, lerp, ln, n, off, plate, polar, poly, rgrad, ribbon, ring, rng, smooth, spin, sway, TAU, type Line, type Pt } from "./kit";

const OS = "#ece4d6";
const PIERRE = "#a79e91";
const NOIR = "#120e0f";
const SANG = "#c01a27";
const SANG2 = "#6d0c14";

/** Arc brisé : largeur 2w, naissance à y, pied à `base`. */
const arch = (x: number, w: number, y: number, base: number, k = 1.7): string => {
  const R = w * k;
  const h = Math.sqrt(R * R - (R - w) ** 2);
  return `M${n(x - w)} ${n(base)}V${n(y)}A${n(R)} ${n(R)} 0 0 1 ${n(x)} ${n(y - h)}A${n(R)} ${n(R)} 0 0 1 ${n(x + w)} ${n(y)}V${n(base)}`;
};

// ---------- Cadres ----------
function wing(): string {
  const wrist = polar(160, 160, 159, 43);
  const shoulder = polar(160, 160, 134, 9);
  const tips: Pt[] = [polar(160, 160, 159, 76), polar(160, 160, 156, 101), polar(160, 160, 149, 124), polar(160, 160, 138, 145)];
  const dips: Pt[] = [polar(160, 160, 140, 90), polar(160, 160, 137, 113), polar(160, 160, 131, 135)];
  const elbow = polar(160, 160, 139, 25);
  let edge = `M${n(shoulder[0])} ${n(shoulder[1])}Q${n(elbow[0] - 1)} ${n(elbow[1] + 3)} ${n(wrist[0])} ${n(wrist[1])}`;
  const c1 = polar(160, 160, 163, 62);
  edge += `Q${n(c1[0])} ${n(c1[1])} ${n(tips[0][0])} ${n(tips[0][1])}`;
  for (let i = 0; i < 3; i++) {
    const [d, t] = [dips[i], tips[i + 1]];
    const a = polar(160, 160, 141 - i * 3, [83, 107, 129][i]);
    edge += `Q${n(a[0])} ${n(a[1])} ${n(d[0])} ${n(d[1])}Q${n(lerp(d[0], t[0], 0.6) - 1)} ${n(lerp(d[1], t[1], 0.35))} ${n(t[0])} ${n(t[1])}`;
  }
  // Retour le long de l'avatar.
  edge += curve(Array.from({ length: 12 }, (_, i) => polar(160, 160, 118.5, lerp(142, 7, i / 11)))).replace("M", "L") + "Z";
  const fingers = tips.map((t, i) => {
    const m = polar(160, 160, 152 - i * 4.5, lerp(43, [76, 101, 124, 145][i], 0.52));
    return bez(wrist, [lerp(wrist[0], m[0], 0.7), lerp(wrist[1], m[1], 0.7)], m, t) as Line;
  });
  let out = el(edge, "url(#mb)", `stroke="${OS}" stroke-width="1.7" stroke-linejoin="round"`);
  // Plis de la membrane.
  let folds = "";
  fingers.forEach((f, i) => {
    for (let k = 1; k <= 3; k++) {
      const s = f(0.24 + k * 0.2);
      const e = polar(160, 160, 121, [58, 83, 107, 129][i] + k * 5);
      folds += `M${n(s[0])} ${n(s[1])}Q${n(lerp(s[0], e[0], 0.4) + 2)} ${n(lerp(s[1], e[1], 0.5) + 3)} ${n(e[0])} ${n(e[1])}`;
    }
  });
  out += ln(folds, PIERRE, 0.8, 'stroke-opacity=".55"');
  for (const f of fingers) out += el(ribbon(f, (t) => lerp(4.2, 0.9, t), 18), OS);
  const arm = bez(shoulder, elbow, elbow, wrist);
  out += el(ribbon(arm, (t) => lerp(8, 5, t), 16), OS) + ln(curve([arm(0.1), arm(0.5), arm(0.92)]), NOIR, 1, 'stroke-opacity=".5"');
  // Griffe du pouce.
  const g = polar(160, 160, 159.5, 34);
  out += el(`M${n(wrist[0] - 3)} ${n(wrist[1] - 1)}Q${n(g[0] + 5)} ${n(g[1] - 1)} ${n(g[0] - 3)} ${n(g[1] - 4)}Q${n(g[0] + 1)} ${n(g[1] + 5)} ${n(wrist[0] - 4)} ${n(wrist[1] + 4)}Z`, OS) + `<circle cx="${n(wrist[0])}" cy="${n(wrist[1])}" r="3.6" fill="${OS}"/>`;
  return out;
}

const batHead = () =>
  at(160, 27, 0, el("M-14 14C-22 4 -21 -9 -22 -24C-13 -20 -8 -14 -6 -9C-2 -11 2 -11 6 -9C8 -14 13 -20 22 -24C21 -9 22 4 14 14C9 22 4 25 0 26C-4 25 -9 22 -14 14Z", NOIR, `stroke="${OS}" stroke-width="1.7" stroke-linejoin="round"`) +
    el("M-18 -17C-13 -13 -11 -8 -10 -3C-14 -3 -17 -8 -18 -17ZM18 -17C13 -13 11 -8 10 -3C14 -3 17 -8 18 -17Z", PIERRE, 'fill-opacity=".6"') +
    el("M-11 3C-8 0 -5 1 -3 5C-6 7 -10 7 -11 3ZM11 3C8 0 5 1 3 5C6 7 10 7 11 3Z", "#f0303d") +
    ln("M-3 11Q0 8 3 11M-7 15Q0 20 7 15", OS, 1.4) + el("M-4.5 16.4L-3 21.5L-1.6 17.4ZM4.5 16.4L3 21.5L1.6 17.4Z", OS));

function rosace(): { stone: string; glass: string; light: string } {
  // Roue de pierre : seize oculus à quatre feuilles entre deux cercles, écoinçons vitrés.
  const N = 16;
  const reds = ["#a5141f", "#5a0b12", "#c4202c", "#7b0f18"];
  let glass = el(ring(121, 156), "#26070b");
  let light = "";
  let stone = "";
  let fine = "";
  for (let i = 0; i < N; i++) {
    const a = (i / N) * 360;
    const s = 360 / N;
    const [cx, cy] = polar(160, 160, 139, a);
    // Écoinçons : un haut, un bas, entre deux oculus.
    const p = (r: number, d: number) => polar(160, 160, r, a + d).map(n).join(" ");
    const up = `M${p(155, s / 2 - 6.4)}Q${p(150, s / 2 - 1.6)} ${p(142, s / 2)}Q${p(150, s / 2 + 1.6)} ${p(155, s / 2 + 6.4)}Z`;
    const low = `M${p(123, s / 2 - 6.6)}Q${p(129, s / 2 - 1.4)} ${p(136, s / 2)}Q${p(129, s / 2 + 1.4)} ${p(123, s / 2 + 6.6)}Z`;
    glass += el(up, reds[(i + 1) % 4]) + el(low, reds[(i + 3) % 4]);
    fine += up + low;
    // Quatre-feuilles.
    let foil = "";
    let petals = "";
    for (let k = 0; k < 4; k++) {
      const [fx, fy] = polar(0, 0, 5.7, k * 90);
      petals += `<circle cx="${n(fx)}" cy="${n(fy)}" r="5.5" fill="${reds[(i + k) % 2 ? 2 : 0]}"/>`;
      foil += `<circle cx="${n(fx)}" cy="${n(fy)}" r="5.5" fill="none" stroke="${OS}" stroke-width="1.5"/>`;
    }
    glass += at(cx, cy, a, petals + `<circle r="4" fill="#f3c98a"/>`);
    if (i % 2) light += at(cx, cy, a, petals.replace(/fill="[^"]+"/g, 'fill="#ff6a55"') + `<circle r="4" fill="#fff0cc"/>`);
    else light += el(up + low, "#ff6a55");
    stone += at(cx, cy, a, foil + `<circle r="4" fill="none" stroke="${OS}" stroke-width="1.5"/>`) + `<circle cx="${n(cx)}" cy="${n(cy)}" r="13.4" fill="none" stroke="${OS}" stroke-width="2.6"/>`;
    // Redents sur le bord extérieur.
    const [tx, ty] = polar(160, 160, 156, a + s / 2);
    stone += at(tx, ty, a + s / 2, el("M-7 1.5Q-2 0 0 -3.4Q2 0 7 1.5Z", OS));
  }
  stone += ln(fine, OS, 1.4);
  for (const [r, w] of [[156, 3], [122, 3]]) stone += `<circle cx="160" cy="160" r="${r}" fill="none" stroke="${OS}" stroke-width="${w}"/>`;
  stone += `<circle cx="160" cy="160" r="119.6" fill="none" stroke="${NOIR}" stroke-width="2"/>`;
  return { stone, glass, light };
}

const blade = (a: number): string => {
  // Lame courbe à deux pans : arête claire, creux sombre.
  const l: Line = (t) => polar(160, 160, 123 + 35 * t ** 1.25, a + 76 * t);
  const w = (t: number) => 29 * (1 - t) ** 0.72 * smooth(-0.12, 0.2, t) + 0.3;
  const spine: Pt[] = Array.from({ length: 22 }, (_, i) => off(l, i / 21, 0));
  const outer: Pt[] = Array.from({ length: 22 }, (_, i) => off(l, i / 21, -w(i / 21) / 2));
  const inner: Pt[] = Array.from({ length: 22 }, (_, i) => off(l, i / 21, w(i / 21) / 2));
  const facet = (e: Pt[]) => curve(e) + curve([...spine].reverse()).replace("M", "L") + "Z";
  const groove = Array.from({ length: 10 }, (_, i) => off(l, 0.2 + i * 0.045, -w(0.2 + i * 0.045) * 0.2));
  return (
    el(ribbon(l, (t) => w(t) + 3.4, 26), NOIR) + el(facet(outer), "url(#m1)") + el(facet(inner), "url(#m2)") + ln(curve(spine), "#ffffff", 0.9, 'stroke-opacity=".85"') + ln(curve(outer.slice(1)), "#ffffff", 1.1) + ln(curve(groove), "#4a4f57", 2.2) + ln(curve(groove.map(([x, y]) => [x + 0.7, y + 0.8] as Pt)), "#ffffff", 0.6, 'stroke-opacity=".7"')
  );
};

// ---------- Effet : une nuée devant la lune rouge ----------
const batPath = (f: number): Path2D => {
  // f de -1 (ailes basses) à 1 (ailes hautes)
  const y = -f * 15;
  const p = new Path2D();
  p.moveTo(0, -5);
  p.lineTo(-2.4, -9);
  p.lineTo(-4, -4);
  p.quadraticCurveTo(-13, -6 + y * 0.35, -20, -9 + y);
  p.quadraticCurveTo(-32, -6 + y * 0.9, -40, 5 + y * 0.45);
  p.quadraticCurveTo(-31, 1 + y * 0.5, -27, 8 + y * 0.32);
  p.quadraticCurveTo(-21, 2 + y * 0.3, -15, 8 + y * 0.12);
  p.quadraticCurveTo(-9, 3, -4, 7);
  p.lineTo(0, 13);
  p.lineTo(4, 7);
  p.quadraticCurveTo(9, 3, 15, 8 + y * 0.12);
  p.quadraticCurveTo(21, 2 + y * 0.3, 27, 8 + y * 0.32);
  p.quadraticCurveTo(31, 1 + y * 0.5, 40, 5 + y * 0.45);
  p.quadraticCurveTo(32, -6 + y * 0.9, 20, -9 + y);
  p.quadraticCurveTo(13, -6 + y * 0.35, 4, -4);
  p.lineTo(2.4, -9);
  p.closePath();
  return p;
};
const nuee: EffectArt = {
  poster: 5.2,
  create(w, h) {
    const R = rng(66);
    const poses = Array.from({ length: 9 }, (_, i) => batPath(-1 + i / 4));
    const moon = new OffscreenCanvas(420, 420);
    const m = moon.getContext("2d")!;
    // Lune gravée : trame de lignes d'épaisseur variable.
    m.beginPath();
    m.arc(210, 210, 190, 0, TAU);
    m.clip();
    m.fillStyle = "#2a0609";
    m.fillRect(0, 0, 420, 420);
    m.strokeStyle = SANG;
    const seas = Array.from({ length: 9 }, () => [R.r(90, 330), R.r(80, 340), R.r(22, 66)]);
    for (let y = 22; y < 400; y += 6.4) {
      for (let x = 14; x < 406; x += 4) {
        const nx = (x - 210) / 190;
        const ny = (y - 210) / 190;
        let v = 0.95 - 0.75 * smooth(0.1, 1.1, Math.hypot(nx + 0.45, ny + 0.4) / 1.5);
        for (const [sx, sy, sr] of seas) v -= 0.42 * (1 - smooth(sr * 0.7, sr * 1.15, Math.hypot(x - sx, y - sy)));
        m.lineWidth = Math.max(0.5, 5.6 * v);
        m.beginPath();
        m.moveTo(x, y);
        m.lineTo(x + 4.3, y);
        m.stroke();
      }
    }
    const bats = Array.from({ length: 30 }, (_, i) => {
      const z = (i / 30) ** 1.6;
      return { z, s: lerp(0.32, 1.75, z), t0: R(), T: lerp(17, 8.5, z), y0: R.r(0.5, 1.15), amp: R.r(20, 70), dir: R() < 0.72 ? 1 : -1, f: R.r(8, 12) * lerp(1.15, 0.7, z), ph: R.r(0, TAU) };
    });
    return (ctx, t) => {
      ctx.globalAlpha = 0.9;
      ctx.drawImage(moon, w * 0.56, h * 0.06, 310, 310);
      for (const b of bats) {
        const u = (b.t0 + t / b.T) % 1;
        const x = b.dir > 0 ? lerp(-90, w + 90, u) : lerp(w + 90, -90, u);
        const y = h * b.y0 - u * h * 0.72 + Math.sin(u * 7 + b.ph) * b.amp;
        const flap = Math.sin(t * b.f + b.ph);
        const glide = smooth(0.2, 0.7, Math.sin(t * 0.9 + b.ph));
        const k = flap * (1 - glide * 0.85) + glide * 0.25;
        ctx.save();
        ctx.translate(x, y - flap * 4 * b.s);
        ctx.rotate(-0.22 * b.dir + Math.sin(u * 7 + b.ph) * 0.18);
        ctx.scale(b.s, b.s);
        const p = poses[Math.round((k + 1) * 4)];
        ctx.globalAlpha = lerp(0.3, 0.96, b.z);
        ctx.fillStyle = b.z > 0.45 ? NOIR : "#3a3231";
        ctx.fill(p);
        ctx.strokeStyle = OS;
        ctx.lineWidth = lerp(1.6, 1.15, b.z);
        ctx.globalAlpha *= lerp(0.55, 0.9, b.z);
        ctx.stroke(p);
        ctx.restore();
      }
    };
  },
};

// ---------- Plaques ----------
const spear = (x: number, y: number, base: number, k = 1) =>
  ln(`M${x} ${base}V${y}`, OS, 3.4 * k) + at(x, y, 0, el("M0 -28C5 -18 8 -13 5 -7C3 -3 2 0 1.6 3H-1.6C-2 0 -3 -3 -5 -7C-8 -13 -5 -18 0 -28Z", OS) + el("M0 -25V-4C-3 -6 -5 -10 -4 -13C-3 -17 -1.4 -20 0 -25Z", PIERRE) + `<path d="M-6 5H6" stroke="${OS}" stroke-width="3" stroke-linecap="round"/>`, k);
const scroll = (x: number, y: number, s: number, flip: number) => {
  let d = "";
  for (let i = 0; i <= 46; i++) {
    const a = (i / 46) * 3.3 * Math.PI;
    const r = 3 + 21 * (i / 46) ** 1.15;
    d += `${i ? "L" : "M"}${n(flip * r * Math.cos(a))} ${n(r * Math.sin(a))}`;
  }
  return at(x, y, 0, ln(d, OS, 3) + `<circle r="3.6" fill="${OS}"/>`, s);
};

function rose(x: number, y: number, s: number): string {
  let o = "";
  const layers: [number, number, number][] = [[6, 25, 0], [5, 19, 24], [5, 13.5, 50], [4, 8.5, 10]];
  layers.forEach(([k, r, a0], li) => {
    for (let i = 0; i < k; i++) {
      const a = a0 + (i / k) * 360;
      const [px, py] = polar(0, 0, r * 0.52, a);
      o += at(px, py, a, el(`M${n(-r * 0.62)} ${n(r * 0.3)}C${n(-r * 0.86)} ${n(-r * 0.3)} ${n(-r * 0.36)} ${n(-r * 0.72)} 0 ${n(-r * 0.56)}C${n(r * 0.4)} ${n(-r * 0.78)} ${n(r * 0.86)} ${n(-r * 0.26)} ${n(r * 0.6)} ${n(r * 0.3)}Q0 ${n(r * 0.62)} ${n(-r * 0.62)} ${n(r * 0.3)}Z`, ["#5c0a12", "#8a111b", "#a81722", "#cf2632"][li], `stroke="${NOIR}" stroke-width="1.5"`) + ln(`M${n(-r * 0.4)} ${n(-r * 0.34)}Q0 ${n(-r * 0.62)} ${n(r * 0.44)} ${n(-r * 0.36)}`, "#ff8b80", 0.9, 'stroke-opacity=".7"'));
    }
  });
  o += ln("M-3 1C-3 -4 4 -4 4 0C4 4 -1 4 -1 1", NOIR, 1.5);
  return at(x, y, 0, o, s);
}
export default {
  layers: {
    vesperal: () => {
      const defs = `<defs>${rgrad("mb", [[0.7, "#3b0d13"], [0.86, "#1b1012"], [1, "#0d0a0b"]], [0.5, 0.5, 0.5])}</defs>`.replace('id="mb"', 'id="mb" gradientUnits="userSpaceOnUse"').replace('cx="0.5" cy="0.5" r="0.5"', 'cx="160" cy="160" r="166"');
      const w = wing();
      return [
        frame(defs + w, sway(1.7, 3.2, "50% 10%")),
        frame(defs + `<g transform="translate(320 0) scale(-1 1)">${w}</g>`, { ...sway(1.7, 3.2, "50% 10%"), frames: [{ transform: "rotate(1.7deg)" }, { transform: "rotate(-1.7deg)" }] }),
        frame(batHead(), bob(0, 0.5, 3.2, 0.3)),
      ];
    },
    rosace: () => {
      const { stone, glass, light } = rosace();
      return [frame(glass), frame(light, glow(0, 0.75, 5)), frame(stone)];
    },
    lames: () => {
      const defs = `<defs><linearGradient id="m1" gradientUnits="userSpaceOnUse" x1="30" y1="20" x2="290" y2="300"><stop offset="0" stop-color="#ffffff"/><stop offset=".22" stop-color="#c7ccd3"/><stop offset=".4" stop-color="#f4f6f8"/><stop offset=".62" stop-color="#8a9099"/><stop offset=".8" stop-color="#e2e6ea"/><stop offset="1" stop-color="#9aa0a9"/></linearGradient><linearGradient id="m2" gradientUnits="userSpaceOnUse" x1="290" y1="20" x2="30" y2="300"><stop offset="0" stop-color="#565b64"/><stop offset=".35" stop-color="#8f959e"/><stop offset=".6" stop-color="#3a3e45"/><stop offset="1" stop-color="#777d86"/></linearGradient></defs>`;
      return [
        frame(defs + `<clipPath id="hc"><path d="${ring(121, 226)}"/></clipPath><g clip-path="url(#hc)">${Array.from({ length: 7 }, (_, i) => blade((i / 7) * 360)).join("")}</g>`, spin(18)),
        frame(`<circle cx="160" cy="160" r="121" fill="none" stroke="${NOIR}" stroke-width="5"/><circle cx="160" cy="160" r="121" fill="none" stroke="#d9dde2" stroke-width="1.6"/><circle cx="160" cy="160" r="122.6" fill="none" stroke="${SANG}" stroke-width="1.2"/>`),
      ];
    },
    grille: () => {
      let o = "";
      for (let i = 0; i < 12; i++) {
        const x = 44 + i * 52;
        const tall = i % 2 === 1;
        o += spear(x, tall ? 44 : 62, 170, tall ? 1.1 : 0.9);
        if (i < 11) {
          o += scroll(x + 26, 112, 0.62, i % 2 ? 1 : -1);
          o += ln(`M${x} 84Q${x + 26} 58 ${x + 52} 84`, OS, 2.6);
        }
      }
      o += `<path d="M20 84H640M20 142H640" stroke="${OS}" stroke-width="4"/><path d="M20 85.6H640M20 143.6H640" stroke="${PIERRE}" stroke-width="1.2"/>`;
      return [
        plate(`<circle cx="508" cy="54" r="45" fill="${SANG}"/><g fill="${SANG2}" fill-opacity=".65"><circle cx="490" cy="42" r="9"/><circle cx="524" cy="66" r="13"/><circle cx="522" cy="32" r="5"/><circle cx="484" cy="72" r="5"/></g>`),
        plate(at(566, 34, -14, el(BAT, NOIR, `stroke="${OS}" stroke-width="1.6"`), 0.6) + at(438, 26, 10, el(BAT, NOIR, `stroke="${OS}" stroke-width="1.8"`), 0.42), bob(1.4, 3, 3.6)),
        plate(o),
      ];
    },
    epines: () => [
      plate(
        bramble(bez([110, 150], [260, 10], [400, 190], [660, 40]), 7.5, 3, "#7f7469", 20) +
          bramble(bez([170, -6], [300, 160], [470, -30], [650, 150]), 6, 8, OS, 22) +
          bramble(bez([330, 170], [380, 90], [500, 96], [560, -12]), 4.6, 12, "#7f7469", 13),
      ),
      plate(rose(476, 78, 1.72), sway(1.2, 5, "74% 49%")),
      plate(rose(588, 112, 0.98) + rose(372, 44, 0.8)),
    ],
    nef: () => {
      const R = rng(12);
      const vx = 512;
      const vy = 262;
      let o = `<rect width="1024" height="512" fill="#190a0d"/>`;
      // Mur du fond et rosace.
      o += `<rect x="330" y="0" width="364" height="512" fill="#3a1016"/>`;
      const rr = 62;
      const cy = 176;
      let gl = "";
      for (let i = 0; i < 12; i++) {
        const a = i * 30;
        const p = (r: number, d: number) => polar(vx, cy, r, a + d).map(n).join(" ");
        gl += el(`M${p(17, 2)}L${p(44, 1)}Q${p(56, 6)} ${p(58, 15)}Q${p(56, 24)} ${p(44, 29)}L${p(17, 28)}Z`, i % 2 ? "#ffb59a" : "#f4412f");
        const [x, y] = polar(vx, cy, 46, a + 15);
        gl += `<circle cx="${n(x)}" cy="${n(y)}" r="5" fill="#ffe9c9"/>`;
      }
      o += `<circle cx="${vx}" cy="${cy}" r="${rr + 5}" fill="#12080a"/>${gl}<circle cx="${vx}" cy="${cy}" r="14" fill="#ffe9c9"/><circle cx="${vx}" cy="${cy}" r="7" fill="#c01a27"/><circle cx="${vx}" cy="${cy}" r="${rr}" fill="none" stroke="${NOIR}" stroke-width="4"/>`;
      for (const dx of [-34, 0, 34]) o += el(arch(vx + dx, 11, 292, 344) + "Z", dx ? "#d8372c" : "#ffc7a6");
      // Travées, de la plus lointaine à la plus proche.
      const bays = 7;
      for (let b = 0; b < bays; b++) {
        const z = b / (bays - 1);
        const s = 0.42 * Math.pow(6.9, z);
        const w = 190 * s;
        const spring = vy - 26 * s;
        const base = vy + 178 * s;
        const tone = [lerp(0x3b, 0x07, z ** 0.7), lerp(0x14, 0x05, z ** 0.7), lerp(0x1a, 0x06, z ** 0.7)].map((v) => Math.round(v)).join(",");
        const open = arch(vx, w, spring, base, 1.55);
        o += `<path d="M-40 -40H1064V560H-40Z${open}Z" fill="rgb(${tone})" fill-rule="evenodd"/>`;
        // Arcs doubleaux et colonnettes, au trait.
        const line = lerp(0.35, 0.95, z);
        for (let k = 0; k < 4; k++) o += ln(arch(vx, w + k * 7.5 * s, spring, base, 1.55), k === 0 ? OS : PIERRE, Math.max(0.7, (k === 0 ? 2.1 : 1) * s), `stroke-opacity="${n(line * (k ? 0.5 : 0.85) * 10) as unknown as number}"`.replace(/"([\d.]+)"/, (_, v) => `"${Number(v) / 10}"`));
        for (const side of [-1, 1]) {
          const x = vx + side * w;
          o += ln(`M${n(x - side * 5 * s)} ${n(spring)}H${n(x + side * 27 * s)}M${n(x - side * 4 * s)} ${n(spring + 5 * s)}H${n(x + side * 26 * s)}`, OS, Math.max(0.7, 1.9 * s), `stroke-opacity="${line * 0.8}"`);
          o += ln(`M${n(x - side * 6 * s)} ${n(base - 9 * s)}H${n(x + side * 28 * s)}`, OS, Math.max(0.7, 2.4 * s), `stroke-opacity="${line * 0.6}"`);
        }
      }
      // Sol : dalles en perspective, reflet rouge.
      o += `<clipPath id="fl"><path d="M${vx - 80} ${vy + 75}H${vx + 80}L1024 512H0Z"/></clipPath><g clip-path="url(#fl)"><path d="M${vx - 80} ${vy + 75}H${vx + 80}L1100 560H-76Z" fill="#0b0607"/>`;
      let tiles = "";
      for (let i = -9; i <= 9; i++) tiles += `M${vx + i * 11} ${vy + 75}L${vx + i * 150} 540`;
      for (let i = 0; i < 11; i++) tiles += `M0 ${n(vy + 75 + 175 * (i / 10) ** 2.1)}H1024`;
      o += ln(tiles, PIERRE, 1, 'stroke-opacity=".2"') + `<path d="M${vx - 26} ${vy + 75}H${vx + 26}L${vx + 190} 540H${vx - 190}Z" fill="${SANG}" fill-opacity=".42"/></g>`;
      // Cierges.
      for (const side of [-1, 1])
        for (const [d, k] of [[150, 0.62], [246, 1], [402, 1.7]]) {
          const x = vx + side * d;
          const y = vy + 80 + k * 98;
          o += `<rect x="${n(x - 3 * k)}" y="${n(y - 40 * k)}" width="${n(6 * k)}" height="${n(40 * k)}" fill="${OS}" fill-opacity=".8"/>` + ln(`M${n(x)} ${n(y)}V${n(y + 60 * k)}M${n(x - 11 * k)} ${n(y)}H${n(x + 11 * k)}`, PIERRE, 2.4 * k) + el(`M${n(x)} ${n(y - 60 * k)}Q${n(x + 5.5 * k)} ${n(y - 47 * k)} ${n(x)} ${n(y - 41 * k)}Q${n(x - 5.5 * k)} ${n(y - 47 * k)} ${n(x)} ${n(y - 60 * k)}Z`, "#ffd9a0");
        }
      void R;
      const ray = `<defs>${grad("ry", [[0, "#ff7a5c", 0.42], [1, "#ff7a5c", 0]])}</defs>` + [[-150, 60], [-44, 74], [70, 84]].map(([x, w]) => `<path d="M${vx - 24 + x * 0.12} ${cy}L${vx + 24 + x * 0.12} ${cy}L${vx + x * 2.6 + w} 512H${vx + x * 2.6 - w}Z" fill="url(#ry)"/>`).join("");
      return [banner(o), banner(ray, glow(0.35, 0.95, 7))];
    },
  },
  effects: { nuee },
} satisfies ArtModule;

const BAT = "M0 -5L-2.4 -9L-4 -4Q-13 -10 -20 -18Q-32 -15 -40 -2Q-31 -4 -27 5Q-21 -1 -15 6Q-9 3 -4 7L0 13L4 7Q9 3 15 6Q21 -1 27 5Q31 -4 40 -2Q32 -15 20 -18Q13 -10 4 -4L2.4 -9Z";
