<!--
  Salon forum : les sujets (un fil chacun), en liste ou en galerie. Recherche dans les titres, tri,
  filtre par étiquette, sujets épinglés en haut et archivés à part.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import type { Channel, ForumPost } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { fold } from "../../util/composeText";
  import { messageTimestamp } from "../../util/format";
  import { LayoutGrid, LayoutList, MessagesSquare, Pin, Search, X } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import Select from "../ui/Select.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import { excerpt, openThread } from "../chat/messageActions";
  import NewPost from "./NewPost.svelte";

  let { channel, serverId, hidden = false }: { channel: Channel; serverId: string; hidden?: boolean } = $props();

  const LAYOUT = "declined.forumLayout";
  let posts = $state.raw<ForumPost[] | null>(null);
  let error = $state("");
  let query = $state("");
  let sort = $state<"activity" | "created">("activity");
  let gallery = $state(localStorage.getItem(LAYOUT) === "gallery");
  let tag = $state<number | null>(null);
  let writing = $state(false);
  let archivedOpen = $state(false);
  /** Vus comme non lus pendant cette visite : le repère reste jusqu'à l'ouverture du sujet. */
  let fresh = $state<Record<string, boolean>>({});

  const excluded = $derived(core.me ? core.timeoutUntil(serverId, core.me.userId) : null);
  const canPost = $derived(!excluded && core.canIn(channel.id, "SEND_MESSAGES") && core.canIn(channel.id, "CREATE_THREADS"));

  async function load() {
    try {
      const list = await core.backend.listForumPosts({ channelId: channel.id });
      for (const p of list) if (p.unread) fresh[p.threadId] = true;
      posts = list;
      error = "";
      if (!hidden && document.hasFocus() && core.channel(channel.id)?.unread) core.markRead(channel.id);
    } catch (e) {
      error = errorText(e);
    }
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  const reload = () => {
    clearTimeout(timer);
    timer = setTimeout(load, 200);
  };
  onMount(() => {
    void core.loadThreads(channel.id);
    void load();
    const here = (id: string) => id === channel.id || core.threads[id]?.parentChannelId === channel.id;
    const stop = core.backend.subscribe((e) => {
      if (e.type === "message.created" || e.type === "message.updated") {
        if (here(e.message.channelId)) reload();
      } else if (e.type === "message.deleted") {
        if (here(e.channelId)) reload();
      } else if (e.type === "thread.updated") {
        if (e.thread.parentChannelId === channel.id) reload();
      } else if (e.type === "server.updated" && e.server.id === serverId) reload();
    });
    return () => {
      clearTimeout(timer);
      stop();
    };
  });

  // « Aller au message » vers un premier message : ouvrir son sujet.
  $effect(() => {
    const h = nav.highlight;
    if (h?.channelId !== channel.id) return;
    const p = posts?.find((x) => x.rootMessageId === h.messageId);
    if (p) void open(p.threadId);
  });

  async function open(threadId: string) {
    delete fresh[threadId];
    await core.loadThreads(channel.id);
    openThread(threadId);
  }

  const q = $derived(fold(query.trim()));
  const shown = $derived(
    (posts ?? [])
      .filter((p) => (!q || fold(p.title).includes(q)) && (tag === null || p.tags.includes(tag)))
      .sort((a, b) => Number(b.pinned) - Number(a.pinned) || (sort === "created" ? b.createdAt - a.createdAt : b.lastActivityAt - a.lastActivityAt)),
  );
  const current = $derived(shown.filter((p) => !p.archived));
  const archived = $derived(shown.filter((p) => p.archived));
  const tagName = (id: number) => channel.forumTags.find((t) => t.id === id)?.name;

  function layout(g: boolean) {
    gallery = g;
    localStorage.setItem(LAYOUT, g ? "gallery" : "list");
  }
</script>

{#snippet list(items: ForumPost[])}
  <ul class={gallery ? "gallery" : "list"}>
    {#each items as p (p.threadId)}
      <li>
        <button type="button" class="post" class:unread={fresh[p.threadId]} onclick={() => open(p.threadId)} aria-label="{p.title}{fresh[p.threadId] ? ', non lu' : ''}, {p.replies} réponses">
          {#if p.thumbnail?.preview}
            <span class="thumb">
              {#if p.thumbnail.preview.mime.startsWith("video/")}<MessagesSquare size={24} />{:else}<img src={p.thumbnail.preview.url} alt="" loading="lazy" draggable="false" />{/if}
            </span>
          {/if}
          <span class="body">
            <span class="title">
              {#if p.pinned}<span class="pin" role="img" aria-label="Épinglé"><Pin size={14} /></span>{/if}
              <span class="name">{p.title}</span>
            </span>
            {#if p.tags.some(tagName)}
              <span class="tags">{#each p.tags as t (t)}{#if tagName(t)}<span class="tag">{tagName(t)}</span>{/if}{/each}</span>
            {/if}
            <span class="text">
              <strong>{core.displayName(p.authorId, serverId)}</strong>{p.rootMessageId ? "" : " · premier message supprimé"}{p.excerpt ? " : " + excerpt(p.excerpt, serverId) : ""}
            </span>
            <span class="meta">
              <Avatar src={core.avatarUrl(p.authorId, serverId)} size={16} alt="" />
              <span class="count"><MessagesSquare size={14} />{p.replies}</span>
              <span>{messageTimestamp(p.lastActivityAt, core.now)}</span>
            </span>
          </span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

<div class="forum scroll" class:hidden>
  <div class="bar">
    <div class="search">
      <Search size={16} />
      <input bind:value={query} placeholder="Rechercher dans les titres" aria-label="Rechercher un sujet" />
      {#if query}<button type="button" aria-label="Effacer la recherche" onclick={() => (query = "")}><X size={16} /></button>{/if}
    </div>
    <Button onclick={() => (writing = true)} disabled={!canPost || writing}>Nouveau sujet</Button>
  </div>
  {#if !canPost}<p class="why">{excluded ? "Tu ne peux pas publier pendant ton exclusion." : "Tu n'as pas la permission de publier un sujet ici."}</p>{/if}

  {#if writing && canPost}
    <NewPost {channel} onclose={() => (writing = false)} onposted={(id) => ((writing = false), void open(id))} />
  {/if}

  <div class="filters">
    <div class="sort"><Select label="Trier les sujets" bind:value={sort} options={[{ value: "activity", label: "Activité récente" }, { value: "created", label: "Date de création" }]} /></div>
    <div class="chips" role="group" aria-label="Filtrer par étiquette">
      {#each channel.forumTags as t (t.id)}
        <button type="button" class="chip" class:on={tag === t.id} aria-pressed={tag === t.id} onclick={() => (tag = tag === t.id ? null : t.id)}>{t.name}</button>
      {/each}
    </div>
    <div class="layout" role="group" aria-label="Affichage">
      <button type="button" class:on={!gallery} aria-pressed={!gallery} aria-label="Liste" use:tooltip={"Liste"} onclick={() => layout(false)}><LayoutList size={18} /></button>
      <button type="button" class:on={gallery} aria-pressed={gallery} aria-label="Galerie" use:tooltip={"Galerie"} onclick={() => layout(true)}><LayoutGrid size={18} /></button>
    </div>
  </div>

  {#if error}
    <div class="none" role="alert">
      <p>{error}</p>
      <Button variant="secondary" size="sm" onclick={load}>Réessayer</Button>
    </div>
  {:else if !posts}
    <div class="none"><Spinner /></div>
  {:else if !posts.length}
    <div class="none">
      <h2>Aucun sujet pour l'instant</h2>
      <p>{canPost ? "Publie le premier : un titre et un message." : "Les sujets publiés apparaîtront ici."}</p>
    </div>
  {:else if !shown.length}
    <div class="none"><p>Aucun sujet ne correspond.</p></div>
  {:else}
    {@render list(current)}
    {#if archived.length}
      <button type="button" class="arch" aria-expanded={archivedOpen} onclick={() => (archivedOpen = !archivedOpen)}>{archivedOpen ? "Masquer" : "Afficher"} les sujets archivés ({archived.length})</button>
      {#if archivedOpen}{@render list(archived)}{/if}
    {/if}
  {/if}
</div>

<style>
  :global([data-mobile]) .forum {
    padding: 12px 12px calc(24px + var(--safe-b));
  }
  :global([data-mobile]) .search {
    height: 40px;
  }
  :global([data-mobile]) .bar > :global(.btn) {
    height: 40px;
  }
  :global([data-mobile]) .layout button {
    width: 40px;
    height: 40px;
  }
  :global([data-mobile]) .chip {
    height: 32px;
  }
  .forum {
    flex: 1;
    min-height: 0;
    padding: 16px;
  }
  .forum.hidden {
    display: none;
  }
  .bar {
    display: flex;
    gap: 8px;
  }
  .search {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-input);
    color: var(--interactive-normal);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: none;
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .search input::placeholder {
    color: var(--text-placeholder);
  }
  .search button {
    display: flex;
    color: var(--interactive-normal);
  }
  .why {
    margin-top: 8px;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .filters {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 16px 0 12px;
  }
  .sort {
    width: 200px;
    flex: none;
  }
  .chips {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    min-width: 0;
  }
  .chip {
    height: 28px;
    padding: 0 12px;
    border-radius: 14px;
    border: 1px solid var(--line-input);
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .chip:hover {
    color: var(--interactive-hover);
    background: var(--bg-hover);
  }
  .chip.on {
    border-color: var(--accent);
    color: var(--text-strong);
  }
  .layout {
    flex: none;
    display: flex;
    gap: 4px;
  }
  .layout button {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .layout button:hover {
    color: var(--interactive-hover);
  }
  .layout button.on {
    background: var(--bg-tab-selected);
    color: var(--interactive-active);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 8px;
  }
  .post {
    display: flex;
    flex-direction: row-reverse;
    gap: 16px;
    width: 100%;
    height: 100%;
    padding: 12px 16px;
    border-radius: var(--r-8);
    background: var(--bg-card);
    text-align: left;
    transition: background-color var(--t-fast) var(--ease);
  }
  .post:hover {
    background: var(--bg-hover);
  }
  .gallery .post {
    flex-direction: column;
    gap: 8px;
  }
  .thumb {
    flex: none;
    width: 80px;
    height: 80px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: var(--r-8);
    background: var(--bg-hover);
    color: var(--text-muted);
  }
  .gallery .thumb {
    width: 100%;
    height: 140px;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .unread .title {
    font-weight: 600;
    color: var(--text-strong);
  }
  .unread .name::after {
    content: "";
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-left: 8px;
    border-radius: 50%;
    background: var(--text-strong);
  }
  .name {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .pin {
    display: flex;
    color: var(--text-muted);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .tag {
    padding: 0 8px;
    border-radius: 10px;
    background: var(--bg-tab-selected);
    font-size: var(--fs-12);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .text {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .text strong {
    font-weight: 500;
    color: var(--text-normal);
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: auto;
    font-size: var(--fs-12);
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .count {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .arch {
    margin: 16px 0 8px;
    font-size: var(--fs-14);
    color: var(--link);
  }
  .arch:hover {
    text-decoration: underline;
  }
  .none {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 48px 16px;
    text-align: center;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .none h2 {
    font-size: var(--fs-20);
    font-weight: 600;
    color: var(--text-strong);
  }
</style>
