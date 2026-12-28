// Journal des actions : phrase, icône et genre de chaque action envoyée par le cœur (engine/moderation.rs).
import type { Component } from "svelte";
import { ArrowDownUp, Ban, Clock, Crown, Gavel, Hash, Folder, House, Pencil, Smile, Tag, Trash2, UserMinus, UserPlus, Volume2, Sticker, LinkIcon } from "../icons";

export interface AuditAction {
  /** Dans le filtre. */
  label: string;
  /** « Untel … cible ». */
  verb: string;
  icon: Component<any>;
  /** Création, modification ou retrait : la seule chose que la couleur dit. */
  kind: "add" | "edit" | "remove";
}

export const AUDIT_ACTIONS: Record<string, AuditAction> = {
  server_update: { label: "Modifier le serveur", verb: "a modifié le serveur", icon: House, kind: "edit" },
  owner_transfer: { label: "Céder le serveur", verb: "a cédé le serveur à", icon: Crown, kind: "edit" },
  channel_create: { label: "Créer un salon", verb: "a créé le salon", icon: Hash, kind: "add" },
  channel_update: { label: "Modifier un salon", verb: "a modifié le salon", icon: Hash, kind: "edit" },
  channel_delete: { label: "Supprimer un salon", verb: "a supprimé le salon", icon: Hash, kind: "remove" },
  category_create: { label: "Créer une catégorie", verb: "a créé la catégorie", icon: Folder, kind: "add" },
  category_update: { label: "Modifier une catégorie", verb: "a renommé la catégorie", icon: Folder, kind: "edit" },
  category_delete: { label: "Supprimer une catégorie", verb: "a supprimé la catégorie", icon: Folder, kind: "remove" },
  member_add: { label: "Faire entrer un membre", verb: "a fait entrer", icon: UserPlus, kind: "add" },
  member_nickname: { label: "Changer un pseudo", verb: "a changé le pseudo de", icon: Pencil, kind: "edit" },
  member_roles: { label: "Modifier les rôles d'un membre", verb: "a modifié les rôles de", icon: Tag, kind: "edit" },
  member_timeout: { label: "Exclure temporairement", verb: "a exclu temporairement", icon: Clock, kind: "remove" },
  member_timeout_end: { label: "Lever une exclusion", verb: "a levé l'exclusion de", icon: Clock, kind: "add" },
  member_kick: { label: "Expulser un membre", verb: "a expulsé", icon: UserMinus, kind: "remove" },
  member_ban: { label: "Bannir un membre", verb: "a banni", icon: Gavel, kind: "remove" },
  member_unban: { label: "Révoquer un bannissement", verb: "a révoqué le bannissement de", icon: Ban, kind: "add" },
  role_create: { label: "Créer un rôle", verb: "a créé le rôle", icon: Tag, kind: "add" },
  role_update: { label: "Modifier un rôle", verb: "a modifié le rôle", icon: Tag, kind: "edit" },
  role_reorder: { label: "Changer l'ordre des rôles", verb: "a changé l'ordre des rôles", icon: ArrowDownUp, kind: "edit" },
  role_delete: { label: "Supprimer un rôle", verb: "a supprimé le rôle", icon: Tag, kind: "remove" },
  emoji_create: { label: "Ajouter un émoji", verb: "a ajouté l'émoji", icon: Smile, kind: "add" },
  emoji_update: { label: "Renommer un émoji", verb: "a renommé l'émoji", icon: Smile, kind: "edit" },
  emoji_delete: { label: "Supprimer un émoji", verb: "a supprimé l'émoji", icon: Smile, kind: "remove" },
  sticker_create: { label: "Ajouter un autocollant", verb: "a ajouté l'autocollant", icon: Sticker, kind: "add" },
  sticker_delete: { label: "Supprimer un autocollant", verb: "a supprimé l'autocollant", icon: Sticker, kind: "remove" },
  sound_create: { label: "Ajouter un son", verb: "a ajouté le son", icon: Volume2, kind: "add" },
  sound_delete: { label: "Supprimer un son", verb: "a supprimé le son", icon: Volume2, kind: "remove" },
  webhook_create: { label: "Créer un webhook", verb: "a créé le webhook", icon: LinkIcon, kind: "add" },
  webhook_update: { label: "Modifier un webhook", verb: "a modifié le webhook", icon: LinkIcon, kind: "edit" },
  webhook_delete: { label: "Supprimer un webhook", verb: "a supprimé le webhook", icon: LinkIcon, kind: "remove" },
  message_delete: { label: "Supprimer un message", verb: "a supprimé un message de", icon: Trash2, kind: "remove" },
};
