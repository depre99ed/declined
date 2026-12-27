<!-- Mon profil (on touche sa carte) : statut, modification, amis, code d'invitation ; Boutique et Paramètres en bas. -->
<script lang="ts">
  import { avatarOf, colorFor } from "../../util/avatar";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { openProfileEditor, openUserSettings } from "../../open";
  import { askGhost, setGhost } from "../../privacy/actions";
  import { ghost } from "../../state/ghost.svelte";
  import { copyText } from "../../util/clipboard";
  import { statusLabel } from "../../util/status";
  import { statusItems } from "../profile/statusItems";
  import { themeStyle } from "../profile/theme";
  import { worn } from "../../decor/style.svelte";
  import { ChevronDown, ChevronRight, CirclePlus, Ghost, IdCard, KeyRound, Lock, Pencil, Settings, ShieldCheck, Smile, Store, Users, X } from "../../icons";
  import DecorImage from "../../decor/DecorImage.svelte";
  import ProfileEffect from "../../decor/ProfileEffect.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import CustomStatusModal from "../profile/CustomStatusModal.svelte";
  import FriendInviteModal from "../verify/FriendInviteModal.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import NumberBadge from "../ui/NumberBadge.svelte";
  import StatusDot from "../ui/StatusDot.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import UserTag from "../user/UserTag.svelte";
  import Page from "./Page.svelte";

  let { onclose }: { onclose: () => void } = $props();
  const me = $derived(core.me!);
  const art = $derived(worn(me.style, "banner"));
  const friends = $derived(core.friends().length);
  const pending = $derived(Object.values(core.users).filter((u) => u.relationship === "pending_in").length);
  const mentions = $derived(core.dms.reduce((n, d) => n + (d.isRequest ? 0 : d.mentionCount), 0) + core.servers.reduce((n, s) => n + s.mentionCount, 0));
  let shown = $state(0); // remet l'interrupteur en place après un refus

  function status() {
    ui.contextMenu = {
      x: 0,
      y: 0,
      label: "Changer le statut en ligne",
      items: [
        ...statusItems(() => {})
          .filter((i) => i.kind !== "separator")
          .map((i) => ("status" in i ? { ...i, radio: true, checked: me.status === i.status } : i)),
        { kind: "separator" },
        { label: "Définir un statut personnalisé", icon: Smile, onclick: () => void ui.openModal(CustomStatusModal, {}) },
      ],
    };
  }
  function go(view: "friends" | "shop") {
    onclose();
    if (view === "friends") nav.friendsTab = pending ? "pending" : "all";
    nav.go({ view });
  }
</script>

<Page title="Mon profil" bar={false} up {onclose}>
  <div class="all" style="--card-bg:var(--bg-chat);{themeStyle(me.style.theme)}">
    <div class="scroll body">
      <div class="banner" style:background={me.bannerColor ?? me.style.theme?.[0] ?? colorFor(me.username)}>
        {#if art}<DecorImage decor={art} width={600} play="always" fit="cover" />{:else if me.banner}<img src={me.banner.url} alt="" />{/if}
      </div>
      <ProfileEffect decor={me.style} />
      <button type="button" class="x" aria-label="Fermer" onclick={onclose}><X size={20} />{#if mentions}<NumberBadge count={mentions} />{/if}</button>
      <div class="top">
        <button type="button" class="av" aria-label="Changer le statut en ligne" onclick={status}><Avatar src={avatarOf(me)} decor={me.style} play="always" size={80} status={me.status === "invisible" ? "offline" : me.status} alt="" /></button>
        <button type="button" class="bubble" onclick={() => ui.openModal(CustomStatusModal, {})}>
          {#if me.customStatus?.emoji}<EmojiGlyph emoji={me.customStatus.emoji} size={20} />{:else if !me.customStatus?.text}<CirclePlus size={18} />{/if}
          <span class={{ ask: !me.customStatus?.text }}>{me.customStatus?.text || "Qu'est-ce qui se passe ?"}</span>
        </button>
      </div>
      <button type="button" class="name" onclick={status}><span class="ellipsis"><StyledName name={me.displayName} decor={me.style} play="always" /></span><ChevronDown size={20} /></button>
      <p class="user"><UserTag username={me.username} tag={me.tag} copy />{#if me.pronouns}<span>· {me.pronouns}</span>{/if}</p>
      <button type="button" class="edit" onclick={() => openProfileEditor()}><Pencil size={18} />Modifier le profil</button>

      {#if me.bio}
        <section class="m-group bio"><h3>À propos de moi</h3><Markdown content={me.bio} /></section>
      {/if}
      <section class="m-group">
        <button type="button" class="m-row" onclick={status}><span class="lead"><StatusDot status={me.status} size={16} /></span>{statusLabel(me.status)}<span class="chev"><ChevronRight size={24} /></span></button>
        <div class="m-row"><Ghost size={24} /><span class="grow">Mode fantôme<span class="hint" aria-live="polite">{ghost.busy ? "Changement en cours, le réseau se refait…" : "Tout passe par Tor et par ton relais."}</span></span>
          {#key `${shown}${ghost.busy}`}<Toggle label="Mode fantôme" disabled={ghost.busy} checked={!!core.settings?.ghostMode} onchange={async (v) => void ((await (v ? askGhost() : setGhost(false))) || shown++)} />{/key}
        </div>
      </section>
      <section class="m-group">
        <button type="button" class="m-row" onclick={() => go("friends")}><Users size={24} />Amis<span class="end">{#if pending}<NumberBadge count={pending} />{/if}{friends}<ChevronRight size={24} /></span></button>
        <button type="button" class="m-row" onclick={() => ui.openModal(FriendInviteModal, {})}><KeyRound size={24} />Mon code d'invitation<span class="chev"><ChevronRight size={24} /></span></button>
      </section>
      <section class="m-group">
        <button type="button" class="m-row" onclick={() => openUserSettings("security")}><ShieldCheck size={24} />Sécurité de cet appareil<span class="chev"><ChevronRight size={24} /></span></button>
        <button type="button" class="m-row" onclick={() => void copyText(me.userId).then((ok) => ok && ui.toast("success", "Identifiant copié."))}><IdCard size={24} />Copier mon identifiant</button>
      </section>
    </div>
    <nav aria-label="Raccourcis">
      <button type="button" onclick={() => go("friends")}><Users size={24} />Amis</button>
      <button type="button" onclick={() => go("shop")}><Store size={24} />Boutique</button>
      <button type="button" onclick={() => core.backend.lock()}><Lock size={24} />Verrouiller</button>
      <button type="button" onclick={() => openUserSettings()}><Settings size={24} />Paramètres</button>
    </nav>
  </div>
</Page>

<style>
  .all {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .body {
    position: relative;
    isolation: isolate;
    flex: 1;
    padding: calc(var(--safe-t) + 4px) 16px calc(100px + var(--safe-b));
    --m-card: #131313;
  }
  :global([data-theme="dark"]) .body {
    --m-card: #2b2d31;
  }
  .banner {
    position: absolute;
    z-index: -1;
    inset: 0 0 auto;
    height: calc(var(--safe-t) + 92px);
    overflow: hidden;
  }
  .banner img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .x {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 7px;
    border-radius: var(--r-8);
    background: rgba(20, 20, 22, 0.8);
    color: var(--white);
  }
  .x::after {
    content: "";
    position: absolute;
    inset: -6px;
  }
  .top {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: flex-end;
    gap: 10px;
    margin-top: 16px;
  }
  .av {
    flex: none;
    padding: 4px;
    margin: -4px;
    border-radius: 50%;
    background: var(--bg-chat);
  }
  .bubble {
    position: relative;
    flex: 0 1 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 44px;
    margin: 32px 0 -8px;
    padding: 10px 12px;
    border: 1px solid var(--m-tile-line);
    border-radius: 16px;
    background: var(--m-card);
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
    text-align: left;
    overflow-wrap: anywhere;
  }
  .bubble > :global(svg) {
    flex: none;
  }
  .bubble::before,
  .bubble::after {
    content: "";
    position: absolute;
    border: 1px solid var(--m-tile-line);
    border-radius: 50%;
    background: var(--m-card);
  }
  .bubble::before {
    left: -1px;
    top: -18px;
    width: 12px;
    height: 12px;
  }
  .bubble::after {
    left: 12px;
    top: -10px;
    width: 20px;
    height: 20px;
    clip-path: inset(0 0 10px);
  }
  .ask {
    font-style: italic;
    color: var(--interactive-normal);
  }
  .name {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    min-height: 44px;
    margin-top: 28px;
    font-size: var(--fs-24);
    font-weight: 700;
    line-height: calc(30px * var(--font-scale));
    color: var(--text-strong);
  }
  .name > :global(svg) {
    flex: none;
    color: var(--interactive-normal);
  }
  .user {
    position: relative;
    z-index: 1;
    display: flex;
    gap: 6px;
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .edit {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 100%;
    height: 44px;
    margin: 24px 0 16px;
    border-radius: var(--r-8);
    background: var(--accent);
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--white);
  }
  .edit:active {
    background: var(--accent-active);
  }
  section {
    position: relative;
    z-index: 1;
    margin-top: 16px;
  }
  .bio {
    padding: 12px 16px 16px;
    font-size: var(--fs-14);
  }
  .bio h3 {
    margin-bottom: 6px;
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--interactive-normal);
  }
  .lead {
    display: flex;
    justify-content: center;
    width: 24px;
  }
  .grow {
    flex: 1;
  }
  .hint {
    display: block;
    font-size: var(--fs-12);
    font-weight: 400;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .end {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
    color: var(--interactive-normal);
  }
  nav {
    position: absolute;
    left: 20px;
    right: 20px;
    bottom: calc(var(--safe-b) + 5px);
    z-index: 2;
    display: flex;
    justify-content: space-around;
    height: 70px;
    padding: 0 8px;
    border: 1px solid #222225;
    border-radius: 24px;
    background: #0c0c0d;
  }
  :global([data-theme="dark"]) nav {
    border-color: #3a3c42;
    background: #232428;
  }
  nav button {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    font-size: var(--fs-12);
    font-weight: 500;
    line-height: calc(16px * var(--font-scale));
    color: var(--text-normal);
  }
  nav button:active {
    color: var(--white);
  }
</style>
