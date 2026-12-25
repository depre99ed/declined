<script lang="ts">
  import { styleOf } from "../../decor/style.svelte";
  import { drag, dropInRail, folderName, leaveFolder, moveInRail, putTogether, railEntries, railPlace, setFolder, undoFolder, type RailEntry } from "../../state/order.svelte";
  import GroupIcon from "../ui/GroupIcon.svelte";
  import { openAddServer, openCreateCategory, openCreateChannel, openServerSettings } from "../../open";
  import { openWipe } from "../../wipe";
  import { hideMenu } from "../../privacy/actions";
  import { leaveServerItem, muteServerItem } from "../../menus";
  import { call } from "../../call/call.svelte";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { serverSheet } from "../mobile/serverSheet";
  import { ui, type MenuItem } from "../../state/ui.svelte";
  import { initials } from "../../util/avatar";
  import { copyText } from "../../util/clipboard";
  import { CirclePlus, Check, UserPlus, Settings, IdCard, Hash, Folder, Eraser, ChevronUp, ChevronDown, Pencil, X } from "../../icons";
  import RailItem from "./RailItem.svelte";
  import RailFolder from "./RailFolder.svelte";
  import FolderModal from "../server/FolderModal.svelte";
  import Logo from "./Logo.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import ServerInviteModal from "../server/ServerInviteModal.svelte";
  import type { DmChannel, Server } from "../../api/types";

  const isHome = $derived(nav.route.view !== "server");
  // L'appel où l'on est reste sous « Messages privés » : un clic y ramène, d'où qu'on soit.
  const callDm = $derived(call.server ? undefined : core.dms.find((d) => d.id === call.channelId));
  const atCall = $derived(!!call.channelId && nav.channelId === call.channelId);
  const callLabel = $derived(`Retourner dans l'appel : ${call.title}${call.server ? `, ${call.server.name}` : ""}`);
  const unreadDms = $derived(core.dms.filter((d) => d.mentionCount > 0 && !d.isRequest && d.id !== callDm?.id));
  const entries = $derived(railEntries());

  function backToCall() {
    if (!call.channelId) return;
    if (vp.mobile) return void (nav.callOpen = true);
    if (call.server) nav.openChannel(call.server.id, call.channelId);
    else nav.openDm(call.channelId);
  }

  /** Tout ce que fait le glisser-déposer, au clavier et au menu. */
  function placeItems(s: Server): MenuItem[] {
    const { at, count, folder } = railPlace(s.id);
    const others = entries.filter((e) => e.id !== s.id && e.id !== folder?.id);
    const folders = others.filter((e) => e.folder);
    const singles = others.filter((e) => !e.folder);
    const items: MenuItem[] = [
      { label: folder ? "Monter dans le dossier" : "Monter dans la liste", icon: ChevronUp, disabled: at <= 0, onclick: () => moveInRail(s.id, -1) },
      { label: folder ? "Descendre dans le dossier" : "Descendre dans la liste", icon: ChevronDown, disabled: at >= count - 1, onclick: () => moveInRail(s.id, 1) },
    ];
    if (others.length)
      items.push({
        label: "Mettre dans un dossier",
        icon: Folder,
        submenu: [
          ...folders.map((e) => ({ label: folderName(e.folder!), icon: Folder, onclick: () => putTogether(s.id, e.id) })),
          ...(folders.length && singles.length ? [{ kind: "separator" as const }] : []),
          ...singles.map((e) => ({ label: `Nouveau, avec ${e.servers[0].name}`, onclick: () => putTogether(s.id, e.id) })),
        ],
      });
    if (folder) items.push({ label: "Sortir du dossier", icon: X, onclick: () => leaveFolder(s.id) });
    return items;
  }

  function folderMenu(e: MouseEvent, r: RailEntry) {
    const f = r.folder!;
    const { at, count } = railPlace(f.id);
    const unread = r.servers.filter((s) => s.unread || s.mentionCount);
    const items: MenuItem[] = [
      { label: "Marquer le dossier comme lu", icon: Check, disabled: !unread.length, onclick: () => unread.forEach((s) => void core.backend.markServerRead({ serverId: s.id })) },
      { label: "Monter dans la liste", icon: ChevronUp, disabled: at <= 0, onclick: () => moveInRail(f.id, -1) },
      { label: "Descendre dans la liste", icon: ChevronDown, disabled: at >= count - 1, onclick: () => moveInRail(f.id, 1) },
      { kind: "separator" },
      { label: "Nom et couleur", icon: Pencil, onclick: () => ui.openModal(FolderModal, { folder: f }) },
      { label: "Défaire le dossier", icon: X, onclick: () => undoFolder(f.id) },
    ];
    ui.openContextMenu(e, items, `Menu du dossier ${folderName(f)}`);
  }
  function drop(e: DragEvent) {
    e.preventDefault();
    e.stopPropagation();
    dropInRail();
  }

  function serverMenu(e: MouseEvent, s: Server) {
    if (vp.mobile) {
      e.preventDefault();
      return serverSheet(s, placeItems(s));
    }
    const items: MenuItem[] = [
      { label: "Marquer comme lu", icon: Check, disabled: !s.unread && !s.mentionCount, onclick: () => core.backend.markServerRead({ serverId: s.id }) },
      ...placeItems(s),
      { kind: "separator" },
      { label: "Inviter sur le serveur", icon: UserPlus, disabled: !core.can(s.id, "CREATE_INVITE"), onclick: () => ui.openModal(ServerInviteModal, { server: s }) },
    ];
    if (core.can(s.id, "MANAGE_SERVER")) {
      items.push({ label: "Paramètres du serveur", icon: Settings, onclick: () => openServerSettings(s.id) });
    }
    if (core.can(s.id, "MANAGE_CHANNELS")) {
      items.push({ label: "Créer un salon", icon: Hash, onclick: () => openCreateChannel(s.id) });
      items.push({ label: "Créer une catégorie", icon: Folder, onclick: () => openCreateCategory(s.id) });
    }
    items.push({ kind: "separator" });
    items.push(muteServerItem(s));
    items.push(...hideMenu(s.id, s.name, s.hidden));
    items.push({ label: "Effacer mes messages ici", icon: Eraser, danger: true, onclick: () => openWipe(s.id, `le serveur ${s.name}`) });
    items.push(leaveServerItem(s));
    items.push({ kind: "separator" });
    items.push({ label: "Copier l'identifiant du serveur", icon: IdCard, onclick: () => copyText(s.id) });
    ui.openContextMenu(e, items, `Menu de ${s.name}`);
  }
</script>

<nav class="rail scroll-thin" aria-label="Serveurs">
  <div role="list" class="list">
    <RailItem label="Messages privés" selected={isHome && !(callDm && atCall) && !nav.adding} onclick={() => nav.home()}>
      <Logo size={24} />
    </RailItem>
    {#if call.channelId && (callDm || call.server)}
      <RailItem label={callLabel} live={call.screen ? "screen" : "voice"} selected={atCall} mentions={callDm?.mentionCount ?? 0} onclick={backToCall}>
        {#if callDm}{@render dmIcon(callDm)}{:else if call.server}{@render serverIcon(call.server)}{/if}
      </RailItem>
    {/if}
    {#each unreadDms as d (d.id)}
      <RailItem label={core.dmTitle(d)} mentions={d.mentionCount} onclick={() => nav.openDm(d.id)}>
        {@render dmIcon(d)}
      </RailItem>
    {/each}
    <div class="sep" role="separator"></div>
    {#each entries as r (r.id)}
      {#if r.folder}
        {@const f = r.folder}
        <div
          role="presentation"
          class={["dw", drag.mark(f.id), { dragging: drag.id === f.id }]}
          draggable={!vp.mobile}
          ondragstart={(e) => drag.start(e, "folder", f.id)}
          ondragover={(e) => drag.overRail(e, f.id, { open: f.open })}
          ondrop={drop}
          ondragend={() => drag.end()}
        >
          <RailFolder folder={f} label={folderName(f)} servers={r.servers} ontoggle={() => setFolder(f.id, { open: !f.open })} oncontextmenu={(e) => folderMenu(e, r)}>
            {#each r.servers as s (s.id)}{@render server(s, true)}{/each}
          </RailFolder>
        </div>
      {:else}
        {@render server(r.servers[0], false)}
      {/if}
    {/each}
    <div role="presentation" class={["dw", drag.mark("end") && "drop-before"]} ondragover={(e) => drag.overRail(e, "end")} ondrop={drop}>
      <RailItem label="Ajouter un serveur" accent selected={vp.mobile && nav.adding} onclick={() => (vp.mobile ? (nav.adding = true) : openAddServer())}>
        <CirclePlus size={24} />
      </RailItem>
    </div>
  </div>
</nav>

{#snippet server(s: Server, inside: boolean)}
  <div
    role="presentation"
    class={["dw", drag.mark(s.id), { dragging: drag.id === s.id }]}
    draggable={!vp.mobile}
    ondragstart={(e) => drag.start(e, "server", s.id)}
    ondragover={(e) => drag.overRail(e, s.id, { inside })}
    ondrop={drop}
    ondragend={() => drag.end()}
  >
    <RailItem
      label={s.name}
      selected={nav.serverId === s.id && !nav.adding}
      unread={s.unread}
      mentions={s.mentionCount}
      hidden={s.hidden}
      onclick={() => nav.openServer(s.id)}
      oncontextmenu={(e) => serverMenu(e, s)}
    >
      {@render serverIcon(s)}
    </RailItem>
  </div>
{/snippet}

{#snippet serverIcon(s: Server)}
  {#if s.icon}<img src={s.icon.url} alt="" />{:else}<span class="ini">{initials(s.name)}</span>{/if}
{/snippet}

{#snippet dmIcon(d: DmChannel)}
  {#if d.kind === "dm"}
    <Avatar src={core.avatarUrl(d.memberIds[0])} decor={styleOf(d.memberIds[0])} size={40} alt="" />
  {:else}
    <GroupIcon dm={d} size={40} />
  {/if}
{/snippet}

<style>
  :global([data-mobile]) .rail {
    padding: 6px 0 calc(88px + var(--safe-b));
  }
  :global([data-mobile]) .sep {
    width: 48px;
    margin: 0 0 12px;
  }
  .dw {
    position: relative;
  }
  .dw.dragging {
    opacity: 0.4;
  }
  .dw:global(.drop-before)::before,
  .dw:global(.drop-after)::after {
    content: "";
    position: absolute;
    left: 16px;
    right: 16px;
    height: 3px;
    border-radius: 2px;
    background: var(--status-online);
  }
  .dw:global(.drop-before)::before {
    top: -6px;
  }
  .dw:global(.drop-after)::after {
    bottom: 2px;
  }
  /* Déposé ici, il forme un dossier ou y entre. */
  .dw:global(.drop-into) > :global(.item .icon),
  .dw:global(.drop-into) > :global(.folder > .head .icon) {
    outline: 3px solid var(--status-online);
    outline-offset: 1px;
  }
  .rail {
    flex: none;
    width: var(--rail-w);
    padding-bottom: calc(var(--userpanel-h) + 16px);
    background: var(--wash, none) var(--bg-app);
  }
  .rail::-webkit-scrollbar {
    width: 0;
  }
  .list {
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  .sep {
    width: 32px;
    height: 1px;
    background: var(--line);
    margin: 0 0 8px;
    flex: none;
  }
  .ini {
    font-size: calc(14px * var(--font-scale));
    font-weight: 500;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }
</style>
