// Quand a-t-on le droit de bouger ? Jamais hors de l'écran, fenêtre cachée ou « animations réduites ».
const query = matchMedia("(prefers-reduced-motion: reduce)");

class MotionState {
  reduced = $state(query.matches);
  hidden = $state(document.hidden);
  constructor() {
    query.addEventListener("change", (e) => (this.reduced = e.matches));
    document.addEventListener("visibilitychange", () => (this.hidden = document.hidden));
  }
  get allowed() {
    return !this.reduced && !this.hidden;
  }
}
export const motion = new MotionState();

const seen = new WeakMap<Element, (v: boolean) => void>();
const io = new IntersectionObserver((entries) => {
  for (const e of entries) seen.get(e.target)?.(e.isIntersecting);
});
/** Suit la présence d'un élément à l'écran (un seul observateur pour toute l'appli). */
export function onScreen(el: Element, cb: (visible: boolean) => void): () => void {
  seen.set(el, cb);
  io.observe(el);
  return () => {
    io.unobserve(el);
    seen.delete(el);
  };
}

// Même idée, mais un écran et demi à l'avance : de quoi préparer une vignette avant qu'on la voie.
const close = new WeakMap<Element, () => void>();
const ahead = new IntersectionObserver(
  (entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      ahead.unobserve(e.target);
      close.get(e.target)?.();
      close.delete(e.target);
    }
  },
  // `scrollMargin` agit aussi dans une zone qui défile, contrairement à `rootMargin`.
  { rootMargin: "700px", scrollMargin: "700px" } as IntersectionObserverInit,
);
/** Prévient une seule fois, quand l'élément approche de l'écran. */
export function whenNear(el: Element, cb: () => void): () => void {
  close.set(el, cb);
  ahead.observe(el);
  return () => {
    ahead.unobserve(el);
    close.delete(el);
  };
}

/** Élément dont le survol anime la décoration : la ligne, le bouton ou le message qui la contient. */
export const hoverHost = (el: Element): Element => el.closest("[data-decor-hover]") ?? el.closest(".msg") ?? el.closest("li") ?? el.closest("button") ?? el;

// Une seule horloge pour tous les effets dessinés, à 30 images par seconde ; elle s'arrête quand personne n'écoute.
const ticking = new Set<(now: number) => void>();
let raf = 0;
let last = 0;
function loop(now: number) {
  raf = ticking.size ? requestAnimationFrame(loop) : 0;
  if (now - last < 30) return;
  last = now;
  for (const f of ticking) f(now);
}
export function tick(f: (now: number) => void): () => void {
  ticking.add(f);
  if (!raf) raf = requestAnimationFrame(loop);
  return () => ticking.delete(f);
}
