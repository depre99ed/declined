// Effets peints : une image 680×1200 aux bords vivants, déformée par bandes. Tout est en pixels réels du canvas.
import { clamp, lerp, rng, TAU } from "./kit";

const canvas = (w: number, h: number) => {
  const x = new OffscreenCanvas(Math.max(1, Math.round(w)), Math.max(1, Math.round(h))).getContext("2d")!;
  x.imageSmoothingQuality = "high";
  return x;
};

/**
 * Peinture ajustée à la hauteur de la carte : le haut reste en haut, le bas reste en bas,
 * raccord fondu au milieu (le centre des dessins est vide). `s` : pixels réels par unité.
 */
export function fitCard(img: HTMLImageElement, w: number, h: number, s: number): OffscreenCanvas {
  const [W, H, full, soft] = [w * s, h * s, 1200 * s, 90 * s];
  const cutTop = Math.min(H / 2, full / 2);
  const cutLow = Math.max(H / 2, H - full / 2);
  const piece = (y: number, from: number, to: number) => {
    const x = canvas(W, H);
    x.drawImage(img, 0, y, W, full);
    const g = x.createLinearGradient(0, from, 0, to);
    g.addColorStop(0, "rgba(0,0,0,1)");
    g.addColorStop(1, "rgba(0,0,0,0)");
    x.globalCompositeOperation = "destination-in";
    x.fillStyle = g;
    x.fillRect(0, 0, W, H);
    return x.canvas;
  };
  const out = canvas(W, H);
  out.globalCompositeOperation = "lighter";
  out.drawImage(piece(0, cutTop - soft, cutTop + soft), 0, 0);
  out.drawImage(piece(H - full, cutLow + soft, cutLow - soft), 0, 0);
  return out.canvas;
}

const raw = (ctx: CanvasRenderingContext2D, body: () => void) => {
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  body();
  ctx.restore();
};

/** Étire chaque moitié depuis son bord (0,05 = 5 %) : ce qui sort des côtés s'avance sans jamais s'en détacher. */
export function reach(ctx: CanvasRenderingContext2D, src: OffscreenCanvas, e: (v: number, side: -1 | 1) => number, y0 = 0, y1 = 1, step = 6) {
  raw(ctx, () => {
    const { width: W, height: H } = src;
    const half = Math.ceil(W / 2);
    for (let y = Math.round(H * y0); y < Math.round(H * y1); y += step) {
      const k = Math.min(step, Math.round(H * y1) - y);
      const v = y / H;
      const a = half * (1 + e(v, -1));
      const b = half * (1 + e(v, 1));
      ctx.drawImage(src, 0, y, half, k, 0, y, a, k);
      ctx.drawImage(src, W - half, y, half, k, W - b, y, b, k);
    }
  });
}

/** Étire des colonnes depuis le bas : flammes, mains qui montent. `from` : début de la zone (0 à 1). */
export function rise(ctx: CanvasRenderingContext2D, src: OffscreenCanvas, from: number, e: (u: number) => number, step = 6) {
  raw(ctx, () => {
    const { width: W, height: H } = src;
    const y = Math.round(H * from);
    for (let x = 0; x < W; x += step) {
      const k = Math.min(step, W - x);
      const h = (H - y) * (1 + e(x / W));
      ctx.drawImage(src, x, y, k, H - y, x, H - h, k, h);
    }
  });
}

/** Décale des bandes entières (cheveux qui pendent, image vidéo qui décroche). `dx` en unités de la carte. */
export function shear(ctx: CanvasRenderingContext2D, src: OffscreenCanvas, dx: (v: number) => number, step = 5) {
  raw(ctx, () => {
    const { width: W, height: H } = src;
    const s = W / 680;
    for (let y = 0; y < H; y += step) {
      const k = Math.min(step, H - y);
      ctx.drawImage(src, 0, y, W, k, dx(y / H) * s, y, W, k);
    }
  });
}

/** Ne garde qu'une partie d'une peinture : `from` et `to` (0 à 1, de haut en bas) avec un bord fondu. */
export function band(src: OffscreenCanvas, from: number, to: number, soft = 0.06): OffscreenCanvas {
  const x = canvas(src.width, src.height);
  x.drawImage(src, 0, 0);
  const g = x.createLinearGradient(0, 0, 0, src.height);
  const stop = (at: number, a: number) => g.addColorStop(clamp(at), `rgba(0,0,0,${a})`);
  if (from > 0) {
    stop(from - soft, 0);
    stop(from + soft, 1);
  }
  if (to < 1) {
    stop(to - soft, 1);
    stop(to + soft, 0);
  }
  x.globalCompositeOperation = "destination-in";
  x.fillStyle = g;
  x.fillRect(0, 0, src.width, src.height);
  return x.canvas;
}

/** Nappe de brume qui boucle en largeur. */
export function fog(w: number, h: number, seed: number, color: string, count = 46): OffscreenCanvas {
  const R = rng(seed);
  const x = canvas(w, h);
  for (let i = 0; i < count; i++) {
    const r = R.r(h * 0.16, h * 0.42);
    const cx = R.r(0, w);
    const cy = lerp(r, h - r * 0.4, Math.sqrt(R()));
    for (const o of [-w, 0, w]) {
      x.save();
      x.translate(cx + o, cy);
      x.scale(2.1, 1);
      const g = x.createRadialGradient(0, 0, 0, 0, 0, r);
      g.addColorStop(0, `rgba(${color},${R.r(0.05, 0.14).toFixed(3)})`);
      g.addColorStop(1, `rgba(${color},0)`);
      x.fillStyle = g;
      x.beginPath();
      x.arc(0, 0, r, 0, TAU);
      x.fill();
      x.restore();
    }
  }
  return x.canvas;
}

/** Halo doux, prêt à poser avec `globalCompositeOperation = "lighter"`. */
export function halo(r: number, color: string): OffscreenCanvas {
  const x = canvas(r * 2, r * 2);
  const g = x.createRadialGradient(r, r, 0, r, r, r);
  g.addColorStop(0, `rgba(${color},.55)`);
  g.addColorStop(0.35, `rgba(${color},.2)`);
  g.addColorStop(1, `rgba(${color},0)`);
  x.fillStyle = g;
  x.fillRect(0, 0, r * 2, r * 2);
  return x.canvas;
}

/** Prépare quelque chose une seule fois, à l'échelle réelle du canvas (connue au premier dessin). */
export function atScale<X>(make: (s: number) => X): (ctx: CanvasRenderingContext2D) => X {
  let made: X | undefined;
  return (ctx) => (made ??= make(ctx.canvas.width / 680));
}
