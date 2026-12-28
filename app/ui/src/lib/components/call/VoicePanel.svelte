<!-- « Voix connectée » au-dessus de la barre utilisateur (capture 5) : état et détails de la liaison, bruit, raccrocher, caméra, partage. -->
<script lang="ts">
  import { isPhone } from "../../util/platform";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { menuAbove, screenMenu } from "../../call/callMenus";
  import { tooltip } from "../../actions/tooltip";
  import { AudioLines, Drum, MonitorUp, Phone, Video, VideoOff } from "../../icons";
  import SoundboardButton from "./SoundboardButton.svelte";
  import Popout from "../ui/Popout.svelte";
  import QualityPopout from "./QualityPopout.svelte";
  import NoisePopout from "./NoisePopout.svelte";
  import ScreenShareModal from "./ScreenShareModal.svelte";
  import SignalBars from "./SignalBars.svelte";
  import { explain } from "../../call/diagnose";

  const server = $derived(call.server);
  const cut = $derived(core.connection === "offline");
  const link = $derived(call.link);
  // Personne n'est joignable en direct (la raison est écrite dans l'appel) : à ne pas confondre avec « tout va bien ».
  const others = $derived(call.participants.filter((s) => !core.isMe(s.userId)));
  const alone = $derived(others.length > 0 && others.every((s) => s.directUnavailable));
  const tone = $derived(cut || alone || link?.quality === "bad" ? "bad" : !call.ready || link?.quality === "medium" ? "mid" : "good");
  const why = $derived(call.trouble ? explain(call.trouble, call.trouble.ids.map((id) => core.displayName(id, server?.id)).join(", "), !!call.camera || !!call.screen) : null);
  const title = $derived(cut ? "Connexion perdue" : !call.ready ? "Connexion…" : alone ? (link?.peers.some((p) => p.relay) ? "Relais injoignable" : "Liaison directe impossible") : call.alone ? { ringing: "Ça sonne…", declined: "Appel refusé", unanswered: "Sans réponse", left: "Appel en attente" }[call.alone] : link?.stalled ? "Reconnexion…" : why ? why.short : tone === "bad" ? "Liaison instable" : call.hasVideo ? "Vidéo connectée" : "Voix connectée");
  const bars = $derived(cut || alone || link?.stalled ? 1 : !call.ready ? 2 : tone === "bad" ? 2 : tone === "mid" ? 3 : (link?.ping ?? 0) > 80 ? 4 : 5);
  const detail = $derived(link?.ping == null ? "Détails de la liaison" : `${link.ping} ms${link.loss >= 0.005 ? `, ${Math.round(link.loss * 100)} % de pertes` : ""}`);
  const ns = $derived(core.settings?.noiseSuppression !== "off");
  const canVideo = $derived(!server || core.canIn(call.channelId, "VIDEO"));
  const camLabel = $derived(call.camera ? "Couper la caméra" : "Activer la caméra");
  const shareLabel = $derived(call.screen ? "Options du partage" : "Partager l'écran");
  let anchor = $state<HTMLButtonElement>();
  let noiseBtn = $state<HTMLButtonElement>();
  const share = () => ui.openModal(ScreenShareModal);

  function open() {
    if (!call.channelId) return;
    if (server) nav.openChannel(server.id, call.channelId);
    else nav.openDm(call.channelId);
  }
</script>

<div class="voice" role="region" aria-label="Panneau vocal">
  <div class="top">
    <button class="sig {tone}" type="button" bind:this={anchor} aria-label="Détails de la liaison" aria-expanded={ui.popout === "quality"} use:tooltip={ui.popout === "quality" ? null : detail} onclick={() => ui.togglePopout("quality")}><SignalBars level={bars} /></button>
    <button class="txt" type="button" onclick={open}>
      <span class="t {tone}" role="status">{title}</span>
      <span class="s ellipsis">{call.title}{server ? ` / ${server.name}` : ""}</span>
    </button>
    <button class="ic" class:on={ns} type="button" bind:this={noiseBtn} aria-label="Suppression du bruit" aria-haspopup="dialog" aria-expanded={ui.popout === "noise"} use:tooltip={ui.popout === "noise" ? null : ns ? "Suppression du bruit activée" : "Suppression du bruit désactivée"} onclick={() => ui.togglePopout("noise")}><AudioLines size={20} /></button>
    <button class="ic hang" type="button" aria-label="Se déconnecter" use:tooltip={"Se déconnecter"} onclick={() => call.hangUp()}><Phone size={20} fill="currentColor" /></button>
  </div>
  <div class="row">
    <button class="wide" class:on={!!call.camera} type="button" disabled={!canVideo} aria-pressed={!!call.camera} aria-label={camLabel} use:tooltip={camLabel} onclick={() => call.toggleCamera()}>
      {#if call.camera}<Video size={20} />{:else}<VideoOff size={20} />{/if}
    </button>
    {#if !isPhone}
      <button class="wide" class:on={!!call.screen} type="button" disabled={!canVideo} aria-pressed={!!call.screen} aria-label={shareLabel} use:tooltip={shareLabel} data-menu-trigger onclick={(e) => (call.screen ? menuAbove(e.currentTarget, screenMenu(share), "Partage d'écran", 0) : share())}><MonitorUp size={20} /></button>
    {/if}
    <SoundboardButton side="top" class="wide"><Drum size={20} /></SoundboardButton>
  </div>
</div>

{#if ui.popout === "noise"}
  <Popout anchor={noiseBtn} side="top" align="start" gap={12} label="Suppression du bruit" onclose={() => (ui.popout = null)}><NoisePopout /></Popout>
{/if}
{#if ui.popout === "quality"}
  <Popout {anchor} side="top" align="start" gap={12} label="Détails de la liaison" onclose={() => (ui.popout = null)}><QualityPopout /></Popout>
{/if}

<style>
  .voice {
    height: 101px;
    padding: 12px 11px 0;
    border-bottom: 1px solid var(--line-soft);
    animation: fade var(--t-mid) var(--ease);
  }
  .top {
    display: flex;
    align-items: center;
    height: 32px;
  }
  .sig {
    flex: none;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
    background: color-mix(in srgb, currentColor 8%, transparent);
  }
  .good {
    color: var(--status-online);
  }
  .mid {
    color: var(--warning);
  }
  .bad {
    color: var(--danger-text);
  }
  .txt {
    flex: 1;
    min-width: 0;
    margin: 0 8px;
    display: flex;
    flex-direction: column;
    text-align: left;
  }
  .t {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: 20px;
  }
  .s {
    font-size: var(--fs-12);
    font-weight: 500;
    line-height: 18px;
    color: var(--interactive-normal);
  }
  .txt:hover .s {
    text-decoration: underline;
  }
  .ic {
    flex: none;
    width: 36px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-muted);
  }
  .ic.on,
  .ic.hang {
    color: var(--interactive-normal);
  }
  .ic:hover {
    background: var(--bg-hover);
    color: var(--interactive-hover);
  }
  .hang :global(svg) {
    transform: rotate(135deg);
  }
  .row {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 8px;
    margin-top: 12px;
  }
  .wide {
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    border: 1px solid var(--line-field);
    background: var(--bg-hover);
    color: var(--text-normal);
    transition: background-color var(--t-fast) var(--ease);
  }
  .wide:hover:not(:disabled) {
    background: var(--bg-tab-selected);
  }
  .wide.on {
    color: var(--status-online);
  }
  .wide:disabled {
    opacity: 0.4;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
