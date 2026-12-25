<!--
  Vignette d'appel (capture 5) : caméra, avatar ou partage d'écran. Anneau vert quand la personne parle,
  étiquette du nom en bas à gauche, états (muet, sourd, liaison impossible). Un partage n'est décodé
  qu'après « Regarder le stream ».
-->
<script lang="ts" module>
  import type { Tile as AnyTile } from "../../call/call.svelte";
  /** Vignette du premier clic : au deuxième, la disposition a changé et une autre peut être sous la souris. */
  let first: AnyTile | null = null;
</script>

<script lang="ts">
  import { styleOf } from "../../decor/style.svelte";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { call, type Tile } from "../../call/call.svelte";
  import { showFull, tileMenu } from "../../call/callMenus";
  import { openVoiceSettings } from "../../call/openSettings";
  import { tooltip } from "../../actions/tooltip";
  import { MicOff, HeadphoneOff, Monitor, CloudOff, CircleDot, VolumeX, Volume2, Ear } from "../../icons";
  import { board } from "../../call/soundboard.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import CallVideo from "./CallVideo.svelte";
  import Viewers from "./Viewers.svelte";
  import Slider from "../ui/Slider.svelte";
  import ScreenShareModal from "./ScreenShareModal.svelte";

  let { tile, width, height, large = false, avatarSize, onopen }: { tile: Tile; width: number; height: number; large?: boolean; avatarSize?: number; /** Vignette flottante : un clic ramène à l'appel. */ onopen?: () => void } = $props();

  const s = $derived(tile.state);
  const userId = $derived(s.userId);
  const me = $derived(core.isMe(userId));
  const serverId = $derived(call.server?.id ?? null);
  const name = $derived(core.displayName(userId, serverId));
  const isScreen = $derived(tile.kind === "screen");
  const speaking = $derived(!isScreen && call.isSpeaking(s));
  const user = $derived(core.user(userId));
  // Fond uni : la couleur de bannière choisie par la personne, sinon gris neutre.
  const tint = $derived((me ? core.me?.bannerColor : user?.bannerColor) ?? "var(--tile)");
  const muted = $derived(s.selfMute || s.serverMute);
  const deaf = $derived(s.selfDeaf || s.serverDeaf);
  const small = $derived(width < 240);
  const tiny = $derived(width < 150);
  const avatar = $derived(avatarSize ? avatarSize : vp.mobile ? (tiny ? 40 : small ? 56 : 80) : tiny ? 24 : small ? 40 : large ? 120 : width < 360 ? 56 : 80);

  /** Ma vidéo vient directement de l'appareil ; celle des autres, du moteur, tant que la vignette existe. */
  const wanted = $derived(isScreen ? me || call.watching.has(userId) : s.video && !call.hidden.has(userId));
  let remote = $state.raw<MediaStream | null>(null);
  $effect(() => {
    const id = userId;
    const kind = isScreen ? "screen" : "camera";
    const engine = call.ready ? call.engine : null;
    if (!wanted || me || !engine) return;
    remote = engine.watch(id, kind);
    return () => {
      engine.unwatch(id, kind);
      remote = null;
    };
  });
  const stream = $derived(!wanted ? null : me ? (isScreen ? call.screen : call.camera) : remote);
  let lines = $state(0);

  const silent = $derived(call.isStreamMuted(userId) || call.volumeOf(userId, "stream") === 0);
  const soundLabel = $derived(silent ? "Remettre le son du partage" : "Couper le son du partage");

  function click(e: MouseEvent) {
    if (onopen) return onopen();
    // Double-clic : plein écran, ou retour.
    if (e.detail === 2) return showFull(first ?? tile);
    if (e.detail > 2) return;
    first = tile;
    if (isScreen && !wanted) call.watch(userId);
    else call.focus = call.focus === tile.key ? null : tile.key;
  }
  const label = $derived(isScreen ? (wanted ? `Partage d'écran de ${name}` : `Regarder le stream de ${name}`) : `${name}${muted ? ", micro coupé" : ""}${deaf ? ", son coupé" : ""}`);
</script>

<div
  class="tile"
  class:speaking
  class:small
  data-tile={tile.key}
  style:width="{width}px"
  style:height="{height}px"
  style:background={isScreen || (wanted && stream) ? "#000" : tint}
  role="group"
  aria-label={label}
  oncontextmenu={(e) => ui.openContextMenu(e, tileMenu(tile, serverId, () => ui.openModal(ScreenShareModal), openVoiceSettings), name)}
>
  {#if wanted && stream}
    <CallVideo {stream} mirror={me && !isScreen} contain={isScreen || large} {label} onsize={(h) => (lines = h)} />
  {:else if isScreen}
    {#if call.thumbs[userId]}<img class="thumb" src={call.thumbs[userId]} alt="" />{/if}
  {:else}
    <span class="center" class:tiny><Avatar src={core.avatarUrl(userId)} decor={styleOf(userId)} size={avatar} alt="" /></span>
  {/if}

  <button class="hit" type="button" aria-label={onopen ? "Revenir à l'appel" : isScreen && !wanted ? label : call.focus === tile.key ? "Revenir à la grille" : `Agrandir : ${label}`} onclick={click}>
    {#if isScreen && !wanted}<span class="watch">Regarder le stream</span>{/if}
  </button>

  {#if !isScreen && board.marks[userId]}
    {@const s = board.marks[userId]}
    {#key s.n}<span class="sound" role="status" aria-label="{name} joue « {s.name} »"><span class="emoji" aria-hidden="true">{s.emoji}</span>{#if !small}<span class="ellipsis">{s.name}</span>{/if}</span>{/key}
  {/if}

  <div class="foot">
    <span class="pill">
      {#if isScreen}<span><Monitor size={16} fill="currentColor" /></span>{/if}
      {#if !isScreen && deaf}
        <span use:tooltip={s.serverDeaf ? "Rendu sourd par un modérateur" : "Son coupé"}><HeadphoneOff size={16} /></span>
      {:else if !isScreen && muted}
        <span class:mod={s.serverMute} use:tooltip={s.serverMute ? "Micro coupé par un modérateur" : "Micro coupé"}><MicOff size={16} /></span>
      {/if}
      {#if !me && !isScreen && call.isLocallyMuted(userId)}<span use:tooltip={"Muet pour toi seulement"}><VolumeX size={16} /></span>{/if}
      <span class="ellipsis">{name}</span>
    </span>
    {#if !isScreen && s.whisperingToMe}<span class="pill whisper"><Ear size={16} />{#if !small}te chuchote{/if}</span>{/if}
    {#if !isScreen && s.directUnavailable && !me}
      <span class="pill warn" use:tooltip={"Pas de liaison avec cette personne, vous ne vous entendez pas"}><CloudOff size={16} /></span>
    {/if}
    {#if isScreen && me && call.viewers.length}<Viewers {small} />{/if}
    {#if isScreen && !me && wanted}
      <span class="vol" class:small>
        {#if !small}<span class="bar"><Slider label="Volume du partage de {name}" value={call.isStreamMuted(userId) ? 0 : call.volumeOf(userId, "stream")} min={0} max={2} describe={(v) => `${Math.round(v * 100)} %`} oninput={(v) => call.setVolume(userId, v, "stream")} /></span>{/if}
        <button type="button" aria-label={soundLabel} aria-pressed={silent} use:tooltip={soundLabel} onclick={() => call.toggleStreamMute(userId)}>
          {#if silent}<VolumeX size={small ? 16 : 20} />{:else}<Volume2 size={small ? 16 : 20} />{/if}
        </button>
      </span>
    {/if}
    {#if !isScreen && user?.recordingDetected}
      <span class="pill warn" use:tooltip={"Logiciel d'enregistrement détecté chez cette personne"}><CircleDot size={16} /></span>
    {/if}
  </div>
  {#if isScreen}
    <div class="badges">
      {#if wanted && lines && !small}<span class="res tabular">{lines}p</span>{/if}
      <span class="onair">En direct</span>
    </div>
  {/if}
</div>

<style>
  .tile {
    --tile: color-mix(in srgb, var(--bg-app) 88%, #fff); /* #1f1f1f sur le thème noir, comme la référence */
    position: relative;
    flex: none;
    overflow: hidden;
    border-radius: var(--r-8);
  }
  .tile::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    border: 2px solid var(--status-online);
    box-shadow: inset 0 0 0 1px var(--bg-app);
    pointer-events: none;
    opacity: 0;
    transition: opacity var(--t-fast) var(--ease);
  }
  .speaking::after {
    opacity: 1;
  }
  .center {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .center.tiny {
    bottom: 24px;
  }
  .thumb {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0.28;
  }
  .hit {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: inherit;
  }
  .hit:focus-visible {
    outline-offset: -4px;
    border-radius: inherit;
  }
  .watch {
    height: 38px;
    display: flex;
    align-items: center;
    padding: 0 16px;
    border-radius: var(--r-8);
    background: rgba(18, 18, 20, 0.88);
    color: var(--white);
    font-size: var(--fs-16);
    font-weight: 500;
    transition: background-color var(--t-fast) var(--ease);
  }
  .hit:hover .watch {
    background: rgba(46, 46, 49, 0.95);
  }
  .sound {
    position: absolute;
    top: 12px;
    left: 12px;
    max-width: calc(100% - 24px);
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px;
    border-radius: 16px;
    background: rgba(0, 0, 0, 0.6);
    color: var(--white);
    font-size: var(--fs-14);
    white-space: nowrap;
    pointer-events: none;
    animation: rise var(--t-slow) var(--ease);
  }
  .small .sound {
    top: 6px;
    left: 6px;
    height: 24px;
    padding: 0 6px;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  .foot {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 12px;
    display: flex;
    gap: 8px;
    pointer-events: none;
  }
  .pill {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 8px;
    border-radius: var(--r-8);
    background: rgba(0, 0, 0, 0.6);
    color: var(--white);
    font-size: var(--fs-16);
    line-height: 20px;
    white-space: nowrap;
  }
  .pill > span:not(.ellipsis) {
    display: flex;
    pointer-events: auto;
  }
  .pill > .mod {
    color: var(--danger-text);
  }
  .whisper {
    flex: none;
    gap: 6px;
    color: var(--warning);
    font-size: var(--fs-14);
  }
  .warn {
    flex: none;
    color: var(--warning);
    pointer-events: auto;
  }
  /* Son d'un partage : le bouton est toujours là, le curseur se déplie au survol ou au clavier. */
  .vol {
    flex: none;
    margin-left: auto;
    height: 32px;
    display: flex;
    align-items: center;
    border-radius: var(--r-8);
    background: rgba(0, 0, 0, 0.6);
    color: var(--white);
    pointer-events: auto;
    transition: opacity var(--t-mid) var(--ease);
  }
  .vol button {
    height: 100%;
    display: flex;
    align-items: center;
    padding: 0 8px;
    border-radius: inherit;
    color: inherit;
  }
  .vol button:hover {
    background: rgba(255, 255, 255, 0.12);
  }
  .bar {
    display: none;
    width: 128px;
    padding-left: 12px;
  }
  .vol:hover .bar,
  .vol:focus-within .bar {
    display: block;
  }
  .vol.small {
    height: 24px;
  }
  .vol.small button {
    padding: 0 6px;
  }
  :global(.stage.quiet) .vol {
    opacity: 0;
  }
  .badges {
    position: absolute;
    top: 12px;
    right: 12px;
    display: flex;
    gap: 8px;
    pointer-events: none;
  }
  .res,
  .onair {
    height: 20px;
    padding: 0 8px;
    border-radius: 10px;
    font-size: var(--fs-12);
    font-weight: 600;
    line-height: 20px;
    color: var(--white);
  }
  .res {
    background: rgba(0, 0, 0, 0.6);
  }
  .onair {
    background: var(--danger-strong);
    text-transform: uppercase;
  }
  .small .foot {
    left: 6px;
    right: 6px;
    bottom: 6px;
    gap: 4px;
  }
  .small .pill {
    height: 24px;
    padding: 0 6px;
    font-size: var(--fs-14);
  }
  .small .badges {
    top: 6px;
    right: 6px;
  }
  .small .watch {
    height: 28px;
    padding: 0 10px;
    margin-bottom: 14px;
    font-size: var(--fs-12);
  }
</style>
