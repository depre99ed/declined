<!-- Image d'un autocollant : animée au survol (et un moment à l'arrivée), figée sinon et si les animations
     sont réduites. Une image fixe a le même rendu dans les deux cas. -->
<script lang="ts">
  import { stillFit } from "../../actions/still";
  import { motion } from "../../decor/motion.svelte";

  let { src, size, alt = "", arrived = false }: { src: string; size: number; alt?: string; arrived?: boolean } = $props();
  let hovered = $state(false);
  // svelte-ignore state_referenced_locally
  let fresh = $state(arrived);
  $effect(() => {
    if (!fresh) return;
    const t = setTimeout(() => (fresh = false), 6000);
    return () => clearTimeout(t);
  });
  const moving = $derived(motion.allowed && (hovered || fresh));
</script>

<span class="st" style:width="{size}px" style:height="{size}px" role="img" aria-label={alt} onmouseenter={() => (hovered = true)} onmouseleave={() => (hovered = false)}>
  {#if moving}
    <img {src} alt="" draggable="false" />
  {:else}
    <canvas use:stillFit={src} width={size * 2} height={size * 2}></canvas>
  {/if}
</span>

<style>
  .st {
    display: block;
    flex: none;
  }
  img,
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
</style>
