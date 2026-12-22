// Vidéo maudite : bande VHS et caméra de surveillance.
import type { ArtModule, EffectArt } from "../types";
import { glow, noise1, rng, smooth } from "./kit";
import { blink, gallery, glance, jitter, onBanner, onFrame, onPlate, slip, swell } from "./peinture";
import { atScale, fitCard, shear } from "./toile";

const url = gallery(import.meta.glob<string>("../img/video/*.webp", { eager: true, query: "?url", import: "default" }));

/** Grain de bande : traits horizontaux courts, clairs et sombres (luminosité moyenne constante, rien ne clignote). */
function grain(seed: number): OffscreenCanvas {
  const c = new OffscreenCanvas(160, 120);
  const x = c.getContext("2d")!;
  const R = rng(seed);
  for (let i = 0; i < 620; i++) {
    const v = R.i(40, 235);
    x.fillStyle = `rgba(${v},${v + 4},${v + 8},${R.r(0.25, 0.8).toFixed(2)})`;
    x.fillRect(R.i(-6, 160), R.i(0, 119), R.i(2, 16), 1);
  }
  return c;
}

const PERIOD = 6.5;
/** Les mèches se balancent, le grain court sur les bords, l'image décroche un instant toutes les six secondes. */
const neige: EffectArt = {
  poster: 2,
  images: [url("neige")],
  create(w, h, [img]) {
    const art = atScale((s) => fitCard(img, w, h, s));
    const grains = [1, 2, 3, 4].map(grain);
    const jag = noise1(88);
    return (ctx, t) => {
      const u = t % PERIOD;
      const turn = Math.floor(t / PERIOD);
      const tear = u > PERIOD - 0.3 ? 1 : 0;
      const at = 0.2 + 0.55 * jag(turn * 3.7);
      shear(ctx, art(ctx), (v) => 7 * Math.sin(t * 0.8 + v * 3) * smooth(0.04, 0.4, v) * (1 - smooth(0.5, 0.72, v)) + (tear && Math.abs(v - at) < 0.07 ? 34 * (jag(v * 60 + turn * 9) - 0.5) + 14 : 0));
      const g = grains[Math.floor(t * 9) % 4];
      // Barre de repérage : remonte lentement la carte, visible surtout sur les bords.
      const y = h * (1.1 - ((t / 11) % 1) * 1.2);
      ctx.globalAlpha = 0.34;
      ctx.drawImage(g, -6, y, 120, 46);
      ctx.drawImage(g, w - 114, y + 8, 120, 46);
      ctx.globalAlpha = 0.2;
      ctx.drawImage(g, 0, 60, 160, 6, 0, y + 20, w, 5);
      ctx.globalAlpha = 1;
    };
  },
};

export default {
  layers: {
    "camera-quatre": () => {
      const src = url("camera-quatre");
      return [{ src }, onBanner.over(src, [[831, 239, 8, 8, 0.75]], glance(0.3, 0.2, 7)), onBanner.light(src, 0.6, [[380, 90, 160, 120, 0.3]], glow(0, 0.5, 5)), onBanner.bands(src, [[58, 26], [214, 44], [402, 18]], slip(1.8, 8)), onBanner.bands(src, [[150, 12], [330, 30]], slip(-2.6, 11, 0.4), "brightness(1.2)")];
    },
    // La neige grouille sur l'écran, sa lueur tremble dans la pièce.
    salon: () => {
      const src = url("salon");
      return [
        { src },
        { src, mask: onBanner.rects([[622, 122, 238, 58], [812, 122, 50, 270], [715, 316, 146, 78], [612, 330, 34, 62]]), motion: jitter(0.45), liveOnly: true },
        onBanner.light(src, 1.35, [[600, 260, 330, 240, 0.1]], glow(0, 0.6, 1.8)),
        onBanner.halos([[938, 376, 14]], "#ff3040", 1, glow(0, 1, 2.4)),
        onBanner.bands(src, [[96, 20], [262, 34]], slip(1.6, 9, 0.3)),
      ];
    },
    // Reflets qui courent sur la bande.
    "bande-magnetique": () => {
      const src = url("bande-magnetique");
      return [{ src }, onFrame.light(src, 2, [[242, 16, 40, 26, 0.2], [20, 205, 26, 30, 0.2], [135, 270, 44, 30, 0.2]], glow(0, 0.8, 3.4)), onFrame.light(src, 2, [[292, 120, 30, 44, 0.2], [225, 262, 44, 26, 0.2], [60, 60, 50, 40, 0.2]], glow(0, 0.8, 3.4, 1)), onFrame.bands(src, [[52, 10], [226, 16]], slip(2.4, 7))];
    },
    "ecran-brise": () => {
      const src = url("ecran-brise");
      return [{ src }, onFrame.light(src, 1.9, [[272, 56, 50, 44, 0.2], [85, 272, 40, 24, 0.2], [170, 290, 40, 20, 0.2]], glow(0, 0.85, 3)), onFrame.bands(src, [[30, 14], [106, 9], [184, 14], [268, 10]], slip(3, 6, 0.2), "brightness(1.4)")];
    },
    visages: () => {
      const src = url("visages");
      return [{ src }, onFrame.light(src, 0.55, [[160, 160, 158, 158, 0.8]], glow(0, 0.5, 6)), onFrame.bands(src, [[42, 16], [92, 10], [238, 20]], slip(3.4, 6)), onFrame.bands(src, [[68, 8], [150, 14], [288, 12]], slip(-4, 9, 0.5), "brightness(1.25)")];
    },
    "signal-perdu": () => {
      const src = url("signal-perdu");
      return [{ src }, onPlate.light(src, 0.6, [[460, 80, 180, 120, 0.4]], glow(0, 0.6, 4)), onPlate.bands(src, [[34, 18], [84, 12], [118, 22]], slip(4, 5.5)), onPlate.bands(src, [[54, 10], [100, 14]], slip(-6, 8, 0.4), "brightness(1.4)")];
    },
    // Quelqu'un se rapproche de la porte.
    judas: () => {
      const src = url("judas");
      const closer = { frames: [{ transform: "scale(1)" }, { transform: "scale(1.09)" }], ms: 7000, easing: "ease-in-out", alternate: true, origin: "91% 46%" };
      return [{ src }, onPlate.over(src, [[580, 72, 48, 62, 0.7]], closer), onPlate.bands(src, [[26, 8], [128, 12]], slip(1.2, 8))];
    },
    "vision-nocturne": () => {
      const src = url("vision-nocturne");
      return [
        { src },
        onBanner.halos([[549, 261, 16], [593, 261, 16]], "#f2fff6", 0.9, glow(0.2, 1, 3.4)),
        onBanner.light(src, 0.12, [[549, 261, 11, 8, 0.8], [593, 261, 11, 8, 0.8]], blink(5)),
        onBanner.light(src, 0.6, [[640, 270, 420, 280, 0.3]], glow(0, 0.6, 7)),
        onBanner.bands(src, [[90, 22], [226, 40], [380, 20]], slip(1.8, 8)),
        onBanner.bands(src, [[160, 12], [300, 28]], slip(-2.6, 11, 0.4), "brightness(1.3)"),
      ];
    },
    cassette: () => {
      const src = url("cassette");
      return [{ src }, { src, mask: onFrame.spots([[62, 59, 18, 15, 0.8]]), motion: jitter(0.5), liveOnly: true }, onFrame.over(src, [[270, 229, 9, 8, 0.8]], glance(1.2, 0.2, 5.5)), onFrame.light(src, 1.8, [[208, 14, 30, 24, 0.2], [282, 84, 34, 30, 0.2], [65, 235, 26, 40, 0.2]], glow(0, 0.8, 3.8)), onFrame.bands(src, [[206, 12], [240, 8]], slip(2, 7))];
    },
    "derriere-toi": () => {
      const src = url("derriere-toi");
      return [{ src }, onPlate.over(src, [[505, 74, 23, 50, 0.72]], swell(0.16, 13, "79% 62%")), onPlate.halos([[601, 153, 8]], "#ff3040", 1, glow(0, 1, 2.2)), onPlate.light(src, 1.7, [[395, 60, 40, 40, 0.2], [595, 8, 40, 20, 0.2]], glow(0, 0.7, 4)), onPlate.bands(src, [[30, 12], [88, 14]], slip(2.5, 7))];
    },
  },
  effects: { neige },
} satisfies ArtModule;
