<!-- Section d'une page de paramètres : titre 24 px, filet entre deux sections (captures 4 et 33). -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let { id, title, text, children }: { id: string; title?: string; text?: string; children: Snippet } = $props();
</script>

<section id="sec-{id}" data-section={id} aria-label={title}>
  {#if title}<h2>{title}</h2>{/if}
  {#if text}<p class="intro">{text}</p>{/if}
  <div class="rows">{@render children()}</div>
</section>

<style>
  section {
    padding-bottom: 48px;
  }
  section:not(:last-child) {
    border-bottom: 1px solid var(--line);
    margin-bottom: 40px;
  }
  h2 {
    font-size: var(--fs-24);
    line-height: calc(30px * var(--font-scale));
    font-weight: 500;
    color: var(--text-normal);
  }
  .intro {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 24px;
    margin-top: 32px;
  }
</style>
