<!--
  Écran d'accueil du téléphone : la colonne des serveurs, la liste (conversations ou salons), ma carte en bas.
  La conversation glisse par-dessus ; on revient en la tirant vers la droite, on la rouvre en tirant vers la gauche.
-->
<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { duration } from "../../util/slide";
  import ConnectionBanner from "../layout/ConnectionBanner.svelte";
  import TorLine from "../layout/TorLine.svelte";
  import ServerRail from "../layout/ServerRail.svelte";
  import HomeList from "./HomeList.svelte";
  import ServerPanel from "./ServerPanel.svelte";
  import AddServer from "./AddServer.svelte";
  import MyCard from "./MyCard.svelte";
  import CallFloat from "./CallFloat.svelte";
  import VoiceSheet from "./VoiceSheet.svelte";

  let { inert = false, children }: { inert?: boolean; children: Snippet } = $props();
  const server = $derived(nav.route.view === "server" ? core.server(nav.route.serverId) : undefined);

  let view = $state<HTMLDivElement>();
  /** La page est montée (affichée, ou en train de glisser). */
  let mounted = $state(untrack(() => nav.opened));
  let settled = $state(true);
  let drag = $state<number | null>(null);
  let shown = $state(untrack(() => nav.opened));
  let timer: ReturnType<typeof setTimeout> | undefined;

  function slideTo(open: boolean) {
    clearTimeout(timer);
    const ms = duration(240);
    const start = () => {
      settled = false;
      shown = open;
      drag = null;
      timer = setTimeout(() => {
        settled = true;
        if (!open) mounted = false;
      }, ms + 20);
    };
    if (open && !mounted) {
      settled = false;
      mounted = true;
      // Une image avec la page encore à droite, puis elle glisse.
      requestAnimationFrame(() => requestAnimationFrame(start));
    } else start();
  }
  $effect(() => {
    const open = nav.opened;
    untrack(() => open !== shown && slideTo(open));
  });
  $effect(() => () => clearTimeout(timer));

  // Un appel commence : son écran s'ouvre. Il se réduit en vignette, et disparaît avec l'appel.
  const callId = $derived(core.call?.channelId ?? null);
  $effect(() => {
    nav.callOpen = !!callId;
  });

  // ---------- Tirer la page ----------
  function gestures(node: HTMLElement) {
    let x0 = 0;
    let y0 = 0;
    let last = { x: 0, t: 0 };
    let speed = 0;
    let state: "no" | "maybe" | "drag" = "no";
    const start = (e: TouchEvent) => {
      state = "no";
      const t = e.target as Element;
      if (e.touches.length > 1 || t.closest("input[type=range], [role=slider], [data-no-swipe], canvas, video")) return;
      // Ce qui défile de côté (blocs de code, images) garde son geste.
      for (let el: Element | null = t; el && el !== node; el = el.parentElement) if (el.scrollWidth > el.clientWidth + 4 && /auto|scroll/.test(getComputedStyle(el).overflowX)) return;
      x0 = e.touches[0].clientX;
      y0 = e.touches[0].clientY;
      last = { x: x0, t: e.timeStamp };
      speed = 0;
      state = "maybe";
    };
    const move = (e: TouchEvent) => {
      if (state === "no") return;
      const { clientX: x, clientY: y } = e.touches[0];
      const dx = x - x0;
      if (state === "maybe") {
        if (Math.abs(dx) < 12 && Math.abs(y - y0) < 12) return;
        const right = nav.opened ? dx > 0 : dx < 0 && nav.route.view !== "friends";
        if (!right || Math.abs(dx) < Math.abs(y - y0) * 1.5) return void (state = "no");
        state = "drag";
        x0 = x;
        clearTimeout(timer);
        settled = false;
        mounted = true;
        (document.activeElement as HTMLElement | null)?.blur?.();
      }
      e.preventDefault();
      const dt = e.timeStamp - last.t;
      if (dt > 0) speed = (x - last.x) / dt;
      last = { x, t: e.timeStamp };
      const w = node.clientWidth;
      drag = Math.min(w, Math.max(0, (nav.opened ? 0 : w) + x - x0));
    };
    const end = () => {
      if (state !== "drag") return;
      state = "no";
      const w = node.clientWidth;
      const at = drag ?? 0;
      const open = Math.abs(speed) > 0.4 ? speed < 0 : at < w / 2;
      if (open !== nav.opened) nav.opened = open;
      slideTo(open);
    };
    node.addEventListener("touchstart", start, { passive: true });
    node.addEventListener("touchmove", move, { passive: false });
    node.addEventListener("touchend", end);
    node.addEventListener("touchcancel", end);
    return { destroy: () => ["touchstart", "touchmove", "touchend", "touchcancel"].forEach((n, i) => node.removeEventListener(n, [start, move, end, end][i] as EventListener)) };
  }
  const x = $derived(drag !== null ? `${drag}px` : shown ? "0px" : "100%");
</script>

<div class="app" {inert}>
  <ConnectionBanner />
  <TorLine />
  <div class={["view", { still: settled, dragging: drag !== null }]} bind:this={view} use:gestures style:--x={x}>
    <div class="home" inert={shown && settled}>
      <ServerRail />
      <section class="panel" aria-label={server ? `Salons de ${server.name}` : "Messages privés"}>
        {#if nav.adding}
          <AddServer />
        {:else if server}
          {#key server.id}<ServerPanel {server} />{/key}
        {:else}
          <HomeList />
        {/if}
      </section>
      <MyCard />
    </div>
    {#if mounted}<main class={["main", { panelled: nav.route.view === "friends" }]}>{@render children()}</main>{/if}
  </div>
</div>

{#if core.call && !nav.callOpen}<CallFloat />{/if}
{#if nav.voicePeek}{#key nav.voicePeek}<VoiceSheet channelId={nav.voicePeek} onclose={() => (nav.voicePeek = null)} />{/key}{/if}

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100%;
    padding: var(--safe-t) var(--safe-r) 0 var(--safe-l);
    background: var(--wash, none) var(--bg-app);
  }
  /* Le haut est déjà dégagé par le cadre. */
  .app > :global(*) {
    --safe-t: 0px;
  }
  .view {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: clip visible;
  }
  .home,
  .main {
    position: absolute;
    inset: 0;
    display: flex;
    transition: transform 240ms var(--ease);
  }
  .home {
    transform: translateX(calc(var(--x) - 100%));
  }
  .main {
    flex-direction: column;
    min-width: 0;
    background: var(--wash, none) var(--bg-chat);
    transform: translateX(var(--x));
    z-index: 2;
  }
  /* La page remonte sous la barre d'état. */
  .main::before {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: 100%;
    height: var(--safe-t0);
    background: inherit;
  }
  .panelled {
    background: var(--wash, none) var(--m-sheet);
  }
  /* Au repos : aucun calque de plus, et les éléments fixes se calent sur l'écran. */
  .still .home,
  .still .main {
    transform: none;
    transition: none;
  }
  .still .home[inert] {
    visibility: hidden;
  }
  .dragging .home,
  .dragging .main {
    transition: none;
  }
  .panel {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-width: 1px 0 0 1px;
    border-top-left-radius: 24px;
    background: var(--wash, none) var(--bg-sidebar);
    overflow: hidden;
  }
</style>
