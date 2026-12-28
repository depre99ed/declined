<!-- Salons texte à cocher. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  let { serverId, value = $bindable([]) }: { serverId: string; value?: string[] } = $props();
  const list = $derived((core.server(serverId)?.channels ?? []).filter((c) => c.kind === "text"));
</script>

<div class="l scroll-thin">
  {#each list as c (c.id)}<Checkbox checked={value.includes(c.id)} onchange={(on) => (value = on ? [...value, c.id] : value.filter((x) => x !== c.id))}># {c.name}</Checkbox>{/each}
</div>

<style>
  .l {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-height: 220px;
    overflow-y: auto;
  }
</style>
