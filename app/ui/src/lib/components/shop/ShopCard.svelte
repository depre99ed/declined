<!-- Vignette du catalogue : la décoration en vrai, à la forme de son genre. Un clic l'essaie, le bouton la porte ou la retire. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { DecorationKind } from "../../api/types";
  import { Check } from "../../icons";
  import { kindLabel } from "../../decor/catalog";
  import DecorPreview from "../../decor/DecorPreview.svelte";
  import { whenNear } from "../../decor/motion.svelte";
  import { isWorn, wear, type Resolved } from "../../decor/style.svelte";

  let {
    kind,
    decor,
    name,
    value,
    sub,
    width = 320,
    ontry,
    extra,
  }: {
    kind: DecorationKind;
    decor: Resolved | null;
    name: string;
    /** Valeur portée (`builtin:` ou `custom:`). */
    value: string;
    /** Deuxième ligne ; le genre par défaut. */
    sub?: string;
    /** Largeur prévue d'une bannière, en px. */
    width?: number;
    ontry: () => void;
    extra?: Snippet;
  } = $props();

  let el = $state<HTMLElement>();
  let high = $state(0);
  let across = $state(0);
  /** Assez de place pour montrer la plaque en grand. */
  const wide = $derived(across >= 232);
  let near = $state(false);
  let load = $state<"wait" | "ok" | "ko">("wait");
  let busy = $state(false);
  const worn = $derived(isWorn(value, kind));
  // Un cadre montre d'abord l'avatar, un style de pseudo est du texte, une image importée est déjà là.
  const shown = $derived(load === "ok" || kind === "avatar_frame" || kind === "name_style" || decor?.type === "custom");

  $effect(() => {
    if (el) return whenNear(el, () => (near = true));
  });

  async function toggle() {
    if (busy) return;
    busy = true;
    await wear(kind, worn ? null : value);
    busy = false;
  }
</script>

<article class="item {kind}" data-decor-hover bind:this={el}>
  <button type="button" class="pv" bind:clientHeight={high} bind:clientWidth={across} onclick={ontry} aria-label="Essayer {name}, {kindLabel(kind)}{load === 'ko' ? ' (image illisible)' : ''}" aria-busy={near && !shown && load === "wait"}>
    {#if load === "ko"}
      <span class="miss">Image illisible</span>
    {:else if near}
      <span class="art" class:shown><DecorPreview {kind} {decor} {width} avatar={high >= 232 ? 152 : high >= 188 ? 120 : 92} line={wide ? 64 : 42} onready={(ok) => (load = ok ? "ok" : "ko")} /></span>
    {/if}
  </button>
  <div class="meta">
    <div class="txt">
      <span class="n ellipsis">{name}</span>
      <span class="k ellipsis">{#if worn}<span class="on"><Check size={12} strokeWidth={3} /> Porté</span>{:else}{sub ?? kindLabel(kind)}{/if}</span>
    </div>
    {@render extra?.()}
    <button type="button" class="act" aria-label="{worn ? 'Retirer' : 'Porter'} {name}" aria-busy={busy} onclick={toggle}>{worn ? "Retirer" : "Porter"}</button>
  </div>
</article>

<style>
  .item {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .pv {
    position: relative;
    flex: 1 1 auto;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    min-height: var(--pv, 168px);
    padding: 0 12px;
    border-radius: var(--r-8);
    background: var(--bg-panel);
    overflow: hidden;
    transition: background-color var(--t-fast) var(--ease);
  }
  .pv:focus-visible {
    border-radius: var(--r-8);
  }
  .item:hover .pv {
    background: var(--bg-tab-selected);
  }
  .banner .pv {
    padding: 0;
  }
  .profile_effect .pv {
    padding: 12px;
  }
  .nameplate .pv {
    padding: 0;
  }
  /* L'aperçu ne donne jamais sa taille à la case : elle est réservée avant le chargement. */
  .art {
    position: absolute;
    inset: 0;
    padding: inherit;
    border-radius: inherit;
    opacity: 0;
    transition: opacity var(--t-mid) var(--ease);
  }
  .art.shown {
    opacity: 1;
  }
  .miss {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .meta {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 48px;
  }
  .txt {
    flex: 1;
    min-width: 0;
  }
  .n,
  .k {
    display: block;
  }
  .n {
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(18px * var(--font-scale));
    color: var(--text-strong);
  }
  .k {
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
  .on {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-weight: 500;
    color: var(--accent-text);
  }
  /* Au survol seulement : le reste du temps, le nom garde toute la largeur. */
  .act {
    position: absolute;
    right: 0;
    height: 32px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-button);
    background: linear-gradient(var(--bg-button-secondary) 0 0), var(--bg-chat);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
    opacity: 0;
    transition:
      opacity var(--t-fast) var(--ease),
      background-color var(--t-fast) var(--ease);
  }
  .item:hover .act,
  .item:focus-within .act {
    opacity: 1;
  }
  .act:hover {
    background: linear-gradient(var(--bg-button-secondary-hover) 0 0), var(--bg-chat);
  }
  @media (hover: none) {
    .act {
      opacity: 1;
    }
  }
</style>
