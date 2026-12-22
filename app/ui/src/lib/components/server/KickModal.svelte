<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextArea from "../ui/TextArea.svelte";
  let { serverId, userId, onclose }: { serverId: string; userId: string; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  const name = core.displayName(userId, serverId);
  let reason = $state("");
  let busy = $state(false);
  async function go() {
    busy = true;
    try {
      await core.backend.kickMember({ serverId, userId, reason: reason.trim() || undefined });
      ui.toast("success", `${name} ne fait plus partie du serveur.`);
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Expulser {name} du serveur" subtitle="{name} pourra revenir avec une nouvelle invitation. Dès maintenant, son appli ne reçoit plus rien du serveur et efface ce qu'elle en gardait." {onclose}>
  <TextArea label="Raison de l'expulsion" hint="Visible dans le journal des actions du serveur." bind:value={reason} maxlength={512} rows={2} />
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button variant="danger" size="lg" loading={busy} onclick={go}>Expulser</Button>
  {/snippet}
</Modal>
