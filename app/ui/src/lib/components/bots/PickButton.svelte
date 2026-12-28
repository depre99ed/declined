<!-- Menu déroulant d'un bot : bouton, puis liste. -->
<script lang="ts">
  import { ChevronDown } from "../../icons";
  import Popout from "../ui/Popout.svelte";
  import PickList from "./PickList.svelte";
  import type { Pick } from "./picks";
  let { label, items, value = $bindable([]), placeholder = "Choisis", min = 1, max = 1, disabled = false, onpick }: { label: string; items: Pick[]; value?: string[]; placeholder?: string; min?: number; max?: number; disabled?: boolean; onpick?: (v: string[]) => void } = $props();
  let anchor = $state<HTMLButtonElement>();
  let open = $state(false);
  const shown = $derived(value.map((v) => items.find((i) => i.value === v)?.label ?? "?").join(", "));
</script>

<button type="button" class="sel" bind:this={anchor} {disabled} aria-haspopup="listbox" aria-expanded={open} aria-label="{label} : {shown || placeholder}" onclick={() => (open = !open)}>
  <span class="ellipsis" class:ph={!shown}>{shown || placeholder}</span>
  <ChevronDown size={18} />
</button>
{#if open}
  <Popout {anchor} side="bottom" align="start" {label} onclose={() => (open = false)}>
    <PickList {items} {value} {min} {max} onpick={(v) => ((value = v), (open = false), onpick?.(v))} />
  </Popout>
{/if}

<style>
  .sel {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    max-width: 400px;
    height: 40px;
    padding: 0 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .sel:hover:not(:disabled) {
    border-color: var(--interactive-muted);
  }
  .sel:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .ph {
    color: var(--text-muted);
  }
</style>
