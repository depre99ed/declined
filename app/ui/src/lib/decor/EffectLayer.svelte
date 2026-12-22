<!-- Effet de profil : canvas 2D (30 images/s au plus) ou image importée. Remplit la boîte parente, sans capter la souris. -->
<script lang="ts">
  import { hoverHost, motion, onScreen, tick } from "./motion.svelte";
  import { loadFile, loadModule } from "./render";
  import type { Resolved } from "./style.svelte";
  import type { EffectArt } from "./types";
  import DecorImage from "./DecorImage.svelte";

  let { decor, play = "always", text = false, foot = false, onready }: { decor: Resolved; play?: "hover" | "always" | "never" | "intro"; /** Du texte passe devant : le dessin s'efface à moitié dans cette zone. */ text?: boolean; /** Un bouton ou un champ occupe le bas de la carte. */ foot?: boolean; onready?: (ok: boolean) => void } = $props();
  const id = $derived(decor.type === "builtin" ? decor.item.id : null);
  let canvas = $state<HTMLCanvasElement>();
  let art = $state.raw<EffectArt | null>(null);
  let pictures: HTMLImageElement[] = [];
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
    (async () => {
      const a = (await loadModule(want))?.effects?.[want];
      if (!a) throw new Error("effet absent");
      const list = await Promise.all((a.images ?? []).map(loadFile));
      if (stale) return;
      pictures = list;
      art = a;
      onready?.(true);
    })().catch((e) => {
      if (import.meta.env.DEV) console.error("effet", want, e);
      if (!stale) onready?.(false);
    });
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

  /** Zone du nom et de la bio, sous l'avatar : plus marquée à gauche, où commencent les lignes. */
  function textVeil(h: number, withFoot: boolean): OffscreenCanvas {
    const c = new OffscreenCanvas(170, Math.max(1, Math.round(h / 4)));
    const x = c.getContext("2d")!;
    x.scale(0.25, 0.25);
    const across = x.createLinearGradient(0, 0, 680, 0);
    for (const [at, a] of [[0, 0], [0.05, 0.62], [0.45, 0.6], [0.8, 0.42], [0.97, 0]]) across.addColorStop(at, `rgba(0,0,0,${a})`);
    x.fillStyle = across;
    x.fillRect(0, 0, 680, h);
    const down = x.createLinearGradient(0, 0, 0, h);
    const at = (y: number) => Math.max(0, Math.min(1, y / h));
    down.addColorStop(at(300), "rgba(0,0,0,0)");
    down.addColorStop(at(390), "#000");
    down.addColorStop(Math.max(at(390), at(h - 190)), "#000");
    down.addColorStop(Math.max(at(390), at(h - 70)), "rgba(0,0,0,0)");
    x.globalCompositeOperation = "destination-in";
    x.fillStyle = down;
    x.fillRect(0, 0, 680, h);
    if (withFoot) {
      x.globalCompositeOperation = "source-over";
      x.filter = "blur(3px)";
      x.fillStyle = "rgba(0,0,0,0.72)";
      x.beginPath();
      x.roundRect(40, h - 112, 600, 78, 16);
      x.fill();
    }
    return c;
  }

  /** Dessin prêt pour la taille courante : coordonnées logiques de 680 px de large. */
  const painter = $derived.by(() => {
    if (!art || !canvas || !box.w || !box.h) return null;
    const k = box.w / 680;
    const dpr = Math.min(1.5, devicePixelRatio || 1);
    canvas.width = Math.round(box.w * dpr);
    canvas.height = Math.round(box.h * dpr);
    const ctx = canvas.getContext("2d")!;
    const draw = art.create(680, box.h / k, pictures);
    const s = (canvas.width / 680) as number;
    const veil = text ? textVeil(box.h / k, foot) : null;
    return (t: number) => {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
      ctx.setTransform(s, 0, 0, s, 0, 0);
      ctx.globalAlpha = 1;
      draw(ctx, t);
      if (!veil) return;
      ctx.globalAlpha = 1;
      ctx.globalCompositeOperation = "destination-out";
      ctx.drawImage(veil, 0, 0, 680, box.h / k);
      ctx.globalCompositeOperation = "source-over";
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
