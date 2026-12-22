// Gabarits des décorations importées et contrôles faits avant l'envoi au cœur (qui revérifie tout).
import type { DecorationKind } from "../../api/types";

export type CustomKind = Exclude<DecorationKind, "name_style">;
export const TEMPLATES: Record<CustomKind, { w: number; h: number; hint: string }> = {
  avatar_frame: { w: 320, h: 320, hint: "320 × 320 px, trou rond de 240 px au centre, fond transparent" },
  nameplate: { w: 640, h: 160, hint: "640 × 160 px, dessin à droite : le nom s'affiche à gauche" },
  banner: { w: 1024, h: 512, hint: "1024 × 512 px, l'essentiel dans la bande du milieu (1024 × 360)" },
  profile_effect: { w: 680, h: 1200, hint: "680 × 1200 px, fond transparent, centre dégagé pour le texte" },
};
export const MAX_ANIMATED = 1024 * 1024;

export interface Checked {
  animated: boolean;
  width: number;
  height: number;
  /** Conseil sans gravité (proportions, trou opaque…). */
  advice: string | null;
}

const text = (b: Uint8Array, at: number, n: number) => String.fromCharCode(...b.subarray(at, at + n));

/** Format réel d'après les premiers octets (l'extension ne prouve rien). */
function sniff(b: Uint8Array): { ok: boolean; animated: boolean } {
  if (b[0] === 0x89 && text(b, 1, 3) === "PNG") {
    // APNG : bloc acTL avant les données d'image.
    let i = 8;
    while (i + 8 < b.length) {
      const len = ((b[i] << 24) | (b[i + 1] << 16) | (b[i + 2] << 8) | b[i + 3]) >>> 0;
      const type = text(b, i + 4, 4);
      if (type === "acTL") return { ok: true, animated: true };
      if (type === "IDAT") break;
      i += 12 + len;
    }
    return { ok: true, animated: false };
  }
  if (text(b, 0, 4) === "GIF8") {
    let frames = 0;
    for (let i = 0; i + 9 < b.length && frames < 2; i++) if (b[i] === 0x21 && b[i + 1] === 0xf9 && b[i + 2] === 4) frames++;
    return { ok: true, animated: frames > 1 };
  }
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return { ok: true, animated: false }; // JPEG
  if (text(b, 0, 4) === "RIFF" && text(b, 8, 4) === "WEBP") return { ok: true, animated: text(b, 12, 4) === "VP8X" && (b[20] & 2) !== 0 };
  return { ok: false, animated: false };
}

const mo = (n: number) => (n / 1024 / 1024).toFixed(1).replace(".", ",");

/** Vérifie un fichier ; lève une phrase française si l'image est refusée. */
export async function check(file: File, kind: CustomKind): Promise<Checked> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const { ok, animated } = sniff(bytes);
  if (!ok) throw new Error("Format non pris en charge. Choisis une image PNG, JPEG, APNG, GIF ou WebP.");
  if (animated && file.size > MAX_ANIMATED) throw new Error(`Animation trop lourde : ${mo(file.size)} Mo pour 1 Mo au maximum. Réduis sa taille ou son nombre d'images.`);
  const url = URL.createObjectURL(file);
  try {
    const img = new Image();
    img.src = url;
    try {
      await img.decode();
    } catch {
      throw new Error("Cette image est abîmée et ne peut pas être ouverte.");
    }
    const [w, h] = [img.naturalWidth, img.naturalHeight];
    return { animated, width: w, height: h, advice: advise(img, w, h, kind) };
  } finally {
    URL.revokeObjectURL(url);
  }
}

function advise(img: HTMLImageElement, w: number, h: number, kind: CustomKind): string | null {
  const t = TEMPLATES[kind];
  if (kind === "avatar_frame" || kind === "profile_effect") {
    const c = document.createElement("canvas");
    c.width = c.height = 40;
    const x = c.getContext("2d", { willReadFrequently: true })!;
    x.drawImage(img, 0, 0, 40, 40);
    const d = x.getImageData(12, 12, 16, 16).data;
    let opaque = 0;
    for (let i = 3; i < d.length; i += 4) if (d[i] > 200) opaque++;
    if (opaque > 128) return kind === "avatar_frame" ? "Le centre de l'image est opaque : ton avatar sera caché." : "Le centre de l'image est opaque : ta bannière sera cachée.";
  }
  if (Math.abs(w / h / (t.w / t.h) - 1) > 0.06) return `L'image fait ${w} × ${h} px, d'autres proportions que le gabarit : ${kind === "avatar_frame" ? "elle sera centrée" : "elle sera recadrée"}.`;
  if (w < t.w * 0.6) return `L'image fait ${w} × ${h} px : elle risque d'être floue.`;
  return null;
}
