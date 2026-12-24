// Pseudo composé à la main : police, effet, couleurs. Rien ne vient du réseau tel quel : le cœur n'accepte
// que des numéros bornés et des couleurs « #rrggbb » ; la police est choisie dans cette liste.
import type { NameLook } from "../api/types";

/** Polices présentes sur tout PC Windows (plus celle de l'appli). L'ordre fait le numéro : ne rien déplacer. */
export const FONTS: { label: string; family: string; size?: number; weight?: number }[] = [
  { label: "Declined", family: '"Hind", sans-serif' },
  { label: "Georgia", family: "Georgia, serif" },
  { label: "Constantia", family: "Constantia, Cambria, serif" },
  { label: "Bahnschrift", family: 'Bahnschrift, "Segoe UI", sans-serif' },
  { label: "Trebuchet", family: '"Trebuchet MS", sans-serif' },
  { label: "Manuscrite", family: '"Segoe Print", cursive', size: 0.9 },
  { label: "Comic", family: '"Comic Sans MS", cursive', size: 0.95 },
  { label: "Console", family: "Consolas, monospace" },
  { label: "Machine à écrire", family: '"Courier New", monospace' },
  { label: "Impact", family: "Impact, sans-serif", weight: 400 },
  { label: "Gabriola", family: "Gabriola, serif", size: 1.25, weight: 400 },
  { label: "Palatino", family: '"Palatino Linotype", "Book Antiqua", serif' },
  { label: "Feutre", family: '"Ink Free", "Segoe Print", cursive', size: 1.05 },
];

/** Mêmes numéros et mêmes nombres de couleurs que `declined_proto::extra::NAME_COLORS`. */
export const EFFECTS: { label: string; colors: number }[] = [
  { label: "Uni", colors: 1 },
  { label: "Dégradé", colors: 2 },
  { label: "Néon", colors: 1 },
  { label: "Toon", colors: 2 },
  { label: "Pop", colors: 2 },
  { label: "Gomme", colors: 1 },
  { label: "Prisme", colors: 5 },
];

export const PALETTE = ["#f2f3f5", "#f47067", "#f69d50", "#f5c451", "#8ddb8c", "#4fd1b5", "#6cb6ff", "#8a94ff", "#c297ff", "#f48fb1", "#ff5c5c", "#2ea043"];

export const DEFAULT_LOOK: NameLook = { font: 0, effect: 0, colors: ["#f2f3f5"] };
/** Complète ou coupe les couleurs quand l'effet change. */
export function fit(colors: string[], n: number): string[] {
  const spare = ["#6cb6ff", "#c297ff", "#f48fb1", "#f5c451", "#8ddb8c"];
  return Array.from({ length: n }, (_, i) => colors[i] ?? spare[i % spare.length]);
}

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const hex = (c: number[]) => "#" + c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
export const mix = (a: string, b: string, t: number) => {
  const [x, y] = [rgb(a), rgb(b)];
  return hex(x.map((v, i) => v + (y[i] - v) * t));
};
export function luminance(c: string): number {
  const [r, g, b] = rgb(c).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
export const contrast = (a: string, b: string) => {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
};
/** Le fond le plus clair où s'écrit un nom (survol d'une ligne, thème sombre). */
const BACK = "#2b2d31";
/** Une couleur trop sombre est éclaircie juste assez : un nom reste toujours lisible. */
export function readable(c: string): string {
  let out = c;
  for (let t = 0.1; t <= 1 && contrast(out, BACK) < 3; t += 0.1) out = mix(c, "#ffffff", t);
  return out;
}

const valid = (c: unknown): c is string => typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c);

/** Style CSS d'un pseudo ; `clip` : le remplissage est découpé par le texte. Null : valeurs inutilisables. */
export function lookCss(l: NameLook | undefined | null): { style: string; clip: boolean } | null {
  const font = l && FONTS[l.font];
  const effect = l && EFFECTS[l.effect];
  if (!l || !font || !effect || l.colors.length !== effect.colors || !l.colors.every(valid)) return null;
  const c = l.colors.map(readable);
  let css = `font-family:${font.family};font-weight:${font.weight ?? 600};`;
  if (font.size) css += `font-size:${font.size}em;`;
  let clip = false;
  const fill = (image: string) => {
    clip = true;
    css += `background-image:${image};`;
  };
  switch (l.effect) {
    case 1:
      fill(`linear-gradient(90deg,${c[0]},${c[1]})`);
      break;
    case 2:
      css += `color:${mix(c[0], "#ffffff", 0.6)};text-shadow:0 0 .12em ${c[0]},0 0 .35em ${c[0]};`;
      break;
    case 3:
      // Contour : la seconde couleur telle qu'elle a été choisie, sombre comprise.
      css += `color:${c[0]};-webkit-text-stroke:.14em ${l.colors[1]};paint-order:stroke fill;`;
      break;
    case 4:
      css += `color:${c[0]};text-shadow:.07em .07em 0 ${l.colors[1]};`;
      break;
    case 5:
      fill(`linear-gradient(180deg,${mix(c[0], "#ffffff", 0.55)} 15%,${c[0]} 55%,${readable(mix(c[0], "#000000", 0.25))})`);
      break;
    case 6:
      fill(`linear-gradient(90deg,${c.join(",")})`);
      break;
    default:
      css += `color:${c[0]};`;
  }
  return { style: css, clip };
}
