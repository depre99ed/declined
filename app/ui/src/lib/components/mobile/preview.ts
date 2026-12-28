// Dernier message d'une conversation, sur une ligne.
import type { Message } from "../../api/types";
import { core } from "../../state/core.svelte";
import { plainText } from "../../util/markdown";

export function lastLine(m: Message): string {
  const who = m.webhook ? m.webhook.name : core.isMe(m.authorId) ? "Toi" : core.displayName(m.authorId);
  if (m.kind === "call") return m.callInfo?.missed ? "Appel manqué" : m.callInfo?.durationMs == null ? "Appel en cours" : "Appel terminé";
  if (m.kind === "pin") return `${who} a épinglé un message`;
  if (m.kind !== "default") return `${who} ${m.content}`;
  if (m.once) return `${who} : message à lecture unique`;
  if (m.capsule) return `${who} : capsule temporelle`;
  if (m.sticker) return `${who} : autocollant`;
  const text = plainText(m.content, (n) => (n.t === "mention" && n.kind === "user" ? "@" + core.displayName(n.id) : undefined)).replace(/\s+/g, " ");
  if (text) return `${who} : ${text}`;
  if (m.poll) return `${who} : sondage`;
  const n = m.attachments.length;
  if (m.attachments.some((a) => a.voice)) return `${who} : message vocal`;
  const pics = m.attachments.every((a) => a.mime.startsWith("image/"));
  return n ? `${who} : ${n} ${pics ? "image" : "fichier"}${n > 1 ? "s" : ""}` : who;
}
