// Personnes, rôles et salons proposés par les menus et les options des bots.
import type * as T from "../../api/types";
import { core } from "../../state/core.svelte";
import { fold } from "../../util/composeText";
import { rankedRoles } from "../../util/permissions";

export interface Pick {
  value: string;
  label: string;
  sub?: string;
  avatar?: string;
  color?: string | null;
  icon?: "channel" | "role";
  emoji?: string;
}
export type PickKind = "user" | "role" | "mentionable" | "channel";

export function picks(kind: PickKind, serverId: T.Id | null, dm?: T.DmChannel, kinds: string[] = []): Pick[] {
  const s = core.server(serverId);
  const people = s ? s.members.map((m) => m.userId) : dm ? [...new Set([...dm.memberIds, core.me!.userId])] : [];
  const users = (): Pick[] => people.map((id) => ({ value: id, label: core.displayName(id, serverId), sub: core.isMe(id) ? core.me?.username : core.user(id)?.username, avatar: core.avatarUrl(id, serverId) }));
  const roles = (): Pick[] => (s ? rankedRoles(s).filter((r) => r.id !== s.id).map((r) => ({ value: r.id, label: r.name, color: r.color, icon: "role" as const })) : []);
  if (kind === "user") return users();
  if (kind === "role") return roles();
  if (kind === "mentionable") return [...roles(), ...users()];
  const chans = (s?.channels ?? []).filter((c) => !kinds.length || kinds.includes(c.forum ? "forum" : c.kind)).map((c) => ({ value: c.id, label: c.name, sub: s!.categories.find((k) => k.id === c.categoryId)?.name, icon: "channel" as const }));
  return kinds.includes("category") ? [...(s?.categories ?? []).map((k) => ({ value: k.id, label: k.name, sub: "Catégorie" })), ...chans] : chans;
}
export const search = (l: Pick[], q: string) => (q ? l.filter((p) => fold(`${p.label} ${p.sub ?? ""}`).includes(fold(q))) : l);
