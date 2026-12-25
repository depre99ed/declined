<!-- Résultats d'une recherche de messages, par conversation ; on touche une carte pour y aller. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import type { MessageSearch } from "../chat/search.svelte";
  import { CircleAlert, Hash, Search } from "../../icons";
  import MiniMessage from "../chat/MiniMessage.svelte";
  import Button from "../ui/Button.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Spinner from "../ui/Spinner.svelte";
  let { find, serverId = null, titles = true, hint, onleave }: { find: MessageSearch; serverId?: string | null; titles?: boolean; hint?: string; onleave: () => void } = $props();
  const where = (id: string) => core.channel(id)?.name ?? (core.dm(id) ? core.dmTitle(core.dm(id)!) : (core.threads[id]?.name ?? ""));
</script>

{#if find.loading}
  <div class="mid"><Spinner size={32} label="Recherche" /></div>
{:else if find.error}
  <EmptyState icon={CircleAlert} tone="error" text={find.error} />
{:else if find.empty || !find.results.length}
  <div class="mid"><p>{find.empty ? (hint ?? "Tape un mot, ou choisis un filtre.") : "Aucun résultat. La recherche se fait uniquement sur cet appareil."}</p></div>
{:else}
  {#each find.grouped as [cid, msgs] (cid)}
    {#if titles}<h3 class="m-title"><Hash size={16} />{where(cid)}</h3>{/if}
    <div class="col">
      {#each msgs as m (m.id)}
        <div
          class="card"
          role="button"
          tabindex="0"
          onclick={(e) => {
            if ((e.target as Element).closest("a, button, video, audio, input")) return;
            onleave();
            nav.jumpTo(m.channelId, m.id);
          }}
          onkeydown={(e) => e.key === "Enter" && e.target === e.currentTarget && (onleave(), nav.jumpTo(m.channelId, m.id))}
        >
          <MiniMessage message={m} {serverId} />
        </div>
      {/each}
    </div>
  {/each}
  {#if find.more}<div class="more"><Button variant="secondary" loading={find.loadingMore} onclick={() => find.loadMore()}>Afficher la suite</Button></div>{/if}
{/if}

<style>
  .m-title {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-14);
    font-weight: 600;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .card {
    padding: 12px;
    border-radius: var(--m-r);
    background: var(--m-card);
    text-align: left;
    overflow: hidden;
  }
  .card:active {
    background: var(--m-press);
  }
  .mid {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 240px;
    padding: 0 32px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    text-align: center;
    color: var(--text-muted);
  }
  .more {
    display: flex;
    justify-content: center;
    padding: 16px;
  }
</style>
