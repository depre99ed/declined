// Chargement des dessins (à la demande, par collection) et mise en image (une seule fois par taille).
import type { DecorationKind } from "../api/types";
import { itemById } from "./catalog";
import type { ArtModule, CollectionId, Layer } from "./types";

const MODULES: Record<CollectionId, () => Promise<ArtModule>> = {
  encre: () => import("./art/encre").then((m) => m.default),
  sousbois: () => import("./art/sousbois").then((m) => m.default),
  temps: () => import("./art/temps").then((m) => m.default),
  fonds: () => import("./art/fonds").then((m) => m.default),
  tube: () => import("./art/tube").then((m) => m.default),
  celeste: () => import("./art/celeste").then((m) => m.default),
  vepres: () => import("./art/vepres").then((m) => m.default),
  bombe: () => import("./art/bombe").then((m) => m.default),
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

async function paint(parts: { svg: string; alpha?: number }[], w: number, h: number): Promise<string> {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const ctx = c.getContext("2d")!;
  for (const p of parts) {
    const img = await decode(p.svg);
    ctx.globalAlpha = p.alpha ?? 1;
    ctx.drawImage(img, 0, 0, w, h);
  }
  const blob = await new Promise<Blob>((ok, ko) => c.toBlob((b) => (b ? ok(b) : ko(new Error("raster"))), "image/png"));
  return URL.createObjectURL(blob);
}

function cached(key: string, make: () => Promise<string>): Promise<string> {
  let p = images.get(key);
  if (!p) {
    p = make();
    p.catch(() => images.delete(key));
    images.set(key, p);
  }
  return p;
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
  return cached(`${id}|${w}`, () => paint(ls.filter((l) => !l.liveOnly).map((l) => ({ svg: l.svg, alpha: restAlpha(l) })), w, Math.round((w * sh) / sw)));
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
  const groups: { svgs: string[]; motion?: Layer["motion"] }[] = [];
  for (const l of ls) {
    const last = groups[groups.length - 1];
    if (!l.motion && last && !last.motion) last.svgs.push(l.svg);
    else groups.push({ svgs: [l.svg], motion: l.motion });
  }
  return Promise.all(groups.map(async (g, i) => ({ url: await cached(`${id}|${w}|${i}`, () => paint(g.svgs.map((svg) => ({ svg })), w, Math.round((w * sh) / sw))), motion: g.motion })));
}
