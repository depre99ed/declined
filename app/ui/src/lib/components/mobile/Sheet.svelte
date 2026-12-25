<!--
  Feuille qui monte du bas (menus, fenêtres, popouts sur téléphone) : voile, coins de 24 px, poignée.
  Se ferme en glissant vers le bas, en touchant le voile, ou par le geste de retour.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { dragDown } from "../../actions/dragDown";
  import { trapFocus } from "../../actions/trapFocus";
  import { pushLayer } from "../../state/layers";
  import { sheet, veil } from "../../util/slide";

  let {
    label,
    labelledby,
    onclose,
    onback,
    dismissable = true,
    tall = false,
    full = false,
    black = false,
    z = 200,
    children,
  }: {
    label?: string;
    labelledby?: string;
    onclose: () => void;
    /** Geste de retour, s'il fait autre chose que fermer (sous-menu). */
    onback?: () => void;
    dismissable?: boolean;
    /** Occupe toute la hauteur permise, même presque vide (listes qui se remplissent). */
    tall?: boolean;
    /** Jusqu'en haut de l'écran, sur fond noir. */
    full?: boolean;
    black?: boolean;
    z?: number;
    children: Snippet;
  } = $props();
  const close = () => dismissable && onclose();
  $effect(() => pushLayer(() => (onback ? onback() : close())));
</script>

<div class="layer" style:z-index={z}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class={["veil", { light: black }]} onclick={close} transition:veil|global></div>
  <div class={["sheet", { tall: tall || full, full, black: black || full }]} role="dialog" aria-modal="true" aria-label={label} aria-labelledby={labelledby} tabindex="-1" use:trapFocus use:dragDown={{ onclose: close, enabled: dismissable }} transition:sheet|global>
    <div class={["handle", { off: !dismissable }]} aria-hidden="true"></div>
    {@render children()}
  </div>
</div>

<style>
  .layer {
    position: fixed;
    inset: 0;
    bottom: var(--kb, 0px);
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
  }
  .veil {
    position: absolute;
    inset: 0;
    bottom: calc(-1 * var(--kb, 0px));
    background: var(--m-veil);
  }
  .light {
    background: rgba(0, 0, 0, 0.5);
  }
  .sheet {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 100%;
    max-width: 640px;
    max-height: calc(100% - var(--safe-t) - 56px);
    border-radius: var(--m-r-sheet) var(--m-r-sheet) 0 0;
    background: var(--wash, none) var(--m-sheet);
    color: var(--text-normal);
    overflow: hidden;
    outline: none;
  }
  .full {
    max-height: calc(100% - var(--safe-t));
  }
  .black {
    background: var(--wash, none) var(--bg-chat);
  }
  .tall {
    height: 100%;
  }
  .handle {
    flex: none;
    width: 36px;
    height: 4px;
    margin: 8px auto 0;
    border-radius: 2px;
    background: var(--m-handle);
  }
  .handle.off {
    visibility: hidden;
  }
  @media (max-height: 500px) {
    .sheet {
      max-height: calc(100% - var(--safe-t) - 8px);
    }
  }
</style>
