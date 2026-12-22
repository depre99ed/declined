<!-- Qui a voté quoi : réponses à gauche, personnes à droite. Suit les votes en direct. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Modal from "../ui/Modal.svelte";

  let { channelId, messageId, serverId = null, onclose }: { channelId: string; messageId: string; serverId?: string | null; onclose: () => void } = $props();
  const poll = $derived(core.channels[channelId]?.messages.find((m) => m.id === messageId)?.poll);
  // svelte-ignore state_referenced_locally
  let at = $state(Math.max(0, poll?.options.findIndex((o) => o.votes > 0) ?? 0));
  const option = $derived(poll?.options[at]);
  // Message effacé, ou sorti de la page chargée.
  $effect(() => {
    if (!poll) onclose();
  });
</script>

<Modal title="Votes" subtitle={poll?.question} size="md" {onclose}>
  {#if poll && option}
    <div class="cols">
      <div class="answers scroll-thin" role="tablist" aria-orientation="vertical" aria-label="Réponses">
        {#each poll.options as o, i (i)}
          <button type="button" role="tab" aria-selected={i === at} class:on={i === at} onclick={() => (at = i)}><span class="t">{o.text}</span><span class="tabular">{o.votes}</span></button>
        {/each}
      </div>
      <div class="who scroll" role="tabpanel" aria-label={option.text}>
        {#each option.voterIds as id (id)}
          <button type="button" class="p" onclick={(e) => ui.openProfile(id, e.currentTarget, "right", serverId)}><Avatar src={core.avatarUrl(id, serverId)} size={32} alt="" /><span class="ellipsis">{core.displayName(id, serverId)}</span></button>
        {:else}
          <p>Personne n'a choisi cette réponse.</p>
        {/each}
      </div>
    </div>
  {/if}
</Modal>

<style>
  .cols {
    display: grid;
    grid-template-columns: 180px 1fr;
    gap: 16px;
    height: 320px;
  }
  .answers {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-right: 16px;
    border-right: 1px solid var(--line);
    overflow-y: auto;
  }
  .answers button {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    padding: 8px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    text-align: left;
    color: var(--interactive-normal);
  }
  .t {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .answers button:hover {
    background: var(--bg-nav-hover);
  }
  .answers .on {
    background: var(--bg-nav-selected);
    color: var(--text-strong);
  }
  .who {
    overflow-y: auto;
  }
  .p {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 44px;
    padding: 0 8px;
    border-radius: var(--r-8);
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .p:hover {
    background: var(--bg-nav-hover);
  }
  p {
    padding: 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
</style>
