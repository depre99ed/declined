<!--
  Popout ancré à un élément (épinglés, sélecteur d'emojis, création de groupe...).
  Se place automatiquement dans la fenêtre ; Échap et clic à l'extérieur ferment.
  Sur téléphone : une feuille qui monte du bas.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { portal } from "../../actions/portal";
  import { placeNear, type Align, type Side } from "../../util/position";
  import { vp } from "../../state/viewport.svelte";
  import Sheet from "../mobile/Sheet.svelte";

  let {
    anchor,
    onclose,
    side = "bottom",
    align = "end",
    gap = 8,
    label,
    tall = false,
    children,
  }: {
    anchor: HTMLElement | null | undefined;
    onclose: () => void;
    side?: Side;
    align?: Align;
    gap?: number;
    label?: string;
    /** Téléphone : toute la hauteur permise. */
    tall?: boolean;
    children: Snippet;
  } = $props();

  let el = $state<HTMLDivElement>();
  let pos = $state({ x: -9999, y: 0 });

  function place() {
    if (!el || !anchor) return;
    const r = el.getBoundingClientRect();
    const p = placeNear(anchor.getBoundingClientRect(), r.width, r.height, side, align, gap);
    pos = { x: p.x, y: p.y };
  }

  $effect(() => {
    if (!el) return;
    place();
    const ro = new ResizeObserver(place);
    ro.observe(el);
    const down = (e: MouseEvent) => {
      const t = e.target as Node;
      if (el?.contains(t) || anchor?.contains(t)) return;
      // Les menus contextuels ouverts depuis le popout ne le ferment pas.
      if ((t as Element).closest?.("[data-menu-layer]")) return;
      onclose();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        const back = anchor; // `anchor` disparaît avec ce qui était ouvert
        onclose();
        back?.focus();
      }
    };
    window.addEventListener("mousedown", down, true);
    window.addEventListener("keydown", key, true);
    window.addEventListener("resize", place);
    return () => {
      ro.disconnect();
      window.removeEventListener("mousedown", down, true);
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("resize", place);
    };
  });
</script>

{#if vp.mobile}
  <div class="m-popout" use:portal data-popout>
    <Sheet {label} {tall} z={210} {onclose}>{@render children()}</Sheet>
  </div>
{:else}
<!-- Ouvert depuis une fenêtre modale (200), il passe devant elle. -->
<div class="popout" bind:this={el} use:portal style:z-index={anchor?.closest("[aria-modal]") ? 210 : undefined} style:left="{pos.x}px" style:top="{pos.y}px" role="dialog" aria-label={label}>
  {@render children()}
</div>
{/if}

<style>
  /* Le contenu remplit la feuille : ses propres cadre, ombre et largeur sont ceux du PC. */
  .m-popout :global(.sheet > :not(.handle)) {
    width: 100%;
    max-width: none;
    max-height: none;
    min-height: 0;
    border: 0;
    box-shadow: none;
    background: transparent;
  }
  .popout {
    position: fixed;
    z-index: 150;
    animation: in var(--t-fast) var(--ease);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
</style>
