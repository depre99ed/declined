// Chargement des dessins (à la demande, par collection) et mise en image (une seule fois par taille).
import type { DecorationKind } from "../api/types";
import { itemById } from "./catalog";
import type { ArtModule, CollectionId, Layer } from "./types";

const MODULES: Record<CollectionId, () => Promise<ArtModule>> = {
  asile: () => import("./art/asile").then((m) => m.default),
  rituel: () => import("./art/rituel").then((m) => m.default),
  satanique: () => import("./art/satanique").then((m) => m.default),
  cimetiere: () => import("./art/cimetiere").then((m) => m.default),
  video: () => import("./art/video").then((m) => m.default),
  foret: () => import("./art/foret").then((m) => m.default),
  machine: () => import("./art/machine").then((m) => m.default),
};

/** Taille de dessin de chaque genre (gabarits donnés aux créateurs). */
export const SIZE: Record<Exclude<DecorationKind, "name_style">, [number, number]> = {
  avatar_frame: [320, 320],
  nameplate: [640, 160],
  banner: [1024, 512],
  profile_effect: [680, 1200],
};
/** Le cadre dépasse de l'avatar : 320 px de dessin pour un trou de 240 px. */
export const FRAME_RATIO = 320 / 240;

const layersOf = new Map<string, Promise<Layer[]>>();
const images = new Map<string, Promise<string>>();

export async function loadModule(id: string): Promise<ArtModule | null> {
  const item = itemById(id);
  return item ? MODULES[item.collection]() : null;
}

function layers(id: string): Promise<Layer[]> {
  let p = layersOf.get(id);
  if (!p) {
    p = loadModule(id).then((m) => m?.layers[id]?.() ?? []);
    layersOf.set(id, p);
  }
  return p;
}

/** Largeurs de rendu, en pixels réels : peu de paliers pour partager les images. */
const STEPS = [64, 128, 320, 640, 1024, 1440];
export function bucket(cssWidth: number): number {
  const px = cssWidth * Math.min(2, globalThis.devicePixelRatio || 1);
  return STEPS.find((s) => s >= px * 0.95) ?? STEPS[STEPS.length - 1];
}

// Images livrées avec l'appli : partagées entre les tailles et les calques, puis rendues au système. Gardées, la visite
// d'une seule page de boutique occupait 100 Mo pour toujours.
const files = new Map<string, Promise<HTMLImageElement>>();
const FILE_LIFE = 8_000;
const fileTimers = new Map<string, ReturnType<typeof setTimeout>>();
export function loadFile(src: string): Promise<HTMLImageElement> {
  clearTimeout(fileTimers.get(src));
  fileTimers.set(
    src,
    setTimeout(() => {
      files.delete(src);
      fileTimers.delete(src);
    }, FILE_LIFE),
  );
  let p = files.get(src);
  if (!p) {
    const img = new Image();
    img.src = src;
    p = img.decode().then(() => img);
    p.catch(() => files.delete(src));
    files.set(src, p);
  }
  return p;
}

async function decode(svg: string): Promise<HTMLImageElement> {
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  const img = new Image();
  img.src = url;
  try {
    await img.decode();
  } finally {
    // L'image décodée garde son contenu ; l'adresse ne sert plus.
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  return img;
}

type Part = Pick<Layer, "svg" | "src" | "filter" | "mask"> & { alpha?: number };

const surface = (w: number, h: number): CanvasRenderingContext2D => {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const ctx = c.getContext("2d")!;
  ctx.imageSmoothingQuality = "high";
  return ctx;
};

/** Image retouchée puis découpée, à la taille voulue. */
async function cut(p: Part, img: HTMLImageElement, w: number, h: number): Promise<CanvasImageSource> {
  const x = surface(w, h);
  x.filter = p.filter ?? "none";
  x.drawImage(img, 0, 0, w, h);
  x.filter = "none";
  if (p.mask) {
    x.globalCompositeOperation = "destination-in";
    x.drawImage(await decode(p.mask), 0, 0, w, h);
  }
  return x.canvas;
}

// Deux compositions à la fois : toutes ensemble, une page de boutique décodait 40 peintures d'un coup, et le moteur
// d'affichage ne rend jamais tout ce qu'un pic lui a fait prendre.
let painting = 0;
const queue: (() => void)[] = [];
async function paint(parts: Part[], w: number, h: number): Promise<string> {
  if (painting >= 2) await new Promise<void>((r) => queue.push(r));
  painting++;
  try {
    return await compose(parts, w, h);
  } finally {
    painting--;
    queue.shift()?.();
  }
}

async function compose(parts: Part[], w: number, h: number): Promise<string> {
  // Image seule, demandée presque à sa taille : inutile de la recopier.
  const only = parts.length === 1 ? parts[0] : null;
  if (only?.src && !only.filter && !only.mask && (only.alpha ?? 1) === 1) {
    const img = await loadFile(only.src);
    if (w >= img.naturalWidth * 0.7) return only.src;
  }
  const ctx = surface(w, h);
  for (const p of parts) {
    const img = p.src ? await loadFile(p.src) : await decode(p.svg!);
    ctx.globalAlpha = p.alpha ?? 1;
    ctx.drawImage(p.filter || p.mask ? await cut(p, img, w, h) : img, 0, 0, w, h);
  }
  // Une peinture en PNG pèserait dix fois plus en mémoire ; le trait reste en PNG, sans perte.
  const type = parts.some((p) => p.src) ? "image/webp" : "image/png";
  const blob = await new Promise<Blob>((ok, ko) => ctx.canvas.toBlob((b) => (b ? ok(b) : ko(new Error("raster"))), type, 0.92));
  return URL.createObjectURL(blob);
}

function cached(key: string, make: () => Promise<string>): Promise<string> {
  let p = images.get(key);
  if (!p) {
    p = make();
    p.then(
      (url) => {
        keyOf.set(url, key);
        settle(url);
      },
      () => images.delete(key),
    );
    images.set(key, p);
  }
  return p;
}

// Une image composée reste tant qu'un composant la montre, puis encore un peu : revenir en arrière est immédiat.
const IMAGE_LIFE = 20_000;
const keyOf = new Map<string, string>();
const holders = new Map<string, number>();
function settle(url: string) {
  setTimeout(() => {
    const key = keyOf.get(url);
    if (!key || holders.get(url)) return;
    keyOf.delete(url);
    images.delete(key);
    if (url.startsWith("blob:")) URL.revokeObjectURL(url);
  }, IMAGE_LIFE);
}
/** « Je montre ces images » ; rend de quoi dire « je ne les montre plus ». */
export function hold(urls: string[]): () => void {
  for (const u of urls) holders.set(u, (holders.get(u) ?? 0) + 1);
  return () => {
    for (const u of urls) {
      const n = (holders.get(u) ?? 1) - 1;
      if (n) holders.set(u, n);
      else {
        holders.delete(u);
        settle(u);
      }
    }
  };
}

/** Opacité au repos d'un calque qui scintille : à mi-course. */
const restAlpha = (l: Layer): number => {
  const o = l.motion?.alternate ? l.motion.frames.map((f) => f.opacity) : [];
  return typeof o[0] === "number" && typeof o[1] === "number" ? (o[0] + o[1]) / 2 : 1;
};

/** Version fixe : tous les calques en une seule image. */
export async function stillImage(id: string, cssWidth: number): Promise<string | null> {
  const item = itemById(id);
  if (!item || item.kind === "name_style" || item.kind === "profile_effect") return null;
  const w = bucket(cssWidth);
  const [sw, sh] = SIZE[item.kind];
  const ls = await layers(id);
  if (!ls.length) return null;
  return cached(`${id}|${w}`, () => paint(ls.filter((l) => !l.liveOnly).map((l) => ({ ...l, alpha: restAlpha(l) })), w, Math.round((w * sh) / sw)));
}

export interface LiveLayer {
  url: string;
  motion?: Layer["motion"];
}

/** Version animée : calques séparés ; les calques fixes voisins sont fusionnés. Null si le dessin ne bouge pas. */
export async function liveLayers(id: string, cssWidth: number): Promise<LiveLayer[] | null> {
  const item = itemById(id);
  if (!item || item.kind === "name_style" || item.kind === "profile_effect") return null;
  const ls = await layers(id);
  if (!ls.some((l) => l.motion)) return null;
  const w = bucket(cssWidth);
  const [sw, sh] = SIZE[item.kind];
  const groups: { parts: Layer[]; motion?: Layer["motion"] }[] = [];
  for (const l of ls) {
    const last = groups[groups.length - 1];
    if (!l.motion && last && !last.motion) last.parts.push(l);
    else groups.push({ parts: [l], motion: l.motion });
  }
  return Promise.all(groups.map(async (g, i) => ({ url: await cached(`${id}|${w}|${i}`, () => paint(g.parts, w, Math.round((w * sh) / sw))), motion: g.motion })));
}
