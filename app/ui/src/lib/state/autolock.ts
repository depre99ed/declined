// Verrouillage automatique : sans souris ni clavier SUR LE PC pendant N minutes, on demande au cœur de
// verrouiller. Travailler dans une autre appli ne verrouille donc pas : l'appli reste joignable en fond.
// Un appel en cours suspend le compte à rebours. Un fichier en route retarde seulement le verrouillage,
// de deux heures au plus : personne ne peut garder l'appli ouverte en envoyant un fichier au ralenti.
import { core } from "./core.svelte";
import { isPhone } from "../util/platform";

const TRANSFER_MAX = 2 * 3_600_000;

export function startAutoLock(): () => void {
  let last = Date.now();
  const touch = () => (last = Date.now());
  // Clavier virtuel : Android ne voit pas ces frappes comme des gestes sur l'appli.
  if (isPhone) document.addEventListener("input", touch, { capture: true, passive: true });
  // Au réveil de l'ordinateur, le premier tic voit l'écart réel et verrouille aussitôt.
  const timer = setInterval(async () => {
    const minutes = core.settings?.autoLockMinutes ?? 0;
    if (core.appState?.phase !== "unlocked" || !core.ready || minutes <= 0) return touch();
    if (core.call) return touch();
    // Mesure du système ; `last` couvre ce qu'elle ne voit pas (fin d'un appel, sortie de veille).
    const system = await core.backend.idleMs().catch(() => Date.now() - last);
    const idle = Math.min(system, Date.now() - last);
    const moving = core.sending > 0 || Date.now() - core.transferAt < 15_000;
    if (moving && idle < TRANSFER_MAX) return;
    if (idle >= minutes * 60_000) {
      touch();
      (isPhone ? core.backend.softLock() : core.backend.lock()).catch(() => {});
    }
  }, 5000);
  return () => {
    clearInterval(timer);
    document.removeEventListener("input", touch, { capture: true });
  };
}
