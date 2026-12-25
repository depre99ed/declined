<!-- « Attention, il reste des modifications non enregistrées ! » : apparaît en bas, vire au rouge si on tente de partir. -->
<script lang="ts">
  import type { Guard } from "../../state/draft.svelte";
  import Button from "./Button.svelte";
  let { guard }: { guard: Guard } = $props();
  const p = $derived(guard.pending);
  let alert = $state(false);
  $effect(() => {
    if (!guard.nudge) return;
    alert = true;
    const t = setTimeout(() => (alert = false), 1200);
    return () => clearTimeout(t);
  });
</script>

{#if p?.dirty}
  <div class={["bar", { alert }]} role="status">
    <span class="msg">{p.blocked || "Attention, il reste des modifications non enregistrées\u00a0!"}</span>
    <Button variant="ghost" onclick={p.reset} disabled={p.saving}>Réinitialiser</Button>
    <Button variant="success" size="sm" onclick={p.save} loading={p.saving} disabled={!!p.blocked}>Enregistrer</Button>
  </div>
{/if}

<style>
  :global([data-mobile]) .bar {
    flex-wrap: wrap;
    padding: 12px;
    border-radius: 20px;
    background: var(--m-composer);
  }
  :global([data-mobile]) .bar.alert {
    background: var(--danger-strong);
  }
  :global([data-mobile]) .msg {
    flex-basis: 100%;
    font-size: var(--fs-14);
  }
  :global([data-mobile]) .bar > :global(.btn) {
    flex: 1;
    height: 44px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 52px;
    padding: 8px 10px 8px 16px;
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    box-shadow: var(--shadow-high);
    animation: up var(--t-mid) var(--ease);
    transition:
      background-color var(--t-fast) var(--ease),
      border-color var(--t-fast) var(--ease);
  }
  .alert {
    background: var(--danger-strong);
    border-color: var(--danger-strong);
    color: var(--white);
  }
  .msg {
    flex: 1;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  @keyframes up {
    from {
      opacity: 0;
      transform: translateY(16px);
    }
  }
</style>
