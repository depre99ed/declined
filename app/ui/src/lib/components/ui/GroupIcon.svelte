<!-- Icône d'un groupe : image choisie, sinon initiale sur la couleur du groupe. -->
<script lang="ts">
  import type { DmChannel } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { colorFor, initials } from "../../util/avatar";
  let { dm, size = 32 }: { dm: DmChannel; size?: number } = $props();
</script>

{#if dm.icon}
  <img src={dm.icon.url} alt="" style:width="{size}px" style:height="{size}px" />
{:else}
  <span aria-hidden="true" style:width="{size}px" style:height="{size}px" style:font-size="{Math.round(size * 0.44)}px" style:background={colorFor(dm.id)}>{initials(core.dmTitle(dm), 1)}</span>
{/if}

<style>
  img,
  span {
    flex: none;
    border-radius: 50%;
    object-fit: cover;
  }
  span {
    display: flex;
    align-items: center;
    justify-content: center;
    font-weight: 600;
    color: var(--white);
  }
</style>
