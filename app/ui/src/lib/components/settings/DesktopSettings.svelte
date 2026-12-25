<!--
  Paramètres utilisateur (captures 4 et 32 à 35) : grande fenêtre 1400 × (hauteur - 144),
  navigation de 253 px avec recherche et sous-menu suivi au défilement, contenu centré de 696 px.
-->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import { tick } from "svelte";
  import { core } from "../../state/core.svelte";
  import { pushLayer } from "../../state/layers";
  import { trapFocus } from "../../actions/trapFocus";
  import { openProfileEditor } from "../../open";
  import { Search, X, Pencil, Lock, CircleUserRound } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import { GROUPS, PAGES, type PageId } from "./pages";
  import { setGoto } from "./settingsNav";

  let { page: initial = "account", section, onclose }: { page?: PageId; section?: string; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let page = $state<PageId>(initial);
  let active = $state("");
  let query = $state("");
  let scroller = $state<HTMLDivElement>();
  const me = $derived(core.me);
  const current = $derived(PAGES.find((p) => p.id === page)!);

  $effect(() => pushLayer(() => (query ? (query = "") : onclose())));

  const norm = (s: string) => s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "");
  const groups = $derived.by(() => {
    const q = norm(query.trim());
    if (!q) return GROUPS;
    return GROUPS.map((g) => ({
      ...g,
      pages: g.pages
        .map((p) => {
          const hit = norm(p.label).includes(q);
          const sections = p.sections.filter((s) => norm(s.label + " " + s.keywords).includes(q));
          return hit || sections.length ? { ...p, sections: sections.length ? sections : p.sections } : null;
        })
        .filter((p) => p !== null),
    })).filter((g) => g.pages.length);
  });

  async function open(p: PageId, sec?: string) {
    if (page !== p) {
      page = p;
      await tick();
      scroller?.scrollTo({ top: 0 });
    }
    const first = PAGES.find((x) => x.id === p)?.sections[0]?.id;
    active = sec ?? first ?? "";
    if (sec) {
      const el = scroller?.querySelector<HTMLElement>(`[data-section="${sec}"]`);
      if (el && scroller) scroller.scrollTo({ top: sec === first ? 0 : el.offsetTop - 32, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
    }
  }
  setGoto((p, sec) => void open(p, sec));
  $effect(() => {
    void tick().then(() => open(initial, section));
  });

  function spy() {
    if (!scroller) return;
    const list = Array.from(scroller.querySelectorAll<HTMLElement>("[data-section]"));
    const bottom = scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 4;
    const cur = bottom && scroller.scrollTop > 0 ? list.at(-1) : list.filter((s) => s.offsetTop <= scroller!.scrollTop + 140).at(-1);
    if (cur) active = cur.dataset.section!;
  }
</script>

<div class="layer">
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="overlay" onclick={onclose}></div>
  <div class="win" role="dialog" aria-modal="true" aria-label="Paramètres utilisateur" use:trapFocus>
    <nav aria-label="Catégories de paramètres">
      <div class="who">
        <Avatar src={avatarOf(me)} size={48} alt="" />
        <div class="names">
          <div class="dn ellipsis">{me?.displayName}</div>
          <button type="button" class="edit" onclick={() => openProfileEditor()}>Modifier le profil <Pencil size={12} /></button>
        </div>
      </div>
      <label class="search">
        <Search size={18} />
        <input bind:value={query} placeholder="Rechercher" aria-label="Rechercher un réglage" spellcheck="false" />
        {#if query}<button type="button" aria-label="Effacer la recherche" onclick={() => (query = "")}><X size={16} /></button>{/if}
      </label>
      <div class="list scroll-thin">
        {#each groups as g, gi (g.title ?? "base")}
          {#if gi > 0}<div class="line"></div>{/if}
          {#if g.title}<h3>{g.title}</h3>{/if}
          {#each g.pages as p (p.id)}
            {@const Icon = p.icon}
            {@const on = page === p.id}
            <button type="button" class={["item", { on }]} aria-current={on ? "page" : undefined} onclick={() => open(p.id)}>
              <Icon size={18} />
              <span>{p.label}</span>
            </button>
            {#if query || (on && p.sections.length > 1)}
              <ul class="subs">
                {#each p.sections as s (s.id)}
                  <li class={{ cur: on && active === s.id }}>
                    <button type="button" onclick={() => open(p.id, s.id)}>{s.label}</button>
                  </li>
                {/each}
              </ul>
            {/if}
            {#if p.id === "account" && !query}
              <button type="button" class="item" onclick={() => openProfileEditor()}>
                <CircleUserRound size={18} />
                <span>Profil</span>
              </button>
            {/if}
          {/each}
        {:else}
          <p class="none">Aucun réglage ne correspond à « {query} ».</p>
        {/each}
        {#if !query}
          <div class="line"></div>
          <button type="button" class="item" onclick={() => core.backend.lock()}>
            <Lock size={18} />
            <span>Verrouiller</span>
          </button>
          <p class="ver">Declined {core.appState?.version}</p>
        {/if}
      </div>
    </nav>
    <div class="content">
      <header>
        <h1>{current.label}</h1>
        <button type="button" class="x" aria-label="Fermer" onclick={onclose}><X size={24} /></button>
      </header>
      <div class="scroller scroll" bind:this={scroller} onscroll={spy}>
        {#key page}
          <div class="col"><current.component /></div>
        {/key}
      </div>
    </div>
  </div>
</div>

<style>
  .layer {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .overlay {
    position: absolute;
    inset: 0;
    background: var(--bg-overlay);
    animation: fade var(--t-mid) var(--ease);
  }
  .win {
    position: relative;
    display: flex;
    width: min(1400px, calc(100vw - 64px));
    height: max(calc(100vh - 144px), min(600px, calc(100vh - 32px)));
    background: var(--wash, none) var(--bg-chat);
    border: 1px solid var(--line);
    border-radius: var(--r-12);
    box-shadow: var(--shadow-high);
    overflow: hidden;
    animation: pop var(--t-mid) var(--ease);
  }
  nav {
    flex: none;
    width: 253px;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--line);
    background: var(--wash, none) var(--bg-sidebar);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 88px;
    padding: 8px 16px 0 24px;
  }
  .names {
    min-width: 0;
  }
  .dn {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .edit {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
    border-radius: var(--r-4);
    text-align: left;
  }
  .edit:hover {
    color: var(--interactive-hover);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    margin: 0 16px 12px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
    color: var(--interactive-normal);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .search input:focus-visible {
    outline: none;
  }
  .search input::placeholder {
    color: var(--text-placeholder);
  }
  .search button {
    display: flex;
    border-radius: var(--r-4);
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 0 8px 16px 16px;
    scrollbar-gutter: stable;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 36px;
    margin-bottom: 4px;
    padding: 8px;
    border-radius: var(--r-8);
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .item :global(svg) {
    flex: none;
  }
  .item:hover {
    background: var(--bg-nav-hover);
    color: var(--interactive-hover);
  }
  .item.on {
    background: var(--bg-nav-selected);
    color: var(--text-normal);
  }
  .subs {
    margin: -4px 0 4px 17px;
    border-left: 1px solid var(--line);
  }
  .subs li {
    position: relative;
  }
  .subs li.cur::before {
    content: "";
    position: absolute;
    left: -1px;
    top: 8px;
    bottom: 8px;
    width: 2px;
    background: var(--text-strong);
  }
  .subs button {
    width: 100%;
    min-height: 36px;
    padding: 8px 8px 8px 16px;
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
    border-radius: var(--r-4);
  }
  .subs button:hover,
  .subs li.cur button {
    color: var(--text-normal);
  }
  .line {
    height: 1px;
    margin: 8px 0;
    background: var(--line);
  }
  h3 {
    padding: 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .none,
  .ver {
    padding: 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .ver {
    font-size: var(--fs-12);
  }
  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  header {
    flex: none;
    height: 50px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 12px 0 16px;
    border-bottom: 1px solid var(--line);
  }
  h1 {
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .x {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .x:hover {
    color: var(--interactive-hover);
  }
  .scroller {
    position: relative;
    flex: 1;
    min-height: 0;
    padding: 64px 24px 32px;
  }
  .col {
    width: 100%;
    max-width: 696px;
    margin: 0 auto;
    animation: fade var(--t-fast) var(--ease);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.98);
    }
  }
</style>
