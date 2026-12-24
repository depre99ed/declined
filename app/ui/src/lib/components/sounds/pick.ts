// Choisir un fichier son puis ouvrir l'étape d'ajout à « Mes sons ».
import { readSound } from "../../audio/importSound";
import { errorText } from "../../state/core.svelte";
import { ui } from "../../state/ui.svelte";
import { MAX_MY_SOUNDS, mySounds } from "../../state/mySounds.svelte";
import SoundModal from "../server/settings/SoundModal.svelte";

export function addMySound() {
  if (mySounds.list.length >= MAX_MY_SOUNDS) return ui.toast("warning", `${MAX_MY_SOUNDS} sons au plus : supprimes-en un d'abord.`);
  const input = document.createElement("input");
  input.type = "file";
  input.accept = "audio/*,.ogg,.opus,.mp3,.wav,.flac,.m4a";
  input.onchange = async () => {
    const file = input.files?.[0];
    if (!file) return;
    try {
      ui.openModal(SoundModal, { source: await readSound(file) });
    } catch (e) {
      ui.toast("error", e instanceof Error ? e.message : errorText(e));
    }
  };
  input.click();
}
