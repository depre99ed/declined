<!-- Remplace la zone de saisie pendant que je suis exclu temporairement. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { untilLabel } from "../../util/format";
  import { Clock } from "../../icons";
  let { until }: { until: number } = $props();
</script>

<div class="n" role="note">
  <Clock size={20} />
  <div>
    <strong>Tu es exclu temporairement {untilLabel(until, core.now)}.</strong>
    <p>Tu peux toujours lire, mais pas écrire, réagir ni rejoindre un salon vocal.</p>
  </div>
</div>

<style>
  .n {
    flex: none;
    display: flex;
    align-items: center;
    gap: 16px;
    min-height: 56px;
    margin: 0 8px 8px;
    padding: 10px 16px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-input);
    color: var(--interactive-normal);
  }
  .n :global(svg) {
    flex: none;
  }
  strong {
    display: block;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
</style>
