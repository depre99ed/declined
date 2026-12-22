// Libellés français des permissions et règles de hiérarchie (mêmes règles que le cœur, server_state.rs).
import type { Id, Permission, Role, Server } from "../api/types";
import { core } from "../state/core.svelte";

export interface PermInfo {
  id: Permission;
  label: string;
  text: string;
  /** Texte dans un salon, quand il diffère de celui du serveur. */
  channelText?: string;
  scope: "server" | "text" | "voice" | "both";
}

export const PERMISSION_GROUPS: { title: string; perms: PermInfo[] }[] = [
  {
    title: "Permissions générales de serveur",
    perms: [
      { id: "VIEW_CHANNEL", label: "Voir les salons", text: "Permet aux membres de voir les salons par défaut, sauf les salons privés.", channelText: "Permet de voir ce salon.", scope: "both" },
      { id: "MANAGE_CHANNELS", label: "Gérer les salons", text: "Permet aux membres de créer, modifier ou supprimer des salons.", channelText: "Permet de modifier ou supprimer ce salon.", scope: "both" },
      { id: "MANAGE_ROLES", label: "Gérer les rôles", text: "Permet aux membres de créer des rôles et de modifier ou supprimer ceux placés sous leur rôle le plus élevé. Permet aussi de changer les permissions des salons auxquels ils ont accès.", channelText: "Permet de changer les permissions de ce salon.", scope: "both" },
      { id: "MANAGE_EXPRESSIONS", label: "Gérer les émojis et les sons", text: "Permet aux membres d'ajouter ou supprimer les émojis et les sons du serveur.", scope: "server" },
      { id: "MANAGE_SERVER", label: "Gérer le serveur", text: "Permet aux membres de changer le nom, l'icône et la bannière du serveur, et de voir toutes les invitations.", scope: "server" },
      { id: "VIEW_AUDIT_LOG", label: "Voir le journal des actions", text: "Permet de voir qui a changé quoi sur ce serveur, sauf dans les salons auxquels le membre n'a pas accès.", scope: "server" },
    ],
  },
  {
    title: "Permissions des membres",
    perms: [
      { id: "CREATE_INVITE", label: "Créer une invitation", text: "Permet aux membres d'inviter de nouvelles personnes sur ce serveur.", channelText: "Permet d'inviter des personnes dans ce salon.", scope: "both" },
      { id: "CHANGE_NICKNAME", label: "Changer le pseudo", text: "Permet aux membres de changer leur propre pseudo, un nom propre à ce serveur.", scope: "server" },
      { id: "MANAGE_NICKNAMES", label: "Gérer les pseudos", text: "Permet aux membres de changer le pseudo des autres membres.", scope: "server" },
      { id: "KICK_MEMBERS", label: "Expulser des membres", text: "Permet de retirer des membres du serveur. Ils pourront revenir avec une nouvelle invitation.", scope: "server" },
      { id: "BAN_MEMBERS", label: "Bannir des membres", text: "Permet de retirer des membres du serveur et de les empêcher de revenir.", scope: "server" },
      { id: "MODERATE_MEMBERS", label: "Exclure temporairement des membres", text: "Permet d'empêcher un membre d'écrire, de réagir et de rejoindre un salon vocal pendant un temps choisi.", scope: "server" },
      { id: "ALLOW_UNOFFICIAL_CLIENTS", label: "Utiliser une version non officielle", text: "Accepte les membres dont l'appli n'est pas une version officielle signée, même si le serveur les refuse.", scope: "server" },
    ],
  },
  {
    title: "Permissions des salons textuels",
    perms: [
      { id: "SEND_MESSAGES", label: "Envoyer des messages", text: "Permet aux membres d'écrire dans les salons textuels.", channelText: "Permet d'écrire dans ce salon.", scope: "text" },
      { id: "SEND_IN_THREADS", label: "Envoyer des messages dans les fils", text: "Permet aux membres d'écrire dans les fils.", scope: "text" },
      { id: "CREATE_THREADS", label: "Créer des fils", text: "Permet aux membres d'ouvrir un fil à partir d'un message ou d'un salon.", scope: "text" },
      { id: "ATTACH_FILES", label: "Joindre des fichiers", text: "Permet aux membres d'envoyer des images, des vidéos et d'autres fichiers.", scope: "text" },
      { id: "ADD_REACTIONS", label: "Ajouter des réactions", text: "Permet de réagir aux messages avec un émoji.", scope: "text" },
      { id: "USE_EXTERNAL_EMOJIS", label: "Utiliser des émojis externes", text: "Permet d'utiliser les émojis d'autres serveurs.", scope: "text" },
      { id: "MENTION_EVERYONE", label: "Mentionner @everyone et tous les rôles", text: "Permet de prévenir tous les membres d'un coup avec @everyone ou @here, et de mentionner n'importe quel rôle.", scope: "text" },
      { id: "MANAGE_MESSAGES", label: "Gérer les messages", text: "Permet de supprimer les messages des autres membres.", scope: "text" },
      { id: "PIN_MESSAGES", label: "Épingler des messages", text: "Permet d'épingler ou de désépingler un message.", scope: "text" },
      { id: "MANAGE_THREADS", label: "Gérer les fils", text: "Permet de renommer ou d'archiver les fils des autres.", scope: "text" },
      { id: "READ_HISTORY", label: "Voir les anciens messages", text: "Permet de lire les messages envoyés avant son arrivée. Sans elle, un membre ne voit que les messages reçus depuis.", scope: "text" },
    ],
  },
  {
    title: "Permissions des salons vocaux",
    perms: [
      { id: "CONNECT", label: "Se connecter", text: "Permet aux membres de rejoindre les salons vocaux.", channelText: "Permet de rejoindre ce salon vocal.", scope: "voice" },
      { id: "SPEAK", label: "Parler", text: "Permet de parler dans les salons vocaux. Sans elle, les membres peuvent seulement écouter.", scope: "voice" },
      { id: "VIDEO", label: "Vidéo", text: "Permet d'activer sa caméra ou de partager son écran.", scope: "voice" },
      { id: "PRIORITY_SPEAKER", label: "Voix prioritaire", text: "Baisse le volume des autres quand ce membre parle.", scope: "voice" },
      { id: "MUTE_MEMBERS", label: "Rendre les membres muets", text: "Permet de couper le micro des autres pour tout le salon.", scope: "voice" },
      { id: "DEAFEN_MEMBERS", label: "Mettre des membres en sourdine", text: "Permet de couper le son reçu par d'autres membres.", scope: "voice" },
      { id: "MOVE_MEMBERS", label: "Déplacer des membres", text: "Permet de déconnecter d'autres membres d'un salon vocal.", scope: "voice" },
    ],
  },
  {
    title: "Permissions avancées",
    perms: [{ id: "ADMINISTRATOR", label: "Administrateur", text: "Donne toutes les permissions et ignore les restrictions des salons. À réserver aux personnes de confiance.", scope: "server" }],
  },
];

/** Rôles du plus haut au plus bas, @everyone exclu. */
export function rankedRoles(s: Server): Role[] {
  return s.roles.filter((r) => r.id !== s.id).sort((a, b) => b.position - a.position);
}

/** Rang : 0 = propriétaire, 1 = rôle du haut, Infinity = aucun rôle. */
export function memberRank(s: Server, userId: Id): number {
  if (s.ownerId === userId) return 0;
  const roles = s.members.find((m) => m.userId === userId)?.roleIds ?? [];
  const i = rankedRoles(s).findIndex((r) => roles.includes(r.id));
  return i < 0 ? Infinity : i + 1;
}

export const isOwner = (s: Server) => core.isMe(s.ownerId);

/** Puis-je modifier, donner ou retirer ce rôle ? (strictement sous mon rôle le plus haut) */
export function canManageRole(s: Server, role: Role): boolean {
  if (!core.can(s.id, "MANAGE_ROLES")) return false;
  if (isOwner(s) || role.id === s.id) return true;
  return memberRank(s, core.me?.userId ?? "") < rankedRoles(s).findIndex((r) => r.id === role.id) + 1;
}

/** Puis-je agir sur ce membre ? (jamais sur le propriétaire ni sur un membre de rang égal ou supérieur) */
export function outranks(s: Server, userId: Id): boolean {
  if (userId === s.ownerId || core.isMe(userId)) return false;
  return isOwner(s) || memberRank(s, core.me?.userId ?? "") < memberRank(s, userId);
}

/** On ne peut pas accorder une permission qu'on n'a pas. */
export const canGrant = (s: Server, p: Permission) => isOwner(s) || core.can(s.id, p);
