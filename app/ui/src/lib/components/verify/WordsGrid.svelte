<!-- Mots de vérification en grand, numérotés (à lire à voix haute). -->
<script lang="ts">
  let { words }: { words: string[] } = $props();
</script>

<ol class="grid" aria-label="Mots de vérification">
  {#each words as w, i (i)}
    <li><span class="n tabular">{i + 1}</span><span class="w selectable">{w}</span></li>
  {/each}
</ol>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 8px;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px;
    border-radius: var(--r-8);
    background: var(--bg-menu-hover);
    border: 1px solid var(--line-menu);
    min-width: 0;
  }
  .n {
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-faint);
  }
  .w {
    font-size: calc(16px * var(--font-scale));
    font-weight: 600;
    line-height: calc(22px * var(--font-scale));
    color: var(--text-strong);
    white-space: nowrap;
  }
</style>
