<!-- En tête d'un sujet : son premier message (il vit dans le salon, pas dans le fil) et ses étiquettes. -->
<script lang="ts">
  import { onMount } from "svelte";
  import type { Channel } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import Message from "../chat/Message.svelte";
  import { ChatCtx, setChat } from "../chat/chatContext.svelte";

  let { channel, serverId, rootId, threadId }: { channel: Channel; serverId: string; rootId: string; threadId: string } = $props();
  // Ses actions (réagir, modifier, épingler, supprimer) portent sur le salon.
  // svelte-ignore state_referenced_locally
  setChat(new ChatCtx({ channelId: channel.id, serverId, channel, starter: true }));
  const message = $derived(core.channels[channel.id]?.messages.find((m) => m.id === rootId));
  let looked = $state(false);
  let tags = $state.raw<string[]>([]);

  onMount(() => {
    void (async () => {
      try {
        if (rootId && !message) await core.loadAround(channel.id, rootId);
        const post = (await core.backend.listForumPosts({ channelId: channel.id })).find((p) => p.threadId === threadId);
        tags = (post?.tags ?? []).map((id) => channel.forumTags.find((t) => t.id === id)?.name ?? "").filter(Boolean);
      } catch {
        // Le message ne s'affiche pas : la mention ci-dessous le dit.
      } finally {
        looked = true;
      }
    })();
  });
</script>

{#if tags.length}
  <div class="tags">{#each tags as t (t)}<span class="tag">{t}</span>{/each}</div>
{/if}
<div class="starter">
  {#if message}
    <Message {message} />
  {:else if !looked}
    <Spinner />
  {:else}
    <p>Le premier message de ce sujet a été supprimé.</p>
  {/if}
</div>

<style>
  .starter {
    margin: 8px -16px 0;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--line);
  }
  p {
    padding: 0 16px 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 8px;
  }
  .tag {
    padding: 0 8px;
    border-radius: 10px;
    background: var(--bg-tab-selected);
    font-size: var(--fs-12);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
</style>
