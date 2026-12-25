// Info-bulle façon Discord : fond sombre, flèche, apparaît au survol et au focus clavier.
import { vp } from "../state/viewport.svelte";
import { placeNear, type Side } from "../util/position";

export type TooltipParam = string | { text: string; side?: Side; delay?: number } | null | undefined;

let tip: HTMLDivElement | null = null;

function ensureTip(): HTMLDivElement {
  if (!tip) {
    tip = document.createElement("div");
    tip.className = "declined-tooltip";
    tip.setAttribute("role", "tooltip");
    document.body.appendChild(tip);
  }
  return tip;
}

export function tooltip(node: HTMLElement, param: TooltipParam) {
  let p = param;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let shown = false;

  const norm = () => (typeof p === "string" ? { text: p, side: "top" as Side, delay: 0 } : p ? { side: "top" as Side, delay: 0, ...p } : null);

  const show = () => {
    const o = norm();
    if (!o || !o.text || vp.mobile) return; // au doigt, il n'y a pas de survol
    timer = setTimeout(() => {
      const el = ensureTip();
      el.textContent = o.text;
      el.dataset.side = o.side;
      el.style.left = "-9999px";
      el.style.top = "0px";
      el.classList.add("visible");
      const r = el.getBoundingClientRect();
      const pos = placeNear(node.getBoundingClientRect(), r.width, r.height, o.side, "center", 8);
      el.dataset.side = pos.side;
      el.style.left = `${pos.x}px`;
      el.style.top = `${pos.y}px`;
      shown = true;
    }, o.delay);
  };
  const hide = () => {
    if (timer) clearTimeout(timer);
    timer = null;
    if (shown && tip) tip.classList.remove("visible");
    shown = false;
  };

  node.addEventListener("mouseenter", show);
  node.addEventListener("mouseleave", hide);
  // Au clavier seulement : un clic donne aussi le focus, et l'info-bulle cacherait ce qui vient de s'ouvrir.
  const focus = () => node.matches(":focus-visible, :has(:focus-visible)") && show();
  node.addEventListener("focusin", focus);
  node.addEventListener("focusout", hide);
  node.addEventListener("mousedown", hide);

  return {
    update(next: TooltipParam) {
      p = next;
      const o = norm();
      if (!o) hide(); // annule aussi une info-bulle sur le point de s'afficher
      else if (shown && tip) tip.textContent = o.text;
    },
    destroy() {
      hide();
      node.removeEventListener("mouseenter", show);
      node.removeEventListener("mouseleave", hide);
      node.removeEventListener("focusin", focus);
      node.removeEventListener("focusout", hide);
      node.removeEventListener("mousedown", hide);
    },
  };
}
