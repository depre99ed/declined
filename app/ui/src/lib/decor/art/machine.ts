// Chair et métal : aérographe monochrome, gore froid.
import type { ArtModule, EffectArt } from "../types";
import { glow, smooth, sway } from "./kit";
import { beat, drip, gallery, glance, onBanner, onFrame, onPlate, tilt } from "./peinture";
import { atScale, fitCard, reach } from "./toile";

const url = gallery(import.meta.glob<string>("../img/machine/*.webp", { eager: true, query: "?url", import: "default" }));

/** Quelque chose circule dans les tuyaux : un renflement remonte les côtés, comme une déglutition. */
const tuyaux: EffectArt = {
  poster: 2,
  images: [url("tuyaux")],
  create(w, h, [img]) {
    const art = atScale((s) => fitCard(img, w, h, s));
    return (ctx, t) => {
      const wave = (v: number, p: number) => {
        const d = v - (1.25 - (((t / 4.6 + p) % 1) * 1.5));
        return Math.exp(-(d * d) / 0.004);
      };
      // En bas, la colonne traverse la carte : les deux moitiés y restent jointes.
      reach(ctx, art(ctx), (v, side) => (1 - smooth(0.78, 0.9, v)) * (0.008 * Math.sin(t * 1.2 + side) + 0.055 * wave(v, side > 0 ? 0 : 0.45)));
    };
  },
};

export default {
  layers: {
    matrice: () => {
      const src = url("matrice");
      return [
        { src },
        onBanner.over(src, [[687, 333, 56, 88, 0.68]], beat(0.05, 1.5, "67% 66%")),
        onBanner.halos([[687, 335, 120]], "#c4161c", 0.4, glow(0, 0.8, 3)),
        onBanner.light(src, 1.6, [[598, 330, 34, 110, 0.2], [785, 330, 40, 110, 0.2]], glow(0, 0.8, 4.4)),
        onBanner.light(src, 0.6, [[560, 70, 90, 110, 0.3]], glow(0, 0.6, 8)),
      ];
    },
    "nef-vertebrale": () => {
      const src = url("nef-vertebrale");
      return [
        { src },
        onBanner.light(src, 1.6, [[380, 230, 120, 130, 0.1]], glow(0, 0.85, 5)),
        onBanner.light(src, 1.5, [[230, 250, 130, 230, 0.1], [300, 430, 160, 50, 0.1]], glow(0, 0.85, 5, 0.6)),
        onBanner.light(src, 1.7, [[912, 205, 30, 60, 0.3]], glow(0, 1, 1.9)),
        onBanner.light(src, 1.35, [[690, 130, 170, 70, 0.2], [690, 290, 150, 50, 0.2]], glow(0, 0.7, 6.5)),
      ];
    },
    vertebres: () => {
      const src = url("vertebres");
      // Un reflet remonte la colonne.
      return [
        { src },
        onFrame.light(src, 1.5, [[110, 285, 70, 40, 0.2], [270, 60, 44, 50, 0.2]], glow(0, 0.8, 4.8)),
        onFrame.light(src, 1.5, [[24, 180, 34, 80, 0.2], [286, 160, 40, 60, 0.2]], glow(0, 0.8, 4.8, 0.5)),
        onFrame.light(src, 1.5, [[90, 50, 70, 50, 0.2], [240, 240, 50, 40, 0.2]], glow(0, 0.8, 4.8, 1)),
        onFrame.drops([[283, 290, 2.4]], "#8c0d12", "#ff8f80", drip(6, 5.4)),
        onFrame.drops([[267, 274, 2]], "#0b0b0d", "#8d949b", drip(9, 7, 0.5)),
      ];
    },
    "cables-et-tendons": () => {
      const src = url("cables-et-tendons");
      return [{ src }, onFrame.light(src, 1.6, [[286, 150, 36, 70, 0.3]], glow(0, 0.8, 1.8)), onFrame.light(src, 1.5, [[60, 90, 50, 70, 0.2], [170, 290, 90, 30, 0.2]], glow(0, 0.75, 5)), onFrame.drops([[253, 207, 2.5]], "#8c0d12", "#ff8f80", drip(8, 5))];
    },
    machoire: () => {
      const src = url("machoire");
      return [
        ...onFrame.parts(src, [[[[213, 234, 20, 18, 0.84]], tilt(-7, 5.5, "71.5% 80%")]]),
        onFrame.light(src, 1.45, [[160, 285, 120, 40, 0.2], [160, 34, 100, 34, 0.2]], glow(0, 0.7, 3.4)),
        onFrame.light(src, 1.7, [[14, 160, 20, 26, 0.3], [304, 160, 20, 26, 0.3]], glow(0, 0.8, 4.6)),
        onFrame.drops([[104, 72, 1.8]], "#b9b7ae", "#fff", drip(12, 5.8)),
        onFrame.drops([[216, 72, 1.7]], "#8c0d12", "#ff8f80", drip(9, 7.2, 0.5)),
      ];
    },
    pompe: () => {
      const src = url("pompe");
      return [
        { src },
        onPlate.over(src, [[453, 72, 34, 54, 0.7]], beat(0.06, 1.5, "70.8% 50%")),
        onPlate.over(src, [[524, 60, 12, 12, 0.9]], sway(9, 1.5, "81.9% 37.5%")),
        onPlate.light(src, 1.7, [[350, 72, 60, 20, 0.2], [600, 74, 50, 24, 0.2]], glow(0, 0.8, 3)),
        onPlate.drops([[453, 122, 2.2]], "#a3120f", "#ff9a8a", drip(15, 4.5)),
      ];
    },
    "oeil-mecanique": () => {
      const src = url("oeil-mecanique");
      return [{ src }, onPlate.over(src, [[453, 75, 15, 13, 0.82]], glance(0.9, 0.4, 5)), onPlate.light(src, 1.5, [[453, 75, 80, 74, 0.6]], glow(0, 0.6, 5)), onPlate.drops([[490, 109, 2]], "#a3120f", "#ff9a8a", drip(18, 5.5))];
    },
  },
  effects: { tuyaux },
} satisfies ArtModule;
