// Mouvements du mobile : une feuille monte du bas, une page glisse de la droite. Coupés avec les animations.
import { prefersReducedMotion } from "svelte/motion";
import { motion } from "../decor/motion.svelte";

export const duration = (ms = 220) => (prefersReducedMotion.current || motion.off ? 0 : ms);
const ease = (t: number) => 1 - (1 - t) ** 3;

/** Part de l'endroit où le doigt l'a laissée (`--drag`). */
export function sheet(node: HTMLElement, { ms = 220 } = {}) {
  const from = parseFloat(node.style.getPropertyValue("--drag")) || 0;
  return { duration: duration(ms), easing: ease, css: (t: number, u: number) => `transform: translateY(calc(${from * t}px + ${u * 100}%))` };
}
export function page(_: HTMLElement, { ms = 220 } = {}) {
  return { duration: duration(ms), easing: ease, css: (_t: number, u: number) => `transform: translateX(${u * 100}%)` };
}
export function veil(_: HTMLElement, { ms = 200 } = {}) {
  return { duration: duration(ms), css: (t: number) => `opacity: ${t}` };
}
