<script lang="ts">
  import Tag from "./Tag.svelte";
  let { owner }: { owner: string } = $props();
</script>

<Tag label="Webhook" tip="Message automatique, porté par {owner}" />
