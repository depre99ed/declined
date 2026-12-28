<!--
  Barre utilisateur flottante en bas à gauche (couvre le rail et la colonne des salons, comme Discord) :
  avatar + nom + statut (ouvre mon menu de profil), micro, casque, paramètres.
-->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import Nameplate from "../../decor/Nameplate.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import { openUserSettings } from "../../open";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { menuAbove, micMenu } from "../../call/callMenus";
  import { openVoiceSettings } from "../../call/openSettings";
  import { tooltip } from "../../actions/tooltip";
  import { Mic, MicOff, Headphones, HeadphoneOff, Settings, ChevronDown, Volume2, Ghost } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import Popout from "../ui/Popout.svelte";
  import VoicePanel from "../call/VoicePanel.svelte";
  import Elsewhere from "../call/Elsewhere.svelte";
  import MeMenu from "../profile/MeMenu.svelte";
  import { statusExpiry, rememberStatusExpiry } from "../../util/status";

  const me = $derived(core.me!);
  let anchor = $state<HTMLButtonElement>();
  const statusText = $derived(
    me.customStatus?.text ??
      (me.status === "online" ? "En ligne" : me.status === "idle" ? "Inactif" : me.status === "dnd" ? "Ne pas déranger" : "Invisible"),
  );

  // Statuts temporaires (« Pendant 1 heure ») et statut personnalisé qui expire.
  $effect(() => {
    const now = core.now;
    const until = statusExpiry();
    if (until && until <= now) {
      rememberStatusExpiry(null);
      core.backend.setStatus({ status: "online" });
    }
    const cs = core.me?.customStatus;
    if (cs?.expiresAt && cs.expiresAt <= now) core.backend.setCustomStatus({ customStatus: null });
  });

  const audioMenu = (e: MouseEvent) => menuAbove(e.currentTarget as HTMLElement, micMenu(openVoiceSettings), "Options audio", 40);
</script>

<div class="panel">
{#if core.call}<VoicePanel />{:else}<Elsewhere />{/if}
<section class="bar" aria-label="Zone utilisateur">
  <button class="me" type="button" bind:this={anchor} onclick={() => ui.togglePopout("me")} aria-haspopup="dialog" aria-expanded={ui.popout === "me"}>
    <Nameplate decor={me.style} />
    <Avatar src={avatarOf(me)} decor={me.style} size={32} status={me.status === "invisible" ? "offline" : me.status} alt="" />
    <span class="names">
      <span class="line1">
        <span class="name ellipsis"><StyledName name={me.displayName} decor={me.style} /></span>
        {#if core.settings?.ghostMode}<span class="ghost-mark" role="img" aria-label="Mode fantôme actif" use:tooltip={"Mode fantôme actif"}><Ghost size={14} /></span>{/if}
      </span>
      <span class="sub ellipsis">
        <span class="a">{#if core.call}<span class="invoice"><Volume2 size={12} strokeWidth={2.5} /></span>&nbsp;•&nbsp;{/if}{statusText}</span>
        <span class="b">{me.username}#{me.tag}</span>
      </span>
    </span>
  </button>
  <div class="actions">
    <div class="group" class:on={ui.micMuted}>
      <button type="button" class="btn" aria-label={ui.micMuted ? "Réactiver le micro" : "Couper le micro"} aria-pressed={ui.micMuted} use:tooltip={ui.micMuted ? "Réactiver le micro" : "Couper le micro"} onclick={() => call.toggleMute()}>
        {#if ui.micMuted}<MicOff size={20} />{:else}<Mic size={20} />{/if}
      </button>
      <button type="button" class="chev" aria-label="Options d'entrée" use:tooltip={"Options d'entrée"} data-menu-trigger onclick={audioMenu}><ChevronDown size={14} /></button>
    </div>
    <div class="group" class:on={ui.deafened}>
      <button type="button" class="btn" aria-label={ui.deafened ? "Réactiver le son" : "Mettre en sourdine"} aria-pressed={ui.deafened} use:tooltip={ui.deafened ? "Réactiver le son" : "Mettre en sourdine"} onclick={() => call.toggleDeafen()}>
        {#if ui.deafened}<HeadphoneOff size={20} />{:else}<Headphones size={20} />{/if}
      </button>
      <button type="button" class="chev" aria-label="Options de sortie" use:tooltip={"Options de sortie"} data-menu-trigger onclick={audioMenu}><ChevronDown size={14} /></button>
    </div>
    <button type="button" class="btn single" aria-label="Paramètres utilisateur" use:tooltip={"Paramètres utilisateur"} onclick={() => openUserSettings()}>
      <Settings size={20} />
    </button>
  </div>
</section>
</div>

{#if ui.popout === "me"}
  <Popout {anchor} side="top" align="start" gap={12} label="Mon profil" onclose={() => (ui.popout = null)}>
    <MeMenu onclose={() => (ui.popout = null)} />
  </Popout>
{/if}

<style>
  .panel {
    position: absolute;
    left: 8px;
    bottom: 8px;
    z-index: 20;
    width: calc(var(--rail-w) + var(--sidebar-w) - 16px);
    background: var(--wash, none) var(--bg-app);
    border: 1px solid var(--line-soft);
    border-radius: var(--r-8);
    /* La liste défile derrière le panneau : rien ne doit dépasser en dessous. */
    box-shadow:
      0 5px var(--bg-app),
      0 9px var(--bg-app);
  }
  @media (max-width: 1100px) {
    .panel {
      width: calc(var(--rail-w) + min(var(--sidebar-w), 240px) - 16px);
    }
  }
  .bar {
    height: 56px;
    display: flex;
    align-items: center;
    padding: 0 11px 0 8px;
    gap: 4px;
  }
  .invoice {
    display: inline-block;
    vertical-align: -2px;
    color: var(--status-online);
  }
  .me {
    position: relative;
    isolation: isolate;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 42px;
    padding: 0 4px;
    margin-left: -4px;
    border-radius: var(--r-8);
    text-align: left;
  }
  .me:hover {
    background: var(--bg-hover);
  }
  .names {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .line1 {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .ghost-mark {
    flex: none;
    color: var(--interactive-normal);
  }
  .name {
    font-size: var(--fs-14);
    font-weight: 600;
    line-height: calc(18px * var(--font-scale));
    color: var(--text-normal);
  }
  .sub {
    position: relative;
    font-size: var(--fs-12);
    line-height: calc(14px * var(--font-scale));
    color: var(--interactive-normal);
    height: calc(14px * var(--font-scale));
  }
  .sub .b {
    display: none;
  }
  .me:hover .sub .a {
    display: none;
  }
  .me:hover .sub .b {
    display: inline;
  }
  .actions {
    display: flex;
    align-items: center;
    flex: none;
  }
  .group {
    display: flex;
    align-items: center;
    border-radius: var(--r-8);
  }
  .group:hover {
    background: var(--bg-hover);
  }
  .btn {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .btn:hover {
    color: var(--interactive-hover);
  }
  .single:hover {
    background: var(--bg-hover);
  }
  .chev {
    width: 18px;
    height: 32px;
    margin-right: 7px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--interactive-normal);
    border-radius: var(--r-8);
  }
  .chev:hover {
    color: var(--interactive-hover);
  }
  .group.on .btn {
    color: var(--danger);
  }
  .group.on {
    background: rgba(242, 63, 67, 0.12);
  }
</style>
