// Grands fonds : encre bleu-vert, chair corail, points de lumière froide.
import type { ArtModule, EffectArt, Layer } from "../types";
import { at, banner, bez, bob, curve, el, frame, glow, grad, lerp, ln, n, off, plate, polar, rgrad, ribbon, rng, smooth, sway, TAU, type Line, type Pt } from "./kit";

const ENCRE = "#04161e";
const PALE = "#c8fbee";
const EAU = "#35bfae";
const EAU2 = "#0f5d66";
const CORAIL = "#ff7660";
const CORAIL2 = "#9c2f38";

const dots = (pts: Pt[], r: number, c = PALE) => pts.map(([x, y]) => `<circle cx="${n(x)}" cy="${n(y)}" r="${r}" fill="${c}"/>`).join("");

// ---------- Méduse ----------
const tentacle = (side: number, r0: number, reach: number, wav: number, ph: number): Line => (t) => {
  const a = side * lerp(17, reach, t);
  return polar(160, 160, r0 + Math.sin(t * wav + ph) * lerp(1.5, 6.5, t) - 4 * t, a);
};
function meduse(): Layer[] {
  const strands = (side: number) => {
    let o = "";
    const spec: [number, number, number, number, number, string][] = [
      [151, 132, 11, 0.5, 3.4, EAU2],
      [147, 160, 13, 2.1, 4.4, EAU],
      [140, 118, 10, 4, 5.4, EAU2],
      [135, 146, 14, 1.2, 4, EAU],
      [128, 170, 12, 3.1, 3.2, PALE],
    ];
    for (const [r, reach, w, ph, wd, c] of spec) {
      const l = tentacle(side, r, reach + (side > 0 ? 6 : 0), w, ph + side);
      o += el(ribbon(l, (t) => wd * (1 - t * 0.82) + 2.4, 44), ENCRE) + el(ribbon(l, (t) => wd * (1 - t * 0.82), 44), c);
      const beads: Pt[] = [];
      for (let i = 1; i < 11; i++) beads.push(l(i / 11));
      if (c !== PALE) o += dots(beads, 1.25);
    }
    // Bras oral, dentelle corail.
    const arm = tentacle(side, 144, 66, 9, 0.4 * side);
    const lace = (t: number) => 15 * (1 - t) ** 0.8 * (0.72 + 0.28 * Math.abs(Math.sin(t * 34)));
    o += el(ribbon(arm, (t) => lace(t) + 2.4, 60), ENCRE) + el(ribbon(arm, lace, 60), CORAIL) + el(ribbon(arm, (t) => 5 * (1 - t), 30), "#ffc3a6");
    return o;
  };
  const defs = `<defs>${grad("cl", [[0, "#dffff4"], [0.35, "#6fe0cf"], [0.8, "#1d8a8b"], [1, "#0d525c"]])}${rgrad("co", [[0, "#ffd0b0"], [0.5, CORAIL], [1, CORAIL2]])}</defs>`;
  const bell = "M88 58C84 20 116 1 160 1C204 1 236 20 232 58C226 52 219 53 214 60C207 52 198 53 192 61C184 53 175 53 169 62C163 54 157 54 151 62C145 53 136 53 128 61C122 53 113 52 106 60C101 53 94 52 88 58Z";
  let ribs = "";
  for (const k of [-0.82, -0.5, -0.17, 0.17, 0.5, 0.82]) ribs += `M${n(160 + k * 22)} 6Q${n(160 + k * 78)} 20 ${n(160 + k * 74)} 53`;
  const lamp: Pt[] = [];
  for (let i = 0; i < 9; i++) lamp.push([100 + i * 15, 47 - 5 * Math.sin((i / 8) * Math.PI)]);
  return [
    frame(strands(1), sway(2.1, 5.4, "50% 10%")),
    frame(strands(-1), sway(-2.1, 5.4, "50% 10%")),
    frame(
      defs + el(bell, "url(#cl)", `stroke="${ENCRE}" stroke-width="2.4" stroke-linejoin="round"`) +
        `<path d="M134 46C132 28 146 18 160 18C174 18 188 28 186 46C178 40 172 44 160 44C148 44 142 40 134 46Z" fill="url(#co)" fill-opacity=".85"/>` +
        ln(ribs, "#eafff8", 1.2, 'stroke-opacity=".55"') + el("M104 38C108 19 128 8 150 6C130 14 116 24 111 42Z", "#fff", 'fill-opacity=".6"') + dots(lamp, 2.1, "#fff"),
      { frames: [{ transform: "scale(1, 1)" }, { transform: "scale(.955, 1.05)" }], ms: 1350, easing: "ease-in-out", alternate: true, origin: "50% 20%" },
    ),
  ];
}

// ---------- Tentacules ----------
function arm(from: number, sweep: number, r0: number, r1: number, curl: number, wd: number, seed: number): string {
  // Le bras longe l'avatar puis s'enroule vers l'intérieur.
  const flip = Math.sign(sweep);
  const to = from + sweep;
  const cut = 0.7;
  const l: Line = (t) => {
    if (t < cut) {
      const u = t / cut;
      return polar(160, 160, lerp(r0, r1, u) + 4 * Math.sin(u * 5.5 + seed) * u * (1 - u) * 4, from + sweep * u);
    }
    const u = (t - cut) / (1 - cut);
    const [cx, cy] = polar(160, 160, r1 - curl, to);
    return polar(cx, cy, curl * (1 - 0.8 * u ** 0.8), to + flip * u * 430);
  };
  const w = (t: number) => (t < cut ? lerp(wd, wd * 0.5, (t / cut) ** 0.85) : lerp(wd * 0.5, 2, ((t - cut) / (1 - cut)) ** 0.8));
  const inner = -flip;
  let o = el(ribbon(l, (t) => w(t) + 3.4, 130), ENCRE) + el(ribbon(l, w, 130), "#c9483f");
  // Dos plus sombre, ventre clair.
  const strip = (from: number, to: number): string => {
    const A: Pt[] = [];
    const B: Pt[] = [];
    for (let i = 0; i <= 120; i++) {
      const t = i / 120;
      A.push(off(l, t, inner * w(t) * from));
      B.unshift(off(l, t, inner * w(t) * to));
    }
    return curve(A) + curve(B).replace("M", "L") + "Z";
  };
  o += el(strip(-0.5, -0.16), CORAIL2) + el(strip(0.2, 0.5), "#ff9a80");
  let spots = "";
  const R = rng(seed);
  for (let i = 0; i < 15; i++) {
    const t = 0.03 + i * 0.043;
    const [x, y] = off(l, t, -inner * w(t) * R.r(0.05, 0.32));
    spots += `<circle cx="${n(x)}" cy="${n(y)}" r="${n(w(t) * R.r(0.04, 0.085))}"/>`;
  }
  o += `<g fill="#6d1c28">${spots}</g>`;
  for (let i = 0; i < 26; i++) {
    const t = 0.02 + (i / 26) ** 0.9 * 0.94;
    const [x, y] = off(l, t, inner * w(t) * 0.33);
    const r = w(t) * 0.155;
    o += `<circle cx="${n(x)}" cy="${n(y)}" r="${n(r)}" fill="#ffe2d1" stroke="${CORAIL2}" stroke-width="${n(Math.max(0.6, r * 0.28))}"/><circle cx="${n(x)}" cy="${n(y)}" r="${n(r * 0.36)}" fill="${CORAIL2}"/>`;
  }
  return o;
}

// ---------- Effets ----------
const banc: EffectArt = {
  poster: 6.3,
  create(w, h) {
    const R = rng(19);
    const fish = Array.from({ length: 150 }, () => ({ lag: R.r(0, 1.7), r: R() ** 0.6, a: R.r(0, TAU), v: R.r(0.7, 1.3), s: R.r(0.7, 1.35), z: R() })).sort((p, q) => p.z - q.z);
    const cx = (t: number) => w * (0.5 + 0.42 * Math.sin(t * 0.36) + 0.1 * Math.sin(t * 0.83 + 1));
    const cy = (t: number) => h * (0.52 + 0.33 * Math.sin(t * 0.27 + 0.8) + 0.07 * Math.cos(t * 0.71));
    const pos = (f: (typeof fish)[number], t: number): Pt => {
      const q = t - f.lag;
      const sq = 1 + 0.45 * Math.sin(t * 0.5 + 1);
      const a = f.a + q * 0.62 * f.v;
      return [cx(q) + Math.cos(a) * f.r * 190 * sq + Math.sin(q * 3 + f.a * 3) * 5, cy(q) + Math.sin(a) * f.r * 165 * (1.7 - sq * 0.6) + Math.cos(q * 2.6 + f.a * 5) * 5];
    };
    const body = new Path2D("M15 0C9 -5.6 -3 -5.6 -10 -0.9L-17 -5.4L-14.6 0L-17 5.4L-10 0.9C-3 5.6 9 5.6 15 0Z");
    const line = new Path2D("M11 -1.4C4 -3.4 -4 -2.8 -9 -0.6");
    const snow = Array.from({ length: 46 }, () => [R.r(0, w), R.r(0, h), R.r(1, 2.6), R.r(8, 24)]);
    return (ctx, t) => {
      ctx.fillStyle = PALE;
      for (const [x, y, r, v] of snow) {
        ctx.globalAlpha = 0.26;
        ctx.beginPath();
        ctx.arc(x + Math.sin(t * 0.5 + y) * 9, (y + t * v) % h, r, 0, TAU);
        ctx.fill();
      }
      for (const f of fish) {
        const [x, y] = pos(f, t);
        const [x2, y2] = pos(f, t + 0.06);
        const a = Math.atan2(y2 - y, x2 - x);
        // Éclair d'écailles quand le flanc prend la lumière du dessus.
        const flash = Math.max(0, Math.cos(a * 2 - 0.7)) ** 6;
        const s = f.s * lerp(0.75, 1.3, f.z);
        ctx.setTransform(ctx.getTransform().translate(x, y).rotate((a * 180) / Math.PI).scale(s, s * (0.86 + 0.14 * Math.sin(t * 13 * f.v + f.a))));
        ctx.globalAlpha = lerp(0.35, 0.9, f.z);
        ctx.fillStyle = flash > 0.55 ? "#e9fffa" : flash > 0.2 ? "#84d9cf" : "#2d7f86";
        ctx.fill(body);
        ctx.strokeStyle = flash > 0.4 ? "#2d7f86" : "#a9efe4";
        ctx.lineWidth = 1.1;
        ctx.stroke(line);
        const m = ctx.canvas.width / w;
        ctx.setTransform(m, 0, 0, m, 0, 0);
      }
    };
  },
};

const derive: EffectArt = {
  poster: 3,
  create(w, h) {
    const R = rng(33);
    const jel = [
      { x: 0.83, s: 1.5, v: 26, c: 0, p: 0 },
      { x: 0.14, s: 1.05, v: 34, c: 1, p: 0.45 },
      { x: 0.55, s: 0.62, v: 21, c: 0, p: 0.2 },
      { x: 0.94, s: 0.5, v: 17, c: 1, p: 0.66 },
      { x: 0.3, s: 0.46, v: 15, c: 0, p: 0.82 },
    ].map((j) => ({ ...j, ph: R.r(0, TAU) }));
    const snow = Array.from({ length: 60 }, () => [R.r(0, w), R.r(0, h), R.r(0.8, 2.4), R.r(5, 16)]);
    return (ctx, t) => {
      ctx.fillStyle = PALE;
      for (const [x, y, r, v] of snow) {
        ctx.globalAlpha = 0.24;
        ctx.beginPath();
        ctx.arc(x, (y + t * v) % h, r, 0, TAU);
        ctx.fill();
      }
      for (const j of jel) {
        const H = h + 520;
        const beat = t * 1.5 + j.ph;
        const push = Math.sin(beat);
        const y = h + 180 - ((j.p * H + t * j.v + push * 5) % H);
        const x = j.x * w + Math.sin(t * 0.3 + j.ph) * 26;
        const [main, dark, core] = j.c ? ["#ff9a80", "#7d2a35", "#ffe0cf"] : ["#7be6d6", "#0f5d66", "#e6fff8"];
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(Math.sin(t * 0.3 + j.ph + 1) * 0.16);
        ctx.scale(j.s, j.s);
        const fade = lerp(0.45, 0.95, Math.min(1, j.s));
        const W = 62 * (1 + 0.13 * push);
        const Hb = 58 * (1 - 0.1 * push);
        ctx.lineCap = "round";
        for (let k = 0; k < 9; k++) {
          const u = k / 8 - 0.5;
          const long = 150 + 90 * Math.abs(Math.sin(k * 2.4));
          ctx.beginPath();
          ctx.moveTo(u * W * 1.7, 4);
          for (let i = 1; i <= 9; i++) {
            const q = i / 9;
            ctx.lineTo(u * W * (1.7 - q * 0.5) + Math.sin(beat - q * 4.4 + k) * 15 * q, 4 + q * long * (1 + 0.07 * push));
          }
          ctx.strokeStyle = main;
          ctx.globalAlpha = 0.42 * fade;
          ctx.lineWidth = k % 2 ? 1.4 : 2.4;
          ctx.stroke();
        }
        for (let k = -1; k <= 1; k++) {
          // Bras frangés.
          ctx.beginPath();
          for (let i = 0; i <= 14; i++) {
            const q = i / 14;
            ctx.lineTo(k * 15 + Math.sin(beat - q * 3.4 + k) * 11 * q + (i % 2 ? 1 : -1) * 6 * (1 - q), 2 + q * 104);
          }
          ctx.globalAlpha = 0.6 * fade;
          ctx.lineWidth = 4;
          ctx.strokeStyle = core;
          ctx.stroke();
        }
        ctx.beginPath();
        ctx.moveTo(-W, 6);
        ctx.bezierCurveTo(-W * 1.05, -Hb * 0.8, -W * 0.5, -Hb, 0, -Hb);
        ctx.bezierCurveTo(W * 0.5, -Hb, W * 1.05, -Hb * 0.8, W, 6);
        for (let k = 0; k < 6; k++) ctx.quadraticCurveTo(W - (k + 0.5) * (W / 3), -6, W - (k + 1) * (W / 3), 6);
        ctx.closePath();
        ctx.globalAlpha = 0.86 * fade;
        ctx.fillStyle = dark;
        ctx.fill();
        ctx.globalAlpha = 0.95 * fade;
        ctx.strokeStyle = main;
        ctx.lineWidth = 2.2;
        ctx.stroke();
        ctx.lineWidth = 1.2;
        ctx.globalAlpha = 0.6 * fade;
        for (const k of [-0.6, -0.22, 0.22, 0.6]) {
          ctx.beginPath();
          ctx.moveTo(k * W * 0.4, -Hb * 0.93);
          ctx.quadraticCurveTo(k * W * 1.25, -Hb * 0.5, k * W * 1.2, -3);
          ctx.stroke();
        }
        ctx.fillStyle = core;
        ctx.globalAlpha = fade * (0.55 + 0.45 * Math.max(0, push));
        for (let k = 0; k < 7; k++) {
          ctx.beginPath();
          ctx.arc(W * (-0.78 + k * 0.26), -9, 2.3, 0, TAU);
          ctx.fill();
        }
        ctx.beginPath();
        ctx.ellipse(0, -Hb * 0.5, W * 0.34, Hb * 0.2, 0, 0, TAU);
        ctx.globalAlpha = 0.32 * fade;
        ctx.fill();
        ctx.restore();
      }
    };
  },
};

// ---------- Plaques ----------
const lanterne = (): Layer[] => {
  const R = rng(3);
  const teeth = (pts: Pt[], len: number, dir: number) => pts.map(([x, y], i) => `M${n(x - 4)} ${n(y)}Q${n(x - 1)} ${n(y + dir * len * 0.6)} ${n(x - 3 + (i % 2) * 2)} ${n(y + dir * len * (i % 2 ? 0.66 : 1))}Q${n(x + 3)} ${n(y + dir * len * 0.4)} ${n(x + 4)} ${n(y)}Z`).join("");
  const motes = Array.from({ length: 26 }, (): Pt => [R.r(200, 640), R.r(6, 154)]);
  return [
    plate(`<defs>${rgrad("lg", [[0, "#d8fff2", 0.95], [0.16, "#7be6d6", 0.55], [0.5, "#1f8f93", 0.2], [1, "#0f5d66", 0]])}</defs>` + `<circle cx="368" cy="50" r="112" fill="url(#lg)"/>`, glow(0.62, 1, 3.4)),
    plate(
      `<defs>${grad("af", [[0, "#2e8a8d"], [0.35, "#125058"], [1, "#062630"]], [0, 0, 1, 0])}</defs>` +
        dots(motes, 1.3, "#5fb7b4") +
        // Corps
        el("M424 96C430 52 474 22 530 24C590 26 630 52 660 60V150C632 158 600 168 540 164C496 162 452 150 436 134C462 136 478 128 486 118C466 116 440 108 424 96Z", "url(#af)", `stroke="${PALE}" stroke-width="2.4" stroke-linejoin="round"`) +
        el("M428 98C452 104 480 106 500 104C498 122 476 138 446 136C452 126 444 108 428 98Z", "#03080c") +
        el(teeth([[438, 101], [450, 104], [462, 106], [474, 107], [486, 106]], 20, 1), "#f2fffb") +
        el(teeth([[452, 135], [464, 134], [476, 130], [487, 123]], 17, -1), "#f2fffb") +
        `<circle cx="482" cy="70" r="11" fill="#03080c" stroke="${PALE}" stroke-width="2"/><circle cx="479" cy="67" r="4" fill="${PALE}"/>` +
        ln("M508 58Q520 84 510 108M522 62Q534 86 524 112", PALE, 1.8, 'stroke-opacity=".7"') +
        el("M556 92C574 82 600 84 612 100C596 98 590 108 598 118C580 122 562 112 556 92Z", "#125058", `stroke="${PALE}" stroke-width="1.8"`) + ln("M566 96L592 98M566 102L590 110", PALE, 1.2, 'stroke-opacity=".7"') +
        el("M540 25C548 6 566 0 580 2C574 12 582 22 594 34Z", "#125058", `stroke="${PALE}" stroke-width="1.8"`) +
        dots([[540, 126], [556, 134], [574, 138], [594, 140], [614, 138], [632, 134]], 2.4) +
        ln("M452 52C440 6 392 -8 372 38", ENCRE, 6) + ln("M452 52C440 6 392 -8 372 38", PALE, 2.6),
      bob(0.7, 1.6, 6),
    ),
    plate(`<circle cx="368" cy="50" r="13" fill="#f4fffb"/><circle cx="368" cy="50" r="18" fill="none" stroke="${PALE}" stroke-width="1.8" stroke-opacity=".8"/>` + ln("M360 66q-4 10 -1 17M368 68q1 9 -1 19M376 66q5 8 3 16", PALE, 1.6), bob(0.7, 1.6, 6)),
  ];
};
const wave = (y: number, amp: number, len: number, ph: number, w = 760, x0 = -60): string => {
  // Vague à crête pointue.
  let d = `M${x0} ${y}`;
  for (let x = x0 - ph; x < w; x += len) d += `C${n(x + len * 0.32)} ${n(y + amp * 0.5)} ${n(x + len * 0.62)} ${n(y - amp * 0.2)} ${n(x + len * 0.84)} ${n(y - amp)}C${n(x + len * 0.8)} ${n(y - amp * 0.35)} ${n(x + len * 0.88)} ${n(y)} ${n(x + len)} ${n(y)}`;
  return d;
};
const ressac = (): Layer[] => {
  const row = (y: number, amp: number, len: number, ph: number, fill: string, line: string, dx: number, s: number): Layer => {
    const d = wave(y, amp, len, ph);
    let foam = "";
    for (let x = -60 - ph; x < 760; x += len) foam += `<circle cx="${n(x + len * 0.79)}" cy="${n(y - amp * 0.62)}" r="${n(amp * 0.09)}"/><circle cx="${n(x + len * 0.71)}" cy="${n(y - amp * 0.92)}" r="${n(amp * 0.06)}"/>`;
    return plate(el(d + "V220H-60Z", fill) + ln(d, line, 2.6) + ln(wave(y + 9, amp * 0.86, len, ph), line, 1.1, 'stroke-opacity=".5"') + ln(wave(y + 17, amp * 0.72, len, ph), line, 0.9, 'stroke-opacity=".3"') + `<g fill="${line}">${foam}</g>`, bob(dx, 0.8, s));
  };
  return [
    plate(`<circle cx="506" cy="62" r="40" fill="${CORAIL}"/>` + ln("M470 74H542M476 84H536M486 94H526", "#07222e", 2.6)),
    row(84, 30, 96, 20, "#0c4450", "#5cc9bd", 1.4, 7),
    row(112, 38, 128, 70, "#0a3442", "#8fe6d8", -1.8, 5.6),
    row(142, 44, 164, 30, "#062431", PALE, 2.2, 4.6),
  ];
};

// ---------- Bannière ----------
const fosse = (): Layer[] => {
  const R = rng(17);
  const cliff = (side: number, seed: number, reach: number, fill: string, line: string) => {
    const Q = rng(seed);
    const pts: Pt[] = [];
    let x = reach * 1.35;
    for (let y = -20; y <= 540; y += Q.r(14, 34)) {
      x += (reach * (1.25 - 0.85 * smooth(0, 340, y)) - x) * 0.45 + Q.r(-26, 26);
      pts.push([side < 0 ? x : 1024 - x, y]);
    }
    const e = side < 0 ? -30 : 1054;
    const d = `M${e} -20L` + pts.map((p) => p.map(n).join(" ")).join("L") + `L${e} 540Z`;
    let strata = "";
    pts.forEach(([px, py], i) => {
      if (i % 2) strata += `M${n(px - side * 0)} ${n(py)}l${n(side * Q.r(24, 90))} ${n(Q.r(4, 18))}`;
    });
    return el(d, fill, `stroke="${line}" stroke-width="1.6" stroke-linejoin="round"`) + ln(strata, line, 1, 'stroke-opacity=".5"');
  };
  const whale =
    el("M0 0C30 -34 96 -52 170 -46C246 -40 312 -20 368 -2C392 -14 418 -30 446 -30C440 -14 430 -2 414 6C434 14 446 28 448 44C420 40 394 26 372 12C320 26 250 44 180 48C104 52 24 42 0 0Z", "#0b3a45", `stroke="${PALE}" stroke-opacity=".75" stroke-width="2"`) +
    el("M2 4C28 44 104 52 180 48C214 46 246 42 276 35C230 34 200 30 168 22C110 10 50 10 2 4Z", "#2c7f86") +
    ln("M22 14C60 24 110 30 176 46M40 13C86 22 140 32 210 44M62 13C110 20 170 32 238 41", "#0b3a45", 1.6) +
    el("M150 34C166 62 196 88 226 94C224 74 206 48 190 34Z", "#125058", `stroke="${PALE}" stroke-opacity=".7" stroke-width="1.8"`) + el("M288 -22C296 -36 308 -42 320 -42C318 -32 322 -22 326 -14Z", "#0b3a45", `stroke="${PALE}" stroke-opacity=".7" stroke-width="1.8"`) +
    `<circle cx="66" cy="0" r="4" fill="${PALE}"/><circle cx="66" cy="0" r="1.8" fill="${ENCRE}"/>` + ln("M4 2C24 10 44 8 58 14", PALE, 1.8, 'stroke-opacity=".8"') + dots([[120, -20], [138, -26], [160, -24], [186, -30], [204, -24], [232, -26], [130, -10], [172, -12]], 1.6, "#5fb7b4");
  let kelp = "";
  for (let i = 0; i < 9; i++) {
    const x = i < 5 ? 30 + i * 32 : 860 + (i - 5) * 38;
    const h = R.r(90, 190);
    const l = bez([x, 530], [x + R.r(-30, 30), 530 - h * 0.4], [x + R.r(-40, 40), 530 - h * 0.7], [x + R.r(-20, 20), 530 - h]);
    kelp += ln(curve(Array.from({ length: 9 }, (_, k) => l(k / 8))), "#0c4450", 3);
    for (let k = 1; k < 8; k++) for (const s of [1, -1]) {
      const [px, py] = l(k / 8);
      kelp += at(px, py, s * R.r(38, 70), el("M0 0C-5 -8 -4 -18 0 -26C4 -18 5 -8 0 0Z", "#0c4450"));
    }
  }
  const snow = Array.from({ length: 90 }, (): Pt => [R.r(0, 1024), R.r(0, 512)]);
  const sub = at(330, 372, 5, `<path d="M-50 2L-330 92L-330 -36Z" fill="url(#bm)"/>` + el("M-46 0C-46 -17 -32 -25 -10 -25H28C46 -25 56 -14 60 0C56 14 46 23 28 23H-10C-32 23 -46 17 -46 0Z", "#ffb14a", `stroke="${ENCRE}" stroke-width="2.4"`) + el("M-6 -25V-37H16V-25Z", "#e0862b", `stroke="${ENCRE}" stroke-width="2"`) + `<circle cx="-24" cy="-3" r="12" fill="#eafff8" stroke="${ENCRE}" stroke-width="2.6"/><circle cx="10" cy="-3" r="6" fill="#125058" stroke="${ENCRE}" stroke-width="2"/><circle cx="30" cy="-3" r="6" fill="#125058" stroke="${ENCRE}" stroke-width="2"/>` + el("M58 -13L74 -19V19L58 13Z", "#e0862b", `stroke="${ENCRE}" stroke-width="2"`) + ln("M-38 25H36", "#e0862b", 4), 0.72);
  return [
    banner(
      `<defs>${grad("sea", [[0, "#1f8a8f"], [0.3, "#0f5663"], [0.65, "#07303d"], [1, "#02121a"]])}${grad("sh", [[0, "#dffff6", 0.34], [0.85, "#dffff6", 0]])}${grad("bm", [[0, "#ffe9b0", 0], [1, "#ffe9b0", 0.62]], [0, 0, 1, 0])}</defs><rect width="1024" height="512" fill="url(#sea)"/>` +
        [[430, 40, -90], [520, 64, -30], [610, 34, 60], [690, 54, 130], [350, 26, -150]].map(([x, w, dx]) => `<path d="M${x} -10h${w}l${dx + w * 0.8} 480h${-w * 2.6}Z" fill="url(#sh)"/>`).join("") +
        cliff(-1, 4, 250, "#0a3f4b", "#3f9c9b") + cliff(1, 9, 230, "#0a3f4b", "#3f9c9b") + dots(snow.slice(0, 50), 1.2, "#8fd8cf"),
    ),
    banner(at(452, 214, -7, whale, 0.94), bob(0.9, 1.1, 14)),
    banner(cliff(-1, 14, 150, "#052530", "#1f6e74") + cliff(1, 23, 170, "#052530", "#1f6e74") + kelp + dots(snow.slice(50), 1.8, "#c8fbee")),
    banner(sub, bob(0.6, 0.9, 9, 0.3)),
  ];
};

export default {
  layers: {
    meduse,
    tentacules: () => {
      const head =
        el("M118 296C112 262 132 244 160 244C188 244 208 262 202 296C198 312 184 320 160 320C136 320 122 312 118 296Z", "#c9483f", `stroke="${ENCRE}" stroke-width="3"`) +
        el("M128 286C126 264 138 252 156 249C142 258 137 272 139 290Z", "#ff9a80") +
        el("M174 250C190 254 198 268 196 290C190 276 184 262 174 250Z", CORAIL2) +
        `<g fill="#6d1c28"><circle cx="152" cy="258" r="3"/><circle cx="164" cy="254" r="2"/><circle cx="170" cy="262" r="3.6"/><circle cx="158" cy="267" r="1.8"/><circle cx="182" cy="272" r="2.4"/></g>` +
        [138, 182].map((x) => `<ellipse cx="${x}" cy="289" rx="12" ry="9.6" fill="#ffe2d1" stroke="${ENCRE}" stroke-width="2.4"/><path d="M${x - 8} 288Q${x} 283 ${x + 8} 288V291Q${x} 295 ${x - 8} 291Z" fill="${ENCRE}"/>`).join("") +
        ln("M125 278Q137 272 148 280M172 280Q183 272 195 278", ENCRE, 2.6) + ln("M150 306Q160 311 170 306", ENCRE, 2);
      return [
        frame(arm(176, -132, 143, 142, 21, 25, 3), sway(1.5, 5.2, "50% 95%")),
        frame(arm(184, 150, 143, 141, 23, 26, 5), sway(-1.5, 5.8, "50% 95%", 0.3)),
        frame(arm(170, -66, 144, 149, 15, 21, 7), sway(1.9, 4.4, "50% 95%", 0.5)),
        frame(arm(190, 72, 144, 149, 16, 21, 9), sway(-1.9, 4.8, "50% 95%", 0.1)),
        frame(head, bob(0, 0.5, 4)),
      ];
    },
    lanterne,
    ressac,
    fosse,
  },
  effects: { banc, derive },
} satisfies ArtModule;
