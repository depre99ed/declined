<!--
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

  type NavItem = { id: P; label: string; icon?: Component<any> } | { action: () => void; label: string; icon?: Component<any>; danger?: boolean };
  let {
    label,
    groups,
    page = $bindable(),
    wide = false,
    bare = false,
    onclose,
    children,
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
  } = $props();

  const guard = new Guard();
  setGuard(guard);
  const leave = () => {
    if (guard.canLeave()) onclose();
  };
  $effect(() => pushLayer(leave));
  function go(id: P) {
    if (id !== page && guard.canLeave()) page = id;
  }
</script>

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

<style>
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
