<!-- Effet de profil : canvas 2D (30 images/s au plus) ou image importée. Remplit la boîte parente, sans capter la souris. -->
<script lang="ts">
  import { hoverHost, motion, onScreen, tick } from "./motion.svelte";
  import { loadModule } from "./render";
  import type { Resolved } from "./style.svelte";
  import type { EffectArt } from "./types";
  import DecorImage from "./DecorImage.svelte";

  let { decor, play = "always" }: { decor: Resolved; play?: "hover" | "always" | "never" | "intro" } = $props();
  const id = $derived(decor.type === "builtin" ? decor.item.id : null);
  let canvas = $state<HTMLCanvasElement>();
  let art = $state.raw<EffectArt | null>(null);
  let box = $state.raw<{ w: number; h: number }>({ w: 0, h: 0 });
  let visible = $state(false);
  let hovered = $state(false);
  let intro = $state(true);
  let clock = 0;

  $effect(() => {
    const want = id;
    art = null;
    if (!want) return;
    let stale = false;
    loadModule(want).then((m) => !stale && (art = m?.effects?.[want] ?? null), () => {});
    return () => (stale = true);
  });

  $effect(() => {
    void id;
    intro = true;
    const t = setTimeout(() => (intro = false), 12_000);
    return () => clearTimeout(t);
  });

  $effect(() => {
    const c = canvas;
    if (!c) return;
    const ro = new ResizeObserver(() => {
      if (c.clientWidth !== box.w || c.clientHeight !== box.h) box = { w: c.clientWidth, h: c.clientHeight };
    });
    ro.observe(c);
    const un = onScreen(c, (v) => (visible = v));
    const host = hoverHost(c);
    const on = () => (hovered = true);
    const off = () => (hovered = false);
    host.addEventListener("mouseenter", on);
    host.addEventListener("mouseleave", off);
    return () => {
      ro.disconnect();
      un();
      host.removeEventListener("mouseenter", on);
      host.removeEventListener("mouseleave", off);
    };
  });

  /** Dessin prêt pour la taille courante : coordonnées logiques de 680 px de large. */
  const painter = $derived.by(() => {
    if (!art || !canvas || !box.w || !box.h) return null;
    const k = box.w / 680;
    const dpr = Math.min(1.5, devicePixelRatio || 1);
    canvas.width = Math.round(box.w * dpr);
    canvas.height = Math.round(box.h * dpr);
    const ctx = canvas.getContext("2d")!;
    const draw = art.create(680, box.h / k);
    const s = (canvas.width / 680) as number;
    return (t: number) => {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
      ctx.setTransform(s, 0, 0, s, 0, 0);
      ctx.globalAlpha = 1;
      draw(ctx, t);
    };
  });

  const running = $derived((play === "always" || (play === "intro" && intro) || (play !== "never" && hovered)) && visible && motion.allowed);
  $effect(() => {
    const p = painter;
    if (!p || !art) return;
    if (!clock) clock = art.poster;
    if (!running) return p(motion.reduced ? art.poster : clock);
    let prev = 0;
    return tick((now) => {
      clock += prev ? Math.min(0.1, (now - prev) / 1000) : 0;
      prev = now;
      p(clock);
    });
  });
</script>

{#if decor.type === "custom"}
  <span class="custom"><DecorImage {decor} width={340} play={play === "intro" ? (intro ? "always" : "hover") : play} fit="cover" /></span>
{:else}
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
{/if}

<style>
  canvas,
  .custom {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    border-radius: inherit;
  }
  .custom {
    display: block;
    overflow: hidden;
  }
  /* Les images importées sont en 680×1200 : calées en haut de la carte. */
  .custom :global(img),
  .custom :global(canvas) {
    object-position: top;
  }
</style>
