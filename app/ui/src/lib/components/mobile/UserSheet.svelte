<!-- Profil d'une personne sur téléphone : une feuille haute, avec écrire, appeler, ses rôles, la sécurité et ma note. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { call } from "../../call/call.svelte";
  import { userMenuItems } from "../../menus";
  import { openMemberRoles, openProfileEditor } from "../../open";
  import { shortDate } from "../../util/format";
  import { themeStyle } from "../profile/theme";
  import { ChevronRight, Ellipsis, MessageCircle, Pencil, Phone, ShieldAlert, ShieldCheck, UserPlus, Video } from "../../icons";
  import ProfileEffect from "../../decor/ProfileEffect.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import ProfileHeader from "../profile/ProfileHeader.svelte";
  import HomonymNotice from "../user/HomonymNotice.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import UserTag from "../user/UserTag.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import Sheet from "./Sheet.svelte";

  let { userId, serverId = null, focusNote = false, onclose }: { userId: string; serverId?: string | null; focusNote?: boolean; onclose: () => void } = $props();
  const isMe = $derived(core.isMe(userId));
  const user = $derived(core.user(userId));
  const me = $derived(core.me!);
  const who = $derived(isMe ? me : user);
  const name = $derived(core.displayName(userId, serverId));
  const own = $derived(serverId ? core.member(serverId, userId) : undefined);
  const theme = $derived(core.asPersona(userId, serverId) ? undefined : (own?.theme ?? who?.style?.theme));
  const banner = $derived(own?.banner?.url ?? who?.banner?.url);
  const bio = $derived(own?.bio ?? who?.bio);
  const roles = $derived(serverId ? core.memberRoles(serverId, userId).filter((r) => r.name !== "@everyone") : []);
  const friend = $derived(user?.relationship === "friend");
  const silent = $derived(user?.relationship === "blocked" || !!user?.keyChanged);

  let note = $state(core.user(userId)?.note ?? "");
  let noteEl = $state<HTMLTextAreaElement>();
  $effect(() => {
    if (focusNote) noteEl?.focus();
  });
  function saveNote() {
    if (user && note !== user.note) core.backend.setUserNote({ userId, note });
  }
  async function write() {
    const [u, s] = [userId, serverId];
    ui.reset();
    await nav.openDmWith(u, s);
  }
  async function ring(video: boolean) {
    const [u, s] = [userId, serverId];
    ui.reset();
    const dm = await core.backend.openDm({ userId: u, serverId: s });
    if (!core.dm(dm.id)) core.dms.unshift(dm);
    call.startDm(dm.id, video);
  }
  const more = (e: MouseEvent) => ui.openContextMenu(e, userMenuItems(userId, { serverId }).slice(1), name, { title: name, image: core.avatarUrl(userId, serverId), round: true });
</script>

<Sheet label="Profil de {name}" tall {onclose}>
  <div class={["card scroll", { themed: !!theme }]} style="--card-bg:var(--m-sheet);{themeStyle(theme)}">
    <ProfileEffect decor={who?.style} />
    {#if who}
      <ProfileHeader seed={who.username} avatar={core.avatarUrl(userId, serverId)} {banner} bannerColor={who.bannerColor ?? theme?.[0]} decor={who.style} status={core.status(userId)} customStatus={who.customStatus} bannerH={120}>
        {#snippet actions()}{#if !isMe}<button type="button" aria-label="Plus" onclick={more}><Ellipsis size={20} /></button>{/if}{/snippet}
      </ProfileHeader>
    {/if}
    <div class="in">
      <h2><StyledName {name} decor={who?.style} play="always" />{#if user}<SecurityBadges {user} size={18} />{/if}</h2>
      <p class="user"><UserTag username={who?.username} tag={who?.tag} copy />{#if who?.pronouns}{" · " + who.pronouns}{/if}</p>
      <div class="acts">
        {#if isMe}
          <button type="button" class="main" onclick={() => (onclose(), openProfileEditor())}><Pencil size={18} />Modifier le profil</button>
        {:else if user && !silent}
          <button type="button" class="main" onclick={write}><MessageCircle size={20} />Message</button>
          {#if friend}
            <button type="button" aria-label="Appel vocal" onclick={() => ring(false)}><Phone size={20} /></button>
            <button type="button" aria-label="Appel vidéo" onclick={() => ring(true)}><Video size={20} /></button>
          {:else if user.relationship === "pending_in"}
            <button type="button" aria-label="Accepter la demande d'ami" onclick={() => ui.openModal(VerifyModal, { mode: "accept", userId })}><UserPlus size={20} /></button>
          {/if}
        {/if}
      </div>
      {#if user?.homonym}<HomonymNotice {user} />{/if}
      {#if user?.keyChanged}
        <button type="button" class="alarm" onclick={() => ui.openModal(VerifyModal, { mode: "reverify", userId })}><ShieldAlert size={24} /><span>La clé de sécurité a changé. Compare de nouveaux mots avant d'écrire.</span></button>
      {/if}
      {#if bio}
        <section class="m-group pad"><h3>À propos</h3><div class="native-select"><Markdown content={bio} /></div></section>
      {/if}
      {#if roles.length}
        <section class="m-group pad">
          <h3>Rôles</h3>
          <div class="roles">
            {#each roles as r (r.id)}<span class="role"><span class="rdot" style:background={r.color ?? "var(--status-offline)"}></span>{r.name}</span>{/each}
          </div>
        </section>
      {/if}
      {#if serverId && core.can(serverId, "MANAGE_ROLES")}
        <section class="m-group"><button type="button" class="m-row" onclick={() => openMemberRoles(serverId!, userId)}>Gérer ses rôles<span class="chev"><ChevronRight size={24} /></span></button></section>
      {/if}
      {#if user}
        <section class="m-group">
          <button type="button" class="m-row" onclick={() => ui.openModal(VerifyModal, { mode: "reverify", userId })}>
            <ShieldCheck size={24} /><span class="two">Comparer les mots<span>{user.keyChanged ? "Vérification à refaire" : user.verified ? "Identité vérifiée : vous avez comparé les mots" : "Personne que tu n'as pas vérifiée"}</span></span><span class="chev"><ChevronRight size={24} /></span>
          </button>
        </section>
        {#if user.since}
          <section class="m-group pad"><h3>Amis depuis</h3><p>{shortDate(user.since)}</p></section>
        {/if}
        <section class="m-group pad">
          <h3><label for="mnote-{userId}">Note (visible seulement par toi)</label></h3>
          <textarea id="mnote-{userId}" bind:this={noteEl} bind:value={note} onblur={saveNote} placeholder="Ajouter une note" maxlength="256" rows="2"></textarea>
        </section>
      {/if}
    </div>
  </div>
</Sheet>

<style>
  .card {
    position: relative;
    isolation: isolate;
    flex: 1;
    min-height: 0;
    margin-top: -12px;
  }
  .card:global(.themed) {
    border: 0 !important;
  }
  :global(.sheet:has(> .card) > .handle) {
    position: relative;
    z-index: 2;
    background: rgba(255, 255, 255, 0.55);
  }
  .in {
    position: relative;
    z-index: 1;
    padding: 0 16px calc(24px + var(--safe-b));
  }
  h2 {
    display: flex;
    align-items: center;
    font-size: var(--fs-24);
    font-weight: 700;
    line-height: calc(30px * var(--font-scale));
    color: var(--text-strong);
  }
  .user {
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-normal);
  }
  .acts {
    display: flex;
    gap: 8px;
    margin: 16px 0;
  }
  .acts button {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 56px;
    height: 44px;
    border: 1px solid var(--m-tile-line);
    border-radius: var(--m-r);
    background: var(--m-tile);
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--text-normal);
  }
  .acts .main {
    flex: 1;
    border-color: var(--accent);
    background: var(--accent);
    color: var(--white);
  }
  .alarm {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    margin-bottom: 16px;
    padding: 12px 16px;
    border-radius: var(--m-r);
    background: rgba(242, 63, 67, 0.12);
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--danger-text);
    text-align: left;
  }
  .alarm > :global(svg) {
    flex: none;
  }
  section {
    margin-top: 16px;
  }
  .pad {
    padding: 12px 16px 14px;
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
  }
  h3 {
    margin-bottom: 6px;
    font-size: var(--fs-12);
    font-weight: 600;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .two {
    display: flex;
    flex-direction: column;
  }
  .two span {
    font-size: var(--fs-12);
    font-weight: 400;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .roles {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .role {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    border: 1px solid var(--m-line);
    border-radius: 8px;
    font-size: var(--fs-12);
    font-weight: 500;
  }
  .rdot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  textarea {
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    outline: none;
    resize: none;
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
  }
  textarea::placeholder {
    color: var(--text-placeholder);
  }
</style>
