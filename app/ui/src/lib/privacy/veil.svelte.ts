// Contrôle à distance : tant qu'un logiciel de ce genre est actif, les messages restent masqués,
// sauf si la personne a choisi de les afficher pour ces logiciels-là.
import { core } from "../state/core.svelte";

class Veil {
  private accepted = $state<string[]>([]);
  readonly software = $derived((core.settings?.remoteControlAlert && core.security?.remoteControl) || []);
  readonly on = $derived(this.software.some((x) => !this.accepted.includes(x)));
  readonly names = $derived(this.software.join(", "));
  lift() {
    this.accepted = [...this.software];
  }
}
export const veil = new Veil();
