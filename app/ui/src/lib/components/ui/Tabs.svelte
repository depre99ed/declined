<!-- Onglets d'en-tête façon Discord (Amis : En ligne / Tous / En attente...). -->
<script lang="ts" generics="V extends string">
  let { value = $bindable(), tabs, label, onchange }: { value: V; tabs: { value: V; label: string; badge?: number; primary?: boolean }[]; label: string; onchange?: (v: V) => void } = $props();

  function key(e: KeyboardEvent, i: number) {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
    const n = (i + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
    value = tabs[n].value;
    onchange?.(value);
    ((e.currentTarget as HTMLElement).parentElement?.children[n] as HTMLElement | undefined)?.focus();
  }
</script>

<div class="tabs" role="tablist" aria-label={label}>
  {#each tabs as t, i (t.value)}
    <button
      type="button"
      role="tab"
      class="tab"
      class:selected={value === t.value}
      class:primary={t.primary}
      aria-selected={value === t.value}
      tabindex={value === t.value ? 0 : -1}
      onclick={() => {
        value = t.value;
        onchange?.(t.value);
      }}
      onkeydown={(e) => key(e, i)}
    >
      {t.label}
      {#if t.badge}<span class="badge tabular">{t.badge}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .tabs {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border-radius: var(--r-8);
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--interactive-normal);
    white-space: nowrap;
    transition:
      background-color var(--t-fast) var(--ease),
      color var(--t-fast) var(--ease);
  }
  .tab:hover {
    background: var(--bg-hover);
    color: var(--interactive-hover);
  }
  .tab.selected {
    background: var(--bg-tab-selected);
    color: var(--interactive-active);
  }
  .tab.primary {
    background: var(--accent);
    color: var(--white);
  }
  .tab.primary:hover {
    background: var(--accent-hover);
  }
  .tab.primary.selected {
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .badge {
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--danger);
    color: var(--white);
    font-size: calc(12px * var(--font-scale));
    font-weight: 700;
    line-height: calc(16px * var(--font-scale));
    text-align: center;
  }
</style>
