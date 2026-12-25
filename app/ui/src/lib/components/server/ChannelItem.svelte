<!--
  Ligne de salon : # ou haut-parleur, nom, non-lu (gras + pastille blanche), badge de mentions,
  icônes au survol (inviter, paramètres). Pour un salon vocal : membres connectés et minuteur.
  Pour un salon textuel : fils actifs en arborescence.
-->
<script lang="ts">
  import { ephemeralLabel } from "../../util/ephemeral";
  import { drag, dropOnChannel } from "../../state/order.svelte";
  import { openChannelSettings } from "../../open";
  import type { Channel, Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { initials } from "../../util/avatar";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { channelMenuItems } from "../../menus";
  import { call } from "../../call/call.svelte";
  import { participantMenu } from "../../call/callMenus";
  import { clock } from "../../util/format";
  import { Hash, Volume2, Lock, UserPlus, Settings, Timer, Video, MicOff, HeadphoneOff, CloudOff, MessagesSquare, Ear } from "../../icons";
  import NumberBadge from "../ui/NumberBadge.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import ServerInviteModal from "./ServerInviteModal.svelte";

  let { server, channel, selected, compactVoice = false }: { server: Server; channel: Channel; selected: boolean; compactVoice?: boolean } = $props();
  const voice = $derived(channel.kind === "voice" ? (core.voice[channel.id] ?? []) : []);
  const since = $derived(voice.length ? Math.min(...voice.map((v) => v.joinedAt)) : 0);
  const threads = $derived(channel.kind === "text" ? core.threadsOf(channel.id).filter((t) => !t.archived && t.memberIds.some((id) => core.isMe(id))) : []);
  const unread = $derived(channel.unread && !channel.muted);
  const openThreadId = $derived(nav.route.view === "server" ? nav.route.channelId : null);
  const Icon = $derived(channel.kind === "voice" ? Volume2 : channel.private ? Lock : channel.forum ? MessagesSquare : Hash);

  const canMove = $derived(core.canIn(channel.id, "MANAGE_CHANNELS"));
  const full = $derived(channel.userLimit > 0 && voice.length >= channel.userLimit && !core.canIn(channel.id, "MOVE_MEMBERS"));

  function open() {
    nav.openChannel(server.id, channel.id);
    if (vp.mobile) return; // la feuille du salon propose d'entrer
    // Comme Discord : un clic suffit pour entrer. Sans y avoir droit, l'écran du salon dit pourquoi.
    if (channel.kind === "voice" && !full && core.canIn(channel.id, "CONNECT")) call.joinChannel(channel.id);
  }
</script>

<li class="wrap" role="treeitem" aria-selected={selected}>
  <div class="item" class:selected class:unread class:muted={channel.muted} oncontextmenu={(e) => ui.openContextMenu(e, channelMenuItems(server, channel), channel.name, { title: (channel.kind === "voice" ? "" : "#") + channel.name, image: server.icon?.url, initials: initials(server.name) })} role="presentation"
    draggable={canMove && !vp.mobile}
    ondragstart={(e) => drag.start(e, "channel", channel.id)}
    ondragover={(e) => canMove && drag.over(e, "channel", channel.id)}
    ondrop={(e) => {
      e.preventDefault();
      dropOnChannel(server, channel);
    }}
    ondragend={() => drag.end()}
    data-drop={drag.mark(channel.id) || undefined}
  >
    {#if unread && !selected}<span class="pill" aria-hidden="true"></span>{/if}
    <button class="link" type="button" onclick={open} aria-label="{channel.name} ({channel.kind === 'voice' ? 'salon vocal' : channel.forum ? 'salon forum' : 'salon textuel'}){unread ? ', non lu' : ''}{channel.mentionCount ? `, ${channel.mentionCount} mentions` : ''}">
      <span class="icon" class:here={call.isIn(channel.id)}><Icon size={20} /></span>
      <span class="name ellipsis">{channel.name}</span>
      {#if channel.ephemeralSeconds}
        <span class="eph" use:tooltip={`Messages éphémères : ${ephemeralLabel(channel.ephemeralSeconds)}`}><Timer size={14} /></span>
      {/if}
    </button>
    <span class="end">
      {#if channel.kind === "voice" && voice.length}
        <span class="timer tabular">{clock(core.now - since)}</span>
      {/if}
      {#if core.can(server.id, "CREATE_INVITE")}
        <button class="tool" type="button" aria-label="Créer une invitation" use:tooltip={"Créer une invitation"} onclick={() => ui.openModal(ServerInviteModal, { server, channelId: channel.id })}><UserPlus size={16} /></button>
      {/if}
      {#if canMove}
        <button class="tool" type="button" aria-label="Modifier le salon" use:tooltip={"Modifier le salon"} onclick={() => openChannelSettings(channel.id)}><Settings size={16} /></button>
      {/if}
      {#if channel.mentionCount > 0 && !selected}<NumberBadge count={channel.mentionCount} />{/if}
    </span>
  </div>

  {#if voice.length && !compactVoice}
    <ul class="voice">
      {#each voice as v (v.userId)}
        <li>
          <button
            class="vm"
            type="button"
            onclick={(e) => ((e.target as Element).closest(".live") ? call.openStream(v) : ui.openProfile(v.userId, e.currentTarget, "right", server.id))}
            oncontextmenu={(e) => ui.openContextMenu(e, participantMenu(v, server.id), core.displayName(v.userId, server.id), { title: core.displayName(v.userId, server.id), image: core.avatarUrl(v.userId, server.id), round: true })}
          >
            <Avatar src={core.avatarUrl(v.userId)} size={24} speaking={call.isSpeaking(v)} alt="" />
            <span class="vname ellipsis" class:speaking={call.isSpeaking(v)}>{core.displayName(v.userId, server.id)}</span>
            <span class="vicons">
              {#if v.directUnavailable}<span use:tooltip={"Pas de liaison avec cette personne"}><CloudOff size={16} /></span>{/if}
              {#if v.whisperingToMe}<span class="whisper" use:tooltip={"Te chuchote"} aria-label="Te chuchote"><Ear size={16} /></span>{/if}
              {#if v.video}<Video size={16} />{/if}
              {#if v.streaming}<span class="live" use:tooltip={"Regarder le stream"}>En direct</span>{/if}
              {#if v.selfMute || v.serverMute}<MicOff size={16} />{/if}
              {#if v.selfDeaf || v.serverDeaf}<HeadphoneOff size={16} />{/if}
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {:else if voice.length && compactVoice}
    <div class="stack" aria-label="{voice.length} personnes connectées">
      {#each voice.slice(0, 6) as v (v.userId)}<Avatar src={core.avatarUrl(v.userId)} size={24} />{/each}
    </div>
  {/if}

  {#if threads.length}
    <ul class="threads">
      {#each threads as t, i (t.id)}
        <li class:last={i === threads.length - 1}>
          <span class="spine" aria-hidden="true"></span>
          <button class="thread" class:selected={openThreadId === t.id} type="button" onclick={() => nav.openChannel(server.id, t.id)}>
            <span class="ellipsis">{t.name}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</li>

<style>
  /* Téléphone : lignes de 36 px (37 avec l'écart), sans boutons : l'appui long ouvre le menu. */
  :global([data-mobile]) .item {
    height: 36px;
    margin-top: 1px;
  }
  :global([data-mobile]) .item.selected {
    background: var(--bg-tab-selected);
    color: var(--text-normal);
  }
  :global([data-mobile]) .item:active {
    background: var(--bg-selected);
  }
  :global([data-mobile]) .pill {
    top: 14px;
  }
  :global([data-mobile]) .tool {
    display: none !important;
  }
  .item[data-drop]::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    height: 2px;
    border-radius: 1px;
    background: var(--status-online);
  }
  .item[data-drop="drop-before"]::after {
    top: -2px;
  }
  .item[data-drop="drop-after"]::after {
    bottom: -2px;
  }
  .whisper {
    display: flex;
    color: var(--warning);
  }
  .wrap {
    list-style: none;
  }
  .item {
    position: relative;
    display: flex;
    align-items: center;
    height: 32px;
    margin-top: 2px;
    border-radius: var(--r-8);
    color: var(--channel-default);
  }
  .item:hover {
    background: var(--bg-item-hover);
    color: var(--interactive-hover);
  }
  .item.selected {
    background: var(--bg-selected);
    color: var(--interactive-active);
  }
  .item.unread {
    color: var(--interactive-active);
  }
  .item.unread .name {
    font-weight: 600;
  }
  .item.muted {
    color: var(--interactive-muted);
  }
  .pill {
    position: absolute;
    left: -8px;
    top: 12px;
    width: 4px;
    height: 8px;
    border-radius: 0 4px 4px 0;
    background: var(--text-strong);
  }
  .link {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px;
    text-align: left;
    color: inherit;
  }
  .icon {
    display: flex;
    flex: none;
    color: var(--channel-default);
  }
  .selected .icon,
  .item:hover .icon {
    color: var(--interactive-normal);
  }
  .icon.here,
  .item:hover .icon.here {
    color: var(--status-online);
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .eph {
    display: flex;
    color: var(--text-muted);
  }
  .end {
    display: flex;
    align-items: center;
    gap: 4px;
    padding-right: 8px;
  }
  .timer {
    font-family: var(--font-code);
    font-size: var(--fs-12);
    color: var(--status-online);
  }
  .tool {
    display: none;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .tool:hover {
    color: var(--interactive-hover);
  }
  .item:hover .tool,
  .item.selected .tool,
  .tool:focus-visible {
    display: flex;
  }
  .voice {
    padding: 2px 0 6px 36px;
  }
  .vm {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 32px;
    padding: 0 8px;
    border-radius: var(--r-8);
    color: var(--channel-default);
    text-align: left;
  }
  .vm:hover {
    background: var(--bg-item-hover);
    color: var(--interactive-hover);
  }
  .vname {
    flex: 1;
    min-width: 0;
    font-size: var(--fs-14);
    font-weight: 500;
  }
  .vname.speaking {
    color: var(--text-normal);
  }
  .vicons {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--interactive-normal);
  }
  .live {
    height: 16px;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--danger);
    color: var(--white);
    font-size: calc(11px * var(--font-scale));
    font-weight: 600;
    line-height: calc(16px * var(--font-scale));
    text-transform: uppercase;
  }
  .stack {
    display: flex;
    gap: 4px;
    padding: 4px 0 4px 36px;
  }
  .threads {
    position: relative;
    padding-left: 24px;
  }
  .threads li {
    position: relative;
    display: flex;
    align-items: center;
  }
  .spine {
    position: absolute;
    left: -6px;
    top: -18px;
    bottom: 50%;
    width: 12px;
    border-left: 1px solid var(--interactive-muted);
    border-bottom: 1px solid var(--interactive-muted);
    border-bottom-left-radius: 6px;
  }
  .threads li:not(.last)::after {
    content: "";
    position: absolute;
    left: -6px;
    top: 0;
    bottom: 0;
    border-left: 1px solid var(--interactive-muted);
  }
  .thread {
    flex: 1;
    min-width: 0;
    height: 32px;
    margin-top: 2px;
    padding: 0 8px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--channel-default);
    text-align: left;
    display: flex;
    align-items: center;
  }
  .thread:hover {
    background: var(--bg-item-hover);
    color: var(--interactive-hover);
  }
  .thread.selected {
    background: var(--bg-selected);
    color: var(--interactive-active);
  }
</style>
