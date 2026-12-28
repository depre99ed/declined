<!-- Choisir un autocollant : « Mes autocollants », puis un groupe par serveur. Un clic envoie. -->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { myStickers } from "../../state/myStickers.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { vp } from "../../state/viewport.svelte";
  import { fold } from "../../util/composeText";
  import { Plus, Search, X } from "../../icons";
  import Spinner from "../ui/Spinner.svelte";
  import StickerImage from "../stickers/StickerImage.svelte";
  import { addMySticker } from "../stickers/pick";

  let { onpick, onadd, serverId = null, persona = false }: { onpick: (id: string, fromServerId?: string) => void; onadd: () => void; serverId?: string | null; persona?: boolean } = $props();

  type Cell = { id: string; name: string; url: string; from?: string };
  let query = $state("");
  let error = $state("");
  let input = $state<HTMLInputElement>();

  onMount(() => {
    if (!persona) myStickers.load().catch((e) => (error = errorText(e)));
    void tick().then(() => !vp.mobile && input?.focus({ preventScroll: true }));
  });

  // Sous une identité séparée : ni les miens, ni ceux des autres serveurs, qui relieraient les deux.
  const servers = $derived(
    [...core.servers]
      .filter((s) => s.stickers.length && (persona ? s.id === serverId : !s.separateIdentity))
      .sort((a, b) => (a.id === serverId ? -1 : b.id === serverId ? 1 : a.position - b.position)),
  );
  const q = $derived(fold(query.trim()));
  const keep = (cells: Cell[]) => (q ? cells.filter((c) => fold(c.name).includes(q)) : cells);
  const mine = $derived(keep(myStickers.list.map((s) => ({ id: s.id, name: s.name, url: s.url }))));
  const groups = $derived(servers.map((s) => ({ id: s.id, label: s.name, cells: keep(s.stickers.map((x) => ({ id: x.id, name: x.name, url: x.image.url, from: s.id }))) })).filter((g) => g.cells.length));
  const found = $derived(mine.length + groups.reduce((n, g) => n + g.cells.length, 0));
</script>

{#snippet cells(list: Cell[])}
  <div class="cells">
    {#each list as c (c.id)}
      <button type="button" class="cell" aria-label="Envoyer l'autocollant {c.name}" use:tooltip={c.name} onclick={() => onpick(c.id, c.from)}>
        <StickerImage src={c.url} size={96} />
      </button>
    {/each}
  </div>
{/snippet}

<div class="picker" role="dialog" aria-label="Autocollants">
  <div class="head">
    <div class="search">
      <input bind:this={input} bind:value={query} placeholder="Trouve un autocollant" aria-label="Rechercher un autocollant" />
      {#if query}
        <button type="button" aria-label="Effacer" onclick={() => (query = "")}><X size={18} /></button>
      {:else}
        <Search size={18} />
      {/if}
    </div>
  </div>
  <div class="grid scroll">
    {#if error}
      <p class="none" role="alert">{error}</p>
    {:else if q && !found}
      <p class="none">Aucun autocollant ne correspond à « {query.trim()} ».</p>
    {:else}
      {#if !persona && (!q || mine.length)}
        <section>
          <div class="sh">
            <span>Mes autocollants</span>
            <button type="button" class="add" onclick={() => (onadd(), void addMySticker())}><Plus size={14} />Ajouter</button>
          </div>
          {#if !myStickers.loaded}
            <div class="wait"><Spinner /></div>
          {:else if mine.length}
            {@render cells(mine)}
          {:else}
            <p class="none">Aucun autocollant pour l'instant. Ajoute une image : elle ne part que quand tu l'envoies.</p>
          {/if}
        </section>
      {/if}
      {#each groups as g (g.id)}
        <section>
          <div class="sh"><span class="ellipsis">{g.label}</span></div>
          {@render cells(g.cells)}
        </section>
      {/each}
      {#if persona && !groups.length}
        <p class="none">Sous une identité séparée, seuls les autocollants de ce serveur sont proposés. Il n'en a pas.</p>
      {/if}
    {/if}
  </div>
</div>

<style>
  :global([data-mobile]) .picker {
    flex: 1;
    width: 100%;
    height: auto;
    min-height: 0;
    border: 0;
    border-radius: 0;
    box-shadow: none;
    background: none;
  }
  :global([data-mobile]) .picker .head {
    padding: 0 8px 4px;
    border: 0;
  }
  :global([data-mobile]) .picker .search {
    flex-direction: row-reverse;
  }
  :global([data-mobile]) .picker .grid {
    padding: 0 8px calc(8px + var(--safe-b));
  }
  :global([data-mobile]) .picker .sh {
    height: 40px;
  }
  :global([data-mobile]) .picker .add {
    height: 40px;
    padding: 0 8px;
    font-size: var(--fs-14);
  }
  :global([data-mobile]) .picker .cells {
    grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
  }
  :global([data-mobile]) .picker .cell {
    width: 100%;
  }
  .picker {
    width: 432px;
    height: 444px;
    display: flex;
    flex-direction: column;
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    box-shadow: var(--shadow-high);
    overflow: hidden;
  }
  .head {
    padding: 16px 16px 8px;
    border-bottom: 1px solid var(--line-menu);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-input-alt);
    color: var(--interactive-normal);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    font-size: var(--fs-16);
  }
  .search input::placeholder {
    color: var(--text-placeholder);
  }
  .search button {
    display: flex;
    color: var(--interactive-normal);
  }
  .grid {
    flex: 1;
    min-height: 0;
    padding: 0 12px 12px;
  }
  .sh {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 32px;
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-normal);
  }
  .add:hover {
    color: var(--text-strong);
    text-decoration: underline;
  }
  .cells {
    display: grid;
    grid-template-columns: repeat(auto-fill, 100px);
    gap: 4px;
  }
  .cell {
    width: 100px;
    height: 100px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
  }
  .cell:hover,
  .cell:focus-visible {
    background: var(--bg-menu-hover);
  }
  .wait {
    display: flex;
    justify-content: center;
    padding: 24px;
  }
  .none {
    padding: 24px 8px;
    text-align: center;
    color: var(--text-muted);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
</style>
