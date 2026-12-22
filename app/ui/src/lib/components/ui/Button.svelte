<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Variant = "primary" | "secondary" | "danger" | "danger-outline" | "success" | "ghost" | "link" | "outline";
  let {
    variant = "primary",
    size = "md",
    loading = false,
    full = false,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    variant?: Variant;
    size?: "sm" | "md" | "lg";
    loading?: boolean;
    full?: boolean;
    children?: Snippet;
  } = $props();
</script>

<button {...rest} class="btn {variant} {size} {rest.class ?? ''}" class:full disabled={rest.disabled || loading} aria-busy={loading}>
  {#if loading}
    <span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>
    <span class="sr-only">Chargement</span>
  {:else}
    {@render children?.()}
  {/if}
</button>

<style>
  .btn {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(16px * var(--font-scale));
    white-space: nowrap;
    transition:
      background-color var(--t-fast) var(--ease),
      color var(--t-fast) var(--ease),
      opacity var(--t-fast) var(--ease);
    user-select: none;
  }
  .sm {
    height: 32px;
    padding: 0 12px;
    min-width: 52px;
  }
  .md {
    height: 38px;
    padding: 0 16px;
    min-width: 60px;
  }
  .lg {
    height: 40px;
    padding: 0 16px;
    font-size: var(--fs-16);
  }
  .full {
    width: 100%;
  }
  .primary {
    background: var(--accent);
    color: var(--white);
  }
  .primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .primary:active:not(:disabled) {
    background: var(--accent-active);
  }
  .secondary {
    background: var(--bg-button-secondary);
    border: 1px solid var(--line-button);
    color: var(--text-normal);
  }
  .secondary:hover:not(:disabled) {
    background: var(--bg-button-secondary-hover);
  }
  .danger {
    background: var(--danger-strong);
    color: var(--white);
  }
  .danger:hover:not(:disabled) {
    background: #b52531;
  }
  .danger-outline {
    background: var(--bg-button-secondary);
    border: 1px solid var(--line-button);
    color: var(--danger-text);
  }
  .danger-outline:hover:not(:disabled) {
    background: var(--danger-strong);
    color: var(--white);
  }
  .success {
    background: #248046;
    color: var(--white);
  }
  .success:hover:not(:disabled) {
    background: #1a6535;
  }
  .ghost {
    background: transparent;
    color: var(--text-normal);
  }
  .ghost:hover:not(:disabled) {
    text-decoration: underline;
  }
  .link {
    background: transparent;
    color: var(--link);
    padding: 0 4px;
    height: auto;
    min-width: 0;
  }
  .link:hover:not(:disabled) {
    text-decoration: underline;
  }
  .outline {
    background: transparent;
    color: var(--text-normal);
    border: 1px solid var(--line-input);
  }
  .outline:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .btn:disabled {
    opacity: 0.5;
  }
  .dots {
    display: inline-flex;
    gap: 4px;
  }
  .dots i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
    animation: pulse 1s infinite ease-in-out;
  }
  .dots i:nth-child(2) {
    animation-delay: 0.15s;
  }
  .dots i:nth-child(3) {
    animation-delay: 0.3s;
  }
  @keyframes pulse {
    0%,
    100% {
      opacity: 0.3;
      transform: scale(0.8);
    }
    50% {
      opacity: 1;
      transform: scale(1);
    }
  }
</style>
