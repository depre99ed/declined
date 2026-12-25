<!-- Détails d'un salon, d'un fil ou d'une conversation (on touche son nom) : membres, multimédia, épinglés, fils, liens, fichiers. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { avatarOf } from "../../util/avatar";
  import { muteChannelItem, userMenuItems } from "../../menus";
  import { openChannelSettings } from "../../open";
  import { ephemeralLabel, ephemeralMenu } from "../../util/ephemeral";
  import { statusLabel } from "../../util/status";
  import { dmMenu } from "../home/dmMenu";
  import { ArrowLeft, Bell, BellOff, ChevronRight, Ellipsis, Hash, Lock, MessagesSquare, Search, Settings, Timer, UserPlus, Volume2 } from "../../icons";
  import StyledName from "../../decor/StyledName.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import GroupIcon from "../ui/GroupIcon.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import AlbumGrid from "../chat/AlbumGrid.svelte";
  import PinsPopout from "../chat/PinsPopout.svelte";
  import ThreadsPopout from "../chat/ThreadsPopout.svelte";
  import ServerInviteModal from "../server/ServerInviteModal.svelte";
  import { MessageSearch } from "../chat/search.svelte";
  import Page from "./Page.svelte";
  import TabStrip from "./TabStrip.svelte";
  import MemberCards from "./MemberCards.svelte";
  import MessageCards from "./MessageCards.svelte";
  import SearchPage from "./SearchPage.svelte";
  import MutePage from "./MutePage.svelte";
  import NewMessage from "./NewMessage.svelte";

  type Tab = "members" | "media" | "pins" | "threads" | "links" | "files";
  let { channelId, tab: first = "members", onclose }: { channelId: string; tab?: Tab; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let tab = $state<Tab>(first);
  const dm = $derived(core.dm(channelId));
  const other = $derived(dm ? core.dmOther(dm) : undefined);
  const thread = $derived(core.threads[channelId]);
  const channel = $derived(core.channel(thread?.parentChannelId ?? channelId));
  const server = $derived(channel ? core.server(channel.serverId) : undefined);
  const name = $derived(dm ? core.dmTitle(dm) : (thread?.name ?? channel?.name ?? ""));
  const kind = $derived(
    dm ? (dm.kind === "dm" ? (other ? `${other.username} · ${statusLabel(other.status)}` : "") : `Groupe de ${dm.memberIds.length} membres`) : thread ? `Fil de #${channel?.name}` : channel?.kind === "voice" ? "Salon vocal" : channel?.forum ? "Salon forum" : channel?.private ? "Salon textuel privé" : "Salon textuel",
  );
  const textual = $derived(!channel?.forum || !!thread);
  const tabs = $derived([
    { value: "members" as const, label: "Membres" },
    ...(textual ? [{ value: "media" as const, label: "Contenu multimédia" }, { value: "pins" as const, label: "Messages épinglés" }] : []),
    ...(channel && channel.kind === "text" && !channel.forum && !thread ? [{ value: "threads" as const, label: "Fils" }] : []),
    ...(textual ? [{ value: "links" as const, label: "Liens" }, { value: "files" as const, label: "Fichiers" }] : []),
  ]);
  // Salon supprimé, conversation fermée pendant qu'on la regarde.
  $effect(() => {
    if (!dm && !thread && !channel) onclose();
  });

  // svelte-ignore state_referenced_locally
  const scope = dm ? { dmId: channelId } : { channelId };
  const links = new MessageSearch(() => (tab === "links" ? "http" : ""), () => scope);
  const files = new MessageSearch(() => "", () => scope);
  $effect(() => {
    files.hasAttachment = tab === "files";
  });

  const leave = () => ui.reset();
  function mute(e: MouseEvent) {
    if (!channel) return;
    const it = muteChannelItem(channel);
    if (!("label" in it)) return;
    if (it.submenu) ui.openModal(MutePage, { title: "Rendre ce salon muet", subtitle: "#" + channel.name, items: it.submenu });
    else it.onclick?.(e);
  }
  function more(e: MouseEvent) {
    if (!dm) return;
    if (dm.kind === "dm" && other) ui.openContextMenu(e, userMenuItems(other.userId, { dmId: dm.id }), name, { title: name, image: avatarOf(other), round: true });
    else dmMenu(e, dm);
  }
  function ephemeral() {
    if (!dm) return;
    const id = dm.id;
    ui.contextMenu = { x: 0, y: 0, label: "Messages éphémères", items: ephemeralMenu(dm.ephemeralSeconds, (seconds) => void core.backend.setDmEphemeral({ dmId: id, seconds })) };
  }
</script>

<Page title="Détails de {name}" panel bar={false} {onclose}>
  <header>
    <button type="button" aria-label="Retour" onclick={onclose}><ArrowLeft size={26} /></button>
    <span class="grow"></span>
    {#if textual}<button type="button" aria-label="Rechercher" onclick={() => ui.openModal(SearchPage, { serverId: server?.id, dmId: dm?.id })}><Search size={24} /></button>{/if}
    {#if channel && !thread}
      <button type="button" aria-label={channel.muted ? "Réactiver les notifications" : "Rendre le salon muet"} onclick={mute}>{#if channel.muted}<BellOff size={24} />{:else}<Bell size={24} />{/if}</button>
      {#if core.canIn(channel.id, "MANAGE_CHANNELS")}<button type="button" aria-label="Modifier le salon" onclick={() => openChannelSettings(channel.id)}><Settings size={24} /></button>{/if}
    {:else if dm}
      <button type="button" aria-label="Messages éphémères" onclick={ephemeral}><Timer size={24} /></button>
      <button type="button" aria-label="Plus" onclick={more}><Ellipsis size={24} /></button>
    {/if}
  </header>
  <div class="who">
    {#if dm && dm.kind === "dm"}
      <button type="button" aria-label="Profil de {name}" onclick={(e) => other && ui.openProfile(other.userId, e.currentTarget)}><Avatar src={avatarOf(other)} decor={other?.style} size={40} alt="" /></button>
    {:else if dm}
      <GroupIcon {dm} size={40} />
    {:else}
      <span class="tile">{#if thread || channel?.forum}<MessagesSquare size={24} />{:else if channel?.kind === "voice"}<Volume2 size={24} />{:else if channel?.private}<Lock size={24} />{:else}<Hash size={24} />{/if}</span>
    {/if}
    <div class="txt">
      <h1 class="ellipsis">{#if other}<StyledName {name} decor={other.style} />{:else}{name}{/if}</h1>
      <p class="ellipsis">{kind}</p>
    </div>
  </div>
  <TabStrip label="Détails" bind:value={tab} {tabs} />

  {#key tab}
    <div class={["body scroll", tab]}>
      {#if tab === "members"}
        {#if channel?.topic && !thread}<div class="topic native-select"><Markdown content={channel.topic} serverId={server?.id ?? null} /></div>{/if}
        {#if dm?.ephemeralSeconds || channel?.ephemeralSeconds}
          <p class="topic eph"><Timer size={16} />Messages éphémères : effacés chez tout le monde après {ephemeralLabel((dm?.ephemeralSeconds ?? channel?.ephemeralSeconds)!)}.</p>
        {/if}
        {#if server && core.can(server.id, "CREATE_INVITE")}
          <button type="button" class="invite" onclick={() => ui.openModal(ServerInviteModal, { server, channelId: channel?.id })}><UserPlus size={24} />Inviter des membres<span><ChevronRight size={24} /></span></button>
        {:else if dm && !dm.isRequest}
          <button type="button" class="invite" onclick={() => ui.openModal(NewMessage, dm.kind === "group_dm" ? { addTo: dm.id } : { withIds: dm.memberIds })}><UserPlus size={24} />{dm.kind === "group_dm" ? "Ajouter au groupe" : "Créer un groupe avec cette personne"}<span><ChevronRight size={24} /></span></button>
        {/if}
        <MemberCards {server} {dm} memberIds={thread?.memberIds} />
      {:else if tab === "media"}
        <AlbumGrid {channelId} serverId={server?.id ?? null} onclose={leave} />
      {:else if tab === "pins"}
        <PinsPopout bare {channelId} serverId={server?.id ?? null} onjump={leave} />
      {:else if tab === "threads" && channel}
        <ThreadsPopout bare {channel} onjump={leave} />
      {:else if tab === "links"}
        <MessageCards find={links} serverId={server?.id} titles={false} onleave={leave} />
      {:else}
        <MessageCards find={files} serverId={server?.id} titles={false} onleave={leave} />
      {/if}
    </div>
  {/key}
</Page>

<style>
  header {
    flex: none;
    display: flex;
    align-items: center;
    height: calc(var(--safe-t) + 56px);
    padding: var(--safe-t) 16px 0 0;
  }
  header button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    color: var(--interactive-normal);
  }
  header button:first-child {
    width: 56px;
  }
  .grow {
    flex: 1;
  }
  .who {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 16px;
  }
  .tile {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: var(--r-8);
    background: var(--m-card);
    color: var(--text-normal);
  }
  .txt {
    min-width: 0;
  }
  h1 {
    font-size: calc(18px * var(--font-scale));
    font-weight: 500;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-normal);
  }
  .txt p {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 24px 16px calc(24px + var(--safe-b));
    animation: in var(--t-fast) var(--ease);
  }
  .body > :global(*) {
    flex-shrink: 0;
  }
  .links,
  .files {
    padding-top: 16px;
  }
  .body > :global(.m-title:first-child) {
    padding-top: 0;
  }
  .topic {
    margin-bottom: 16px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .eph {
    display: flex;
    gap: 8px;
    color: var(--text-muted);
  }
  .invite {
    display: flex;
    align-items: center;
    gap: 16px;
    min-height: 57px;
    padding: 0 16px;
    border: 1px solid var(--m-tile-line);
    border-radius: var(--m-r);
    background: var(--m-tile);
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
    text-align: left;
  }
  .invite:active {
    background: var(--m-press);
  }
  .invite span {
    display: flex;
    margin-left: auto;
    color: var(--interactive-normal);
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
</style>
