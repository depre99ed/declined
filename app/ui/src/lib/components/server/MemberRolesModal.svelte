<!-- Rôles d'un membre : cases à cocher, limitées aux rôles que je peux gérer. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { canManageRole, rankedRoles } from "../../util/permissions";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  let { serverId, userId, onclose }: { serverId: string; userId: string; onclose: () => void } = $props();
  const server = $derived(core.server(serverId));
  // svelte-ignore state_referenced_locally
  let ids = $state([...(core.member(serverId, userId)?.roleIds ?? [])]);
  let busy = $state(false);
  async function save() {
    busy = true;
    try {
      await core.backend.setMemberRoles({ serverId, userId, roleIds: $state.snapshot(ids) });
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Rôles de {core.displayName(userId, serverId)}" {onclose}>
  <ul>
    {#each server ? rankedRoles(server) : [] as r (r.id)}
      <li>
        <Checkbox disabled={!server || !canManageRole(server, r)} bind:checked={() => ids.includes(r.id), (v) => (ids = v ? [...ids, r.id] : ids.filter((x) => x !== r.id))}>
          <span class="r"><i style:background={r.color ?? "var(--status-offline)"}></i>{r.name}</span>
        </Checkbox>
      </li>
    {:else}
      <li class="none">Ce serveur n'a pas encore de rôle.</li>
    {/each}
  </ul>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button size="lg" loading={busy} onclick={save}>Enregistrer</Button>
  {/snippet}
</Modal>

<style>
  li {
    padding: 10px 8px;
    border-radius: var(--r-8);
  }
  li:hover {
    background: var(--bg-nav-hover);
  }
  .r {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
  }
  i {
    width: 12px;
    height: 12px;
    border-radius: 50%;
  }
  .none {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
</style>
