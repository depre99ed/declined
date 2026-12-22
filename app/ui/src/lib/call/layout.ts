// Disposition des vignettes. Mesures de la capture 5 : vignettes 16/9, 12 px entre colonnes,
// 8 px entre rangées, grille centrée. Module pur.

export const GAP_X = 12;
export const GAP_Y = 8;

/** Nombre de colonnes qui donne les plus grandes vignettes 16/9 dans la zone. */
export function gridFor(n: number, w: number, h: number): { cols: number; width: number; height: number } {
  let best = { cols: 1, width: 0, height: 0 };
  for (let cols = 1; cols <= Math.max(1, n); cols++) {
    const rows = Math.ceil(n / cols);
    const byWidth = (w - GAP_X * (cols - 1)) / cols;
    const byHeight = ((h - GAP_Y * (rows - 1)) / rows) * (16 / 9);
    const width = Math.max(96, Math.min(byWidth, byHeight));
    if (width > best.width + 0.5) best = { cols, width, height: (width * 9) / 16 };
  }
  return { cols: best.cols, width: best.width, height: best.height };
}
