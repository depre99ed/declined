// Vibrations du téléphone : on nomme le geste, sa force est dite ici une fois pour toutes. Android suit ses propres
// réglages (retour tactile, silencieux, Ne pas déranger) ; la page suit ceux de l'appli.
import { isPhone } from "./platform";
import { core } from "../state/core.svelte";

const STRENGTH = {
  interrupteur: "leger", choix: "leger", onglet: "leger", reaction: "leger", repondre: "leger", bouton: "leger",
  appuiLong: "appui",
  envoi: "moyen", feuille: "moyen", micro: "moyen", vocal: "moyen",
  qr: "valide",
  raccrocher: "fort", erreur: "fort", motDePasse: "fort", suppression: "fort",
} as const;
export type Gesture = keyof typeof STRENGTH;

export function haptic(gesture: Gesture) {
  if (!isPhone || document.hidden || core.settings?.vibrations === false || core.me?.status === "dnd") return;
  const tauri = (window as { __TAURI_INTERNALS__?: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
  void tauri?.invoke("phone_haptic", { kind: STRENGTH[gesture] }).catch(() => {});
}

/** Ce qui se reconnaît à son rôle : interrupteurs, onglets, choix et boutons principaux. */
export function setupHaptics() {
  if (!isPhone) return;
  document.addEventListener(
    "click",
    (e) => {
      const el = (e.target as Element).closest?.("[role=switch], [role=tab], .btn.primary, .btn.success");
      if (!el || (el as HTMLButtonElement).disabled) return;
      haptic(el.matches("[role=switch]") ? "interrupteur" : el.matches("[role=tab]") ? "onglet" : "bouton");
    },
    true,
  );
  document.addEventListener("change", (e) => (e.target as Element).matches?.("input[type=radio], input[type=checkbox], select") && haptic("choix"), true);
}
