<!-- Céder la propriété d'un serveur à un membre : on ne peut pas la reprendre soi-même, d'où la case à cocher. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Notice from "../ui/Notice.svelte";
  import UserTag from "../user/UserTag.svelte";
  let { serverId, userId, onclose }: { serverId: string; userId: string; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  const server = core.server(serverId)?.name ?? "";
  // svelte-ignore state_referenced_locally
  const name = core.displayName(userId, serverId);
  const user = $derived(core.user(userId));
  let sure = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  async function go() {
    busy = true;
    error = null;
    try {
      await core.backend.transferOwnership({ serverId, userId });
      ui.toast("success", `« ${server} » appartient maintenant à ${name}.`);
      onclose();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Céder « {server} »" {onclose}>
  <div class="f">
    <div class="who">
      <Avatar src={core.avatarUrl(userId, serverId)} size={48} alt="" />
      <div>
        <div class="big">{name}</div>
        <div class="small"><UserTag username={user?.username} tag={user?.tag} /></div>
      </div>
    </div>
    <Notice tone="danger">Cette personne aura tous les droits : gérer les salons et les rôles, t'expulser, supprimer le serveur. Tu ne pourras pas reprendre la propriété toi-même.</Notice>
    <Checkbox bind:checked={sure}>Je comprends que « {server} » appartiendra à {name}.</Checkbox>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </div>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button variant="danger" size="lg" loading={busy} disabled={!sure} onclick={go}>Céder le serveur</Button>
  {/snippet}
</Modal>

<style>
  .f {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .big {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-strong);
  }
  .small {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
