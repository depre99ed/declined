// Mises à jour : recherche au lancement (avant le mot de passe) puis toutes les 4 heures.
// La fenêtre ne s'ouvre qu'au lancement ; ensuite, seule la flèche verte de la barre de titre prévient.
import type * as T from "../api/types";
import { core, errorText } from "./core.svelte";

const EVERY = 4 * 3600_000;

class UpdateStore {
  info = $state<T.UpdateInfo | null>(null);
  open = $state(false);
  checking = $state(false);
  /** 0 à 1 pendant le téléchargement, sinon null. */
  progress = $state<number | null>(null);
  error = $state<string | null>(null);
  private last = 0;
  /** La fenêtre a déjà eu sa chance de s'ouvrir seule depuis le lancement. */
  private asked = false;

  get available(): string | null {
    return this.info?.version ?? null;
  }

  /** Recherche automatique ; sans effet si le réglage est coupé (décidé par la coque). */
  async auto() {
    if (this.checking || this.progress !== null || Date.now() - this.last < EVERY) return;
    this.checking = true;
    const unlocked = core.ready;
    try {
      const info = await core.backend.updateCheck({ manual: false });
      if (info.version) {
        this.info = info;
        if (!this.asked && !core.call) this.open = true;
      }
      // Avant l'ouverture du coffre, Tor n'est pas prêt : rien trouvé ne veut rien dire, on réessaiera.
      if (info.version || unlocked) {
        this.last = Date.now();
        this.asked = true;
      }
    } catch {
      this.last = Date.now() - EVERY + 15 * 60_000; // hors ligne : nouvel essai dans 15 min, sans déranger
    } finally {
      this.checking = false;
    }
  }

  async check() {
    this.checking = true;
    this.error = null;
    try {
      this.info = await core.backend.updateCheck({ manual: true });
      if (this.info.version) this.open = true;
    } catch (e) {
      this.error = errorText(e);
    } finally {
      this.checking = false;
    }
  }

  async install() {
    this.error = null;
    this.progress = 0;
    try {
      await core.backend.updateInstall({ onProgress: (v) => (this.progress = v) });
    } catch (e) {
      this.error = errorText(e);
      this.progress = null;
    }
  }
}

export const update = new UpdateStore();
