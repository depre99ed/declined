<!-- Ajouter des membres à un rôle : recherche + cases à cocher. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Search } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import Avatar from "../ui/Avatar.svelte";
  let { serverId, roleId, onclose }: { serverId: string; roleId: string; onclose: () => void } = $props();
  const server = $derived(core.server(serverId));
  const role = $derived(server?.roles.find((r) => r.id === roleId));
  let query = $state("");
  let picked = $state<string[]>([]);
  let busy = $state(false);
  const list = $derived((server?.members ?? []).filter((m) => !m.roleIds.includes(roleId) && core.displayName(m.userId, serverId).toLowerCase().includes(query.trim().toLowerCase())));
  async function save() {
    busy = true;
    try {
      for (const id of picked) {
        const m = core.member(serverId, id);
        if (m) await core.backend.setMemberRoles({ serverId, userId: id, roleIds: [...m.roleIds, roleId] });
      }
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Ajouter des membres" subtitle="Rôle : {role?.name}" {onclose}>
  <TextInput icon={Search} bind:value={query} placeholder="Rechercher des membres" aria-label="Rechercher des membres" data-autofocus />
  <ul class="scroll-thin">
    {#each list as m (m.userId)}
      <li>
        <Checkbox bind:checked={() => picked.includes(m.userId), (v) => (picked = v ? [...picked, m.userId] : picked.filter((x) => x !== m.userId))}>
          <span class="who"><Avatar src={core.avatarUrl(m.userId)} size={24} alt="" /><span class="ellipsis">{core.displayName(m.userId, serverId)}</span></span>
        </Checkbox>
      </li>
    {:else}
      <li class="none">{query ? `Aucun membre ne correspond à « ${query} ».` : "Tous les membres ont déjà ce rôle."}</li>
    {/each}
  </ul>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button size="lg" disabled={!picked.length} loading={busy} onclick={save}>Ajouter{picked.length ? ` (${picked.length})` : ""}</Button>
  {/snippet}
</Modal>

<style>
  ul {
    height: 280px;
    margin-top: 12px;
  }
  li {
    padding: 8px;
    border-radius: var(--r-8);
  }
  li:hover {
    background: var(--bg-nav-hover);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 20px;
    font-size: var(--fs-16);
  }
  .none {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
</style>
