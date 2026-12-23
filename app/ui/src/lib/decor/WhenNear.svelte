<!-- Ne garde son contenu qu'autour de l'écran (longues listes de décorations). Remplit la boîte parente. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { whenNear } from "./motion.svelte";
  let { children }: { children: Snippet } = $props();
  let el = $state<HTMLElement>();
  let near = $state(false);
  $effect(() => {
    if (el) return whenNear(el, (v) => (near = v));
  });
</script>

<span bind:this={el}>{#if near}{@render children()}{/if}</span>

<style>
  span {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
