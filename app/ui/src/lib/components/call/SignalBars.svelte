<!-- Barres de signal (dessin de l'icône « Signal » de Lucide) : le nombre de barres pleines dit la qualité, pas seulement la couleur. -->
<script lang="ts">
  let { level, size = 18 }: { level: 0 | 1 | 2 | 3 | 4 | 5; size?: number } = $props();
  const BARS = ["M2 20h.01", "M7 20v-4", "M12 20v-8", "M17 20V8", "M22 4v16"];
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
  {#each BARS as d, i (d)}<path {d} class:off={i >= level} />{/each}
</svg>

<style>
  path {
    transition: opacity var(--t-mid) var(--ease);
  }
  .off {
    opacity: 0.25;
  }
</style>
