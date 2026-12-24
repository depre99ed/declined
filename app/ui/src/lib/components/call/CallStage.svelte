<!--
  Scène de l'appel : grille de vignettes, vignette agrandie + bande des autres, commandes, plein écran.
  Sert aux salons vocaux (toute la page) et aux appels privés (au-dessus de la conversation).
-->
<script lang="ts">
  import { untrack } from "svelte";
  import type { Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { GAP_X, GAP_Y, gridFor } from "../../call/layout";
  import { tooltip } from "../../actions/tooltip";
  import { Maximize, Minimize, UserPlus, PanelBottomClose, PanelBottomOpen } from "../../icons";
  import ServerInviteModal from "../server/ServerInviteModal.svelte";
  import CallTile from "./CallTile.svelte";
  import ControlBar from "./ControlBar.svelte";
  import CallNotices from "./CallNotices.svelte";
  import CallAvatars from "./CallAvatars.svelte";
  import CinemaStage from "./CinemaStage.svelte";

  let { server, embedded = false }: { server?: Server; embedded?: boolean } = $props();
  const BAR = 66; // barre (50) + marge basse (16)

  let el = $state<HTMLElement>();
  let w = $state(0);
  let h = $state(0);
  let strip = $state(true);
  let quiet = $state(false);
  let timer: ReturnType<typeof setTimeout>;

  const focused = $derived(call.tiles.find((t) => t.key === call.focus));
  const focusKey = $derived(focused?.key);
  const rest = $derived(call.tiles.filter((t) => t.key !== call.focus));
  const inW = $derived(Math.max(0, w - 32));
  const inH = $derived(Math.max(0, h - 15 - BAR));
  const grid = $derived(gridFor(call.tiles.length, inW, inH));
  const showStrip = $derived(strip && rest.length > 0 && inH > 260);
  // Bande : 108 px de haut ; les vignettes rétrécissent (jusqu'à 112 px de large) avant de défiler.
  const stripW = $derived(Math.max(112, Math.min(192, (inW - 8 * (rest.length - 1)) / Math.max(1, rest.length))));
  const stripH = $derived((stripW * 9) / 16);
  const main = $derived.by(() => {
    const height = Math.max(60, inH - (showStrip ? stripH + GAP_Y : 0));
    // Un partage garde toute la zone (l'image s'y inscrit) ; une personne reste en 16/9.
    if (focused?.kind === "screen") return { width: inW, height };
    const width = Math.min(inW, (height * 16) / 9);
    return { width: Math.floor(width), height: Math.floor((width * 9) / 16) };
  });
  /** Appel privé sans image : des avatars ronds au lieu de grandes vignettes. */
  const plain = $derived(embedded && !call.hasVideo && !call.camera);

  const full = $derived(call.full);
  // Fin de l'appel ou autre page : on ne laisse pas un plein écran vide.
  $effect(() => () => {
    if (untrack(() => call.full)) void document.exitFullscreen().catch(() => {});
  });
  // Plein écran ou image agrandie : les commandes s'effacent après 3 s sans souris ni clavier.
  function wake() {
    quiet = false;
    clearTimeout(timer);
    if (full || focused) timer = setTimeout(() => (quiet = !el?.querySelector(":focus-visible") && !ui.contextMenu), 3000);
  }
  $effect(() => {
    void full;
    void focusKey; // la clé, pas l'objet : il change à chaque nouvelle du salon
    untrack(wake);
    return () => clearTimeout(timer);
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="stage" class:quiet class:full bind:this={el} bind:clientWidth={w} bind:clientHeight={h} onpointermove={wake} onkeydown={wake}>
  {#if core.call?.film?.joined}
    <CinemaStage />
  {:else if plain}
    <CallAvatars />
  {:else if focused}
    <div class="focus" style:gap="{GAP_Y}px">
      <CallTile tile={focused} width={main.width} height={main.height} large />
      {#if showStrip}
        <div class="strip">
          {#each rest as t (t.key)}<CallTile tile={t} width={stripW} height={stripH} />{/each}
        </div>
      {/if}
    </div>
  {:else if w}
    <div class="grid" style:width="{grid.cols * grid.width + (grid.cols - 1) * GAP_X + 1}px" style:gap="{GAP_Y}px {GAP_X}px">
      {#each call.tiles as t (t.key)}<CallTile tile={t} width={grid.width} height={grid.height} />{/each}
    </div>
  {/if}

  <div class="notices chrome"><CallNotices /></div>

  <div class="bottom chrome">
    <div class="side">
      {#if server && core.can(server.id, "CREATE_INVITE")}
        <button class="corner" type="button" aria-label="Inviter dans le salon" use:tooltip={"Inviter dans le salon"} onclick={() => ui.openModal(ServerInviteModal, { server, channelId: call.channelId })}><UserPlus size={22} /></button>
      {/if}
    </div>
    <ControlBar serverId={server?.id ?? null} />
    <div class="side end">
      {#if focused && rest.length}
        <button class="corner" type="button" aria-label={strip ? "Masquer les autres vignettes" : "Afficher les autres vignettes"} use:tooltip={strip ? "Masquer les autres vignettes" : "Afficher les autres vignettes"} onclick={() => (strip = !strip)}>
          {#if strip}<PanelBottomClose size={22} />{:else}<PanelBottomOpen size={22} />{/if}
        </button>
      {/if}
      <button class="corner" type="button" aria-label={full ? "Quitter le plein écran" : "Plein écran"} use:tooltip={full ? "Quitter le plein écran" : "Plein écran"} onclick={() => call.toggleFull()}>
        {#if full}<Minimize size={22} />{:else}<Maximize size={22} />{/if}
      </button>
    </div>
  </div>
</div>

<style>
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 15px 16px 66px;
    background: var(--wash, none) var(--bg-app);
    overflow: hidden;
  }
  /* Au-dessus de toute l'appli, qu'on cache : menus, fenêtres et messages, affichés à côté, restent visibles. */
  .stage.full {
    position: fixed;
    inset: 0;
    visibility: visible;
    background: #000;
  }
  :global(html[data-call-full] .app) {
    visibility: hidden;
  }
  .stage.quiet {
    cursor: none;
  }
  .grid {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
  }
  .focus {
    display: flex;
    flex-direction: column;
    align-items: center;
    max-width: 100%;
  }
  .strip {
    display: flex;
    gap: 8px;
    max-width: 100%;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .chrome {
    transition: opacity var(--t-mid) var(--ease);
  }
  .quiet .chrome {
    opacity: 0;
  }
  .notices {
    position: absolute;
    top: 8px;
    right: 16px;
    z-index: 2;
    pointer-events: none;
  }
  .bottom {
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 16px;
    display: flex;
    align-items: center;
    pointer-events: none;
  }
  .side {
    flex: 1;
    display: flex;
    gap: 12px;
  }
  .end {
    justify-content: flex-end;
  }
  .corner {
    display: flex;
    padding: 4px;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
    pointer-events: auto;
  }
  .corner:hover {
    color: var(--interactive-hover);
  }
</style>
