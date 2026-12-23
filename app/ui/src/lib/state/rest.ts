// Mémoire : l'appli se fait petite quand on fait autre chose (jeu, navigateur), et reprend ses aises dès qu'on y revient.
import { core } from "./core.svelte";
import { call } from "../call/call.svelte";

const AFTER = 20_000;

export function startRest(): () => void {
  let small = false;
  let away = document.hasFocus() ? 0 : Date.now();
  const set = (on: boolean) => {
    if (on === small) return;
    small = on;
    core.backend.rest({ on }).catch(() => {});
  };
  const back = () => {
    away = 0;
    set(false);
  };
  const leave = () => (away = Date.now());
  window.addEventListener("focus", back);
  window.addEventListener("blur", leave);
  // La souris passe sur la fenêtre sans clic : on la regarde peut-être sur un deuxième écran.
  document.addEventListener("pointermove", () => (small || away) && ((away = document.hasFocus() ? 0 : Date.now()), set(false)), { passive: true });
  const t = setInterval(() => {
    // En appel aussi (mesuré : aucune coupure de son), sauf si une vidéo est affichée.
    const watching = !!call.channelId && (call.watching.size > 0 || !!call.camera);
    if (watching || core.settings?.restInBackground === false) return set(false);
    if (away && Date.now() - away > AFTER) set(true);
  }, 5000);
  return () => {
    clearInterval(t);
    window.removeEventListener("focus", back);
    window.removeEventListener("blur", leave);
  };
}
