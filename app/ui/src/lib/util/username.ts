// Nom de compte : mêmes règles que le cœur (2 à 32 caractères parmi a-z 0-9 . _).
export function normalizeUsername(s: string): string {
  return s
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/œ/g, "oe")
    .replace(/æ/g, "ae")
    .replace(/\s+/g, "_")
    .replace(/[^a-z0-9._]/g, "")
    .slice(0, 32);
}

export function usernameError(s: string): string | null {
  if (s.length < 2) return "Il faut au moins 2 caractères.";
  if (!/^[a-z0-9._]{2,32}$/.test(s)) return "Caractères acceptés : lettres sans accent, chiffres, point et tiret bas.";
  return null;
}

export const NAMES_HELP = "Deux personnes peuvent choisir le même nom ; le code après # vient de ta clé et te distingue.";
