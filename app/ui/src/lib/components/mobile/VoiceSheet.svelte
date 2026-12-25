<!-- Un salon vocal, avant d'y entrer : qui est là, mon micro, « Rejoindre », la discussion. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { styleOf } from "../../decor/style.svelte";
  import { participantMenu } from "../../call/callMenus";
  import { ChevronDown, ChevronRight, HeadphoneOff, MessageCircle, Mic, MicOff, Monitor, UserPlus } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import ServerInviteModal from "../server/ServerInviteModal.svelte";
  import VoiceChatPanel from "../call/VoiceChatPanel.svelte";
  import ChannelDetails from "./ChannelDetails.svelte";
  import Page from "./Page.svelte";
  import Sheet from "./Sheet.svelte";

  let { channelId, onclose }: { channelId: string; onclose: () => void } = $props();
  const channel = $derived(core.channel(channelId));
  const server = $derived(core.server(channel?.serverId));
  const states = $derived(core.voice[channelId] ?? []);
  const full = $derived(!!channel && channel.userLimit > 0 && states.length >= channel.userLimit && !core.canIn(channelId, "MOVE_MEMBERS"));
  const allowed = $derived(core.canIn(channelId, "CONNECT"));
  const excluded = $derived(!!server && !!core.timeoutUntil(server.id, core.me!.userId));
  const label = $derived(excluded ? "Tu es exclu temporairement" : !allowed ? "Salon réservé" : full ? "Salon complet" : call.joining === channelId ? "Connexion…" : "Rejoindre le salon vocal");
  let chat = $state(false);
  // Entré (d'ici ou d'ailleurs), ou salon disparu : la feuille n'a plus lieu d'être.
  $effect(() => {
    if (!channel || call.isIn(channelId)) onclose();
  });
</script>

{#if channel && server}
  <Sheet label="Salon vocal {channel.name}" black onclose={onclose}>
    <header>
      <button type="button" aria-label="Fermer" onclick={onclose}><ChevronDown size={24} /></button>
      <button type="button" class="t" onclick={() => ui.openModal(ChannelDetails, { channelId })}><span class="ellipsis">{channel.name}</span><ChevronRight size={16} /></button>
      {#if core.can(server.id, "CREATE_INVITE")}<button type="button" aria-label="Inviter dans le salon" onclick={() => ui.openModal(ServerInviteModal, { server, channelId })}><UserPlus size={22} /></button>{/if}
    </header>
    <div class="body scroll">
      {#if states.length}
        <div class={["tiles", { one: states.length === 1 }]}>
          {#each states as s (s.userId)}
            {@const name = core.displayName(s.userId, server.id)}
            <button type="button" class="tile" style:background={(core.isMe(s.userId) ? core.me?.bannerColor : core.user(s.userId)?.bannerColor) ?? "var(--m-tile)"} onclick={(e) => ui.openProfile(s.userId, e.currentTarget, "right", server.id)} oncontextmenu={(e) => ui.openContextMenu(e, participantMenu(s, server.id), name, { title: name, image: core.avatarUrl(s.userId, server.id), round: true })}>
              <Avatar src={core.avatarUrl(s.userId, server.id)} decor={styleOf(s.userId)} size={56} speaking={s.speaking} alt="" />
              <span class="n">{#if s.streaming}<Monitor size={14} />{/if}{#if s.selfDeaf || s.serverDeaf}<HeadphoneOff size={14} />{:else if s.selfMute || s.serverMute}<MicOff size={14} />{/if}<span class="ellipsis">{name}</span></span>
            </button>
          {/each}
        </div>
      {:else}
        <p>Personne n'est encore là !<br />Quand tu auras envie de discuter, il te suffira d'entrer.</p>
      {/if}
    </div>
    <div class="bar">
      <button type="button" class={["sq", { off: ui.micMuted }]} aria-label={ui.micMuted ? "Entrer avec le micro" : "Entrer sans micro"} aria-pressed={ui.micMuted} onclick={() => call.toggleMute()}>{#if ui.micMuted}<MicOff size={24} />{:else}<Mic size={24} />{/if}</button>
      <button type="button" class="join" disabled={full || !allowed || excluded || call.joining !== null} aria-busy={call.joining === channelId} onclick={() => ((nav.callOpen = true), call.joinChannel(channelId))}>{label}</button>
      {#if core.canIn(channelId, "READ_HISTORY")}<button type="button" class="sq" aria-label="Afficher la discussion" onclick={() => (chat = true)}><MessageCircle size={24} /></button>{/if}
    </div>
  </Sheet>
  {#if chat}
    <Page title="Discussion de {channel.name}" bar={false} onclose={() => (chat = false)}>
      <div class="chat"><VoiceChatPanel {server} {channel} onclose={() => (chat = false)} /></div>
    </Page>
  {/if}
{/if}

<style>
  header {
    flex: none;
    display: flex;
    align-items: center;
    height: 48px;
    margin-top: -2px;
    padding: 0 9px;
  }
  header button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 46px;
    height: 48px;
    color: var(--text-normal);
  }
  header .t {
    flex: 1;
    min-width: 0;
    justify-content: flex-start;
    gap: 8px;
    padding-left: 18px;
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .body {
    min-height: 120px;
    padding: 12px 12px 24px;
  }
  p {
    padding-top: 20px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    text-align: center;
    color: var(--text-normal);
  }
  .tiles {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .one {
    grid-template-columns: 1fr;
  }
  .tile {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 128px;
    border-radius: 16px;
  }
  .n {
    position: absolute;
    bottom: 8px;
    display: flex;
    align-items: center;
    gap: 4px;
    max-width: calc(100% - 16px);
    height: 24px;
    padding: 0 8px;
    border-radius: 8px;
    background: rgba(0, 0, 0, 0.6);
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--white);
  }
  .n :global(svg) {
    flex: none;
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 16px;
    height: 79px;
    margin: 0 12px max(8px, var(--safe-b));
    padding: 0 16px;
    border: 1px solid #26262a;
    border-radius: 20px;
    background: var(--m-sheet);
  }
  .sq {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border-radius: 14px;
    color: var(--text-normal);
  }
  .off {
    background: rgba(242, 63, 67, 0.14);
    color: var(--danger);
  }
  .join {
    flex: 1;
    min-width: 0;
    height: 48px;
    border-radius: 14px;
    background: #248046;
    font-size: var(--fs-14);
    font-weight: 600;
    text-align: center;
    color: var(--white);
  }
  .join:active:not(:disabled) {
    background: #1a6535;
  }
  .join:disabled {
    opacity: 0.6;
  }
  .chat {
    flex: 1;
    min-height: 0;
    display: flex;
    padding-top: var(--safe-t);
  }
</style>
