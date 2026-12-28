// Menu d'une conversation privée ou d'un groupe (clic droit, appui long).
import type { DmChannel } from "../../api/types";
import { core } from "../../state/core.svelte";
import { ui } from "../../state/ui.svelte";
import { vp } from "../../state/viewport.svelte";
import DmWebhooksModal from "../webhooks/DmWebhooksModal.svelte";
import { avatarOf, initials } from "../../util/avatar";
import { copyId, userMenuItems } from "../../menus";
import { hideMenu } from "../../privacy/actions";
import { openWipe } from "../../wipe";
import { Check, Eraser, IdCard, LinkIcon, LogOut, Pencil } from "../../icons";
import ConfirmModal from "../ui/ConfirmModal.svelte";
import EditGroupModal from "./EditGroupModal.svelte";

export function dmMenu(e: MouseEvent, dm: DmChannel) {
  const other = core.dmOther(dm);
  const title = core.dmTitle(dm);
  if (dm.kind === "dm" && other) {
    ui.openContextMenu(e, userMenuItems(other.userId, { dmId: dm.id }), `Menu de ${title}`, { title, image: avatarOf(other), round: true });
  } else {
    ui.openContextMenu(
      e,
      [
        { label: "Marquer comme lu", icon: Check, disabled: !dm.unread, onclick: () => core.backend.markRead({ channelId: dm.id, messageId: "" }) },
        { kind: "separator" },
        { label: "Modifier le groupe", icon: Pencil, onclick: () => ui.openModal(EditGroupModal, { dmId: dm.id }) },
        ...(vp.mobile ? [] : [{ label: "Webhooks", icon: LinkIcon, onclick: () => ui.openModal(DmWebhooksModal, { dm }) }]),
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
      { title, image: dm.icon?.url, initials: initials(title), round: true },
    );
  }
}
