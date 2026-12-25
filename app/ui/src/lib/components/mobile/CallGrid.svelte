<!-- Vignettes de l'appel sur téléphone : seule, un grand carré ; à deux, l'une sur l'autre ; plus, deux colonnes. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import CallTile from "../call/CallTile.svelte";
  import CinemaStage from "../call/CinemaStage.svelte";

  let w = $state(0);
  let h = $state(0);
  const GAP = 8;
  const focused = $derived(call.tiles.find((t) => t.key === call.focus));
  const rest = $derived(call.tiles.filter((t) => t.key !== call.focus));
  const n = $derived(call.tiles.length);
  const cols = $derived(n < 3 && h >= w ? 1 : Math.max(2, h < w ? Math.min(n, 3) : 2));
  const rows = $derived(Math.ceil(n / cols));
  const width = $derived(n === 1 ? Math.min(w, h) : (w - GAP * (cols - 1)) / cols);
  // Au-delà de quatre rangées, la grille défile.
  const height = $derived(Math.min(n === 1 ? width : width * (cols === 1 ? 1 : 1.15), (h - GAP * (Math.min(rows, 4) - 1)) / Math.min(rows, 4)));
</script>

<div class="stage" bind:clientWidth={w} bind:clientHeight={h}>
  {#if core.call?.film?.joined}
    <CinemaStage />
  {:else if focused && w}
    <div class="focus">
      <CallTile tile={focused} width={w} height={focused.kind === "screen" ? Math.min(h - (rest.length ? 98 : 0), Math.max(220, (w * 9) / 16)) : Math.min(w, h - (rest.length ? 98 : 0))} large />
      {#if rest.length}<div class="strip" data-no-drag>{#each rest as t (t.key)}<CallTile tile={t} width={120} height={90} />{/each}</div>{/if}
    </div>
  {:else if w}
    <div class="grid scroll" style:gap="{GAP}px">
      {#each call.tiles as t (t.key)}<CallTile tile={t} {width} {height} large={n === 1} />{/each}
    </div>
  {/if}
</div>

<style>
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .grid {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-content: safe center;
    width: 100%;
    max-height: 100%;
  }
  .focus {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }
  .strip {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .stage :global(.tile) {
    border-radius: 16px;
  }
  .stage :global(.tile:not(.small) .foot) {
    justify-content: center;
  }
</style>
