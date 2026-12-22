<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import Nameplate from "../../decor/Nameplate.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import EditGroupModal from "./EditGroupModal.svelte";
  import GroupIcon from "../ui/GroupIcon.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import { openWipe } from "../../wipe";
  import { hideMenu } from "../../privacy/actions";
  import { tooltip } from "../../actions/tooltip";
  import type { DmChannel } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { userMenuItems, copyId } from "../../menus";
  import { X, Check, LogOut, IdCard, Pencil, Eraser, EyeOff } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import NumberBadge from "../ui/NumberBadge.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";

  let { dm, selected }: { dm: DmChannel; selected: boolean } = $props();
  const other = $derived(core.dmOther(dm));
  const title = $derived(core.dmTitle(dm));
  const typing = $derived(core.typingUsers(dm.id).length > 0);
  const sub = $derived(dm.kind === "group_dm" ? `${dm.memberIds.length} membre${dm.memberIds.length > 1 ? "s" : ""}` : (other?.customStatus?.text ?? ""));

  function menu(e: MouseEvent) {
    if (dm.kind === "dm" && other) {
      ui.openContextMenu(e, userMenuItems(other.userId, { dmId: dm.id }), `Menu de ${title}`);
    } else {
      ui.openContextMenu(
        e,
        [
          { label: "Marquer comme lu", icon: Check, disabled: !dm.unread, onclick: () => core.backend.markRead({ channelId: dm.id, messageId: "" }) },
          { kind: "separator" },
          { label: "Modifier le groupe", icon: Pencil, onclick: () => ui.openModal(EditGroupModal, { dmId: dm.id }) },
          ...hideMenu(dm.id, title, dm.hidden),
          { label: "Effacer mes messages ici", icon: Eraser, danger: true, onclick: () => openWipe(dm.id, `le groupe ${title}`) },
          {
            label: "Quitter le groupe",
            icon: LogOut,
            danger: true,
            onclick: () =>
              ui.openModal(ConfirmModal, {
                title: `Quitter « ${title} »`,
                text: "Tu ne recevras plus les messages de ce groupe. Il faudra qu'un membre t'ajoute pour y revenir. Tes messages déjà envoyés restent chez les autres.",
                confirm: "Quitter le groupe",
                danger: true,
                onconfirm: () => core.backend.leaveGroupDm({ dmId: dm.id }),
              }),
          },
          { kind: "separator" },
          { label: "Copier l'identifiant du salon", icon: IdCard, onclick: () => copyId(dm.id) },
        ],
        `Menu de ${title}`,
      );
    }
  }
</script>

<li class="item" class:selected class:unread={dm.unread || dm.mentionCount > 0}>
  {#if other}<Nameplate decor={other.style} />{/if}
  <button class="main" type="button" aria-current={selected ? "page" : undefined} onclick={() => nav.openDm(dm.id)} oncontextmenu={menu}>
    {#if dm.kind === "dm"}
      <Avatar src={avatarOf(other)} decor={other?.style} size={32} status={other?.status ?? "offline"} {typing} alt="" />
    {:else}
      <GroupIcon {dm} size={32} />
    {/if}
    <span class="txt">
      <span class="name">
        <span class="ellipsis"><StyledName name={title} decor={other?.style} /></span>
        {#if other}<SecurityBadges user={other} size={14} />{/if}
        {#if dm.hidden}<span class="hid" role="img" aria-label="Conversation cachée" use:tooltip={"Conversation cachée"}><EyeOff size={14} /></span>{/if}
      </span>
      {#if sub}
        <span class="sub ellipsis">
          {#if dm.kind === "dm" && other?.customStatus?.emoji}<EmojiGlyph emoji={other.customStatus.emoji} size={14} />{/if}
          {sub}
        </span>
      {/if}
    </span>
    {#if dm.mentionCount > 0 && !selected}<NumberBadge count={dm.mentionCount} />{/if}
  </button>
  <button class="close" type="button" aria-label="Fermer le MP" onclick={() => core.backend.closeDm({ dmId: dm.id })}><X size={16} /></button>
</li>

<style>
  .hid {
    flex: none;
    margin-left: 4px;
    color: var(--text-faint);
  }
  .item {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    height: 42px;
    border-radius: var(--r-8);
    color: var(--text-muted);
  }
  .item:hover {
    background: var(--bg-item-hover);
    color: var(--interactive-hover);
  }
  .item.selected {
    background: var(--bg-selected);
    color: var(--interactive-active);
  }
  .item.unread {
    color: var(--interactive-active);
  }
  .main {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 8px;
    text-align: left;
    border-radius: var(--r-8);
  }
  .item:hover .main,
  .item:focus-within .main {
    padding-right: 32px;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    display: flex;
    align-items: center;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    min-width: 0;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
  .close {
    position: absolute;
    right: 8px;
    display: none;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .close:hover {
    color: var(--interactive-hover);
  }
  .item:hover .close,
  .close:focus-visible {
    display: flex;
  }
</style>
