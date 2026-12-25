<!-- Boutique : tout est gratuit et livré avec l'appli. Vitrine, collections, recherche, et « Mes créations ». -->
<script lang="ts">
  import { words } from "../../util/words";
  import { goBack, vp } from "../../state/viewport.svelte";
  import PageBar from "../mobile/PageBar.svelte";
  import TabStrip from "../mobile/TabStrip.svelte";
  import { tick } from "svelte";
  import type { CustomDecoration, DecorationKind } from "../../api/types";
  import { ui } from "../../state/ui.svelte";
  import { Search, Store, Trash2, Plus, ImagePlus, ChevronDown, X } from "../../icons";
  import { COLLECTIONS, ITEMS, KINDS, collectionById, kindLabel } from "../../decor/catalog";
  import { creations } from "../../decor/creations.svelte";
  import { motion } from "../../decor/motion.svelte";
  import { isWorn, wear } from "../../decor/style.svelte";
  import type { CollectionId, DecorItem } from "../../decor/types";
  import Button from "../ui/Button.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import Tabs from "../ui/Tabs.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import { tooltip } from "../../actions/tooltip";
  import CollectionBlock from "./CollectionBlock.svelte";
  import ImportModal from "./ImportModal.svelte";
  import AiPrompt from "./AiPrompt.svelte";
  import ShopCard from "./ShopCard.svelte";
  import Showcase from "./Showcase.svelte";
  import TryOnModal from "./TryOnModal.svelte";
  import { TEMPLATES, type CustomKind } from "./templates";

  type Filter = DecorationKind | "all";
  let tab = $state<"catalogue" | "mine">("catalogue");
  let kind = $state<Filter>("all");
  let query = $state("");
  let shown = $state<CollectionId>(COLLECTIONS[0].id);
  /** Collection sous les yeux pendant le défilement. */
  let here = $state<CollectionId | null>(null);
  let scroller = $state<HTMLDivElement>();
  let bar = $state<HTMLDivElement>();

  const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
  const filtering = $derived(kind !== "all" || !!query.trim());
  /** Résultats rangés par genre : les vignettes d'une même forme restent ensemble. */
  const results = $derived.by(() => {
    if (!filtering) return [];
    const words = fold(query).split(/\s+/).filter(Boolean);
    return KINDS.filter((k) => kind === "all" || k.kind === kind)
      .map((k) => ({
        k,
        items: ITEMS.filter((i) => {
          const text = i.kind === k.kind ? fold(`${i.name} ${collectionById(i.collection).name} ${k.label}`) : "";
          return text && words.every((w) => text.includes(w));
        }),
      }))
      .filter((g) => g.items.length);
  });
  const found = $derived(results.reduce((n, g) => n + g.items.length, 0));

  // Filtrer remplace la page par les résultats ; tout effacer rend l'endroit exact où l'on était.
  let place = 0;
  let was = false;
  $effect.pre(() => {
    const now = filtering;
    if (now === was) return;
    was = now;
    if (now) place = scroller?.scrollTop ?? 0;
    const to = now ? 0 : place;
    void tick().then(() => scroller?.scrollTo(0, to));
  });
  $effect.pre(() => {
    void kind;
    if (scroller && was) scroller.scrollTo(0, 0);
  });

  $effect(() => void creations.load());

  function spy() {
    if (!scroller || !bar || filtering || tab !== "catalogue") return;
    const line = bar.getBoundingClientRect().bottom + 120;
    let cur: CollectionId | null = null;
    for (const c of COLLECTIONS) {
      const el = scroller.querySelector(`#col-${c.id}`);
      if (el && el.getBoundingClientRect().top < line) cur = c.id;
    }
    here = cur;
  }

  async function goTo(id: CollectionId) {
    const back = filtering;
    query = "";
    kind = "all";
    if (back) {
      await tick();
      await tick();
    }
    const el = scroller?.querySelector<HTMLElement>(`#col-${id}`);
    if (!el || !scroller || !bar) return;
    const dy = el.getBoundingClientRect().top - scroller.getBoundingClientRect().top - bar.offsetHeight - 24;
    // Défiler à travers dix collections n'apprend rien : au-delà de deux écrans, on y va directement.
    const far = back || motion.reduced || Math.abs(dy) > scroller.clientHeight * 2;
    scroller.scrollBy({ top: dy, behavior: far ? "auto" : "smooth" });
    el.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  }

  const menuAt = (e: MouseEvent) => (e.currentTarget as HTMLElement).getBoundingClientRect();
  const pickCollection = (e: MouseEvent) =>
    ui.openMenuAt(menuAt(e), COLLECTIONS.map((c) => ({ label: c.name, checked: c.id === here, radio: true, onclick: () => void goTo(c.id) })), "Aller à une collection");
  const filters: { kind: Filter; label: string; long: string }[] = [{ kind: "all", label: "Tout", long: "Tous les genres" }, ...KINDS.map((k) => ({ kind: k.kind as Filter, label: k.short, long: k.plural }))];
  const pickKind = (e: MouseEvent) => ui.openMenuAt(menuAt(e), filters.map((f) => ({ label: f.long, checked: f.kind === kind, radio: true, onclick: () => (kind = f.kind) })), "Genre");
  function clear() {
    query = "";
    kind = "all";
  }

  const val = (i: DecorItem) => "builtin:" + i.id;
  const tryOn = (i: DecorItem) => ui.openModal(TryOnModal, { value: val(i), kind: i.kind, name: i.name, about: `collection ${collectionById(i.collection).name}` });
  const importNew = (k?: CustomKind) => ui.openModal(ImportModal, { kind: k });
  const removeMine = (d: CustomDecoration) =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer « ${d.name} »`,
      text: `L'image est effacée de ${words.yours}. Si tu la portes, elle est aussi retirée de ton profil. Cette action est définitive.`,
      confirm: "Supprimer",
      danger: true,
      onconfirm: async () => {
        const worn = isWorn("custom:" + d.id, d.kind);
        if (worn) await wear(d.kind, null);
        await creations.remove(d.id);
      },
    });
</script>

{#if vp.mobile}
  <PageBar title="Boutique" line={false} onback={() => goBack()} />
  <TabStrip bind:value={tab} label="Boutique" tabs={[{ value: "catalogue", label: "Catalogue" }, { value: "mine", label: "Mes créations" }]} />
{:else}
<header class="hdr">
  <div class="title"><Store size={20} /><h1>Boutique</h1></div>
  <Tabs bind:value={tab} label="Boutique" tabs={[{ value: "catalogue", label: "Catalogue" }, { value: "mine", label: "Mes créations" }]} />
</header>
{/if}

<div class="body scroll" bind:this={scroller} onscroll={spy}>
  <div class="in">
    {#if tab === "catalogue"}
      {#if !filtering}<Showcase bind:id={shown} onsee={goTo} />{/if}

      <div class="bar" class:top={filtering} bind:this={bar}>
        <button type="button" class="pick cur" aria-haspopup="menu" onclick={pickCollection}><span class="ellipsis">{here && !filtering ? collectionById(here).name : "Collections"}</span><ChevronDown size={16} /></button>
        <div class="kinds" role="group" aria-label="Filtrer par genre">
          {#each filters as f (f.kind)}
            <button type="button" class:on={kind === f.kind} aria-pressed={kind === f.kind} aria-label={f.long} onclick={() => (kind = f.kind)}>{f.label}</button>
          {/each}
        </div>
        <button type="button" class="pick gen" class:on={kind !== "all"} aria-haspopup="menu" onclick={pickKind}><span class="ellipsis">{filters.find((f) => f.kind === kind)!.long}</span><ChevronDown size={16} /></button>
        <div class="search">
          <TextInput size="sm" icon={Search} bind:value={query} placeholder="Rechercher" aria-label="Rechercher une décoration" onkeydown={(e) => e.key === "Escape" && query && (e.stopPropagation(), (query = ""))} />
          {#if query}<button type="button" class="wipe" aria-label="Effacer la recherche" onclick={() => (query = "")}><X size={16} /></button>{/if}
        </div>
      </div>
      <p class="sr-only" role="status">{filtering ? (found ? `${found} décoration${found > 1 ? "s" : ""}` : "Aucune décoration trouvée") : ""}</p>

      {#if filtering}
        {#each results as g (g.k.kind)}
          <section class="res" aria-label={g.k.plural}>
            {#if kind === "all"}<h2>{g.k.plural}</h2>{/if}
            <div class="grid {g.k.kind}">
              {#each g.items as i (i.id)}
                <ShopCard kind={i.kind} decor={{ type: "builtin", item: i }} name={i.name} value={val(i)} sub={collectionById(i.collection).name} width={420} ontry={() => tryOn(i)} />
              {/each}
            </div>
          </section>
        {:else}
          <EmptyState icon={Search} title="Aucune décoration trouvée" text="Essaie un autre mot ou affiche tous les genres.">
            <Button size="sm" variant="secondary" onclick={clear}>Tout afficher</Button>
          </EmptyState>
        {/each}
      {:else}
        {#each COLLECTIONS as c, n (c.id)}<CollectionBlock collection={c} other={n === 0} ontry={tryOn} />{/each}
        <p class="note">Tout est gratuit et livré avec l'appli. Rien n'est téléchargé.</p>
      {/if}
    {:else}
      <div class="mhead">
        <div>
          <h2>Mes créations</h2>
          <p>Importe tes propres images. Tes amis les reçoivent chiffrées, avec ton profil ; celles que tu ne portes pas restent sur {words.yours}.</p>
        </div>
        <Button onclick={() => importNew()}><Plus size={16} /> Importer</Button>
      </div>
      {#if creations.state === "loading" && !creations.list.length}
        <div class="wait"><Spinner size={32} label="Chargement de tes créations" /></div>
      {:else if creations.state === "error"}
        <EmptyState tone="error" icon={ImagePlus} title="Impossible de lire tes créations" text={creations.error}>
          <Button size="sm" variant="secondary" onclick={() => creations.load(true)}>Réessayer</Button>
        </EmptyState>
      {:else if creations.list.length}
        {#each KINDS.map((k) => ({ k, list: creations.list.filter((d) => d.kind === k.kind) })).filter((g) => g.list.length) as g (g.k.kind)}
          <section class="res" aria-label={g.k.plural}>
            <h3>{g.k.plural}</h3>
            <div class="grid {g.k.kind}">
              {#each g.list as d (d.id)}
                <ShopCard kind={d.kind} decor={{ type: "custom", id: d.id, url: d.image.url, mime: d.image.mime }} name={d.name} value={"custom:" + d.id} width={420} ontry={() => ui.openModal(TryOnModal, { value: "custom:" + d.id, kind: d.kind, name: d.name, about: "ta création" })}>
                  {#snippet extra()}<button type="button" class="del" aria-label="Supprimer {d.name}" use:tooltip={"Supprimer"} onclick={() => removeMine(d)}><Trash2 size={16} /></button>{/snippet}
                </ShopCard>
              {/each}
            </div>
          </section>
        {/each}
      {:else}
        <EmptyState icon={ImagePlus} title="Aucune création pour l'instant" text="Une image PNG suffit. Pour une animation : APNG, GIF ou WebP, 1 Mo au maximum." />
      {/if}
      <AiPrompt onimport={importNew} />
      <section class="tpls">
        <h3>Tailles des images</h3>
        <dl>
          {#each Object.entries(TEMPLATES) as [k, t] (k)}
            <div><dt>{kindLabel(k as CustomKind)}</dt><dd>{t.hint}</dd></div>
          {/each}
        </dl>
      </section>
    {/if}
  </div>
</div>

<style>
  :global([data-mobile]) .in {
    padding: 12px 12px calc(32px + var(--safe-b));
  }
  :global([data-mobile]) .bar {
    flex-wrap: wrap;
    margin: 12px -12px -36px;
    padding: 8px 12px;
  }
  :global([data-mobile]) .bar.top {
    margin: -12px -12px 0;
  }
  :global([data-mobile]) .pick {
    flex: 1 1 0;
    height: 40px;
  }
  :global([data-mobile]) .search {
    order: -1;
    flex: 1 0 100%;
    margin: 0;
  }
  :global([data-mobile]) .wipe {
    width: 40px;
    height: 40px;
  }
  :global([data-mobile]) .mhead {
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
  }
  :global([data-mobile]) .mhead > :global(.btn) {
    height: 44px;
  }
  :global([data-mobile]) .grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
    --pv: 160px;
  }
  :global([data-mobile]) .grid:is(.banner, .nameplate) {
    grid-template-columns: minmax(0, 1fr);
  }
  :global([data-mobile]) .grid.nameplate {
    --pv: 64px;
  }
  :global([data-mobile]) .grid.name_style {
    --pv: 72px;
  }
  :global([data-mobile]) .grid.profile_effect {
    --pv: 260px;
  }
  .hdr {
    flex: none;
    height: calc(var(--header-h) + 1px);
    display: flex;
    align-items: center;
    gap: 24px;
    padding: 0 16px 0 24px;
    border-bottom: 1px solid var(--line);
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--interactive-normal);
  }
  h1 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .body {
    flex: 1;
    min-height: 0;
  }
  .in {
    box-sizing: content-box;
    max-width: 1232px;
    margin: 0 auto;
    padding: 24px 24px 32px;
    container: shop / inline-size;
  }
  h2 {
    font-size: var(--fs-20);
    font-weight: 600;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-strong);
  }
  h2 + p {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }

  /* Barre qui reste en haut : collection sous les yeux, genre, recherche. */
  .bar {
    position: sticky;
    top: 0;
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 16px;
    margin: 20px -8px -36px;
    padding: 12px 8px;
    background: var(--wash, none) var(--bg-chat);
  }
  .bar.top {
    margin: -24px -8px 0;
  }
  .kinds {
    display: flex;
    gap: 4px;
  }
  .kinds button,
  .pick {
    height: 32px;
    padding: 0 12px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
    white-space: nowrap;
    transition:
      background-color var(--t-fast) var(--ease),
      color var(--t-fast) var(--ease);
  }
  .kinds button:hover,
  .pick:hover {
    background: var(--bg-hover);
    color: var(--interactive-hover);
  }
  .kinds .on {
    background: var(--bg-tab-selected);
    color: var(--interactive-active);
  }
  .pick {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
    border: 1px solid var(--line-field);
    color: var(--text-normal);
  }
  .cur {
    flex: 0 0 184px;
  }
  .gen {
    display: none;
    flex: 0 1 168px;
  }
  .search {
    position: relative;
    flex: 0 1 200px;
    min-width: 0;
    margin-left: auto;
  }
  .search :global(input) {
    padding-right: 20px;
  }
  .wipe {
    position: absolute;
    top: 0;
    right: 0;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--interactive-normal);
  }
  .wipe:hover {
    color: var(--interactive-hover);
  }

  .res {
    margin-top: 16px;
  }
  .res + .res {
    margin-top: 32px;
  }
  .res h2,
  .res h3 {
    margin-bottom: 12px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 12px 16px;
    --pv: 208px;
  }
  .grid.banner {
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 380px), 1fr));
    --pv: 200px;
  }
  .grid.nameplate {
    grid-template-columns: repeat(auto-fill, minmax(272px, 1fr));
    --pv: 64px;
  }
  .grid.name_style {
    grid-template-columns: repeat(auto-fill, minmax(208px, 1fr));
    --pv: 80px;
  }
  .grid.profile_effect {
    --pv: 340px;
  }
  .note {
    margin-top: 48px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .mhead {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 24px;
  }
  .mhead p {
    max-width: 620px;
  }
  .mhead ~ .res {
    margin-top: 24px;
  }
  .del {
    flex: none;
    margin-right: 84px;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .del:hover {
    background: var(--bg-button-secondary-hover);
    color: var(--danger-text);
  }
  .wait {
    display: flex;
    justify-content: center;
    padding: 64px 0;
  }
  .tpls {
    margin-top: 32px;
    padding-top: 24px;
    border-top: 1px solid var(--line);
  }
  h3 {
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--text-strong);
  }
  dl {
    margin: 12px 0 0;
    font-size: var(--fs-14);
  }
  dl div {
    display: flex;
    gap: 16px;
    padding: 4px 0;
  }
  dt {
    flex: none;
    width: 128px;
    color: var(--text-normal);
  }
  dd {
    margin: 0;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  @container shop (max-width: 800px) {
    .kinds {
      display: none;
    }
    .gen {
      display: flex;
    }
    .bar {
      gap: 8px;
    }
  }
</style>
