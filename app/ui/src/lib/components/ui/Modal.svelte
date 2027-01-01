<!--
  Fenêtre modale façon Discord : voile sombre, carte centrée, en-tête + contenu + pied.
  Échap ou clic sur le voile ferment ; le focus reste à l'intérieur.
  Sur téléphone : une feuille qui monte du bas, ou une page entière (`page`).
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { X } from "../../icons";
  import { trapFocus } from "../../actions/trapFocus";
  import { pushLayer } from "../../state/layers";
  import { vp } from "../../state/viewport.svelte";
  import Sheet from "../mobile/Sheet.svelte";
  import Page from "../mobile/Page.svelte";

  let {
    title,
    subtitle,
    size = "sm",
    onclose,
    dismissable = true,
    center = false,
    children,
    footer,
    header,
    page = false,
    action,
  }: {
    title?: string;
    subtitle?: string;
    size?: "sm" | "cc" | "md" | "lg";
    onclose: () => void;
    dismissable?: boolean;
    center?: boolean;
    children?: Snippet;
    footer?: Snippet;
    header?: Snippet;
    /** Téléphone : page entière plutôt que feuille (ce qui se remplit au clavier). */
    page?: boolean;
    /** Téléphone, avec `page` : bouton de validation en haut à droite. */
    action?: Snippet;
  } = $props();
  const uid = $props.id();

  $effect(() => (vp.mobile ? undefined : pushLayer(() => dismissable && onclose())));
</script>

{#if vp.mobile && page}
  <Page title={title ?? ""} {subtitle} icon="close" up {onclose} {action}>
    <div class="m-body m-full scroll">
      {@render children?.()}
      {#if footer}<div class="m-foot">{@render footer()}</div>{/if}
    </div>
  </Page>
{:else if vp.mobile}
  <Sheet labelledby={title ? `mt-${uid}` : undefined} {dismissable} {onclose}>
    {#if header}
      {@render header()}
    {:else if title}
      <div class="m-head">
        <h2 id="mt-{uid}">{title}</h2>
        {#if subtitle}<p class="sub">{subtitle}</p>{/if}
      </div>
    {/if}
    <div class="m-body scroll">
      {@render children?.()}
    </div>
    {#if footer}<div class="m-foot">{@render footer()}</div>{/if}
  </Sheet>
{:else}
<div class="layer">
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="overlay" onclick={() => dismissable && onclose()}></div>
  <div class="modal {size}" role="dialog" aria-modal="true" aria-labelledby={title ? `mt-${uid}` : undefined} use:trapFocus>
    {#if header}
      {@render header()}
    {:else if title}
      <header class:center>
        <h2 id="mt-{uid}">{title}</h2>
        {#if subtitle}<p class="sub">{subtitle}</p>{/if}
      </header>
    {/if}
    {#if dismissable}
      <button class="close" type="button" aria-label="Fermer" onclick={onclose}><X size={24} /></button>
    {/if}
    <div class="body scroll">
      {@render children?.()}
    </div>
    {#if footer}
      <footer>{@render footer()}</footer>
    {/if}
  </div>
</div>
{/if}

<style>
  .layer {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .overlay {
    position: absolute;
    inset: 0;
    background: var(--bg-overlay);
    animation: fade var(--t-mid) var(--ease);
  }
  .modal {
    position: relative;
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 64px);
    background: var(--bg-modal);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-12);
    box-shadow: var(--shadow-high);
    animation: pop var(--t-mid) var(--ease);
    color: var(--text-normal);
  }
  .sm {
    width: 440px;
  }
  .cc {
    width: 480px;
  }
  .md {
    width: 520px;
  }
  .lg {
    width: 740px;
  }
  header {
    padding: 24px 56px 0 24px;
  }
  header.center {
    text-align: center;
    padding: 24px 24px 0;
  }
  h2 {
    font-size: var(--fs-20);
    line-height: calc(24px * var(--font-scale));
    font-weight: 600;
    color: var(--text-strong);
  }
  .sub {
    margin-top: 8px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
  .close {
    position: absolute;
    top: 16px;
    right: 16px;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
    display: flex;
  }
  .close:hover {
    color: var(--interactive-hover);
  }
  .body {
    padding: 16px 24px 24px;
    overflow-y: auto;
    min-height: 0;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 16px 24px;
    border-top: 1px solid var(--line);
    border-radius: 0 0 var(--r-12) var(--r-12);
  }
  /* ---------- Téléphone ---------- */
  .m-head {
    flex: none;
    padding: 16px 24px 0;
    text-align: center;
  }
  .m-head h2 {
    font-size: calc(18px * var(--font-scale));
    font-weight: 500;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .m-body {
    flex: 0 1 auto;
    min-height: 0;
    padding: 16px 16px calc(16px + var(--safe-b));
  }
  .m-body:has(+ .m-foot) {
    padding-bottom: 8px;
  }
  .m-full {
    flex: 1;
  }
  .m-foot {
    flex: none;
    display: flex;
    gap: 8px;
    padding: 8px 16px calc(16px + var(--safe-b));
  }
  .m-full .m-foot {
    padding: 24px 0 0;
  }
  .m-foot > :global(.btn) {
    flex: 1;
    min-width: 0;
    height: 44px;
    border-radius: var(--m-r);
    font-size: var(--fs-16);
  }
  /* Une troisième action, seule sur sa ligne. */
  .m-foot:has(> :global(.line)) {
    flex-wrap: wrap;
  }
  .m-foot:has(> :global(.line)) > :global(.btn) {
    flex: 1 1 auto;
  }
  .m-foot > :global(.ghost) {
    background: var(--m-tile);
    border: 1px solid var(--m-tile-line);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
</style>
