<!-- Journal en mémoire (journal.rs), relu tant que la page est ouverte. -->
<script lang="ts">
  import type { JournalLine } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { copyText } from "../../util/clipboard";
  import Button from "../ui/Button.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import Row from "./Row.svelte";

  let on = $state(false);
  let lines = $state.raw<JournalLine[]>([]);
  let box = $state<HTMLDivElement>();
  async function read(set?: boolean) {
    const down = !box || box.scrollTop + box.clientHeight >= box.scrollHeight - 24;
    [on, lines] = await core.backend.journal({ on: set });
    if (down) requestAnimationFrame(() => box?.scrollTo({ top: box.scrollHeight }));
  }
  $effect(() => {
    void read().catch(() => {});
    const t = setInterval(() => void (on && read().catch(() => {})), 1500);
    return () => clearInterval(t);
  });
  const time = (n: number) => new Date(n).toLocaleTimeString("fr-FR");
  const all = () => lines.map((l) => `${new Date(l.at).toISOString()} ${l.level} ${l.from} ${l.text}`).join("\n");
</script>

<Row label="Tenir un journal" text="Il peut contenir des identifiants et des adresses, jamais tes messages. Relis-le avant de le montrer à quelqu'un.">
  {#snippet control()}<Toggle label="Tenir un journal" checked={on} onchange={(v) => void read(v)} />{/snippet}
</Row>
{#if on}
  <div class="log scroll selectable" bind:this={box} role="log" aria-label="Journal" tabindex="-1">
    {#each lines as l, i (i)}
      <div class={l.level.toLowerCase()}><span class="tabular">{time(l.at)}</span> <span class="from">{l.from.replace("declined_core::", "")}</span> {l.text}</div>
    {:else}
      <div class="from">Rien pour l'instant.</div>
    {/each}
  </div>
  <Button variant="secondary" disabled={!lines.length} onclick={() => copyText(all())}>Copier le journal</Button>
{/if}

<style>
  .log {
    height: 280px;
    margin: 16px 0;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--r-8);
    font-family: var(--font-mono, monospace);
    font-size: var(--fs-12);
    line-height: calc(18px * var(--font-scale));
    overflow-wrap: anywhere;
  }
  .from {
    color: var(--interactive-normal);
  }
  .error {
    color: var(--danger-text);
  }
  .warn {
    color: var(--warning);
  }
</style>
