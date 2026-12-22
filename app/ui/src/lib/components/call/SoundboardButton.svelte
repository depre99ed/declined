<!-- Bouton de la table de sons ; l'apparence vient de la barre où il se trouve. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Side } from "../../util/position";
  import { board } from "../../call/soundboard.svelte";
  import { tooltip } from "../../actions/tooltip";
  import Popout from "../ui/Popout.svelte";
  import SoundboardPopout from "./SoundboardPopout.svelte";

  let { side = "top", class: cls = "", children }: { side?: Side; class?: string; children: Snippet } = $props();
  let anchor = $state<HTMLButtonElement>();
  let open = $state(false);
</script>

<button type="button" class="sb {cls}" bind:this={anchor} aria-label="Table de sons" aria-haspopup="dialog" aria-expanded={open} use:tooltip={open ? null : "Table de sons"} onclick={() => (open = !open)}>{@render children()}</button>
{#if open}
  <Popout {anchor} {side} align="center" gap={12} label="Table de sons" onclose={() => (open = false)}><SoundboardPopout /></Popout>
{/if}

<style>
  .sb {
    height: 48px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: inherit;
    transition: background-color var(--t-fast) var(--ease);
  }
  .sb:focus-visible {
    outline-offset: -3px;
  }
  .btn {
    width: 48px;
    border-radius: 11px;
  }
  .btn:hover {
    background: var(--bg-tab-selected);
  }
  .wide {
    height: 32px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-hover);
    color: var(--text-normal);
  }
  .wide:hover {
    background: var(--bg-tab-selected);
  }
</style>
