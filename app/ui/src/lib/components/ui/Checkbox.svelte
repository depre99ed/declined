<script lang="ts">
  import type { Snippet } from "svelte";
  import { Check } from "../../icons";
  let { checked = $bindable(false), disabled = false, children, onchange }: { checked?: boolean; disabled?: boolean; children?: Snippet; onchange?: (v: boolean) => void } = $props();
</script>

<label class="cb" class:disabled>
  <input type="checkbox" bind:checked {disabled} onchange={() => onchange?.(checked)} />
  <span class="box" class:on={checked} aria-hidden="true">
    {#if checked}<Check size={16} strokeWidth={3} />{/if}
  </span>
  {#if children}<span class="text">{@render children()}</span>{/if}
</label>

<style>
  .cb {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    cursor: pointer;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .box {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 6px;
    border: 1px solid var(--interactive-normal);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--white);
    transition:
      background-color var(--t-fast) var(--ease),
      border-color var(--t-fast) var(--ease);
  }
  .box.on {
    background: var(--accent);
    border-color: var(--accent);
  }
  input:focus-visible + .box {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
