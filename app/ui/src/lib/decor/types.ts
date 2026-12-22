// Types internes du catalogue de décorations.
import type { DecorationKind } from "../api/types";

export type CollectionId = "asile" | "rituel" | "satanique" | "cimetiere" | "video" | "foret" | "machine";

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
  /** Contenu qui peut heurter, dit simplement (tes amis le verront aussi). */
  notice?: string;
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

/** Un calque est dessiné une seule fois (SVG ou image → image à la bonne taille), puis seulement déplacé. */
export interface Layer {
  /** Dessin au trait, aux gabarits de `peinture.ts`. */
  svg?: string;
  /** Ou image livrée avec l'appli (adresse donnée par Vite). */
  src?: string;
  /** Retouche de l'image (syntaxe CSS `filter`) : pour en tirer une version éclairée, assombrie… */
  filter?: string;
  /** Partie gardée : seules les zones opaques de ce SVG restent visibles. */
  mask?: string;
  motion?: Motion;
  /** Calque absent de la version fixe (images intermédiaires d'une animation). */
  liveOnly?: boolean;
}

/** Effet de profil : dessin 2D, `t` en secondes. */
export interface EffectArt {
  /** Instant montré quand rien ne bouge. */
  poster: number;
  /** Images à charger avant de dessiner, données ensuite à `create` dans le même ordre. */
  images?: string[];
  create(w: number, h: number, images: HTMLImageElement[]): (ctx: CanvasRenderingContext2D, t: number) => void;
}

/** Contenu d'un module de collection (chargé à la demande). */
export interface ArtModule {
  layers: Record<string, () => Layer[]>;
  effects?: Record<string, EffectArt>;
}
