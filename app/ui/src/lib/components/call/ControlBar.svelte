<!-- Commandes de l'appel (capture 5) : micro et caméra avec leurs menus, partage, options, raccrocher. -->
<script lang="ts">
  import { isPhone } from "../../util/platform";
  import { core } from "../../state/core.svelte";
  import { ui, type MenuItem } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { cameraMenu, menuAbove, micMenu, screenMenu } from "../../call/callMenus";
  import { openVoiceSettings } from "../../call/openSettings";
  import { tooltip } from "../../actions/tooltip";
  import { Bluetooth, Ear, Volume2, Mic, MicOff, Video, VideoOff, ChevronDown, MonitorUp, Ellipsis, Phone, HeadphoneOff, Headphones, Drum, Clapperboard } from "../../icons";
  import SoundboardButton from "./SoundboardButton.svelte";
  import MicShareButton from "./MicShareButton.svelte";
  import CinemaModal from "./CinemaModal.svelte";
  import { cinema } from "../../call/cinema.svelte";
  import ScreenShareModal from "./ScreenShareModal.svelte";

  let { serverId = null }: { serverId?: string | null } = $props();
  const micOff = $derived(ui.micMuted || !!call.mine?.serverMute || !!call.micError);
  const canVideo = $derived(!serverId || core.canIn(call.channelId, "VIDEO"));
  const micLabel = $derived(call.micError ? "Micro indisponible : réessayer" : call.mine?.serverMute ? "Micro coupé par un modérateur" : ui.micMuted ? "Réactiver le micro" : "Couper le micro");
  const camLabel = $derived(!canVideo ? "Tu n'as pas la permission d'activer la vidéo" : call.camera ? "Couper la caméra" : "Activer la caméra");
  const shareLabel = $derived(call.screen ? "Options du partage" : "Partager l'écran");

  const above = (e: MouseEvent, items: MenuItem[], label: string) => menuAbove(e.currentTarget as HTMLElement, items, label);
  const share = () => ui.openModal(ScreenShareModal);
  const film = $derived(core.call?.film);
  const filmLabel = $derived(film && !film.joined ? "Rejoindre le film" : "Cinéma");
  const pickFilm = () => ui.openModal(CinemaModal);
  function cinemaMenu(e: MouseEvent) {
    if (!film) return pickFilm();
    if (!film.joined) return cinema.join(true);
    above(
      e,
      [
        { label: "Choisir une autre vidéo", onclick: pickFilm },
        { kind: "separator" },
        { label: "Quitter le cinéma", danger: true, onclick: () => cinema.join(false) },
      ],
      "Cinéma",
    );
  }
  const ROUTES = { speaker: Volume2, earpiece: Ear, headset: Headphones, bluetooth: Bluetooth };
  $effect(() => {
    if (isPhone && call.ready) void call.refreshRoutes();
  });
  const more = (e: MouseEvent) =>
    above(
      e,
      [
        { label: ui.deafened ? "Réactiver le son" : "Couper le son", icon: ui.deafened ? HeadphoneOff : Headphones, onclick: () => call.toggleDeafen() },
        ...(call.routes.length ? [{ kind: "separator" as const }, ...call.routes.map((r) => ({ label: r.name, icon: ROUTES[r.kind], checked: r.current, radio: true, onclick: () => void call.setRoute(r.id) }))] : []),
        { kind: "separator" },
        { label: "Réglages voix et vidéo", onclick: openVoiceSettings },
      ],
      "Autres options",
    );
</script>

<div class="bar" role="toolbar" aria-label="Commandes de l'appel">
  <div class="group">
    <button class="main" class:off={micOff} type="button" aria-pressed={micOff} aria-label={micLabel} use:tooltip={micLabel} onclick={() => (call.micError ? call.reopenMic() : call.toggleMute())}>
      {#if micOff}<MicOff size={20} />{:else}<Mic size={20} />{/if}
    </button>
    <button class="chev" type="button" aria-label="Options du micro" use:tooltip={"Options du micro"} data-menu-trigger onclick={(e) => above(e, micMenu(openVoiceSettings), "Options du micro")}><ChevronDown size={16} /></button>
    <button class="main" type="button" disabled={!canVideo} aria-pressed={!!call.camera} aria-label={camLabel} use:tooltip={camLabel} onclick={() => call.toggleCamera()}>
      {#if call.camera}<Video size={20} />{:else}<VideoOff size={20} />{/if}
    </button>
    <button class="chev" type="button" aria-label="Options de la caméra" use:tooltip={"Options de la caméra"} data-menu-trigger onclick={(e) => above(e, cameraMenu(openVoiceSettings), "Options de la caméra")}><ChevronDown size={16} /></button>
  </div>
  <div class="group">
    {#if !isPhone}
      <button class="btn" class:active={!!call.screen} type="button" disabled={!canVideo} aria-pressed={!!call.screen} aria-label={shareLabel} use:tooltip={shareLabel} data-menu-trigger onclick={(e) => (call.screen ? above(e, screenMenu(share), "Partage d'écran") : share())}><MonitorUp size={20} /></button>
    {/if}
    <SoundboardButton side="top" class="btn"><Drum size={20} /></SoundboardButton>
    <button class="btn" class:active={!!film} type="button" aria-label={filmLabel} use:tooltip={filmLabel} data-menu-trigger onclick={cinemaMenu}><Clapperboard size={20} /></button>
    <button class="btn" type="button" aria-label="Autres options" use:tooltip={"Autres options"} data-menu-trigger onclick={more}><Ellipsis size={20} /></button>
  </div>
  <MicShareButton />
  <button class="hang" type="button" aria-label="Se déconnecter" use:tooltip={"Se déconnecter"} onclick={() => call.hangUp()}><Phone size={20} fill="currentColor" /></button>
</div>

<style>
  .bar {
    display: flex;
    gap: 12px;
    pointer-events: auto;
  }
  .group {
    display: flex;
    align-items: center;
    height: 50px;
    border: 1px solid var(--line);
    border-radius: var(--r-12);
    background: var(--bg-card);
    color: var(--white);
  }
  .main,
  .chev,
  .btn {
    height: 48px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: inherit;
    border-radius: 11px;
    transition: background-color var(--t-fast) var(--ease);
  }
  .main {
    width: 45px;
    padding-left: 3px;
  }
  .chev {
    width: 24px;
    padding-right: 3px;
  }
  .btn {
    width: 48px;
  }
  .main:hover:not(:disabled),
  .chev:hover,
  .btn:hover:not(:disabled) {
    background: var(--bg-tab-selected);
  }
  .main:disabled,
  .btn:disabled {
    opacity: 0.4;
  }
  .main:focus-visible,
  .chev:focus-visible,
  .btn:focus-visible {
    outline-offset: -3px;
  }
  .off {
    color: var(--danger);
  }
  .active {
    color: var(--status-online);
  }
  .hang {
    width: 64px;
    height: 50px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-12);
    background: var(--danger-strong);
    color: var(--white);
    transition: background-color var(--t-fast) var(--ease);
  }
  .hang:hover {
    background: #b52531;
  }
  .hang :global(svg) {
    transform: rotate(135deg);
  }
</style>
