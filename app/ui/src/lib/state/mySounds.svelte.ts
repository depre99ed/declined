// Mes sons : rangés chiffrés dans le coffre ; la liste est gardée en mémoire tant qu'il est ouvert.
import type * as T from "../api/types";
import { core } from "./core.svelte";

export const MAX_MY_SOUNDS = 48;

class MySounds {
  list = $state.raw<T.MySound[]>([]);
  async load() {
    this.list = await core.backend.listMySounds();
  }
  clear() {
    this.list = [];
  }
  async remove(id: T.Id) {
    await core.backend.deleteMySound({ id });
    // Le cœur retire aussi le son d'entrée s'il s'agissait de celui-là.
    if (core.settings?.entranceSound === id) core.settings.entranceSound = null;
    await this.load();
  }
}
export const mySounds = new MySounds();
