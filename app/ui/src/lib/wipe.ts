// « Effacer mes messages ici » : MP, groupe ou serveur entier, avec une seule confirmation.
import { vp } from "./state/viewport.svelte";
import { words } from "./util/words";
import { core } from "./state/core.svelte";
import { ui } from "./state/ui.svelte";
import ConfirmModal from "./components/ui/ConfirmModal.svelte";

export function openWipe(spaceId: string, where: string) {
  ui.openModal(ConfirmModal, {
    title: "Effacer mes messages ici",
    text: `Tous les messages et fichiers que tu as envoyés dans ${where} seront effacés de ${words.here} et ${vp.mobile ? "des appareils" : "de ceux"} des autres : tout de suite s'ils sont connectés, sinon à leur prochaine connexion. Une appli non officielle pourrait en garder une copie. Cette action est irréversible.`,
    confirm: "Effacer mes messages",
    danger: true,
    onconfirm: async () => {
      await core.backend.wipeMyMessages({ spaceId });
      ui.toast("success", "Tes messages sont effacés ici. L'ordre d'effacement part chez les autres.");
    },
  });
}
