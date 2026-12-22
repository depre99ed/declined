<!-- Texte sur plusieurs lignes, avec compteur de caractères restants. -->
<script lang="ts">
  let { value = $bindable(""), label, hint, maxlength, rows = 3, placeholder, disabled = false }: { value?: string; label: string; hint?: string; maxlength?: number; rows?: number; placeholder?: string; disabled?: boolean } = $props();
  const uid = $props.id();
</script>

<div class="field">
  <label class="label" for="ta-{uid}">{label}</label>
  {#if hint}<p>{hint}</p>{/if}
  <div class="box">
    <textarea id="ta-{uid}" class="scroll" bind:value {rows} {maxlength} {placeholder} {disabled}></textarea>
    {#if maxlength}<span class="count tabular" aria-hidden="true">{maxlength - value.length}</span>{/if}
  </div>
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .label {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  p {
    margin-top: -4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .box {
    position: relative;
  }
  textarea {
    display: block;
    width: 100%;
    resize: none;
    padding: 10px 44px 10px 12px;
    border: 1px solid var(--line-field);
    border-radius: var(--r-8);
    background: var(--bg-input-alt);
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  textarea:focus-visible {
    outline: none;
    border-color: var(--accent);
    border-radius: var(--r-8);
  }
  textarea::placeholder {
    color: var(--text-placeholder);
  }
  .count {
    position: absolute;
    right: 12px;
    bottom: 8px;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
