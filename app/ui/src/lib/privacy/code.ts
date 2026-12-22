// Code des conversations cachées : assez long, et jamais le nom d'une conversation
// (dans la recherche rapide, Entrée ouvrirait cette conversation au lieu d'essayer le code).
import { quickHits } from "./quick";

export const MIN_CODE = 6;

export function hiddenCodeError(code: string): string | null {
  if (code !== code.trim()) return "Le code ne peut pas commencer ni finir par une espace.";
  if (code.length < MIN_CODE) return `Il faut au moins ${MIN_CODE} caractères.`;
  if (quickHits(code).length) return "Ce code ressemble au nom d'une conversation. Choisis-en un autre.";
  return null;
}
