<script lang="ts">
  import Modal from "../ui/Modal.svelte";
  import InviteCreator from "./InviteCreator.svelte";
  let { onclose }: { onclose: () => void } = $props();
</script>

<Modal title="Créer mon code d'invitation" subtitle="Un code par personne, à usage unique de préférence. Il ne contient aucune donnée personnelle." size="md" {onclose}>
  <InviteCreator kind="friend" />
</Modal>
