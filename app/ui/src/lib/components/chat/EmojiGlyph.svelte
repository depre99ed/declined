<!-- Affiche un emoji (Unicode natif ou image d'un emoji personnalisé). -->
<script lang="ts">
  import type { EmojiRef } from "../../api/types";
  import { core } from "../../state/core.svelte";
  let { emoji, size = 22 }: { emoji: EmojiRef; size?: number } = $props();
  const custom = $derived(emoji.customId ? core.customEmoji(emoji.customId) : undefined);
</script>

{#if emoji.customId}
  {#if custom}
    <img class="ce" src={custom.image.url} alt=":{custom.name}:" width={size} height={size} draggable="false" />
  {:else}
    <span class="missing" style:font-size="{size * 0.5}px">:{emoji.name}:</span>
  {/if}
{:else}
  <span class="emoji glyph" style:font-size="{size * 0.85}px" style:width="{size}px" style:height="{size}px" role="img" aria-label={emoji.name || emoji.unicode}>{emoji.unicode}</span>
{/if}

<style>
  .glyph {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    line-height: 1;
  }
  .ce {
    display: inline-block;
    object-fit: contain;
    vertical-align: middle;
  }
  .missing {
    color: var(--text-muted);
  }
</style>
