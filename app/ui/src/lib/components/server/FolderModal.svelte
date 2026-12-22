<!-- Nom et couleur d'un dossier de serveurs. -->
<script lang="ts">
  import type { ServerFolder } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { folderName, setFolder } from "../../state/order.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Check, Pencil } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  let { folder, onclose }: { folder: ServerFolder; onclose: () => void } = $props();
  const COLORS = ["#1abc9c", "#2ecc71", "#3498db", "#9b59b6", "#e91e63", "#f1c40f", "#e67e22", "#e74c3c", "#95a5a6", "#607d8b"];
  // svelte-ignore state_referenced_locally
  let name = $state(folder.name);
  // svelte-ignore state_referenced_locally
  let color = $state(folder.color);
  let picker = $state<HTMLInputElement>();
  const custom = $derived(color && !COLORS.includes(color) ? color : null);
  // svelte-ignore state_referenced_locally
  const auto = folderName({ ...folder, name: "" }).slice(0, 60);

  // Le dossier a disparu pendant ce temps (serveur quitté ou caché).
  $effect(() => {
    if (!core.folders.some((f) => f.id === folder.id)) onclose();
  });
  function save(e: SubmitEvent) {
    e.preventDefault();
    void setFolder(folder.id, { name: name.trim(), color });
    onclose();
  }
</script>

<Modal title="Paramètres du dossier" {onclose}>
  <form id="folder" onsubmit={save}>
    <TextInput label="Nom du dossier" bind:value={name} maxlength={32} placeholder={auto} data-autofocus autocomplete="off" />
    <div>
      <div class="l">Couleur du dossier</div>
      <div class="colors">
        <button type="button" class="none" aria-label="Aucune couleur" aria-pressed={!color} use:tooltip={"Par défaut"} onclick={() => (color = null)}>{#if !color}<Check size={14} strokeWidth={3} />{/if}</button>
        {#each COLORS as c (c)}
          <button type="button" aria-label="Couleur {c}" aria-pressed={color === c} style:background={c} onclick={() => (color = c)}>{#if color === c}<Check size={14} strokeWidth={3} />{/if}</button>
        {/each}
        <button type="button" class="pen" aria-label="Couleur personnalisée" aria-pressed={!!custom} use:tooltip={"Couleur personnalisée"} style:background={custom ?? "transparent"} onclick={() => picker?.click()}><Pencil size={12} /></button>
        <input bind:this={picker} type="color" value={color ?? "#95a5a6"} tabindex="-1" aria-hidden="true" oninput={(e) => (color = e.currentTarget.value)} />
      </div>
    </div>
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="folder" size="lg">Enregistrer</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .l {
    margin-bottom: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .colors {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .colors button {
    width: 24px;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    color: var(--white);
  }
  .colors .none {
    background: var(--bg-button-secondary-hover);
  }
  .colors .pen {
    border: 1px solid var(--line-input);
  }
  input[type="color"] {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
</style>
