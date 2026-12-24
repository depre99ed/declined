// Carte de profil à deux couleurs. Les couleurs viennent d'une autre personne : seul « #rrggbb » passe, et elles
// sont fortement assombries sous le texte pour qu'il reste lisible quelles qu'elles soient.
const mix = (a: string, b: string, t: number) =>
  "#" + [1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - t) + parseInt(b.slice(i, i + 2), 16) * t).toString(16).padStart(2, "0")).join("");

const ok = (c: unknown): c is string => typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c);
/** Fond sombre sur lequel les couleurs sont posées, et part de couleur gardée sous le texte. */
const BASE = "#111214";
export const UNDER_TEXT = 0.16;

/** Variables CSS d'une carte à thème, ou chaîne vide. La classe `themed` (base.css) les applique. */
export function themeStyle(theme: [string, string] | undefined | null): string {
  if (!theme || !ok(theme[0]) || !ok(theme[1])) return "";
  const [a, b] = theme;
  return `--theme-a:${a};--theme-b:${b};--theme-under-a:${mix(BASE, a, UNDER_TEXT)};--theme-under-b:${mix(BASE, b, UNDER_TEXT)};`;
}
