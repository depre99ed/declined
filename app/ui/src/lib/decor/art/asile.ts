// Asile abandonné : peinture sombre, vert-de-gris, néon mourant.
import type { ArtModule, EffectArt } from "../types";
import { bob, glow, sway } from "./kit";
import { blackout, drip, gallery, onBanner, onFrame, onPlate, swell, tilt } from "./peinture";
import { atScale, fitCard, reach } from "./toile";

const url = gallery(import.meta.glob<string>("../img/asile/*.webp", { eager: true, query: "?url", import: "default" }));

/** Les bras s'avancent depuis les bords, chacun à son rythme. */
const visiteurs: EffectArt = {
  poster: 2.4,
  images: [url("visiteurs")],
  create(w, h, [img]) {
    const art = atScale((s) => fitCard(img, w, h, s));
    return (ctx, t) => reach(ctx, art(ctx), (v, side) => 0.045 * Math.sin(t * 0.8 + v * 9 + side) + 0.025 * Math.sin(t * 1.7 + v * 21 - side * 2));
  },
};

export default {
  layers: {
    // Le tube lâche par moments : une version sombre du mur éclairé passe par-dessus.
    couloir: () => {
      const src = url("couloir");
      return [{ src }, onBanner.light(src, 0.32, [[860, 150, 300, 260, 0.45], [800, 430, 220, 110, 0.4]], blackout(9))];
    },
    "cellule-capitonnee": () => {
      const src = url("cellule-capitonnee");
      return [{ src }, onBanner.light(src, 0.55, [[560, 250, 420, 330, 0.3]], glow(0, 0.7, 9)), onBanner.over(src, [[858, 212, 100, 128, 0.78]], bob(0.22, 0.3, 5.5))];
    },
    sangles: () => {
      const src = url("sangles");
      return [{ src }, onFrame.light(src, 2, [[282, 236, 36, 40, 0.4], [46, 62, 20, 20, 0.4]], glow(0, 0.6, 5)), onFrame.light(src, 1.7, [[236, 26, 44, 26, 0.2], [60, 262, 50, 40, 0.2]], glow(0, 0.6, 7, 0.4))];
    },
    carrelage: () => {
      const src = url("carrelage");
      const falls = { frames: [{ transform: "translateY(0)", opacity: 1, offset: 0 }, { transform: "translateY(0)", opacity: 1, offset: 0.6, easing: "ease-in" }, { transform: "translateY(5%)", opacity: 0, offset: 0.72 }, { transform: "translateY(0)", opacity: 0, offset: 0.76 }, { transform: "translateY(0)", opacity: 1, offset: 0.9 }, { transform: "translateY(0)", opacity: 1, offset: 1 }], ms: 6000 };
      return [...onFrame.parts(src, [[[[240, 300, 13, 13, 0.85]], falls]]), onFrame.drops([[285, 206, 2.4]], "#5d110d", "#a8443a", drip(11, 5.2)), onFrame.drops([[299, 190, 1.9]], "#5d110d", "#a8443a", drip(9, 6.9, 0.45))];
    },
    // Les lambeaux de bandage pendent dans un courant d'air.
    barbeles: () => {
      const src = url("barbeles");
      return onFrame.parts(src, [
        [[[272, 66, 44, 52, 0.8]], sway(1.6, 4.6, "72% 6%")],
        [[[62, 284, 60, 34, 0.75]], sway(1.2, 5.4, "18% 76%", 0.3)],
      ]);
    },
    "neon-mourant": () => {
      const src = url("neon-mourant");
      return [{ src }, onPlate.light(src, 0.28, [[480, 85, 260, 170, 0.6]], blackout(8, 0.95))];
    },
    "traces-de-mains": () => {
      const src = url("traces-de-mains");
      return [{ src }, onPlate.light(src, 0.55, [[480, 80, 240, 150, 0.5]], glow(0, 0.75, 6)), onPlate.drops([[404, 124, 2]], "#4c120b", "#8d3a28", drip(20, 6)), onPlate.drops([[563, 138, 1.8]], "#4c120b", "#8d3a28", drip(12, 7.4, 0.5))];
    },
    morgue: () => {
      const src = url("morgue");
      return [
        ...onBanner.parts(src, [[[[835, 364, 46, 68, 0.82]], sway(2, 5, "81.6% 49%")]]),
        onBanner.over(src, [[866, 214, 34, 44, 0.7]], tilt(1.4, 9, "84% 50%")),
        onBanner.light(src, 0.4, [[700, 260, 460, 320, 0.4]], blackout(12, 0.85, 0.3)),
      ];
    },
    seringues: () => {
      const src = url("seringues");
      return [{ src }, onFrame.light(src, 1.8, [[258, 232, 56, 50, 0.2], [32, 150, 18, 34, 0.2]], glow(0, 0.75, 5)), onFrame.light(src, 1.8, [[95, 36, 34, 22, 0.2], [246, 48, 34, 28, 0.2]], glow(0, 0.75, 6.5, 0.5)), onFrame.drops([[289, 140, 2]], "#5d110d", "#b5574a", drip(6, 6))];
    },
    camisole: () => {
      const src = url("camisole");
      // Elle est vide, et elle respire.
      return [{ src }, onPlate.over(src, [[482, 84, 82, 84, 0.72]], swell(0.03, 5, "75.5% 96%")), onPlate.light(src, 0.6, [[490, 80, 220, 130, 0.4]], glow(0, 0.6, 7))];
    },
  },
  effects: { visiteurs },
} satisfies ArtModule;
