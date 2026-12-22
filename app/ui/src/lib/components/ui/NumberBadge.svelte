<!-- Pastille rouge de mentions / non lus. -->
<script lang="ts">
  let { count, ring = false }: { count: number; ring?: boolean } = $props();
  const label = $derived(count > 99 ? "99+" : String(count));
</script>

<span class="badge tabular" class:ring aria-label="{count} non lus">{label}</span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--danger);
    color: var(--white);
    font-size: 12px;
    font-weight: 700;
    line-height: calc(16px * var(--font-scale));
    flex: none;
  }
  .ring {
    box-shadow: 0 0 0 3px var(--bg-app);
    min-width: 16px;
  }
</style>
