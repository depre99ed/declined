<!-- Page plein écran de téléphone : elle glisse de la droite, le geste de retour la referme. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { trapFocus } from "../../actions/trapFocus";
  import { pushLayer } from "../../state/layers";
  import { page, sheet } from "../../util/slide";
  import PageBar from "./PageBar.svelte";

  let {
    title,
    subtitle,
    icon = "back",
    line = true,
    left = false,
    wide = false,
    count = 0,
    panel = false,
    up = false,
    bar = true,
    onclose,
    onback,
    action,
    children,
  }: {
    title: string;
    subtitle?: string;
    icon?: "back" | "close";
    line?: boolean;
    left?: boolean;
    wide?: boolean;
    count?: number;
    /** Fond des feuilles (gris très sombre) plutôt que noir. */
    panel?: boolean;
    /** Monte du bas : ce qui se crée ou se règle, par opposition à ce qu'on visite. */
    up?: boolean;
    /** Sans barre : la page dessine la sienne. */
    bar?: boolean;
    onclose: () => void;
    /** Retour, s'il fait autre chose que fermer. */
    onback?: () => void;
    action?: Snippet;
    children: Snippet;
  } = $props();
  const uid = $props.id();
  const back = () => (onback ? onback() : onclose());
  $effect(() => pushLayer(back));
  const move = (node: HTMLElement) => (up ? sheet(node) : page(node));
</script>

<div class={["page", { panel }]} role="dialog" aria-modal="true" aria-label={bar ? undefined : title} aria-labelledby={bar ? `pg-${uid}` : undefined} tabindex="-1" use:trapFocus transition:move|global>
  {#if bar}<PageBar {title} {subtitle} uid="pg-{uid}" {icon} {line} {left} {wide} {count} onback={back} {action} />{/if}
  {@render children()}
</div>

<style>
  .page {
    position: fixed;
    inset: 0;
    bottom: var(--kb, 0px);
    z-index: 200;
    display: flex;
    flex-direction: column;
    padding: 0 var(--safe-r) 0 var(--safe-l);
    background: var(--wash, none) var(--bg-chat);
    color: var(--text-normal);
    outline: none;
  }
  .panel {
    background: var(--wash, none) var(--m-sheet);
  }
</style>
