<!-- Les trois mots à comparer d'un écran à l'autre. -->
<script lang="ts">
  let { words }: { words: string[] } = $props();
</script>

<ol aria-label="Mots à comparer">
  {#each words as w (w)}<li>{w}</li>{/each}
</ol>

<style>
  ol {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px 32px;
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: var(--r-8);
    font-size: var(--fs-24);
    font-weight: 500;
    line-height: calc(30px * var(--font-scale));
    color: var(--text-normal);
  }
</style>
