<!--
  Case « Décorations » de l'éditeur de profil (contrat : components/profile/editor.ts).
  Un genre à la fois : ce qui est porté, la liste compacte, retirer, aller à la Boutique.
-->
<script lang="ts">
  import type { DecorationKind, ProfileStyle } from "../api/types";
  import { nav } from "../state/nav.svelte";
  import { ui } from "../state/ui.svelte";
  import { Check, Store } from "../icons";
  import Button from "../components/ui/Button.svelte";
  import DecorPreview from "./DecorPreview.svelte";
  import WhenNear from "./WhenNear.svelte";
  import { ITEMS, KINDS, itemById, kindLabel } from "./catalog";
  import { creations } from "./creations.svelte";
  import { FIELD, resolve } from "./style.svelte";

  let { style, onpick, kind: only }: { style: ProfileStyle; onpick: (kind: DecorationKind, value: string | null) => void; kind?: DecorationKind } = $props();

  let tab = $state<DecorationKind>("avatar_frame");
  const kind = $derived(only ?? tab);
  const current = $derived(style[FIELD[kind]] ?? null);
  const mine = $derived(creations.list.filter((m) => m.kind === kind));
  const label = $derived.by(() => {
    if (!current) return "Rien de porté";
    if (current.startsWith("builtin:")) return itemById(current.slice(8))?.name ?? "Décoration retirée de la Boutique";
    return mine.find((m) => "custom:" + m.id === current)?.name ?? "Une de tes créations";
  });
  const options = $derived([...mine.map((m) => ({ value: "custom:" + m.id, name: m.name })), ...ITEMS.filter((i) => i.kind === kind).map((i) => ({ value: "builtin:" + i.id, name: i.name }))]);

  $effect(() => void creations.load());

  // L'éditeur garde la main sur les modifications non enregistrées : on ne ferme que s'il n'y en a pas.
  function shop() {
    ui.modals = [];
    nav.go({ view: "shop" });
  }
</script>

<div class="picker">
  {#if !only}
    <div class="tabs" role="tablist" aria-label="Genre de décoration">
      {#each KINDS as k (k.kind)}
        <button type="button" role="tab" aria-selected={kind === k.kind} class:on={kind === k.kind} onclick={() => (tab = k.kind)}>{k.label}{#if style[FIELD[k.kind]]}<i aria-label="porté"></i>{/if}</button>
      {/each}
    </div>
  {/if}
  <div class="top">
    <span class="now"><b>{label}</b><span class="ellipsis">{kindLabel(kind)}</span></span>
    <Button size="sm" variant="secondary" disabled={!current} onclick={() => onpick(kind, null)}>Retirer</Button>
  </div>
  {#key kind}
    <div class="grid {kind}" role="group" aria-label={kindLabel(kind)}>
      {#each options as o (o.value)}
        <button type="button" class="opt" class:on={current === o.value} aria-pressed={current === o.value} aria-label={o.name} title={o.name} onclick={() => onpick(kind, current === o.value ? null : o.value)}>
          <WhenNear><DecorPreview {kind} decor={resolve(o.value, kind, style.custom)} size="sm" play="hover" /></WhenNear>
          {#if current === o.value}<span class="tick"><Check size={12} strokeWidth={3} /></span>{/if}
        </button>
      {/each}
    </div>
  {/key}
  <div><Button size="sm" variant="secondary" onclick={shop}><Store size={16} /> Voir la Boutique</Button></div>
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
  }
  .tabs button:hover {
    background: var(--bg-hover);
    color: var(--interactive-hover);
  }
  .tabs .on {
    background: var(--bg-tab-selected);
    color: var(--interactive-active);
  }
  .tabs i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .now {
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .now b {
    font-weight: 600;
    color: var(--text-strong);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 8px;
    animation: show var(--t-fast) var(--ease);
  }
  .grid.nameplate,
  .grid.name_style,
  .grid.banner {
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
  }
  .opt {
    position: relative;
    height: 96px;
    border-radius: var(--r-8);
    background: var(--bg-hover);
    overflow: hidden;
    transition: background-color var(--t-fast) var(--ease);
  }
  .nameplate .opt,
  .name_style .opt {
    height: 58px;
    padding: 0 8px;
  }
  .banner .opt {
    height: 72px;
  }
  .profile_effect .opt {
    height: 136px;
    padding: 8px 0;
  }
  .opt:hover {
    background: var(--bg-tab-selected);
  }
  .opt.on {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .tick {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--accent);
    color: var(--white);
  }
  @keyframes show {
    from {
      opacity: 0;
    }
  }
</style>
