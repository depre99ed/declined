// Catalogue des décorations livrées avec l'appli : noms et classement seulement (aucun dessin ici).
import type { DecorationKind } from "../api/types";
import type { Collection, CollectionId, DecorItem } from "./types";

export const KINDS: { kind: DecorationKind; label: string; plural: string }[] = [
  { kind: "avatar_frame", label: "Cadre d'avatar", plural: "Cadres d'avatar" },
  { kind: "profile_effect", label: "Effet de profil", plural: "Effets de profil" },
  { kind: "nameplate", label: "Plaque", plural: "Plaques" },
  { kind: "name_style", label: "Style de pseudo", plural: "Styles de pseudo" },
  { kind: "banner", label: "Bannière", plural: "Bannières" },
];

export const COLLECTIONS: Collection[] = [
  { id: "vepres", name: "Vêpres", about: "Pierre, plomb et lames : du trait fin, blanc os sur noir, un seul rouge.", hero: { banner: "nef", frame: "vesperal", effect: "nuee", nameplate: "grille", nameStyle: "sang" } },
  { id: "encre", name: "Encre vive", about: "Un pinceau trop chargé, un geste, pas de retouche. Le vermillon signe.", hero: { banner: "mont", frame: "enso", effect: "goutte", nameplate: "trait-sec", nameStyle: "vermillon" } },
  { id: "tube", name: "Tube cathodique", about: "Gros pixels, phosphore ambre et cartouches qu'on souffle.", hero: { banner: "relief", frame: "serpent", effect: "parasites", nameplate: "niveau-un", nameStyle: "phosphore" } },
  { id: "fonds", name: "Grands fonds", about: "Là où la seule lumière est celle que les bêtes fabriquent.", hero: { banner: "fosse", frame: "meduse", effect: "banc", nameplate: "lanterne", nameStyle: "plancton" } },
  { id: "bombe", name: "Bombe", about: "Stickers, coulures et ruban de chantier : collé vite, resté longtemps.", hero: { banner: "palissade", frame: "stickers", effect: "coulures", nameplate: "ruban", nameStyle: "flop" } },
  { id: "sousbois", name: "Sous-bois", about: "Planches d'herbier : fougères, ronces et champignons, dessinés à la feuille près.", hero: { banner: "clairiere", frame: "fougeres", effect: "feuilles", nameplate: "rosee", nameStyle: "mousse" } },
  { id: "celeste", name: "Cabinet céleste", about: "Laiton gradué, cartes du ciel et rouages qui tournent à l'heure.", hero: { banner: "planetaire", frame: "astrolabe", effect: "constellations", nameplate: "ecliptique", nameStyle: "laiton" } },
  { id: "temps", name: "Gros temps", about: "Fronts froids, foudre et pluie battante, vus depuis la carte météo.", hero: { banner: "cellule", frame: "foudre", effect: "averse", nameplate: "isobares", nameStyle: "arc" } },
];

const c = (collection: CollectionId, kind: DecorationKind, list: [id: string, name: string, tint?: string][]): DecorItem[] =>
  list.map(([id, name, tint]) => ({ id, name, kind, collection, tint }));

export const ITEMS: DecorItem[] = [
  // Cadres
  ...c("vepres", "avatar_frame", [["vesperal", "Vespéral"], ["rosace", "Rosace"], ["lames", "Lames"]]),
  ...c("encre", "avatar_frame", [["enso", "Ensō"], ["carpes", "Deux carpes"], ["griffes", "Coups de griffe"]]),
  ...c("tube", "avatar_frame", [["serpent", "Serpent"], ["brasier", "Brasier 8 bits"], ["poste", "Vieux poste"]]),
  ...c("fonds", "avatar_frame", [["meduse", "Méduse"], ["tentacules", "Tentacules"]]),
  ...c("bombe", "avatar_frame", [["stickers", "Planche de stickers"], ["couronne", "Couronne"]]),
  ...c("sousbois", "avatar_frame", [["fougeres", "Fougères"], ["ronces", "Ronces"], ["cercle-de-fees", "Cercle de fées"]]),
  ...c("celeste", "avatar_frame", [["astrolabe", "Astrolabe"], ["phases", "Phases"]]),
  ...c("temps", "avatar_frame", [["foudre", "Foudre"], ["cumulus", "Averse locale"]]),
  // Effets
  ...c("vepres", "profile_effect", [["nuee", "Nuée"]]),
  ...c("encre", "profile_effect", [["goutte", "Goutte à goutte"]]),
  ...c("tube", "profile_effect", [["parasites", "Parasites"], ["phalenes", "Phalènes"]]),
  ...c("fonds", "profile_effect", [["banc", "Banc de poissons"], ["derive", "Dérive"]]),
  ...c("bombe", "profile_effect", [["coulures", "Coulures"]]),
  ...c("sousbois", "profile_effect", [["feuilles", "Feuilles mortes"]]),
  ...c("celeste", "profile_effect", [["constellations", "Constellations"]]),
  ...c("temps", "profile_effect", [["averse", "Averse"], ["poudrerie", "Poudrerie"]]),
  // Plaques
  ...c("vepres", "nameplate", [["grille", "Grille", "#1d1a1b"], ["epines", "Épines", "#2a0c10"]]),
  ...c("encre", "nameplate", [["trait-sec", "Trait sec", "#1b1a18"], ["sceau", "Sceau", "#2b0f09"]]),
  ...c("tube", "nameplate", [["niveau-un", "Niveau 1", "#14202e"], ["balayage", "Balayage", "#231804"]]),
  ...c("fonds", "nameplate", [["lanterne", "Lanterne", "#06202b"], ["ressac", "Ressac", "#07222e"]]),
  ...c("bombe", "nameplate", [["ruban", "Ruban", "#211c04"], ["bombage", "Bombage", "#1c2207"]]),
  ...c("sousbois", "nameplate", [["rosee", "Rosée", "#101c13"], ["champignons", "Champignons", "#231509"]]),
  ...c("celeste", "nameplate", [["ecliptique", "Écliptique", "#141826"], ["lunaison", "Lunaison", "#12141c"]]),
  ...c("temps", "nameplate", [["isobares", "Isobares", "#101b24"], ["front", "Front orageux", "#151d25"]]),
  // Styles de pseudo
  ...c("vepres", "name_style", [["sang", "Sang"], ["argent", "Argent"]]),
  ...c("encre", "name_style", [["vermillon", "Vermillon"], ["lavis", "Lavis"]]),
  ...c("tube", "name_style", [["phosphore", "Phosphore"], ["decalage", "Décalage"]]),
  ...c("fonds", "name_style", [["plancton", "Plancton"], ["corail", "Corail"]]),
  ...c("bombe", "name_style", [["flop", "Flop"], ["marqueur", "Marqueur"]]),
  ...c("sousbois", "name_style", [["mousse", "Mousse"], ["ecorce", "Écorce"]]),
  ...c("celeste", "name_style", [["laiton", "Laiton"], ["ephemeride", "Éphéméride"]]),
  ...c("temps", "name_style", [["arc", "Arc électrique"], ["givre", "Givre"]]),
  // Bannières
  ...c("vepres", "banner", [["nef", "La nef"]]),
  ...c("encre", "banner", [["mont", "Mont et soleil"]]),
  ...c("tube", "banner", [["relief", "Relief vectoriel"], ["mire", "Mire"]]),
  ...c("fonds", "banner", [["fosse", "La fosse"]]),
  ...c("bombe", "banner", [["palissade", "Palissade"]]),
  ...c("sousbois", "banner", [["clairiere", "Clairière"], ["herbier", "Herbier"]]),
  ...c("celeste", "banner", [["planetaire", "Planétaire"], ["carte-du-ciel", "Carte du ciel"]]),
  ...c("temps", "banner", [["cellule", "Cellule orageuse"], ["carte-meteo", "Carte météo"]]),
];

// Map (et non objet) : un identifiant reçu d'un autre appareil ne peut jamais tomber sur « constructor » & co.
const BY_ID = new Map(ITEMS.map((i) => [i.id, i]));
export const itemById = (id: string): DecorItem | undefined => BY_ID.get(id);
export const collectionById = (id: CollectionId): Collection => COLLECTIONS.find((x) => x.id === id)!;
export const kindLabel = (k: DecorationKind): string => KINDS.find((x) => x.kind === k)!.label;
