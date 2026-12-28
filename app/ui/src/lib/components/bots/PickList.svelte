<!-- Liste à choix, unique ou multiple, avec recherche si elle est longue. -->
<script lang="ts">
  import { Check, Hash, Tag } from "../../icons";
  import PartEmoji from "./PartEmoji.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import { search, type Pick } from "./picks";
  let { items, value = [], max = 1, min = 0, onpick }: { items: Pick[]; value?: string[]; max?: number; min?: number; onpick: (v: string[]) => void } = $props();
  // svelte-ignore state_referenced_locally
  let chosen = $state<string[]>([...value]);
  let q = $state("");
  const shown = $derived(search(items, q).slice(0, 100));
  function toggle(v: string) {
    if (max === 1) return onpick(chosen.includes(v) && min === 0 ? [] : [v]);
    chosen = chosen.includes(v) ? chosen.filter((x) => x !== v) : chosen.length < max ? [...chosen, v] : chosen;
  }
</script>

<div class="pick">
  {#if items.length > 8}<input class="q" bind:value={q} placeholder="Rechercher" aria-label="Rechercher" />{/if}
  <ul class="scroll-thin" role="listbox" aria-multiselectable={max > 1}>
    {#each shown as p (p.value)}
      {@const on = chosen.includes(p.value)}
      <li>
        <button type="button" role="option" aria-selected={on} class:on disabled={max > 1 && !on && chosen.length >= max} onclick={() => toggle(p.value)}>
          {#if p.avatar}<Avatar src={p.avatar} size={24} alt="" />{:else if p.emoji}<span class="emoji"><PartEmoji value={p.emoji} /></span>{:else if p.icon === "channel"}<Hash size={18} />{:else if p.icon === "role"}<span class="ic" style:color={p.color ?? undefined}><Tag size={18} /></span>{/if}
          <span class="txt"><span class="l ellipsis">{p.label}</span>{#if p.sub}<span class="s ellipsis">{p.sub}</span>{/if}</span>
          {#if on}<Check size={18} />{/if}
        </button>
      </li>
    {:else}
      <li class="none">Rien trouvé.</li>
    {/each}
  </ul>
  {#if max > 1}<div class="foot"><span>{chosen.length} sur {max}</span><Button size="sm" disabled={chosen.length < min} onclick={() => onpick(chosen)}>Valider</Button></div>{/if}
</div>

<style>
  .pick {
    width: min(320px, calc(100vw - 32px));
    padding: 8px;
  }
  .q {
    width: 100%;
    height: 36px;
    margin-bottom: 8px;
    padding: 0 10px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  ul {
    max-height: 280px;
    overflow-y: auto;
  }
  button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 40px;
    padding: 4px 8px;
    border-radius: var(--r-4);
    text-align: left;
    color: var(--text-normal);
  }
  button:hover:not(:disabled),
  .on {
    background: var(--bg-item-hover);
  }
  button:disabled {
    opacity: 0.4;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .l {
    font-size: var(--fs-14);
  }
  .s,
  .foot span,
  .none {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .none {
    padding: 8px;
  }
  .ic {
    display: flex;
  }
  .emoji {
    font-size: 18px;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 4px 0;
  }
</style>
