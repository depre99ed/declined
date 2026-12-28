<!--
  Conversation (salon, fil en pleine page, MP, groupe) : en-tête, bandeaux de sécurité, messages,
  zone de saisie, panneau de droite (membres / profil / fil / recherche), glisser-déposer de fichiers.
-->
<script lang="ts">
  import type { Channel, DmChannel, Server } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { vp } from "../../state/viewport.svelte";
  import ChatBar from "../mobile/ChatBar.svelte";
  import { call } from "../../call/call.svelte";
  import { droppedFiles } from "../../util/drop";
  import { Upload, TriangleAlert, CircleDot, ShieldAlert, Ban, Bot } from "../../icons";
  import ChatHeader from "./ChatHeader.svelte";
  import DmCallPanel from "../call/DmCallPanel.svelte";
  import MessageList from "./MessageList.svelte";
  import Composer from "./Composer.svelte";
  import TimeoutNotice from "./TimeoutNotice.svelte";
  import NoWriteNotice from "./NoWriteNotice.svelte";
  import TypingIndicator from "./TypingIndicator.svelte";
  import ThreadPanel from "./ThreadPanel.svelte";
  import ForumView from "../forum/ForumView.svelte";
  import SearchPanel from "./SearchPanel.svelte";
  import MemberList from "../server/MemberList.svelte";
  import GroupMembers from "./GroupMembers.svelte";
  import DmProfilePanel from "../profile/DmProfilePanel.svelte";
  import Button from "../ui/Button.svelte";
  import GhostBanner from "../privacy/GhostBanner.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import { ChatCtx, setChat } from "./chatContext.svelte";

  let { channelId, dm, server, channel }: { channelId: string; dm?: DmChannel; server?: Server; channel?: Channel } = $props();

  const thread = core.threads[channelId];
  const parent = thread ? core.channel(thread.parentChannelId) : channel;
  const ctx = new ChatCtx({ channelId, serverId: server?.id ?? null, dm, channel: parent, thread });
  setChat(ctx);

  const liveDm = $derived(dm ? (core.dm(dm.id) ?? dm) : undefined);
  const liveChannel = $derived(parent ? (core.channel(parent.id) ?? parent) : undefined);
  const other = $derived(liveDm ? core.dmOther(liveDm) : undefined);
  const name = $derived(thread ? thread.name : liveDm ? core.dmTitle(liveDm) : (liveChannel?.name ?? ""));
  const placeholder = $derived(
    thread ? `Envoyer un message dans ${thread.name}` : liveDm ? (liveDm.kind === "dm" ? `Envoyer un message à @${name}` : `Envoyer un message dans ${name}`) : `Envoyer un message dans #${name}`,
  );
  const ephemeral = $derived(liveDm ? liveDm.ephemeralSeconds : (liveChannel?.ephemeralSeconds ?? null));
  const slowmode = $derived(liveChannel?.slowmodeSeconds ?? 0);
  const excluded = $derived(server && core.me ? core.timeoutUntil(server.id, core.me.userId) : null);
  const canSend = $derived(ctx.can("SEND_MESSAGES"));
  // Sans cette permission, déposer un fichier ne propose rien.
  const canDrop = $derived(canSend && ctx.can("ATTACH_FILES"));
  const blocked = $derived(other?.relationship === "blocked");
  const keyChanged = $derived(!!other?.keyChanged);
  let cooldown = $state(0);
  const forum = $derived(!thread && !!liveChannel?.forum);
  /** Sujet ouvert en grand, à la place de la liste (qui garde sa recherche et son tri). */
  const topic = $derived(forum && nav.openThread && core.threads[nav.openThread]?.parentChannelId === channelId ? nav.openThread : null);

  const rightPanel = $derived.by(() => {
    if (vp.mobile) return null; // membres, profil et recherche ont leur page (mobile/ChannelDetails)
    if (nav.searchOpen) return "search";
    if (nav.openThread && core.threads[nav.openThread] && !thread) return "thread";
    if (liveDm?.kind === "dm") return nav.prefs.showDmProfile ? "profile" : null;
    if (liveDm?.kind === "group_dm") return nav.prefs.showMembers ? "group" : null;
    if (server) return nav.prefs.showMembers ? "members" : null;
    return null;
  });

  // ---------- Glisser-déposer ----------
  let dragging = $state(false);
  let depth = 0;
  const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes("Files");
  function dragenter(e: DragEvent) {
    if (!hasFiles(e) || !canDrop || blocked || keyChanged) return;
    e.preventDefault();
    depth++;
    dragging = true;
  }
  function dragleave() {
    depth = Math.max(0, depth - 1);
    if (!depth) dragging = false;
  }
  function drop(e: DragEvent) {
    e.preventDefault();
    depth = 0;
    dragging = false;
    const files = Array.from(e.dataTransfer?.files ?? []);
    if (files.length)
      droppedFiles(files).then(
        (list) => ctx.composer?.addFiles(list),
        (err) => ui.toast("error", errorText(err)),
      );
  }
  /** Bots qui reçoivent tout ce qui s'écrit ici, choisis par un administrateur. */
  const readers = $derived((server?.bots ?? []).filter((b) => b.readingIds.includes(thread?.parentChannelId ?? channelId)));
</script>

{#if vp.mobile}
  {#if !topic}<ChatBar {server} dm={liveDm} channel={liveChannel} {thread} />{/if}
{:else}
  <ChatHeader {server} dm={liveDm} channel={liveChannel} {thread} />
{/if}
{#if liveDm && !(vp.mobile && call.isIn(liveDm.id))}<DmCallPanel dm={liveDm} />{/if}

<div class="content">
  {#if forum && server && liveChannel}
    <ForumView channel={liveChannel} serverId={server.id} hidden={!!topic} />
    {#if topic}
      {#key topic}
        <ThreadPanel threadId={topic} {server} full />
      {/key}
    {/if}
  {:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <section class="chat" aria-label="Conversation {name}" ondragenter={dragenter} ondragover={(e) => dragging && e.preventDefault()} ondragleave={dragleave} ondrop={drop}>
    {#if other?.ghost && !liveDm?.isRequest && !blocked}<GhostBanner user={other} />{/if}
    {#if other && !other.official}
      <div class="notice warn" role="note">
        <TriangleAlert size={16} />
        <span><strong>{other.displayName}</strong> utilise une version non officielle de Declined : l'effacement de tes messages et la protection contre les captures ne sont pas garantis chez cette personne.</span>
      </div>
    {/if}
    {#if readers.length}
      <div class="notice bot" role="note">
        <Bot size={16} />
        <span>{readers.length > 1 ? "Des bots lisent" : "Un bot lit"} tous les messages de ce salon : <strong>{readers.map((b) => core.displayName(b.userId, server?.id)).join(", ")}</strong>.</span>
      </div>
    {/if}
    {#if other?.recordingDetected}
      <div class="notice rec" role="note">
        <CircleDot size={16} />
        <span>Logiciel d'enregistrement détecté chez <strong>{other.displayName}</strong>. Évite d'envoyer des informations sensibles.</span>
      </div>
    {/if}

    <MessageList />

    <div class="tslot">
      <TypingIndicator {channelId} serverId={server?.id ?? null} {slowmode} {cooldown} />
    </div>

    {#if keyChanged && other}
      <div class="block danger" role="alert">
        <ShieldAlert size={20} />
        <div class="btxt">
          <strong>La clé de sécurité de {other.displayName} a changé.</strong>
          <span>La conversation est bloquée tant que vous n'avez pas comparé de nouveaux mots de vérification, de vive voix ou par appel.</span>
        </div>
        <Button onclick={() => ui.openModal(VerifyModal, { mode: "reverify", userId: other.userId })}>Revérifier</Button>
      </div>
    {:else if blocked && other}
      <div class="block" role="note">
        <Ban size={20} />
        <div class="btxt"><span>Tu ne peux pas envoyer de messages à un utilisateur bloqué.</span></div>
        <Button variant="secondary" onclick={() => core.backend.unblockUser({ userId: other.userId })}>Débloquer</Button>
      </div>
    {:else if liveDm?.isRequest}
      <div class="block" role="note">
        <div class="btxt">
          <strong>{name} veut te parler.</strong>
          <span>Cette personne n'est pas dans tes amis. Elle ne saura pas que tu as lu son message avant que tu acceptes.</span>
        </div>
        <Button variant="secondary" onclick={() => core.backend.declineMessageRequest({ dmId: liveDm.id })}>Ignorer</Button>
        <Button onclick={() => core.backend.acceptMessageRequest({ dmId: liveDm.id })}>Accepter</Button>
      </div>
    {:else if excluded}
      <TimeoutNotice until={excluded} />
    {:else if !canSend}
      <NoWriteNotice />
    {:else}
      {#key channelId}
        <Composer {placeholder} {slowmode} ephemeralSeconds={ephemeral} oncooldown={(s) => (cooldown = s)} />
      {/key}
    {/if}

    {#if dragging}
      <div class="drop" aria-hidden="true">
        <div class="dcard">
          <span class="dicon"><Upload size={40} /></span>
          <h2>Importer dans {liveDm?.kind === "dm" ? "@" + name : thread ? name : "#" + name}</h2>
          <p>Tu peux ajouter des commentaires avant d'envoyer.</p>
        </div>
      </div>
    {/if}
  </section>
  {/if}

  {#if rightPanel === "search"}
    <SearchPanel {server} dm={liveDm} />
  {:else if rightPanel === "thread" && nav.openThread && !topic}
    {#key nav.openThread}
      <ThreadPanel threadId={nav.openThread} {server} />
    {/key}
  {:else if rightPanel === "profile" && other}
    <div class="side"><DmProfilePanel user={other} /></div>
  {:else if rightPanel === "group" && liveDm}
    <div class="side"><GroupMembers dm={liveDm} /></div>
  {:else if rightPanel === "members" && server}
    <div class="side"><MemberList {server} memberIds={thread ? thread.memberIds : undefined} /></div>
  {/if}
</div>

<style>
  .notice.bot {
    border-color: var(--line-input);
    color: var(--text-muted);
  }
  .content {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .chat {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .tslot {
    position: relative;
    height: 0;
  }
  .notice {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px 16px 0;
    padding: 8px 12px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-normal);
    border: 1px solid;
  }
  .notice :global(svg) {
    flex: none;
  }
  .notice strong {
    font-weight: 600;
  }
  .warn {
    border-color: rgba(240, 178, 50, 0.4);
    background: rgba(240, 178, 50, 0.08);
  }
  .warn :global(svg) {
    color: var(--warning);
  }
  .rec {
    border-color: rgba(242, 63, 67, 0.4);
    background: rgba(242, 63, 67, 0.08);
  }
  .rec :global(svg) {
    color: var(--danger);
  }
  .block {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0 8px 8px;
    min-height: 58px;
    padding: 10px 16px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-input);
    color: var(--interactive-normal);
  }
  .block.danger {
    border-color: var(--danger);
    background: rgba(242, 63, 67, 0.08);
  }
  .block.danger > :global(svg) {
    color: var(--danger);
  }
  .btxt {
    flex: 1;
    display: flex;
    flex-direction: column;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .btxt strong {
    color: var(--text-strong);
    font-weight: 600;
  }
  :global([data-mobile]) .notice {
    margin: 8px 12px 0;
  }
  :global([data-mobile]) .block {
    flex-wrap: wrap;
    margin: 0 16px max(10px, var(--safe-b));
    border-radius: 20px;
    background: var(--m-composer);
  }
  :global([data-mobile]) .btxt {
    flex-basis: calc(100% - 40px);
  }
  :global([data-mobile]) .block > :global(.btn) {
    flex: 1;
    height: 44px;
  }
  .side {
    flex: none;
    display: flex;
    min-height: 0;
  }
  .drop {
    position: absolute;
    inset: 0;
    z-index: 20;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg-overlay);
    animation: fade var(--t-fast) var(--ease);
  }
  .dcard {
    width: 320px;
    padding: 24px;
    border-radius: var(--r-12);
    background: var(--accent);
    color: var(--white);
    text-align: center;
    box-shadow: var(--shadow-high);
    outline: 2px dashed rgba(255, 255, 255, 0.5);
    outline-offset: -10px;
  }
  .dicon {
    display: inline-flex;
    margin-bottom: 8px;
  }
  .dcard h2 {
    font-size: var(--fs-20);
    font-weight: 600;
    margin-bottom: 4px;
  }
  .dcard p {
    font-size: var(--fs-14);
    opacity: 0.9;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @media (max-width: 1100px) {
    .side {
      display: none;
    }
  }
</style>
