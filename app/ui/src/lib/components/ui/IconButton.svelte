<!-- Bouton icône (en-têtes, barre utilisateur, actions). L'info-bulle reprend le libellé. -->
<script lang="ts">
  import type { Component, Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import { tooltip } from "../../actions/tooltip";
  import type { Side } from "../../util/position";

  let {
    icon: Icon,
    label,
    active = false,
    danger = false,
    iconSize = 20,
    size = 32,
    tip = true,
    tipSide = "top",
    filled = false,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    icon?: Component<any>;
    label: string;
    active?: boolean;
    danger?: boolean;
    iconSize?: number;
    size?: number;
    tip?: boolean;
    tipSide?: Side;
    filled?: boolean;
    children?: Snippet;
  } = $props();
</script>

<button
  type="button"
  {...rest}
  class="ib {rest.class ?? ''}"
  class:active
  class:danger
  style:width="{size}px"
  style:height="{size}px"
  aria-label={label}
  aria-pressed={active ? true : undefined}
  use:tooltip={tip ? { text: label, side: tipSide } : null}
>
  {#if Icon}<Icon size={iconSize} strokeWidth={2} fill={filled ? "currentColor" : "none"} />{/if}
  {@render children?.()}
</button>

<style>
  .ib {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
    position: relative;
    transition:
      color var(--t-fast) var(--ease),
      background-color var(--t-fast) var(--ease);
  }
  .ib:hover:not(:disabled) {
    color: var(--interactive-hover);
  }
  .ib.active {
    color: var(--interactive-active);
  }
  .ib.danger {
    color: var(--danger);
  }
  .ib:disabled {
    opacity: 0.4;
  }
</style>
