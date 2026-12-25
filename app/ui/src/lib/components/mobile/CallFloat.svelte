<!-- Appel réduit : une vignette de 120 px qui flotte sur l'appli. On la déplace au doigt, on la touche pour revenir. -->
<script lang="ts" module>
  /** Place choisie, gardée tant que l'appli est ouverte. */
  let place = $state<{ left: boolean; top: number }>({ left: false, top: 72 });
</script>

<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { ChevronRight, Mic, MicOff, Phone } from "../../icons";
  import CallTile from "../call/CallTile.svelte";

  const SIZE = 120;
  // Ce que je regarde, sinon qui parle, sinon la première autre personne, sinon moi.
  const tile = $derived(
    call.tiles.find((t) => t.kind === "screen" && !core.isMe(t.state.userId) && call.watching.has(t.state.userId)) ??
      call.tiles.find((t) => t.kind !== "screen" && !core.isMe(t.state.userId) && call.isSpeaking(t.state)) ??
      call.tiles.find((t) => t.kind !== "screen" && !core.isMe(t.state.userId)) ??
      call.tiles.find((t) => t.kind !== "screen"),
  );
  const top = $derived(Math.max(8, Math.min(place.top, vp.height - SIZE - 100)));
  let shift = $state<{ x: number; y: number } | null>(null);
  let moved = false;

  function grab(e: PointerEvent) {
    const from = { x: e.clientX, y: e.clientY };
    moved = false;
    const move = (ev: PointerEvent) => {
      const d = { x: ev.clientX - from.x, y: ev.clientY - from.y };
      if (!moved && Math.hypot(d.x, d.y) < 8) return;
      moved = true;
      shift = d;
    };
    const up = (ev: PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      if (moved && shift) place = { left: ev.clientX < innerWidth / 2, top: top + shift.y };
      shift = null;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }
  const open = () => !moved && (nav.callOpen = true);
  function menu(e: MouseEvent) {
    if (moved) return e.preventDefault();
    ui.openContextMenu(
      e,
      [
        { label: "Revenir à l'appel", icon: ChevronRight, onclick: () => (nav.callOpen = true) },
        { label: ui.micMuted ? "Réactiver le micro" : "Couper le micro", icon: ui.micMuted ? Mic : MicOff, onclick: () => call.toggleMute() },
        { kind: "separator" },
        { label: "Se déconnecter", icon: Phone, danger: true, onclick: () => void call.hangUp() },
      ],
      call.title,
    );
    e.stopPropagation();
  }
</script>

{#if tile}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class={["float", { left: place.left, held: !!shift }]}
    style:top="calc(var(--safe-t) + {top}px)"
    style:transform={shift ? `translate(${shift.x}px, ${shift.y}px)` : undefined}
    onpointerdown={grab}
    oncontextmenucapture={menu}
    data-no-swipe
  >
    <CallTile {tile} width={SIZE} height={SIZE} avatarSize={64} onopen={open} />
    {#if ui.micMuted}<span class="mic" role="img" aria-label="Micro coupé"><MicOff size={14} /></span>{/if}
  </div>
{/if}

<style>
  .float {
    position: fixed;
    right: 16px;
    z-index: 170;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 24px;
    overflow: hidden;
    touch-action: none;
    transition: top var(--t-mid) var(--ease);
    animation: in var(--t-mid) var(--ease);
  }
  .left {
    right: auto;
    left: 16px;
  }
  .held {
    transition: none;
  }
  .float :global(.tile) {
    border-radius: 0;
  }
  .float :global(.center.tiny) {
    inset: 0;
    padding: 0;
  }
  .float :global(.foot) {
    display: none;
  }
  .mic {
    position: absolute;
    right: 8px;
    bottom: 8px;
    display: flex;
    padding: 5px;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.6);
    color: var(--danger);
    pointer-events: none;
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
</style>
