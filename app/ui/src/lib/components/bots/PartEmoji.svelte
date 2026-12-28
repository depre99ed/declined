<!-- Emoji d'un bouton ou d'un menu : ordinaire, ou du serveur (`<:nom:identifiant>`, comme dans un message). -->
<script lang="ts">
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  let { value, size = 18 }: { value: string; size?: number } = $props();
  const custom = $derived(/^<a?:(\w{2,32}):([\w-]+)>$/.exec(value));
</script>

{#if custom}<EmojiGlyph emoji={{ name: custom[1], customId: custom[2] }} {size} />{:else}<span>{value}</span>{/if}
