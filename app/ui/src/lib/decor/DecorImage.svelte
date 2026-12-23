<!--
  Cadre, plaque ou bannière livrés avec l'appli (ou image importée), à la taille de la boîte parente.
  `play` : "hover" = fixe jusqu'au survol de la ligne ; "always" = animé tant que c'est à l'écran ; "never".
-->
<script lang="ts">
  import { hoverHost, motion, onScreen } from "./motion.svelte";
  import { hold, liveLayers, stillImage, type LiveLayer } from "./render";
  import type { Resolved } from "./style.svelte";

  let { decor, width, play = "hover", fit = "fill", onready }: { decor: Resolved; width: number; play?: "hover" | "always" | "never"; fit?: "fill" | "cover" | "contain"; onready?: (ok: boolean) => void } = $props();

  const id = $derived(decor.type === "builtin" ? decor.item.id : null);
  let el = $state<HTMLSpanElement>();
  let still = $state<string | null>(null);
  let live = $state<LiveLayer[] | null>(null);
  let visible = $state(false);
  let hovered = $state(false);
  let frozen = $state(false);
  let imgs = $state<HTMLImageElement[]>([]);

  // Un dessin illisible ne s'affiche pas ; le détail n'est utile qu'au développement.
  const fail = (e: unknown) => {
    if (import.meta.env.DEV) console.error("décoration", id, e);
  };

  const wanted = $derived(play === "always" || (play === "hover" && hovered));
  const running = $derived(wanted && visible && motion.allowed);

  $effect(() => {
    if (!el) return;
    return onScreen(el, (v) => (visible = v));
  });
  $effect(() => {
    if (!el || play !== "hover") return;
    const host = hoverHost(el);
    const on = () => (hovered = true);
    const off = () => (hovered = false);
    host.addEventListener("mouseenter", on);
    host.addEventListener("mouseleave", off);
    return () => {
      host.removeEventListener("mouseenter", on);
      host.removeEventListener("mouseleave", off);
    };
  });

  $effect(() => {
    const want = id;
    const w = width;
    still = null;
    live = null;
    if (!want) return;
    let stale = false;
    stillImage(want, w).then(
      (u) => {
        if (stale) return;
        still = u;
        onready?.(!!u);
      },
      (e) => {
        fail(e);
        if (!stale) onready?.(false);
      },
    );
    return () => (stale = true);
  });
  $effect(() => {
    if (!running || !id || live) return;
    const want = id;
    let stale = false;
    liveLayers(want, width).then((l) => !stale && l && (live = l), fail);
    return () => (stale = true);
  });

  $effect(() => (still ? hold([still]) : undefined));
  $effect(() => (live ? hold(live.map((l) => l.url)) : undefined));

  // Hors de l'écran depuis un moment : l'image fixe suffit, les calques sont rendus au système.
  $effect(() => {
    if (visible || !live) return;
    const t = setTimeout(() => (live = null), 4000);
    return () => clearTimeout(t);
  });

  // Mouvement par l'API Web Animations : créé une fois, puis mis en pause ou relancé.
  $effect(() => {
    if (!live) return;
    const list = live.flatMap((l, i) => {
      const img = imgs[i];
      if (!l.motion || !img) return [];
      const m = l.motion;
      img.style.transformOrigin = m.origin ?? "50% 50%";
      const a = img.animate(m.frames, { duration: m.ms, iterations: Infinity, easing: m.easing ?? "linear", direction: m.alternate ? "alternate" : "normal", delay: -(m.phase ?? 0) * m.ms });
      a.pause();
      return [a];
    });
    anims = list;
    return () => list.forEach((a) => a.cancel());
  });
  let anims = $state.raw<Animation[]>([]);
  $effect(() => {
    for (const a of anims) running ? a.play() : a.pause();
  });

  // Image importée animée (GIF, APNG, WebP) : première image figée sur un canvas quand rien ne doit bouger.
  const custom = $derived(decor.type === "custom" ? decor : null);
  const maybeAnimated = $derived(!!custom && /gif|png|webp/.test(custom.mime));
  let canvas = $state<HTMLCanvasElement>();
  $effect(() => {
    const url = custom?.url;
    const c = canvas;
    frozen = false;
    if (!url || !c || !maybeAnimated) return;
    let stale = false;
    const img = new Image();
    img.onload = () => {
      if (stale) return;
      const k = Math.min(1, (width * 2) / img.naturalWidth);
      c.width = Math.max(1, Math.round(img.naturalWidth * k));
      c.height = Math.max(1, Math.round(img.naturalHeight * k));
      c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
      frozen = true;
    };
    img.src = url;
    return () => (stale = true);
  });
</script>

<span class="decor {fit}" bind:this={el} aria-hidden="true">
  {#if custom}
    {#if maybeAnimated}<canvas bind:this={canvas} class:off={running || !frozen}></canvas>{/if}
    {#if running || !maybeAnimated}<img src={custom.url} alt="" draggable="false" decoding="sync" />{/if}
  {:else if live}
    {#each live as l, i (i)}<img bind:this={imgs[i]} src={l.url} alt="" draggable="false" decoding="sync" />{/each}
  {:else if still}
    <img src={still} alt="" draggable="false" decoding="sync" />
  {/if}
</span>

<style>
  .decor {
    position: absolute;
    inset: 0;
    display: block;
    pointer-events: none;
    overflow: visible;
  }
  img,
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    max-width: none;
    user-select: none;
  }
  .cover > * {
    object-fit: cover;
  }
  .contain > * {
    object-fit: contain;
  }
  .off {
    visibility: hidden;
  }
</style>
