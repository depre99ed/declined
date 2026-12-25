<!-- Interrupteur façon Discord (48 × 24). -->
<script lang="ts">
  let { checked = $bindable(false), label, disabled = false, onchange }: { checked?: boolean; label: string; disabled?: boolean; onchange?: (v: boolean) => void } = $props();
</script>

<button
  type="button"
  role="switch"
  class="toggle"
  class:on={checked}
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => {
    checked = !checked;
    onchange?.(checked);
  }}
>
  <span class="knob"></span>
</button>

<style>
  /* Téléphone : 56 × 28, bouton de 20. */
  :global([data-mobile]) .toggle {
    width: 56px;
    height: 28px;
    border-radius: 14px;
  }
  :global([data-mobile]) .toggle::after {
    content: "";
    position: absolute;
    inset: -9px;
  }
  :global([data-mobile]) .knob {
    top: 3px;
    left: 3px;
    width: 20px;
    height: 20px;
  }
  :global([data-mobile]) .on .knob {
    transform: translateX(28px);
  }
  .toggle {
    position: relative;
    flex: none;
    width: 48px;
    height: 24px;
    border-radius: 12px;
    background: var(--bg-toggle-off);
    border: 1px solid var(--line-toggle);
    transition:
      background-color var(--t-mid) var(--ease),
      border-color var(--t-mid) var(--ease);
  }
  .toggle.on {
    background: var(--accent);
    border-color: var(--accent);
  }
  .knob {
    position: absolute;
    top: 2px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--white);
    transition: transform var(--t-mid) var(--ease);
  }
  .on .knob {
    transform: translateX(22px);
  }
  .toggle:disabled {
    opacity: 0.5;
  }
</style>
