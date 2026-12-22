// Types internes du catalogue de décorations.
import type { DecorationKind } from "../api/types";

export type CollectionId = "encre" | "sousbois" | "temps" | "fonds" | "tube" | "celeste" | "vepres" | "bombe";

export interface DecorItem {
  /** Identifiant stable, sans préfixe ; la valeur portée est `builtin:<id>`. Ne jamais renommer. */
  id: string;
  name: string;
  kind: DecorationKind;
  collection: CollectionId;
  /** Teinte de la ligne sous une plaque (fondu vers la gauche). */
  tint?: string;
}

export interface Collection {
  id: CollectionId;
  name: string;
  /** Une phrase, pas un slogan. */
  about: string;
  /** Bannière et objets mis en avant en tête de boutique. */
  hero: { banner: string; frame: string; effect: string; nameplate: string; nameStyle: string };
}

/** Mouvement d'un calque : transform et opacity seulement (composé par le GPU, aucun nouveau dessin). */
export interface Motion {
  frames: Keyframe[];
  ms: number;
  easing?: string;
  alternate?: boolean;
  /** Avance de départ (0 à 1) pour désynchroniser les calques. */
  phase?: number;
  /** Point fixe de la transformation, en % du calque. */
  origin?: string;
}

/** Un calque est dessiné une seule fois (SVG → image), puis seulement déplacé. */
export interface Layer {
  svg: string;
  motion?: Motion;
  /** Calque absent de la version fixe (images intermédiaires d'une animation). */
  liveOnly?: boolean;
}

/** Effet de profil : dessin 2D, `t` en secondes. */
export interface EffectArt {
  /** Instant montré quand rien ne bouge. */
  poster: number;
  create(w: number, h: number): (ctx: CanvasRenderingContext2D, t: number) => void;
}

/** Contenu d'un module de collection (chargé à la demande). */
export interface ArtModule {
  layers: Record<string, () => Layer[]>;
  effects?: Record<string, EffectArt>;
}
