// Glisser un message vers la gauche : y répondre (comme Discord sur téléphone).
import { haptic } from "../../util/haptics";
import { vp } from "../../state/viewport.svelte";

const FAR = 56;

export function swipeReply(node: HTMLElement, reply: (messageId: string) => void) {
  let act = reply;
  let row: HTMLElement | null = null;
  let x0 = 0;
  let y0 = 0;
  let dx = 0;
  let state: "no" | "maybe" | "drag" = "no";
  const start = (e: TouchEvent) => {
    state = "no";
    const t = e.target as Element;
    if (!vp.mobile || e.touches.length > 1 || t.closest("input, textarea, video, audio, [role=slider], [data-no-swipe]")) return;
    row = t.closest<HTMLElement>("[data-message-id]");
    if (!row) return;
    for (let el: Element | null = t; el && el !== row; el = el.parentElement) if (el.scrollWidth > el.clientWidth + 4 && /auto|scroll/.test(getComputedStyle(el).overflowX)) return;
    x0 = e.touches[0].clientX;
    y0 = e.touches[0].clientY;
    dx = 0;
    state = "maybe";
  };
  const move = (e: TouchEvent) => {
    if (state === "no" || !row) return;
    const x = e.touches[0].clientX - x0;
    const y = e.touches[0].clientY - y0;
    if (state === "maybe") {
      if (Math.abs(x) < 12 && Math.abs(y) < 12) return;
      if (x > 0 || Math.abs(x) < Math.abs(y) * 1.5) return void (state = "no");
      state = "drag";
      row.style.transition = "none";
    }
    e.preventDefault();
    const was = dx;
    dx = Math.max(-FAR - 24, Math.min(0, x));
    if (was > -FAR && dx <= -FAR) haptic("repondre");
    row.style.transform = `translateX(${dx}px)`;
  };
  const end = () => {
    if (state !== "drag" || !row) return void (state = "no");
    state = "no";
    const el = row;
    el.style.transition = "transform 180ms cubic-bezier(0.2, 0, 0, 1)";
    el.style.transform = "";
    if (dx <= -FAR) act(el.dataset.messageId!);
  };
  node.addEventListener("touchstart", start, { passive: true });
  node.addEventListener("touchmove", move, { passive: false });
  node.addEventListener("touchend", end);
  node.addEventListener("touchcancel", end);
  return {
    update: (f: (messageId: string) => void) => void (act = f),
    destroy() {
      node.removeEventListener("touchstart", start);
      node.removeEventListener("touchmove", move);
      node.removeEventListener("touchend", end);
      node.removeEventListener("touchcancel", end);
    },
  };
}
