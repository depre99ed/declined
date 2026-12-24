// Choisir une image, puis la nommer : ajout à « Mes autocollants » ou à ceux d'un serveur.
import { core, errorText } from "../../state/core.svelte";
import { MAX_MY_STICKERS, myStickers } from "../../state/myStickers.svelte";
import { ui } from "../../state/ui.svelte";
import StickerNameModal from "./StickerNameModal.svelte";

async function pick(onsave: (path: string, name: string) => Promise<unknown>) {
  try {
    const [path] = await core.backend.pickFiles({ multiple: false, images: true });
    if (path) ui.openModal(StickerNameModal, { path, onsave: (name: string) => onsave(path, name) });
  } catch (e) {
    ui.toast("error", errorText(e));
  }
}

export function addMySticker() {
  if (myStickers.list.length >= MAX_MY_STICKERS) return ui.toast("warning", `${MAX_MY_STICKERS} autocollants au plus : supprimes-en un d'abord.`);
  return pick(async (path, name) => {
    await core.backend.addMySticker({ path, name });
    await myStickers.load();
  });
}

export const addServerSticker = (serverId: string) => pick((path, name) => core.backend.uploadSticker({ serverId, path, name }));
