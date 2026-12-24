// Couleurs de l'appli choisies par la personne : un voile en dégradé posé sur le noir. Le texte reste lisible
// par construction : l'intensité est rabaissée tant que le contraste AA (4,5) n'est pas atteint partout.
import type { ColorTheme } from "../api/types";

type Rgb = [number, number, number];
const ok = (c: unknown): c is string => typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c);
const rgb = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Rgb;
const hex = (c: Rgb) => "#" + c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
/** `top` posé sur `base` avec l'opacité `a`. */
export const over = (top: string, base: string, a: number) => {
  const [t, b] = [rgb(top), rgb(base)];
  return hex(b.map((v, i) => v + (t[i] - v) * a) as Rgb);
};
const lum = (c: string) => {
  const [r, g, b] = rgb(c).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
export const contrastOf = (a: string, b: string) => {
  const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
};

/** Textes sous un thème : un peu plus clairs que sur le noir pur, pour laisser de la place à la couleur. */
export const TEXTS = {
  "--text-muted": "#abadb6",
  "--text-faint": "#a3a5ae",
  "--channel-default": "#a3a5ae",
  "--text-placeholder": "#93959e",
  "--interactive-normal": "#b8bac2",
} as const;
/** Fonds du noir d'origine : ceux que le voile teinte. */
const BASES = { "--bg-panel": "#0a0a0c", "--bg-card": "#0a0a0c", "--bg-modal": "#0a0a0c", "--bg-elevated": "#121214", "--bg-input": "#101013", "--status-ring": "#000000" } as const;
/** Survols et sélections posés par-dessus : ils comptent aussi dans le pire cas. */
const HOVER = 0.07;
const MAX_ALPHA = 0.34;

/** Plus forte opacité du voile (au plus `wanted`) où tous les textes gardent 4,5 sur tous les fonds. */
export function safeAlpha(color: string, wanted: number): number {
  const readable = (a: number) =>
    ["#000000", ...Object.values(BASES)].every((base) => {
      const back = over("#ffffff", over(color, base, a), HOVER);
      return [TEXTS["--text-muted"], TEXTS["--text-faint"], TEXTS["--channel-default"], TEXTS["--interactive-normal"]].every((t) => contrastOf(t, back) >= 4.5);
    });
  let a = Math.min(wanted, MAX_ALPHA);
  while (a > 0 && !readable(a)) a -= 0.01;
  return Math.max(0, a);
}

export function valid(t: unknown): t is ColorTheme {
  const c = t as ColorTheme | null;
  return !!c && ok(c.from) && ok(c.to) && Number.isFinite(c.angle) && Number.isFinite(c.strength);
}

/** Variables CSS d'un thème ; null : valeurs inutilisables, on reste au noir. */
export function themeVars(t: unknown): Record<string, string> | null {
  if (!valid(t)) return null;
  const wanted = (Math.min(100, Math.max(0, t.strength)) / 100) * MAX_ALPHA;
  const [a, b] = [safeAlpha(t.from, wanted), safeAlpha(t.to, wanted)];
  const tint = (c: string, k: number) => `rgba(${rgb(c).join(",")},${k.toFixed(3)})`;
  const vars: Record<string, string> = {
    "--wash": `linear-gradient(${Math.round(t.angle) % 360}deg, ${tint(t.from, a)}, ${tint(t.to, b)}) fixed`,
    "--bg-hover": "rgba(255,255,255,0.05)",
    "--bg-selected": "rgba(255,255,255,0.07)",
    "--bg-item-hover": "rgba(255,255,255,0.04)",
    "--line": "rgba(255,255,255,0.09)",
    "--line-soft": "rgba(255,255,255,0.07)",
    ...TEXTS,
  };
  // Fonds pleins : la moyenne des deux couleurs, un peu retenue.
  const mid = over(t.to, t.from, 0.5);
  const k = Math.min(a, b) * 0.8;
  for (const [name, base] of Object.entries(BASES)) vars[name] = over(mid, base, k);
  return vars;
}

/** Aperçu d'un thème (vignette). */
export const swatch = (t: ColorTheme) => `linear-gradient(${t.angle}deg, ${over(t.from, "#000000", 0.55)}, ${over(t.to, "#000000", 0.55)})`;

export const PRESET_THEMES: { label: string; theme: ColorTheme }[] = [
  { label: "Nuit", theme: { from: "#1f3b73", to: "#4e3a78", angle: 135, strength: 70 } },
  { label: "Forêt", theme: { from: "#2f5d34", to: "#1c5d5a", angle: 160, strength: 70 } },
  { label: "Braise", theme: { from: "#8a3b24", to: "#7b2740", angle: 135, strength: 65 } },
  { label: "Aurore", theme: { from: "#1c5d5a", to: "#5a3a8c", angle: 100, strength: 75 } },
  { label: "Sable", theme: { from: "#7a5a1c", to: "#6a3b2a", angle: 180, strength: 55 } },
  { label: "Océan", theme: { from: "#0f4c75", to: "#1c5d5a", angle: 200, strength: 75 } },
  { label: "Prune", theme: { from: "#5b2a5e", to: "#23324f", angle: 45, strength: 70 } },
  { label: "Ardoise", theme: { from: "#46505c", to: "#23272e", angle: 135, strength: 80 } },
];
