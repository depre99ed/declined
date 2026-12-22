<!-- Rendu du Markdown façon Discord (arbre → composants, jamais de HTML injecté). -->
<script lang="ts">
  import { parseMarkdown, isEmojiOnly } from "../../util/markdown";
  import MdNodes from "./MdNodes.svelte";
  let { content, serverId = null, inline = false }: { content: string; serverId?: string | null; inline?: boolean } = $props();
  const nodes = $derived(parseMarkdown(content));
  const jumbo = $derived(!inline && isEmojiOnly(nodes));
</script>

<div class="md" class:jumbo class:inline>
  <MdNodes {nodes} {serverId} {jumbo} />
</div>

<style>
  .md {
    font-size: var(--fs-16);
    line-height: var(--lh-msg);
    color: var(--text-message);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    word-break: break-word;
  }
  .md.inline {
    display: inline;
    white-space: normal;
  }
  .md.inline :global(p) {
    display: inline;
  }
</style>
