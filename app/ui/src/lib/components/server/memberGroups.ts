// Membres d'un serveur rangés comme dans la liste : par rôle affiché à part, puis en ligne, puis hors ligne.
import type { Member, Server } from "../../api/types";
import { core } from "../../state/core.svelte";

export interface MemberGroup {
  id: string;
  title: string;
  members: Member[];
  offline?: boolean;
}

export function memberGroups(server: Server, memberIds?: string[]): MemberGroup[] {
  const members = memberIds ? server.members.filter((m) => memberIds.includes(m.userId)) : server.members;
  const hoisted = server.roles.filter((r) => r.hoist && r.id !== server.id).sort((a, b) => b.position - a.position);
  const out: MemberGroup[] = hoisted.map((r) => ({ id: r.id, title: r.name, members: [] }));
  const online: Member[] = [];
  const offline: Member[] = [];
  for (const m of members) {
    if (core.status(m.userId) === "offline") {
      offline.push(m);
      continue;
    }
    const top = hoisted.find((r) => m.roleIds.includes(r.id));
    if (top) out.find((g) => g.id === top.id)!.members.push(m);
    else online.push(m);
  }
  const byName = (a: Member, b: Member) => core.displayName(a.userId, server.id).localeCompare(core.displayName(b.userId, server.id), "fr");
  out.push({ id: "online", title: "En ligne", members: online });
  out.push({ id: "offline", title: "Hors ligne", members: offline, offline: true });
  return out.filter((g) => g.members.length).map((g) => ({ ...g, members: g.members.sort(byName) }));
}
