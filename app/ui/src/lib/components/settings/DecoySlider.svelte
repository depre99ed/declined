<!-- Curseur à cinq crans des faux messages, avec la connexion utilisée par jour. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { DECOY_LEVELS } from "../../privacy/presets";
  import Slider from "../ui/Slider.svelte";
  let level = $state(core.settings!.decoyLevel);
  const saved = $derived(core.settings?.decoyLevel);
  $effect(() => {
    if (saved) level = saved;
  });
  const cur = $derived(DECOY_LEVELS[level - 1]);
</script>

<div class="decoy">
  <Slider label="Quantité de faux messages" bind:value={level} min={1} max={5} step={1} describe={(v) => `${DECOY_LEVELS[v - 1].label}, environ ${DECOY_LEVELS[v - 1].perDay} par jour`} onchange={(v) => core.setSettings({ decoyLevel: v })} />
  <div class="marks" aria-hidden="true">
    {#each DECOY_LEVELS as l, i (l.label)}<span class:on={i === level - 1}><i></i>{i === 0 || i === 4 || i === level - 1 ? l.label : ""}</span>{/each}
  </div>
  <p class="use tabular">Environ {cur.perDay} par jour, {cur.every}.</p>
</div>

<style>
  .decoy {
    max-width: 420px;
    margin-top: 12px;
  }
  /* Le bouton du curseur fait 16 px : le premier et le dernier cran sont à 8 px des bords. */
  .marks {
    position: relative;
    height: calc(28px * var(--font-scale));
    margin: 0 8px;
    font-size: var(--fs-12);
    font-weight: 500;
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
  .marks span {
    position: absolute;
    top: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    transform: translateX(-50%);
  }
  .marks span:nth-child(1) {
    left: 0;
  }
  .marks span:nth-child(2) {
    left: 25%;
  }
  .marks span:nth-child(3) {
    left: 50%;
  }
  .marks span:nth-child(4) {
    left: 75%;
  }
  .marks span:nth-child(5) {
    left: 100%;
  }
  /* Les deux bouts s'alignent sur la piste au lieu de la dépasser. */
  .marks span:first-child {
    align-items: flex-start;
    transform: translateX(-1px);
  }
  .marks span:last-child {
    align-items: flex-end;
    transform: translateX(calc(-100% + 1px));
  }
  .marks i {
    width: 2px;
    height: 6px;
    border-radius: 1px;
    background: var(--interactive-muted);
  }
  .marks .on {
    color: var(--text-normal);
  }
  .use {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
