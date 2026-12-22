import type { Status } from "../api/types";

export function statusLabel(s: Status): string {
  switch (s) {
    case "online":
      return "En ligne";
    case "idle":
      return "Inactif";
    case "dnd":
      return "Ne pas déranger";
    case "invisible":
      return "Invisible";
    default:
      return "Hors ligne";
  }
}

// Statut temporaire (« Pendant 1 heure ») : le cœur ne gère pas d'échéance, l'interface la mémorise.
const KEY = "declined.statusUntil";

export function rememberStatusExpiry(until: number | null) {
  if (until) localStorage.setItem(KEY, String(until));
  else localStorage.removeItem(KEY);
}

export function statusExpiry(): number | null {
  const v = localStorage.getItem(KEY);
  return v ? Number(v) : null;
}
