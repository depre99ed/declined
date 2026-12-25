<!-- Messages épinglés (capture 19). -->
<script lang="ts">
  import type { Message } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Pin, X, CircleAlert } from "../../icons";
  import MiniMessage from "./MiniMessage.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import Button from "../ui/Button.svelte";

  let { channelId, serverId, onjump, bare = false }: { channelId: string; serverId: string | null; /** Téléphone : onglet d'une page, à refermer avant d'aller au message. */ onjump?: () => void; bare?: boolean } = $props();
  let pins = $state<Message[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  const canUnpin = $derived(!serverId || core.canIn(channelId, "PIN_MESSAGES") || core.canIn(channelId, "MANAGE_MESSAGES"));

  // Les épinglés suivent les mises à jour en direct des messages chargés.
  const live = $derived(pins.map((p) => core.channels[channelId]?.messages.find((m) => m.id === p.id) ?? p).filter((p) => p.pinned));

  $effect(() => {
    load();
  });
  async function load() {
    loading = true;
    error = null;
    try {
      pins = await core.backend.listPins({ channelId });
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }
</script>

<div class={["pins", { bare }]}>
  <header><Pin size={20} /><h2>Messages épinglés</h2></header>
  <div class="list scroll">
    {#if loading}
      <div class="center"><Spinner /></div>
    {:else if error}
      <EmptyState icon={CircleAlert} tone="error" text={error}><Button size="sm" variant="secondary" onclick={load}>Réessayer</Button></EmptyState>
    {:else if !live.length}
      <EmptyState icon={Pin} title="Aucun message épinglé" text="Ce salon n'a aucun message épinglé. Pour l'instant." />
    {:else}
      {#each live as m (m.id)}
        <div class="card">
          <MiniMessage message={m} {serverId} />
          <div class="acts">
            <button
              type="button"
              class="jump"
              onclick={() => {
                ui.popout = null;
                onjump?.();
                nav.jumpTo(channelId, m.id);
              }}>Aller au message</button
            >
            {#if canUnpin}
              <button type="button" class="un" aria-label="Désépingler" use:tooltip={"Désépingler"} onclick={() => core.backend.unpinMessage({ channelId, messageId: m.id })}><X size={16} /></button>
            {/if}
          </div>
        </div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .pins.bare {
    flex: 1 0 auto;
    width: 100%;
    max-height: none;
    border: 0;
    border-radius: 0;
    box-shadow: none;
    background: none;
  }
  .pins.bare header {
    display: none;
  }
  .pins.bare .list {
    flex: 1;
    display: flex;
    flex-direction: column;
    padding: 0;
    overflow: visible;
  }
  .pins.bare .card {
    padding: 12px;
    border: 0;
    border-radius: var(--m-r);
    background: var(--m-card);
  }
  .pins.bare .acts {
    position: static;
    display: flex;
    margin-top: 8px;
  }
  .pins.bare .jump {
    flex: 1;
    height: 40px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    text-align: center;
  }
  .pins.bare .un {
    width: 40px;
    height: 40px;
    border-radius: var(--r-8);
  }
  .pins {
    width: 420px;
    max-height: min(720px, 80vh);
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
    padding: 16px;
    color: var(--interactive-normal);
  }
  h2 {
    font-size: var(--fs-20);
    font-weight: 600;
    color: var(--text-strong);
  }
  .list {
    padding: 0 8px 8px;
    min-height: 120px;
  }
  .center {
    display: flex;
    justify-content: center;
    padding: 32px;
  }
  .card {
    position: relative;
    padding: 16px 12px;
    margin-bottom: 8px;
    border-radius: var(--r-8);
    background: var(--bg-card);
    border: 1px solid var(--line-menu);
  }
  .acts {
    position: absolute;
    top: 8px;
    right: 8px;
    display: none;
    gap: 4px;
  }
  .card:hover .acts,
  .card:focus-within .acts {
    display: flex;
  }
  .jump {
    height: 24px;
    padding: 0 8px;
    border-radius: var(--r-4);
    background: var(--bg-button-secondary);
    font-size: var(--fs-12);
    font-weight: 500;
  }
  .jump:hover {
    background: var(--bg-button-secondary-hover);
  }
  .un {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--bg-button-secondary);
    color: var(--interactive-normal);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .un:hover {
    color: var(--danger);
  }
</style>
