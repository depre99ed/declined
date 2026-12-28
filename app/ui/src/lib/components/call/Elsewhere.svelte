<!-- Je suis en appel sur un autre de mes appareils : le continuer ici, d'un geste. L'autre raccroche tout seul. -->
<script lang="ts">
  import { call } from "../../call/call.svelte";
  import { Smartphone } from "../../icons";
  import Button from "../ui/Button.svelte";

  const e = $derived(call.elsewhere);
</script>

{#if e}
  <div class="else" role="status" aria-label="En appel sur un autre appareil">
    <Smartphone size={20} />
    <span class="txt">
      <span class="t">En appel ailleurs</span>
      <span class="s ellipsis">{e.title}{e.state.selfMute ? ", micro coupé" : ""}</span>
    </span>
    <Button size="sm" onclick={() => call.takeOver()}>Continuer ici</Button>
  </div>
{/if}

<style>
  .else {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px;
    border-bottom: 1px solid var(--line-soft);
    color: var(--interactive-normal);
  }
  :global([data-mobile]) .else {
    margin: 0 0 16px;
    padding: 12px;
    border: 1px solid var(--line-soft);
    border-radius: var(--m-r);
    background: var(--m-tile);
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .t {
    font-size: var(--fs-14);
    font-weight: 600;
    line-height: calc(18px * var(--font-scale));
    color: var(--text-strong);
  }
  .s {
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
  }
</style>
