<!-- Ligne de réglage : libellé + description à gauche, commande à droite (ou dessous avec « stack »). -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let { label, text, control, children, stack = false, disabled = false, center = false }: { label: string; text?: string; control?: Snippet; children?: Snippet; stack?: boolean; disabled?: boolean; center?: boolean } = $props();
</script>

<div class={["row", { stack, disabled, center }]}>
  <div class="txt">
    <div class="label">{label}</div>
    {#if text}<p>{text}</p>{/if}
    {@render children?.()}
  </div>
  {#if control}<div class="ctl">{@render control()}</div>{/if}
</div>

<style>
  .row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px 48px;
  }
  .center {
    align-items: center;
  }
  .stack {
    flex-direction: column;
    align-items: stretch;
    gap: 12px;
  }
  .disabled {
    opacity: 0.5;
  }
  .txt {
    min-width: 0;
    flex: 1;
  }
  .stack .txt {
    flex: none;
  }
  .label {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  p {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .ctl {
    flex: none;
    display: flex;
    align-items: center;
    gap: 16px;
    max-width: 60%;
  }
  .stack .ctl {
    display: block;
    max-width: none;
  }
</style>
