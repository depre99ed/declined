// Registre des fichiers choisis dans le navigateur (glisser-déposer, coller, sélecteur).
// Dans Tauri, les chemins viennent du système ; ici on fabrique une URL blob qui sert de « chemin ».
import type { FileInfo } from "../api/types";

export interface LocalFile {
  path: string;
  name: string;
  size: number;
  mime: string;
  /** URL d'aperçu (images et vidéos seulement). */
  previewUrl?: string;
  /** Taille et aperçu encore demandés à la coque : ce qu'on saura à la fin. */
  ready?: Promise<LocalFile>;
}

const registry = new Map<string, LocalFile>();

export function registerFile(file: File): LocalFile {
  const url = URL.createObjectURL(file);
  const entry: LocalFile = {
    path: url,
    name: file.name || "image.png",
    size: file.size,
    mime: file.type || "application/octet-stream",
    previewUrl: file.type.startsWith("image/") || file.type.startsWith("video/") ? url : undefined,
  };
  registry.set(url, entry);
  return entry;
}

/** Associe un chemin rendu par le cœur (« staged:… ») à l'aperçu d'un fichier du navigateur. */
export function aliasFile(path: string, from: LocalFile, name: string): void {
  registry.set(path, { ...from, path, name });
}

/** Fichier connu à partir de son chemin (ou description minimale pour un chemin système). */
export function describePath(path: string): LocalFile {
  const known = registry.get(path);
  if (known) return known;
  const name = path.split(/[\\/]/).pop() ?? path;
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  const mime = /^(png|jpe?g|gif|webp|bmp)$/.test(ext)
    ? `image/${ext === "jpg" ? "jpeg" : ext}`
    : /^(mp4|webm|mov|mkv)$/.test(ext)
      ? `video/${ext}`
      : "application/octet-stream";
  return { path, name, size: 0, mime };
}

/** Fichiers choisis dans une fenêtre de Windows : la page ne peut pas les lire, le cœur les décrit. */
export async function learnFiles(paths: string[], describe: (path: string) => Promise<FileInfo>): Promise<void> {
  await Promise.all(
    paths.map((path) => {
      registry.delete(path); // choisi de nouveau : il a pu changer
      const known = describePath(path);
      const ready = describe(path)
        .then((d): LocalFile => ({ path, name: known.name, size: d.size, mime: d.mime, previewUrl: d.preview ?? undefined }))
        .catch(() => known)
        .then((f) => {
          if (registry.get(path)?.ready === ready) registry.set(path, f);
          return f;
        });
      registry.set(path, { ...known, ready });
      return ready;
    }),
  );
}

/** Formats qui peuvent contenir un lieu, une date ou un nom et que le cœur ne sait pas nettoyer
 *  (même liste que `may_hide_data` dans engine/images.rs). */
export const mayHideData = (name: string) => /\.(hei[cf]|avif|tiff?|dng|cr2|nef|arw|psd|pdf|docx?|xlsx?|pptx?|odt|mkv|avi|webm)$/i.test(name);

export function releaseFile(path: string): void {
  const f = registry.get(path);
  if (f) {
    URL.revokeObjectURL(f.previewUrl ?? path);
    registry.delete(path);
  }
}

/** Ouvre le sélecteur de fichiers du navigateur (mode démonstration). */
export function pickBrowserFiles(multiple: boolean, images?: boolean): Promise<string[]> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = multiple;
    if (images) input.accept = "image/*";
    input.onchange = () => resolve(Array.from(input.files ?? []).map((f) => registerFile(f).path));
    input.oncancel = () => resolve([]);
    input.click();
  });
}
