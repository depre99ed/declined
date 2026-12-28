<!-- « Un bot lit tous les messages de ce salon » : partout où l'on écrit, choisi par un administrateur. -->
<script lang="ts">
  import type { Id, Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { Bot } from "../../icons";
  /** `channelId` : le salon, ou celui du fil. */
  let { server, channelId }: { server: Server | null | undefined; channelId: Id } = $props();
  const readers = $derived((server?.bots ?? []).filter((b) => b.readingIds.includes(channelId)));
</script>

{#if readers.length}
  <div class="n" role="note">
    <Bot size={16} />
    <span>{readers.length > 1 ? "Des bots lisent" : "Un bot lit"} tous les messages de ce salon : <strong>{readers.map((b) => core.displayName(b.userId, server?.id)).join(", ")}</strong>.</span>
  </div>
{/if}

<style>
  .n {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 8px 16px 0;
    padding: 8px 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .n :global(svg) {
    flex: none;
  }
  strong {
    font-weight: 600;
  }
</style>
