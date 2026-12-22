// Fichier collé ou déposé : ses octets passent par le cœur (chemin « staged:… »), l'aperçu reste une URL locale.
import { core } from "../state/core.svelte";
import { aliasFile, describePath, registerFile, type LocalFile } from "./files";

/** Au-delà, ces octets rempliraient la mémoire : le bouton « Joindre » lit le fichier morceau par morceau. */
const MAX = 100 << 20;

export async function stageBrowserFile(f: File): Promise<string> {
  if (f.size > MAX) throw new Error("Ce fichier est trop lourd pour être collé. Utilise le bouton « Joindre un fichier ».");
  const name = f.name || `image.${f.type.split("/")[1] || "png"}`;
  const path = await core.backend.stageFile({ name, bytes: new Uint8Array(await f.arrayBuffer()) });
  aliasFile(path, registerFile(f), name);
  return path;
}

export async function stageFiles(files: File[]): Promise<LocalFile[]> {
  return Promise.all(files.map(async (f) => describePath(await stageBrowserFile(f))));
}
