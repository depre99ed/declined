// Catalogue des décorations livrées avec l'appli : noms et classement seulement (aucune image ici).
import type { DecorationKind } from "../api/types";
import type { Collection, CollectionId, DecorItem } from "./types";

export const KINDS: { kind: DecorationKind; label: string; plural: string; short: string }[] = [
  { kind: "avatar_frame", label: "Cadre d'avatar", plural: "Cadres d'avatar", short: "Cadres" },
  { kind: "profile_effect", label: "Effet de profil", plural: "Effets de profil", short: "Effets" },
  { kind: "nameplate", label: "Plaque", plural: "Plaques", short: "Plaques" },
  { kind: "name_style", label: "Style de pseudo", plural: "Styles de pseudo", short: "Pseudos" },
  { kind: "banner", label: "Bannière", plural: "Bannières", short: "Bannières" },
];

export const COLLECTIONS: Collection[] = [
  { id: "asile", name: "Asile abandonné", about: "Peinture qui pèle, sangles usées et un dernier néon qui tient encore.", notice: "Images sanglantes", hero: { banner: "couloir", frame: "sangles", effect: "visiteurs", nameplate: "neon-mourant", nameStyle: "dossier" } },
  { id: "rituel", name: "Rituel occulte", about: "Les planches d'un grimoire taché de cire : craie, os et bougies noires.", notice: "Images sanglantes", hero: { banner: "cercle", frame: "bougies", effect: "fumee-et-papillons", nameplate: "sceau-de-cire", nameStyle: "rubrique" } },
  { id: "satanique", name: "Neuvième cercle", about: "Huile sombre, cornes et chair à vif, éclairées par la fosse.", notice: "Images sanglantes", hero: { banner: "trone", frame: "cornes", effect: "fosse-aux-mains", nameplate: "regard-du-bouc", nameStyle: "tison" } },
  { id: "cimetiere", name: "Cimetière gothique", about: "Pierres penchées et brume basse, photographiées à la pleine lune.", hero: { banner: "cathedrale", frame: "lierre-et-corbeaux", effect: "brume", nameplate: "lune-et-croix", nameStyle: "epitaphe" } },
  { id: "video", name: "Vidéo maudite", about: "Une cassette sans étiquette, une caméra d'escalier et quelqu'un au plafond.", hero: { banner: "camera-quatre", frame: "bande-magnetique", effect: "neige", nameplate: "signal-perdu", nameStyle: "trainee" } },
  { id: "foret", name: "Forêt maudite", about: "Encre noire et lavis : des bois où quelque chose se tient entre les troncs.", hero: { banner: "lisiere", frame: "ramures", effect: "racines", nameplate: "regards", nameStyle: "troncs" } },
  { id: "machine", name: "Chair et métal", about: "Aérographe gris froid : vertèbres, câbles et tendons soudés ensemble.", notice: "Images sanglantes", hero: { banner: "matrice", frame: "vertebres", effect: "tuyaux", nameplate: "pompe", nameStyle: "suture" } },
];

const c = (collection: CollectionId, kind: DecorationKind, list: [id: string, name: string, tint?: string][]): DecorItem[] =>
  list.map(([id, name, tint]) => ({ id, name, kind, collection, tint }));

// Identifiants retirés : encore portés par d'anciens profils, où ils n'affichent plus rien.
// Ne JAMAIS les reprendre pour une autre décoration.
//   arc argent astrolabe averse balayage banc bombage brasier carpes carte-du-ciel carte-meteo cellule
//   cercle-de-fees champignons clairiere constellations corail coulures couronne cumulus decalage derive
//   ecliptique ecorce enso ephemeride epines feuilles flop fosse foudre fougeres front givre goutte griffes
//   grille herbier isobares laiton lames lanterne lavis lunaison marqueur meduse mire mont mousse nef niveau-un
//   nuee palissade parasites phalenes phases phosphore plancton planetaire poste poudrerie relief ressac ronces
//   rosace rosee ruban sang sceau serpent stickers tentacules trait-sec vermillon vesperal
export const ITEMS: DecorItem[] = [
  // Cadres
  ...c("asile", "avatar_frame", [["sangles", "Sangles"], ["carrelage", "Carrelage"], ["barbeles", "Barbelés"], ["seringues", "Seringues"]]),
  ...c("rituel", "avatar_frame", [["bougies", "Bougies noires"], ["ossuaire", "Ossuaire"], ["oeil-de-la-main", "L'œil dans la main"], ["poupee-et-epingles", "Poupée et épingles"]]),
  ...c("satanique", "avatar_frame", [["cornes", "Cornes"], ["crocs", "Crocs"], ["braises", "Braises"], ["griffes-du-demon", "Griffes du démon"]]),
  ...c("cimetiere", "avatar_frame", [["fer-forge", "Fer forgé"], ["ailes-de-pierre", "Ailes de pierre"], ["lierre-et-corbeaux", "Lierre et corbeaux"], ["couronne-mortuaire", "Couronne mortuaire"]]),
  ...c("video", "avatar_frame", [["bande-magnetique", "Bande magnétique"], ["ecran-brise", "Écran brisé"], ["visages", "Visages"], ["cassette", "Cassette"]]),
  ...c("foret", "avatar_frame", [["ramures", "Ramures"], ["brindilles-et-os", "Brindilles et os"], ["ecorce-aux-yeux", "L'écorce aux yeux"]]),
  ...c("machine", "avatar_frame", [["vertebres", "Vertèbres"], ["cables-et-tendons", "Câbles et tendons"], ["machoire", "Mâchoire"]]),
  // Effets
  ...c("asile", "profile_effect", [["visiteurs", "Visiteurs"]]),
  ...c("rituel", "profile_effect", [["fumee-et-papillons", "Fumée et papillons"]]),
  ...c("satanique", "profile_effect", [["fosse-aux-mains", "La fosse aux mains"]]),
  ...c("cimetiere", "profile_effect", [["brume", "Brume"]]),
  ...c("video", "profile_effect", [["neige", "Neige"]]),
  ...c("foret", "profile_effect", [["racines", "Racines"]]),
  ...c("machine", "profile_effect", [["tuyaux", "Tuyaux"]]),
  // Plaques
  ...c("asile", "nameplate", [["neon-mourant", "Néon mourant", "#10171a"], ["traces-de-mains", "Traces de mains", "#141a18"], ["camisole", "Camisole", "#161a17"]]),
  ...c("rituel", "nameplate", [["sceau-de-cire", "Sceau de cire", "#1c100c"], ["procession", "Procession", "#17130e"], ["grimoire", "Grimoire", "#18120d"]]),
  ...c("satanique", "nameplate", [["regard-du-bouc", "Regard du bouc", "#1a0b07"], ["coeur-cloue", "Cœur cloué", "#1c0a08"], ["pentacle", "Pentacle", "#1a0907"]]),
  ...c("cimetiere", "nameplate", [["lune-et-croix", "Lune et croix", "#121519"], ["main-de-marbre", "Main de marbre", "#131415"], ["lanterne-funeraire", "Lanterne funéraire", "#12151a"]]),
  ...c("video", "nameplate", [["signal-perdu", "Signal perdu", "#101418"], ["judas", "Judas", "#12110e"], ["derriere-toi", "Derrière toi", "#0f1213"]]),
  ...c("foret", "nameplate", [["regards", "Regards", "#0f1312"], ["totems", "Totems", "#131412"]]),
  ...c("machine", "nameplate", [["pompe", "La pompe", "#121417"], ["oeil-mecanique", "Œil mécanique", "#101214"]]),
  // Styles de pseudo
  ...c("asile", "name_style", [["dossier", "Dossier"], ["ongles", "Ongles"]]),
  ...c("rituel", "name_style", [["rubrique", "Rubrique"], ["taille-douce", "Taille-douce"]]),
  ...c("satanique", "name_style", [["tison", "Tison"], ["saignee", "Saignée"]]),
  ...c("cimetiere", "name_style", [["epitaphe", "Épitaphe"], ["feu-follet", "Feu follet"]]),
  ...c("video", "name_style", [["trainee", "Traînée"], ["temoin", "Témoin rouge"]]),
  ...c("foret", "name_style", [["troncs", "Entre les troncs"], ["branche-morte", "Branche morte"]]),
  ...c("machine", "name_style", [["suture", "Suture"], ["acier", "Acier froid"]]),
  // Bannières
  ...c("asile", "banner", [["couloir", "Le couloir"], ["cellule-capitonnee", "Cellule capitonnée"], ["morgue", "La morgue"]]),
  ...c("rituel", "banner", [["cercle", "Le cercle"], ["cabinet", "Le cabinet"], ["autel", "L'autel"]]),
  ...c("satanique", "banner", [["trone", "Le trône"], ["gueule", "La gueule"], ["cathedrale-de-chair", "Cathédrale de chair"]]),
  ...c("cimetiere", "banner", [["cathedrale", "La cathédrale"], ["ange", "L'ange"], ["crypte", "La crypte"]]),
  ...c("video", "banner", [["camera-quatre", "Caméra 4"], ["salon", "Le salon"], ["vision-nocturne", "Vision nocturne"]]),
  ...c("foret", "banner", [["lisiere", "La lisière"], ["bete", "La bête"]]),
  ...c("machine", "banner", [["matrice", "La matrice"], ["nef-vertebrale", "Nef vertébrale"]]),
];

// Map (et non objet) : un identifiant reçu d'un autre appareil ne peut jamais tomber sur « constructor » & co.
const BY_ID = new Map(ITEMS.map((i) => [i.id, i]));
export const itemById = (id: string): DecorItem | undefined => BY_ID.get(id);
export const collectionById = (id: CollectionId): Collection => COLLECTIONS.find((x) => x.id === id)!;
export const kindLabel = (k: DecorationKind): string => KINDS.find((x) => x.kind === k)!.label;
