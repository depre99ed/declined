<script lang="ts">
  import type { Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { vp } from "../../state/viewport.svelte";
  import Modal from "../ui/Modal.svelte";
  import InviteFriends from "../mobile/InviteFriends.svelte";
  import InviteCreator from "../verify/InviteCreator.svelte";
  let { server, channelId, onclose }: { server: Server; channelId?: string; onclose: () => void } = $props();
  const channel = $derived(core.channel(channelId));
  let sent = $state(0); // la liste des codes actifs se relit
</script>

<Modal title="Inviter des amis sur {server.name}" subtitle={channel ? `Les destinataires arriveront dans #${channel.name}.` : "Les destinataires compareront des mots de vérification avec toi avant d'entrer."} size="md" {onclose}>
  {#if vp.mobile}
    {#if server.separateIdentity}
      <!-- Écrire à un ami depuis mon identité habituelle relierait les deux : un code seulement. -->
      <p class="why">Tu es ici sous une autre identité : envoie le code toi-même, pour ne pas relier les deux.</p>
    {:else}
      <InviteFriends {server} {channelId} onsent={() => sent++} />
    {/if}
    <h3 class="or">Partager un code</h3>
  {/if}
  <InviteCreator kind="server" serverId={server.id} {channelId} stamp={sent} />
</Modal>

<style>
  .why {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .or {
    margin: 24px 0 12px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
  }
</style>
