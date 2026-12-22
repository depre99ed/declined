// Neuvième cercle : huile baroque, braise et sang.
import type { ArtModule, EffectArt } from "../types";
import { glow, lerp, rng, sway, TAU } from "./kit";
import { beat, drip, flame, gallery, lift, onBanner, onFrame, onPlate } from "./peinture";
import { atScale, band, fitCard, rise } from "./toile";

const url = gallery(import.meta.glob<string>("../img/satanique/*.webp", { eager: true, query: "?url", import: "default" }));

/** Mains et flammes montent du bas, des braises s'envolent, le sang goutte le long des bords. */
const fosse: EffectArt = {
  poster: 3.6,
  images: [url("fosse-aux-mains")],
  create(w, h, [img]) {
    const R = rng(666);
    const art = atScale((s) => {
      const all = fitCard(img, w, h, s);
      return { top: band(all, 0, 0.56), low: band(all, 0.56, 1) };
    });
    const sparks = Array.from({ length: 30 }, () => ({ x: R.r(0, w), T: R.r(3.2, 6.5), p: R(), r: R.r(1.4, 3.4), a: R.r(10, 34), up: R.r(0.35, 0.85) }));
    const drops = [22, 58, w - 74, w - 26].map((x, i) => ({ x, T: 5.5 + i * 1.3, p: i * 0.27, r: 4.5 + (i % 2) * 1.6 }));
    return (ctx, t) => {
      const a = art(ctx);
      ctx.drawImage(a.top, 0, 0, w, h);
      rise(ctx, a.low, 0.5, (u) => 0.03 * Math.sin(t * 1.5 + u * 12) + 0.018 * Math.sin(t * 3.1 + u * 31));
      for (const d of drops) {
        const u = (t / d.T + d.p) % 1;
        if (u > 0.7) continue;
        const y = h * (0.16 + 0.5 * (u / 0.7) ** 2);
        ctx.globalAlpha = Math.min(1, u * 8, (0.7 - u) * 8);
        ctx.fillStyle = "#7d0b10";
        ctx.beginPath();
        ctx.moveTo(d.x, y - d.r * 4.5);
        ctx.bezierCurveTo(d.x + d.r * 0.4, y - d.r * 2, d.x + d.r, y - d.r, d.x + d.r, y);
        ctx.arc(d.x, y, d.r, 0, Math.PI);
        ctx.bezierCurveTo(d.x - d.r, y - d.r, d.x - d.r * 0.4, y - d.r * 2, d.x, y - d.r * 4.5);
        ctx.fill();
        ctx.fillStyle = "#e8584f";
        ctx.beginPath();
        ctx.arc(d.x - d.r * 0.35, y - d.r * 0.2, d.r * 0.25, 0, TAU);
        ctx.fill();
      }
      for (const p of sparks) {
        const u = (t / p.T + p.p) % 1;
        const y = h - 40 - u * h * p.up;
        ctx.globalAlpha = Math.min(1, u * 6) * (1 - u) ** 1.4;
        ctx.fillStyle = u < 0.35 ? "#ffd27a" : u < 0.65 ? "#ff8a35" : "#c23a16";
        ctx.beginPath();
        ctx.arc(p.x + p.a * Math.sin(t * 1.3 + p.p * TAU), y, lerp(p.r, p.r * 0.4, u), 0, TAU);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
    };
  },
};

export default {
  layers: {
    trone: () => {
      const src = url("trone");
      return [
        { src },
        onBanner.light(src, 1.5, [[760, 90, 230, 130, 0.2], [640, 478, 260, 40, 0.2]], glow(0, 0.75, 3.3)),
        onBanner.halos([[727, 141, 15], [758, 141, 15]], "#ff5a1c", 1, glow(0, 1, 5)),
        onBanner.sparks(13, 16, [420, 330, 980, 500], 2, lift(1.5, 46, 6)),
        onBanner.sparks(31, 16, [400, 330, 1000, 500], 1.7, lift(-1.5, 52, 7.5, 0.5)),
      ];
    },
    gueule: () => {
      const src = url("gueule");
      return [
        { src },
        onBanner.light(src, 1.45, [[740, 280, 300, 200, 0.2]], glow(0, 0.8, 2.9)),
        onBanner.light(src, 1.35, [[480, 330, 240, 140, 0.1], [330, 470, 160, 40, 0.2]], glow(0, 0.8, 4.1, 0.5)),
        onBanner.sparks(5, 18, [430, 220, 900, 400], 2, lift(-5, 40, 5)),
      ];
    },
    cornes: () => {
      const src = url("cornes");
      return [{ src }, onFrame.light(src, 1.8, [[306, 130, 34, 110, 0.2], [230, 245, 60, 40, 0.1]], glow(0, 0.8, 3.6)), onFrame.drops([[250, 303, 3]], "#8c0d12", "#ff8f80", drip(5, 4.8)), onFrame.drops([[50, 285, 2.4], [285, 258, 2.2]], "#8c0d12", "#ff8f80", drip(9, 6.3, 0.4))];
    },
    crocs: () => {
      const src = url("crocs");
      return [{ src }, onFrame.light(src, 1.5, [[160, 160, 158, 158, 0.75]], glow(0, 0.6, 2.8)), onFrame.drops([[290, 86, 2.2], [85, 284, 2.2]], "#8c0d12", "#ff8f80", drip(8, 5)), onFrame.drops([[302, 142, 2.3], [257, 276, 2.1]], "#8c0d12", "#ff8f80", drip(9, 6.4, 0.5))];
    },
    // Le crochet se balance, les flammes lèchent la chaîne, les charbons rougeoient.
    braises: () => {
      const src = url("braises");
      return [
        ...onFrame.parts(src, [
          [[[24, 74, 22, 34, 0.8]], flame("7% 31%", 1.5)],
          [[[297, 94, 18, 34, 0.8]], flame("93% 38%", 1.7, 0.5)],
          [[[254, 284, 44, 40, 0.86]], sway(2.4, 4.4, "80% 75.5%")],
        ]),
        onFrame.light(src, 1.9, [[48, 246, 62, 50, 0.2], [12, 200, 24, 40, 0.3], [125, 18, 24, 18, 0.2], [80, 28, 20, 18, 0.2]], glow(0, 0.85, 2.6)),
      ];
    },
    "regard-du-bouc": () => {
      const src = url("regard-du-bouc");
      return [{ src }, onPlate.light(src, 1.6, [[490, 105, 130, 60, 0.2]], glow(0, 0.7, 3.8, 0.5)), onPlate.light(src, 1.7, [[485, 58, 90, 26, 0.3], [570, 60, 40, 60, 0.2]], glow(0, 0.85, 1.9))];
    },
    "coeur-cloue": () => {
      const src = url("coeur-cloue");
      return [{ src }, onPlate.over(src, [[512, 92, 92, 68, 0.72]], beat(0.045, 1.5, "79% 60%")), onPlate.light(src, 1.8, [[560, 128, 60, 30, 0.1], [430, 40, 50, 30, 0.1]], glow(0, 0.7, 4))];
    },
    "cathedrale-de-chair": () => {
      const src = url("cathedrale-de-chair");
      return [
        { src },
        onBanner.light(src, 1.5, [[575, 380, 110, 150, 0.2], [960, 170, 70, 170, 0.2]], glow(0, 0.8, 3.1)),
        onBanner.light(src, 1.45, [[800, 80, 110, 100, 0.2], [640, 170, 150, 90, 0.1]], glow(0, 0.8, 4.3, 0.5)),
        onBanner.halos([[784, 173, 11], [803, 173, 11]], "#ff6a1c", 1, glow(0, 1, 4.6)),
        onBanner.sparks(9, 18, [430, 280, 960, 480], 2, lift(2, 44, 6)),
      ];
    },
    "griffes-du-demon": () => {
      const src = url("griffes-du-demon");
      return [{ src }, onFrame.light(src, 1.8, [[36, 100, 46, 60, 0.2], [44, 236, 40, 50, 0.2], [280, 250, 40, 60, 0.2]], glow(0, 0.85, 2.8)), onFrame.light(src, 1.6, [[95, 40, 60, 34, 0.2], [292, 130, 34, 60, 0.2]], glow(0, 0.8, 3.9, 0.5)), onFrame.drops([[160, 308, 2.8]], "#8c0d12", "#ff8f80", drip(3, 5)), onFrame.drops([[95, 306, 2.3], [263, 274, 2.3]], "#8c0d12", "#ff8f80", drip(5, 6.4, 0.5))];
    },
    pentacle: () => {
      const src = url("pentacle");
      return [{ src }, onPlate.light(src, 1.7, [[500, 70, 110, 90, 0.3]], glow(0, 0.85, 3)), onPlate.halos([[500, 72, 90]], "#ff4a1a", 0.4, glow(0, 0.9, 3)), onPlate.drops([[546, 128, 2.2]], "#a3120f", "#ff9a7a", drip(14, 5.5))];
    },
  },
  effects: { "fosse-aux-mains": fosse },
} satisfies ArtModule;
