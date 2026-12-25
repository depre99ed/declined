<!--
  L'appel en plein écran : vignettes au centre, commandes flottantes en bas (elles s'effacent après quelques secondes,
  on touche l'écran pour les revoir) ; tirées vers le haut, elles montrent tous les réglages. La flèche réduit l'appel.
-->
<script lang="ts">
  import { isPhone } from "../../util/platform";
  import { untrack } from "svelte";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { cinema } from "../../call/cinema.svelte";
  import { cameraMenu, micMenu, screenMenu } from "../../call/callMenus";
  import { openVoiceSettings } from "../../call/openSettings";
  import type { NoiseMode } from "../../call/denoise";
  import { clock } from "../../util/format";
  import { ChevronDown, ChevronRight, Clapperboard, HeadphoneOff, MessageCircle, Mic, MonitorUp, Network, Settings, UserPlus, Video, Volume2 } from "../../icons";
  import CallNotices from "../call/CallNotices.svelte";
  import CinemaModal from "../call/CinemaModal.svelte";
  import MicShareButton from "../call/MicShareButton.svelte";
  import QualityPopout from "../call/QualityPopout.svelte";
  import ScreenShareModal from "../call/ScreenShareModal.svelte";
  import SoundboardPopout from "../call/SoundboardPopout.svelte";
  import VoiceChatPanel from "../call/VoiceChatPanel.svelte";
  import ServerInviteModal from "../server/ServerInviteModal.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import CallButtons from "./CallButtons.svelte";
  import CallGrid from "./CallGrid.svelte";
  import ChannelDetails from "./ChannelDetails.svelte";
  import NewMessage from "./NewMessage.svelte";
  import Page from "./Page.svelte";
  import Sheet from "./Sheet.svelte";

  const server = $derived(call.server);
  const channel = $derived(server ? core.channel(call.channelId) : undefined);
  const dm = $derived(server ? undefined : core.dm(call.channelId));
  const since = $derived(call.mine?.joinedAt);
  const others = $derived(call.participants.filter((s) => !core.isMe(s.userId)));
  const cut = $derived(others.length > 0 && others.every((s) => s.directUnavailable));
  const who = $derived(dm?.kind === "dm" ? core.displayName(dm.memberIds[0]) : "");
  const waiting = $derived(!dm || !call.alone ? "" : { ringing: who ? `Ça sonne chez ${who}…` : "Ça sonne…", declined: "Appel refusé", unanswered: "Sans réponse", left: who ? `${who} n'est plus dans l'appel` : "Tu es seul dans l'appel" }[call.alone]);
  const status = $derived(core.connection === "offline" ? "Connexion perdue" : !call.ready ? "Connexion…" : cut ? "Liaison impossible" : call.link?.stalled ? "Reconnexion…" : waiting || (since ? clock(core.now - since) : ""));
  const canInvite = $derived(server ? core.can(server.id, "CREATE_INVITE") : !!dm);
  const canVideo = $derived(!server || core.canIn(call.channelId, "VIDEO"));
  const film = $derived(core.call?.film);
  // Sur Android, la capture est native : le système demande l'accord, sans sélecteur à nous.
  const canShare = $derived(canVideo && (isPhone || !!call.screen || typeof navigator.mediaDevices?.getDisplayMedia === "function"));

  let panel = $state<"more" | "sounds" | "quality" | null>(null);
  let chat = $state(false);
  const close = () => (nav.callOpen = false);
  function talk() {
    panel = null;
    if (server) return void (chat = true);
    if (dm) nav.openDm(dm.id);
    close();
  }
  function invite() {
    panel = null;
    if (server) ui.openModal(ServerInviteModal, { server, channelId: call.channelId });
    else if (dm) ui.openModal(NewMessage, dm.kind === "group_dm" ? { addTo: dm.id } : { withIds: dm.memberIds });
  }
  const sheet = (label: string, items: import("../../state/ui.svelte").MenuItem[]) => (ui.contextMenu = { x: 0, y: 0, label, items });

  // ---------- Commandes qui s'effacent ----------
  const HIDE_MS = 5000;
  let shown = $state(true);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let root = $state<HTMLDivElement>();
  function wake() {
    shown = true;
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (panel || chat || ui.contextMenu || ui.modals.length || call.alone || root?.querySelector(":focus-visible")) return wake();
      shown = false;
    }, HIDE_MS);
  }
  $effect(() => {
    untrack(wake);
    return () => clearTimeout(timer);
  });
  /** Commandes effacées : le premier contact les ramène, sans rien toucher d'autre. */
  function reveal(e: MouseEvent) {
    const was = shown;
    wake();
    if (was) return;
    e.stopPropagation();
    e.preventDefault();
  }

  // ---------- Tirer la barre vers le haut ----------
  let y0 = 0;
  const grab = (e: TouchEvent) => (y0 = e.touches[0].clientY);
  const pull = (e: TouchEvent) => {
    if (y0 && y0 - e.touches[0].clientY > 28) {
      y0 = 0;
      panel = "more";
    }
  };

  const NOISE: { value: NoiseMode; label: string }[] = [
    { value: "strong", label: "Forte" },
    { value: "standard", label: "Standard" },
    { value: "off", label: "Désactivée" },
  ];
</script>

<Page title="Appel : {call.title}" bar={false} up onclose={close} onback={() => (chat ? (chat = false) : close())}>
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class={["call", { quiet: !shown }]} bind:this={root} onclickcapture={reveal} onkeydown={wake}>
    <header class="chrome">
      <button type="button" aria-label="Réduire l'appel" onclick={close}><ChevronDown size={24} /></button>
      <button type="button" class="t" onclick={() => ui.openModal(ChannelDetails, { channelId: call.channelId })}>
        <span class="l1"><span class="ellipsis">{call.title}</span><ChevronRight size={16} /></span>
        <span class="l2 tabular ellipsis" role="status">{status}{server ? ` · ${server.name}` : ""}</span>
      </button>
      <button type="button" class="sq" aria-label="Sortie audio et micro" onclick={() => sheet("Micro et sortie audio", micMenu(openVoiceSettings))}><span><Volume2 size={20} /></span></button>
      {#if canInvite}<button type="button" aria-label="Inviter" onclick={invite}><UserPlus size={22} /></button>{/if}
      {#if !server || core.canIn(call.channelId, "READ_HISTORY")}<button type="button" aria-label="Afficher la discussion" onclick={talk}><MessageCircle size={22} /></button>{/if}
    </header>
    <div class="notices"><CallNotices /></div>
    <CallGrid />
    <div class="chrome low">
      {#if !others.length && canInvite}
        <button type="button" class="add" onclick={invite}><UserPlus size={24} /><span>{dm && waiting ? waiting : "Ajouter des personnes à l'appel"}<small>{dm && waiting ? "Ajoute quelqu'un d'autre à l'appel" : "Fais savoir que tu es là"}</small></span><ChevronRight size={24} /></button>
      {/if}
      <MicShareButton />
      <div class="bar" ontouchstart={grab} ontouchmove={pull}>
        <button type="button" class="handle" aria-label="Plus de réglages" onclick={() => (panel = "more")}><i></i></button>
        <CallButtons onsounds={() => (panel = "sounds")} />
      </div>
    </div>
  </div>
  {#if chat && server && channel}
    <div class="chat">{#key channel.id}<VoiceChatPanel {server} {channel} onclose={() => (chat = false)} />{/key}</div>
  {/if}
</Page>

{#if panel === "more"}
  <Sheet label="Réglages de l'appel" full z={210} onclose={() => (panel = null)}>
    <div class="top"><CallButtons onsounds={() => (panel = "sounds")} /></div>
    <div class="more scroll">
      <div class="m-group">
        <button type="button" class="m-row" onclick={() => ((panel = null), film && !film.joined ? cinema.join(true) : ui.openModal(CinemaModal))}><Clapperboard size={24} />{film ? (film.joined ? "Choisir une autre vidéo" : "Rejoindre le film") : "Cinéma"}</button>
        {#if film?.joined}<button type="button" class="m-row bad" onclick={() => cinema.join(false)}><Clapperboard size={24} />Quitter le cinéma</button>{/if}
        {#if canShare}<button type="button" class="m-row" onclick={() => (call.screen ? sheet("Partage d'écran", screenMenu(() => ui.openModal(ScreenShareModal))) : ((panel = null), isPhone ? void call.startScreen(call.quality, false, null) : void ui.openModal(ScreenShareModal)))}><MonitorUp size={24} />{call.screen ? "Options du partage" : "Partager l'écran"}</button>{/if}
        <button type="button" class="m-row" onclick={talk}><MessageCircle size={24} />Afficher la discussion</button>
      </div>
      <h3 class="m-title">Paramètres vocaux et vidéo</h3>
      <div class="m-group">
        <div class="m-row"><HeadphoneOff size={24} /><span class="g">Mettre en sourdine<small>Coupe tous les sons, et ton micro</small></span><Toggle label="Mettre en sourdine" checked={ui.deafened} onchange={() => call.toggleDeafen()} /></div>
        <button type="button" class="m-row" onclick={() => sheet("Micro et sortie audio", micMenu(openVoiceSettings))}><Mic size={24} />Micro, sortie audio et volumes<span class="chev"><ChevronRight size={24} /></span></button>
        {#if canVideo}<button type="button" class="m-row" onclick={() => sheet("Caméra", cameraMenu(openVoiceSettings))}><Video size={24} />Choisir la caméra<span class="chev"><ChevronRight size={24} /></span></button>{/if}
        {#if canInvite}<button type="button" class="m-row" onclick={invite}><UserPlus size={24} />Inviter quelqu'un<span class="chev"><ChevronRight size={24} /></span></button>{/if}
        <button type="button" class="m-row" onclick={() => (panel = "quality")}><Network size={24} />Détails de la liaison<span class="v tabular">{call.link?.ping != null ? `${call.link.ping} ms` : ""}<ChevronRight size={24} /></span></button>
      </div>
      <h3 class="m-title">Suppression du bruit</h3>
      <div class="m-group plain" role="radiogroup" aria-label="Suppression du bruit">
        {#each NOISE as n (n.value)}
          <button type="button" class="m-row" role="radio" aria-checked={core.settings?.noiseSuppression === n.value} onclick={() => core.setSettings({ noiseSuppression: n.value })}>{n.label}<span class={["dot", { on: core.settings?.noiseSuppression === n.value }]}></span></button>
        {/each}
      </div>
      <div class="m-group last">
        <button type="button" class="m-row" onclick={() => ((panel = null), openVoiceSettings())}><Settings size={24} />Réglages voix et vidéo<span class="chev"><ChevronRight size={24} /></span></button>
      </div>
    </div>
  </Sheet>
{:else if panel}
  <Sheet label={panel === "sounds" ? "Table de sons" : "Détails de la liaison"} tall={panel === "sounds"} z={210} onclose={() => (panel = null)}>
    {#if panel === "sounds"}<h2>Table de sons</h2><SoundboardPopout />{:else}<div class="q"><QualityPopout /></div>{/if}
  </Sheet>
{/if}

<style>
  .call {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: calc(var(--safe-t) + 40px) 12px calc(var(--safe-b) + 87px);
  }
  .chrome {
    transition: opacity var(--t-mid) var(--ease);
  }
  .quiet .chrome {
    opacity: 0;
    pointer-events: none;
  }
  header {
    position: absolute;
    z-index: 2;
    left: 0;
    right: 0;
    top: calc(var(--safe-t) - 8px);
    display: flex;
    align-items: center;
    height: 48px;
    padding: 0 8px;
  }
  header button {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 48px;
    color: var(--text-normal);
  }
  header .t {
    flex: 1;
    min-width: 0;
    flex-direction: column;
    align-items: flex-start;
    padding-left: 20px;
  }
  .l1 {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-strong);
  }
  .l2 {
    max-width: 100%;
    font-size: var(--fs-12);
    line-height: calc(14px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .sq span {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: var(--white);
    color: #0a0a0c;
  }
  .notices {
    position: absolute;
    z-index: 3;
    top: calc(var(--safe-t) + 48px);
    left: 12px;
    right: 12px;
    display: flex;
    justify-content: center;
    pointer-events: none;
  }
  .low {
    position: absolute;
    z-index: 2;
    left: 12px;
    right: 12px;
    bottom: calc(var(--safe-b) + 1px);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }
  .add {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
    min-height: 56px;
    padding: 0 12px 0 16px;
    color: var(--text-normal);
    text-align: left;
  }
  .add > span {
    flex: 1;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  small {
    display: block;
    font-size: var(--fs-12);
    font-weight: 400;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .bar {
    width: 100%;
    max-width: 480px;
    height: 79px;
    border: 1px solid var(--m-composer-line);
    border-radius: 20px;
    background: #1d1e21;
  }
  .handle {
    position: relative;
    display: flex;
    justify-content: center;
    width: 100%;
    height: 15px;
    padding-top: 8px;
  }
  .handle::after {
    content: "";
    position: absolute;
    inset: -20px 25% 0;
  }
  .handle i {
    width: 31px;
    height: 4px;
    border-radius: 2px;
    background: var(--m-handle-strong);
  }
  .chat {
    position: absolute;
    inset: 0;
    z-index: 4;
    display: flex;
    padding-top: var(--safe-t);
    background: var(--wash, none) var(--bg-chat);
    animation: in var(--t-mid) var(--ease);
  }
  .top {
    flex: none;
    padding: 16px 0 12px;
  }
  .more {
    flex: 1;
    min-height: 0;
    padding: 16px 16px calc(24px + var(--safe-b));
    --m-card: var(--m-page-card);
  }
  .g {
    flex: 1;
  }
  .v {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .bad {
    color: var(--danger-text);
  }
  .plain {
    --m-inset: 12px;
  }
  .plain .m-row {
    padding: 8px 12px;
  }
  .dot {
    margin-left: auto;
    width: 24px;
    height: 24px;
    border: 1px solid #65656a;
    border-radius: 50%;
  }
  .dot.on {
    border: 8px solid var(--accent);
    background: var(--white);
  }
  .last {
    margin-top: 24px;
  }
  h2 {
    flex: none;
    padding: 16px 16px 12px;
    font-size: calc(18px * var(--font-scale));
    font-weight: 600;
    text-align: center;
  }
  .q {
    overflow-y: auto;
    padding: 8px 16px calc(16px + var(--safe-b));
  }
  .q > :global(*) {
    width: 100% !important;
    border: 0 !important;
    background: none !important;
    box-shadow: none !important;
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(24px);
    }
  }
</style>
