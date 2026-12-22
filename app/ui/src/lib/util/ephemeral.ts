// Messages éphémères : une seule liste de durées et un seul libellé, partout dans l'appli.
import { ui, type MenuItem } from "../state/ui.svelte";
import EphemeralCustomModal from "../components/ui/EphemeralCustomModal.svelte";

const MIN = 60;
const HOUR = 3600;
const DAY = 86400;
const WEEK = 7 * DAY;

export const EPHEMERAL_CHOICES: (number | null)[] = [null, 30, 5 * MIN, HOUR, 8 * HOUR, DAY, WEEK, 4 * WEEK];
export const EPHEMERAL_NOTE = "S'applique aux nouveaux messages seulement.";

export const UNITS = [
  { value: 1, one: "seconde", many: "secondes" },
  { value: MIN, one: "minute", many: "minutes" },
  { value: HOUR, one: "heure", many: "heures" },
  { value: DAY, one: "jour", many: "jours" },
  { value: WEEK, one: "semaine", many: "semaines" },
];

export function ephemeralLabel(seconds: number | null): string {
  if (!seconds) return "Désactivés";
  const u = [...UNITS].reverse().find((x) => seconds % x.value === 0)!;
  const n = seconds / u.value;
  return `${n} ${n > 1 ? u.many : u.one}`;
}

/** Forme courte pour la zone de saisie et l'en-tête : « 30 s », « 8 h », « 1 sem. ». */
export function ephemeralShort(seconds: number): string {
  const short: Record<number, string> = { 1: "s", [MIN]: "min", [HOUR]: "h", [DAY]: "j", [WEEK]: "sem." };
  const u = [...UNITS].reverse().find((x) => seconds % x.value === 0)!;
  return `${seconds / u.value} ${short[u.value]}`;
}

export function ephemeralMenu(current: number | null, set: (s: number | null) => void): MenuItem[] {
  const cur = current || null;
  const custom = cur !== null && !EPHEMERAL_CHOICES.includes(cur);
  return [
    ...EPHEMERAL_CHOICES.map((s): MenuItem => ({ label: ephemeralLabel(s), radio: true, checked: cur === s, onclick: () => set(s) })),
    { label: custom ? `Personnalisé : ${ephemeralLabel(cur)}` : "Personnalisé", radio: true, checked: custom, onclick: () => ui.openModal(EphemeralCustomModal, { value: cur, onpick: set }) },
  ];
}
