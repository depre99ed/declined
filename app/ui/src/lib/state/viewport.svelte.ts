// Téléphone ou PC ? Une seule source : la largeur (moins de 700 px), ou un téléphone tenu en paysage.
// Pose `data-mobile` sur <html>, la hauteur laissée libre par le clavier virtuel, et le geste de retour d'Android.
import { closeTop } from "./layers";
import { isPhone } from "../util/platform";

const QUERY = isPhone ? "(max-width: 699.98px), (max-height: 500px)" : "(max-width: 699.98px), (hover: none) and (pointer: coarse) and (max-height: 500px)";
const KEYBOARD_KEY = "declined.keyboard";
/** Clavier jamais vu : hauteur habituelle sur un téléphone de cette taille. */
const DEFAULT_KEYBOARD = 336;

class Viewport {
  mobile = $state(false);
  /** Hauteur utile, clavier déduit. */
  height = $state(0);
  /** Ce que le clavier prend en ce moment, même s'il est en train de se replier. */
  covered = $state(0);
  /** Le clavier virtuel est affiché. */
  keyboard = $state(false);
  /** Dernière hauteur de clavier connue : les panneaux de la zone de saisie prennent la même. */
  keyboardHeight = $state(DEFAULT_KEYBOARD);
}
export const vp = new Viewport();

let fullHeight = 0;
let fullWidth = 0;

function measure() {
  const root = document.documentElement;
  const vv = window.visualViewport;
  const height = Math.round(vv?.height ?? window.innerHeight);
  vp.height = height;
  if (window.innerWidth !== fullWidth) {
    fullWidth = window.innerWidth;
    fullHeight = 0;
  }
  fullHeight = Math.max(fullHeight, height, window.innerHeight);
  const taken = fullHeight - height;
  const typing = document.activeElement?.matches("input, textarea, [contenteditable=true]") ?? false;
  vp.covered = vp.mobile && taken > 120 ? taken : 0;
  vp.keyboard = vp.mobile && taken > 120 && typing;
  if (vp.keyboard && taken !== vp.keyboardHeight) {
    vp.keyboardHeight = taken;
    localStorage.setItem(KEYBOARD_KEY, String(taken));
  }
  root.toggleAttribute("data-keyboard", vp.keyboard);
  root.style.setProperty("--app-h", height + "px");
  // Un clavier posé PAR-DESSUS la page (elle ne rétrécit pas) : les couches fixes s'arrêtent au-dessus de lui.
  root.style.setProperty("--kb", Math.max(0, window.innerHeight - height - Math.round(vv?.offsetTop ?? 0)) + "px");
}

declare global {
  interface Window {
    /** Appelé par l'appli Android au geste de retour. `false` : rien à fermer, l'appli passe en arrière-plan. */
    __declinedBack?: () => boolean;
  }
}

/** Ce que fait le retour quand aucune feuille ni page n'est ouverte (la navigation s'y branche). */
let fallback: () => boolean = () => false;
export const onBack = (f: () => boolean) => (fallback = f);
export const goBack = (): boolean => closeTop() || fallback();

export function setupViewport() {
  const q = window.matchMedia(QUERY);
  const apply = () => {
    vp.mobile = q.matches;
    document.documentElement.toggleAttribute("data-mobile", q.matches);
    measure();
  };
  const known = Number(localStorage.getItem(KEYBOARD_KEY));
  if (known > 120 && known < 600) vp.keyboardHeight = known;
  q.addEventListener("change", apply);
  window.addEventListener("resize", measure);
  window.visualViewport?.addEventListener("resize", measure);
  window.visualViewport?.addEventListener("scroll", measure);
  document.addEventListener("focusin", () => vp.mobile && setTimeout(measure, 50));
  document.addEventListener("focusout", () => vp.mobile && setTimeout(measure, 50));
  apply();
  window.__declinedBack = goBack;
}
