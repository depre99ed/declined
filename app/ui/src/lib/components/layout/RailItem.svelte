<!--
  Élément de la colonne des serveurs : icône 40 px (carré arrondi), pastille blanche à gauche
  (8 px = non lu, 20 px = survol, 40 px = sélectionné), badge de mentions, info-bulle à droite.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { vp } from "../../state/viewport.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { EyeOff, MonitorUp, Volume2 } from "../../icons";
  import NumberBadge from "../ui/NumberBadge.svelte";

  let {
    label,
    selected = false,
    unread = false,
    mentions = 0,
    accent = false,
    hidden = false,
    live = null,
    onclick,
    oncontextmenu,
    children,
  }: {
    label: string;
    selected?: boolean;
    unread?: boolean;
    mentions?: number;
    accent?: boolean;
    /** Serveur caché, visible seulement parce que le code a été saisi. */
    hidden?: boolean;
    /** L'appel où l'on est : en voix, ou en partageant son écran. */
    live?: "voice" | "screen" | null;
    onclick?: () => void;
    oncontextmenu?: (e: MouseEvent) => void;
    children: Snippet;
  } = $props();
  let hover = $state(false);
  const pill = $derived(selected ? 40 : hover && !vp.mobile ? 20 : unread ? 8 : 0);
</script>

<div class="item" role="listitem">
  <span class="pill" style:height="{pill}px" style:opacity={pill ? 1 : 0} aria-hidden="true"></span>
  <button
    type="button"
    class="icon"
    class:selected
    class:accent
    aria-label={label + (hidden ? ", serveur caché" : "") + (mentions ? `, ${mentions} mentions` : unread ? ", non lu" : "")}
    aria-current={selected ? "page" : undefined}
    use:tooltip={{ text: label, side: "right" }}
    onmouseenter={() => (hover = true)}
    onmouseleave={() => (hover = false)}
    {onclick}
    {oncontextmenu}
  >
    {@render children()}
  </button>
  {#if hidden}<span class="hid" aria-hidden="true"><EyeOff size={12} /></span>{/if}
  {#if live}<span class="live" aria-hidden="true">{#if live === "screen"}<MonitorUp size={12} />{:else}<Volume2 size={12} />{/if}</span>{/if}
  {#if mentions > 0}
    <span class="badge"><NumberBadge count={mentions} ring /></span>
  {/if}
</div>

<style>
  :global([data-mobile]) .item {
    margin-bottom: 12px;
  }
  :global([data-mobile]) .icon {
    border-radius: 16px;
    color: var(--interactive-normal);
    font-size: var(--fs-16);
  }
  :global([data-mobile]) .icon.selected {
    color: var(--white);
  }
  :global([data-mobile]) .badge {
    right: 12px;
    bottom: 0;
  }
  :global([data-mobile]) .hid,
  :global([data-mobile]) .live {
    right: 8px;
  }
  .item {
    position: relative;
    display: flex;
    justify-content: center;
    width: var(--rail-w);
    margin-bottom: 8px;
  }
  .pill {
    position: absolute;
    left: 0;
    top: 50%;
    width: 4px;
    margin-top: 0;
    transform: translateY(-50%);
    border-radius: 0 4px 4px 0;
    background: var(--text-strong);
    transition:
      height var(--t-mid) var(--ease),
      opacity var(--t-mid) var(--ease);
  }
  .icon {
    width: var(--server-icon);
    height: var(--server-icon);
    border-radius: var(--r-12);
    background: var(--bg-icon);
    color: var(--text-normal);
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    font-size: calc(14px * var(--font-scale));
    font-weight: 500;
    transition:
      background-color var(--t-fast) var(--ease),
      color var(--t-fast) var(--ease);
  }
  .icon:hover,
  .icon.selected {
    background: var(--accent);
    color: var(--white);
  }
  .icon.accent:hover {
    background: var(--status-online);
  }
  .icon :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .hid {
    position: absolute;
    right: 10px;
    top: -4px;
    display: flex;
    padding: 2px;
    border-radius: 50%;
    background: var(--wash, none) var(--bg-app);
    color: var(--interactive-normal);
    pointer-events: none;
  }
  .live {
    position: absolute;
    right: 10px;
    top: -4px;
    display: flex;
    padding: 3px;
    border-radius: 50%;
    border: 3px solid var(--bg-app);
    background: var(--status-online);
    color: var(--white);
    pointer-events: none;
  }
  .badge {
    position: absolute;
    right: 12px;
    bottom: -4px;
    pointer-events: none;
  }
</style>
