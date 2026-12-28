<!-- Entrée « Événements » en haut des salons. Absente s'il n'y en a pas et qu'on ne peut pas en créer. -->
<script lang="ts">
  import type { Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Calendar } from "../../icons";
  import EventsModal from "./EventsModal.svelte";
  let { server }: { server: Server } = $props();
  const live = $derived(server.events.some((e) => e.startsAt <= core.now));
</script>

{#if server.events.length || core.can(server.id, "MANAGE_SERVER") || core.can(server.id, "MANAGE_CHANNELS")}
  <button type="button" class="row" onclick={() => ui.openModal(EventsModal, { serverId: server.id })}>
    <Calendar size={18} />
    <span class="l">Événements</span>
    {#if live}<span class="n live">En cours</span>{:else if server.events.length}<span class="n tabular">{server.events.length}</span>{/if}
  </button>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: calc(100% - 16px);
    height: 34px;
    margin: 8px 8px 0;
    padding: 0 8px;
    border-radius: var(--r-8);
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-muted);
  }
  :global([data-mobile]) .row {
    height: 44px;
  }
  .row:hover {
    background: var(--bg-hover);
    color: var(--text-normal);
  }
  .l {
    flex: 1;
    text-align: left;
  }
  .n {
    font-size: var(--fs-12);
  }
  .live {
    font-weight: 500;
    color: var(--text-normal);
  }
</style>
