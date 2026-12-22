<script lang="ts" generics="V">
  import type { Snippet } from "svelte";
  let { group = $bindable(), value, name, children }: { group: V; value: V; name: string; children?: Snippet } = $props();
</script>

<label class="radio" class:on={group === value}>
  <input type="radio" {name} {value} checked={group === value} onchange={() => (group = value)} />
  <span class="dot" aria-hidden="true"></span>
  <span class="text">{@render children?.()}</span>
</label>

<style>
  .radio {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--r-8);
    background: var(--bg-hover);
    cursor: pointer;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-muted);
  }
  .radio.on {
    color: var(--text-normal);
    background: var(--bg-selected);
  }
  input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .dot {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 2px solid var(--interactive-normal);
    flex: none;
  }
  .on .dot {
    border: 6px solid var(--accent);
    background: var(--white);
  }
  input:focus-visible + .dot {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
