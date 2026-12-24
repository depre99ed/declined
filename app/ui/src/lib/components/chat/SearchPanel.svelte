<!-- Résultats de recherche (recherche locale uniquement) dans le panneau de droite. -->
<script lang="ts">
  import { untrack } from "svelte";
  import type { DmChannel, Message, SearchQuery, Server } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { pushLayer } from "../../state/layers";
  import { X, Search, Paperclip, Pin, Hash, CircleAlert, UserRound } from "../../icons";
  import MiniMessage from "./MiniMessage.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Button from "../ui/Button.svelte";

  let { server, dm }: { server?: Server; dm?: DmChannel } = $props();
  let results = $state<Message[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let hasAttachment = $state(false);
  let pinnedOnly = $state(false);
  let from = $state<string | null>(null);
  /** Le cœur rend cent messages à la fois : il en reste peut-être. */
  const PAGE = 100;
  let more = $state(false);
  let loadingMore = $state(false);
  let turn = 0;

  const query = $derived<SearchQuery>({
    text: nav.searchText,
    scope: server ? { serverId: server.id } : dm ? { dmId: dm.id } : {},
    fromUserId: from ?? undefined,
    hasAttachment: hasAttachment || undefined,
    pinnedOnly: pinnedOnly || undefined,
  });
  const empty = $derived(!query.text && !from && !hasAttachment && !pinnedOnly);

  $effect(() => pushLayer(() => (nav.searchOpen = false)));
  // Une chaîne : le serveur ou la conversation se met à jour sans arrêt, la recherche non.
  const asked = $derived(JSON.stringify(query));
  $effect(() => {
    const q = JSON.parse(asked) as SearchQuery;
    untrack(() => void run(q));
  });

  async function run(q: SearchQuery) {
    const mine = ++turn;
    results = [];
    more = false;
    error = null;
    loadingMore = false;
    loading = !empty;
    if (!loading) return;
    try {
      const found = await core.backend.searchMessages(q);
      if (mine !== turn) return; // une recherche plus récente est partie
      results = found;
      more = found.length >= PAGE;
    } catch (e) {
      if (mine === turn) error = errorText(e);
    } finally {
      if (mine === turn) loading = false;
    }
  }

  async function loadMore() {
    const mine = turn;
    loadingMore = true;
    try {
      const next = await core.backend.searchMessages({ ...query, before: results[results.length - 1].createdAt });
      if (mine !== turn) return;
      const fresh = next.filter((m) => !results.some((r) => r.id === m.id));
      results = [...results, ...fresh];
      more = next.length >= PAGE && fresh.length > 0;
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      if (mine === turn) loadingMore = false;
    }
  }

  const people = $derived((server ? server.members.map((m) => m.userId) : [core.me!.userId, ...(dm?.memberIds ?? []).filter((id) => !core.isMe(id))]).map((id) => ({ id, name: core.displayName(id, server?.id) })).sort((a, b) => a.name.localeCompare(b.name, "fr")));
  function pickFrom(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ui.openMenuAt(r, [{ label: "Tout le monde", radio: true, checked: !from, onclick: () => (from = null) }, ...people.map((p) => ({ label: p.name, radio: true, checked: from === p.id, onclick: () => void (from = p.id) }))], "Messages de");
  }

  const grouped = $derived.by(() => {
    const map = new Map<string, Message[]>();
    for (const m of results) (map.get(m.channelId) ?? map.set(m.channelId, []).get(m.channelId)!).push(m);
    return [...map.entries()];
  });
</script>

<aside class="panel" aria-label="Résultats de recherche">
  <header>
    <Search size={18} />
    <h2>{loading ? "Recherche…" : empty ? "Recherche" : more ? `${results.length} premiers résultats` : `${results.length} résultat${results.length > 1 ? "s" : ""}`}</h2>
    <span class="grow"></span>
    <button type="button" class="x" aria-label="Fermer la recherche" onclick={() => (nav.searchOpen = false)}><X size={20} /></button>
  </header>
  <div class="filters">
    <button type="button" class="chip" class:on={from} aria-haspopup="menu" data-menu-trigger onclick={pickFrom}><UserRound size={14} /> <span class="ellipsis">{from ? `De ${core.displayName(from, server?.id)}` : "De…"}</span></button>
    <button type="button" class="chip" class:on={hasAttachment} aria-pressed={hasAttachment} onclick={() => (hasAttachment = !hasAttachment)}><Paperclip size={14} /> Contient un fichier</button>
    <button type="button" class="chip" class:on={pinnedOnly} aria-pressed={pinnedOnly} onclick={() => (pinnedOnly = !pinnedOnly)}><Pin size={14} /> Épinglés</button>
  </div>
  <div class="list scroll">
    {#if loading}
      <div class="center"><Spinner /></div>
    {:else if error}
      <EmptyState icon={CircleAlert} tone="error" text={error} />
    {:else if empty}
      <EmptyState icon={Search} text="Tape un mot dans la barre de recherche, ou choisis un filtre." />
    {:else if !results.length}
      <EmptyState icon={Search} title="Aucun résultat" text="Essaie d'autres mots. La recherche se fait uniquement sur cet appareil." />
    {:else}
      {#each grouped as [cid, msgs] (cid)}
        {@const c = core.channel(cid)}
        <h3><Hash size={14} /> {c?.name ?? (core.dm(cid) ? core.dmTitle(core.dm(cid)!) : core.threads[cid]?.name ?? "")}</h3>
        {#each msgs as m (m.id)}
          <button type="button" class="card" onclick={() => nav.jumpTo(m.channelId, m.id)}>
            <MiniMessage message={m} serverId={server?.id ?? null} />
          </button>
        {/each}
      {/each}
      {#if more}<div class="center"><Button variant="secondary" loading={loadingMore} onclick={loadMore}>Afficher la suite</Button></div>{/if}
    {/if}
  </div>
</aside>

<style>
  .panel {
    flex: none;
    width: 420px;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--line);
    background: var(--wash, none) var(--bg-sidebar);
    min-height: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 48px;
    padding: 0 12px 0 16px;
    color: var(--interactive-normal);
    border-bottom: 1px solid var(--line);
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .grow {
    flex: 1;
  }
  .x {
    display: flex;
    color: var(--interactive-normal);
  }
  .x:hover {
    color: var(--interactive-hover);
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 12px 16px 4px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    border-radius: 14px;
    border: 1px solid var(--line-input);
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--text-normal);
  }
  .chip .ellipsis {
    max-width: 160px;
  }
  .chip.on {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .list {
    flex: 1;
    padding: 8px 16px 16px;
  }
  .center {
    display: flex;
    justify-content: center;
    padding: 32px;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 12px 0 8px;
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
  }
  .card {
    display: block;
    width: 100%;
    margin-bottom: 8px;
    padding: 12px;
    border-radius: var(--r-8);
    background: var(--bg-card);
    border: 1px solid var(--line-menu);
    text-align: left;
  }
  .card:hover {
    border-color: var(--interactive-muted);
  }
</style>
