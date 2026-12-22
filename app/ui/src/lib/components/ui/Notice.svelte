<!-- Encadré d'information ou d'avertissement (captures 4 et 32) : filet et icône d'état, texte 14 px. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { Info, TriangleAlert, CircleAlert } from "../../icons";
  let { tone = "info", children }: { tone?: "info" | "warning" | "danger"; children: Snippet } = $props();
  const Icon = $derived(tone === "info" ? Info : tone === "warning" ? TriangleAlert : CircleAlert);
</script>

<div class="notice {tone}" role="note">
  <span class="ic"><Icon size={16} /></span>
  <div class="txt">{@render children()}</div>
</div>

<style>
  .notice {
    display: flex;
    gap: 8px;
    padding: 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--c);
    background: var(--b);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-normal);
  }
  .ic {
    flex: none;
    display: flex;
    margin-top: 1px;
    color: var(--i);
  }
  .txt {
    min-width: 0;
  }
  .info {
    --c: rgba(59, 110, 245, 0.45);
    --b: rgba(59, 110, 245, 0.07);
    --i: var(--link);
  }
  .warning {
    --c: rgba(240, 178, 50, 0.4);
    --b: rgba(240, 178, 50, 0.07);
    --i: var(--warning);
  }
  .danger {
    --c: rgba(242, 63, 67, 0.45);
    --b: rgba(242, 63, 67, 0.08);
    --i: var(--danger);
  }
</style>
