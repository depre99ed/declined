<!-- À propos : version, licence, et textes des composants libres livrés avec l'appli (outils/licences.py). -->
<script lang="ts">
  import { words } from "../../util/words";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Section from "./Section.svelte";
  import Row from "./Row.svelte";
  import Button from "../ui/Button.svelte";
  import LicencesModal from "./LicencesModal.svelte";
</script>

<Section id="apropos" title="À propos">
  <Row label="Version" text="Version installée sur {words.here}.">
    {#snippet control()}<span class="v selectable">{core.appState?.version}</span>{/snippet}
  </Row>
  <Row label="Licence" text="Logiciel libre : chacun peut lire le code, le modifier et le partager, à condition de publier aussi ses changements.">
    {#snippet control()}<span class="v">AGPL-3.0</span>{/snippet}
  </Row>
  <Row label="Composants libres" text="Suppression de bruit DeepFilterNet 3 (Hendrik Schröter), police Hind, icônes Phosphor et Lucide, réseau iroh, Tor (Arti, et lyrebird de l'équipe Tor), et beaucoup d'autres.">
    {#snippet control()}<Button size="sm" variant="secondary" onclick={() => ui.openModal(LicencesModal)}>Lire les licences</Button>{/snippet}
  </Row>
</Section>

<style>
  .v {
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
</style>
