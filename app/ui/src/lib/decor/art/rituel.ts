// Rituel occulte : gravure de grimoire, encre et cire rouge.
import type { ArtModule, EffectArt } from "../types";
import { bob, glow, smooth, sway } from "./kit";
import { drip, flame, gallery, glance, onBanner, onFrame, onPlate, tilt } from "./peinture";
import { atScale, fitCard, halo, reach } from "./toile";

const url = gallery(import.meta.glob<string>("../img/rituel/*.webp", { eager: true, query: "?url", import: "default" }));

/** La fumée ondule et porte les papillons ; les bougies vacillent sans bouger. */
const fumee: EffectArt = {
  poster: 3.1,
  images: [url("fumee-et-papillons")],
  create(w, h, [img]) {
    const art = atScale((s) => fitCard(img, w, h, s));
    const glow = halo(80, "255,176,84");
    // Mèches des cinq bougies, comptées depuis le bas de la carte.
    const wicks = [[36, 274], [66, 212], [102, 152], [593, 104], [635, 148]];
    return (ctx, t) => {
      reach(ctx, art(ctx), (v, side) => (1 - smooth(0.62, 0.76, v)) * (0.045 * Math.sin(v * 8 - t * 0.9 + side) + 0.025 * Math.sin(v * 17 - t * 1.4)));
      ctx.globalCompositeOperation = "lighter";
      wicks.forEach(([x, up], i) => {
        ctx.globalAlpha = 0.62 + 0.2 * Math.sin(t * 4.3 + i * 1.7) + 0.12 * Math.sin(t * 7.1 + i * 3);
        ctx.drawImage(glow, x - 80, h - up - 80);
      });
      ctx.globalCompositeOperation = "source-over";
      ctx.globalAlpha = 1;
    };
  },
};

export default {
  layers: {
    cercle: () => {
      const src = url("cercle");
      return [
        ...onBanner.parts(src, [[[[654, 72, 30, 38, 0.8]], sway(2.4, 11, "63.5% 24%")]]),
        onBanner.light(src, 1.8, [[350, 390, 130, 70, 0.25], [265, 320, 70, 60, 0.25], [805, 262, 90, 40, 0.25]], glow(0, 0.75, 2.3)),
        onBanner.light(src, 1.8, [[360, 270, 110, 45, 0.25], [690, 400, 90, 60, 0.25], [420, 410, 60, 45, 0.25]], glow(0, 0.75, 3.1, 0.5)),
      ];
    },
    cabinet: () => {
      const src = url("cabinet");
      return [
        ...onBanner.parts(src, [
          [[[525, 144, 13, 28, 0.8]], flame("51.3% 32%", 1.9)],
          [[[585, 94, 14, 33, 0.8]], flame("57.1% 23.5%", 1.6, 0.4)],
          [[[565, 247, 13, 34, 0.8]], flame("55.2% 53%", 2.1, 0.7)],
        ]),
        onBanner.light(src, 1.35, [[560, 210, 260, 220, 0.1]], glow(0, 0.7, 2.7)),
        onBanner.over(src, [[704, 217, 12, 11, 0.8]], glance(0.42, 0.1, 6.5)),
      ];
    },
    bougies: () => {
      const src = url("bougies");
      return [
        ...onFrame.parts(src, [
          [[[36, 50, 15, 24, 0.85], [62, 57, 15, 9, 0.8]], flame("12% 21%", 1.8)],
          [[[235, 40, 18, 12, 0.8], [258, 28, 11, 18, 0.85]], flame("80% 15%", 1.5, 0.3)],
          [[[291, 20, 15, 22, 0.85]], flame("90.5% 12.5%", 1.7, 0.6)],
        ]),
        onFrame.drops([[85, 300, 2.6]], "#a01c22", "#f0a29a", drip(5, 5.5)),
        onFrame.drops([[297, 146, 2.2]], "#a01c22", "#f0a29a", drip(9, 6.6, 0.5)),
      ];
    },
    // Une braise s'allume au fond de l'orbite.
    ossuaire: () => {
      const src = url("ossuaire");
      return [{ src }, onFrame.halos([[262, 254, 13], [240, 262, 8]], "#e0341f", 0.95, glow(-0.4, 0.95, 7)), onFrame.light(src, 1.25, [[60, 90, 90, 110, 0.2]], glow(0, 0.7, 8, 0.5))];
    },
    "oeil-de-la-main": () => {
      const src = url("oeil-de-la-main");
      return [{ src }, onFrame.over(src, [[56, 232, 11, 10, 0.8]], glance(1.1, 0.2, 6)), onFrame.over(src, [[268, 63, 10, 9, 0.8]], glance(-1, 0.3, 7.5, 0.35)), onFrame.drops([[77, 303, 2]], "#8e161b", "#e78a80", drip(4, 6))];
    },
    "sceau-de-cire": () => {
      const src = url("sceau-de-cire");
      return [{ src }, onPlate.light(src, 1.7, [[430, 62, 60, 40, 0.1], [560, 120, 60, 16, 0.1]], glow(0, 0.75, 4.2)), onPlate.light(src, 1.7, [[500, 80, 50, 40, 0.1], [410, 130, 60, 14, 0.1]], glow(0, 0.75, 4.2, 1))];
    },
    procession: () => {
      const src = url("procession");
      return [
        { src },
        onPlate.over(src, [[540, 78, 130, 66, 0.75]], bob(0.12, 0.7, 3.2)),
        onPlate.halos([[318, 65, 34], [469, 49, 30]], "#ffb45a", 0.6, glow(0.25, 0.9, 1.9)),
        onPlate.halos([[423, 96, 30], [547, 96, 30]], "#ffb45a", 0.6, glow(0.25, 0.9, 2.5, 0.6)),
      ];
    },
    autel: () => {
      const src = url("autel");
      return [
        ...onBanner.parts(src, [[[[458, 134, 34, 56, 0.8]], tilt(4.5, 9, "43% 20%")]]),
        onBanner.light(src, 1.8, [[530, 388, 100, 60, 0.25], [780, 135, 60, 60, 0.25], [972, 300, 60, 80, 0.25]], glow(0, 0.75, 2.3)),
        onBanner.light(src, 1.8, [[690, 195, 70, 45, 0.25], [880, 385, 60, 50, 0.25], [376, 304, 36, 34, 0.25], [580, 246, 30, 26, 0.25]], glow(0, 0.75, 3.1, 0.5)),
        onBanner.drops([[411, 352, 3.4]], "#8e161b", "#e78a80", drip(16, 5.5)),
      ];
    },
    "poupee-et-epingles": () => {
      const src = url("poupee-et-epingles");
      return [{ src }, onFrame.over(src, [[268, 204, 21, 21, 0.86]], tilt(-7, 6.5, "82% 70%")), onFrame.light(src, 1.7, [[124, 14, 14, 14, 0.3], [257, 44, 16, 16, 0.3], [20, 100, 16, 16, 0.3], [304, 198, 14, 10, 0.3], [60, 206, 14, 14, 0.3]], glow(0, 0.9, 3.6))];
    },
    grimoire: () => {
      const src = url("grimoire");
      return [{ src }, onPlate.over(src, [[509, 87, 13, 11, 0.8]], glance(0.9, 0.3, 6)), onPlate.light(src, 1.3, [[470, 90, 170, 80, 0.2]], glow(0, 0.7, 4.4))];
    },
  },
  effects: { "fumee-et-papillons": fumee },
} satisfies ArtModule;
