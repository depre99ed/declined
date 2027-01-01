<!-- Panneau de profil d'un MP (340 px, capture 15). -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import { themeStyle } from "./theme";
  import ProfileEffect from "../../decor/ProfileEffect.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import HomonymNotice from "../user/HomonymNotice.svelte";
  import UserTag from "../user/UserTag.svelte";
  import type { User } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { Ellipsis, ShieldCheck, TriangleAlert, Images } from "../../icons";
  import AlbumModal from "../chat/AlbumModal.svelte";
  import { nav } from "../../state/nav.svelte";
  import ProfileHeader from "./ProfileHeader.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import Button from "../ui/Button.svelte";
  import ProfileModal from "./ProfileModal.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import { userMenuItems } from "../../menus";

  let { user }: { user: User } = $props();
  let note = $state("");
  // La fiche change à chaque signe de présence : seule une note vraiment différente remplace ce qui est tapé.
  const saved = $derived(user.note);
  $effect(() => {
    note = saved;
  });
  function saveNote() {
    if (note !== user.note) core.backend.setUserNote({ userId: user.userId, note });
  }
</script>

<aside class="panel scroll-thin" aria-label="Profil de {user.displayName}" class:themed={!!user.style.theme} style="--card-bg:var(--bg-modal);{themeStyle(user.style.theme)}" data-decor-hover>
  <ProfileEffect decor={user.style} play="intro" />
  <ProfileHeader seed={user.username} avatar={avatarOf(user)} banner={user.banner?.url} bannerColor={user.bannerColor ?? user.style.theme?.[0]} decor={user.style} play="hover" status={user.status} customStatus={user.customStatus} bannerH={120}>
    {#snippet actions()}
      <button type="button" aria-label="Plus" use:tooltip={{ text: "Plus", side: "bottom" }} onclick={(e) => ui.openContextMenu(e, userMenuItems(user.userId), "Plus")}><Ellipsis size={18} /></button>
    {/snippet}
  </ProfileHeader>
  <div class="body">
    <h2 class="name selectable"><StyledName name={user.displayName} decor={user.style} /><SecurityBadges {user} size={16} /></h2>
    <p class="user selectable"><UserTag username={user.username} tag={user.tag} copy />{#if user.pronouns}{" · " + user.pronouns}{/if}</p>

    {#if user.homonym}<section><HomonymNotice {user} /></section>{/if}
    {#if user.bio}
      <div class="bio selectable"><Markdown content={user.bio} /></div>
    {/if}

    <section class="sec">
      <h3>Sécurité</h3>
      {#if user.keyChanged}
        <p class="bad">Clé changée : revérifie les mots avant de continuer.</p>
      {:else if user.verified}
        <p class="ok"><ShieldCheck size={14} /> Vérifié par mots de vérification</p>
      {:else}
        <p><TriangleAlert size={14} /> Non vérifié : vous n'avez jamais comparé les mots</p>
      {/if}
      <Button size="sm" variant="secondary" onclick={() => ui.openModal(VerifyModal, { mode: "reverify", userId: user.userId })}>Comparer les mots</Button>
    </section>

    {#if nav.channelId && core.dm(nav.channelId)}
      <section>
        <Button full size="sm" variant="secondary" onclick={() => ui.openModal(AlbumModal, { channelId: nav.channelId, serverId: null })}><Images size={16} /> Album de la conversation</Button>
      </section>
    {/if}

    <section>
      <h3><label for="dmnote-{user.userId}">Note</label></h3>
      <textarea id="dmnote-{user.userId}" class="note" bind:value={note} onblur={saveNote} placeholder="Clique pour ajouter une note (visible uniquement par toi)" maxlength="256" rows="2"></textarea>
    </section>
  </div>
  <div class="foot">
    <Button full variant="secondary" onclick={() => ui.openModal(ProfileModal, { userId: user.userId })}>Voir le profil complet</Button>
  </div>
</aside>

<style>
  .panel {
    position: relative;
    isolation: isolate;
    width: var(--profile-panel-w);
    display: flex;
    flex-direction: column;
    background: var(--bg-modal);
    border-left: 1px solid var(--line);
  }
  /* Fenêtre basse (appel au-dessus) : le panneau défile, il ne s'écrase pas. */
  .panel > :global(*) {
    flex-shrink: 0;
  }
  .body {
    position: relative;
    z-index: 1;
    flex: 1 0 auto;
    padding: 0 16px 16px;
  }
  .name {
    display: flex;
    align-items: center;
    font-size: var(--fs-20);
    font-weight: 700;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-strong);
  }
  .user {
    margin-top: 2px;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .bio {
    margin-top: 16px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
  .bio :global(.md) {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
  section {
    margin-top: 16px;
  }
  h3 {
    font-size: var(--fs-12);
    font-weight: 600;
    color: var(--text-strong);
    margin-bottom: 6px;
  }
  section p {
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .sec p {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 8px;
  }
  .ok {
    color: var(--text-muted) !important;
  }
  .bad {
    color: var(--danger-text) !important;
  }
  .note {
    width: 100%;
    resize: none;
    border: 1px solid transparent;
    border-radius: var(--r-4);
    background: transparent;
    font-size: var(--fs-14);
    padding: 4px;
    margin-left: -4px;
  }
  .note:focus {
    background: var(--bg-input);
    border-color: var(--line-input);
    outline: none;
  }
  .note::placeholder {
    color: var(--text-placeholder);
  }
  .foot {
    position: sticky;
    z-index: 1;
    bottom: 0;
    padding: 16px;
    background: var(--bg-modal);
  }
</style>
