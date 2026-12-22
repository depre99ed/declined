// Cimetière gothique : photo argentique, lune et brume.
import type { ArtModule, EffectArt } from "../types";
import { bob, glow } from "./kit";
import { drip, gallery, onBanner, onFrame, onPlate, tilt } from "./peinture";
import { atScale, band, fitCard, fog, reach } from "./toile";

const url = gallery(import.meta.glob<string>("../img/cimetiere/*.webp", { eager: true, query: "?url", import: "default" }));

/** Deux nappes de brume glissent en sens contraire ; les branches bougent à peine. */
const brume: EffectArt = {
  poster: 4,
  images: [url("brume")],
  create(w, h, [img]) {
    // La brume peinte est presque blanche : adoucie, elle laisse lire le texte qui passe dessus.
    const art = atScale((s) => {
      const all = fitCard(img, w, h, s);
      const edge = 1 - 300 / h;
      return { top: band(all, 0, edge), low: band(all, edge, 1) };
    });
    const tall = 420;
    const far = fog(w * 1.6, tall, 7, "206,212,216");
    const near = fog(w * 1.9, tall, 19, "226,230,232", 34);
    const slide = (ctx: CanvasRenderingContext2D, f: OffscreenCanvas, x: number, y: number) => {
      const o = ((x % f.width) + f.width) % f.width;
      ctx.drawImage(f, o - f.width, y);
      ctx.drawImage(f, o, y);
    };
    return (ctx, t) => {
      slide(ctx, far, t * 16, h - tall * 1.02);
      reach(ctx, art(ctx).top, (v, side) => 0.012 * (1 - v) * Math.sin(t * 0.9 + v * 5 + side));
      ctx.globalAlpha = 0.6;
      ctx.drawImage(art(ctx).low, 0, 0, w, h);
      ctx.globalAlpha = 0.4 + 0.1 * Math.sin(t * 0.5);
      slide(ctx, near, -t * 24, h - tall * 0.66);
      ctx.globalAlpha = 1;
    };
  },
};

export default {
  layers: {
    cathedrale: () => {
      const src = url("cathedrale");
      return [
        { src },
        onBanner.light(src, 1.28, [[464, 130, 170, 130, 0.25]], glow(0, 0.8, 9)),
        onBanner.mist([[260, 350, 210, 60, 0.42], [520, 372, 250, 52, 0.36], [780, 345, 210, 56, 0.34]], bob(4, 0.6, 26)),
        onBanner.mist([[350, 410, 280, 46, 0.3], [700, 400, 290, 50, 0.32]], bob(-5, 0.8, 34, 0.3)),
      ];
    },
    // Larmes noires, et la brume qui avance dans l'allée.
    ange: () => {
      const src = url("ange");
      return [{ src }, onBanner.mist([[300, 330, 190, 70, 0.34], [390, 400, 150, 50, 0.28]], bob(5, 0.6, 22)), onBanner.drops([[706, 318, 3.4]], "#08090b", "#5b626b", drip(9, 7)), onBanner.drops([[650, 330, 2.8]], "#08090b", "#5b626b", drip(6, 9, 0.5))];
    },
    "fer-forge": () => {
      const src = url("fer-forge");
      return [{ src }, onFrame.light(src, 2, [[72, 42, 50, 34, 0.2]], glow(0, 0.8, 5)), onFrame.light(src, 1.5, [[278, 255, 50, 50, 0.2], [160, 30, 40, 30, 0.1]], glow(0, 0.8, 7.5, 0.4))];
    },
    // La lune passe d'une aile à l'autre.
    "ailes-de-pierre": () => {
      const src = url("ailes-de-pierre");
      return [{ src }, onFrame.light(src, 1.45, [[40, 150, 80, 160, 0.3]], glow(0, 0.75, 8)), onFrame.light(src, 0.62, [[290, 190, 70, 130, 0.3]], glow(0, 0.75, 8))];
    },
    "lierre-et-corbeaux": () => {
      const src = url("lierre-et-corbeaux");
      return [
        ...onFrame.parts(src, [
          [[[216, 34, 24, 26, 0.8]], tilt(-9, 6, "73% 7%")],
          [[[38, 206, 17, 14, 0.8]], tilt(10, 7.5, "9.5% 68%", 0.4)],
        ]),
        onFrame.light(src, 1.7, [[262, 34, 50, 40, 0.2], [25, 240, 24, 40, 0.2]], glow(0, 0.8, 6)),
      ];
    },
    "lune-et-croix": () => {
      const src = url("lune-et-croix");
      return [{ src }, onPlate.light(src, 1.2, [[490, 62, 90, 80, 0.5]], glow(0, 0.8, 7)), onPlate.mist([[420, 132, 150, 26, 0.45], [545, 140, 90, 22, 0.4]], bob(4, 1.5, 16)), onPlate.mist([[500, 104, 130, 18, 0.26]], bob(-5, 1.5, 21, 0.4))];
    },
    "main-de-marbre": () => {
      const src = url("main-de-marbre");
      return [{ src }, onPlate.light(src, 1.25, [[430, 60, 130, 60, 0.3]], glow(0, 0.7, 6)), onPlate.mist([[400, 136, 160, 24, 0.4], [540, 142, 95, 20, 0.36]], bob(4, 1.5, 17))];
    },
    crypte: () => {
      const src = url("crypte");
      return [
        { src },
        onBanner.light(src, 1.35, [[731, 32, 120, 80, 0.2], [770, 370, 110, 60, 0.2]], glow(0, 0.85, 9)),
        onBanner.mist([[210, 292, 200, 46, 0.42], [430, 310, 230, 44, 0.36]], bob(5, 0.6, 24)),
        onBanner.mist([[560, 280, 260, 40, 0.26], [830, 268, 180, 34, 0.26]], bob(-5, 0.6, 31, 0.4)),
      ];
    },
    "couronne-mortuaire": () => {
      const src = url("couronne-mortuaire");
      return [{ src }, onFrame.light(src, 1.8, [[180, 26, 50, 24, 0.2], [26, 200, 20, 34, 0.2], [130, 284, 50, 20, 0.2], [300, 175, 18, 30, 0.2]], glow(0, 0.85, 4.6)), onFrame.drops([[63, 97, 1.9], [243, 290, 1.9]], "#9aa3ab", "#fff", drip(6, 5.5)), onFrame.drops([[311, 92, 1.9]], "#9aa3ab", "#fff", drip(9, 7, 0.5))];
    },
    "lanterne-funeraire": () => {
      const src = url("lanterne-funeraire");
      return [{ src }, onPlate.halos([[457, 92, 62]], "#eef1f2", 0.55, glow(0.15, 0.9, 1.9)), onPlate.light(src, 1.7, [[457, 125, 130, 34, 0.2], [505, 90, 40, 60, 0.1]], glow(0, 0.8, 2.7, 0.4)), onPlate.mist([[420, 128, 170, 22, 0.28], [540, 118, 92, 20, 0.26]], bob(4, 1.4, 18))];
    },
  },
  effects: { brume },
} satisfies ArtModule;
