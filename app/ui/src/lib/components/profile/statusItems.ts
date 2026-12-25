// Choix du statut, avec sa durée.
import { vp } from "../../state/viewport.svelte";
import type { Status } from "../../api/types";
import { core } from "../../state/core.svelte";
import type { MenuItem } from "../../state/ui.svelte";
import { rememberStatusExpiry } from "../../util/status";

export function statusItems(onclose: () => void): MenuItem[] {
  function set(s: Status, minutes: number | null = null) {
    core.backend.setStatus({ status: s });
    rememberStatusExpiry(minutes ? Date.now() + minutes * 60_000 : null);
    onclose();
  }
  const durations = (s: Status): MenuItem[] => [
    { label: "Pendant 15 minutes", onclick: () => set(s, 15) },
    { label: "Pendant 1 heure", onclick: () => set(s, 60) },
    { label: "Pendant 8 heures", onclick: () => set(s, 480) },
    { label: "Pendant 24 heures", onclick: () => set(s, 1440) },
    { label: "Pendant 3 jours", onclick: () => set(s, 4320) },
    { label: "Pour toujours", onclick: () => set(s) },
  ];
  return [
    { label: "En ligne", status: "online", onclick: () => set("online") },
    { kind: "separator" },
    { label: "Inactif", status: "idle", submenu: durations("idle") },
    { label: "Ne pas déranger", status: "dnd", hint: vp.mobile ? "Tu ne recevras aucune notification." : "Tu ne recevras aucune notification sur le bureau.", submenu: durations("dnd") },
    { label: "Invisible", status: "invisible", hint: "Tu apparaîtras hors ligne, mais tu auras accès à toutes les fonctionnalités.", submenu: durations("invisible") },
  ];
}
