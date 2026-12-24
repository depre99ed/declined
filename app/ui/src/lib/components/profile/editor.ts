import type { DecorationKind, ProfileStyle } from "../../api/types";

/** Page ouverte à l'arrivée dans l'éditeur de profil. */
export type EditorPanel = "info" | "decor" | "look";

/**
 * Contrat de la case « Décorations » de l'éditeur, remplie par src/lib/decor/DecorPicker.svelte :
 *  - `style` : décorations du brouillon (pas encore enregistrées) ;
 *  - `onpick` : porter (valeur) ou retirer (null) ; l'éditeur enregistre avec le reste du profil.
 */
export interface DecorPickerProps {
  style: ProfileStyle;
  onpick: (kind: DecorationKind, value: string | null) => void;
}

export const STYLE_KEY: Record<DecorationKind, "avatarFrame" | "profileEffect" | "nameplate" | "nameStyle" | "banner"> = {
  avatar_frame: "avatarFrame",
  profile_effect: "profileEffect",
  nameplate: "nameplate",
  name_style: "nameStyle",
  banner: "banner",
};
