<!-- Choix exclusif avec description (capture 33, « Profil d'entrée audio »). -->
<script lang="ts" generics="V">
  let { value, options, label, onchange, disabled = false }: { value: V; options: { value: V; label: string; text?: string }[]; label: string; onchange: (v: V) => void; disabled?: boolean } = $props();
  const name = $props.id();
</script>

<div role="radiogroup" aria-label={label} class="group">
  {#each options as o (o.value)}
    <label class={{ disabled }}>
      <input type="radio" {name} checked={o.value === value} {disabled} onchange={() => onchange(o.value)} />
      <span class="dot" aria-hidden="true"></span>
      <span class="txt">
        <span class="l">{o.label}</span>
        {#if o.text}<span class="t">{o.text}</span>{/if}
      </span>
    </label>
  {/each}
</div>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  label {
    display: flex;
    gap: 12px;
    cursor: pointer;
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
  .dot {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--text-faint);
  }
  input:checked + .dot {
    border: 6px solid var(--accent);
    background: var(--white);
  }
  input:focus-visible + .dot {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .txt {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .l {
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .t {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
</style>
