<!--
  Sélecteur d'emojis (capture 17) sans les onglets GIF/Autocollants : recherche, colonne des
  catégories, fréquemment utilisés, emojis personnalisés des serveurs, aperçu en bas.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { EmojiRef } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { EMOJI_CATEGORIES, UNICODE_EMOJIS, getRecentEmojis, pushRecentEmoji, searchEmojis, emojiByChar, type EmojiCategoryId } from "../../util/emoji";
  import { initials } from "../../util/avatar";
  import { tooltip } from "../../actions/tooltip";
  import { vp } from "../../state/viewport.svelte";
  import { Search, Clock, Smile, Leaf, Pizza, Trophy, Car, Lightbulb, Heart, Flag, ChevronDown, X } from "../../icons";
  import EmojiGlyph from "./EmojiGlyph.svelte";

  let { onpick, serverId = null }: { onpick: (e: EmojiRef, keepOpen?: boolean) => void; serverId?: string | null } = $props();

  type Cell = { ref: EmojiRef; key: string; label: string; aliases: string[] };
  type Section = { id: string; label: string; icon?: typeof Smile; serverName?: string; cells: Cell[] };

  let query = $state("");
  let hover = $state<Cell | null>(null);
  let active = $state(0);
  let grid = $state<HTMLDivElement>();
  let current = $state("recent");
  let collapsed = $state<Record<string, boolean>>({});

  const ICONS: Record<EmojiCategoryId, typeof Smile> = { people: Smile, nature: Leaf, food: Pizza, activity: Trophy, travel: Car, objects: Lightbulb, symbols: Heart, flags: Flag };

  function unicodeCell(char: string, name: string, aliases: string[] = []): Cell {
    return { ref: { unicode: char, name }, key: char, label: name, aliases };
  }

  const serversWithEmojis = $derived(
    [...core.servers].filter((s) => s.emojis.length).sort((a, b) => (a.id === serverId ? -1 : b.id === serverId ? 1 : a.position - b.position)),
  );

  const recent = $derived.by((): Cell[] => {
    const out: Cell[] = [];
    for (const k of getRecentEmojis()) {
      if (k.startsWith("c:")) {
        const e = core.customEmoji(k.slice(2));
        if (e) out.push({ ref: { customId: e.id, name: e.name }, key: k, label: e.name, aliases: [] });
      } else {
        const e = emojiByChar(k);
        out.push(unicodeCell(k, e?.name ?? "", e?.aliases));
      }
    }
    return out;
  });

  const sections = $derived.by((): Section[] => {
    const list: Section[] = [{ id: "recent", label: "Fréquemment utilisés", icon: Clock, cells: recent }];
    for (const s of serversWithEmojis) {
      list.push({ id: "srv-" + s.id, label: s.name, serverName: s.name, cells: s.emojis.map((e) => ({ ref: { customId: e.id, name: e.name }, key: "c:" + e.id, label: e.name, aliases: [] })) });
    }
    for (const c of EMOJI_CATEGORIES) {
      list.push({ id: c.id, label: c.label, icon: ICONS[c.id], cells: UNICODE_EMOJIS.filter((e) => e.category === c.id).map((e) => unicodeCell(e.char, e.name, e.aliases)) });
    }
    return list;
  });

  const results = $derived.by((): Cell[] => {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    const custom: Cell[] = serversWithEmojis.flatMap((s) => s.emojis.filter((e) => e.name.toLowerCase().includes(q)).map((e) => ({ ref: { customId: e.id, name: e.name }, key: "c:" + e.id, label: e.name, aliases: [] })));
    return [...custom, ...searchEmojis(q, 90).map((e) => unicodeCell(e.char, e.name, e.aliases))];
  });

  // Après la mise en place du popout : le déplacer dans la page lui ferait perdre le focus.
  let input = $state<HTMLInputElement>();
  onMount(() => void tick().then(() => !vp.mobile && input?.focus({ preventScroll: true })));

  $effect(() => {
    query;
    active = 0;
    hover = null;
  });

  function pick(c: Cell, e?: MouseEvent) {
    pushRecentEmoji(c.key);
    onpick(c.ref, !!e?.shiftKey);
  }

  function jump(id: string) {
    query = "";
    current = id;
    requestAnimationFrame(() => grid?.querySelector(`[data-sec="${id}"]`)?.scrollIntoView({ block: "start" }));
  }

  function onScroll() {
    if (!grid || query) return;
    const top = grid.getBoundingClientRect().top;
    let cur = sections[0]?.id;
    for (const el of grid.querySelectorAll<HTMLElement>("[data-sec]")) {
      if (el.getBoundingClientRect().top - top <= 8) cur = el.dataset.sec!;
    }
    current = cur;
  }

  function key(e: KeyboardEvent) {
    const n = results.length;
    if (!n) return;
    const cols = 9;
    if (e.key === "ArrowRight") active = Math.min(n - 1, active + 1);
    else if (e.key === "ArrowLeft") active = Math.max(0, active - 1);
    else if (e.key === "ArrowDown") active = Math.min(n - 1, active + cols);
    else if (e.key === "ArrowUp") active = Math.max(0, active - cols);
    else if (e.key === "Enter") {
      e.preventDefault();
      pick(results[active]);
      return;
    } else return;
    e.preventDefault();
    hover = results[active];
  }
</script>

<div class="picker" role="dialog" aria-label="Sélecteur d'emojis">
  <div class="head">
    <div class="search">
      <input bind:this={input} bind:value={query} placeholder="Trouve l'émoji parfait" aria-label="Rechercher un emoji" onkeydown={key} />
      {#if query}
        <button type="button" aria-label="Effacer" onclick={() => (query = "")}><X size={18} /></button>
      {:else}
        <Search size={18} />
      {/if}
    </div>
  </div>
  <div class="main">
    <nav class="cats scroll-thin" aria-label="Catégories d'emojis">
      {#each sections as s (s.id)}
        {@const Icon = s.icon}
        <button type="button" class="cat" class:on={current === s.id && !query} aria-label={s.label} use:tooltip={{ text: s.label, side: "right" }} onclick={() => jump(s.id)}>
          {#if Icon}<Icon size={20} />{:else}<span class="srv">{initials(s.serverName ?? "", 2)}</span>{/if}
        </button>
        {#if s.id === "recent" || s.id === "srv-" + serversWithEmojis[serversWithEmojis.length - 1]?.id}<span class="catsep"></span>{/if}
      {/each}
    </nav>
    <div class="grid scroll" bind:this={grid} onscroll={onScroll}>
      {#if query}
        {#if results.length}
          <div class="cells" role="listbox" aria-label="Résultats">
            {#each results as c, i (c.key)}
              <button type="button" role="option" aria-selected={i === active} class="cell" class:active={i === active} aria-label=":{c.label}:" onmouseenter={() => ((hover = c), (active = i))} onclick={(e) => pick(c, e)}>
                <EmojiGlyph emoji={c.ref} size={32} />
              </button>
            {/each}
          </div>
        {:else}
          <div class="none">
            <p>Aucun emoji ne correspond à « {query} ».</p>
          </div>
        {/if}
      {:else}
        {#each sections as s (s.id)}
          <section data-sec={s.id}>
            <button class="sh" type="button" onclick={() => (collapsed[s.id] = !collapsed[s.id])} aria-expanded={!collapsed[s.id]}>
              {#if s.icon}{@const Icon = s.icon}<Icon size={14} />{/if}
              <span>{s.label}</span>
              <span class="chev" class:col={collapsed[s.id]}><ChevronDown size={14} /></span>
            </button>
            {#if !collapsed[s.id]}
              <div class="cells">
                {#each s.cells as c (c.key)}
                  <button type="button" class="cell" aria-label=":{c.label}:" onmouseenter={() => (hover = c)} onclick={(e) => pick(c, e)}>
                    <EmojiGlyph emoji={c.ref} size={32} />
                  </button>
                {/each}
              </div>
            {/if}
          </section>
        {/each}
      {/if}
    </div>
  </div>
  <div class="foot">
    {#if hover}
      <EmojiGlyph emoji={hover.ref} size={28} />
      <span class="nm">:{hover.label}:{#each hover.aliases as a} :{a}:{/each}</span>
    {:else if !vp.mobile}
      <span class="hint">Maj + clic pour en ajouter plusieurs</span>
    {/if}
  </div>
</div>

<style>
  .picker {
    width: 498px;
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
  .main {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  /* Téléphone : recherche, grille de neuf, catégories en bas (la hauteur est celle du panneau). */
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
  :global([data-mobile] .sheet) > .picker {
    flex: none;
    height: min(620px, 72vh);
    padding-top: 8px;
  }
  :global([data-mobile]) .head {
    padding: 0 8px 4px;
    border: 0;
  }
  :global([data-mobile]) .search {
    flex-direction: row-reverse;
    padding: 0 0 0 13px;
  }
  :global([data-mobile]) .search button {
    padding: 12px;
  }
  :global([data-mobile]) .search input {
    height: 100%;
  }
  :global([data-mobile]) .main {
    flex-direction: column-reverse;
  }
  :global([data-mobile]) .grid {
    min-height: 0;
    padding: 0 8px;
  }
  :global([data-mobile]) .cats {
    flex-direction: row;
    gap: 8px;
    width: 100%;
    height: calc(41px + var(--safe-b));
    padding: 0 12px var(--safe-b);
    border-right: 0;
    border-top: 1px solid var(--m-tile-line);
    overflow-x: auto;
    overflow-y: hidden;
  }
  :global([data-mobile]) .cat {
    border-radius: 50%;
  }
  :global([data-mobile]) .catsep,
  :global([data-mobile]) .foot {
    display: none;
  }
  :global([data-mobile]) .sh {
    height: 36px;
    padding: 0;
    background: var(--m-sheet);
    font-size: var(--fs-14);
  }
  :global([data-mobile]) .cells {
    grid-template-columns: repeat(auto-fill, minmax(42px, 1fr));
  }
  :global([data-mobile]) .cell {
    width: 100%;
    height: 42px;
  }
  .cats {
    flex: none;
    width: 48px;
    padding: 8px 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    border-right: 1px solid var(--line-menu);
  }
  .cats::-webkit-scrollbar {
    width: 0;
  }
  .cat {
    width: 32px;
    height: 32px;
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .cat:hover {
    color: var(--interactive-hover);
    background: var(--bg-menu-hover);
  }
  .cat.on {
    color: var(--interactive-active);
    background: var(--bg-tab-selected);
  }
  .srv {
    width: 24px;
    height: 24px;
    border-radius: 8px;
    background: var(--bg-icon);
    font-size: 9px;
    font-weight: 600;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .catsep {
    width: 20px;
    height: 1px;
    background: var(--line-menu);
    margin: 4px 0;
    flex: none;
  }
  .grid {
    flex: 1;
    min-width: 0;
    padding: 0 8px 8px;
  }
  .sh {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 32px;
    padding: 0 4px;
    background: var(--bg-elevated);
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
  }
  .sh:hover {
    color: var(--text-normal);
  }
  .chev {
    display: flex;
    transition: transform var(--t-fast) var(--ease);
  }
  .chev.col {
    transform: rotate(-90deg);
  }
  .cells {
    display: grid;
    grid-template-columns: repeat(auto-fill, 48px);
  }
  .cell {
    width: 48px;
    height: 48px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
  }
  .cell:hover,
  .cell.active {
    background: var(--bg-menu-hover);
  }
  .none {
    padding: 48px 16px;
    text-align: center;
    color: var(--text-muted);
    font-size: var(--fs-14);
  }
  .foot {
    flex: none;
    height: 48px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px;
    border-top: 1px solid var(--line-menu);
    background: var(--bg-elevated);
  }
  .nm {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hint {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
