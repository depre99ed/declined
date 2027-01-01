// Menus contextuels partagés (personnes, salons, catégories), calqués sur ceux de Discord
// sans les entrées sans objet ici (applications, Nitro, boosts, signalement).
import type * as T from "./api/types";
import { core, errorText } from "./state/core.svelte";
import { nav } from "./state/nav.svelte";
import { ui, type MenuItem } from "./state/ui.svelte";
import { call } from "./call/call.svelte";
import { vp } from "./state/viewport.svelte";
import { copyText } from "./util/clipboard";
import { untilLabel } from "./util/format";
import { ArrowDownUp, Bot, LinkIcon, User, MessageCircle, Phone, UserX, Ban, IdCard, ShieldCheck, AtSign, Check, UserPlus, Settings, Trash2, BellOff, Bell, Pencil, Hash, Folder, LogOut, Crown, X, Eraser, ChevronUp, ChevronDown, Ear, Eye } from "./icons";
import ConfirmModal from "./components/ui/ConfirmModal.svelte";
import ProfileModal from "./components/profile/ProfileModal.svelte";
import VerifyModal from "./components/verify/VerifyModal.svelte";
import { openBan, openCategorySettings, openChannelSettings, openCreateCategory, openCreateChannel, openKick, openNickname, openServerProfile, openServerSettings, openTransfer } from "./open";
import { placeChannel, siblings } from "./state/order.svelte";
import { openWipe } from "./wipe";
import { bots } from "./state/bots.svelte";
import { hideMenu } from "./privacy/actions";
import { canManageRole, outranks, rankedRoles } from "./util/permissions";
import BotTracesModal from "./components/bots/BotTracesModal.svelte";
import DmWebhooksModal from "./components/webhooks/DmWebhooksModal.svelte";
import ServerInviteModal from "./components/server/ServerInviteModal.svelte";
import OwnerLeaveModal from "./components/server/OwnerLeaveModal.svelte";

/** Durées d'exclusion proposées (celles de Discord). */
const TIMEOUTS: [number, string][] = [
  [60, "60 secondes"],
  [300, "5 minutes"],
  [600, "10 minutes"],
  [3600, "1 heure"],
  [86_400, "1 jour"],
  [604_800, "1 semaine"],
];

/** Durées proposées pour rendre muet (celles de Discord). */
const MUTES: [number | null, string][] = [
  [900, "Pendant 15 minutes"],
  [3600, "Pendant 1 heure"],
  [28_800, "Pendant 8 heures"],
  [86_400, "Pendant 24 heures"],
  [null, "Jusqu'à ce que je le réactive"],
];

function muteItem(what: string, on: { muted: boolean; mutedUntil: number | null }, set: (muted: boolean, seconds: number | null) => Promise<void>): MenuItem {
  const go = (muted: boolean, seconds: number | null) => () => void set(muted, seconds).catch((e) => ui.toast("error", errorText(e)));
  if (on.muted) return { label: `Réactiver le ${what}`, hint: on.mutedUntil ? `Muet ${untilLabel(on.mutedUntil)}` : undefined, icon: Bell, onclick: go(false, null) };
  return { label: `Rendre le ${what} muet`, icon: BellOff, submenu: MUTES.map(([s, label]) => ({ label, onclick: go(true, s) })) };
}
export const muteChannelItem = (c: T.Channel) => muteItem("salon", c, (muted, seconds) => core.backend.setChannelMuted({ channelId: c.id, muted, seconds }));
export const muteServerItem = (s: T.Server) => muteItem("serveur", s, (muted, seconds) => core.backend.setServerMuted({ serverId: s.id, muted, seconds }));

/** Quitter. La personne propriétaire doit d'abord céder le serveur, ou le supprimer : la fenêtre le lui propose. */
export function leaveServerItem(s: T.Server): MenuItem {
  const onclick = () =>
    core.isMe(s.ownerId)
      ? ui.openModal(OwnerLeaveModal, { serverId: s.id })
      : ui.openModal(ConfirmModal, {
          title: `Quitter « ${s.name} »`,
          text: `Es-tu sûr(e) de vouloir quitter ${s.name} ? Tu ne pourras plus y revenir sans nouvelle invitation.`,
          confirm: "Quitter le serveur",
          danger: true,
          onconfirm: () => core.backend.leaveServer({ serverId: s.id }),
        });
  return { label: "Quitter le serveur", icon: LogOut, danger: true, onclick };
}

export function copyId(id: string) {
  copyText(id);
  ui.toast("success", "Identifiant copié.");
}

export function userMenuItems(userId: T.Id, ctx: { serverId?: T.Id | null; onMention?: () => void; dmId?: T.Id } = {}): MenuItem[] {
  const me = core.isMe(userId);
  const u = core.user(userId);
  const name = core.displayName(userId, ctx.serverId);
  const items: MenuItem[] = [{ label: "Profil", icon: User, onclick: () => ui.openModal(ProfileModal, { userId, serverId: ctx.serverId }) }];
  // Dans un appel à trois ou plus, avec cette personne.
  if (!me && core.call && call.participants.length > 2 && call.participants.some((p) => p.userId === userId)) {
    items.push({ label: call.whisper.includes(userId) ? `Ne plus chuchoter à ${name}` : `Chuchoter à ${name}`, icon: Ear, onclick: () => call.toggleWhisper(userId) });
  } else if (!me && call.whisper.includes(userId)) items.push({ label: `Ne plus chuchoter à ${name}`, icon: Ear, onclick: () => call.toggleWhisper(userId) });
  if (ctx.onMention) items.push({ label: "Mentionner", icon: AtSign, onclick: ctx.onMention });
  if (!me && u?.relationship !== "blocked") {
    items.push({ label: "Message", icon: MessageCircle, onclick: () => nav.openDmWith(userId, ctx.serverId) });
    if (u?.relationship === "friend") {
      items.push({
        label: "Appeler",
        icon: Phone,
        onclick: async () => {
          const dm = await core.backend.openDm({ userId, serverId: ctx.serverId });
          if (!core.dm(dm.id)) core.dms.unshift(dm);
          call.startDm(dm.id, false);
        },
      });
    }
    items.push({ label: "Ajouter une note", icon: Pencil, onclick: () => ui.openModal(ProfileModal, { userId, serverId: ctx.serverId, focusNote: true }) });
  }
  if (ctx.dmId) {
    const dm = core.dm(ctx.dmId);
    if (dm) {
      if (!vp.mobile && !dm.isRequest) items.push({ label: "Webhooks", icon: LinkIcon, onclick: () => ui.openModal(DmWebhooksModal, { dm }) });
      items.push({ label: "Fermer le MP", icon: X, onclick: () => core.backend.closeDm({ dmId: dm.id }) });
      items.push(...hideMenu(dm.id, name, dm.hidden));
      items.push({ label: "Effacer mes messages ici", icon: Eraser, danger: true, onclick: () => openWipe(dm.id, `ta conversation avec ${name}`) });
    }
  }

  const s = core.server(ctx.serverId);
  const member = s && core.member(s.id, userId);
  // Commandes de bots sur une personne : dans la conversation ouverte.
  const here = nav.channelId;
  const apps = here && (s || ctx.dmId) ? bots.offers("user", s?.id ?? null, core.dm(here), (p) => core.canIn(here, p), core.parentOf(here)) : [];
  if (apps.length && here)
    items.push({
      label: "Applications",
      icon: Bot,
      submenu: apps.map((o) => ({
        label: `${o.label} · ${core.displayName(o.bot.userId, s?.id)}`,
        onclick: () => void bots.ask(here, o.bot.userId, { kind: "command", commandKind: "user", name: o.command.name, targetId: userId }, { label: o.label }),
      })),
    });
  if (bots.isBot(userId)) items.push({ label: "Ce qu'il a reçu de toi", icon: Eye, onclick: () => ui.openModal(BotTracesModal, { serverId: ctx.serverId ?? null, botId: userId }) });
  if (s && member) {
    const nick = me ? core.can(s.id, "CHANGE_NICKNAME") || core.can(s.id, "MANAGE_NICKNAMES") : core.can(s.id, "MANAGE_NICKNAMES") && outranks(s, userId);
    const roles = rankedRoles(s).filter((r) => canManageRole(s, r));
    if (nick || roles.length) items.push({ kind: "separator" });
    if (nick) items.push({ label: me ? "Changer mon pseudo" : "Changer le pseudo", onclick: () => openNickname(s.id, userId) });
    if (roles.length) {
      items.push({
        label: "Rôles",
        submenu: roles.map((r) => ({
          label: r.name,
          color: r.color,
          checked: member.roleIds.includes(r.id),
          keepOpen: true,
          onclick: () => {
            const now = core.member(s.id, userId)?.roleIds ?? [];
            const roleIds = now.includes(r.id) ? now.filter((x) => x !== r.id) : [...now, r.id];
            core.backend.setMemberRoles({ serverId: s.id, userId, roleIds }).catch((e) => ui.toast("error", errorText(e)));
          },
        })),
      });
    }
    const above = outranks(s, userId);
    const admin = s.roles.some((r) => member.roleIds.includes(r.id) && r.permissions.includes("ADMINISTRATOR"));
    const exclude = above && !admin && core.can(s.id, "MODERATE_MEMBERS");
    const kick = above && core.can(s.id, "KICK_MEMBERS");
    const ban = above && core.can(s.id, "BAN_MEMBERS");
    if (exclude || kick || ban) items.push({ kind: "separator" });
    if (exclude) {
      const set = (seconds: number | null, done: string) => () =>
        void core.backend.timeoutMember({ serverId: s.id, userId, seconds }).then(
          () => ui.toast("success", done),
          (e) => ui.toast("error", errorText(e)),
        );
      if (core.timeoutUntil(s.id, userId)) items.push({ label: `Lever l'exclusion de ${name}`, danger: true, onclick: set(null, `${name} peut de nouveau participer.`) });
      else
        items.push({
          label: `Exclure ${name} temporairement`,
          danger: true,
          submenu: TIMEOUTS.map(([seconds, label]) => ({ label, onclick: set(seconds, `Exclusion de ${name} : ${label}.`) })),
        });
    }
    if (kick) items.push({ label: `Expulser ${name}`, danger: true, onclick: () => openKick(s.id, userId) });
    if (ban) items.push({ label: `Bannir ${name}`, danger: true, onclick: () => openBan(s.id, userId) });
    if (!me && core.isMe(s.ownerId)) items.push({ label: `Céder le serveur à ${name}`, icon: Crown, danger: true, onclick: () => openTransfer(s.id, userId) });
  }

  if (!me && u) {
    items.push({ kind: "separator" });
    // Pas seulement les amis : la clé d'un simple membre peut changer aussi.
    if (u.relationship !== "blocked") items.push({ label: u.verified ? "Revérifier les mots" : "Vérifier les mots", icon: ShieldCheck, onclick: () => ui.openModal(VerifyModal, { mode: "reverify", userId }) });
    if (u.relationship === "friend") {
      items.push({
        label: "Retirer l'ami",
        icon: UserX,
        danger: true,
        onclick: () =>
          ui.openModal(ConfirmModal, {
            title: `Retirer « ${name} »`,
            text: removalText(name),
            confirm: "Retirer l'ami",
            danger: true,
            onconfirm: () => core.backend.removeFriend({ userId }),
          }),
      });
    }
    if (u.relationship === "blocked") items.push({ label: "Débloquer", icon: Ban, onclick: () => core.backend.unblockUser({ userId }) });
    else
      items.push({
        label: "Bloquer",
        icon: Ban,
        danger: true,
        onclick: () =>
          ui.openModal(ConfirmModal, {
            title: `Bloquer ${name} ?`,
            text: `Cette personne ne pourra plus t'écrire, ni voir quand tu es en ligne. Elle ne sera pas prévenue. Ses anciens messages finiront par s'effacer chez toi, comme les tiens chez elle.`,
            confirm: "Bloquer",
            danger: true,
            onconfirm: () => core.backend.blockUser({ userId }),
          }),
      });
  }
  items.push({ kind: "separator" });
  items.push({ label: "Copier l'identifiant de l'utilisateur", icon: IdCard, onclick: () => copyId(userId) });
  return items;
}

/** Retirer un ami coupe aussi la liaison, sauf si un serveur vous relie encore. */
export const removalText = (name: string) =>
  `Es-tu sûr(e) de vouloir retirer ${name} de tes amis ? Sans serveur ni groupe en commun, vous ne serez plus reliés : plus de messages, et vos anciens messages finiront par s'effacer l'un chez l'autre. Il faudra un nouveau code et de nouveaux mots pour vous réajouter.`;

export function channelMenuItems(s: T.Server, c: T.Channel): MenuItem[] {
  const items: MenuItem[] = [
    {
      label: "Marquer comme lu",
      disabled: !c.unread && !c.mentionCount,
      icon: Check,
      onclick: () => core.backend.markRead({ channelId: c.id, messageId: core.channels[c.id]?.messages.at(-1)?.id ?? "" }),
    },
    { kind: "separator" },
  ];
  if (core.can(s.id, "CREATE_INVITE")) items.push({ label: "Inviter dans le salon", icon: UserPlus, onclick: () => ui.openModal(ServerInviteModal, { server: s, channelId: c.id }) });
  items.push(muteChannelItem(c));
  if (core.canIn(c.id, "MANAGE_CHANNELS")) {
    items.push({ kind: "separator" });
    const cat = s.categories.some((k) => k.id === c.categoryId) ? c.categoryId : null;
    const list = siblings(s, cat, c.kind);
    const at = list.findIndex((x) => x.id === c.id);
    items.push({
      label: "Déplacer",
      icon: ArrowDownUp,
      submenu: [
        { label: "Monter", icon: ChevronUp, disabled: at <= 0, onclick: () => void placeChannel(s, c, cat, at - 1) },
        { label: "Descendre", icon: ChevronDown, disabled: at === list.length - 1, onclick: () => void placeChannel(s, c, cat, at + 1) },
        { kind: "separator" },
        ...[{ id: null as string | null, name: "Sans catégorie" }, ...[...s.categories].sort((a, b) => a.position - b.position)].map((k) => ({ label: k.name, radio: true, checked: cat === k.id, onclick: () => void placeChannel(s, c, k.id, 9999) })),
      ],
    });
    items.push({ label: "Modifier le salon", icon: Settings, onclick: () => openChannelSettings(c.id) });
    if (core.can(s.id, "MANAGE_CHANNELS")) items.push({ label: c.kind === "voice" ? "Créer un salon vocal" : "Créer un salon textuel", icon: Hash, onclick: () => openCreateChannel(s.id, c.categoryId, c.kind) });
    items.push({
      label: "Supprimer le salon",
      icon: Trash2,
      danger: true,
      onclick: () =>
        ui.openModal(ConfirmModal, {
          title: "Supprimer le salon",
          text: `Es-tu sûr(e) de vouloir supprimer #${c.name} ? Cette action est irréversible.`,
          confirm: "Supprimer le salon",
          danger: true,
          onconfirm: () => core.backend.deleteChannel({ channelId: c.id }),
        }),
    });
  }
  items.push({ kind: "separator" });
  items.push({ label: "Copier l'identifiant du salon", icon: IdCard, onclick: () => copyId(c.id) });
  return items;
}

export function categoryMenuItems(s: T.Server, k: T.Category, collapseAll: (v: boolean) => void): MenuItem[] {
  const items: MenuItem[] = [
    {
      label: "Marquer comme lu",
      icon: Check,
      onclick: () => {
        for (const c of s.channels.filter((x) => x.categoryId === k.id && (x.unread || x.mentionCount)))
          core.backend.markRead({ channelId: c.id, messageId: core.channels[c.id]?.messages.at(-1)?.id ?? "" });
      },
    },
    { kind: "separator" },
    { label: "Réduire la catégorie", checked: k.collapsed, keepOpen: false, onclick: () => core.backend.setCategoryCollapsed({ categoryId: k.id, collapsed: !k.collapsed }) },
    { label: "Réduire toutes les catégories", onclick: () => collapseAll(true) },
  ];
  if (core.can(s.id, "MANAGE_CHANNELS")) {
    items.push({ kind: "separator" });
    items.push({ label: "Modifier la catégorie", icon: Settings, onclick: () => openCategorySettings(s.id, k.id) });
    const order = [...s.categories].sort((a, b) => a.position - b.position);
    const at = order.findIndex((x) => x.id === k.id);
    if (at > 0) items.push({ label: "Monter la catégorie", onclick: () => core.backend.moveCategory({ categoryId: k.id, position: at - 1 }) });
    if (at < order.length - 1) items.push({ label: "Descendre la catégorie", onclick: () => core.backend.moveCategory({ categoryId: k.id, position: at + 1 }) });
    items.push({
      label: "Supprimer la catégorie",
      icon: Trash2,
      danger: true,
      onclick: () =>
        ui.openModal(ConfirmModal, {
          title: "Supprimer la catégorie",
          text: `Supprimer « ${k.name} » ? Les salons qu'elle contient seront conservés, sans catégorie.`,
          confirm: "Supprimer",
          danger: true,
          onconfirm: () => core.backend.deleteCategory({ categoryId: k.id }),
        }),
    });
  }
  items.push({ kind: "separator" });
  items.push({ label: "Copier l'identifiant de la catégorie", icon: IdCard, onclick: () => copyId(k.id) });
  return items;
}

export function serverHeaderMenu(s: T.Server): MenuItem[] {
  const items: MenuItem[] = [];
  if (core.can(s.id, "CREATE_INVITE")) items.push({ label: "Inviter sur le serveur", icon: UserPlus, onclick: () => ui.openModal(ServerInviteModal, { server: s }) });
  if (core.can(s.id, "MANAGE_SERVER")) items.push({ label: "Paramètres du serveur", icon: Settings, onclick: () => openServerSettings(s.id) });
  if (core.can(s.id, "MANAGE_CHANNELS")) {
    items.push({ label: "Créer un salon", icon: Hash, onclick: () => openCreateChannel(s.id) });
    items.push({ label: "Créer une catégorie", icon: Folder, onclick: () => openCreateCategory(s.id) });
  }
  if (items.length) items.push({ kind: "separator" });
  if (core.can(s.id, "CHANGE_NICKNAME")) items.push({ label: "Mon profil sur ce serveur", icon: Pencil, onclick: () => openServerProfile(s.id) });
  items.push(muteServerItem(s));
  items.push(...hideMenu(s.id, s.name, s.hidden));
  items.push({ label: "Effacer mes messages ici", icon: Eraser, danger: true, onclick: () => openWipe(s.id, `le serveur ${s.name}`) });
  items.push({ kind: "separator" });
  items.push(leaveServerItem(s));
  items.push({ kind: "separator" });
  items.push({ label: "Copier l'identifiant du serveur", icon: IdCard, onclick: () => copyId(s.id) });
  return items;
}
