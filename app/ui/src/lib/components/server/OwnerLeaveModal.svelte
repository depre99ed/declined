<!-- « Quitter le serveur » chez la personne propriétaire : le céder, ou le supprimer. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { openServerSettings } from "../../open";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import DeleteServerModal from "./DeleteServerModal.svelte";
  let { serverId, onclose }: { serverId: string; onclose: () => void } = $props();
  const server = $derived(core.server(serverId));
  const alone = $derived((server?.members.length ?? 0) < 2);
</script>

<Modal title="Ce serveur est à toi" {onclose}>
  <p>
    {#if alone}
      Tu es la seule personne de « {server?.name} ». Pour partir, supprime-le.
    {:else}
      Pour quitter « {server?.name} », cède-le d'abord à un membre : dans la liste des membres, la couronne à côté de son nom. Tu peux aussi supprimer le serveur pour tout le monde.
    {/if}
  </p>
  {#snippet footer()}
    <Button
      variant={alone ? "danger" : "secondary"}
      size="lg"
      onclick={() => {
        onclose();
        ui.openModal(DeleteServerModal, { serverId });
      }}>Supprimer le serveur</Button
    >
    {#if !alone}
      <Button
        size="lg"
        data-autofocus
        onclick={() => {
          onclose();
          openServerSettings(serverId, "members");
        }}>Choisir un membre</Button
      >
    {/if}
  {/snippet}
</Modal>

<style>
  p {
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-normal);
  }
</style>
