<!-- Suppression d'un serveur : il faut recopier son nom. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import Notice from "../ui/Notice.svelte";
  let { serverId, onclose }: { serverId: string; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  const target = core.server(serverId)?.name ?? "";
  let typed = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  async function go(e: SubmitEvent) {
    e.preventDefault();
    if (typed.trim() !== target.trim()) return void (error = "Ce n'est pas le nom du serveur.");
    busy = true;
    try {
      await core.backend.deleteServer({ serverId });
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Supprimer « {target} »" {onclose}>
  <form id="del-server" onsubmit={go}>
    <Notice tone="danger">Les salons, les messages et les rôles seront supprimés pour tous les membres. Cette action est irréversible.</Notice>
    <TextInput label="Saisis le nom du serveur pour confirmer" bind:value={typed} {error} data-autofocus autocomplete="off" spellcheck="false" />
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="del-server" variant="danger" size="lg" loading={busy} disabled={!typed.trim()}>Supprimer le serveur</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
</style>
