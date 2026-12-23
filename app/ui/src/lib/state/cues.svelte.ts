// Sons de l'appli remplacés par la personne : rangés chiffrés dans le coffre, gardés en mémoire tant qu'il est ouvert.
import type { CueName, CueSound } from "../api/types";
import { core } from "./core.svelte";
import { sounds } from "../call/sounds";

class Cues {
  /** Nom du fichier choisi, par son. */
  names = $state<Partial<Record<CueName, string>>>({});

  private use(list: CueSound[]) {
    sounds.setOwn(list);
    this.names = Object.fromEntries(list.map((c) => [c.cue, c.name]));
  }
  async load() {
    this.use(await core.backend.listCueSounds());
  }
  clear() {
    this.use([]);
  }
  async reset(cue: CueName) {
    await core.backend.resetCueSound({ cue });
    await this.load();
  }
}
export const cues = new Cues();
