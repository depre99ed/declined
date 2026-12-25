// État de l'interface : fenêtres modales, menus contextuels, popouts de profil, notifications.
import { haptic } from "../util/haptics";
import { here } from "../util/platform";
import type { Component } from "svelte";
import type * as T from "../api/types";

export type MenuItem =
  | {
      kind?: "item";
      id?: string;
      label: string;
      icon?: Component<any>;
      /** Petit texte gris sous le libellé (ex. « Tous les messages »). */
      hint?: string;
      danger?: boolean;
      disabled?: boolean;
      /** Case à cocher à droite. */
      checked?: boolean;
      /** Bouton radio à droite. */
      radio?: boolean;
      /** Pastille de statut à gauche (sélecteur de statut). */
      status?: T.Status;
      /** Pastille de couleur (rôles). */
      color?: string | null;
      submenu?: MenuItem[];
      onclick?: (e: MouseEvent | KeyboardEvent) => void;
      /** Le menu reste ouvert après le clic (cases à cocher). */
      keepOpen?: boolean;
    }
  | { kind: "separator" }
  /** Curseur (volume d'une personne…) : le menu reste ouvert. */
  | { kind: "slider"; title: string; value: number; min: number; max: number; format?: (v: number) => string; oninput: (v: number) => void }
  | { kind: "reactions"; emojis: T.EmojiRef[]; onpick: (e: T.EmojiRef) => void };

/** Téléphone : ce que montre le haut de la feuille, au-dessus des entrées. */
export interface MenuHead {
  title: string;
  image?: string | null;
  initials?: string;
  /** Image ronde (personne) plutôt que carré arrondi (serveur). */
  round?: boolean;
  /** Serveur : qui est là, et combien nous sommes. */
  online?: number;
  members?: number;
  /** Raccourcis en grands boutons, sous le titre. */
  tiles?: Extract<MenuItem, { label: string }>[];
}

export interface ContextMenuState {
  x: number;
  y: number;
  items: MenuItem[];
  /** Pour l'accessibilité. */
  label: string;
  /** Téléphone : titre et image de la feuille ; `null` : aucun titre. */
  head?: MenuHead | null;
}

export interface ModalEntry {
  id: number;
  component: Component<any>;
  props: Record<string, unknown>;
}

export interface Toast {
  id: number;
  level: "info" | "warning" | "error" | "success";
  text: string;
}

export interface ProfilePopoutState {
  userId: T.Id;
  serverId?: T.Id | null;
  anchor: DOMRect;
  side: "right" | "left" | "top" | "bottom";
}

let nextId = 1;

class UiStore {
  contextMenu = $state<ContextMenuState | null>(null);
  modals = $state<ModalEntry[]>([]);
  toasts = $state<Toast[]>([]);
  profile = $state<ProfilePopoutState | null>(null);
  /** Clé du popout ouvert (un seul à la fois, comme Discord). */
  popout = $state<string | null>(null);
  /** Lien externe en attente de confirmation. */
  pendingLink = $state<string | null>(null);
  /** Micro coupé / son coupé (barre utilisateur). */
  micMuted = $state(false);
  deafened = $state(false);

  openContextMenu(e: MouseEvent, items: MenuItem[], label = "Menu", head?: MenuHead | null) {
    e.preventDefault();
    e.stopPropagation();
    this.popout = null;
    this.profile = null;
    this.contextMenu = { x: e.clientX, y: e.clientY, items, label, head };
  }

  /** Ouvre un menu sous un élément (menu du serveur, bouton « … »). */
  openMenuAt(rect: DOMRect, items: MenuItem[], label = "Menu", alignRight = false) {
    this.contextMenu = { x: alignRight ? rect.right - 220 : rect.left, y: rect.bottom + 8, items, label };
  }

  closeContextMenu() {
    this.contextMenu = null;
  }

  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  openModal(component: Component<any>, props: Record<string, unknown> = {}): number {
    const id = nextId++;
    this.contextMenu = null;
    this.popout = null;
    this.profile = null;
    this.modals.push({ id, component, props });
    return id;
  }

  closeModal(id?: number) {
    if (id === undefined) this.modals.pop();
    else this.modals = this.modals.filter((m) => m.id !== id);
  }

  toast(level: Toast["level"], text: string, ms = 4000) {
    if (level === "error") haptic("erreur");
    const id = nextId++;
    this.toasts.push({ id, level, text: here(text) });
    if (this.toasts.length > 4) this.toasts.shift();
    setTimeout(() => this.dismissToast(id), ms);
  }

  dismissToast(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  openProfile(userId: T.Id, anchor: Element, side: ProfilePopoutState["side"] = "right", serverId?: T.Id | null) {
    if (this.profile?.userId === userId) {
      this.profile = null;
      return;
    }
    this.contextMenu = null;
    this.popout = null;
    this.profile = { userId, anchor: anchor.getBoundingClientRect(), side, serverId };
  }

  togglePopout(key: string) {
    this.popout = this.popout === key ? null : key;
    if (this.popout) {
      this.contextMenu = null;
      this.profile = null;
    }
  }

  /** Verrouillage : ferme tout ce qui est ouvert. */
  reset() {
    this.contextMenu = null;
    this.modals = [];
    this.toasts = [];
    this.profile = null;
    this.popout = null;
    this.pendingLink = null;
  }

  openLink(href: string) {
    this.pendingLink = href;
  }

}

export const ui = new UiStore();
