<!--
  Menu façon Discord (menus contextuels et menus déroulants) : navigation clavier
  (flèches, Entrée, Échap, flèche droite pour un sous-menu), sous-menus au survol.
-->
<script lang="ts">
  import Menu from "./Menu.svelte";
  import type { MenuItem } from "../../state/ui.svelte";
  import { ChevronRight, Check } from "../../icons";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  import StatusDot from "./StatusDot.svelte";
  import Slider from "./Slider.svelte";

  let {
    items,
    label,
    onclose,
    autofocus = true,
    x,
    y,
    leftOf,
  }: {
    items: MenuItem[];
    label: string;
    onclose: () => void;
    autofocus?: boolean;
    x: number;
    y: number;
    /** Sous-menu sans place à droite : bord du menu parent, à la gauche duquel s'ouvrir. */
    leftOf?: number;
  } = $props();

  let el = $state<HTMLDivElement>();
  let pos = $state({ x: -9999, y: -9999 });
  let openSub = $state<number | null>(null);
  let subAnchor = $state<DOMRect | null>(null);
  let active = $state(-1);

  const selectable = $derived(items.map((it, i) => ((it.kind ?? "item") === "item" && !(it as { disabled?: boolean }).disabled ? i : -1)).filter((i) => i >= 0));

  $effect(() => {
    if (!el) return;
    // Taille réelle : getBoundingClientRect serait réduit par l'animation d'ouverture.
    const r = { width: el.offsetWidth, height: el.offsetHeight };
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let nx = x;
    let ny = y;
    if (nx + r.width > vw - 8) nx = Math.max(8, (leftOf ?? x) - r.width);
    if (ny + r.height > vh - 8) ny = Math.max(8, vh - r.height - 8);
    pos = { x: nx, y: ny };
    if (autofocus) el.focus();
  });

  function activate(i: number, e: MouseEvent | KeyboardEvent) {
    const it = items[i];
    if (!it || (it.kind ?? "item") !== "item") return;
    const item = it as Extract<MenuItem, { label: string }>;
    if (item.disabled) return;
    if (item.submenu) {
      openSubAt(i);
      return;
    }
    item.onclick?.(e);
    if (!item.keepOpen) onclose();
  }

  function openSubAt(i: number) {
    const node = el?.querySelector<HTMLElement>(`[data-idx="${i}"]`);
    if (!node) return;
    subAnchor = node.getBoundingClientRect();
    openSub = i;
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const list = selectable;
      if (!list.length) return;
      const cur = list.indexOf(active);
      const next = e.key === "ArrowDown" ? (cur + 1) % list.length : (cur - 1 + list.length) % list.length;
      active = list[next];
      el?.querySelector<HTMLElement>(`[data-idx="${active}"]`)?.focus();
    } else if (e.key === "Enter" || e.key === " ") {
      if (active >= 0) {
        e.preventDefault();
        activate(active, e);
      }
    } else if (e.key === "ArrowRight") {
      const it = items[active];
      if (it && (it.kind ?? "item") === "item" && (it as { submenu?: MenuItem[] }).submenu) openSubAt(active);
    } else if (e.key === "Escape" || e.key === "ArrowLeft") {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === "Tab") {
      e.preventDefault();
    }
  }
</script>

<div
  class="menu"
  bind:this={el}
  role="menu"
  tabindex="-1"
  aria-label={label}
  style:left="{pos.x}px"
  style:top="{pos.y}px"
  onkeydown={onkey}
>
  {#each items as it, i (i)}
    {#if it.kind === "separator"}
      <div class="sep" role="separator"></div>
    {:else if it.kind === "slider"}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="slider" onkeydown={(e) => e.key.startsWith("Arrow") && e.stopPropagation()} onmouseenter={() => ((active = -1), (openSub = null))}>
        <span class="hint">{it.title}</span>
        <Slider label={it.title} value={it.value} min={it.min} max={it.max} format={it.format} oninput={it.oninput} />
      </div>
    {:else if it.kind === "reactions"}
      <div class="reactions">
        {#each it.emojis as e}
          <button
            class="react"
            type="button"
            aria-label="Réagir avec {e.unicode ?? `:${e.name}:`}"
            onclick={() => {
              it.onpick(e);
              onclose();
            }}><EmojiGlyph emoji={e} size={24} /></button
          >
        {/each}
      </div>
    {:else}
      {@const Icon = it.icon}
      <button
        type="button"
        role={it.checked !== undefined ? (it.radio ? "menuitemradio" : "menuitemcheckbox") : "menuitem"}
        aria-checked={it.checked !== undefined ? it.checked : undefined}
        aria-haspopup={it.submenu ? "menu" : undefined}
        class="item"
        class:danger={it.danger}
        class:focused={active === i}
        disabled={it.disabled}
        data-idx={i}
        tabindex="-1"
        onmouseenter={() => {
          active = i;
          if (it.submenu) openSubAt(i);
          else openSub = null;
        }}
        onclick={(e) => activate(i, e)}
      >
        {#if Icon}<span class="icon"><Icon size={18} /></span>{/if}
        {#if it.status}<span class="icon"><StatusDot status={it.status} size={12} /></span>{/if}
        {#if it.color !== undefined}<span class="swatch" style:background={it.color ?? "var(--status-offline)"}></span>{/if}
        <span class="label">
          <span class="ellipsis">{it.label}</span>
          {#if it.hint}<span class="hint">{it.hint}</span>{/if}
        </span>
        {#if it.submenu}
          <span class="end"><ChevronRight size={18} /></span>
        {:else if it.checked !== undefined}
          {#if it.radio}
            <span class="radio" class:on={it.checked}></span>
          {:else}
            <span class="check" class:on={it.checked}>{#if it.checked}<Check size={14} strokeWidth={3} />{/if}</span>
          {/if}
        {/if}
      </button>
    {/if}
  {/each}
</div>

{#if openSub !== null && subAnchor}
  {@const sub = items[openSub]}
  {#if sub && (sub.kind ?? "item") === "item" && (sub as { submenu?: MenuItem[] }).submenu}
    <Menu
      items={(sub as { submenu: MenuItem[] }).submenu}
      label={(sub as { label: string }).label}
      x={subAnchor.right + 4}
      y={subAnchor.top - 8}
      leftOf={subAnchor.left - 4}
      autofocus={false}
      onclose={() => {
        openSub = null;
        onclose();
      }}
    />
  {/if}
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 300;
    min-width: 188px;
    max-width: 320px;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    padding: 8px;
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    box-shadow: var(--shadow-pop);
    animation: in 120ms var(--ease);
    outline: none;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 36px;
    padding: 6px 8px;
    border-radius: var(--r-4);
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(18px * var(--font-scale));
    color: var(--text-normal);
    text-align: left;
  }
  .item.focused:not(:disabled) {
    background: var(--bg-menu-hover);
    color: var(--text-strong);
  }
  .item:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .item.danger {
    color: var(--danger-text);
  }
  .item.danger.focused {
    background: var(--danger-strong);
    color: var(--white);
  }
  .item:focus-visible {
    outline: none;
  }
  .icon {
    display: flex;
    color: var(--interactive-normal);
    flex: none;
  }
  .danger .icon {
    color: currentColor;
  }
  .focused .icon {
    color: currentColor;
  }
  .label {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .hint {
    font-size: var(--fs-12);
    font-weight: 400;
    color: var(--text-muted);
    line-height: calc(16px * var(--font-scale));
  }
  .end {
    display: flex;
    color: var(--interactive-normal);
  }
  .swatch {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    flex: none;
  }
  .check {
    width: 20px;
    height: 20px;
    border-radius: 4px;
    border: 1px solid var(--interactive-normal);
    display: flex;
    align-items: center;
    justify-content: center;
    flex: none;
  }
  .check.on {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--white);
  }
  .radio {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 2px solid var(--interactive-normal);
    flex: none;
  }
  .radio.on {
    border: 5px solid var(--accent);
    background: var(--white);
  }
  .sep {
    height: 1px;
    margin: 8px 4px;
    background: var(--line-menu);
  }
  .slider {
    min-width: 204px;
    padding: 6px 8px;
  }
  .reactions {
    display: flex;
    gap: 8px;
    padding: 4px 4px 8px;
  }
  .react {
    flex: 1;
    height: 48px;
    border-radius: var(--r-8);
    background: var(--bg-menu-hover);
    display: flex;
    align-items: center;
    justify-content: center;
    transition: background-color var(--t-fast) var(--ease);
  }
  .react:hover {
    background: var(--bg-tab-selected);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: scale(0.98);
    }
  }
</style>
