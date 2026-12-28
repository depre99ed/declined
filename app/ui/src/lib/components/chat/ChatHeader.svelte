<!-- En-tête de conversation (48 px) : titre, sujet, actions (appel, épinglés, fils, membres, profil), recherche. -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import StyledName from "../../decor/StyledName.svelte";
  import { ephemeralLabel, ephemeralMenu, ephemeralShort, EPHEMERAL_NOTE } from "../../util/ephemeral";
  import HomonymMark from "../user/HomonymMark.svelte";
  import GroupIcon from "../ui/GroupIcon.svelte";
  import type { Channel, DmChannel, Server, Thread } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { IdCard, Hash, Lock, Phone, Video, Pin, UserPlus, CircleUserRound, Users, Search, X, MessagesSquare, Bell, BellOff, Timer, ChevronRight, Images, LinkIcon } from "../../icons";
  import AlbumModal from "./AlbumModal.svelte";
  import DmWebhooksModal from "../webhooks/DmWebhooksModal.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Popout from "../ui/Popout.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import PinsPopout from "./PinsPopout.svelte";
  import ThreadsPopout from "./ThreadsPopout.svelte";
  import CreateGroupPopout from "../home/CreateGroupPopout.svelte";
  import Markdown from "./Markdown.svelte";
  import Modal from "../ui/Modal.svelte";
  import { muteChannelItem } from "../../menus";

  let { server, dm, channel, thread }: { server?: Server; dm?: DmChannel; channel?: Channel; thread?: Thread } = $props();
  const other = $derived(dm ? core.dmOther(dm) : undefined);
  let pinBtn = $state<HTMLElement>();
  let threadBtn = $state<HTMLElement>();
  let addBtn = $state<HTMLElement>();
  let search = $state(nav.searchText);
  $effect(() => void (search = nav.searchText));
  let editingName = $state(false);
  let groupName = $state("");
  let topicOpen = $state(false);

  const searchPlaceholder = $derived(server ? `Rechercher ${server.name}` : other ? `Rechercher ${other.displayName}` : dm ? `Rechercher ${core.dmTitle(dm)}` : "Rechercher");

  function submitSearch(e: KeyboardEvent) {
    if (e.key === "Enter") {
      nav.searchText = search.trim();
      nav.searchOpen = true;
    } else if (e.key === "Escape") {
      search = "";
      nav.searchOpen = false;
      (e.currentTarget as HTMLInputElement).blur();
    }
  }

  function mute(e: MouseEvent) {
    if (!channel) return;
    const item = muteChannelItem(channel);
    if (!("label" in item)) return;
    if (item.submenu) ui.openMenuAt((e.currentTarget as HTMLElement).getBoundingClientRect(), item.submenu, item.label, true);
    else item.onclick?.(e);
  }

  async function renameGroup() {
    editingName = false;
    if (dm && groupName.trim() !== (dm.name ?? "")) await core.backend.updateGroupDm({ dmId: dm.id, name: groupName.trim() });
  }

  function openEphemeral(e: MouseEvent) {
    if (!dm) return;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const id = dm.id;
    ui.contextMenu = { x: r.left, y: r.bottom + 4, label: "Messages éphémères", items: ephemeralMenu(dm.ephemeralSeconds, (seconds) => void core.backend.setDmEphemeral({ dmId: id, seconds })) };
  }
  const ephemeral = $derived(dm ? dm.ephemeralSeconds : (channel?.ephemeralSeconds ?? null));
</script>

{#snippet eph()}
  {#if ephemeral}
    <span class="eph" use:tooltip={{ text: `Messages éphémères : effacés chez tout le monde après ${ephemeralLabel(ephemeral)}. ${EPHEMERAL_NOTE}`, side: "bottom" }}><Timer size={14} /> {ephemeralShort(ephemeral)}</span>
  {/if}
{/snippet}

<header class="hdr">
  <div class="title">
    {#if thread && channel}
      <button class="crumb" type="button" onclick={() => server && nav.openChannel(server.id, channel.id)}>
        <Hash size={20} />
        <span>{channel.name}</span>
      </button>
      <ChevronRight size={16} />
      <MessagesSquare size={20} />
      <h1 class="ellipsis">{thread.name}</h1>
    {:else if channel}
      <span class="ic">{#if channel.private}<Lock size={22} />{:else if channel.forum}<MessagesSquare size={22} />{:else}<Hash size={22} />{/if}</span>
      <h1 class="ellipsis">{channel.name}</h1>
      {@render eph()}
      {#if channel.topic}
        <span class="divider" aria-hidden="true"></span>
        <button class="topic ellipsis" type="button" onclick={() => (topicOpen = true)}>{channel.topic}</button>
      {/if}
    {:else if dm && dm.kind === "dm" && other}
      <button class="who" type="button" onclick={(e) => ui.openProfile(other.userId, e.currentTarget, "bottom")}>
        <Avatar src={avatarOf(other)} size={24} status={other.status} alt="" />
        <h1 class="ellipsis"><StyledName name={other.displayName} decor={other.style} /></h1>
      </button>
      <SecurityBadges user={other} />
      <HomonymMark user={other} />
      {#if dm.asIdentity}<span class="eph" use:tooltip={{ text: "Ici, cette personne te connaît seulement sous ton identité séparée.", side: "bottom" }}><IdCard size={14} /> Tu écris en tant que {dm.asIdentity}</span>{/if}
      {@render eph()}
    {:else if dm}
      <GroupIcon {dm} size={24} />
      {#if editingName}
        <!-- svelte-ignore a11y_autofocus -->
        <input class="rename" bind:value={groupName} autofocus maxlength="100" aria-label="Nom du groupe" onblur={renameGroup} onkeydown={(e) => (e.key === "Enter" ? renameGroup() : e.key === "Escape" && (editingName = false))} />
      {:else}
        <button class="gname ellipsis" type="button" use:tooltip={"Modifier le nom du groupe"} onclick={() => ((groupName = dm.name ?? ""), (editingName = true))}>{core.dmTitle(dm)}</button>
      {/if}
      {@render eph()}
    {/if}
  </div>

  <div class="tools">
    {#if dm}
      <IconButton icon={Phone} label="Démarrer un appel vocal" tipSide="bottom" disabled={dm.isRequest || !!other?.keyChanged} onclick={() => dm && call.startDm(dm.id, false)} />
      <IconButton icon={Video} label="Démarrer un appel vidéo" tipSide="bottom" disabled={dm.isRequest || !!other?.keyChanged} onclick={() => dm && call.startDm(dm.id, true)} />
      <IconButton icon={Timer} label={dm.ephemeralSeconds ? `Messages éphémères : ${ephemeralLabel(dm.ephemeralSeconds)}` : "Messages éphémères"} tipSide="bottom" active={!!dm.ephemeralSeconds} data-menu-trigger onclick={openEphemeral} />
    {:else if channel && !thread}
      {#if !channel.forum}<span bind:this={threadBtn} class="anchor"><IconButton icon={MessagesSquare} label="Fils" tipSide="bottom" active={ui.popout === "threads"} onclick={() => ui.togglePopout("threads")} /></span>{/if}
      <IconButton icon={channel.muted ? BellOff : Bell} label={channel.muted ? "Réactiver les notifications" : "Rendre le salon muet"} tipSide="bottom" active={channel.muted} data-menu-trigger onclick={mute} />
    {/if}
    {#if !thread}
      <IconButton icon={Images} label="Album" tipSide="bottom" onclick={() => ui.openModal(AlbumModal, { channelId: dm?.id ?? channel!.id, serverId: server?.id ?? null })} />
    {/if}
    {#if dm && !dm.isRequest}
      <span class="anchor roomy"><IconButton icon={LinkIcon} label="Webhooks" tipSide="bottom" onclick={() => dm && ui.openModal(DmWebhooksModal, { dm })} /></span>
    {/if}
    <span bind:this={pinBtn} class="anchor"><IconButton icon={Pin} label="Messages épinglés" tipSide="bottom" active={ui.popout === "pins"} onclick={() => ui.togglePopout("pins")} /></span>
    {#if dm}
      <span bind:this={addBtn} class="anchor"><IconButton icon={UserPlus} label="Ajouter des amis au MP" tipSide="bottom" active={ui.popout === "adddm"} onclick={() => ui.togglePopout("adddm")} /></span>
      {#if dm.kind === "dm"}
        <IconButton
          icon={CircleUserRound}
          label={nav.prefs.showDmProfile ? "Masquer le profil de l'utilisateur" : "Afficher le profil de l'utilisateur"}
          tipSide="bottom"
          active={nav.prefs.showDmProfile}
          onclick={() => {
            nav.prefs.showDmProfile = !nav.prefs.showDmProfile;
            nav.savePrefs();
          }}
        />
      {/if}
    {/if}
    {#if server || dm?.kind === "group_dm"}
      <IconButton
        icon={Users}
        label={nav.prefs.showMembers ? "Masquer la liste des membres" : "Afficher la liste des membres"}
        tipSide="bottom"
        active={nav.prefs.showMembers}
        onclick={() => {
          nav.prefs.showMembers = !nav.prefs.showMembers;
          nav.savePrefs();
        }}
      />
    {/if}
    <div class="search" class:filled={!!search}>
      <input bind:value={search} placeholder={searchPlaceholder} aria-label={searchPlaceholder} onkeydown={submitSearch} />
      {#if search}
        <button type="button" aria-label="Effacer la recherche" onclick={() => ((search = ""), (nav.searchOpen = false))}><X size={16} /></button>
      {:else}
        <Search size={16} />
      {/if}
    </div>
  </div>
</header>

{#if ui.popout === "pins"}
  <Popout anchor={pinBtn} side="bottom" align="end" label="Messages épinglés" onclose={() => (ui.popout = null)}>
    <PinsPopout channelId={thread?.id ?? channel?.id ?? dm!.id} serverId={server?.id ?? null} />
  </Popout>
{/if}
{#if ui.popout === "threads" && channel}
  <Popout anchor={threadBtn} side="bottom" align="end" label="Fils" onclose={() => (ui.popout = null)}>
    <ThreadsPopout {channel} />
  </Popout>
{/if}
{#if ui.popout === "adddm" && dm}
  <Popout anchor={addBtn} side="bottom" align="end" label="Ajouter des amis" onclose={() => (ui.popout = null)}>
    <CreateGroupPopout addTo={dm.kind === "group_dm" ? dm.id : undefined} withIds={dm.kind === "dm" ? dm.memberIds : []} onclose={() => (ui.popout = null)} />
  </Popout>
{/if}
{#if topicOpen && channel}
  <Modal title="#{channel.name}" onclose={() => (topicOpen = false)}>
    <Markdown content={channel.topic} serverId={server?.id ?? null} />
  </Modal>
{/if}

<style>
  .hdr {
    flex: none;
    height: calc(var(--header-h) + 1px);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--line);
  }
  .title {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--interactive-normal);
  }
  .ic {
    display: flex;
    flex: none;
  }
  h1 {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-strong);
    min-width: 0;
  }
  .crumb {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-normal);
  }
  .crumb:hover span {
    text-decoration: underline;
  }
  .eph {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 6px;
    border-radius: var(--r-4);
    background: var(--bg-tab-selected);
    font-size: var(--fs-12);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    color: var(--text-normal);
  }
  .divider {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    margin: 0 10px 0 8px;
    background: var(--line-input);
    flex: none;
  }
  .topic {
    min-width: 0;
    font-size: var(--fs-14);
    color: var(--text-muted);
    text-align: left;
  }
  .topic:hover {
    color: var(--text-normal);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .who:hover h1 {
    text-decoration: underline;
  }
  .gname {
    min-width: 0;
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
    padding: 2px 4px;
    border-radius: var(--r-4);
    border: 1px solid transparent;
  }
  .gname:hover {
    border-color: var(--line-input);
  }
  .rename {
    font-size: var(--fs-16);
    font-weight: 600;
    padding: 2px 4px;
    border-radius: var(--r-4);
    border: 1px solid var(--accent);
    background: var(--bg-input-alt);
    outline: none;
  }
  .tools {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .anchor {
    display: flex;
  }
  /* Fenêtre étroite : le nom de la personne passe avant. L'entrée reste dans le menu de la conversation. */
  @media (max-width: 1080px) {
    .roomy {
      display: none;
    }
  }
  .search {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 240px;
    height: 32px;
    margin-left: 8px;
    padding: 0 8px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-input-alt);
    color: var(--interactive-normal);
    transition: width var(--t-mid) var(--ease);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    font-size: var(--fs-14);
  }
  .search input::placeholder {
    color: var(--text-placeholder);
  }
  .search button {
    display: flex;
    color: var(--interactive-normal);
  }
  @media (max-width: 1200px) {
    .search {
      width: 160px;
    }
  }
  @media (max-width: 1100px) {
    .topic,
    .divider {
      display: none;
    }
  }
</style>
