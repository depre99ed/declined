<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  let { serverId, onclose }: { serverId: string; onclose: () => void } = $props();
  let name = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    busy = true;
    try {
      await core.backend.createCategory({ serverId, name: name.trim() });
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Créer une catégorie" {onclose}>
  <form id="create-cat" onsubmit={create}><TextInput label="Nom de la catégorie" bind:value={name} maxlength={100} placeholder="Nouvelle catégorie" {error} data-autofocus autocomplete="off" /></form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="create-cat" size="lg" disabled={!name.trim()} loading={busy}>Créer la catégorie</Button>
  {/snippet}
</Modal>
