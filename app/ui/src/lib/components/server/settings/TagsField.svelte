<!-- Étiquettes d'un forum : 20 au plus, renommées ou retirées sans toucher aux autres. -->
<script lang="ts">
  import { X } from "../../../icons";
  import Button from "../../ui/Button.svelte";
  import TextInput from "../../ui/TextInput.svelte";

  type Tag = { id: number | null; name: string };
  let { value, onchange }: { value: Tag[]; onchange: (tags: Tag[]) => void } = $props();
  let fresh = $state("");

  function add(e?: Event) {
    e?.preventDefault();
    const name = fresh.trim();
    if (!name || value.length >= 20 || value.some((t) => t.name.toLowerCase() === name.toLowerCase())) return;
    onchange([...value, { id: null, name }]);
    fresh = "";
  }
</script>

<div>
  <div class="l">Étiquettes</div>
  <p>Chaque sujet peut en porter cinq. {value.length} / 20</p>
  {#if value.length}
    <ul>
      {#each value as t, i (i)}
        <li>
          <input value={t.name} maxlength="20" aria-label="Nom de l'étiquette {t.name}" oninput={(e) => onchange(value.map((x, n) => (n === i ? { ...x, name: e.currentTarget.value } : x)))} />
          <button type="button" aria-label="Retirer l'étiquette {t.name}" onclick={() => onchange(value.filter((_, n) => n !== i))}><X size={16} /></button>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="add">
    <div class="grow"><TextInput label="Nouvelle étiquette" bind:value={fresh} maxlength={20} onkeydown={(e) => e.key === "Enter" && add(e)} /></div>
    <Button variant="secondary" onclick={add} disabled={!fresh.trim() || value.length >= 20}>Ajouter</Button>
  </div>
</div>

<style>
  .l {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  p {
    margin: 4px 0 8px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
    font-variant-numeric: tabular-nums;
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 12px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 32px;
    padding: 0 4px 0 8px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
  }
  li:focus-within {
    border-color: var(--accent);
  }
  input {
    field-sizing: content;
    min-width: 48px;
    border: 0;
    outline: none;
    background: none;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  li button {
    display: flex;
    color: var(--interactive-normal);
  }
  li button:hover {
    color: var(--danger-text);
  }
  .add {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
</style>
