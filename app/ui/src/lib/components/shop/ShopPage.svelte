<!-- Boutique : tout est gratuit et dessiné par l'appli. Catalogue par collection, et « Mes créations ». -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import type { CustomDecoration, DecorationKind } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Search, Store, Trash2, Plus, ImagePlus } from "../../icons";
  import { COLLECTIONS, ITEMS, KINDS, itemById, kindLabel } from "../../decor/catalog";
  import { creations } from "../../decor/creations.svelte";
  import DecorImage from "../../decor/DecorImage.svelte";
  import { resolve, isWorn, wear, FIELD } from "../../decor/style.svelte";
  import type { CollectionId, DecorItem } from "../../decor/types";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import Tabs from "../ui/Tabs.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import { tooltip } from "../../actions/tooltip";
  import ImportModal from "./ImportModal.svelte";
  import ShopCard from "./ShopCard.svelte";
  import TryOnModal from "./TryOnModal.svelte";
  import { TEMPLATES, type CustomKind } from "./templates";

  let tab = $state<"catalogue" | "mine">("catalogue");
  let kind = $state<DecorationKind | "all">("all");
  let query = $state("");
  let heroId = $state<CollectionId>("fonds");
  let scroller = $state<HTMLDivElement>();
  const hero = $derived(COLLECTIONS.find((c) => c.id === heroId)!);
  const me = $derived(core.me!);

  const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
  const groups = $derived.by(() => {
    const q = fold(query.trim());
    return COLLECTIONS.map((c) => ({
      c,
      items: ITEMS.filter((i) => i.collection === c.id && (kind === "all" || i.kind === kind) && (!q || fold(`${i.name} ${c.name} ${kindLabel(i.kind)}`).includes(q))),
    })).filter((g) => g.items.length);
  });
  const filtering = $derived(kind !== "all" || !!query.trim());

  $effect(() => void creations.load());

  const val = (i: DecorItem) => "builtin:" + i.id;
  const get = (id: string, k: DecorationKind) => resolve("builtin:" + id, k);
  function tryOn(i: DecorItem) {
    ui.openModal(TryOnModal, { value: val(i), kind: i.kind, name: i.name, about: `collection ${COLLECTIONS.find((c) => c.id === i.collection)!.name}` });
  }
  function jump() {
    query = "";
    kind = "all";
    requestAnimationFrame(() => scroller?.querySelector(`#col-${heroId}`)?.scrollIntoView({ behavior: "smooth", block: "start" }));
  }
  const importNew = (k?: CustomKind) => ui.openModal(ImportModal, { kind: k });
  const removeMine = (d: CustomDecoration) =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer « ${d.name} »`,
      text: "L'image est effacée de ton PC. Si tu la portes, elle est aussi retirée de ton profil. Cette action est définitive.",
      confirm: "Supprimer",
      danger: true,
      onconfirm: async () => {
        const worn = isWorn("custom:" + d.id, d.kind);
        if (worn) await wear(d.kind, null);
        await creations.remove(d.id);
      },
    });
  const wornNow = $derived(KINDS.filter((k) => me.style[FIELD[k.kind]]).length);
</script>

<header class="hdr">
  <div class="title"><Store size={20} /><h1>Boutique</h1></div>
  <Tabs bind:value={tab} label="Boutique" tabs={[{ value: "catalogue", label: "Catalogue" }, { value: "mine", label: "Mes créations" }]} />
</header>

<div class="body scroll" bind:this={scroller}>
  <div class="in">
    {#if tab === "catalogue"}
      <section class="hero" aria-label="Collection {hero.name}">
        {#key heroId}
          <div class="scene">
            <DecorImage decor={get(hero.hero.banner, "banner")!} width={1024} play="always" fit="cover" />
            <div class="who">
              <Avatar src={avatarOf(me)} size={120} frame={get(hero.hero.frame, "avatar_frame")} play="always" alt="" />
            </div>
          </div>
        {/key}
        <div class="about">
          <div>
            <h2>{hero.name}</h2>
            <p>{hero.about}</p>
          </div>
          <Button size="sm" variant="secondary" onclick={jump}>Voir la collection</Button>
        </div>
        <div class="cols" role="tablist" aria-label="Collections">
          {#each COLLECTIONS as c (c.id)}
            <button type="button" role="tab" aria-selected={c.id === heroId} class:on={c.id === heroId} onclick={() => (heroId = c.id)}>{c.name}</button>
          {/each}
        </div>
      </section>

      <div class="tools">
        <div class="kinds" role="group" aria-label="Filtrer par genre">
          <button type="button" class:on={kind === "all"} aria-pressed={kind === "all"} onclick={() => (kind = "all")}>Tout</button>
          {#each KINDS as k (k.kind)}
            <button type="button" class:on={kind === k.kind} aria-pressed={kind === k.kind} onclick={() => (kind = k.kind)}>{k.plural}</button>
          {/each}
        </div>
        <div class="search"><TextInput size="sm" icon={Search} bind:value={query} placeholder="Rechercher" aria-label="Rechercher une décoration" /></div>
      </div>
      <p class="note">Tout est gratuit et livré avec l'appli. Rien n'est téléchargé.{#if wornNow}{" "}Tu portes {wornNow} décoration{wornNow > 1 ? "s" : ""}.{/if}</p>

      {#each groups as g (g.c.id)}
        <section class="col" id="col-{g.c.id}">
          <h2>{g.c.name}</h2>
          {#if !filtering}<p>{g.c.about}</p>{/if}
          <div class="grid">
            {#each g.items as i (i.id)}
              <ShopCard kind={i.kind} decor={{ type: "builtin", item: i }} name={i.name} worn={isWorn(val(i), i.kind)} onclick={() => tryOn(i)} />
            {/each}
          </div>
        </section>
      {:else}
        <EmptyState icon={Search} title="Aucune décoration trouvée" text="Essaie un autre mot ou affiche tous les genres.">
          <Button size="sm" variant="secondary" onclick={() => { query = ""; kind = "all"; }}>Tout afficher</Button>
        </EmptyState>
      {/each}
    {:else}
      <div class="mhead">
        <div>
          <h2>Mes créations</h2>
          <p>Importe tes propres images. Tes amis les reçoivent chiffrées, avec ton profil ; celles que tu ne portes pas restent sur ton PC.</p>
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
        <div class="grid">
          {#each creations.list as d (d.id)}
            <div class="mine">
              <ShopCard kind={d.kind} decor={{ type: "custom", id: d.id, url: d.image.url, mime: d.image.mime }} name={d.name} worn={isWorn("custom:" + d.id, d.kind)} onclick={() => ui.openModal(TryOnModal, { value: "custom:" + d.id, kind: d.kind, name: d.name, about: "ta création" })} />
              <button type="button" class="del" aria-label="Supprimer {d.name}" use:tooltip={"Supprimer"} onclick={() => removeMine(d)}><Trash2 size={16} /></button>
            </div>
          {/each}
        </div>
      {:else}
        <EmptyState icon={ImagePlus} title="Aucune création pour l'instant" text="Une image PNG suffit. Pour une animation : APNG, GIF ou WebP, 1 Mo au maximum." />
      {/if}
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
    max-width: 1120px;
    margin: 0 auto;
    padding: 24px 24px 32px;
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
  .scene {
    position: relative;
    height: 264px;
    border-radius: var(--r-12);
    overflow: hidden;
    background: var(--bg-panel);
    animation: show var(--t-slow) var(--ease);
  }
  .who {
    position: absolute;
    left: 40px;
    bottom: 40px;
  }
  .about {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    margin-top: 16px;
  }
  .cols,
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .cols {
    margin: 12px 0 0 -12px;
  }
  .cols button,
  .kinds button {
    height: 32px;
    padding: 0 12px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
    white-space: nowrap;
  }
  .cols button:hover,
  .kinds button:hover {
    background: var(--bg-hover);
    color: var(--interactive-hover);
  }
  .cols .on,
  .kinds .on {
    background: var(--bg-tab-selected);
    color: var(--interactive-active);
  }
  .tools {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin-top: 32px;
    padding-top: 24px;
    border-top: 1px solid var(--line);
  }
  .kinds {
    margin-left: -12px;
  }
  .search {
    flex: none;
    width: 200px;
  }
  .note {
    margin-top: 12px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .col {
    margin-top: 32px;
    scroll-margin-top: 16px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(208px, 1fr));
    gap: 12px;
    margin-top: 16px;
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
  .mine {
    position: relative;
    display: grid;
  }
  .del {
    position: absolute;
    right: 8px;
    bottom: 14px;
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
  @keyframes show {
    from {
      opacity: 0;
    }
  }
</style>
