// Appui long = clic droit, partout. La WebView d'Android n'envoie pas toujours « contextmenu », et commence sinon une
// sélection de texte : le geste est donc reconnu ici, et celui du système est retenu.
import { haptic } from "../util/haptics";
import { vp } from "../state/viewport.svelte";

const HOLD_MS = 420;
const SLOP = 10;

export function setupLongPress() {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let at = { x: 0, y: 0 };
  let fired = false;
  let touching = false;
  let lifted: ReturnType<typeof setTimeout> | undefined;
  const cancel = () => clearTimeout(timer);
  const natural = (t: EventTarget | null) => !!(t as Element | null)?.closest?.("input, textarea, [contenteditable=true], .native-select");

  window.addEventListener(
    "touchstart",
    (e) => {
      cancel();
      fired = false;
      touching = true;
      clearTimeout(lifted);
      if (!vp.mobile || e.touches.length > 1 || natural(e.target)) return;
      const target = e.target as Element;
      at = { x: e.touches[0].clientX, y: e.touches[0].clientY };
      timer = setTimeout(() => {
        if (!target.isConnected) return;
        const ev = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: at.x, clientY: at.y, button: 2 });
        target.dispatchEvent(ev);
        if (!ev.defaultPrevented) return; // rien n'attendait un clic droit ici
        fired = true;
        haptic("appuiLong");
      }, HOLD_MS);
    },
    { passive: true, capture: true },
  );
  window.addEventListener(
    "touchmove",
    (e) => {
      const t = e.touches[0];
      if (Math.abs(t.clientX - at.x) > SLOP || Math.abs(t.clientY - at.y) > SLOP) cancel();
    },
    { passive: true, capture: true },
  );
  // Le doigt qui se lève ne doit pas en plus « cliquer » sur ce qu'il y a dessous.
  window.addEventListener(
    "touchend",
    (e) => {
      cancel();
      if (fired && e.cancelable) e.preventDefault();
      lifted = setTimeout(() => (touching = false), 400);
    },
    { passive: false, capture: true },
  );
  window.addEventListener("touchcancel", cancel, { passive: true, capture: true });
  window.addEventListener("scroll", cancel, { passive: true, capture: true });
  window.addEventListener(
    "contextmenu",
    (e) => {
      if (!vp.mobile || !e.isTrusted || !touching || natural(e.target)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    },
    true,
  );
}
