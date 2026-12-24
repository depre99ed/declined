<!-- Rôles (capture 25) : permissions par défaut, recherche, liste réordonnable, puis éditeur. -->
<script lang="ts">
  import type { Role, Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui, type MenuItem } from "../../../state/ui.svelte";
  import { canManageRole, rankedRoles } from "../../../util/permissions";
  import { copyId } from "../../../menus";
  import { ChevronRight, ChevronUp, ChevronDown, Ellipsis, GripVertical, IdCard, Pencil, Search, ShieldIcon, Trash2, UserRound, Users, Lock } from "../../../icons";
  import Button from "../../ui/Button.svelte";
  import TextInput from "../../ui/TextInput.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import PageHead from "./PageHead.svelte";
  import RoleEditor from "./RoleEditor.svelte";

  let { server, roleId = $bindable() }: { server: Server; roleId: string | null } = $props();
  let query = $state("");
  let busy = $state(false);
  let drag = $state<string | null>(null);
  let overId = $state<string | null>(null);
  let after = $state(false);

  const roles = $derived(rankedRoles(server));
  const shown = $derived(roles.filter((r) => r.name.toLowerCase().includes(query.trim().toLowerCase())));
  const count = (r: Role) => server.members.filter((m) => m.roleIds.includes(r.id)).length;

  async function create() {
    busy = true;
    try {
      const r = await core.backend.createRole({ serverId: server.id, name: "nouveau rôle" });
      roleId = r.id;
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
  async function order(ids: string[]) {
    try {
      await core.backend.reorderRoles({ serverId: server.id, roleIds: ids });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
  function move(r: Role, by: number) {
    const ids = roles.map((x) => x.id);
    const i = ids.indexOf(r.id);
    const j = i + by;
    if (j < 0 || j >= ids.length || !canManageRole(server, roles[j])) return;
    [ids[i], ids[j]] = [ids[j], ids[i]];
    void order(ids);
  }
  function drop() {
    const target = roles.find((r) => r.id === overId);
    if (drag && target && drag !== overId && canManageRole(server, target)) {
      const ids = roles.map((r) => r.id).filter((id) => id !== drag);
      ids.splice(ids.indexOf(target.id) + (after ? 1 : 0), 0, drag);
      void order(ids);
    }
    drag = overId = null;
  }
  function menu(e: MouseEvent, r: Role) {
    const ok = canManageRole(server, r);
    const i = roles.findIndex((x) => x.id === r.id);
    const items: MenuItem[] = [
      { label: "Modifier", icon: Pencil, onclick: () => (roleId = r.id) },
      { label: "Monter", icon: ChevronUp, disabled: !ok || i === 0 || !canManageRole(server, roles[i - 1]), onclick: () => move(r, -1) },
      { label: "Descendre", icon: ChevronDown, disabled: !ok || i === roles.length - 1, onclick: () => move(r, 1) },
      { kind: "separator" },
      { label: "Copier l'identifiant du rôle", icon: IdCard, onclick: () => copyId(r.id) },
      { label: "Supprimer", icon: Trash2, danger: true, disabled: !ok, onclick: () => remove(r) },
    ];
    ui.openContextMenu(e, items, `Actions sur ${r.name}`);
  }
  function remove(r: Role) {
    ui.openModal(ConfirmModal, {
      title: "Supprimer le rôle",
      text: `Supprimer « ${r.name} » ? Les membres qui l'ont perdront ses permissions. Cette action est irréversible.`,
      confirm: "Supprimer",
      danger: true,
      onconfirm: async () => {
        await core.backend.deleteRole({ serverId: server.id, roleId: r.id });
        if (roleId === r.id) roleId = null;
      },
    });
  }
</script>

{#if roleId && server.roles.some((r) => r.id === roleId)}
  <RoleEditor {server} bind:roleId oncreate={create} onmenu={menu} {busy} />
{:else}
  <PageHead title="Rôles" text="Un rôle regroupe des membres et leur donne des permissions." />
  <button type="button" class="def" onclick={() => (roleId = server.id)}>
    <span class="di"><Users size={18} /></span>
    <span class="dt"><b>Permissions par défaut</b><small>@everyone · s'applique à tous les membres du serveur</small></span>
    <ChevronRight size={20} />
  </button>
  <div class="tools">
    <div class="s"><TextInput icon={Search} bind:value={query} placeholder="Rechercher des rôles" aria-label="Rechercher des rôles" /></div>
    <Button size="sm" loading={busy} onclick={create}>Créer un rôle</Button>
  </div>
  <p class="tip">Un membre prend la couleur de son rôle coloré le plus haut dans cette liste. Fais glisser les rôles pour les réorganiser ; tu peux gérer ceux qui sont sous le tien.</p>
  {#if roles.length}
    <div class="th"><span>Rôles – {roles.length}</span><span>Membres</span></div>
    <ul>
      {#each shown as r (r.id)}
        {@const ok = canManageRole(server, r)}
        <li
          class={{ dragging: drag === r.id, before: overId === r.id && !after && drag !== r.id, after: overId === r.id && after && drag !== r.id }}
          draggable={ok && !query}
          ondragstart={(e) => {
            drag = r.id;
            if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
          }}
          ondragover={(e) => {
            if (!drag || !ok) return;
            e.preventDefault();
            const b = e.currentTarget.getBoundingClientRect();
            overId = r.id;
            after = e.clientY > b.top + b.height / 2;
          }}
          ondrop={(e) => {
            e.preventDefault();
            drop();
          }}
          ondragend={() => (drag = overId = null)}
        >
          <span class="grip" aria-hidden="true">{#if ok && !query}<GripVertical size={16} />{/if}</span>
          <button type="button" class="rn" onclick={() => (roleId = r.id)}>
            <span class="sh" style:color={r.color ?? "var(--interactive-normal)"}><ShieldIcon size={20} fill="currentColor" /></span>
            <span class="ellipsis">{r.name}</span>
            {#if !ok}<Lock size={14} />{/if}
          </button>
          <span class="cnt tabular">{count(r)} <UserRound size={18} /></span>
          <span class="acts">
            <button type="button" aria-label="Modifier {r.name}" onclick={() => (roleId = r.id)}><Pencil size={18} /></button>
            <button type="button" aria-label="Actions sur {r.name}" onclick={(e) => menu(e, r)}><Ellipsis size={18} /></button>
          </span>
        </li>
      {:else}
        <li class="none">Aucun rôle ne correspond à « {query} ».</li>
      {/each}
    </ul>
  {:else}
    <p class="none">Aucun rôle pour le moment. Tout le monde a les permissions par défaut.</p>
  {/if}
{/if}

<style>
  .def {
    display: flex;
    align-items: center;
    gap: 16px;
    width: 100%;
    height: 74px;
    padding: 0 24px 0 16px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-card);
    color: var(--interactive-normal);
  }
  .def:hover {
    background: var(--bg-hover);
  }
  .di {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: var(--wash, none) var(--bg-app);
  }
  .dt {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .dt b {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .dt small {
    font-size: var(--fs-12);
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-top: 32px;
  }
  .s {
    flex: 1;
  }
  .tip {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
  .th,
  li {
    display: grid;
    grid-template-columns: 1fr 200px 120px;
    align-items: center;
  }
  .th {
    margin-top: 32px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--line-input);
    font-size: var(--fs-14);
    font-weight: 500;
  }
  li {
    position: relative;
    height: 61px;
    border-bottom: 1px solid var(--line-input);
  }
  li.dragging {
    opacity: 0.4;
  }
  li.before::before,
  li.after::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    height: 2px;
    background: var(--accent);
  }
  li.before::before {
    top: -1px;
  }
  li.after::after {
    bottom: -1px;
  }
  .grip {
    position: absolute;
    left: -20px;
    color: var(--text-faint);
    opacity: 0;
    cursor: grab;
  }
  li:hover .grip {
    opacity: 1;
  }
  .rn {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    height: 100%;
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .rn :global(svg) {
    flex: none;
  }
  .sh {
    display: flex;
  }
  .cnt {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-16);
    color: var(--interactive-normal);
  }
  .acts {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .acts button {
    width: 40px;
    height: 40px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--line-button);
    border-radius: var(--r-8);
    background: var(--bg-button-secondary);
    color: var(--text-normal);
  }
  .acts button:hover {
    background: var(--bg-button-secondary-hover);
  }
  .none {
    display: block;
    height: auto;
    padding: 24px 0;
    border: 0;
    font-size: var(--fs-16);
    color: var(--text-muted);
  }
</style>
