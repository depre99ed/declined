// Placement des popouts et menus contextuels (reste dans la fenêtre, se retourne si besoin).

export type Side = "top" | "bottom" | "left" | "right";
export type Align = "start" | "center" | "end";

export interface Placement {
  x: number;
  y: number;
  side: Side;
}

const MARGIN = 8;

/** Place un élément de taille (w,h) à côté d'un rectangle d'ancrage. */
export function placeNear(anchor: DOMRect, w: number, h: number, side: Side, align: Align = "start", gap = 8): Placement {
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  let s = side;
  const fits = (sd: Side) =>
    sd === "bottom"
      ? anchor.bottom + gap + h <= vh - MARGIN
      : sd === "top"
        ? anchor.top - gap - h >= MARGIN
        : sd === "right"
          ? anchor.right + gap + w <= vw - MARGIN
          : anchor.left - gap - w >= MARGIN;
  const opposite: Record<Side, Side> = { top: "bottom", bottom: "top", left: "right", right: "left" };
  if (!fits(s) && fits(opposite[s])) s = opposite[s];

  let x = 0;
  let y = 0;
  if (s === "bottom" || s === "top") {
    y = s === "bottom" ? anchor.bottom + gap : anchor.top - gap - h;
    x = align === "start" ? anchor.left : align === "end" ? anchor.right - w : anchor.left + anchor.width / 2 - w / 2;
  } else {
    x = s === "right" ? anchor.right + gap : anchor.left - gap - w;
    y = align === "start" ? anchor.top : align === "end" ? anchor.bottom - h : anchor.top + anchor.height / 2 - h / 2;
  }
  x = Math.min(Math.max(MARGIN, x), vw - w - MARGIN);
  y = Math.min(Math.max(MARGIN, y), vh - h - MARGIN);
  return { x, y, side: s };
}

/** Place un menu contextuel au point du clic (comme Discord : à droite et en dessous, sinon retourné). */
export function placeAtPoint(px: number, py: number, w: number, h: number): { x: number; y: number } {
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  let x = px;
  let y = py;
  if (x + w > vw - MARGIN) x = Math.max(MARGIN, px - w);
  if (y + h > vh - MARGIN) y = Math.max(MARGIN, vh - h - MARGIN);
  return { x, y };
}
