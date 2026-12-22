// Actions du mode fantôme et des conversations cachées, partagées par les menus, les paramètres et la recherche rapide.
import type * as T from "../api/types";
import { core, errorText } from "../state/core.svelte";
import { ui, type MenuItem } from "../state/ui.svelte";
import { EyeOff, Eye } from "../icons";
import HideModal from "../components/privacy/HideModal.svelte";

export const errorCode = (e: unknown) => (e instanceof Error ? e.message : String(e));

export async function setGhost(on: boolean): Promise<boolean> {
  try {
    core.adopt(await core.backend.setGhostMode({ on }));
    return true;
  } catch (e) {
    ui.toast("error", errorText(e));
    return false;
  }
}

/** Applique un préréglage. « Fantôme » passe par le mode fantôme : le cœur garde les réglages d'avant et prévient les amis. */
export async function choosePreset(preset: T.PresetId): Promise<boolean> {
  try {
    const on = !!core.settings?.ghostMode;
    if ((preset === "ghost") !== on) core.adopt(await core.backend.setGhostMode({ on: !on }));
    core.adopt(await core.backend.applyPreset({ preset }));
    return true;
  } catch (e) {
    ui.toast("error", errorText(e));
    return false;
  }
}

export async function closeHidden() {
  try {
    await core.backend.closeHidden();
  } catch (e) {
    ui.toast("error", errorText(e));
  }
}

/** Entrées de menu d'une conversation. Fermées, elles sont les mêmes qu'il en existe ou non. */
export function hideMenu(id: T.Id, name: string, hidden: boolean): MenuItem[] {
  if (!hidden) return [{ label: "Cacher la conversation", icon: EyeOff, onclick: () => ui.openModal(HideModal, { id, name }) }];
  return [
    { label: "Ne plus cacher", icon: Eye, onclick: () => core.backend.hideConversation({ id, hidden: false }).catch((e) => ui.toast("error", errorText(e))) },
    { label: "Refermer les conversations cachées", icon: EyeOff, onclick: closeHidden },
  ];
}
