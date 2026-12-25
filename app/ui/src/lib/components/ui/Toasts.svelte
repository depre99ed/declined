<script lang="ts">
  import { ui } from "../../state/ui.svelte";
  import { Info, TriangleAlert, CircleAlert, Check, X } from "../../icons";
</script>

<div class="toasts" aria-live="polite">
  {#each ui.toasts as t (t.id)}
    <div class="toast {t.level}" role={t.level === "error" ? "alert" : "status"}>
      <span class="ic">
        {#if t.level === "error"}<CircleAlert size={18} />{:else if t.level === "warning"}<TriangleAlert size={18} />{:else if t.level === "success"}<Check size={18} />{:else}<Info size={18} />{/if}
      </span>
      <span class="text">{t.text}</span>
      <button class="x" type="button" aria-label="Fermer la notification" onclick={() => ui.dismissToast(t.id)}><X size={16} /></button>
    </div>
  {/each}
</div>

<style>
  :global([data-mobile]) .toasts {
    top: calc(var(--safe-t) + 8px);
    left: 12px;
    right: 12px;
    transform: none;
  }
  :global([data-mobile]) .toast {
    max-width: 100%;
    border-radius: var(--m-r);
  }
  :global([data-mobile]) .x {
    padding: 12px;
    margin: -10px -8px -10px 0;
  }
  .toasts {
    position: fixed;
    top: 48px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 400;
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: center;
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: 480px;
    padding: 10px 12px;
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    box-shadow: var(--shadow-high);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
    animation: up var(--t-mid) var(--ease);
  }
  .ic {
    display: flex;
    color: var(--accent-text);
  }
  .warning .ic {
    color: var(--warning);
  }
  .error .ic {
    color: var(--danger);
  }
  .success .ic {
    color: var(--success);
  }
  .x {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .x:hover {
    color: var(--interactive-hover);
  }
  @keyframes up {
    from {
      opacity: 0;
      transform: translateY(-8px);
    }
  }
</style>
