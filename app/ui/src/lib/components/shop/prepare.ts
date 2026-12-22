// Met une image au gabarit avant l'import : fond uni retiré, trou du cadre recentré, proportions justes.
// Pensé pour les images sorties d'une IA ; une image déjà au gabarit n'est pas touchée.
import type { CustomKind } from "./templates";

const OUT: Record<CustomKind, [number, number]> = { avatar_frame: [640, 640], nameplate: [1280, 320], banner: [1440, 720], profile_effect: [680, 1200] };
const HOLE = 0.375; // rayon du trou, en part de la largeur
/** L'anneau peut mordre jusque-là sur la photo, plutôt que d'être coupé net au bord de l'image. */
const TIGHT = 0.31;

export interface Prepared {
  file: File;
  /** Ce qui a été fait, en français, pour l'afficher. */
  done: string[];
}

type Pixels = { d: Uint8ClampedArray; w: number; h: number };
const canvas = (w: number, h: number) => {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  return { c, x: c.getContext("2d", { willReadFrequently: true })! };
};

/** Couleur unie au centre (là où il ne devrait rien y avoir), ou null : déjà transparent, ou trop varié. */
function plain({ d, w, h }: Pixels): [number, number, number] | null {
  const r = Math.round(Math.min(w, h) * 0.12);
  const s = [0, 0, 0];
  const q = [0, 0, 0];
  let n = 0;
  for (let y = (h >> 1) - r; y < (h >> 1) + r; y += 2)
    for (let x = (w >> 1) - r; x < (w >> 1) + r; x += 2) {
      const i = (y * w + x) * 4;
      if (d[i + 3] < 250) return null;
      for (let k = 0; k < 3; k++) {
        s[k] += d[i + k];
        q[k] += d[i + k] ** 2;
      }
      n++;
    }
  const m = s.map((v) => v / n);
  const spread = Math.max(...q.map((v, k) => Math.sqrt(Math.max(0, v / n - m[k] ** 2))));
  return spread < 9 ? [m[0], m[1], m[2]] : null;
}

const greenish = ([r, g, b]: readonly number[]) => g - Math.max(r, b) > 80;

/** Vert d'incrustation : retiré partout, y compris entre les branches, avec le vert qui bave sur les bords. */
function dropGreen({ d }: Pixels) {
  for (let i = 0; i < d.length; i += 4) {
    const top = Math.max(d[i], d[i + 2]);
    const k = Math.min(1, Math.max(0, (d[i + 1] - top - 25) / 95));
    if (k > 0) d[i + 3] = Math.round(d[i + 3] * (1 - k));
    if (d[i + 1] > top + 6) d[i + 1] = top + 6;
  }
}

/** Autre fond uni (blanc, noir, gris) : retiré de proche en proche depuis le centre et les bords, jamais dans le dessin. */
function dropPlain({ d, w, h }: Pixels, [r, g, b]: [number, number, number]) {
  const seen = new Uint8Array(w * h);
  const far = (p: number) => Math.hypot(d[p * 4] - r, d[p * 4 + 1] - g, d[p * 4 + 2] - b);
  const todo: number[] = [(h >> 1) * w + (w >> 1)];
  for (let x = 0; x < w; x++) todo.push(x, (h - 1) * w + x);
  for (let y = 0; y < h; y++) todo.push(y * w, y * w + w - 1);
  while (todo.length) {
    const p = todo.pop()!;
    if (seen[p]) continue;
    const f = far(p);
    if (f > 60) continue;
    seen[p] = 1;
    d[p * 4 + 3] = f < 24 ? 0 : Math.round((d[p * 4 + 3] * (f - 24)) / 36);
    if (f >= 24) continue; // bord adouci : on n'entre pas plus loin
    const x = p % w;
    if (x > 0) todo.push(p - 1);
    if (x < w - 1) todo.push(p + 1);
    if (p >= w) todo.push(p - w);
    if (p < w * (h - 1)) todo.push(p + w);
  }
}

type Hole = { x: number; y: number; r: number };

/** Trou d'un cadre : centre et rayon, en part de la largeur. Null s'il n'y en a pas de crédible. */
function hole(p: Pixels): Hole | null {
  return closed(p) ?? open(p);
}

/** Anneau fermé : la zone vide qui contient le centre de l'image, sans jamais toucher ses bords. */
function closed({ d, w, h }: Pixels): Hole | null {
  const k = Math.max(1, Math.ceil(w / 320)); // une case sur k suffit
  const [W, H] = [Math.floor(w / k), Math.floor(h / k)];
  const free = (x: number, y: number) => d[(y * k * w + x * k) * 4 + 3] < 90;
  const seen = new Uint8Array(W * H);
  const todo = [(H >> 1) * W + (W >> 1)];
  let [n, sx, sy] = [0, 0, 0];
  while (todo.length) {
    const q = todo.pop()!;
    const [x, y] = [q % W, Math.floor(q / W)];
    if (seen[q] || !free(x, y)) continue;
    if (x === 0 || y === 0 || x === W - 1 || y === H - 1) return null;
    seen[q] = 1;
    n++;
    sx += x;
    sy += y;
    todo.push(q - 1, q + 1, q - W, q + W);
  }
  const r = Math.sqrt(n / Math.PI) / W;
  return r > 0.12 ? { x: (sx / n + 0.5) / W, y: ((sy / n + 0.5) * k) / h, r } : null;
}

/** Anneau ouvert ou ajouré : ce que rencontrent des rayons partis du centre. */
function open({ d, w, h }: Pixels): Hole | null {
  const l: number[] = [];
  for (let k = 0; k < 120; k++) {
    const a = (k / 120) * Math.PI * 2;
    for (let s = 0; ; s++) {
      const [x, y] = [Math.round(w / 2 + Math.cos(a) * s), Math.round(h / 2 + Math.sin(a) * s)];
      if (x < 0 || y < 0 || x >= w || y >= h) break;
      if (d[(y * w + x) * 4 + 3] > 90) {
        l.push(s);
        break;
      }
    }
  }
  if (l.length < 60) return null;
  const r = l.sort((a, b) => a - b)[l.length >> 1] / w;
  return r > 0.15 ? { x: 0.5, y: 0.5, r } : null;
}

/** Plus grande distance du centre `x`, `y` au bord du dessin, à gauche, à droite, en haut ou en bas (en part de la largeur). */
function reach({ d, w, h }: Pixels, x: number, y: number): number {
  const count = (n: number, at: (i: number, j: number) => number, m: number) => {
    let [first, last] = [n, -1];
    for (let i = 0; i < n; i++) {
      let c = 0;
      for (let j = 0; j < m; j++) if (d[at(i, j) * 4 + 3] > 120) c++;
      if (c > 3) {
        first = Math.min(first, i);
        last = i;
      }
    }
    return [first, last + 1];
  };
  const [l, r] = count(w, (i, j) => j * w + i, h);
  const [t, b] = count(h, (i, j) => i * w + j, w);
  return Math.max(x - l / w, r / w - x, (y * h - t) / w, (b - y * h) / w);
}

/** `null` : rien à faire, l'image convient telle quelle. */
export async function prepare(file: File, kind: CustomKind): Promise<Prepared | null> {
  const img = await createImageBitmap(file);
  const [W, H] = OUT[kind];
  const done: string[] = [];
  // Travail à une taille raisonnable : assez pour la finesse, pas plus.
  const k = Math.min(1, 1600 / Math.max(img.width, img.height));
  const { c, x } = canvas(Math.max(1, Math.round(img.width * k)), Math.max(1, Math.round(img.height * k)));
  x.drawImage(img, 0, 0, c.width, c.height);
  img.close();
  const out = canvas(W, H);
  out.x.imageSmoothingQuality = "high";
  const ratio = c.width / c.height / (W / H);

  if (kind === "banner" || kind === "nameplate") {
    if (Math.abs(ratio - 1) < 0.02 && file.type !== "image/jpeg") return null;
    const s = Math.max(W / c.width, H / c.height);
    out.x.drawImage(c, (W - c.width * s) / 2, (H - c.height * s) / 2, c.width * s, c.height * s);
    if (Math.abs(ratio - 1) >= 0.02) done.push("recadrage au bon format");
  } else {
    const px = x.getImageData(0, 0, c.width, c.height);
    const p: Pixels = { d: px.data, w: c.width, h: c.height };
    const back = plain(p);
    if (back) {
      if (greenish(back)) dropGreen(p);
      else dropPlain(p, back);
      x.putImageData(px, 0, 0);
      done.push("fond retiré");
    }
    if (kind === "avatar_frame") {
      const o = hole(p);
      // Échelle qui amène le trou à la taille de la photo, sans que l'anneau sorte de l'image.
      const s = o ? Math.max(Math.min(HOLE / o.r, 0.495 / reach(p, o.x, o.y)), TIGHT / o.r) : 1;
      const side = o ? W * s : Math.min(W / c.width, H / c.height) * c.width;
      const tall = (side * c.height) / c.width;
      const [dx, dy] = o ? [W / 2 - o.x * side, H / 2 - o.y * tall] : [(W - side) / 2, (H - tall) / 2];
      out.x.drawImage(c, dx, dy, side, tall);
      if (o && (Math.abs(s - 1) > 0.03 || Math.hypot(o.x - 0.5, o.y - 0.5) > 0.015)) done.push("trou ajusté à ta photo");
    } else {
      // Le décor vit sur les bords : on resserre un peu plutôt que de les couper.
      if (ratio > 0.8 && ratio < 1.3) out.x.drawImage(c, 0, 0, W, H);
      else {
        const s = Math.max(W / c.width, H / c.height);
        out.x.drawImage(c, (W - c.width * s) / 2, H - c.height * s, c.width * s, c.height * s);
      }
      if (Math.abs(ratio - 1) >= 0.02) done.push("bon format");
    }
    if (!done.length) return null;
  }
  const blob = await new Promise<Blob | null>((ok) => out.c.toBlob(ok, "image/webp", 0.93));
  if (!blob) return null;
  return { file: new File([blob], file.name.replace(/\.[^.]+$/, "") + ".webp", { type: "image/webp" }), done };
}
