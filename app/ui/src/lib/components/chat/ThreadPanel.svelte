<!-- Fil ouvert dans le panneau de droite (comme Discord), avec sa propre liste et sa zone de saisie. -->
<script lang="ts">
  import type { Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { MessagesSquare, X, Ellipsis, PanelRight, ArrowLeft } from "../../icons";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import BotReaders from "../bots/BotReaders.svelte";
  import MessageList from "./MessageList.svelte";
  import Composer from "./Composer.svelte";
  import TimeoutNotice from "./TimeoutNotice.svelte";
  import NoWriteNotice from "./NoWriteNotice.svelte";
  import TypingIndicator from "./TypingIndicator.svelte";
  import { ChatCtx, setChat } from "./chatContext.svelte";
  import { copyId } from "../../menus";

  /** `full` : sujet d'un forum, qui prend toute la place. */
  let { threadId, server, full = false }: { threadId: string; server?: Server; full?: boolean } = $props();
  const thread = core.threads[threadId];
  const ctx = new ChatCtx({ channelId: threadId, serverId: server?.id ?? null, channel: core.channel(thread?.parentChannelId), thread, inPanel: true });
  setChat(ctx);
  const live = $derived(core.threads[threadId] ?? thread);
  const excluded = $derived(server && core.me ? core.timeoutUntil(server.id, core.me.userId) : null);
  // Le cœur applique aux fils le mode lent de leur salon.
  const slowmode = $derived(core.channel(thread?.parentChannelId)?.slowmodeSeconds ?? 0);
  let cooldown = $state(0);
  const canManage = $derived(!!live && !excluded && (core.isMe(live.ownerId) || ctx.can("MANAGE_THREADS")));
  const joined = $derived(live?.memberIds.some((id) => core.isMe(id)));

  const remove = () =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer « ${live?.name} »`,
      text: "Le fil et tous ses messages disparaissent chez tout le monde. Cette action est définitive.",
      confirm: "Supprimer le fil",
      danger: true,
      onconfirm: () => core.backend.deleteThread({ threadId }),
    });

  function menu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ui.contextMenu = {
      x: r.right - 220,
      y: r.bottom + 4,
      label: "Options du fil",
      items: [
        joined ? { label: "Quitter le fil", onclick: () => core.backend.leaveThread({ threadId }) } : { label: "Rejoindre le fil", onclick: () => core.backend.joinThread({ threadId }) },
        ...(canManage ? [{ label: live?.archived ? "Désarchiver le fil" : "Archiver le fil", onclick: () => core.backend.updateThread({ threadId, archived: !live?.archived }) }] : []),
        ...(canManage && !full ? [{ label: "Supprimer le fil", danger: true, onclick: remove }] : []),
        { kind: "separator" },
        { label: "Copier l'identifiant du fil", onclick: () => copyId(threadId) },
      ],
    };
  }
</script>

<aside class="panel" class:full aria-label="{full ? 'Sujet' : 'Fil'} {live?.name}">
  <header>
    {#if full}
      <button type="button" class="b" aria-label="Retour au forum" use:tooltip={{ text: "Retour au forum", side: "bottom" }} onclick={() => (nav.openThread = null)}><ArrowLeft size={20} /></button>
    {:else}
      <MessagesSquare size={20} />
    {/if}
    <h2 class="ellipsis">{live?.name}</h2>
    <span class="grow"></span>
    <button type="button" class="b" aria-label="Ouvrir en pleine page" use:tooltip={{ text: "Ouvrir en pleine page", side: "bottom" }} onclick={() => server && nav.openChannel(server.id, threadId)}><PanelRight size={20} /></button>
    <button type="button" class="b" aria-label="Plus d'options" data-menu-trigger use:tooltip={{ text: "Plus d'options", side: "bottom" }} onclick={menu}><Ellipsis size={20} /></button>
    {#if !full}<button type="button" class="b" aria-label="Fermer le fil" use:tooltip={{ text: "Fermer", side: "bottom" }} onclick={() => (nav.openThread = null)}><X size={20} /></button>{/if}
  </header>
  {#if live}
    <BotReaders {server} channelId={live.parentChannelId} />
    <MessageList />
    <div class="tslot"><TypingIndicator channelId={threadId} serverId={server?.id ?? null} {slowmode} {cooldown} /></div>
    {#if excluded}
      <TimeoutNotice until={excluded} />
    {:else if live.archived}
      <div class="arch">Ce fil est archivé. {#if canManage}<button type="button" onclick={() => core.backend.updateThread({ threadId, archived: false })}>Le désarchiver</button>{/if}</div>
    {:else if !ctx.can("SEND_MESSAGES")}
      <NoWriteNotice />
    {:else}
      <Composer placeholder="Envoyer un message dans {live.name}" {slowmode} oncooldown={(s) => (cooldown = s)} />
    {/if}
  {/if}
</aside>

<style>
  .panel {
    flex: none;
    width: 440px;
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-left: 1px solid var(--line);
    background: var(--wash, none) var(--bg-chat);
  }
  .panel.full {
    flex: 1;
    width: auto;
    min-width: 0;
    border-left: 0;
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 48px;
    padding: 0 12px 0 16px;
    border-bottom: 1px solid var(--line);
    color: var(--interactive-normal);
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
    min-width: 0;
  }
  .grow {
    flex: 1;
  }
  .b {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .b:hover {
    color: var(--interactive-hover);
  }
  .tslot {
    position: relative;
    height: 0;
  }
  .arch {
    margin: 0 8px 8px;
    padding: 16px;
    border-radius: var(--r-8);
    background: var(--bg-input);
    border: 1px solid var(--line-input);
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .arch button {
    color: var(--link);
  }
  .arch button:hover {
    text-decoration: underline;
  }
  .panel :global(.msg) {
    padding-right: 16px;
  }
</style>
