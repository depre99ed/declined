<!--
  Message façon Discord (mode « cosy ») : avatar 40 px à 16 px du bord, contenu à 72 px,
  regroupement des messages consécutifs, réponse avec connecteur courbe, barre d'actions au survol.
-->
<script lang="ts">
  import StyledName from "../../decor/StyledName.svelte";
  import type { Message } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { messageTimestamp, timeOnly, fullDate, callDuration, remaining } from "../../util/format";
  import { userMenuItems } from "../../menus";
  import { Phone, PhoneMissed, Pin, MessagesSquare, ArrowRight, Timer, CircleAlert, Clock, Check, CheckCheck, ImageIcon, LockKeyhole } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import WebhookTag from "../user/WebhookTag.svelte";
  import BotTag from "../user/BotTag.svelte";
  import RichContent from "../bots/RichContent.svelte";
  import { authorOf } from "../../util/author";
  import TimeoutMark from "../user/TimeoutMark.svelte";
  import Markdown from "./Markdown.svelte";
  import Attachments from "./Attachments.svelte";
  import StickerMessage from "./StickerMessage.svelte";
  import PollCard from "./PollCard.svelte";
  import CapsuleCard from "./CapsuleCard.svelte";
  import Reactions from "./Reactions.svelte";
  import HoverBar from "./HoverBar.svelte";
  import MessageEditor from "./MessageEditor.svelte";
  import OnceLine from "../privacy/OnceLine.svelte";
  import { getChat } from "./chatContext.svelte";
  import { messageMenu, excerpt, openThread, deleteMessage } from "./messageActions";

  let { message: m, grouped = false, isLastMine = false, tabStop = false }: { message: Message; grouped?: boolean; isLastMine?: boolean; tabStop?: boolean } = $props();
  const ctx = getChat();
  let hovered = $state(false);
  /** Atteint au clavier : la barre d'actions s'affiche, Tab y mène. */
  let reached = $state(false);
  let el = $state<HTMLDivElement>();

  const author = $derived(core.user(m.authorId));
  const shown = $derived(authorOf(m, ctx.serverId));
  const name = $derived(shown.name);
  const mine = $derived(core.isMe(m.authorId));
  const editing = $derived(ctx.editing === m.id);
  const highlighted = $derived(nav.highlight?.messageId === m.id);
  const replyAuthor = $derived(m.replyTo ? core.displayName(m.replyTo.authorId, ctx.serverId) : "");
  const replyColor = $derived(m.replyTo ? core.roleColor(ctx.serverId, m.replyTo.authorId) : null);
  /** Fichiers que le contenu riche ne montre pas déjà à leur place. */
  const drawn = $derived(m.rich ? JSON.stringify(m.rich) : "");
  const loose = $derived(drawn ? m.attachments.filter((a) => !drawn.includes(JSON.stringify(`attachment://${a.name}`))) : m.attachments);
  const thread = $derived(m.threadId ? core.threads[m.threadId] : undefined);
  const showBar = $derived(!vp.mobile && (hovered || reached || ctx.pinnedHover === m.id) && !editing && m.kind === "default");
  const canReact = $derived(ctx.can("ADD_REACTIONS"));
  const receipts = $derived(isLastMine && core.settings?.sendReadReceipts ? m.readBy.filter((id) => !core.isMe(id)) : []);

  $effect(() => {
    if (highlighted) el?.scrollIntoView({ block: "center", behavior: "smooth" });
  });

  function focusin(e: FocusEvent) {
    ctx.focused = m.id;
    reached = (e.target as Element).matches(":focus-visible");
  }
  function focusout(e: FocusEvent) {
    if (!el?.contains(e.relatedTarget as Node | null)) reached = false;
  }

  function profile(e: MouseEvent) {
    ui.openProfile(m.authorId, e.currentTarget as Element, "right", ctx.serverId);
  }
  function authorMenu(e: MouseEvent) {
    ui.openContextMenu(e, userMenuItems(m.authorId, { serverId: ctx.serverId, onMention: () => ctx.composer?.insert(`<@${m.authorId}> `) }), name, { title: name, image: core.avatarUrl(m.authorId, ctx.serverId), round: true });
  }
  function openPicker(anchor?: HTMLElement, burst = false) {
    const a = anchor ?? el;
    if (a) ctx.reactPicker = { messageId: m.id, anchor: a, burst };
  }
  function menu(e: MouseEvent) {
    if ((e.target as Element).closest("a, .mention, img.ce")) return;
    ctx.pinnedHover = m.id;
    ui.openContextMenu(e, messageMenu(m, ctx, (burst) => openPicker(undefined, burst)), "Options du message", null);
  }
  function jumpReply() {
    if (m.replyTo && !m.replyTo.deleted) nav.jumpTo(m.channelId, m.replyTo.messageId);
  }

  // La barre reste visible tant que le menu contextuel ouvert depuis ce message existe.
  $effect(() => {
    if (!ui.contextMenu && ctx.pinnedHover === m.id && !ctx.reactPicker) ctx.pinnedHover = null;
  });
</script>

{#if m.kind === "default"}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
  <div
    bind:this={el}
    tabindex={tabStop ? 0 : -1}
    onfocusin={focusin}
    onfocusout={focusout}
    class="msg"
    class:grouped
    class:mention={m.mentionsMe || m.mentionEveryone}
    class:hl={highlighted}
    class:active={showBar}
    class:editing
    data-message-id={m.id}
    role="article"
    aria-label="{name}, {fullDate(m.createdAt)}"
    onmouseenter={() => (hovered = true)}
    onmouseleave={() => (hovered = false)}
    oncontextmenu={menu}
  >
    {#if m.opens}
      <div class="reply capsule-open">
        <LockKeyhole size={12} />
        {#if m.replyTo && !m.replyTo.deleted}
          <button class="rtext" type="button" onclick={jumpReply}>Capsule temporelle ouverte</button>
        {:else}
          <span>Capsule temporelle ouverte</span>
        {/if}
      </div>
    {:else if m.rich?.reply && !grouped}
      <div class="reply">
        <span class="spine" aria-hidden="true"></span>
        <Avatar src={core.avatarUrl(m.rich.reply.user, ctx.serverId)} size={16} />
        <span class="rtext ellipsis">{core.displayName(m.rich.reply.user, ctx.serverId)} a utilisé <strong>{m.rich.reply.command}</strong></span>
      </div>
    {:else if m.replyTo && !grouped}
      <div class="reply">
        <span class="spine" aria-hidden="true"></span>
        {#if m.replyTo.deleted}
          <span class="rdel"><ImageIcon size={12} /> Le message d'origine a été supprimé</span>
        {:else}
          <Avatar src={core.avatarUrl(m.replyTo.authorId, ctx.serverId)} size={16} />
          <button class="rname" type="button" style:color={replyColor ?? undefined} onclick={(e) => ui.openProfile(m.replyTo!.authorId, e.currentTarget, "right", ctx.serverId)}>@{replyAuthor}</button>
          <button class="rtext ellipsis" type="button" onclick={jumpReply}>{excerpt(m.replyTo.excerpt, ctx.serverId) || "Cliquer pour voir la pièce jointe"}</button>
        {/if}
      </div>
    {/if}

    {#if grouped}
      <span class="side-time" use:tooltip={fullDate(m.createdAt)}>{timeOnly(m.createdAt)}</span>
    {:else}
      <button class="avatar" type="button" aria-label="Profil de {name}" onclick={profile} oncontextmenu={authorMenu}>
        <Avatar src={shown.avatar} decor={shown.decor} size={40} />
      </button>
      <span class="ctime" use:tooltip={fullDate(m.createdAt)}>{timeOnly(m.createdAt)}</span>
      <h3 class="head">
        <button class="name" type="button" onclick={profile} oncontextmenu={authorMenu}><StyledName {name} decor={shown.decor} color={shown.color} color2={shown.color2} /></button>
        {#if shown.webhook}
          <WebhookTag owner={core.displayName(m.authorId, ctx.serverId)} />
        {:else}
          <BotTag userId={m.authorId} serverId={ctx.serverId} />
          {#if author}<SecurityBadges user={author} size={14} />{/if}
          <TimeoutMark serverId={ctx.serverId} userId={m.authorId} />
        {/if}
        <time class="time" datetime={new Date(m.createdAt).toISOString()} use:tooltip={fullDate(m.createdAt)}>{messageTimestamp(m.createdAt, core.now)}</time>
        {#if m.expiresAt}
          <span class="eph" use:tooltip={`Message éphémère : disparaît dans ${remaining(m.expiresAt - core.now)}`}><Timer size={12} /> {remaining(m.expiresAt - core.now)}</span>
        {/if}
      </h3>
    {/if}

    {#if editing}
      <MessageEditor message={m} />
    {:else}
      <div class="body selectable" class:sending={m.delivery === "sending"} class:failed={m.delivery === "failed"}>
        {#if m.capsule}
          <CapsuleCard message={m} />
        {:else if m.once}
          <OnceLine message={m} serverId={ctx.serverId} />
        {:else if m.content && !m.rich?.fallback}
          <Markdown content={m.content} serverId={ctx.serverId} />
        {/if}
        {#if m.editedAt}<span class="edited" use:tooltip={fullDate(m.editedAt)}>(modifié)</span>{/if}
        {#if grouped && m.expiresAt}<span class="eph inline" use:tooltip={`Message éphémère : disparaît dans ${remaining(m.expiresAt - core.now)}`}><Timer size={12} /></span>{/if}
        {#if mine && isLastMine && ctx.dm && m.delivery !== "failed" && !receipts.length}
          <span class="delivery" aria-label={m.delivery === "sending" ? "Envoi…" : m.delivery === "sent" ? "Envoyé" : m.delivery === "delivered" ? "Distribué" : "Lu"}>
            {#if m.delivery === "sending"}<Clock size={12} />{:else if m.delivery === "sent"}<Check size={12} />{:else if m.delivery === "delivered" || !receipts.length}<CheckCheck size={12} />{/if}
          </span>
        {/if}
      </div>
    {/if}

    {#if m.poll}<PollCard message={m} serverId={ctx.serverId} canVote={ctx.can("SEND_MESSAGES")} />{/if}

    {#if m.sticker && m.attachments.length === 1}
      <div class="att"><StickerMessage attachment={m.attachments[0]} name={m.sticker.name} createdAt={m.createdAt} persona={!!(ctx.serverId ? core.server(ctx.serverId)?.separateIdentity : ctx.dm?.asIdentity)} /></div>
    {:else if loose.length}
      <div class="att"><Attachments attachments={loose} /></div>
    {/if}
    {#if m.rich && (m.rich.embeds?.length || m.rich.components?.length)}
      <div class="att"><RichContent rich={m.rich} messageId={m.id} botId={m.authorId} channelId={m.channelId} serverId={ctx.serverId} attachments={m.attachments} /></div>
    {/if}

    {#if m.delivery === "failed"}
      <div class="fail" role="alert">
        <CircleAlert size={14} />
        <span>Ce message n'a pas pu être envoyé.</span>
        <span class="acts">
          <button type="button" onclick={() => core.backend.resendMessage({ channelId: m.channelId, messageId: m.id })}>Réessayer</button>
          <span aria-hidden="true">·</span>
          <button type="button" onclick={() => deleteMessage(m, true)}>Supprimer</button>
        </span>
      </div>
    {/if}

    {#if m.reactions.length}
      <Reactions message={m} {canReact} onadd={(a) => openPicker(a)} />
    {/if}

    {#if thread && !ctx.thread && !ctx.starter}
      <button class="tcard" type="button" onclick={() => openThread(thread.id)}>
        <span class="tname">{thread.name}</span>
        <span class="tcount">{thread.messageCount} message{thread.messageCount > 1 ? "s" : ""} ›</span>
        {#if thread.archived}<span class="tarch">Archivé</span>{/if}
      </button>
    {/if}

    {#if receipts.length}
      <div class="receipts" use:tooltip={"Lu par " + receipts.map((id) => core.displayName(id)).join(", ")}>
        {#each receipts.slice(0, 5) as id (id)}<Avatar src={core.avatarUrl(id)} size={16} />{/each}
      </div>
    {/if}

    {#if showBar}
      <HoverBar message={m} onreact={(a) => openPicker(a)} />
    {/if}
  </div>
{:else}
  <!-- Messages système : appel, épinglage, fil créé, groupe. -->
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
  <div bind:this={el} tabindex={tabStop ? 0 : -1} onfocusin={focusin} class="msg system" class:hl={highlighted} data-message-id={m.id} role="article" oncontextmenu={menu}>
    <span class="sicon" class:green={m.kind === "call" && !m.callInfo?.missed} class:red={m.kind === "call" && m.callInfo?.missed}>
      {#if m.kind === "call"}
        {#if m.callInfo?.missed}<PhoneMissed size={18} />{:else}<Phone size={18} />{/if}
      {:else if m.kind === "pin"}
        <Pin size={18} />
      {:else if m.kind === "thread_created"}
        <MessagesSquare size={18} />
      {:else}
        <ArrowRight size={18} />
      {/if}
    </span>
    <div class="stext selectable">
      {#if m.kind === "call"}
        {#if m.callInfo?.missed}
          {#if mine}Tu as appelé, personne n'a répondu.{:else}Tu as manqué un appel de <button class="sname" type="button" onclick={profile}>{name}</button>.{/if}
        {:else if m.callInfo?.durationMs === null}
          <button class="sname" type="button" onclick={profile}>{name}</button> a commencé un appel.
          <button class="join" type="button" onclick={() => ctx.dm && core.backend.acceptCall({ dmId: ctx.dm.id })}>Rejoindre l'appel</button>
        {:else}
          <button class="sname" type="button" onclick={profile}>{name}</button> a commencé un appel qui a duré {callDuration(m.callInfo?.durationMs ?? 0)}.
        {/if}
      {:else if m.kind === "pin"}
        <button class="sname" type="button" onclick={profile}>{name}</button>{" "}a épinglé un message {ctx.serverId ? "dans ce salon" : "dans cette conversation"}. <button class="link" type="button" onclick={() => ui.togglePopout("pins")}>Voir tous les messages épinglés.</button>
      {:else if m.kind === "thread_created"}
        <button class="sname" type="button" onclick={profile}>{name}</button> a commencé un fil :
        <button class="link strong" type="button" onclick={() => m.threadId && openThread(m.threadId)}>{thread?.name ?? m.content}</button>.
        <button class="link" type="button" onclick={() => ui.togglePopout("threads")}>Voir tous les fils.</button>
      {:else}
        <button class="sname" type="button" onclick={profile}>{name}</button> {m.content}
      {/if}
      <time class="time" use:tooltip={fullDate(m.createdAt)}>{messageTimestamp(m.createdAt, core.now)}</time>
    </div>
  </div>
{/if}

<style>
  /* Mode compact : heure, nom et message sur une ligne, sans avatar. */
  .ctime {
    display: none;
  }
  :global([data-compact="true"]) .msg:not(.system) {
    min-height: 0;
    margin-top: 0;
    padding-left: 72px;
  }
  :global([data-compact="true"]) .msg .ctime {
    display: block;
    position: absolute;
    left: 0;
    width: 56px;
    text-align: right;
    font-size: calc(11px * var(--font-scale));
    line-height: calc(22px * var(--font-scale));
    font-variant-numeric: tabular-nums;
    color: var(--text-faint);
  }
  :global([data-compact="true"]) .msg .avatar,
  :global([data-compact="true"]) .msg:not(.system) .time,
  :global([data-compact="true"]) .msg .spine {
    display: none;
  }
  :global([data-compact="true"]) .msg .head,
  :global([data-compact="true"]) .msg .body {
    display: inline;
  }
  :global([data-compact="true"]) .msg .head {
    margin-right: 8px;
  }
  .msg {
    position: relative;
    min-height: 44px;
    margin-top: 17px;
    padding: 2px 48px 2px 72px;
    overflow-wrap: anywhere;
  }
  .msg.grouped {
    min-height: 0;
    margin-top: 0;
  }
  .msg:focus-visible {
    outline-offset: -2px;
  }
  .msg:hover,
  .msg.active {
    background: var(--bg-hover);
  }
  .msg.mention {
    background: var(--mention-row-bg);
  }
  .msg.mention::before {
    content: "";
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--mention-row-bar);
  }
  .msg.mention:hover {
    background: rgba(240, 178, 50, 0.12);
  }
  .msg.hl {
    background: var(--accent-soft);
    transition: background-color var(--t-slow) var(--ease);
  }
  .msg.editing {
    background: var(--bg-hover);
  }

  /* Téléphone : avatar à 12 px du bord, texte à 64 px. */
  :global([data-mobile]) .msg {
    padding: 2px 16px 2px 64px;
    outline: none;
  }
  :global([data-mobile][data-compact="true"]) .msg:not(.system) {
    padding-left: 64px;
  }
  :global([data-mobile][data-compact="true"]) .msg .ctime {
    width: 50px;
  }
  :global([data-mobile]) .avatar {
    left: 12px;
  }
  :global([data-mobile]) .side-time {
    display: none;
  }
  :global([data-mobile]) .sicon {
    left: 23px;
  }
  :global([data-mobile]) .stext {
    line-height: calc(20px * var(--font-scale));
  }
  :global([data-mobile]) .fail button {
    min-height: 44px;
  }

  .reply {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    margin-bottom: 4px;
    font-size: var(--fs-14);
    color: var(--text-muted);
    min-width: 0;
  }
  .spine {
    position: absolute;
    left: -36px;
    top: 50%;
    width: 33px;
    height: 13px;
    margin-top: -1px;
    border-left: 2px solid var(--interactive-muted);
    border-top: 2px solid var(--interactive-muted);
    border-top-left-radius: 6px;
  }
  .rname {
    font-weight: 500;
    color: var(--text-normal);
    opacity: 0.75;
    flex: none;
  }
  .rname:hover {
    text-decoration: underline;
  }
  .rtext {
    min-width: 0;
    color: var(--text-normal);
    opacity: 0.75;
    text-align: left;
  }
  .rtext:hover {
    opacity: 1;
  }
  .rdel {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-style: italic;
  }

  .avatar {
    position: absolute;
    left: 16px;
    margin-top: 2px;
    border-radius: 50%;
  }
  .avatar:active {
    transform: translateY(1px);
  }
  .head {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    min-height: 22px;
    font-size: var(--fs-16);
    font-weight: 400;
    line-height: calc(22px * var(--font-scale));
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-strong);
  }
  .name:hover {
    text-decoration: underline;
  }
  .time {
    margin-left: 6px;
    font-size: var(--fs-12);
    font-weight: 500;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-faint);
  }
  .eph {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin-left: 6px;
    font-size: var(--fs-12);
    color: var(--text-faint);
    align-self: center;
  }
  .eph.inline {
    vertical-align: middle;
  }
  .side-time {
    position: absolute;
    left: 0;
    width: 64px;
    text-align: right;
    font-size: calc(11px * var(--font-scale));
    line-height: calc(22px * var(--font-scale));
    color: var(--text-faint);
    visibility: hidden;
  }
  .msg:hover .side-time,
  .msg.active .side-time {
    visibility: visible;
  }

  .body :global(.md) {
    display: inline;
  }
  .body :global(.md > p:last-child) {
    display: inline;
  }
  .body.sending {
    opacity: 0.5;
  }
  .body.failed :global(.md) {
    color: var(--danger-text);
  }
  .edited {
    margin-left: 4px;
    font-size: calc(10px * var(--font-scale));
    line-height: 1;
    color: var(--text-faint);
    vertical-align: baseline;
  }
  .delivery {
    display: inline-flex;
    margin-left: 6px;
    vertical-align: middle;
    color: var(--text-faint);
  }
  .att {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 2px 0;
  }
  .fail {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
    font-size: var(--fs-12);
    color: var(--danger-text);
  }
  .acts {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .fail button {
    white-space: nowrap;
    color: var(--link);
    font-weight: 500;
  }
  .fail button:hover {
    text-decoration: underline;
  }
  .tcard {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 480px;
    margin-top: 6px;
    padding: 8px 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-card);
    text-align: left;
  }
  .tcard:hover {
    border-color: var(--interactive-muted);
  }
  .tname {
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--text-strong);
  }
  .tcount {
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--accent-text);
  }
  .tarch {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .receipts {
    position: absolute;
    right: 16px;
    bottom: 2px;
    display: flex;
    gap: 2px;
  }

  .system {
    display: flex;
    align-items: flex-start;
    min-height: 0;
    margin-top: 8px;
    padding: 4px 48px 4px 72px;
  }
  .sicon {
    position: absolute;
    left: 28px;
    top: 6px;
    display: flex;
    color: var(--interactive-normal);
  }
  .sicon.green {
    color: var(--status-online);
  }
  .sicon.red {
    color: var(--danger);
  }
  .stext {
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-muted);
  }
  .sname {
    font-weight: 600;
    color: var(--text-strong);
  }
  .sname:hover {
    text-decoration: underline;
  }
  .link {
    color: var(--text-normal);
    font-weight: 500;
  }
  .link.strong {
    font-weight: 600;
    color: var(--text-strong);
  }
  .link:hover {
    text-decoration: underline;
  }
  .join {
    margin-left: 8px;
    height: 24px;
    padding: 0 10px;
    border-radius: var(--r-4);
    background: #248046;
    color: var(--white);
    font-size: var(--fs-14);
    font-weight: 500;
  }
</style>
