<!-- Nombre entier : enregistré à la validation, ramené dans ses limites. -->
<script lang="ts">
  let { label, value, min, max, onchange }: { label: string; value: number; min: number; max: number; onchange: (v: number) => void } = $props();
  let text = $state("");
  $effect(() => void (text = String(value)));
  function save() {
    const n = Math.round(Number(text.replace(",", ".")));
    const v = Number.isFinite(n) && text.trim() ? Math.min(max, Math.max(min, n)) : value;
    text = String(v);
    if (v !== value) onchange(v);
  }
</script>

<input class="tabular" inputmode="numeric" aria-label={label} bind:value={text} onblur={save} onkeydown={(e) => e.key === "Enter" && save()} />

<style>
  input {
    width: 96px;
    height: 40px;
    padding: 0 12px;
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
    background: var(--bg-input-alt);
    color: var(--text-normal);
    font-size: var(--fs-16);
    text-align: right;
  }
</style>
