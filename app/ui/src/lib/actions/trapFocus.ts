import { vp } from "../state/viewport.svelte";

/** Garde le focus clavier dans une fenêtre modale et le rend à l'élément d'origine à la fermeture. */
const FOCUSABLE = 'a[href],button:not([disabled]),input:not([disabled]),textarea:not([disabled]),select:not([disabled]),[tabindex]:not([tabindex="-1"])';

export function trapFocus(node: HTMLElement) {
  const previous = document.activeElement as HTMLElement | null;
  const first = () => node.querySelectorAll<HTMLElement>(FOCUSABLE);
  queueMicrotask(() => {
    // Téléphone : la fenêtre prend le focus elle-même, sinon le clavier s'ouvrirait sur le premier champ venu.
    const auto = node.querySelector<HTMLElement>("[data-autofocus]") ?? (vp.mobile ? node : first()[0]);
    auto?.focus({ preventScroll: vp.mobile });
    // Texte proposé d'avance : sélectionné, il se remplace en tapant.
    if (auto instanceof HTMLInputElement && "select" in auto.dataset) auto.select();
  });
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Tab") return;
    const list = Array.from(first());
    if (!list.length) return;
    const a = list[0];
    const b = list[list.length - 1];
    if (e.shiftKey && document.activeElement === a) {
      e.preventDefault();
      b.focus();
    } else if (!e.shiftKey && document.activeElement === b) {
      e.preventDefault();
      a.focus();
    }
  };
  node.addEventListener("keydown", onKey);
  return {
    destroy() {
      node.removeEventListener("keydown", onKey);
      previous?.focus?.();
    },
  };
}
