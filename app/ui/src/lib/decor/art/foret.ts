// Forêt maudite : encre et lavis.
import type { ArtModule, EffectArt } from "../types";
import { bob, glow, sway } from "./kit";
import { blink, gallery, glance, lift, onBanner, onFrame, onPlate, swell, tilt } from "./peinture";
import { atScale, band, fitCard, reach, rise } from "./toile";

const url = gallery(import.meta.glob<string>("../img/foret/*.webp", { eager: true, query: "?url", import: "default" }));

/** Les racines gagnent du terrain depuis les bords et le bas, par lentes poussées. */
const racines: EffectArt = {
  poster: 3,
  images: [url("racines")],
  create(w, h, [img]) {
    const art = atScale((s) => {
      const all = fitCard(img, w, h, s);
      return { top: band(all, 0, 0.6), low: band(all, 0.6, 1) };
    });
    return (ctx, t) => {
      const a = art(ctx);
      reach(ctx, a.top, (v, side) => 0.03 * Math.sin(t * 0.5 + v * 6 + side) + 0.016 * Math.sin(t * 1.1 + v * 19));
      rise(ctx, a.low, 0.5, (u) => 0.022 * Math.sin(t * 0.6 + u * 9) + 0.012 * Math.sin(t * 1.3 + u * 27));
    };
  },
};

export default {
  layers: {
    lisiere: () => {
      const src = url("lisiere");
      const eyes = (list: [number, number][]) => onBanner.light(src, 0.1, list.map(([x, y]) => [x, y, 15, 8, 0.7]), blink(5, list[0][0] / 1000));
      return [
        ...onBanner.parts(src, [[[[689, 119, 15, 14, 0.85]], tilt(-13, 8, "68.4% 25.6%")]]),
        onBanner.mist([[690, 345, 110, 40, 0.3], [250, 330, 230, 70, 0.22]], bob(3, 0.6, 20)),
        eyes([[998, 25], [858, 120], [905, 210], [390, 232]]),
        eyes([[978, 80], [848, 185], [872, 185], [1003, 210], [358, 280]]),
        eyes([[922, 68], [945, 119], [910, 165], [952, 236], [400, 206], [374, 260]]),
      ];
    },
    bete: () => {
      const src = url("bete");
      return [
        { src },
        onBanner.over(src, [[548, 196, 62, 70, 0.6]], tilt(1.8, 9, "58% 28%")),
        onBanner.mist([[478, 247, 60, 12, 0.5]], lift(-7, 1, 4.2)),
        onBanner.over(src, [[725, 200, 120, 90, 0.6]], swell(0.014, 4.2, "72% 60%")),
        onBanner.mist([[330, 350, 260, 60, 0.26], [760, 380, 220, 44, 0.2]], bob(4, 0.6, 25)),
      ];
    },
    ramures: () => {
      const src = url("ramures");
      return [...onFrame.parts(src, [[[[276, 266, 42, 50, 0.84]], sway(1.8, 5.2, "83% 71%")]]), onFrame.light(src, 1.5, [[30, 60, 40, 70, 0.2], [298, 60, 26, 80, 0.2]], glow(0, 0.75, 7))];
    },
    "brindilles-et-os": () => {
      const src = url("brindilles-et-os");
      return onFrame.parts(src, [
        [[[25, 264, 19, 56, 0.88]], sway(2.4, 4.6, "8.5% 58%")],
        [[[51, 270, 13, 42, 0.86]], sway(3, 3.7, "16% 61%", 0.4)],
        [[[305, 162, 14, 38, 0.86]], sway(3.4, 4.1, "95.3% 32%", 0.2)],
      ]);
    },
    "ecorce-aux-yeux": () => {
      const src = url("ecorce-aux-yeux");
      return [{ src }, onFrame.over(src, [[261, 51, 13, 12, 0.8]], glance(1.3, 0.3, 6)), onFrame.over(src, [[86, 42, 9, 8, 0.8], [27, 188, 9, 8, 0.8]], glance(0.9, 0.2, 7.5, 0.3)), onFrame.over(src, [[295, 168, 8, 7, 0.8], [236, 285, 8, 7, 0.8]], glance(-0.8, 0.3, 5.5, 0.6))];
    },
    regards: () => {
      const src = url("regards");
      const eyes = (list: [number, number][], s: number, phase: number) => onPlate.light(src, 0, list.map(([x, y]) => [x, y, 14, 8, 0.75]), blink(s, phase));
      return [
        { src },
        onPlate.light(src, 1.5, [[492, 44, 50, 16, 0.3]], glow(0, 0.9, 4)),
        onPlate.light(src, 0, [[473, 43, 15, 12, 0.75], [511, 43, 15, 12, 0.75]], blink(7)),
        eyes([[369, 95], [542, 116], [442, 137]], 5, 0.3),
        eyes([[409, 107], [569, 90], [493, 141], [596, 151]], 6, 0.65),
      ];
    },
    totems: () => {
      const src = url("totems");
      return onPlate.parts(src, [
        [[[419, 98, 23, 48, 0.85]], sway(3, 4.4, "66% 32%")],
        [[[468, 108, 25, 62, 0.85]], sway(2, 5.3, "73% 26%", 0.3)],
        [[[514, 88, 27, 48, 0.85]], sway(3.2, 3.9, "80.3% 24%", 0.6)],
      ]);
    },
  },
  effects: { racines },
} satisfies ArtModule;
