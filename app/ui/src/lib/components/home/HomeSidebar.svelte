<!-- Colonne de l'accueil : recherche, Amis, Demandes de message, liste des MP. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Users, Mail, Store, Plus, EyeOff } from "../../icons";
  import { closeHidden } from "../../privacy/actions";
  import DmItem from "./DmItem.svelte";
  import Popout from "../ui/Popout.svelte";
  import CreateGroupPopout from "./CreateGroupPopout.svelte";
  import QuickSwitcher from "./QuickSwitcher.svelte";
  import NumberBadge from "../ui/NumberBadge.svelte";
  import EmptyState from "../ui/EmptyState.svelte";

  const route = $derived(nav.route);
  const dms = $derived(core.dms.filter((d) => !d.isRequest).sort((a, b) => (b.lastMessageAt ?? 0) - (a.lastMessageAt ?? 0)));
  const requests = $derived(core.dms.filter((d) => d.isRequest).length);
  const pendingIn = $derived(Object.values(core.users).filter((u) => u.relationship === "pending_in").length);
  let plusBtn = $state<HTMLButtonElement>();
</script>

<div class="header">
  <button class="search" type="button" onclick={() => ui.openModal(QuickSwitcher, {})}>Recherche ou lance une conversation</button>
</div>
<div class="list scroll-thin">
  <nav class="links" aria-label="Accueil">
    <button class="link" class:selected={route.view === "friends"} type="button" aria-current={route.view === "friends" ? "page" : undefined} onclick={() => nav.go({ view: "friends" })}>
      <Users size={20} />
      <span class="lbl">Amis</span>
      {#if pendingIn}<NumberBadge count={pendingIn} />{/if}
    </button>
    <button class="link" class:selected={route.view === "requests"} type="button" aria-current={route.view === "requests" ? "page" : undefined} onclick={() => nav.go({ view: "requests" })}>
      <Mail size={20} />
      <span class="lbl">Demandes de message</span>
      {#if requests}<NumberBadge count={requests} />{/if}
    </button>
    <button class="link" class:selected={route.view === "shop"} type="button" aria-current={route.view === "shop" ? "page" : undefined} onclick={() => nav.go({ view: "shop" })}>
      <Store size={20} />
      <span class="lbl">Boutique</span>
    </button>
  </nav>
  <div class="sep"></div>
  <div class="dmhead">
    <span>Messages privés</span>
    <button class="add" type="button" bind:this={plusBtn} aria-label="Créer un MP" use:tooltip={"Créer un MP"} onclick={() => ui.togglePopout("newdm")}><Plus size={16} /></button>
  </div>
  {#if core.protection?.hiddenOpen}
    <div class="hid"><EyeOff size={16} /><span class="lbl ellipsis">Conversations cachées</span><button type="button" onclick={closeHidden}>Refermer</button></div>
  {/if}
  <ul class="dms">
    {#each dms as d (d.id)}
      <DmItem dm={d} selected={route.view === "dm" && route.dmId === d.id} />
    {:else}
      <li><EmptyState text="Tes conversations privées apparaîtront ici." /></li>
    {/each}
  </ul>
</div>

{#if ui.popout === "newdm"}
  <Popout anchor={plusBtn} side="bottom" align="start" label="Sélectionner des amis" onclose={() => (ui.popout = null)}>
    <CreateGroupPopout onclose={() => (ui.popout = null)} />
  </Popout>
{/if}

<style>
  .hid {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .hid button {
    flex: none;
    margin-left: auto;
    font-weight: 500;
    color: var(--link);
    border-radius: var(--r-4);
  }
  .hid button:hover {
    text-decoration: underline;
  }
  .header {
    flex: none;
    height: calc(var(--header-h) + 1px);
    display: flex;
    align-items: center;
    padding: 0 8px;
    border-bottom: 1px solid var(--line);
  }
  .search {
    width: 100%;
    height: 32px;
    border-radius: var(--r-8);
    border: 1px solid #27272a;
    background: var(--bg-selected);
    color: var(--text-normal);
    font-size: var(--fs-14);
    font-weight: 500;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 0 8px;
  }
  :global([data-theme="dark"]) .search {
    background: var(--wash, none) var(--bg-app);
    border-color: transparent;
    color: var(--text-muted);
  }
  .list {
    flex: 1;
    padding: 8px 8px calc(var(--userpanel-h) + 16px);
  }
  .links {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .link {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 38px;
    padding: 0 8px;
    border-radius: var(--r-8);
    color: var(--text-muted);
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .link:hover {
    background: var(--bg-item-hover);
    color: var(--interactive-hover);
  }
  .link.selected {
    background: var(--bg-selected);
    color: var(--interactive-active);
  }
  .lbl {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
    text-align: left;
  }
  .sep {
    height: 1px;
    background: var(--line);
    margin: 12px 0 0;
  }
  .dmhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 40px;
    padding: 0 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--channel-default);
  }
  .dmhead:hover {
    color: var(--interactive-hover);
  }
  .add {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .add:hover {
    color: var(--interactive-hover);
  }
  .dms {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
</style>
