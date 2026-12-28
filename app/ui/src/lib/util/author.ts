// Qui montrer au-dessus d'un message. Un webhook a son nom et sa photo ; ils ne servent qu'à l'affichage, et la
// personne qui le porte reste connue.
import type { Id, Message } from "../api/types";
import { core } from "../state/core.svelte";
import { styleOf } from "../decor/style.svelte";
import { monogramAvatar } from "./avatar";

export function authorOf(m: Message, serverId: Id | null = null) {
  const w = m.webhook;
  if (w) return { name: w.name, avatar: w.avatar?.url ?? monogramAvatar(w.name, w.id), decor: undefined, color: null, color2: null, webhook: true };
  return {
    name: core.displayName(m.authorId, serverId),
    avatar: core.avatarUrl(m.authorId, serverId),
    decor: core.asPersona(m.authorId, serverId) ? undefined : styleOf(m.authorId),
    color: core.roleColor(serverId, m.authorId),
    color2: core.roleColor2(serverId, m.authorId),
    webhook: false,
  };
}
