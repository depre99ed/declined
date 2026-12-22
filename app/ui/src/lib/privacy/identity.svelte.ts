// Saisie d'une identité séparée (création d'un serveur, vérification avant de rejoindre).
import type { SeparateIdentity } from "../api/types";
import { usernameError } from "../util/username";

export class IdentityDraft {
  on = $state(false);
  displayName = $state("");
  username = $state("");
  /** Nom de compte modifié à la main : il ne suit plus le nom d'affichage. */
  touched = $state(false);
  /** Validation demandée : les champs vides sont signalés. */
  shown = $state(false);
  get invalid() {
    return this.on && (!this.displayName.trim() || !!usernameError(this.username));
  }
  /** Ce qui part au cœur ; null sans identité séparée. */
  value(): SeparateIdentity | null {
    return this.on ? { displayName: this.displayName.trim(), username: this.username } : null;
  }
}
