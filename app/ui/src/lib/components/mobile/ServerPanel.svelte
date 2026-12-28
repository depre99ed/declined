<!-- Un serveur sur téléphone : son nom (ouvre sa feuille), la recherche, l'invitation, les réglages, puis ses salons. -->
<script lang="ts">
  import type { Category, Channel, Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { categoryMenuItems } from "../../menus";
  import { openServerSettings } from "../../open";
  import { ChevronDown, ChevronRight, IdCard, Search, Settings, UserPlus } from "../../icons";
  import EventsRow from "../events/EventsRow.svelte";
  import ChannelItem from "../server/ChannelItem.svelte";
  import ServerInviteModal from "../server/ServerInviteModal.svelte";
  import SearchPage from "./SearchPage.svelte";
  import { serverSheet } from "./serverSheet";

  let { server }: { server: Server } = $props();
  const selectedId = $derived(nav.route.view === "server" ? nav.route.channelId : null);
  const categories = $derived([...server.categories].sort((a, b) => a.position - b.position));
  const sortChannels = (list: Channel[]) => [...list].sort((a, b) => (a.kind === b.kind ? a.position - b.position : a.kind === "text" ? -1 : 1));
  const loose = $derived(sortChannels(server.channels.filter((c) => !c.categoryId || !server.categories.some((k) => k.id === c.categoryId))));

  $effect(() => {
    for (const c of server.channels) if (c.kind === "text") core.loadThreads(c.id);
  });

  function collapse(k: Category, v = !k.collapsed) {
    k.collapsed = v;
    core.backend.setCategoryCollapsed({ categoryId: k.id, collapsed: v });
  }
  const collapseAll = (v: boolean) => server.categories.forEach((k) => collapse(k, v));
  const visibleInCollapsed = (c: Channel) => c.id === selectedId || c.unread || c.mentionCount > 0 || (core.voice[c.id]?.length ?? 0) > 0;
</script>

{#if server.banner}<img class="banner" src={server.banner.url} alt="" />{/if}
<button class="name" type="button" aria-haspopup="menu" onclick={() => serverSheet(server)}>
  <span class="ellipsis">{server.name}</span>
  {#if server.separateIdentity}<span class="id" role="img" aria-label="Identité séparée"><IdCard size={18} /></span>{/if}
  <ChevronRight size={16} />
</button>
<div class="tools">
  <button type="button" class="t wide" onclick={() => ui.openModal(SearchPage, { serverId: server.id })}><Search size={20} />Rechercher</button>
  {#if core.can(server.id, "CREATE_INVITE")}
    <button type="button" class="t" aria-label="Inviter des amis" onclick={() => ui.openModal(ServerInviteModal, { server })}><UserPlus size={20} /></button>
  {/if}
  {#if core.can(server.id, "MANAGE_SERVER")}
    <button type="button" class="t" aria-label="Paramètres du serveur" onclick={() => openServerSettings(server.id)}><Settings size={20} /></button>
  {/if}
</div>
<div class="line"></div>

<EventsRow {server} />
<div class="list scroll" role="tree" aria-label="Salons de {server.name}">
  {#if loose.length}
    <ul>
      {#each loose as c (c.id)}<ChannelItem {server} channel={c} selected={selectedId === c.id} />{/each}
    </ul>
  {/if}
  {#each categories as k (k.id)}
    {@const channels = sortChannels(server.channels.filter((c) => c.categoryId === k.id))}
    <div class="cat" role="treeitem" aria-expanded={!k.collapsed} aria-selected="false" tabindex="-1">
      <button class="cathead" type="button" aria-label="{k.name}, {k.collapsed ? 'réduite' : 'déployée'}" onclick={() => collapse(k)} oncontextmenu={(e) => ui.openContextMenu(e, categoryMenuItems(server, k, collapseAll), k.name)}>
        <span class="ellipsis">{k.name}</span>
        <span class={["chev", { collapsed: k.collapsed }]}><ChevronDown size={14} /></span>
      </button>
      <ul>
        {#each channels as c (c.id)}
          {#if !k.collapsed || visibleInCollapsed(c)}<ChannelItem {server} channel={c} selected={selectedId === c.id} compactVoice={k.collapsed} />{/if}
        {/each}
      </ul>
    </div>
  {/each}
  {#if !server.channels.length}<p class="empty">Aucun salon pour le moment.</p>{/if}
</div>

<style>
  .banner {
    flex: none;
    width: 100%;
    height: 96px;
    object-fit: cover;
  }
  .name {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 48px;
    padding: 8px 16px 0;
    font-size: var(--fs-20);
    font-weight: 500;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-normal);
    text-align: left;
  }
  .name :global(svg) {
    flex: none;
    color: var(--interactive-normal);
  }
  .id {
    display: flex;
  }
  .tools {
    flex: none;
    display: flex;
    gap: 12px;
    padding: 0 16px;
  }
  .t {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    width: 32px;
    height: 32px;
    border: 1px solid #27272a;
    border-radius: var(--r-8);
    background: var(--bg-selected);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .t::after {
    content: "";
    position: absolute;
    inset: -4px -6px -8px;
  }
  .t:active {
    background: var(--bg-tab-selected);
  }
  .wide {
    flex: 1;
  }
  .line {
    flex: none;
    height: 1px;
    margin: 16px 16px 0;
    background: var(--line);
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 8px 8px calc(80px + var(--safe-b));
  }
  .cat {
    padding-top: 8px;
    outline: none;
  }
  .cathead {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 36px;
    padding: 0 8px;
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--interactive-normal);
  }
  .chev {
    display: flex;
    transition: transform var(--t-fast) var(--ease);
  }
  .collapsed {
    transform: rotate(-90deg);
  }
  .empty {
    padding: 16px 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
</style>
