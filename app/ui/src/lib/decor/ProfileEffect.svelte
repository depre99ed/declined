<!-- Effet de profil d'une personne, derrière le texte de sa carte. Le parent est positionné ; son contenu est en z-index 1. -->
<script lang="ts">
  import type { ProfileStyle } from "../api/types";
  import EffectLayer from "./EffectLayer.svelte";
  import { worn } from "./style.svelte";
  /** `intro` : joue 12 s à l'ouverture puis seulement au survol (panneaux qui restent affichés). */
  let { decor, play = "always", foot = true }: { decor?: ProfileStyle | null; play?: "hover" | "always" | "never" | "intro"; /** Bouton ou champ de message en bas de la carte. */ foot?: boolean } = $props();
  const r = $derived(worn(decor, "profile_effect"));
</script>

{#if r}<span class="fx"><EffectLayer decor={r} {play} text {foot} /></span>{/if}

<style>
  .fx {
    position: absolute;
    inset: 0;
    z-index: 0;
    border-radius: inherit;
    overflow: hidden;
    pointer-events: none;
  }
</style>
