<!-- Message compact (épinglés, résultats de recherche). -->
<script lang="ts">
  import StyledName from "../../decor/StyledName.svelte";
  import { styleOf } from "../../decor/style.svelte";
  import type { Message } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { messageTimestamp } from "../../util/format";
  import Avatar from "../ui/Avatar.svelte";
  import Markdown from "./Markdown.svelte";
  import Attachments from "./Attachments.svelte";
  import PollCard from "./PollCard.svelte";
  import OnceLine from "../privacy/OnceLine.svelte";
  import { veil } from "../../privacy/veil.svelte";
  let { message: m, serverId = null }: { message: Message; serverId?: string | null } = $props();
  const color = $derived(core.roleColor(serverId, m.authorId));
</script>

<div class="mini">
  <span class="av"><Avatar src={core.avatarUrl(m.authorId)} decor={styleOf(m.authorId)} size={40} /></span>
  <div class="c">
    <div class="h">
      <span class="n"><StyledName name={core.displayName(m.authorId, serverId)} decor={styleOf(m.authorId)} {color} color2={core.roleColor2(serverId, m.authorId)} /></span>
      <span class="t">{messageTimestamp(m.createdAt, core.now)}</span>
    </div>
    {#if veil.on}
      <p class="veiled">Message masqué</p>
    {:else if m.once}
      <OnceLine message={m} {serverId} still />
    {:else}
      {#if m.content}<Markdown content={m.content} {serverId} />{/if}
      {#if m.poll}<PollCard message={m} {serverId} still />{/if}
      {#if m.attachments.length}<Attachments attachments={m.attachments} />{/if}
    {/if}
  </div>
</div>

<style>
  .veiled {
    color: var(--text-faint);
  }
  .mini {
    display: flex;
    gap: 16px;
    min-width: 0;
  }
  .av {
    flex: none;
    padding-top: 2px;
  }
  .c {
    min-width: 0;
    flex: 1;
  }
  .h {
    display: flex;
    align-items: baseline;
    gap: 6px;
    line-height: calc(22px * var(--font-scale));
  }
  .n {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .t {
    font-size: var(--fs-12);
    color: var(--text-faint);
  }
  .c :global(.file) {
    width: 100%;
  }
  .c :global(.grid),
  .c :global(.video) {
    max-width: 100%;
  }
</style>
