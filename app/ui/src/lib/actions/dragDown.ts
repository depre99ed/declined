import { haptic } from "../util/haptics";
/**
 * Fermer en tirant vers le bas (feuilles et panneaux du mobile). Le défilement garde la main tant que la liste sous le
 * doigt n'est pas en haut. Le déplacement est posé dans `--drag`, repris par l'animation de fermeture.
 */
export function dragDown(node: HTMLElement, options: { onclose: () => void; enabled?: boolean }) {
  let opts = options;
  let y0 = 0;
  let x0 = 0;
  let last = { y: 0, t: 0 };
  let speed = 0;
  let state: "idle" | "maybe" | "drag" | "no" = "idle";
  let scrollers: HTMLElement[] = [];

  const set = (px: number) => {
    node.style.setProperty("--drag", px + "px");
    node.style.transform = px ? `translateY(${px}px)` : "";
  };

  function start(e: TouchEvent) {
    const t = e.target as Element;
    state = "no";
    if (opts.enabled === false || e.touches.length > 1 || t.closest("input[type=range], [role=slider], [data-no-drag], canvas, video")) return;
    scrollers = [];
    for (let el: Element | null = t; el && el !== node.parentElement; el = el.parentElement)
      if (el instanceof HTMLElement && el.scrollHeight > el.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(el).overflowY)) scrollers.push(el);
    y0 = e.touches[0].clientY;
    x0 = e.touches[0].clientX;
    last = { y: y0, t: e.timeStamp };
    speed = 0;
    state = "maybe";
  }
  function move(e: TouchEvent) {
    if (state !== "maybe" && state !== "drag") return;
    const { clientX: x, clientY: y } = e.touches[0];
    if (state === "maybe") {
      const dy = y - y0;
      const dx = x - x0;
      if (Math.abs(dy) < 8 && Math.abs(dx) < 8) return;
      if (dy <= 0 || Math.abs(dx) > dy || scrollers.some((s) => s.scrollTop > 0)) return void (state = "no");
      state = "drag";
      y0 = y;
      node.style.transition = "none";
    }
    e.preventDefault();
    const dt = e.timeStamp - last.t;
    if (dt > 0) speed = (y - last.y) / dt;
    last = { y, t: e.timeStamp };
    set(Math.max(0, y - y0));
  }
  function end() {
    if (state !== "drag") return void (state = "idle");
    state = "idle";
    const moved = last.y - y0;
    haptic("feuille");
    if (moved > Math.min(160, node.offsetHeight * 0.35) || (speed > 0.5 && moved > 24)) return opts.onclose();
    node.style.transition = "transform 200ms cubic-bezier(0.2, 0, 0, 1)";
    set(0);
  }

  node.addEventListener("touchstart", start, { passive: true });
  node.addEventListener("touchmove", move, { passive: false });
  node.addEventListener("touchend", end);
  node.addEventListener("touchcancel", end);
  return {
    update(o: { onclose: () => void; enabled?: boolean }) {
      opts = o;
    },
    destroy() {
      node.removeEventListener("touchstart", start);
      node.removeEventListener("touchmove", move);
      node.removeEventListener("touchend", end);
      node.removeEventListener("touchcancel", end);
    },
  };
}
