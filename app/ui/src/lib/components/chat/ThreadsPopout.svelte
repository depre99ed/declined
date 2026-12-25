<!-- Fils d'un salon (actifs / archivés), ouverture dans le panneau latéral. -->
<script lang="ts">
  import type { Channel } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { messageTimestamp } from "../../util/format";
  import { MessagesSquare } from "../../icons";
  import Button from "../ui/Button.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import CreateThreadModal from "./CreateThreadModal.svelte";
  import { openThread } from "./messageActions";

  let { channel, onjump, bare = false }: { channel: Channel; /** Téléphone : onglet d'une page, à refermer avant d'ouvrir le fil. */ onjump?: () => void; bare?: boolean } = $props();
  $effect(() => {
    core.loadThreads(channel.id);
  });
  const all = $derived(core.threadsOf(channel.id));
  const active = $derived(all.filter((t) => !t.archived));
  const archived = $derived(all.filter((t) => t.archived));
  const canCreate = $derived(core.canIn(channel.id, "CREATE_THREADS"));
</script>

<div class={["threads", { bare }]}>
  <header>
    <MessagesSquare size={20} />
    <h2>Fils</h2>
    <span class="grow"></span>
    {#if canCreate}
      <Button
        size="sm"
        onclick={() => {
          ui.popout = null;
          ui.openModal(CreateThreadModal, { message: null, channelId: channel.id });
        }}>Créer</Button
      >
    {/if}
  </header>
  <div class="list scroll">
    {#if !all.length}
      <EmptyState icon={MessagesSquare} title="Il n'y a aucun fil." text="Reste dans le sujet ! Crée un fil pour organiser une discussion." />
    {/if}
    {#each [{ title: `${active.length} fil${active.length > 1 ? "s" : ""} actif${active.length > 1 ? "s" : ""}`, list: active }, { title: "Fils archivés", list: archived }] as g (g.title)}
      {#if g.list.length}
        <h3>{g.title}</h3>
        {#each g.list as t (t.id)}
          <button
            class="row"
            type="button"
            onclick={() => {
              ui.popout = null;
              onjump?.();
              openThread(t.id);
            }}
          >
            <span class="name">{t.name}</span>
            <span class="meta">{t.messageCount} message{t.messageCount > 1 ? "s" : ""} · par {core.displayName(t.ownerId, channel.serverId)} · {messageTimestamp(t.lastMessageAt ?? t.createdAt, core.now)}</span>
          </button>
        {/each}
      {/if}
    {/each}
  </div>
</div>

<style>
  .threads.bare {
    flex: 1 0 auto;
    width: 100%;
    max-height: none;
    border: 0;
    border-radius: 0;
    box-shadow: none;
    background: none;
  }
  .threads.bare header > :global(:not(.btn)) {
    display: none;
  }
  .threads.bare .list {
    flex: 1;
    display: flex;
    flex-direction: column;
    padding: 0;
    overflow: visible;
  }
  .threads.bare header {
    padding: 0 0 12px;
    border: 0;
  }
  .threads.bare header > :global(.btn) {
    flex: 1;
    height: 44px;
  }
  .threads.bare .row {
    min-height: 60px;
    border: 0;
    border-radius: var(--m-r);
    background: var(--m-card);
  }
  .threads {
    width: 480px;
    max-height: 70vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    box-shadow: var(--shadow-high);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line-menu);
    color: var(--interactive-normal);
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .grow {
    flex: 1;
  }
  .list {
    padding: 8px;
    min-height: 120px;
  }
  h3 {
    padding: 8px 8px 4px;
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
  }
  .row {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    padding: 10px 12px;
    margin-bottom: 4px;
    border-radius: var(--r-8);
    background: var(--bg-card);
    border: 1px solid var(--line-menu);
    text-align: left;
  }
  .row:hover {
    border-color: var(--interactive-muted);
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .meta {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
