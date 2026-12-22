// Déplacer la fenêtre : toute la bande du haut, partout sauf sur ce qui se clique, même quand des paramètres ou une
// fenêtre la recouvrent. Double-clic : agrandir ou rétablir.
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

const CLICKABLE = "button,a,input,select,textarea,label,summary,[role=button],[role=link],[role=menuitem],[role=tab],[role=slider],[contenteditable=true],[tabindex]:not([tabindex='-1']),[data-menu-layer]";

/** Hauteur de la bande, celle de la barre de titre. */
const strip = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--titlebar-h")) || 32;

export function draggable(e: MouseEvent): boolean {
  return e.button === 0 && !document.fullscreenElement && e.clientY < strip() && !(e.target as Element).closest?.(CLICKABLE);
}

export function setupWindowDrag() {
  if (!isTauri()) return;
  const w = getCurrentWindow();
  let held = false;
  window.addEventListener(
    "mousedown",
    (e) => {
      held = draggable(e);
      if (!held) return;
      e.preventDefault(); // ni sélection du titre, ni perte du focus
      if (e.detail === 2) void w.toggleMaximize();
      else if (e.detail === 1) void w.startDragging();
    },
    true,
  );
  // Prendre la fenêtre par-dessus un voile ne doit pas fermer ce qui est ouvert.
  window.addEventListener(
    "click",
    (e) => {
      if (held && e.detail) e.stopPropagation(); // 0 : clavier
      held = false;
    },
    true,
  );
}
