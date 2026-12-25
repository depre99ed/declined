<!-- Résultats de recherche (recherche locale uniquement) dans le panneau de droite. -->
<script lang="ts">
  import type { DmChannel, Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { pushLayer } from "../../state/layers";
  import { X, Search, Paperclip, Pin, Hash, CircleAlert, UserRound } from "../../icons";
  import { MessageSearch } from "./search.svelte";
  import MiniMessage from "./MiniMessage.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Button from "../ui/Button.svelte";

  let { server, dm }: { server?: Server; dm?: DmChannel } = $props();
  const find = new MessageSearch(
    () => nav.searchText,
    () => (server ? { serverId: server.id } : dm ? { dmId: dm.id } : {}),
  );

  $effect(() => pushLayer(() => (nav.searchOpen = false)));
  const people = $derived((server ? server.members.map((m) => m.userId) : [core.me!.userId, ...(dm?.memberIds ?? []).filter((id) => !core.isMe(id))]).map((id) => ({ id, name: core.displayName(id, server?.id) })).sort((a, b) => a.name.localeCompare(b.name, "fr")));
  function pickFrom(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ui.openMenuAt(r, [{ label: "Tout le monde", radio: true, checked: !find.from, onclick: () => (find.from = null) }, ...people.map((p) => ({ label: p.name, radio: true, checked: find.from === p.id, onclick: () => void (find.from = p.id) }))], "Messages de");
  }
</script>

<aside class="panel" aria-label="Résultats de recherche">
  <header>
    <Search size={18} />
    <h2>{find.loading ? "Recherche…" : find.empty ? "Recherche" : find.more ? `${find.results.length} premiers résultats` : `${find.results.length} résultat${find.results.length > 1 ? "s" : ""}`}</h2>
    <span class="grow"></span>
    <button type="button" class="x" aria-label="Fermer la recherche" onclick={() => (nav.searchOpen = false)}><X size={20} /></button>
  </header>
  <div class="filters">
    <button type="button" class="chip" class:on={find.from} aria-haspopup="menu" data-menu-trigger onclick={pickFrom}><UserRound size={14} /> <span class="ellipsis">{find.from ? `De ${core.displayName(find.from, server?.id)}` : "De…"}</span></button>
    <button type="button" class="chip" class:on={find.hasAttachment} aria-pressed={find.hasAttachment} onclick={() => (find.hasAttachment = !find.hasAttachment)}><Paperclip size={14} /> Contient un fichier</button>
    <button type="button" class="chip" class:on={find.pinnedOnly} aria-pressed={find.pinnedOnly} onclick={() => (find.pinnedOnly = !find.pinnedOnly)}><Pin size={14} /> Épinglés</button>
  </div>
  <div class="list scroll">
    {#if find.loading}
      <div class="center"><Spinner /></div>
    {:else if find.error}
      <EmptyState icon={CircleAlert} tone="error" text={find.error} />
    {:else if find.empty}
      <EmptyState icon={Search} text="Tape un mot dans la barre de recherche, ou choisis un filtre." />
    {:else if !find.results.length}
      <EmptyState icon={Search} title="Aucun résultat" text="Essaie d'autres mots. La recherche se fait uniquement sur cet appareil." />
    {:else}
      {#each find.grouped as [cid, msgs] (cid)}
        {@const c = core.channel(cid)}
        <h3><Hash size={14} /> {c?.name ?? (core.dm(cid) ? core.dmTitle(core.dm(cid)!) : core.threads[cid]?.name ?? "")}</h3>
        {#each msgs as m (m.id)}
          <button type="button" class="card" onclick={() => nav.jumpTo(m.channelId, m.id)}>
            <MiniMessage message={m} serverId={server?.id ?? null} />
          </button>
        {/each}
      {/each}
      {#if find.more}<div class="center"><Button variant="secondary" loading={find.loadingMore} onclick={() => find.loadMore()}>Afficher la suite</Button></div>{/if}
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
