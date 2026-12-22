<!-- Liste déroulante : bouton + menu façon Discord. -->
<script lang="ts" generics="V">
  import { ChevronDown } from "../../icons";
  import { ui } from "../../state/ui.svelte";
  let { value = $bindable(), options, label, onchange }: { value: V; options: { value: V; label: string }[]; label: string; onchange?: (v: V) => void } = $props();
  let btn = $state<HTMLButtonElement>();
  const current = $derived(options.find((o) => o.value === value)?.label ?? "");

  function open() {
    if (!btn) return;
    const r = btn.getBoundingClientRect();
    ui.contextMenu = {
      x: r.left,
      y: r.bottom + 4,
      label,
      items: options.map((o) => ({
        label: o.label,
        checked: o.value === value,
        radio: true,
        onclick: () => {
          value = o.value;
          onchange?.(o.value);
        },
      })),
    };
  }
</script>

<button type="button" class="select" bind:this={btn} aria-haspopup="menu" aria-label="{label} : {current}" onclick={open}>
  <span class="ellipsis">{current}</span>
  <ChevronDown size={18} />
</button>

<style>
  .select {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
    height: 40px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
    color: var(--text-normal);
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .select:hover {
    border-color: var(--line-input);
  }
</style>
