// Relais de la communauté : il ne se joint que par Tor, les deux s'activent donc ensemble.
import { core } from "../state/core.svelte";

export function acceptCommunity(): Promise<void> {
  // Rien d'autre ne change : le choix de cacher ou non l'usage de Tor reste celui de la personne.
  // Déjà une boîte ailleurs : celle-ci n'est qu'en réserve, Tor n'a pas de raison de s'allumer.
  const own = core.settings?.relays.some((r) => r.isMine && !r.community);
  return core.setSettings({ communityRelay: true, ...(own ? {} : { torEnabled: true }) });
}
