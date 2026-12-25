<!-- Sommaire de réglages du téléphone : groupes de lignes dans des cartes, une page par rubrique. -->
<script lang="ts">
  import { ChevronRight } from "../../icons";
  import type { SettingGroup } from "./settingsItem";
  let { groups }: { groups: SettingGroup[] } = $props();
</script>

{#each groups as g, i (i)}
  {#if g.title}<h2 class="m-title">{g.title}</h2>{/if}
  <div class={["m-group", { alone: !g.title }]}>
    {#each g.items as it, k (it.label + k)}
      {@const Icon = it.icon}
      <button type="button" class={["m-row", { danger: it.danger }]} onclick={it.onclick}>
        {#if Icon}<Icon size={24} />{/if}
        <span class="l">{it.label}{#if it.sub}<small>{it.sub}</small>{/if}</span>
        {#if it.value}<span class="v ellipsis">{it.value}</span>{/if}
        {#if !it.danger}<span class="c"><ChevronRight size={24} /></span>{/if}
      </button>
    {/each}
  </div>
{/each}

<style>
  .alone:not(:first-child) {
    margin-top: 24px;
  }
  .l {
    flex: 1 1 auto;
    min-width: 0;
  }
  small {
    display: block;
    font-size: var(--fs-12);
    font-weight: 400;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .v {
    flex: 0 1 auto;
    max-width: 45%;
    font-size: var(--fs-14);
    font-weight: 400;
    color: var(--interactive-normal);
  }
  .c {
    flex: none;
    display: flex;
    margin-left: -8px;
    color: var(--interactive-normal);
  }
  .danger {
    color: var(--danger-text);
  }
</style>
