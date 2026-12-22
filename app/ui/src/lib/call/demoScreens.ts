// Sources inventées pour l'interface de démonstration, hors de l'appli.
import type { ScreenSource } from "./nativeScreen";

/** Vignette dessinée : un fond, un volet et quelques lignes, pour juger la mise en page. */
function thumb(w: number, h: number, back: string, side: string, line: string) {
  const rows = [0.2, 0.32, 0.44, 0.56, 0.68].map((y, i) => `<rect x="${w * 0.32}" y="${h * y}" width="${w * (0.55 - i * 0.07)}" height="${h * 0.05}" rx="3" fill="${line}"/>`).join("");
  return `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect width="${w}" height="${h}" fill="${back}"/><rect width="${w * 0.24}" height="${h}" fill="${side}"/>${rows}</svg>`)}`;
}

export function demoScreens(): ScreenSource[] {
  const s = (id: string, kind: "screen" | "window", name: string, app: string, thumbnail: string | null, width = 1920, height = 1080): ScreenSource => ({ id, kind, name, app, width, height, thumbnail, icon: null });
  return [
    s("m:1", "screen", "Écran 1 (principal)", "", thumb(320, 180, "#20303c", "#16222b", "#4d6472")),
    s("m:2", "screen", "Écran 2", "", thumb(101, 180, "#2b2b30", "#1d1d21", "#55555e"), 1080, 1920),
    s("w:1", "window", "Notes de la soirée - Bloc-notes", "Notepad", thumb(320, 180, "#f2f2f0", "#dcdcd8", "#a8a8a2")),
    s("w:2", "window", "Lecteur de musique", "Lecteur", thumb(180, 180, "#1f1f1f", "#141414", "#4a4a4a"), 900, 900),
    s("w:3", "window", "Un document au nom vraiment très long qui doit être coupé proprement", "Editeur", thumb(280, 180, "#fafafa", "#e4e8ee", "#b4bcc8"), 1400, 900),
    s("w:4", "window", "Calculatrice", "Calculator", null, 400, 600),
  ];
}
