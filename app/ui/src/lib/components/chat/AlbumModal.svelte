<!-- Album d'une conversation : photos et vidéos, des plus récentes aux plus anciennes, par mois. -->
<script lang="ts">
  import Modal from "../ui/Modal.svelte";
  import AlbumGrid from "./AlbumGrid.svelte";
  let { channelId, serverId, onclose }: { channelId: string; serverId: string | null; onclose: () => void } = $props();
</script>

<Modal title="Album" size="lg" {onclose}>
  <AlbumGrid {channelId} {serverId} {onclose} />
</Modal>
