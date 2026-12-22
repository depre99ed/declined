// Lecture et changement des décorations portées.
import type * as T from "../api/types";
import { core, errorText } from "../state/core.svelte";
import { ui } from "../state/ui.svelte";
import { itemById } from "./catalog";
import { creations } from "./creations.svelte";
import type { Collection, DecorItem } from "./types";

export type StyleField = "avatarFrame" | "profileEffect" | "nameplate" | "nameStyle" | "banner";
export const FIELD: Record<T.DecorationKind, StyleField> = {
  avatar_frame: "avatarFrame",
  profile_effect: "profileEffect",
  nameplate: "nameplate",
  name_style: "nameStyle",
  banner: "banner",
};

/** Décoration prête à afficher : dessin livré avec l'appli, ou image importée. */
export type Resolved = { type: "builtin"; item: DecorItem } | { type: "custom"; id: T.Id; url: string; mime: string };

/** Traduit une valeur portée. Identifiant inconnu, mauvais type ou image absente : null (rien n'est affiché). */
export function resolve(value: string | null | undefined, kind: T.DecorationKind, custom?: Record<T.Id, T.BlobRef>): Resolved | null {
  if (!value) return null;
  if (value.startsWith("builtin:")) {
    const item = itemById(value.slice(8));
    return item?.kind === kind ? { type: "builtin", item } : null;
  }
  if (value.startsWith("custom:") && kind !== "name_style") {
    const id = value.slice(7);
    // Brouillon de l'éditeur de profil : ma création n'est pas encore dans `custom`.
    const ref = custom && Object.hasOwn(custom, id) ? custom[id] : creations.find(id);
    return ref?.url ? { type: "custom", id, url: ref.url, mime: ref.mime } : null;
  }
  return null;
}

export function worn(style: T.ProfileStyle | null | undefined, kind: T.DecorationKind): Resolved | null {
  return resolve(style?.[FIELD[kind]], kind, style?.custom);
}

/** Décorations d'une personne (moi compris). */
export function styleOf(userId: T.Id | null | undefined): T.ProfileStyle | undefined {
  if (!userId) return undefined;
  return core.isMe(userId) ? core.me?.style : core.users[userId]?.style;
}

export const isWorn = (value: string, kind: T.DecorationKind): boolean => core.me?.style?.[FIELD[kind]] === value;

/** Porter (`value`) ou retirer (`null`) une décoration sur mon profil. */
export async function wear(kind: T.DecorationKind, value: string | null): Promise<boolean> {
  try {
    core.me = await core.backend.updateProfile({ style: { [FIELD[kind]]: value } });
    return true;
  } catch (e) {
    ui.toast("error", errorText(e));
    return false;
  }
}

/** Les cinq décorations qui forment l'ensemble d'une collection. */
export const setOf = (c: Collection): Record<StyleField, string> => ({
  avatarFrame: "builtin:" + c.hero.frame,
  profileEffect: "builtin:" + c.hero.effect,
  nameplate: "builtin:" + c.hero.nameplate,
  nameStyle: "builtin:" + c.hero.nameStyle,
  banner: "builtin:" + c.hero.banner,
});
export const isSetWorn = (c: Collection): boolean => Object.entries(setOf(c)).every(([k, v]) => core.me?.style?.[k as StyleField] === v);

/** Porter ou retirer plusieurs décorations d'un coup (un seul envoi aux amis). */
export async function wearAll(style: Partial<Record<StyleField, string | null>>): Promise<boolean> {
  try {
    core.me = await core.backend.updateProfile({ style });
    return true;
  } catch (e) {
    ui.toast("error", errorText(e));
    return false;
  }
}
