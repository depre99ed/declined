// Résultats de la recherche rapide (Ctrl+K) : groupes, amis, salons et serveurs visibles.
import type { Status } from "../api/types";
import { core } from "../state/core.svelte";
import { nav } from "../state/nav.svelte";
import { avatarOf } from "../util/avatar";

export type Hit = { key: string; kind: "user" | "dm" | "channel" | "server"; label: string; sub: string; run: () => void; avatar?: string; status?: Status; voice?: boolean; hidden?: boolean };

export function quickHits(query: string): Hit[] {
  const s = query.trim().toLowerCase();
  const match = (t: string) => !s || t.toLowerCase().includes(s);
  const out: Hit[] = [];
  for (const d of core.dms.filter((x) => x.kind === "group_dm")) {
    const t = core.dmTitle(d);
    if (match(t)) out.push({ key: d.id, kind: "dm", label: t, sub: "Groupe", hidden: d.hidden, run: () => nav.openDm(d.id) });
  }
  // Conversations ouvertes avec des personnes qui ne sont pas des amis.
  for (const d of core.dms) {
    const u = core.dmOther(d);
    if (!u || d.isRequest || u.relationship === "friend" || !match(u.displayName + " " + u.username)) continue;
    out.push({ key: d.id, kind: "user", label: u.displayName, sub: u.username, avatar: avatarOf(u), status: u.status, hidden: d.hidden, run: () => nav.openDm(d.id) });
  }
  for (const u of core.friends()) {
    if (match(u.displayName + " " + u.username)) out.push({ key: u.userId, kind: "user", label: u.displayName, sub: u.username, avatar: avatarOf(u), status: u.status, hidden: core.dms.some((d) => d.hidden && d.kind === "dm" && d.memberIds[0] === u.userId), run: () => nav.openDmWith(u.userId) });
  }
  for (const sv of core.servers) {
    for (const c of sv.channels) {
      if (s && match(c.name)) out.push({ key: c.id, kind: "channel", label: c.name, sub: sv.name, voice: c.kind === "voice", hidden: sv.hidden, run: () => nav.openChannel(sv.id, c.id) });
    }
    if (match(sv.name)) out.push({ key: sv.id, kind: "server", label: sv.name, sub: "Serveur", hidden: sv.hidden, run: () => nav.openServer(sv.id) });
  }
  return out.slice(0, 40);
}
