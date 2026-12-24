// Mes autocollants : rangés chiffrés dans le coffre ; la liste n'est lue qu'au besoin.
import type * as T from "../api/types";
import { core } from "./core.svelte";

export const MAX_MY_STICKERS = 60;
export const MAX_SERVER_STICKERS = 50;

class MyStickers {
  list = $state.raw<T.MySticker[]>([]);
  loaded = $state(false);
  async load() {
    this.list = await core.backend.listMyStickers();
    this.loaded = true;
  }
  clear() {
    this.list = [];
    this.loaded = false;
  }
  async remove(id: T.Id) {
    await core.backend.deleteMySticker({ id });
    await this.load();
  }
}
export const myStickers = new MyStickers();
