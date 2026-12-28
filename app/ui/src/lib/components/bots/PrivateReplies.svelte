<!-- Réponses des bots que moi seul vois. Elles disparaissent avec l'appli. -->
<script lang="ts">
  import { bots } from "../../state/bots.svelte";
  import { core } from "../../state/core.svelte";
  import { timeOnly } from "../../util/format";
  import { EyeOff, CircleAlert } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import BotTag from "../user/BotTag.svelte";
  import Attachments from "../chat/Attachments.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import RichContent from "./RichContent.svelte";
  let { channelId, serverId }: { channelId: string; serverId: string | null } = $props();
  const list = $derived(bots.private.get(channelId) ?? []);
</script>

{#each list as r (r.id)}
  <div class="pr" role="article" aria-label="Réponse privée de {core.displayName(r.botId, serverId)}">
    <Avatar src={core.avatarUrl(r.botId, serverId)} size={40} alt="" />
    <div class="c">
      {#if r.label}<p class="cmd">Tu as utilisé <strong>{r.label}</strong></p>{/if}
      <p class="h"><strong>{core.displayName(r.botId, serverId)}</strong> <BotTag userId={r.botId} {serverId} /> <time>{timeOnly(r.createdAt)}</time></p>
      {#if r.waiting}
        <p class="wait"><Spinner size={16} /> réfléchit…</p>
      {:else if r.error}
        <p class="err"><CircleAlert size={16} /> {r.content}</p>
      {:else}
        {#if r.content}<Markdown content={r.content} {serverId} />{/if}
        {#if r.attachments?.length}<Attachments attachments={r.attachments} />{/if}
        {#if r.rich?.embeds?.length || r.rich?.components?.length}<RichContent rich={r.rich} messageId={r.id} botId={r.botId} {channelId} {serverId} />{/if}
      {/if}
      <p class="only"><EyeOff size={14} /> Toi seul peux voir ce message · <button type="button" onclick={() => bots.dismiss(channelId, r.id)}>Masquer</button></p>
    </div>
  </div>
{/each}

<style>
  .pr {
    display: flex;
    gap: 16px;
    margin-top: 16px;
    padding: 8px 16px;
    background: var(--bg-item-hover);
  }
  .c {
    flex: 1;
    min-width: 0;
  }
  .h {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  time,
  .only,
  .cmd {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .wait,
  .err,
  .only {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .wait {
    color: var(--text-muted);
  }
  .err {
    color: var(--danger-text);
  }
  .only {
    margin-top: 6px;
  }
  .only button {
    color: var(--link);
  }
  .only button:hover {
    text-decoration: underline;
  }
</style>
