<!-- Ma carte, en bas de l'accueil : avatar débordant, nom et statut (ouvrent mon profil), cloche des notifications. -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import StyledName from "../../decor/StyledName.svelte";
  import Nameplate from "../../decor/Nameplate.svelte";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { statusLabel } from "../../util/status";
  import { Bell, ChevronDown, Ghost, MicOff, HeadphoneOff } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  import MyProfile from "./MyProfile.svelte";
  import Inbox from "./Inbox.svelte";

  const me = $derived(core.me!);
  const waiting = $derived(core.dms.some((d) => d.mentionCount > 0 && !d.isRequest) || core.servers.some((s) => s.mentionCount > 0) || Object.values(core.users).some((u) => u.relationship === "pending_in"));
</script>

<div class="wrap">
  <section class="card" aria-label="Zone utilisateur">
    <button type="button" class="me" aria-label="Mon profil" onclick={() => ui.openModal(MyProfile, {})}>
      <span class="plate"><Nameplate decor={me.style} height={55} /></span>
      <span class="av"><Avatar src={avatarOf(me)} decor={me.style} size={60} status={me.status === "invisible" ? "offline" : me.status} alt="" /></span>
      <span class="txt">
        <span class="name">
          <span class="ellipsis"><StyledName name={me.displayName} decor={me.style} /></span>
          {#if core.settings?.ghostMode}<Ghost size={16} />{/if}
          {#if ui.deafened}<span class="off"><HeadphoneOff size={16} /></span>{:else if ui.micMuted}<span class="off"><MicOff size={16} /></span>{/if}
          <ChevronDown size={16} />
        </span>
        <span class="sub">
          {#if me.customStatus?.emoji}<EmojiGlyph emoji={me.customStatus.emoji} size={14} />{/if}
          <span class="ellipsis">{me.customStatus?.text || statusLabel(me.status)}</span>
        </span>
      </span>
    </button>
    <button type="button" class="bell" aria-label={waiting ? "Notifications, du nouveau" : "Notifications"} onclick={() => ui.openModal(Inbox, {})}>
      <Bell size={24} />{#if waiting}<span class="dot"></span>{/if}
    </button>
  </section>
</div>

<style>
  .wrap {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 3;
    padding: 20px 16px var(--safe-b) 16px;
    /* La liste s'éteint derrière la carte. */
    background: linear-gradient(to bottom, transparent, var(--bg-app) 20px);
    pointer-events: none;
  }
  .card {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    height: 56px;
    margin-bottom: max(0px, 8px - var(--safe-b));
    border: 1px solid #202024;
    border-radius: 20px;
    background: var(--m-sheet);
    pointer-events: auto;
  }
  .plate {
    position: absolute;
    inset: 0 52px 0 0; /* la cloche reste lisible */
    z-index: -1;
    border-radius: 19px 0 0 19px;
    -webkit-mask-image: linear-gradient(90deg, #000 70%, transparent);
    mask-image: linear-gradient(90deg, #000 70%, transparent);
    overflow: hidden;
  }
  .me {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    height: 100%;
    padding-left: 71px;
    text-align: left;
  }
  .av {
    position: absolute;
    left: -1px;
    top: -4px;
    border: 1px solid #202024;
    border-radius: 50%;
    background: var(--m-sheet);
  }
  .txt {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .name :global(svg) {
    flex: none;
  }
  .off {
    display: flex;
    color: var(--danger);
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .bell {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 56px;
    height: 54px;
    color: var(--interactive-normal);
  }
  .dot {
    position: absolute;
    right: 16px;
    top: 14px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    border: 2px solid var(--m-sheet);
    background: var(--danger);
    box-sizing: content-box;
    margin: -2px;
  }
</style>
