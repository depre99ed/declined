<!-- Mini-profil (capture 18) : ouvert depuis un nom, un avatar, la liste des membres... -->
<script lang="ts">
  import { themeStyle } from "./theme";
  import ProfileEffect from "../../decor/ProfileEffect.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import HomonymNotice from "../user/HomonymNotice.svelte";
  import UserTag from "../user/UserTag.svelte";
  import { openProfileEditor } from "../../open";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui, type ProfilePopoutState } from "../../state/ui.svelte";
  import { portal } from "../../actions/portal";
  import { placeNear } from "../../util/position";
  import { tooltip } from "../../actions/tooltip";
  import { Ellipsis, Pencil, Smile } from "../../icons";
  import ProfileHeader from "./ProfileHeader.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import Button from "../ui/Button.svelte";
  import ProfileModal from "./ProfileModal.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import { userMenuItems } from "../../menus";

  let { info }: { info: ProfilePopoutState } = $props();
  const isMe = $derived(core.isMe(info.userId));
  const user = $derived(core.user(info.userId));
  const me = $derived(core.me!);
  const name = $derived(core.displayName(info.userId, info.serverId));
  // Ce que la personne a choisi pour ce serveur passe avant son profil général.
  const own = $derived(info.serverId ? core.member(info.serverId, info.userId) : undefined);
  const persona = $derived(core.asPersona(info.userId, info.serverId));
  const theme = $derived(persona ? undefined : (own?.theme ?? (isMe ? me.style : user?.style)?.theme));
  const banner = $derived(own?.banner?.url ?? (isMe ? me : user)?.banner?.url);
  const bio = $derived(own?.bio ?? (isMe ? me : user)?.bio);
  const roles = $derived(info.serverId ? core.memberRoles(info.serverId, info.userId).filter((r) => r.name !== "@everyone") : []);
  let el = $state<HTMLDivElement>();
  let pos = $state({ x: -9999, y: 0 });
  let draft = $state("");

  $effect(() => {
    if (!el) return;
    const r = el.getBoundingClientRect();
    const p = placeNear(info.anchor, r.width, r.height, info.side, info.side === "left" || info.side === "right" ? "start" : "center", 12);
    pos = { x: p.x, y: p.y };
    const down = (e: MouseEvent) => {
      if (!el?.contains(e.target as Node) && !(e.target as Element).closest?.("[data-menu-layer]")) ui.profile = null;
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && (ui.profile = null);
    let live = true;
    setTimeout(() => live && window.addEventListener("mousedown", down, true));
    window.addEventListener("keydown", key);
    return () => {
      live = false;
      window.removeEventListener("mousedown", down, true);
      window.removeEventListener("keydown", key);
    };
  });

  async function sendDm(e: KeyboardEvent) {
    if (e.key !== "Enter" || !draft.trim()) return;
    const text = draft.trim();
    const { userId, serverId } = info; // fermé, le mini-profil n'a plus personne
    draft = "";
    ui.profile = null;
    await nav.openDmWith(userId, serverId);
    if (nav.route.view === "dm") core.send(nav.route.dmId, text);
  }

  function openFull() {
    const { userId, serverId } = info;
    ui.openModal(ProfileModal, { userId, serverId });
  }
  function verify() {
    const { userId } = info;
    ui.openModal(VerifyModal, { mode: "reverify", userId });
  }

  function more(e: MouseEvent) {
    ui.openContextMenu(e, userMenuItems(info.userId, { serverId: info.serverId }), "Plus d'options");
  }
</script>

<div class="pop" bind:this={el} use:portal role="dialog" aria-label="Profil de {name}" class:themed={!!theme} style="--card-bg:var(--bg-elevated);{themeStyle(theme)}" style:left="{pos.x}px" style:top="{pos.y}px">
  <ProfileEffect decor={isMe ? me.style : user?.style} />
  {#if isMe}
    <ProfileHeader seed={me.username} avatar={core.avatarUrl(info.userId, info.serverId)} {banner} bannerColor={me.bannerColor ?? theme?.[0]} decor={me.style} status={core.status(me.userId)} customStatus={me.customStatus} />
  {:else if user}
    <ProfileHeader seed={user.username} avatar={core.avatarUrl(info.userId, info.serverId)} {banner} bannerColor={user.bannerColor ?? theme?.[0]} decor={user.style} status={user.status} customStatus={user.customStatus}>
      {#snippet actions()}
        <button type="button" aria-label="Plus" use:tooltip={"Plus"} onclick={more}><Ellipsis size={18} /></button>
      {/snippet}
    </ProfileHeader>
  {/if}
  <div class="body selectable">
    <button class="name" type="button" onclick={() => openFull()}>
      <StyledName {name} decor={isMe ? me.style : user?.style} play="always" />
      {#if user}<SecurityBadges {user} />{/if}
    </button>
    <p class="user"><UserTag username={isMe ? me.username : user?.username} tag={isMe ? me.tag : user?.tag} copy />{#if (isMe ? me.pronouns : user?.pronouns)}{" · " + (isMe ? me.pronouns : user?.pronouns)}{/if}</p>
    {#if bio}
      <div class="bio"><Markdown content={bio} /></div>
    {/if}
    {#if roles.length}
      <div class="roles">
        {#each roles as r (r.id)}
          <span class="role"><span class="rdot" style:background={r.color ?? "var(--status-offline)"}></span>{r.name}</span>
        {/each}
      </div>
    {/if}
    {#if user?.homonym}<div class="hn"><HomonymNotice {user} /></div>{/if}
    {#if user?.keyChanged}
      <div class="warn">
        <p>La clé de sécurité de cette personne a changé. Revérifie les mots avant de lui écrire.</p>
        <Button full size="sm" variant="secondary" onclick={verify}>Revérifier les mots</Button>
      </div>
    {/if}
  </div>
  <div class="foot">
    {#if isMe}
      <Button full size="sm" variant="secondary" onclick={() => { ui.profile = null; openProfileEditor(); }}><Pencil size={16} /> Modifier le profil</Button>
    {:else if user?.relationship !== "blocked" && !user?.keyChanged}
      <div class="msg">
        <input bind:value={draft} placeholder="Envoyer un message à @{user?.username ?? name}" aria-label="Envoyer un message à {name}" onkeydown={sendDm} />
        <Smile size={20} />
      </div>
    {/if}
  </div>
</div>

<style>
  .pop {
    position: fixed;
    z-index: 160;
    width: 300px;
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    box-shadow: var(--shadow-high);
    animation: in var(--t-fast) var(--ease);
  }
  .body,
  .foot {
    position: relative;
    z-index: 1;
  }
  .body {
    padding: 0 16px;
  }
  .name {
    display: inline-flex;
    align-items: center;
    font-size: var(--fs-20);
    font-weight: 700;
    line-height: calc(24px * var(--font-scale));
    color: var(--text-strong);
    text-align: left;
  }
  .name:hover {
    text-decoration: underline;
  }
  .user {
    margin-top: 2px;
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .bio :global(.md) {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
  .bio {
    margin-top: 12px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    max-height: 90px;
    overflow: hidden;
  }
  .hn {
    margin-top: 12px;
  }
  .roles {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 12px;
  }
  .role {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 8px;
    border-radius: var(--r-4);
    background: var(--bg-menu-hover);
    font-size: var(--fs-12);
    font-weight: 500;
  }
  .rdot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .warn {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 12px;
    padding: 8px;
    border-radius: var(--r-8);
    background: rgba(242, 63, 67, 0.12);
    color: var(--danger-text);
    font-size: var(--fs-12);
  }
  .foot {
    padding: 16px;
  }
  .msg {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-input);
    color: var(--interactive-normal);
  }
  .msg input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    font-size: var(--fs-14);
  }
  .msg input::placeholder {
    color: var(--text-placeholder);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: scale(0.98);
    }
  }
</style>
