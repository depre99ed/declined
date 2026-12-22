<!-- Membres (capture 29) : recherche, tri, date d'arrivée, rôles, actions de modération. -->
<script lang="ts">
  import type { Member, Server } from "../../../api/types";
  import { core } from "../../../state/core.svelte";
  import { ui, type MenuItem } from "../../../state/ui.svelte";
  import { shortDate } from "../../../util/format";
  import { canManageRole, outranks, rankedRoles } from "../../../util/permissions";
  import { userMenuItems } from "../../../menus";
  import { openBan, openKick, openMemberRoles, openTransfer } from "../../../open";
  import { tooltip } from "../../../actions/tooltip";
  import { ArrowDownUp, Ellipsis, Plus, Crown, UserMinus, Gavel, Search } from "../../../icons";
  import Avatar from "../../ui/Avatar.svelte";
  import Button from "../../ui/Button.svelte";
  import TextInput from "../../ui/TextInput.svelte";
  import SecurityBadges from "../../user/SecurityBadges.svelte";
  import TimeoutMark from "../../user/TimeoutMark.svelte";
  import UserTag from "../../user/UserTag.svelte";
  import PageHead from "./PageHead.svelte";

  let { server }: { server: Server } = $props();
  let query = $state("");
  let sort = $state<"new" | "old" | "name">("new");
  const labels = { new: "Arrivée récente", old: "Arrivée ancienne", name: "Nom" };
  const person = (id: string) => (core.isMe(id) ? core.me : core.user(id));

  const rows = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = server.members.filter((m) => !q || `${core.displayName(m.userId, server.id)} ${person(m.userId)?.username}#${person(m.userId)?.tag}`.toLowerCase().includes(q));
    return list.sort((a, b) => (sort === "name" ? core.displayName(a.userId, server.id).localeCompare(core.displayName(b.userId, server.id), "fr") : sort === "new" ? b.joinedAt - a.joinedAt : a.joinedAt - b.joinedAt));
  });
  const roles = $derived(rankedRoles(server));
  const mine = (m: Member) => roles.filter((r) => m.roleIds.includes(r.id));
  const owner = $derived(core.isMe(server.ownerId));
  const canRoles = $derived(roles.some((r) => canManageRole(server, r)));

  function sortMenu(e: MouseEvent) {
    const items: MenuItem[] = (["new", "old", "name"] as const).map((k) => ({ label: labels[k], radio: true, checked: sort === k, onclick: () => (sort = k) }));
    ui.openMenuAt((e.currentTarget as HTMLElement).getBoundingClientRect(), items, "Trier", true);
  }
</script>

<PageHead title="Les membres du serveur" />
<div class="bar">
  <h2>{server.members.length} membre{server.members.length > 1 ? "s" : ""}</h2>
  <div class="s"><TextInput size="sm" icon={Search} bind:value={query} placeholder="Rechercher un nom ou un code" aria-label="Rechercher un membre" /></div>
  <Button size="sm" variant="secondary" data-menu-trigger onclick={sortMenu}><ArrowDownUp size={16} /> {labels[sort]}</Button>
</div>
<div role="table" aria-label="Membres">
  <div class="tr th" class:owner role="row"><span role="columnheader">Nom</span><span role="columnheader">Membre depuis</span><span role="columnheader">Rôles</span><span></span></div>
  {#each rows as m (m.userId)}
    {@const u = core.user(m.userId)}
    {@const name = core.displayName(m.userId, server.id)}
    {@const own = mine(m)}
    {@const act = outranks(server, m.userId)}
    <div class="tr" class:owner role="row" tabindex="-1" oncontextmenu={(e) => ui.openContextMenu(e, userMenuItems(m.userId, { serverId: server.id }), name)}>
      <div class="who">
        <Avatar src={core.avatarUrl(m.userId)} size={32} alt="" />
        <div class="n">
          <div class="dn"><span class="ellipsis" style:color={core.roleColor(server.id, m.userId) ?? undefined}>{name}</span>{#if server.ownerId === m.userId}<span class="crown" use:tooltip={"Propriétaire du serveur"}><Crown size={14} /></span>{/if}{#if u}<SecurityBadges user={u} size={14} />{/if}<TimeoutMark serverId={server.id} userId={m.userId} /></div>
          <div class="un ellipsis"><UserTag username={person(m.userId)?.username} tag={person(m.userId)?.tag} /></div>
        </div>
      </div>
      <span class="date tabular">{shortDate(m.joinedAt)}</span>
      <div class="roles">
        {#each own.slice(0, 2) as r (r.id)}<span class="role"><i style:background={r.color ?? "var(--status-offline)"}></i><span class="ellipsis">{r.name}</span></span>{/each}
        {#if own.length > 2}<span class="role" use:tooltip={own.slice(2).map((r) => r.name).join(", ")}>+{own.length - 2}</span>{/if}
        {#if canRoles}<button type="button" class="role add" aria-label="Modifier les rôles de {name}" use:tooltip={"Modifier les rôles"} onclick={() => openMemberRoles(server.id, m.userId)}><Plus size={14} /></button>{/if}
      </div>
      <div class="act">
        {#if owner && !core.isMe(m.userId)}<button type="button" aria-label="Céder le serveur à {name}" use:tooltip={"Céder le serveur"} onclick={() => openTransfer(server.id, m.userId)}><Crown size={18} /></button>{/if}
        {#if act && core.can(server.id, "KICK_MEMBERS")}<button type="button" aria-label="Expulser {name}" use:tooltip={"Expulser"} onclick={() => openKick(server.id, m.userId)}><UserMinus size={18} /></button>{/if}
        {#if act && core.can(server.id, "BAN_MEMBERS")}<button type="button" aria-label="Bannir {name}" use:tooltip={"Bannir"} onclick={() => openBan(server.id, m.userId)}><Gavel size={18} /></button>{/if}
        <button type="button" aria-label="Plus d'actions sur {name}" use:tooltip={"Plus"} onclick={(e) => ui.openContextMenu(e, userMenuItems(m.userId, { serverId: server.id }), name)}><Ellipsis size={18} /></button>
      </div>
    </div>
  {:else}
    <p class="none">Aucun membre ne correspond à « {query} ».</p>
  {/each}
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    flex: 1;
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .s {
    width: 280px;
  }
  .tr {
    display: grid;
    grid-template-columns: minmax(200px, 1.3fr) 130px minmax(220px, 1.4fr) 116px;
    align-items: center;
    gap: 16px;
    min-height: 56px;
    padding: 0 8px;
    border-bottom: 1px solid var(--line);
  }
  .tr.owner {
    grid-template-columns: minmax(200px, 1.3fr) 130px minmax(200px, 1.4fr) 144px;
  }
  .tr:not(.th):hover {
    background: var(--bg-nav-hover);
  }
  .th {
    min-height: 48px;
    font-size: var(--fs-14);
    font-weight: 500;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .n {
    min-width: 0;
  }
  .dn {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .crown {
    display: flex;
    color: var(--status-idle);
  }
  .un,
  .date {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .roles {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .role {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 130px;
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--line-button);
    border-radius: var(--r-4);
    background: var(--bg-button-secondary);
    font-size: var(--fs-12);
    font-weight: 500;
  }
  .role i {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .add {
    flex: none;
    width: 24px;
    padding: 0;
    justify-content: center;
    color: var(--interactive-normal);
  }
  .add:hover {
    color: var(--interactive-hover);
  }
  .act {
    display: flex;
    justify-content: flex-end;
    gap: 4px;
  }
  .act button {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .act button:hover {
    background: var(--bg-nav-selected);
    color: var(--interactive-hover);
  }
  .none {
    padding: 48px 0;
    text-align: center;
    font-size: var(--fs-16);
    color: var(--text-muted);
  }
  @media (max-width: 1180px) {
    .tr {
      grid-template-columns: minmax(140px, 1.2fr) 88px minmax(90px, 1fr) 104px;
      gap: 8px;
    }
    .tr.owner {
      grid-template-columns: minmax(140px, 1.2fr) 88px minmax(80px, 1fr) 140px;
    }
    .s {
      width: 220px;
    }
  }
</style>
