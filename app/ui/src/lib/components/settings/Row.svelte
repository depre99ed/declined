<!-- Ligne de réglage : libellé + description à gauche, commande à droite (ou dessous avec « stack »). -->
<script lang="ts">
  import { here } from "../../util/platform";
  import type { Snippet } from "svelte";
  let { label, text, control, children, stack = false, disabled = false, center = false }: { label: string; text?: string; control?: Snippet; children?: Snippet; stack?: boolean; disabled?: boolean; center?: boolean } = $props();
</script>

<div class={["row", { stack, disabled, center }]}>
  <div class="txt">
    <div class="label">{here(label)}</div>
    {#if text}<p>{here(text)}</p>{/if}
    {@render children?.()}
  </div>
  {#if control}<div class="ctl">{@render control()}</div>{/if}
</div>

<style>
  :global([data-mobile]) .row {
    align-items: center;
    gap: 12px 16px;
    min-height: 56px;
  }
  :global([data-mobile]) .row.stack {
    align-items: stretch;
  }
  /* Un choix large (liste déroulante, plusieurs boutons) passe sous le texte. */
  :global([data-mobile]) .row:not(.stack):has(.ctl > :global(:is(.sel, .select, .btn))) {
    flex-direction: column;
    align-items: stretch;
  }
  /* Un état écrit (« Actif », une liste d'applis) aussi : sa longueur n'est jamais connue d'avance. */
  :global([data-mobile]) .row:has(.ctl > :global(.state)) {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }
  :global([data-mobile]) .row:has(.ctl > :global(.state)) .txt {
    flex: none;
  }
  .ctl > :global(.state) {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .ctl > :global(.state > svg) {
    flex: none;
  }
  :global([data-mobile]) .row:has(.ctl > :global(.sel)) .txt {
    flex: none;
  }
  :global([data-mobile]) .row p {
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    margin-top: 2px;
  }
  :global([data-mobile]) .ctl {
    max-width: 100%;
    flex-wrap: wrap;
    gap: 8px;
  }
  :global([data-mobile]) .row:has(.ctl > :global(.btn)) .txt {
    flex: none;
  }
  :global([data-mobile]) .row:has(.ctl > :global(.btn)) .ctl {
    justify-content: space-between;
  }
  :global([data-mobile]) .ctl > :global(.btn:only-child) {
    flex: 1;
  }
  :global([data-mobile]) .ctl > :global(.sel) {
    width: 100%;
  }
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
