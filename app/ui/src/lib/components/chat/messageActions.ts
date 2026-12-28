// Actions sur les messages (menu contextuel, barre d'actions, raccourcis).
import { haptic } from "../../util/haptics";
import type * as T from "../../api/types";
import { core, errorText } from "../../state/core.svelte";
import { nav } from "../../state/nav.svelte";
import { vp } from "../../state/viewport.svelte";
import { ui, type MenuItem } from "../../state/ui.svelte";
import { copyText } from "../../util/clipboard";
import { plainText } from "../../util/markdown";
import { getRecentEmojis, emojiByChar } from "../../util/emoji";
import { SmilePlus, Pencil, Reply, MessagesSquare, Copy, Pin, PinOff, MailOpen, Trash2, IdCard, RefreshCw, ChartBar, Sparkles, Bot, Check } from "../../icons";
import { bots } from "../../state/bots.svelte";
import type { ChatCtx } from "./chatContext.svelte";
import DeleteMessageModal from "./DeleteMessageModal.svelte";
import CreateThreadModal from "./CreateThreadModal.svelte";
import PollVotesModal from "./PollVotesModal.svelte";

export function quickReactions(n = 3): T.EmojiRef[] {
  return getRecentEmojis()
    .filter((k) => !k.startsWith("c:"))
    .slice(0, n)
    .map((c) => ({ unicode: c, name: emojiByChar(c)?.name ?? "" }));
}

export function canManage(m: T.Message, ctx: ChatCtx) {
  return core.isMe(m.authorId) || (!!ctx.serverId && ctx.can("MANAGE_MESSAGES"));
}

export function canPin(ctx: ChatCtx) {
  return ctx.can("PIN_MESSAGES") || ctx.can("MANAGE_MESSAGES");
}

export function canThread(m: T.Message, ctx: ChatCtx) {
  return !!ctx.serverId && !ctx.thread && !m.threadId && !m.once && m.kind === "default" && ctx.can("CREATE_THREADS");
}

/** Un message à lecture unique, un sondage ou un vocal ne se modifie pas. */
export const editable = (m: T.Message) => m.kind === "default" && !m.once && !m.poll && !m.capsule && !m.attachments.some((a) => a.voice);

export async function deleteMessage(m: T.Message, skipConfirm = false) {
  if (skipConfirm) {
    try {
      await core.backend.deleteMessage({ channelId: m.channelId, messageId: m.id });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
    return;
  }
  ui.openModal(DeleteMessageModal, { message: m });
}

export function startThread(m: T.Message, ctx: ChatCtx) {
  ui.openModal(CreateThreadModal, { message: m, channelId: ctx.channelId });
}

export function openThread(threadId: string) {
  nav.showThread(threadId);
  nav.searchOpen = false;
}

export async function togglePin(m: T.Message) {
  try {
    if (m.pinned) await core.backend.unpinMessage({ channelId: m.channelId, messageId: m.id });
    else await core.backend.pinMessage({ channelId: m.channelId, messageId: m.id });
  } catch (e) {
    ui.toast("error", errorText(e));
  }
}

export async function markUnread(m: T.Message) {
  try {
    await core.backend.markUnread({ channelId: m.channelId, messageId: m.id });
    const ch = core.channels[m.channelId];
    if (ch) ch.unreadFromId = m.id;
  } catch (e) {
    ui.toast("error", errorText(e));
  }
}

export function messageMenu(m: T.Message, ctx: ChatCtx, openPicker: (burst?: boolean) => void): MenuItem[] {
  const mine = core.isMe(m.authorId);
  const items: MenuItem[] = [];
  // « Épinglé », « a rejoint »… : rien à supprimer ni à marquer, ils se déduisent de ce qui s'est passé.
  if (m.kind !== "default" && m.kind !== "call") return [{ label: "Copier l'identifiant du message", icon: IdCard, onclick: () => copyText(m.id) }];
  const canReact = ctx.can("ADD_REACTIONS");
  if (m.kind === "default" && canReact) {
    items.push({ kind: "reactions", emojis: quickReactions(vp.mobile ? 5 : 4), onpick: (e) => (haptic("reaction"), core.toggleReaction(m, e)) });
    items.push({ id: "react-more", label: "Ajouter une réaction", icon: SmilePlus, onclick: () => openPicker() });
    items.push({ id: "react-super", label: "Super réaction", icon: Sparkles, onclick: () => openPicker(true) });
    items.push({ kind: "separator" });
  }
  if (m.kind === "default" && !m.once) {
    if (mine && editable(m)) items.push({ label: "Modifier le message", icon: Pencil, onclick: () => (ctx.editing = m.id) });
    if (!ctx.starter && ctx.can("SEND_MESSAGES")) items.push({
      label: "Répondre",
      icon: Reply,
      onclick: () => {
        ctx.replyTo = m;
        ctx.composer?.focus();
      },
    });
    if (canThread(m, ctx)) items.push({ label: "Créer un fil", icon: MessagesSquare, onclick: () => startThread(m, ctx) });
    items.push({ kind: "separator" });
    if (m.poll) items.push({ label: "Voir les votes", icon: ChartBar, onclick: () => ui.openModal(PollVotesModal, { messageId: m.id, channelId: m.channelId, serverId: ctx.serverId }) });
    if (m.poll && !m.poll.closed && (mine || canManage(m, ctx))) items.push({ label: "Clore le sondage", icon: Check, onclick: () => void core.backend.closePoll({ channelId: m.channelId, messageId: m.id }).catch((e) => ui.toast("error", errorText(e))) });
    if (m.content && !m.capsule) items.push({ label: "Copier le texte", icon: Copy, onclick: () => copyText(m.content) });
    if (canPin(ctx)) items.push({ label: m.pinned ? "Désépingler le message" : "Épingler le message", icon: m.pinned ? PinOff : Pin, onclick: () => togglePin(m) });
  }
  // Commandes de bots sur un message : la personne qui clique lui confie ce message-là, et lui seul.
  const apps = m.kind === "default" && !m.once ? bots.offers("message", ctx.serverId, ctx.dm, (p) => ctx.can(p), core.parentOf(ctx.channelId)) : [];
  if (apps.length)
    items.push({
      label: "Applications",
      icon: Bot,
      submenu: apps.map((o) => ({
        label: `${o.label} · ${core.displayName(o.bot.userId, ctx.serverId)}`,
        onclick: () => void bots.ask(ctx.channelId, o.bot.userId, { kind: "command", commandKind: "message", name: o.command.name, target: { id: m.id, authorId: m.authorId, content: m.content } }, { label: o.label }),
      })),
    });
  items.push({ label: "Marquer comme non lu", icon: MailOpen, onclick: () => markUnread(m) });
  if (mine && m.delivery === "failed") items.push({ label: "Renvoyer le message", icon: RefreshCw, onclick: () => core.backend.resendMessage({ channelId: m.channelId, messageId: m.id }) });
  // Réactions : une par emoji, ou toutes. Qui les a mises n'est pas prévenu.
  const theirs = ctx.serverId && ctx.can("MANAGE_MESSAGES") ? m.reactions : [];
  if (theirs.length) {
    const drop = (emoji?: T.EmojiRef) => () => void core.backend.clearReactions({ channelId: m.channelId, messageId: m.id, emoji }).catch((e) => ui.toast("error", errorText(e)));
    items.push({ kind: "separator" });
    items.push({ label: "Retirer des réactions", icon: SmilePlus, submenu: [...theirs.map((r) => ({ label: `${r.emoji.unicode ?? `:${r.emoji.name}:`} · ${r.count}`, onclick: drop(r.emoji) })), { kind: "separator" as const }, { label: "Toutes", danger: true, onclick: drop() }] });
  }
  if (canManage(m, ctx)) {
    items.push({ kind: "separator" });
    items.push({ label: "Supprimer le message", icon: Trash2, danger: true, onclick: (e) => deleteMessage(m, e.shiftKey) });
  }
  items.push({ kind: "separator" });
  items.push({ label: "Copier l'identifiant du message", icon: IdCard, onclick: () => copyText(m.id) });
  return items;
}

export function excerpt(content: string, serverId: string | null): string {
  return plainText(content, (n) => (n.t === "mention" && n.kind === "user" ? "@" + core.displayName(n.id, serverId) : n.t === "mention" && n.kind === "channel" ? "#" + (core.channel(n.id)?.name ?? "") : undefined));
}
