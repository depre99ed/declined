<!-- Salons à cocher : écrits, forums, et la discussion écrite de chaque salon vocal. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  let { serverId, value = $bindable([]) }: { serverId: string; value?: string[] } = $props();
  const all = $derived(core.server(serverId)?.channels ?? []);
  const groups = $derived([
    { title: "Salons écrits", list: all.filter((c) => c.kind !== "voice") },
    { title: "Discussions écrites des salons vocaux", list: all.filter((c) => c.kind === "voice") },
  ].filter((g) => g.list.length));
</script>

<div class="l scroll-thin">
  {#each groups as g (g.title)}
    <p class="t">{g.title}</p>
    {#each g.list as c (c.id)}<Checkbox checked={value.includes(c.id)} onchange={(on) => (value = on ? [...value, c.id] : value.filter((x) => x !== c.id))}>{c.kind === "text" ? "# " : ""}{c.name}</Checkbox>{/each}
  {/each}
</div>

<style>
  .t {
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-muted);
  }
  .l {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-height: 220px;
    overflow-y: auto;
  }
</style>
