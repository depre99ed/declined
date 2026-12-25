<!-- Champ de recherche du téléphone : 40 px, loupe à gauche, croix quand il est rempli. -->
<script lang="ts">
  import { Search, X } from "../../icons";
  let { value = $bindable(""), placeholder, autofocus = false, onsubmit, inputEl = $bindable() }: { value?: string; placeholder: string; autofocus?: boolean; onsubmit?: () => void; inputEl?: HTMLInputElement } = $props();
</script>

<label class="field">
  <Search size={16} />
  <input
    bind:this={inputEl}
    bind:value
    {placeholder}
    aria-label={placeholder}
    type="search"
    enterkeyhint="search"
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    data-autofocus={autofocus || undefined}
    onkeydown={(e) => e.key === "Enter" && (e.preventDefault(), onsubmit?.(), e.currentTarget.blur())}
  />
  {#if value}<button type="button" aria-label="Effacer la recherche" onclick={() => ((value = ""), inputEl?.focus())}><X size={16} /></button>{/if}
</label>

<style>
  .field {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 4px 0 13px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: transparent;
    color: var(--interactive-normal);
  }
  .field:focus-within {
    border-color: var(--accent);
  }
  .field > :global(svg) {
    flex: none;
  }
  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
    outline: none;
    appearance: none;
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  input:focus-visible {
    outline: none;
  }
  input::-webkit-search-cancel-button {
    display: none;
  }
  input::placeholder {
    color: var(--text-placeholder);
  }
  button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
  }
</style>
