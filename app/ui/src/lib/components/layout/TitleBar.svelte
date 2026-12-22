<!--
  Barre de titre de la fenêtre (Tauri sans cadre) : précédent/suivant, titre centré avec icône,
  boîte de réception, contrôles de fenêtre. Zone de glisser pour déplacer la fenêtre.
-->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { update } from "../../state/update.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { ArrowLeft, ArrowRight, Inbox, Users, MessageCircle, Mail, Store, Download } from "../../icons";
  import Popout from "../ui/Popout.svelte";
  import WindowControls from "./WindowControls.svelte";
  import InboxPopout from "./InboxPopout.svelte";
  import { initials } from "../../util/avatar";

  const route = $derived(nav.route);
  const server = $derived(route.view === "server" ? core.server(route.serverId) : undefined);
  const title = $derived(
    route.view === "friends" ? "Amis" : route.view === "requests" ? "Demandes de message" : route.view === "shop" ? "Boutique" : route.view === "dm" ? "Messages privés" : (server?.name ?? ""),
  );
  let inboxBtn = $state<HTMLButtonElement>();

</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="left">
    <button class="nav" type="button" aria-label="Précédent" disabled={!nav.canBack} onclick={() => nav.goBack()} use:tooltip={{ text: "Précédent", side: "bottom" }}><ArrowLeft size={18} /></button>
    <button class="nav" type="button" aria-label="Suivant" disabled={!nav.canForward} onclick={() => nav.goForward()} use:tooltip={{ text: "Suivant", side: "bottom" }}><ArrowRight size={18} /></button>
  </div>
  <div class="title" data-tauri-drag-region>
    {#if route.view === "friends"}
      <Users size={16} />
    {:else if route.view === "requests"}
      <Mail size={16} />
    {:else if route.view === "shop"}
      <Store size={16} />
    {:else if route.view === "dm"}
      <MessageCircle size={16} />
    {:else if server}
      {#if server.icon}<img class="sicon" src={server.icon.url} alt="" />{:else}<span class="sicon mono">{initials(server.name, 2)}</span>{/if}
    {/if}
    <span class="ellipsis">{title}</span>
  </div>
  <div class="right">
    {#if update.available}
      <button class="tool update" type="button" aria-label="Mise à jour disponible" use:tooltip={{ text: `Mettre à jour vers la ${update.available}`, side: "bottom" }} onclick={() => (update.open = true)}><Download size={18} /></button>
    {/if}
    <button
      class="tool"
      class:active={ui.popout === "inbox"}
      type="button"
      bind:this={inboxBtn}
      aria-label="Boîte de réception"
      use:tooltip={{ text: "Boîte de réception", side: "bottom" }}
      onclick={() => ui.togglePopout("inbox")}><Inbox size={18} /></button
    >
    <WindowControls />
  </div>
</header>

{#if ui.popout === "inbox"}
  <Popout anchor={inboxBtn} side="bottom" align="end" label="Boîte de réception" onclose={() => (ui.popout = null)}>
    <InboxPopout />
  </Popout>
{/if}

<style>
  .titlebar {
    flex: none;
    height: var(--titlebar-h);
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    background: var(--bg-app);
    color: var(--interactive-normal);
  }
  .left {
    display: flex;
    gap: 4px;
    padding-left: 10px;
  }
  .nav {
    width: 24px;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
  }
  .nav:hover:not(:disabled) {
    color: var(--interactive-hover);
  }
  .nav:disabled {
    color: var(--interactive-muted);
    cursor: default;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    max-width: 50vw;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--text-normal);
  }
  .sicon {
    width: 16px;
    height: 16px;
    border-radius: 4px;
    object-fit: cover;
    flex: none;
  }
  .mono {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--bg-icon);
    font-size: 8px;
    font-weight: 600;
  }
  .right {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 8px;
  }
  .tool {
    width: 28px;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
  }
  .tool.update {
    color: var(--success);
  }
  .tool:not(.update):hover,
  .tool.active {
    color: var(--interactive-hover);
  }
</style>
