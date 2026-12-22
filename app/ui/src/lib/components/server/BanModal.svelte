<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Select from "../ui/Select.svelte";
  import TextArea from "../ui/TextArea.svelte";
  let { serverId, userId, onclose }: { serverId: string; userId: string; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  const name = core.displayName(userId, serverId);
  let reason = $state("");
  let seconds = $state(0);
  let busy = $state(false);
  async function go() {
    busy = true;
    try {
      await core.backend.banMember({ serverId, userId, reason: reason.trim() || undefined, deleteMessagesSeconds: seconds });
      ui.toast("success", `${name} est banni du serveur.`);
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Bannir {name}" subtitle="{name} ne pourra plus rejoindre ce serveur avec cette identité. Dès maintenant, son appli ne reçoit plus rien du serveur et efface ce qu'elle en gardait." {onclose}>
  <div class="f">
    <div>
      <div class="l">Supprimer ses messages</div>
      <Select
        label="Supprimer ses messages"
        bind:value={seconds}
        options={[
          { value: 0, label: "Ne rien supprimer" },
          { value: 3600, label: "La dernière heure" },
          { value: 86400, label: "Les dernières 24 heures" },
          { value: 604800, label: "Les 7 derniers jours" },
        ]}
      />
    </div>
    <TextArea label="Raison du bannissement" hint="Affichée dans la liste des bannissements." bind:value={reason} maxlength={512} rows={2} />
  </div>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button variant="danger" size="lg" loading={busy} onclick={go}>Bannir</Button>
  {/snippet}
</Modal>

<style>
  .f {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .l {
    margin-bottom: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
  }
</style>
