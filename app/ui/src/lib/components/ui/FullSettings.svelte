<!--
  Sur téléphone : un sommaire en cartes, puis une page par rubrique.
  Paramètres plein écran (captures 24 à 30) : navigation de 238 px alignée à droite, contenu de 660 px,
  bouton rond ESC à 40 px du contenu, barre des modifications en attente en bas.
-->
<script lang="ts" generics="P extends string">
  import type { Component, Snippet } from "svelte";
  import { Guard, setGuard } from "../../state/draft.svelte";
  import { pushLayer } from "../../state/layers";
  import { trapFocus } from "../../actions/trapFocus";
  import { X } from "../../icons";
  import WindowControls from "../layout/WindowControls.svelte";
  import UnsavedBar from "./UnsavedBar.svelte";
  import { vp } from "../../state/viewport.svelte";
  import Page from "../mobile/Page.svelte";
  import type { SettingGroup, SettingItem } from "../mobile/settingsItem";
  import SettingsList from "../mobile/SettingsList.svelte";

  type NavItem = { id: P; label: string; icon?: Component<any> } | { action: () => void; label: string; icon?: Component<any>; danger?: boolean };
  let {
    label,
    groups,
    page = $bindable(),
    wide = false,
    bare = false,
    onclose,
    children,
    head,
    direct = false,
    onup,
    root,
  }: {
    label: string;
    groups: { title?: string; items: NavItem[] }[];
    page: P;
    /** Contenu pleine largeur (tableau des membres, aperçu du profil). */
    wide?: boolean;
    /** La page gère elle-même sa mise en page et son défilement (éditeur de rôle). */
    bare?: boolean;
    onclose: () => void;
    children: Snippet;
    /** Téléphone : au-dessus du sommaire (icône et nom du serveur). */
    head?: Snippet;
    /** Téléphone : ouvre tout de suite la page demandée, sans le sommaire. */
    direct?: boolean;
    /** Téléphone : retour depuis une page qui a ses propres niveaux ; `true` si elle l'a pris. */
    onup?: () => boolean;
    /** Téléphone : page montrée au-dessus du sommaire au lieu d'y figurer (nom et sujet d'un salon). */
    root?: P;
  } = $props();

  const guard = new Guard();
  setGuard(guard);
  const leave = () => {
    if (guard.canLeave()) onclose();
  };
  $effect(() => (vp.mobile ? undefined : pushLayer(leave)));
  // ---------- Téléphone ----------
  // svelte-ignore state_referenced_locally
  let inside = $state(!root && (direct || groups.flatMap((g) => g.items).filter((it) => "id" in it).length === 1));
  const title = $derived(groups.flatMap((g) => g.items).find((it) => "id" in it && it.id === page)?.label ?? label);
  const mobileGroups = $derived<SettingGroup[]>(
    groups.map((g, i) => ({
      title: head && i === 0 ? "Paramètres" : g.title,
      items: g.items.filter((it) => !root || !("id" in it) || it.id !== root).map((it): SettingItem => ("id" in it ? { label: it.label, icon: it.icon, onclick: () => void ((page = it.id), (inside = true)) } : { label: it.label, icon: it.icon, danger: it.danger, onclick: () => void (guard.canLeave() && it.action()) })),
    })).filter((g) => g.items.length),
  );
  function up() {
    if (!guard.canLeave() || onup?.()) return;
    if (direct || groups.flatMap((g) => g.items).filter((it) => "id" in it).length === 1) onclose();
    else {
      inside = false;
      if (root) page = root;
    }
  }
  /** « Enregistrer » est en haut ; la barre du bas ne vient que si l'on part sans l'avoir fait. */
  let nudged = $state(false);
  $effect(() => {
    if (guard.nudge) nudged = true;
  });
  $effect(() => {
    if (!guard.pending?.dirty) nudged = false;
  });
  function go(id: P) {
    if (id !== page && guard.canLeave()) page = id;
  }
</script>

{#snippet action()}
  {#if guard.pending}<button type="button" disabled={!guard.pending.dirty || guard.pending.saving || !!guard.pending.blocked} onclick={() => guard.pending?.save()}>Enregistrer</button>{/if}
{/snippet}

{#if vp.mobile}
  <Page title={label} icon={root ? "back" : "close"} line={!root} wide={!root} panel={!!root} up={!root} onclose={leave} {action}>
    <div class={["m-list scroll m-settings", { root }]} data-page={root}>
      {@render head?.()}
      {#if root && !inside}{@render children()}<div class="gap"></div>{/if}
      <SettingsList groups={mobileGroups} />
    </div>
    {#if nudged && !inside}<div class="m-bar"><UnsavedBar {guard} /></div>{/if}
  </Page>
  {#if inside}
    <Page {title} wide={!root} line={!root} panel={!!root} onclose={up} {action}>
      {#key page}
        {#if bare}<div class="m-bare" data-page={page}>{@render children()}</div>{:else}<div class={["m-list scroll m-settings", { root }]} data-page={page}>{@render children()}</div>{/if}
      {/key}
      {#if nudged}<div class="m-bar"><UnsavedBar {guard} /></div>{/if}
    </Page>
  {/if}
{:else}
<div class="full" role="dialog" aria-modal="true" aria-label={label} use:trapFocus>
  <header><WindowControls /></header>
  <nav class="side scroll-thin" aria-label={label}>
    <div class="nav">
      {#each groups as g, i (i)}
        {#if i > 0}<div class="line"></div>{/if}
        {#if g.title}<h2 class="ellipsis">{g.title}</h2>{/if}
        {#each g.items as it (it.label)}
          {@const Icon = it.icon}
          {#if "id" in it}
            <button type="button" class={["item", { on: page === it.id }]} aria-current={page === it.id ? "page" : undefined} onclick={() => go(it.id)}>
              {#if Icon}<Icon size={18} />{/if}<span class="ellipsis">{it.label}</span>
            </button>
          {:else}
            <button type="button" class={["item", { danger: it.danger }]} onclick={() => guard.canLeave() && it.action()}>
              {#if Icon}<Icon size={18} />{/if}<span class="ellipsis">{it.label}</span>
            </button>
          {/if}
        {/each}
      {/each}
    </div>
  </nav>
  <div class="region">
    {#if bare}
      {@render children()}
    {:else}
      <div class="scroller scroll">
        <main class={{ wide }}>
          {#key page}<div class="page">{@render children()}</div>{/key}
        </main>
      </div>
    {/if}
    <div class={["esc", { wide }]}>
      <button type="button" aria-label="Fermer les paramètres" onclick={leave}><X size={18} /></button>
      <span aria-hidden="true">ESC</span>
    </div>
    <div class={["bar", { bare }]}><UnsavedBar {guard} /></div>
  </div>
</div>
{/if}

<style>
  .m-list {
    position: relative;
    flex: 1;
    min-height: 0;
    padding: 16px 12px calc(24px + var(--safe-b));
    --m-card: var(--m-page-card);
    --m-line: #28282a;
  }
  .m-list:has(+ .m-bar > :global(*)) {
    padding-bottom: calc(140px + var(--safe-b));
  }
  .m-list > :global(.m-title:first-child) {
    padding-top: 0;
  }
  .m-list.root {
    padding-top: 4px;
    --m-card: #151517;
    --m-line: #2f2f32;
  }
  .gap {
    height: 24px;
  }
  .m-bare {
    flex: 1;
    min-height: 0;
    display: flex;
    --m-card: var(--m-page-card);
  }
  .m-bar {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: calc(12px + var(--safe-b));
    z-index: 5;
  }
  .full {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    background: var(--wash, none) var(--bg-chat);
    animation: in var(--t-mid) var(--ease);
  }
  header {
    position: absolute;
    inset: 0 0 auto;
    z-index: 3;
    height: var(--titlebar-h);
    display: flex;
    justify-content: flex-end;
  }
  .side {
    flex: 1 0 262px;
    display: flex;
    justify-content: flex-end;
    padding: 68px 0 60px 16px;
    background: var(--wash, none) var(--bg-sidebar);
    scrollbar-gutter: stable;
  }
  .nav {
    width: 238px;
    height: max-content;
    padding-bottom: 60px;
  }
  h2 {
    padding: 0 8px;
    margin-bottom: 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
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
    background: var(--bg-tab-selected);
    color: var(--text-normal);
  }
  .item.danger {
    color: var(--danger-text);
  }
  .line {
    height: 1px;
    margin: 8px 8px 16px;
    background: var(--line);
  }
  .region {
    position: relative;
    flex: 1 1 806px;
    min-width: 0;
    display: flex;
  }
  .scroller {
    flex: 1;
    min-width: 0;
    margin-top: var(--titlebar-h);
  }
  main {
    max-width: 744px;
    padding: 60px 40px 100px 44px;
  }
  main.wide {
    max-width: 1200px;
    padding-right: 88px;
  }
  .page {
    animation: in var(--t-fast) var(--ease);
  }
  .esc {
    position: absolute;
    top: 92px;
    left: 744px;
    width: 36px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 500;
    color: var(--interactive-normal);
  }
  .esc.wide {
    left: min(1164px, calc(100% - 72px));
  }
  .esc button {
    width: 36px;
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 2px solid var(--interactive-normal);
    border-radius: 50%;
  }
  .esc button:hover {
    color: var(--interactive-hover);
    border-color: var(--interactive-hover);
    background: var(--bg-nav-hover);
  }
  .bar {
    position: absolute;
    left: 44px;
    bottom: 20px;
    width: min(700px, calc(100% - 88px));
  }
  .bar.bare {
    left: 268px;
    width: min(500px, calc(100% - 292px));
  }
  @media (max-width: 1180px) {
    .esc,
    .esc.wide {
      left: auto;
      right: 24px;
      top: 48px;
    }
    main {
      padding-right: 80px;
    }
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
</style>
