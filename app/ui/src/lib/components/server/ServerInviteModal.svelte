<script lang="ts">
  import type { Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import Modal from "../ui/Modal.svelte";
  import InviteCreator from "../verify/InviteCreator.svelte";
  let { server, channelId, onclose }: { server: Server; channelId?: string; onclose: () => void } = $props();
  const channel = $derived(core.channel(channelId));
</script>

<Modal title="Inviter des amis sur {server.name}" subtitle={channel ? `Les destinataires arriveront dans #${channel.name}.` : "Les destinataires compareront des mots de vérification avec toi avant d'entrer."} size="md" {onclose}>
  <InviteCreator kind="server" serverId={server.id} {channelId} />
</Modal>
