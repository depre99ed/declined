<!-- Petite étiquette texte (« NOUVEAU », « PROPRIÉTAIRE »...). -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let { tone = "neutral", children }: { tone?: "neutral" | "accent" | "danger" | "light"; children: Snippet } = $props();
</script>

<span class="pill {tone}">{@render children()}</span>

<style>
  .pill {
    display: inline-flex;
    align-items: center;
    height: 16px;
    padding: 0 6px;
    border-radius: 8px;
    font-size: calc(11px * var(--font-scale));
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.02em;
    flex: none;
    line-height: calc(16px * var(--font-scale));
  }
  .neutral {
    background: var(--bg-tab-selected);
    color: var(--text-normal);
  }
  .accent {
    background: var(--accent);
    color: var(--white);
  }
  .danger {
    background: var(--danger);
    color: var(--white);
  }
  .light {
    background: var(--white);
    color: #000;
  }
</style>
