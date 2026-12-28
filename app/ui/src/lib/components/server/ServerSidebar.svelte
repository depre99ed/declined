<!-- Colonne d'un serveur : en-tête (menu du serveur) + catégories, salons textuels/vocaux, fils. -->
<script lang="ts">
  import { drag, dropOnCategory } from "../../state/order.svelte";
  import { openCreateChannel } from "../../open";
  import type { Category, Channel, Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { serverHeaderMenu, categoryMenuItems } from "../../menus";
  import { ChevronDown, ChevronUp, UserPlus, Plus, IdCard } from "../../icons";
  import EventsRow from "../events/EventsRow.svelte";
  import ChannelItem from "./ChannelItem.svelte";
  import ServerInviteModal from "./ServerInviteModal.svelte";

  let { server }: { server: Server } = $props();
  let headerBtn = $state<HTMLButtonElement>();
  let menuOpen = $state(false);

  const selectedId = $derived(nav.route.view === "server" ? nav.route.channelId : null);
  const categories = $derived([...server.categories].sort((a, b) => a.position - b.position));
  const sortChannels = (list: Channel[]) => [...list].sort((a, b) => (a.kind === b.kind ? a.position - b.position : a.kind === "text" ? -1 : 1));
  const loose = $derived(sortChannels(server.channels.filter((c) => !c.categoryId || !server.categories.some((k) => k.id === c.categoryId))));

  $effect(() => {
    for (const c of server.channels) if (c.kind === "text") core.loadThreads(c.id);
  });

  // Le menu contextuel global sert aussi de menu déroulant du serveur.
  $effect(() => {
    if (menuOpen && !ui.contextMenu) menuOpen = false;
  });

  function openMenu() {
    if (!headerBtn) return;
    if (menuOpen) {
      ui.closeContextMenu();
      return;
    }
    const r = headerBtn.getBoundingClientRect();
    const col = (headerBtn.closest("aside") ?? headerBtn).getBoundingClientRect();
    ui.contextMenu = { x: Math.max(8, col.left + col.width / 2 - 120), y: r.bottom + 14, items: serverHeaderMenu(server), label: `Menu de ${server.name}` };
    menuOpen = true;
  }

  function collapse(k: Category) {
    k.collapsed = !k.collapsed;
    core.backend.setCategoryCollapsed({ categoryId: k.id, collapsed: k.collapsed });
  }
  function collapseAll(v: boolean) {
    for (const k of server.categories) {
      k.collapsed = v;
      core.backend.setCategoryCollapsed({ categoryId: k.id, collapsed: v });
    }
  }
  const visibleInCollapsed = (c: Channel) => c.id === selectedId || c.unread || c.mentionCount > 0 || (core.voice[c.id]?.length ?? 0) > 0;
</script>

<div class="header">
  <button class="name" class:open={menuOpen} type="button" bind:this={headerBtn} aria-haspopup="menu" aria-expanded={menuOpen} data-menu-trigger onclick={openMenu}>
    <span class="ellipsis">{server.name}</span>
    {#if menuOpen}<ChevronUp size={18} />{:else}<ChevronDown size={18} />{/if}
  </button>
  {#if server.separateIdentity}
    <span class="sep-id" role="img" aria-label="Identité séparée" use:tooltip={{ text: `Identité séparée : ${core.displayName(core.me!.userId, server.id)}`, side: "bottom" }}><IdCard size={18} /></span>
  {/if}
  {#if core.can(server.id, "CREATE_INVITE")}
    <button class="inv" type="button" aria-label="Inviter des amis" use:tooltip={{ text: "Inviter des amis", side: "bottom" }} onclick={() => ui.openModal(ServerInviteModal, { server })}><UserPlus size={18} /></button>
  {/if}
</div>

{#if server.banner}<img class="banner" src={server.banner.url} alt="" />{/if}

<EventsRow {server} />
<div class="list scroll-thin" role="tree" aria-label="Salons de {server.name}">
  {#if loose.length}
    <ul class="group first">
      {#each loose as c (c.id)}
        <ChannelItem {server} channel={c} selected={selectedId === c.id} />
      {/each}
    </ul>
  {/if}
  {#each categories as k (k.id)}
    {@const channels = sortChannels(server.channels.filter((c) => c.categoryId === k.id))}
    <div class="cat">
      <div class={["cathead", { target: drag.overId === k.id }]} role="treeitem"
        ondragover={(e) => core.can(server.id, "MANAGE_CHANNELS") && drag.over(e, "channel", k.id)}
        ondrop={(e) => {
          e.preventDefault();
          dropOnCategory(server, k.id);
        }} aria-expanded={!k.collapsed} aria-selected="false" tabindex="-1" oncontextmenu={(e) => ui.openContextMenu(e, categoryMenuItems(server, k, collapseAll), k.name)}>
        <button class="catbtn" type="button" onclick={() => collapse(k)} aria-label="{k.name}, {k.collapsed ? 'réduite' : 'déployée'}">
          <span class="ellipsis">{k.name}</span>
          <span class="chev" class:collapsed={k.collapsed}><ChevronDown size={12} strokeWidth={2.5} /></span>
        </button>
        {#if core.can(server.id, "MANAGE_CHANNELS")}
          <button class="plus" type="button" aria-label="Créer un salon" use:tooltip={"Créer un salon"} onclick={() => openCreateChannel(server.id, k.id)}><Plus size={16} /></button>
        {/if}
      </div>
      <ul class="group">
        {#each channels as c (c.id)}
          {#if !k.collapsed || visibleInCollapsed(c)}
            <ChannelItem {server} channel={c} selected={selectedId === c.id} compactVoice={k.collapsed} />
          {/if}
        {/each}
      </ul>
    </div>
  {/each}
  {#if !server.channels.length}
    <p class="empty">Aucun salon pour le moment.</p>
  {/if}
</div>

<style>
  .sep-id {
    flex: none;
    display: flex;
    margin-left: auto;
    color: var(--interactive-normal);
  }
  .header {
    flex: none;
    height: calc(var(--header-h) + 1px);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 0 12px 0 8px;
    border-bottom: 1px solid var(--line);
  }
  .name {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    height: 32px;
    padding: 0 8px;
    border-radius: var(--r-8);
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .name:hover,
  .name.open {
    background: var(--bg-selected);
  }
  .inv {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .inv:hover {
    color: var(--interactive-hover);
  }
  .banner {
    flex: none;
    width: 100%;
    height: 121px;
    object-fit: cover;
  }
  .list {
    flex: 1;
    padding: 0 8px calc(var(--userpanel-h) + 16px);
  }
  .group.first {
    padding-top: 12px;
  }
  .group {
    display: flex;
    flex-direction: column;
  }
  .cat {
    padding-top: 16px;
  }
  .cathead {
    display: flex;
    align-items: center;
    height: 24px;
    padding: 0 8px 0 8px;
    margin-bottom: 2px;
    color: var(--channel-default);
  }
  .cathead.target {
    color: var(--status-online);
  }
  .catbtn {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    flex: 1;
    height: 100%;
    font-size: var(--fs-14);
    font-weight: 500;
    color: inherit;
  }
  .cathead:hover {
    color: var(--interactive-hover);
  }
  .chev {
    display: flex;
    transition: transform var(--t-fast) var(--ease);
  }
  .chev.collapsed {
    transform: rotate(-90deg);
  }
  .plus {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .plus:hover {
    color: var(--interactive-hover);
  }
  .empty {
    padding: 16px 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
</style>
