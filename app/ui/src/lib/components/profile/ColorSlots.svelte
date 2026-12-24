<!-- Une ou plusieurs couleurs : choisir la case, puis une couleur de la palette ou la sienne. -->
<script lang="ts">
  import { PALETTE } from "../../decor/looks";
  import { Check, Pencil } from "../../icons";

  let { colors, labels, onchange }: { colors: string[]; labels?: string[]; onchange: (colors: string[]) => void } = $props();
  let slot = $state(0);
  const at = $derived(Math.min(slot, colors.length - 1));
  let free = $state<HTMLInputElement>();
  const put = (c: string) => onchange(colors.map((x, i) => (i === at ? c : x)));
  const name = (i: number) => labels?.[i] ?? (colors.length > 1 ? `Couleur ${i + 1}` : "Couleur");
</script>

{#if colors.length > 1}
  <div class="slots" role="group" aria-label="Couleur à changer">
    {#each colors as c, i (i)}
      <button type="button" class={["slot", { on: i === at }]} aria-pressed={i === at} onclick={() => (slot = i)}><span class="dot" style:background={c}></span>{name(i)}</button>
    {/each}
  </div>
{/if}
<div class="pal">
  <button type="button" class="c free" aria-label="{name(at)} : couleur libre" style:background={PALETTE.includes(colors[at]) ? "transparent" : colors[at]} onclick={() => free?.click()}><Pencil size={14} /></button>
  <input class="pick" type="color" bind:this={free} value={colors[at]} tabindex="-1" aria-hidden="true" oninput={(e) => put(e.currentTarget.value)} />
  {#each PALETTE as c (c)}
    <button type="button" class="c" aria-label="{name(at)} : {c}" aria-pressed={colors[at] === c} style:background={c} onclick={() => put(c)}>{#if colors[at] === c}<Check size={14} strokeWidth={3} />{/if}</button>
  {/each}
</div>

<style>
  .slots {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 12px;
  }
  .slot {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    padding: 4px 12px;
    border: 1px solid var(--line-button);
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .slot.on {
    border-color: var(--accent);
    color: var(--text-normal);
  }
  .dot {
    width: 14px;
    height: 14px;
    border-radius: 50%;
  }
  .pal {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .c {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-4);
    color: #111;
  }
  .free {
    border: 1px solid var(--line-button);
    color: var(--text-normal);
  }
  .pick {
    position: absolute;
    left: 0;
    bottom: 0;
    width: 32px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
</style>
