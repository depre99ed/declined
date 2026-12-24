<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import StyledName from "../../decor/StyledName.svelte";
  import UserTag from "../user/UserTag.svelte";
  import HomonymMark from "../user/HomonymMark.svelte";
  import { call } from "../../call/call.svelte";
  import type { User } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { statusLabel } from "../../util/status";
  import { userMenuItems } from "../../menus";
  import { MessageCircle, EllipsisVertical, Check, X, UserX, Video, Phone } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import ProfileModal from "../profile/ProfileModal.svelte";

  let { user }: { user: User } = $props();
  const rel = $derived(user.relationship);
  const sub = $derived(
    rel === "pending_in" ? (user.homonym ? `Demande d'ami reçue · une autre personne que tu connais porte ce nom, compare le code #${user.tag}` : "Demande d'ami reçue") : rel === "pending_out" ? "Demande d'ami envoyée" : rel === "blocked" ? "Bloqué" : (user.customStatus?.text ?? statusLabel(user.status)),
  );

  function more(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ui.contextMenu = {
      x: r.left,
      y: r.bottom + 4,
      label: "Plus",
      items: [
        { label: "Démarrer un appel vidéo", icon: Video, onclick: () => startCall(true) },
        { label: "Démarrer un appel vocal", icon: Phone, onclick: () => startCall(false) },
        { kind: "separator" },
        {
          label: "Retirer l'ami",
          danger: true,
          onclick: () =>
            ui.openModal(ConfirmModal, {
              title: `Retirer « ${user.displayName} »`,
              text: `Es-tu sûr(e) de vouloir retirer ${user.displayName} de tes amis ?`,
              confirm: "Retirer l'ami",
              danger: true,
              onconfirm: () => core.backend.removeFriend({ userId: user.userId }),
            }),
        },
      ],
    };
  }

  async function startCall(video: boolean) {
    await nav.openDmWith(user.userId);
    if (nav.route.view === "dm") call.startDm(nav.route.dmId, video);
  }
</script>

<li class="row">
  <button
    class="main"
    type="button"
    onclick={() => (rel === "friend" ? nav.openDmWith(user.userId) : ui.openModal(ProfileModal, { userId: user.userId }))}
    oncontextmenu={(e) => ui.openContextMenu(e, userMenuItems(user.userId), `Menu de ${user.displayName}`)}
  >
    <Avatar src={avatarOf(user)} decor={user.style} size={32} status={rel === "friend" ? user.status : null} alt="" />
    <span class="txt">
      <span class="name">
        <span class="dn"><StyledName name={user.displayName} decor={user.style} /></span>
        <span class="un"><UserTag username={user.username} tag={user.tag} /></span>
        <HomonymMark {user} size={14} />
        <SecurityBadges {user} size={14} />
      </span>
      <span class="sub">
        {#if rel === "friend" && user.customStatus?.emoji}<EmojiGlyph emoji={user.customStatus.emoji} size={14} />{/if}
        {sub}
      </span>
    </span>
  </button>
  <div class="actions">
    {#if rel === "friend"}
      <button type="button" class="act" aria-label="Message" use:tooltip={"Message"} onclick={() => nav.openDmWith(user.userId)}><MessageCircle size={20} /></button>
      <button type="button" class="act" aria-label="Plus" use:tooltip={"Plus"} onclick={more}><EllipsisVertical size={20} /></button>
    {:else if rel === "pending_in"}
      <button type="button" class="act ok" aria-label="Accepter" use:tooltip={"Accepter"} onclick={() => ui.openModal(VerifyModal, { mode: "accept", userId: user.userId })}><Check size={20} /></button>
      <button type="button" class="act no" aria-label="Refuser" use:tooltip={"Refuser"} onclick={() => core.backend.declineFriendRequest({ userId: user.userId })}><X size={20} /></button>
    {:else if rel === "pending_out"}
      <button type="button" class="act no" aria-label="Annuler" use:tooltip={"Annuler"} onclick={() => core.backend.cancelFriendRequest({ userId: user.userId })}><X size={20} /></button>
    {:else if rel === "blocked"}
      <button type="button" class="act no" aria-label="Débloquer" use:tooltip={"Débloquer"} onclick={() => core.backend.unblockUser({ userId: user.userId })}><UserX size={20} /></button>
    {/if}
  </div>
</li>

<style>
  .row {
    position: relative;
    display: flex;
    align-items: center;
    height: 62px;
    margin: 0 -10px;
    padding: 0 10px;
    border-radius: var(--r-8);
  }
  .row::before {
    content: "";
    position: absolute;
    top: 0;
    left: 10px;
    right: 10px;
    height: 1px;
    background: var(--line);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row:hover::before,
  .row:hover + :global(.row)::before {
    opacity: 0;
  }
  .main {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    text-align: left;
  }
  .txt {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .dn {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
    white-space: nowrap;
  }
  .un {
    display: none;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .row:hover .un {
    display: inline;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .actions {
    display: flex;
    gap: 10px;
    margin-left: 8px;
  }
  .act {
    width: 36px;
    height: 36px;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--interactive-normal);
    background: transparent;
  }
  .row:hover .act {
    background: var(--wash, none) var(--bg-app);
  }
  .act:hover {
    color: var(--interactive-hover);
  }
  .act.ok:hover {
    color: var(--status-online);
  }
  .act.no:hover {
    color: var(--danger);
  }
</style>
