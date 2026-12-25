<!-- Recherche dans un serveur ou une conversation : messages, membres, salons, multimédia, épinglés. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { ArrowLeft, AtSign, Hash, Lock, MessagesSquare, Paperclip, Pin, SlidersHorizontal, Volume2, X } from "../../icons";
  import { MessageSearch } from "../chat/search.svelte";
  import Page from "./Page.svelte";
  import SearchField from "./SearchField.svelte";
  import TabStrip from "./TabStrip.svelte";
  import MemberCards from "./MemberCards.svelte";
  import MessageCards from "./MessageCards.svelte";

  let { serverId, dmId, onclose }: { serverId?: string; dmId?: string; onclose: () => void } = $props();
  type Tab = "messages" | "members" | "channels" | "files" | "pins";
  let tab = $state<Tab>("messages");
  let q = $state("");
  /** Le texte cherché suit la frappe avec un temps de retard. */
  let text = $state("");
  $effect(() => {
    const v = q.trim();
    const t = setTimeout(() => (text = v), v ? 220 : 0);
    return () => clearTimeout(t);
  });
  const server = $derived(core.server(serverId));
  const dm = $derived(core.dm(dmId));
  const place = $derived(server?.name ?? (dm ? core.dmTitle(dm) : ""));
  const find = new MessageSearch(
    () => text,
    () => (serverId ? { serverId } : { dmId }),
  );
  $effect(() => {
    find.hasAttachment = tab === "files" || withFile;
    find.pinnedOnly = tab === "pins";
  });
  let withFile = $state(false);
  const filtered = $derived(!!find.from || withFile);
  const tabs = $derived([
    { value: "messages" as const, label: q.trim() || filtered ? "Messages" : "Récent" },
    { value: "members" as const, label: "Membres" },
    ...(server ? [{ value: "channels" as const, label: "Salons" }] : []),
    { value: "files" as const, label: "Fichiers" },
    { value: "pins" as const, label: "Messages épinglés" },
  ]);
  const channels = $derived((server?.channels ?? []).filter((c) => !text || c.name.toLowerCase().includes(text.toLowerCase())).sort((a, b) => nav.channelOrder(server!, a) - nav.channelOrder(server!, b)));
  const recent = $derived.by(() => {
    const here = nav.route.view === "server" ? nav.route.channelId : null;
    return channels.filter((c) => c.kind === "text" && (c.id === here || c.unread || c.mentionCount)).sort((a, b) => Number(b.id === here) - Number(a.id === here)).slice(0, 8);
  });
  const people = $derived((server ? server.members.map((m) => m.userId) : [core.me!.userId, ...(dm?.memberIds ?? []).filter((id) => !core.isMe(id))]).map((id) => ({ id, name: core.displayName(id, serverId) })).sort((a, b) => a.name.localeCompare(b.name, "fr")));
  const leave = () => ui.reset();
  function filters() {
    ui.contextMenu = {
      x: 0,
      y: 0,
      label: "Filtres",
      items: [
        {
          label: find.from ? `De ${core.displayName(find.from, serverId)}` : "Messages de…",
          icon: AtSign,
          submenu: [{ label: "Tout le monde", radio: true, checked: !find.from, onclick: () => (find.from = null) }, ...people.map((p) => ({ label: p.name, radio: true, checked: find.from === p.id, onclick: () => ((find.from = p.id), (tab = "messages")) }))],
        },
        { label: "Contient un fichier", icon: Paperclip, checked: withFile, onclick: () => ((withFile = !withFile), (tab = "messages")) },
        { label: "Messages épinglés", icon: Pin, onclick: () => (tab = "pins") },
      ],
    };
  }
</script>

<Page title="Rechercher" bar={false} {onclose}>
  <header>
    <button type="button" class="ic" aria-label="Retour" onclick={onclose}><ArrowLeft size={26} /></button>
    <SearchField bind:value={q} placeholder="Rechercher dans {place}" autofocus />
    <button type="button" class={["ic", { on: filtered }]} aria-label="Filtres" onclick={filters}><SlidersHorizontal size={22} /></button>
  </header>
  <TabStrip label="Rechercher" bind:value={tab} {tabs} />
  <div class="body scroll">
    {#if filtered && tab === "messages"}
      <div class="chips">
        {#if find.from}<button type="button" onclick={() => (find.from = null)}>De {core.displayName(find.from, serverId)}<X size={14} /></button>{/if}
        {#if withFile}<button type="button" onclick={() => (withFile = false)}>Contient un fichier<X size={14} /></button>{/if}
      </div>
    {/if}
    {#if tab === "messages" && !text && !filtered}
      {#if recent.length}
        <h3>Suggestions</h3>
        {#each recent as c (c.id)}{@render row(c)}{/each}
      {:else}
        <MessageCards {find} {serverId} hint="Tape un mot : la recherche se fait uniquement sur cet appareil." onleave={leave} />
      {/if}
    {:else if tab === "members"}
      <MemberCards {server} {dm} query={text} />
    {:else if tab === "channels"}
      {#each channels as c (c.id)}{@render row(c)}{:else}<p class="none">Aucun salon ne correspond à « {text} ».</p>{/each}
    {:else}
      <MessageCards {find} {serverId} titles={!!server} onleave={leave} />
    {/if}
  </div>
</Page>

{#snippet row(c: import("../../api/types").Channel)}
  <button type="button" class="chan" onclick={() => (leave(), nav.openChannel(serverId!, c.id))}>
    {#if c.kind === "voice"}<Volume2 size={20} />{:else if c.private}<Lock size={20} />{:else if c.forum}<MessagesSquare size={20} />{:else}<Hash size={20} />{/if}
    <span class="ellipsis">{c.name}</span>
  </button>
{/snippet}

<style>
  header {
    flex: none;
    display: flex;
    align-items: center;
    height: calc(var(--safe-t) + 53px);
    padding-top: calc(var(--safe-t) + 4px);
  }
  .ic {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 52px;
    height: 48px;
    color: var(--interactive-normal);
  }
  .ic:last-child {
    width: 68px;
    color: var(--text-normal);
  }
  .ic.on {
    color: var(--accent-text);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 0 16px calc(24px + var(--safe-b));
    --m-card: var(--m-page-card);
  }
  .body > :global(*) {
    flex-shrink: 0;
  }
  h3 {
    padding: 16px 0 6px;
    font-size: var(--fs-14);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .chan {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-muted);
    text-align: left;
  }
  .chan > :global(svg) {
    flex: none;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding-top: 12px;
  }
  .chips button {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px 0 12px;
    border-radius: 16px;
    background: var(--accent-soft);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--accent-text);
  }
  .none {
    padding: 48px 16px;
    font-size: var(--fs-14);
    text-align: center;
    color: var(--text-muted);
  }
</style>
