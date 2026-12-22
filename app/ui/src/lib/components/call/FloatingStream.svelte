<!--
  Le partage que je regarde, en petit, quand je suis ailleurs dans l'appli : sans lui, changer de salon couperait
  l'image et le son. Se déplace à la souris ; un clic ramène à l'appel.
-->
<script lang="ts" module>
  /** Place choisie, gardée tant que l'appli est ouverte (distance aux bords droit et bas). */
  let place = $state({ right: 24, bottom: 96 });
</script>

<script lang="ts">
  import { fade } from "svelte/transition";
  import { prefersReducedMotion } from "svelte/motion";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { call } from "../../call/call.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { X } from "../../icons";
  import CallTile from "./CallTile.svelte";

  const W = 320;
  const H = 180;
  const tile = $derived(call.channelId && nav.channelId !== call.channelId ? call.tiles.find((t) => t.kind === "screen" && !core.isMe(t.state.userId) && call.watching.has(t.state.userId)) : undefined);
  let winW = $state(innerWidth);
  let winH = $state(innerHeight);
  const right = $derived(Math.max(8, Math.min(place.right, winW - W - 8)));
  const bottom = $derived(Math.max(8, Math.min(place.bottom, winH - H - 40)));

  let moved = false;
  function grab(e: PointerEvent) {
    if (e.button !== 0 || (e.target as Element).closest(".vol, .close")) return;
    const from = { x: e.clientX, y: e.clientY, right, bottom };
    moved = false;
    const move = (ev: PointerEvent) => {
      if (!moved && Math.hypot(ev.clientX - from.x, ev.clientY - from.y) < 5) return;
      moved = true;
      place = { right: from.right - (ev.clientX - from.x), bottom: from.bottom - (ev.clientY - from.y) };
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (moved) place = { right, bottom };
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }
  const back = () => !moved && tile && call.openStream(tile.state);
</script>

<svelte:window bind:innerWidth={winW} bind:innerHeight={winH} />

{#if tile}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="float" style:right="{right}px" style:bottom="{bottom}px" onpointerdown={grab} transition:fade={{ duration: prefersReducedMotion.current ? 0 : 150 }}>
    <CallTile {tile} width={W} height={H} onopen={back} />
    <button class="close" type="button" aria-label="Arrêter de regarder" use:tooltip={"Arrêter de regarder"} onclick={() => call.unwatch(tile.state.userId)}><X size={16} /></button>
  </div>
{/if}

<style>
  .float {
    position: fixed;
    z-index: 20;
    border-radius: var(--r-8);
    box-shadow: var(--shadow-pop);
    outline: 1px solid var(--line);
    touch-action: none;
  }
  .close {
    position: absolute;
    top: 8px;
    left: 8px;
    display: flex;
    padding: 6px;
    border-radius: var(--r-8);
    background: rgba(0, 0, 0, 0.6);
    color: var(--white);
    opacity: 0;
    transition: opacity var(--t-fast) var(--ease);
  }
  .float:hover .close,
  .close:focus-visible {
    opacity: 1;
  }
  .close:hover {
    background: rgba(46, 46, 49, 0.95);
  }
</style>
