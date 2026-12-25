<!-- Barre du haut d'une page de téléphone : retour ou croix, titre, action à droite. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { ArrowLeft, X } from "../../icons";
  let {
    title,
    subtitle,
    uid,
    icon = "back",
    line = true,
    left = false,
    wide = false,
    count = 0,
    onback,
    action,
  }: {
    title: string;
    subtitle?: string;
    uid?: string;
    icon?: "back" | "close";
    line?: boolean;
    /** Titre aligné à gauche (Paramètres). */
    left?: boolean;
    /** Flèche plus en retrait, plus claire (réglages d'un serveur). */
    wide?: boolean;
    /** Mentions en attente ailleurs. */
    count?: number;
    onback: () => void;
    action?: Snippet;
  } = $props();
</script>

<header class={{ line, left, wide }}>
  <button type="button" class="nav" aria-label={icon === "close" ? "Fermer" : "Retour"} onclick={onback}>
    {#if icon === "close"}<X size={24} />{:else}<ArrowLeft size={26} />{/if}
    {#if count}<span class="count tabular">{Math.min(99, count)}</span>{/if}
  </button>
  <div class="t">
    <h1 class="ellipsis" id={uid}>{title}</h1>
    {#if subtitle}<p class="ellipsis">{subtitle}</p>{/if}
  </div>
  <div class="act">{@render action?.()}</div>
</header>

<style>
  header {
    flex: none;
    display: grid;
    grid-template-columns: minmax(max-content, 1fr) minmax(0, auto) minmax(max-content, 1fr);
    align-items: center;
    height: calc(var(--safe-t) + var(--m-bar) + 1px);
    padding-top: calc(var(--safe-t) + var(--down, 0px));
    border-bottom: 1px solid transparent;
  }
  header.line {
    border-bottom-color: var(--line);
  }
  header.left {
    grid-template-columns: 56px 1fr auto;
  }
  .nav {
    position: relative;
    justify-self: start;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 56px;
    height: 48px;
    color: var(--interactive-normal);
  }
  .wide .nav {
    width: 78px;
    color: var(--text-normal);
  }
  .left:not(.line) {
    --down: 5px;
  }
  .count {
    position: absolute;
    left: 27px;
    top: 28px;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--danger-strong);
    color: var(--white);
    font-size: calc(12px * var(--font-scale));
    font-weight: 600;
    line-height: 16px;
    text-align: center;
  }
  .t {
    min-width: 0;
    text-align: center;
  }
  .left .t {
    text-align: left;
  }
  h1 {
    font-size: calc(18px * var(--font-scale));
    font-weight: 500;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-normal);
  }
  p {
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--text-normal);
  }
  .act {
    justify-self: end;
    display: flex;
    align-items: center;
    padding-right: 4px;
  }
  .act :global(button) {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 48px;
    height: 48px;
    padding: 0 12px;
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--accent-text);
  }
  .act :global(button:disabled) {
    opacity: 0.45;
  }
</style>
