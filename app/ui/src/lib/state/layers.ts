// Pile des couches plein écran et fenêtres modales : Échap ne ferme que celle du dessus.
const stack: (() => void)[] = [];
let listening = false;

function onKey(e: KeyboardEvent) {
  if (e.key !== "Escape" || e.defaultPrevented || !stack.length) return;
  // Un menu contextuel ouvert au-dessus gère lui-même Échap.
  if (document.querySelector("[data-menu-layer]")) return;
  e.preventDefault();
  stack[stack.length - 1]();
}

/** À appeler dans un $effect : renvoie la fonction de retrait. */
export function pushLayer(onEscape: () => void): () => void {
  if (!listening) {
    window.addEventListener("keydown", onKey);
    listening = true;
  }
  stack.push(onEscape);
  return () => {
    const i = stack.lastIndexOf(onEscape);
    if (i >= 0) stack.splice(i, 1);
  };
}

/** Geste de retour du téléphone : ferme la couche du dessus. `false` : il n'y en a pas. */
export function closeTop(): boolean {
  if (!stack.length) return false;
  stack[stack.length - 1]();
  return true;
}
