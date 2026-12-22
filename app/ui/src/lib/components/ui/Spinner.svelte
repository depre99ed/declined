<script lang="ts">
  let { size = 24, label = "Chargement" }: { size?: number; label?: string } = $props();
</script>

<span class="spin" role="status" aria-label={label} style:width="{size}px" style:height="{size}px"></span>

<style>
  .spin {
    display: inline-block;
    border-radius: 50%;
    border: 3px solid var(--interactive-muted);
    border-top-color: var(--accent);
    animation: rot 0.8s linear infinite;
  }
  @keyframes rot {
    to {
      transform: rotate(360deg);
    }
  }
</style>
