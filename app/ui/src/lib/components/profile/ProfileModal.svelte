<!-- Profil complet : bannière, actions, onglets À propos / Amis en commun / Serveurs en commun, note privée. -->
<script lang="ts">
  import { themeStyle } from "./theme";
  import ProfileEffect from "../../decor/ProfileEffect.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import HomonymNotice from "../user/HomonymNotice.svelte";
  import UserTag from "../user/UserTag.svelte";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { trapFocus } from "../../actions/trapFocus";
  import { pushLayer } from "../../state/layers";
  import { MessageCircle, Ellipsis, X, ShieldCheck, TriangleAlert } from "../../icons";
  import ProfileHeader from "./ProfileHeader.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import Button from "../ui/Button.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import { userMenuItems } from "../../menus";

  import { vp } from "../../state/viewport.svelte";
  import UserSheet from "../mobile/UserSheet.svelte";

  let { userId, serverId = null, focusNote = false, onclose }: { userId: string; serverId?: string | null; focusNote?: boolean; onclose: () => void } = $props();
  const isMe = $derived(core.isMe(userId));
  const user = $derived(core.user(userId));
  const me = $derived(core.me!);
  const name = $derived(core.displayName(userId));
  const own = $derived(serverId ? core.member(serverId, userId) : undefined);
  const theme = $derived(core.asPersona(userId, serverId) ? undefined : (own?.theme ?? (isMe ? me.style : user?.style)?.theme));
  const banner = $derived(own?.banner?.url ?? (isMe ? me : user)?.banner?.url);
  const bio = $derived(own?.bio ?? (isMe ? me : user)?.bio);
  $effect(() => (vp.mobile ? undefined : pushLayer(() => onclose())));
  let note = $state(core.user(userId)?.note ?? "");
  let noteEl = $state<HTMLTextAreaElement>();

  $effect(() => {
    if (focusNote) noteEl?.focus();
  });

  function saveNote() {
    if (user && note !== user.note) core.backend.setUserNote({ userId, note });
  }
</script>

{#if vp.mobile}
  <UserSheet {userId} {serverId} {focusNote} {onclose} />
{:else}
<div class="layer">
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="overlay" onclick={onclose}></div>
  <div class="card" role="dialog" aria-modal="true" aria-label="Profil de {name}" use:trapFocus class:themed={!!theme} style="--card-bg:var(--bg-modal);{themeStyle(theme)}">
    <ProfileEffect decor={isMe ? me.style : user?.style} />
    {#if isMe}
      <ProfileHeader seed={me.username} avatar={core.avatarUrl(userId, serverId)} {banner} bannerColor={me.bannerColor ?? theme?.[0]} decor={me.style} status={core.status(userId)} customStatus={me.customStatus} bannerH={210} avatarSize={120} />
    {:else if user}
      <ProfileHeader seed={user.username} avatar={core.avatarUrl(userId, serverId)} {banner} bannerColor={user.bannerColor ?? theme?.[0]} decor={user.style} status={user.status} customStatus={user.customStatus} bannerH={210} avatarSize={120} />
    {/if}
    <button class="close" type="button" aria-label="Fermer" onclick={onclose}><X size={20} /></button>
    <div class="top">
      <div>
        <h2 class="name selectable"><StyledName {name} decor={isMe ? me.style : user?.style} play="always" />{#if user}<SecurityBadges {user} size={18} />{/if}</h2>
        <p class="user selectable"><UserTag username={isMe ? me.username : user?.username} tag={isMe ? me.tag : user?.tag} copy />{#if (isMe ? me.pronouns : user?.pronouns)}{" · " + (isMe ? me.pronouns : user?.pronouns)}{/if}</p>
      </div>
      {#if !isMe && user}
        <div class="actions">
          {#if user.relationship !== "blocked"}
            <Button
              size="sm"
              onclick={() => {
                onclose();
                nav.openDmWith(userId, serverId);
              }}><MessageCircle size={16} /> Envoyer un message</Button
            >
          {/if}
          <button class="more" type="button" aria-label="Plus" onclick={(e) => ui.openContextMenu(e, userMenuItems(userId, { serverId }), "Plus")}><Ellipsis size={20} /></button>
        </div>
      {/if}
    </div>
    <div class="content scroll">
        {#if user?.homonym}<section><HomonymNotice {user} /></section>{/if}
        {#if bio}
          <section class="selectable"><Markdown content={bio} /></section>
        {/if}
        {#if user && !isMe}
          <section>
            <h3>Sécurité</h3>
            {#if user.verified}
              <p class="sec"><ShieldCheck size={16} /> Identité vérifiée : vous avez comparé les mots.</p>
            {:else}
              <p class="sec"><TriangleAlert size={16} /> {user.keyChanged ? "Clé changée : vérification requise." : "Identité non vérifiée : vous n'avez jamais comparé les mots."}</p>
            {/if}
            <Button size="sm" variant="secondary" onclick={() => ui.openModal(VerifyModal, { mode: "reverify", userId })}>Comparer les mots de vérification</Button>
          </section>
          <section>
            <h3><label for="note-{userId}">Note</label></h3>
            <textarea id="note-{userId}" bind:this={noteEl} bind:value={note} onblur={saveNote} placeholder="Clique pour ajouter une note (visible uniquement par toi)" maxlength="256" rows="2"></textarea>
          </section>
        {/if}
    </div>
  </div>
</div>
{/if}

<style>
  .layer {
    position: fixed;
    inset: 0;
    z-index: 200;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .overlay {
    position: absolute;
    inset: 0;
    background: var(--bg-overlay);
  }
  .card {
    position: relative;
    width: 600px;
    max-height: calc(100vh - 64px);
    display: flex;
    flex-direction: column;
    background: var(--bg-modal);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-12);
    box-shadow: var(--shadow-high);
    overflow: hidden;
    animation: pop var(--t-mid) var(--ease);
  }
  .close {
    position: absolute;
    z-index: 2;
    top: 12px;
    right: 12px;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.55);
    color: var(--white);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .top,
  .content {
    position: relative;
    z-index: 1;
  }
  .top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    padding: 0 24px;
  }
  .name {
    display: flex;
    align-items: center;
    font-size: var(--fs-24);
    font-weight: 700;
    line-height: calc(30px * var(--font-scale));
    color: var(--text-strong);
  }
  .user {
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .more {
    width: 32px;
    height: 32px;
    border-radius: var(--r-8);
    background: var(--bg-button-secondary);
    color: var(--text-normal);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .content {
    padding: 16px 24px 24px;
    min-height: 160px;
  }
  section {
    margin-bottom: 16px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
  h3 {
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-strong);
    margin-bottom: 6px;
  }
  .sec {
    display: flex;
    gap: 6px;
    align-items: center;
    margin-bottom: 8px;
    color: var(--text-muted);
  }
  textarea {
    width: 100%;
    resize: none;
    border: 1px solid transparent;
    border-radius: var(--r-4);
    background: transparent;
    font-size: var(--fs-14);
    padding: 4px;
    margin-left: -4px;
  }
  textarea:focus {
    background: var(--bg-input);
    border-color: var(--line-input);
    outline: none;
  }
  textarea::placeholder {
    color: var(--text-placeholder);
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
</style>
