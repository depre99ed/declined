<!-- Cadre plein écran du premier lancement et du verrouillage : barre de fenêtre, colonne centrée. -->
<script lang="ts">
  import { here } from "../../util/platform";
  import type { Snippet } from "svelte";
  import { vp } from "../../state/viewport.svelte";
  import WindowControls from "../layout/WindowControls.svelte";
  import Logo from "../layout/Logo.svelte";
  import { ArrowLeft } from "../../icons";
  let { title, text, back, width = 440, top = false, children }: { title: string; text?: string; back?: () => void; width?: number; top?: boolean; children: Snippet } = $props();
  // Seul un champ de saisie prend le focus à l'arrivée (pas un bouton : son contour ferait croire à un état).
  const focusField = (node: HTMLElement) => queueMicrotask(() => node.querySelector<HTMLElement>("input[data-autofocus]")?.focus());
  // Une étape remplace l'autre : on repart du haut.
  let scroller = $state<HTMLElement>();
  $effect(() => {
    void title;
    scroller?.scrollTo({ top: 0 });
  });
</script>

<div class="shell">
  {#if !vp.mobile}<header><WindowControls /></header>{/if}
  <div class="scroller scroll" bind:this={scroller}>
    {#key title}
      <main class={{ top }} style:width="{width}px" {@attach focusField}>
        {#if back}
          <button class="back" type="button" onclick={back}><ArrowLeft size={18} /> Retour</button>
        {:else}
          <span class="logo"><Logo size={40} /></span>
        {/if}
        <h1>{title}</h1>
        {#if text}<p class="lead">{here(text)}</p>{/if}
        {@render children()}
      </main>
    {/key}
  </div>
</div>

<style>
  :global([data-mobile]) .shell {
    padding-top: var(--safe-t);
  }
  :global([data-mobile]) .scroller {
    padding: 24px 16px calc(24px + var(--safe-b));
  }
  :global([data-mobile]) main :global(.btn.lg) {
    height: 48px;
    border-radius: var(--m-r);
  }
  :global([data-mobile]) .back {
    min-height: 44px;
    margin: -12px 0 12px;
  }
  .shell {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--wash, none) var(--bg-app);
  }
  header {
    flex: none;
    height: var(--titlebar-h);
    display: flex;
    justify-content: flex-end;
  }
  .scroller {
    flex: 1;
    min-height: 0;
    display: flex;
    padding: 24px 24px 56px;
  }
  main {
    margin: auto;
    max-width: 100%;
    animation: in var(--t-mid) var(--ease);
  }
  /* Suite d'étapes : le titre reste à la même hauteur de l'une à l'autre. */
  main.top {
    margin-top: 6vh;
  }
  .logo {
    display: block;
    margin-bottom: 24px;
    color: var(--text-strong);
  }
  @media (max-height: 560px) {
    .logo {
      display: none;
    }
    main.top {
      margin-top: 0;
    }
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 24px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .back:hover {
    color: var(--interactive-hover);
  }
  h1 {
    font-size: var(--fs-24);
    line-height: calc(30px * var(--font-scale));
    font-weight: 600;
    letter-spacing: -0.01em;
    color: var(--text-strong);
  }
  .lead {
    margin-top: 8px;
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-muted);
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
</style>
