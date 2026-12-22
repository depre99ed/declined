// Gros temps : ardoise, acier mouillé, blanc électrique tirant sur le jaune. Lu comme une carte météo.
import type { ArtModule, EffectArt, Layer } from "../types";
import { at, banner, blot, bob, curve, el, frame, glow, grad, lerp, ln, n, noise1, plate, polar, ribbon, rng, smooth, TAU, type Pt } from "./kit";
import { ACIER, ARC, BLANC, BRUME, FROID, NUIT, barb, bolt, boltArt, cloud, contours, front, letter, pressure, rainLines, ringBolt, spline, zap } from "./meteo";

// ---------- Effets ----------
const averse: EffectArt = {
  poster: 3.32,
  create(w, h) {
    const R = rng(71);
    const slant = 0.2;
    const drops = Array.from({ length: 150 }, () => {
      const z = R() ** 1.6;
      return { z, x: R.r(0, w + h * slant), p: R(), v: lerp(1.15, 2.1, z), l: lerp(22, 66, z) };
    });
    const splash = Array.from({ length: 26 }, () => ({ x: R.r(0, w), y: h - R.r(4, 74), p: R(), v: R.r(1.5, 2.4), s: R.r(0.7, 1.4) }));
    // Gouttes accrochées à la vitre ; certaines finissent par glisser.
    const beads = Array.from({ length: 30 }, () => ({ x: R.r(12, w - 12), y: R.r(0, 0.75), r: R.r(2.2, 6.4), T: R.r(9, 26), p: R(), slip: R() < 0.34 }));
    const bolts = [bolt([w * 0.72, -10], [w * 0.56, h * 0.36], 0.55, 6, R, 0.36), bolt([w * 0.2, -10], [w * 0.36, h * 0.3], 0.55, 6, R, 0.36)].map((b) => ({
      halo: new Path2D(zap(b.trunk, 9, 3)),
      core: new Path2D(zap(b.trunk, 5, 1.4) + b.twigs.map((t) => zap(t, 2.6, 0.4)).join("")),
    }));
    const passes = [
      { lo: 0, hi: 0.33, wd: 1.3, al: 0.3, col: ACIER },
      { lo: 0.33, hi: 0.66, wd: 2, al: 0.42, col: BRUME },
      { lo: 0.66, hi: 1.01, wd: 3, al: 0.55, col: BLANC },
    ];
    return (ctx, t) => {
      // Éclair rare et bref (toutes les 8 s), jamais de clignotement rapide.
      const c = t % 8.4;
      const b = bolts[Math.floor(t / 8.4) % 2];
      const f = c > 3.2 && c < 4.1 ? Math.exp(-(c - 3.2) * 4.6) : 0;
      if (f > 0.03) {
        ctx.globalAlpha = f * 0.1;
        ctx.fillStyle = BRUME;
        ctx.fillRect(0, 0, w, h);
        ctx.globalAlpha = f * 0.35;
        ctx.strokeStyle = "#7fb4d8";
        ctx.lineWidth = 12;
        ctx.lineJoin = "round";
        ctx.stroke(b.halo);
        ctx.globalAlpha = Math.min(1, f * 1.4);
        ctx.fillStyle = ARC;
        ctx.fill(b.core);
      }
      ctx.lineCap = "round";
      for (const p of passes) {
        ctx.beginPath();
        for (const d of drops) {
          if (d.z < p.lo || d.z >= p.hi) continue;
          const y = -80 + ((d.p + t * d.v) % 1) * (h + 160);
          const x = d.x - y * slant;
          ctx.moveTo(x, y);
          ctx.lineTo(x - d.l * slant, y + d.l);
        }
        ctx.strokeStyle = p.col;
        ctx.lineWidth = p.wd;
        ctx.globalAlpha = p.al;
        ctx.stroke();
      }
      ctx.strokeStyle = BLANC;
      ctx.lineWidth = 1.6;
      for (const s of splash) {
        const u = (s.p + t * s.v) % 1;
        ctx.globalAlpha = (1 - u) * 0.7;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y, 4 + u * 26 * s.s, 1.4 + u * 7 * s.s, 0, 0, TAU);
        if (u < 0.5)
          for (const k of [-1, 0, 1]) {
            const px = s.x + k * u * 26;
            const py = s.y - Math.sin((u / 0.5) * Math.PI) * (17 - Math.abs(k) * 5) * s.s;
            ctx.moveTo(px + 1.4, py);
            ctx.arc(px, py, 1.4, 0, TAU);
          }
        ctx.stroke();
      }
      for (const d of beads) {
        const u = (d.p + t / d.T) % 1;
        const run = d.slip ? smooth(0.5, 1, u) : 0;
        const y = lerp(d.y, 1.05, run) * h;
        const show = Math.min(1, u * 8);
        if (run > 0.01) {
          ctx.globalAlpha = 0.22;
          ctx.strokeStyle = BRUME;
          ctx.lineWidth = d.r * 0.9;
          ctx.beginPath();
          ctx.moveTo(d.x, Math.max(d.y * h, y - 130));
          ctx.lineTo(d.x, y);
          ctx.stroke();
        }
        ctx.globalAlpha = 0.5 * show;
        ctx.fillStyle = "#3d5566";
        ctx.beginPath();
        ctx.ellipse(d.x, y, d.r, d.r * 1.22, 0, 0, TAU);
        ctx.fill();
        ctx.globalAlpha = 0.9 * show;
        ctx.fillStyle = BLANC;
        ctx.beginPath();
        ctx.ellipse(d.x - d.r * 0.34, y - d.r * 0.44, d.r * 0.26, d.r * 0.36, 0.5, 0, TAU);
        ctx.fill();
        ctx.strokeStyle = BRUME;
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.arc(d.x, y + d.r * 0.1, d.r * 0.92, 0.3, 2.6);
        ctx.stroke();
      }
    };
  },
};

const poudrerie: EffectArt = {
  poster: 4.1,
  create(w, h) {
    const R = rng(25);
    let d = "";
    for (let i = 0; i < 6; i++) {
      const P = (r: number, a: number) => polar(0, 0, r, i * 60 + a).map(n).join(" ");
      d += `M0 0L${P(14, 0)}M${P(6, 0)}L${P(9.4, 24)}M${P(6, 0)}L${P(9.4, -24)}M${P(10, 0)}L${P(12.6, 14)}M${P(10, 0)}L${P(12.6, -14)}`;
    }
    const star = new Path2D(d);
    const small = Array.from({ length: 170 }, () => {
      const z = R() ** 1.8;
      return { z, x: R.r(0, w + 200), y: R.r(0, h + 100), r: lerp(1.3, 5.4, z), v: lerp(0.45, 1.5, z), p: R.r(0, TAU) };
    });
    const big = Array.from({ length: 11 }, () => ({ x: R.r(0, w + 200), y: R.r(0, h + 100), s: R.r(0.8, 1.7), v: R.r(0.7, 1.2), p: R.r(0, TAU), w: R.r(-0.7, 0.7) }));
    const wisps = Array.from({ length: 9 }, () => ({ y: R.r(0.05, 0.98) * h, l: R.r(240, 520), p: R(), T: R.r(3.2, 6), a: R.r(9, 28), k: R.r(0, TAU) }));
    // Rafales : distance parcourue par le vent, qui accélère et ralentit sans jamais revenir.
    const drift = (t: number) => t * 92 + 58 * Math.sin(t * 0.55) + 22 * Math.sin(t * 1.27 + 1);
    const wrap = (v: number, m: number) => ((v % m) + m) % m;
    return (ctx, t) => {
      const D = drift(t);
      ctx.strokeStyle = BRUME;
      ctx.lineCap = "round";
      for (const s of wisps) {
        // Voiles de neige soulevée.
        const u = (s.p + t / s.T) % 1;
        const x = lerp(w + 60, -s.l - 60, u);
        ctx.beginPath();
        for (let i = 0; i <= 12; i++) ctx.lineTo(x + (i / 12) * s.l, s.y + Math.sin(i * 0.52 + s.k + t) * s.a * Math.sin((i / 12) * Math.PI));
        ctx.globalAlpha = 0.17 * Math.sin(u * Math.PI);
        ctx.lineWidth = 7;
        ctx.stroke();
        ctx.lineWidth = 1.6;
        ctx.globalAlpha = 0.5 * Math.sin(u * Math.PI);
        ctx.stroke();
      }
      ctx.fillStyle = BLANC;
      for (const f of small) {
        const x = wrap(f.x - D * f.v, w + 200) - 100;
        const y = wrap(f.y + t * 78 * f.v + Math.sin(t * 1.7 + f.p) * 9, h + 100) - 50;
        ctx.globalAlpha = lerp(0.35, 0.9, f.z);
        ctx.beginPath();
        ctx.ellipse(x, y, f.r * 1.25, f.r * 0.92, 0.5, 0, TAU);
        ctx.fill();
      }
      ctx.strokeStyle = BLANC;
      for (const f of big) {
        ctx.save();
        ctx.translate(wrap(f.x - D * f.v, w + 200) - 100, wrap(f.y + t * 64 * f.v, h + 100) - 50);
        ctx.rotate(t * f.w + f.p);
        ctx.scale(f.s, f.s);
        ctx.globalAlpha = 0.92;
        ctx.lineWidth = 1.7;
        ctx.stroke(star);
        ctx.restore();
      }
      // Congère en bas.
      for (const [fill, al, y0, a, k, p] of [["#c9d9e2", 0.9, 26, 13, 0.011, 0.6], [BLANC, 0.95, 12, 9, 0.014, 2.4]] as [string, number, number, number, number, number][]) {
        ctx.globalAlpha = al;
        ctx.fillStyle = fill;
        ctx.beginPath();
        ctx.moveTo(0, h);
        for (let x = 0; x <= w + 19; x += 20) ctx.lineTo(x, h - y0 - a * Math.sin(x * k + p));
        ctx.lineTo(w, h);
        ctx.fill();
      }
    };
  },
};

/** Trois tracés d'éclair qui se relaient, un par tiers de boucle. */
const relay = (i: number) => {
  const on = i / 3;
  const off = (i + 1) / 3;
  const s = "steps(1, end)";
  const f: Keyframe[] = [];
  if (i > 0) f.push({ opacity: 0, offset: 0, easing: s });
  f.push({ opacity: 1, offset: on, easing: s });
  if (i < 2) f.push({ opacity: 0, offset: off, easing: s });
  f.push({ opacity: i < 2 ? 0 : 1, offset: 1 });
  return { frames: f, ms: 1500 };
};
/** Éclair : apparition nette, extinction douce. `at` : instant dans la boucle (0 à 1). */
const strike = (when: number, s: number) => ({
  frames: [{ opacity: 0, offset: 0, easing: "steps(1, end)" }, { opacity: 1, offset: Math.max(0.001, when) }, { opacity: 0, offset: when + 0.2 }, { opacity: 0, offset: 1 }],
  ms: s * 1000,
});

export default {
  layers: {
    foudre: (): Layer[] => [
      frame(`<circle cx="160" cy="160" r="122.5" fill="none" stroke="${NUIT}" stroke-width="5"/><circle cx="160" cy="160" r="122.5" fill="none" stroke="${ACIER}" stroke-width="2"/>`),
      frame(ringBolt(5), relay(0)),
      frame(ringBolt(13), relay(1), true),
      frame(ringBolt(29), relay(2), true),
    ],
    cumulus: (): Layer[] => {
      const out = (x: number, y: number) => {
        const r = Math.hypot(x - 160, y - 160);
        return r > 124 && r < 158;
      };
      const wet = (seed: number) => ln(rainLines(0, 320, 74, 300, 330, rng(seed), 0.16, out), BRUME, 2.6) + ln(rainLines(0, 320, 74, 300, 90, rng(seed + 1), 0.16, out), BLANC, 1.8);
      let pool = "";
      for (const [x, y, r] of [[160, 300, 44], [122, 294, 18], [202, 295, 20]]) pool += `<ellipse cx="${x}" cy="${y}" rx="${r}" ry="${n(r * 0.24)}" fill="none" stroke="${BRUME}" stroke-width="2"/><ellipse cx="${x}" cy="${y}" rx="${n(r * 0.55)}" ry="${n(r * 0.13)}" fill="none" stroke="${BLANC}" stroke-width="1.6"/>`;
      const fall = (phase: number) => ({ frames: [{ transform: "translate(0.5%, -3%)", opacity: 0 }, { transform: "translate(0.25%, -1.4%)", opacity: 1, offset: 0.25 }, { transform: "translate(-0.25%, 1.8%)", opacity: 1, offset: 0.75 }, { transform: "translate(-0.5%, 3.4%)", opacity: 0 }], ms: 620, phase });
      return [
        frame(wet(3), fall(0), true),
        frame(wet(8), fall(0.5)),
        frame(pool, glow(0.7, 1, 1.2)),
        frame(el("M226 66L204 104H219L208 138L244 92H228L240 66Z", ARC, `stroke="${NUIT}" stroke-width="3" stroke-linejoin="round"`), { frames: [{ opacity: 1 }, { opacity: 1, offset: 0.12 }, { opacity: 0, offset: 0.4 }, { opacity: 0, offset: 0.94, easing: "steps(1, end)" }, { opacity: 1 }], ms: 3600 }),
        frame(cloud(160, 70, 212, 64, 4, ["#4d687b", "#8aa6b7", "#dfeaef", NUIT]), bob(1, 0.3, 6)),
      ];
    },
    isobares: (): Layer[] => {
      const f = pressure([[500, 60, 105, 1], [300, 150, 90, -0.8], [650, 160, 80, -0.7]]);
      const c = contours(660, 170, 10, f, Array.from({ length: 17 }, (_, i) => -0.55 + i * 0.12));
      return [
        plate(`<clipPath id="cp"><rect x="120" width="520" height="160"/></clipPath><g clip-path="url(#cp)">` + c.map((d, i) => ln(d, i % 4 === 1 ? BLANC : BRUME, i % 4 === 1 ? 2.2 : 1.2, `stroke-opacity="${i % 4 === 1 ? 0.95 : 0.6}"`)).join("") + "</g>" + letter("A", 498, 58, 1.15) + barb(420, 122, 40, 3) + barb(586, 104, 62, 2)),
        plate(front(spline([[340, -14], [388, 52], [374, 118], [330, 176]]), false, 11) + front(spline([[610, 178], [588, 126], [604, 70], [650, 30]]), true, 11), bob(1.2, 0, 8)),
      ];
    },
    front: (): Layer[] => {
      const R = rng(19);
      const e = noise1(3);
      // Arcus : le rouleau du front, bandes de plus en plus claires vers le bas, la plus basse derrière.
      const tones = ["#1f303d", "#2b3f4e", "#3a5162", "#4c6677", "#607c8c", "#76929f", "#8ba6b6"];
      let roll = "";
      for (let i = 6; i >= 0; i--) {
        const y = -14 + i * 13;
        const pts: Pt[] = [];
        for (let x = 40; x <= 660; x += 18) pts.push([x, y + 24 * Math.sin((x - 200) / 150 - i * 0.16) + e(x * 0.03 + i * 7) * 13 - (x < 330 ? (330 - x) * 0.42 : 0)]);
        roll += el(curve(pts) + "L660 -90L40 -90Z", tones[i]);
      }
      const curtain = ln(rainLines(300, 640, 74, 140, 170, R, 0.3), ACIER, 1.7, 'stroke-opacity=".9"');
      let plain = "M40 146";
      for (let x = 40; x <= 660; x += 20) plain += `L${x} ${n(146 - e(x * 0.05 + 40) * 7)}`;
      return [
        plate(curtain),
        plate(boltArt(bolt([470, 60], [440, 146], 0.6, 5, R, 0.3), 4.4), { frames: [{ opacity: 1 }, { opacity: 1, offset: 0.06 }, { opacity: 0, offset: 0.3 }, { opacity: 0, offset: 0.96, easing: "steps(1, end)" }, { opacity: 1 }], ms: 4600 }),
        plate(boltArt(bolt([566, 64], [592, 146], 0.6, 5, R, 0.3), 3.6), strike(0.55, 4.6), true),
        plate(roll, bob(1, 0.6, 9)),
        plate(el(plain + "V170H40Z", NUIT) + ln(plain, ACIER, 1.4) + ln("M356 145V128M356 132l-6 -3M356 132l6 -3M520 145V124M508 128h24M511 128v17M529 128v17", BRUME, 1.8)),
      ];
    },
    cellule: (): Layer[] => {
      const R = rng(44);
      let o = `<defs>${grad("sk", [[0, "#141f29"], [0.45, "#3f5a69"], [0.72, "#b6b48c"], [0.84, "#e6cf8b"], [1, "#6f6a4c"]])}${grad("rn", [[0, "#2b3f4e", 0.95], [1, "#5b7a90", 0.35]])}</defs><rect width="1024" height="512" fill="url(#sk)"/>`;
      for (let i = 0; i < 6; i++) o += el(ribbon((t) => [t * 1060 - 20, 306 + i * 13 + 6 * Math.sin(t * 9 + i)], (t) => 7 * Math.sin(t * Math.PI) + R.r(1, 3), 20), "#7d8468", 'fill-opacity=".45"');
      // Rideau de pluie sous le cœur.
      o += el("M600 150L884 150L800 420H452Z", "url(#rn)") + el("M640 150L820 150L742 420H540Z", "url(#rn)", 'fill-opacity=".55"') + ln(rainLines(540, 850, 220, 400, 300, R, 0.36), "#8fa9b8", 1.4, 'stroke-opacity=".5"');
      // Mésocyclone : disques empilés au bord strié.
      const e = noise1(21);
      const disks: [number, number, number, number][] = [[520, 34, 640, 86], [524, 78, 560, 74], [530, 118, 470, 62], [536, 154, 384, 50], [540, 186, 300, 40], [542, 214, 222, 31], [540, 238, 150, 23], [536, 258, 88, 16]];
      const tones = ["#1b2832", "#223340", "#2b3f4e", "#35505f", "#436171", "#527486", "#64879a", "#7f9fae"];
      const disk = (i: number): string => {
        const [cx, cy, rx, ry] = disks[i];
        const pts = Array.from({ length: 64 }, (_, k): Pt => {
          const a = (k / 64) * TAU;
          return [cx + Math.cos(a) * rx * (1 + (e(k * 0.8 + i * 13) - 0.5) * 0.09), cy + Math.sin(a) * ry * (1 + (e(k * 0.9 + i * 31) - 0.5) * 0.3)];
        });
        const on = (a: number, f: number): Pt => [cx + Math.cos(a) * rx * f, cy + Math.sin(a) * ry * f];
        let dark = "";
        let light = "";
        for (let k = 0; k < 26; k++) {
          const a0 = R.r(0.05, Math.PI - 0.3);
          const f = R.r(0.55, 0.985);
          const seg = curve(Array.from({ length: 7 }, (_, q) => on(a0 + q * 0.07, f)));
          if (k % 3) dark += seg;
          else light += seg;
        }
        const rim = curve(Array.from({ length: 30 }, (_, q) => on(0.1 + (q / 29) * 2.94, 0.99)));
        return el(curve(pts, true), tones[i]) + ln(dark, "#0f1922", 2.4, 'stroke-opacity=".34"') + ln(light, "#d7e2dc", 1.6, 'stroke-opacity=".34"') + ln(rim, i > 3 ? "#e6dcae" : "#8fa9b8", 2, 'stroke-opacity=".5"');
      };
      const low = [7, 6, 5, 4].map(disk).join("");
      const high = [3, 2, 1, 0].map(disk).join("");
      let field = "M-10 520V414";
      for (let x = -10; x <= 1040; x += 30) field += `L${x} ${n(414 - e(x * 0.02 + 90) * 12)}`;
      let rows = "";
      for (let i = -14; i <= 14; i++) rows += `M${512 + i * 26} 414L${512 + i * 118} 520`;
      const farm = at(196, 410, 0, el("M-30 0V-22L-12 -36L6 -22V0ZM10 0V-30H26V0Z", "#0b1210") + el("M10 -30Q18 -40 26 -30Z", "#0b1210") + `<rect x="-17" y="-15" width="9" height="8" fill="#ffd98a"/>` + ln("M52 0V-46M52 -46L40 -54M52 -46L64 -54M52 -46V-60M52 -46L42 -38M52 -46L62 -38M46 0L52 -40L58 0", "#0b1210", 2), 1.25);
      return [
        banner(o),
        banner(boltArt(bolt([430, 226], [372, 408], 0.5, 6, R, 0.34), 6, "#bfe0f5"), { frames: [{ opacity: 1 }, { opacity: 1, offset: 0.04 }, { opacity: 0, offset: 0.2 }, { opacity: 0, offset: 0.97, easing: "steps(1, end)" }, { opacity: 1 }], ms: 7600 }),
        banner(boltArt(bolt([704, 200], [770, 410], 0.5, 6, R, 0.34), 5, "#bfe0f5"), strike(0.5, 7.6), true),
        banner(low, bob(0.7, 0.2, 12)),
        banner(high, bob(-0.7, 0.2, 15)),
        banner(el(field + "V520Z", "#1c2a22") + ln(rows, "#3f5237", 2.6, 'stroke-opacity=".8"') + ln("M0 412H1024", "#8f9464", 1.4, 'stroke-opacity=".6"') + farm),
      ];
    },
    "carte-meteo": (): Layer[] => {
      const f = pressure([[270, 180, 210, 1.05], [660, 330, 190, -1.15], [930, 110, 200, 0.7], [70, 470, 180, -0.8], [520, 40, 150, -0.35]]);
      const c = contours(1040, 530, 14, f, Array.from({ length: 26 }, (_, i) => -1.2 + i * 0.13));
      // Trait de côte imaginaire, bruité sur un tour complet.
      const e = noise1(12);
      const land = Array.from({ length: 70 }, (_, i): Pt => {
        const a = (i / 70) * TAU;
        const u = lerp(e(i * 0.32), e((i - 70) * 0.32), i / 70);
        const v = lerp(e(i * 0.9 + 50), e((i - 70) * 0.9 + 50), i / 70);
        return [560 + Math.cos(a) * (260 + u * 170 + v * 34), 250 + Math.sin(a) * (120 + u * 120 + v * 26)];
      });
      let grid = "";
      for (let i = 0; i < 12; i++) grid += `M${n(-60 + i * 110)} 530Q${n(40 + i * 92)} 250 ${n(140 + i * 74)} -20`;
      for (let i = 0; i < 6; i++) grid += `M-10 ${n(40 + i * 96)}Q512 ${n(100 + i * 96)} 1034 ${n(30 + i * 96)}`;
      let o = `<rect width="1024" height="512" fill="#101b25"/>` + el(curve(land, true), "#1c2d39", `stroke="${ACIER}" stroke-width="2"`) + ln(grid, ACIER, 1, 'stroke-opacity=".32" stroke-dasharray="2 5"');
      const Q = rng(3);
      const radar = Array.from({ length: 5 }, (_, i) => blot(700 + i * 34, 210 + i * 22, 44 - i * 4, Q, 0.4, 11)).join("");
      o += `<clipPath id="rd"><path d="${radar}"/></clipPath><g clip-path="url(#rd)">${ln(Array.from({ length: 60 }, (_, i) => `M${620 + i * 8} 120l-90 300`).join(""), FROID, 2.6, 'stroke-opacity=".75"')}</g>`;
      o += c.map((d, i) => ln(d, i % 5 === 2 ? BLANC : BRUME, i % 5 === 2 ? 2.4 : 1.2, `stroke-opacity="${i % 5 === 2 ? 0.9 : 0.5}"`)).join("");
      o += letter("A", 270, 180, 2) + letter("D", 660, 330, 2) + letter("A", 930, 112, 1.6) + letter("D", 72, 440, 1.6);
      for (let i = 0; i < 17; i++) {
        const [x, y] = [Q.r(40, 990), Q.r(50, 470)];
        if (Math.hypot(x - 270, y - 180) < 60 || Math.hypot(x - 660, y - 330) < 70) continue;
        o += barb(x, y, (Math.atan2(f(x, y + 4) - f(x, y - 4), f(x + 4, y) - f(x - 4, y)) * 180) / Math.PI, Q.i(1, 4));
      }
      return [
        banner(o),
        banner(front(spline([[660, 326], [560, 360], [470, 420], [400, 530]]), false, 17), bob(0.6, 0.4, 13)),
        banner(front(spline([[660, 326], [764, 326], [862, 372], [940, 460]]), true, 17), bob(0.5, 0.5, 15, 0.3)),
      ];
    },
  },
  effects: { averse, poudrerie },
} satisfies ArtModule;
