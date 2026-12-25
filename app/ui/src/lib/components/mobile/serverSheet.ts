// Feuille d'un serveur (on touche son nom, ou appui long sur son icône) : raccourcis en haut, puis le menu.
import type * as T from "../../api/types";
import { core } from "../../state/core.svelte";
import { ui, type MenuItem } from "../../state/ui.svelte";
import { initials } from "../../util/avatar";
import { muteServerItem, serverHeaderMenu } from "../../menus";
import { Bell, BellOff, Check } from "../../icons";

type Item = Extract<MenuItem, { label: string }>;

export function serverSheet(s: T.Server, extra: MenuItem[] = []) {
  const all = serverHeaderMenu(s);
  const take = (label: string) => {
    const i = all.findIndex((x) => "label" in x && x.label === label);
    return i < 0 ? undefined : (all.splice(i, 1)[0] as Item);
  };
  const invite = take("Inviter sur le serveur");
  const settings = take("Paramètres du serveur");
  const profile = take("Mon profil sur ce serveur");
  const mute = muteServerItem(s) as Item;
  take(mute.label);
  const tiles: Item[] = [
    ...(invite ? [{ ...invite, label: "Inviter" }] : []),
    { ...mute, label: "Notifications", icon: s.muted ? BellOff : Bell },
    ...(profile ? [{ ...profile, label: "Mon profil" }] : []),
    ...(settings ? [{ ...settings, label: "Paramètres" }] : []),
  ];
  const items: MenuItem[] = [
    { label: "Marquer comme lu", icon: Check, disabled: !s.unread && !s.mentionCount, onclick: () => core.backend.markServerRead({ serverId: s.id }) },
    { kind: "separator" },
    ...all,
  ];
  if (extra.length) items.splice(2, 0, ...extra, { kind: "separator" });
  while (items.length > 2 && items[2] && "kind" in items[2] && items[2].kind === "separator") items.splice(2, 1);
  const online = s.members.filter((m) => core.status(m.userId) !== "offline").length;
  ui.contextMenu = {
    x: 0,
    y: 0,
    label: `Menu de ${s.name}`,
    items,
    head: { title: s.name, image: s.icon?.url, initials: initials(s.name), online, members: s.members.length, tiles },
  };
}
