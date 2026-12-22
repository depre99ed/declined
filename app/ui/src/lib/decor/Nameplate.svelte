<!-- Plaque derrière une ligne (liste des membres, MP, zone utilisateur). Le parent est en position relative et `isolation: isolate`. -->
<script lang="ts">
  import type { ProfileStyle } from "../api/types";
  import DecorImage from "./DecorImage.svelte";
  import { worn, type Resolved } from "./style.svelte";

  let { decor, resolved, height = 42, play = "hover", onready }: { decor?: ProfileStyle | null; resolved?: Resolved | null; height?: number; play?: "hover" | "always" | "never"; onready?: (ok: boolean) => void } = $props();
  const r = $derived(resolved !== undefined ? resolved : worn(decor, "nameplate"));
  const tint = $derived(r?.type === "builtin" ? r.item.tint : undefined);
</script>

{#if r}
  <span class="plate" style:--tint={tint ?? "transparent"} style:--h="{height}px" aria-hidden="true">
    <span class="art"><DecorImage decor={r} width={height * 4} {play} fit="cover" {onready} /></span>
  </span>
{/if}

<style>
  .plate {
    position: absolute;
    z-index: -1;
    inset: 0;
    display: block;
    border-radius: inherit;
    overflow: hidden;
    pointer-events: none;
    container-type: inline-size;
    background: linear-gradient(90deg, transparent 0, var(--tint) 55%);
  }
  /* Dessin en 640×160 calé à droite, fondu vers la gauche pour laisser le nom lisible. */
  .art {
    position: absolute;
    top: 0;
    right: 0;
    height: 100%;
    width: min(100%, calc(var(--h) * 4));
    -webkit-mask-image: linear-gradient(90deg, transparent 0, #000 45%);
    mask-image: linear-gradient(90deg, transparent 0, #000 45%);
  }
  /* Liste des membres : nom et statut occupent la moitié gauche. */
  @container (max-width: 270px) {
    .art {
      -webkit-mask-image: linear-gradient(90deg, transparent 32%, #000 78%);
      mask-image: linear-gradient(90deg, transparent 32%, #000 78%);
    }
  }
  /* Ligne étroite (zone utilisateur, vignettes) : le dessin se retire davantage sous le nom. */
  @container (max-width: 220px) {
    .art {
      -webkit-mask-image: linear-gradient(90deg, transparent 62%, #000 100%);
      mask-image: linear-gradient(90deg, transparent 62%, #000 100%);
    }
  }
</style>
