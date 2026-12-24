<!-- Mon menu de profil (capture 3) : carte + statut (sous-menu avec durées) + statut perso + identifiant. -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import { themeStyle } from "./theme";
  import ProfileEffect from "../../decor/ProfileEffect.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import UserTag from "../user/UserTag.svelte";
  import { openProfileEditor } from "../../open";
  import { core } from "../../state/core.svelte";
  import { ui, type MenuItem } from "../../state/ui.svelte";
  import { statusLabel, rememberStatusExpiry } from "../../util/status";
  import { copyText } from "../../util/clipboard";
  import type { Status } from "../../api/types";
  import { Pencil, ChevronRight, IdCard, Smile, X } from "../../icons";
  import ProfileHeader from "./ProfileHeader.svelte";
  import StatusDot from "../ui/StatusDot.svelte";
  import Button from "../ui/Button.svelte";
  import CustomStatusModal from "./CustomStatusModal.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";

  let { onclose }: { onclose: () => void } = $props();
  const me = $derived(core.me!);

  function setStatus(s: Status, minutes: number | null = null) {
    core.backend.setStatus({ status: s });
    rememberStatusExpiry(minutes ? Date.now() + minutes * 60_000 : null);
    onclose();
  }

  const durations = (s: Status): MenuItem[] => [
    { label: "Pendant 15 minutes", onclick: () => setStatus(s, 15) },
    { label: "Pendant 1 heure", onclick: () => setStatus(s, 60) },
    { label: "Pendant 8 heures", onclick: () => setStatus(s, 480) },
    { label: "Pendant 24 heures", onclick: () => setStatus(s, 1440) },
    { label: "Pendant 3 jours", onclick: () => setStatus(s, 4320) },
    { label: "Pour toujours", onclick: () => setStatus(s) },
  ];

  function statusMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ui.contextMenu = {
      x: r.right + 8,
      y: r.top - 8,
      label: "Choisir un statut",
      items: [
        { label: "En ligne", status: "online", onclick: () => setStatus("online") },
        { kind: "separator" },
        { label: "Inactif", status: "idle", submenu: durations("idle") },
        { label: "Ne pas déranger", status: "dnd", hint: "Tu ne recevras aucune notification sur le bureau.", submenu: durations("dnd") },
        { label: "Invisible", status: "invisible", hint: "Tu apparaîtras hors ligne, mais tu auras accès à toutes les fonctionnalités.", submenu: durations("invisible") },
      ],
    };
  }

</script>

<div class="card" class:themed={!!me.style.theme} style="--card-bg:var(--bg-elevated);{themeStyle(me.style.theme)}">
  <ProfileEffect decor={me.style} />
  <ProfileHeader seed={me.username} avatar={avatarOf(me)} banner={me.banner?.url} bannerColor={me.bannerColor ?? me.style.theme?.[0]} status={me.status === "invisible" ? "offline" : me.status} customStatus={me.customStatus} decor={me.style} />
  <div class="body">
    <h2 class="name selectable"><StyledName name={me.displayName} decor={me.style} play="always" /></h2>
    <p class="user selectable"><UserTag username={me.username} tag={me.tag} copy />{#if me.pronouns}{" · " + me.pronouns}{/if}</p>
    <div class="edit">
      <Button full size="sm" onclick={() => { onclose(); openProfileEditor(); }}>
        <Pencil size={16} /> Modifier le profil
      </Button>
    </div>

    <div class="group">
      <button class="row" type="button" onclick={statusMenu} aria-haspopup="menu">
        <StatusDot status={me.status} size={12} />
        <span class="label">{statusLabel(me.status)}</span>
        <ChevronRight size={18} />
      </button>
      <div class="line"></div>
      <div class="row custom">
        <button class="grow" type="button" onclick={() => { onclose(); ui.openModal(CustomStatusModal, {}); }}>
          {#if me.customStatus?.emoji}<EmojiGlyph emoji={me.customStatus.emoji} size={18} />{:else}<Smile size={18} />{/if}
          <span class="label ellipsis">{me.customStatus?.text ? me.customStatus.text : "Définir un statut personnalisé"}</span>
        </button>
        {#if me.customStatus}
          <button class="clear" type="button" aria-label="Effacer le statut personnalisé" onclick={() => core.backend.setCustomStatus({ customStatus: null })}><X size={16} /></button>
        {/if}
      </div>
    </div>

    <div class="group">
      <button class="row" type="button" onclick={() => { copyText(me.userId); ui.toast("success", "Identifiant copié."); onclose(); }}>
        <IdCard size={18} />
        <span class="label">Copier l'identifiant de l'utilisateur</span>
      </button>
    </div>
  </div>
</div>

<style>
  .card {
    position: relative;
    isolation: isolate;
    width: 300px;
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    box-shadow: var(--shadow-high);
    overflow: hidden;
  }
  .body {
    position: relative;
    z-index: 1;
    padding: 0 16px 16px;
  }
  .name {
    font-size: var(--fs-20);
    font-weight: 700;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-strong);
  }
  .user {
    font-size: var(--fs-14);
    color: var(--text-normal);
    margin-top: 2px;
  }
  .edit {
    margin: 12px 0;
  }
  .group {
    background: var(--bg-menu-hover);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    padding: 4px;
    margin-top: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 40px;
    padding: 0 8px;
    border-radius: var(--r-4);
    color: var(--interactive-normal);
    font-size: var(--fs-14);
    font-weight: 500;
    text-align: left;
  }
  button.row:hover,
  .custom:hover {
    background: var(--bg-tab-selected);
    color: var(--text-strong);
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    color: inherit;
  }
  .label {
    flex: 1;
    min-width: 0;
    color: var(--text-normal);
  }
  .clear {
    display: flex;
    color: var(--interactive-normal);
  }
  .clear:hover {
    color: var(--interactive-hover);
  }
  .line {
    height: 1px;
    background: var(--line-menu);
    margin: 4px 8px;
  }
</style>
