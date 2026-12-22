<!-- Message à lecture unique dans la conversation : une ligne, jamais le contenu. -->
<script lang="ts">
  import type { Message } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { NumberOne } from "../../icons";
  import OnceModal from "./OnceModal.svelte";
  let { message: m, serverId = null, still = false }: { message: Message; serverId?: string | null; still?: boolean } = $props();
  const mine = $derived(core.isMe(m.authorId));
  const open = () => ui.openModal(OnceModal, { channelId: m.channelId, messageId: m.id, authorId: m.authorId, serverId });
</script>

<span class="once" class:done={m.once === "opened"}>
  <NumberOne size={18} />
  <span>Message à lecture unique</span>
  {#if m.once === "opened"}
    <span>· Ouvert</span>
  {:else if !mine && !still}
    <span aria-hidden="true">·</span>
    <button type="button" onclick={open}>Ouvrir</button>
  {/if}
</span>

<style>
  .once {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-message);
  }
  .once :global(svg) {
    flex: none;
    color: var(--interactive-normal);
  }
  .done,
  .done :global(svg) {
    color: var(--text-faint);
  }
  button {
    font-weight: 500;
    color: var(--link);
    border-radius: var(--r-4);
  }
  button:hover {
    text-decoration: underline;
  }
</style>
