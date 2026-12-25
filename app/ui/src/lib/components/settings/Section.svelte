<!-- Section d'une page de paramètres : titre 24 px, filet entre deux sections (captures 4 et 33). -->
<script lang="ts">
  import { here } from "../../util/platform";
  import type { Snippet } from "svelte";
  let { id, title, text, children }: { id: string; title?: string; text?: string; children: Snippet } = $props();
</script>

<section id="sec-{id}" data-section={id} aria-label={title}>
  {#if title}<h2>{here(title)}</h2>{/if}
  {#if text}<p class="intro">{here(text)}</p>{/if}
  <div class="rows">{@render children()}</div>
</section>

<style>
  /* Téléphone : petit titre, puis les lignes dans une carte. */
  :global([data-mobile]) section {
    margin: 0 0 24px !important;
    padding: 0;
    border: 0 !important;
  }
  :global([data-mobile]) h2 {
    font-size: var(--fs-16);
    font-weight: 400;
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
  :global([data-mobile]) .intro {
    margin-top: 4px;
    line-height: calc(18px * var(--font-scale));
  }
  :global([data-mobile]) .rows {
    gap: 0;
    margin-top: 8px;
    border-radius: var(--m-r);
    background: var(--m-card);
    overflow: hidden;
  }
  :global([data-mobile]) .rows > :global(:not(.sr-only)) {
    position: relative;
    margin: 0;
    padding: 14px 12px;
  }
  :global([data-mobile]) .rows > :global(:not(.sr-only) + :not(.sr-only))::before {
    content: "";
    position: absolute;
    top: 0;
    left: 12px;
    right: 0;
    height: 1px;
    background: var(--m-line);
  }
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
