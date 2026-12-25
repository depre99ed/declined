// Actions du mode fantôme et des conversations cachées, partagées par les menus, les paramètres et la recherche rapide.
import { words } from "../util/words";
import type * as T from "../api/types";
import { core, errorText } from "../state/core.svelte";
import { ghost } from "../state/ghost.svelte";
import { ui, type MenuItem } from "../state/ui.svelte";
import { EyeOff, Eye } from "../icons";
import ConfirmModal from "../components/ui/ConfirmModal.svelte";
import HideModal from "../components/privacy/HideModal.svelte";

export const errorCode = (e: unknown) => (e instanceof Error ? e.message : String(e));

export async function setGhost(on: boolean): Promise<boolean> {
  if (ghost.busy) return false;
  ghost.busy = true;
  try {
    core.adopt(await core.backend.setGhostMode({ on }));
    return true;
  } catch (e) {
    ui.toast("error", errorText(e));
    return false;
  } finally {
    ghost.busy = false;
  }
}

/** Allume le mode fantôme après avoir dit ce qu'il change : certaines protections ne se rattrapent pas. */
export function askGhost(): Promise<boolean> {
  return new Promise((done) => {
    let ok = false;
    const relay = core.settings?.relays.length ? "" : " Attention : tu n'as pas de relais, et ce mode cache ton adresse. Tu ne pourras joindre personne tant que tu n'en as pas ajouté un.";
    const voice = core.settings && core.settings.voiceChange !== "off" ? " Ta voix modifiée passe en « Reportage »." : "";
    const backup = core.security?.lastBackupAt == null ? " Tu n'as pas encore de fichier de secours." : "";
    ui.openModal(ConfirmModal, {
        title: "Activer le mode fantôme",
        text: `Tout passe par Tor et par ton relais, plus lentement. Tu apparais hors ligne. Tes nouveaux messages s'effacent partout après un jour. L'appli se verrouille après 5 minutes, et 10 mots de passe faux de suite effacent tout ce qu'elle contient sur ${words.here}.${voice}${backup}${relay}`,
        confirm: "Activer",
        onconfirm: async () => void (ok = await setGhost(true)),
        ongone: () => done(ok),
    });
  });
}

/** Applique un préréglage. « Fantôme » passe par le mode fantôme : le cœur garde les réglages d'avant et prévient les amis. */
export async function choosePreset(preset: T.PresetId): Promise<boolean> {
  if (ghost.busy) return false;
  ghost.busy = true;
  try {
    const on = !!core.settings?.ghostMode;
    if ((preset === "ghost") !== on) core.adopt(await core.backend.setGhostMode({ on: !on }));
    core.adopt(await core.backend.applyPreset({ preset }));
    return true;
  } catch (e) {
    ui.toast("error", errorText(e));
    return false;
  } finally {
    ghost.busy = false;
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
