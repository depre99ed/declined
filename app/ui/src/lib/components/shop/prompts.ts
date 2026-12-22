// Prompts prêts à donner à n'importe quelle IA d'images. L'idée de la personne y est insérée ; le reste décrit
// exactement ce que l'appli attend. Ce que l'IA rate le plus souvent (transparence, trou) est rattrapé par prepare.ts.
import type { CustomKind } from "./templates";

const GREEN = "Si tu ne sais pas faire de vraie transparence, remplis ces zones d'un vert pur uni #00FF00, sans ombre, reflet ni dégradé vert, et n'utilise ce vert nulle part ailleurs. Ne dessine jamais de damier gris et blanc.";
const END = `Qualité : illustration originale et très travaillée, lumière soignée, matières crédibles, silhouettes nettes et contrastées, lisible même en tout petit. Choisis le style qui va le mieux à mon idée, sauf si j'en demande un.
Interdit : texte, lettres, chiffres, logo, signature, filigrane, bordure autour de l'image, personnage ou marque qui existe déjà.
Génère directement l'image, une seule, en PNG et dans la meilleure définition possible.`;

export const PROMPTS: Record<CustomKind, { example: string; body: string }> = {
  avatar_frame: {
    example: "des ronces noires et un corbeau",
    body: `Crée un cadre décoratif pour une photo de profil ronde.

{IDEE}

Composition : image carrée. Un anneau fait d'objets, de matières ou de créatures en rapport avec mon idée, autour d'un grand TROU ROND PARFAITEMENT VIDE, bien centré, dont le diamètre fait les trois quarts de la largeur de l'image. La photo se placera dans ce trou : n'y mets rien, ni visage ni décor. L'anneau est épais, riche et irrégulier, avec un élément marquant d'un côté ; un seul détail peut mordre un peu sur le trou. Tout l'anneau tient dans l'image, avec une petite marge.
Fond : transparent, à l'extérieur de l'anneau ET dans le trou. ${GREEN}
${END}`,
  },
  nameplate: {
    example: "un loup sous la pleine lune",
    body: `Crée une plaque : le fond décoratif, très allongé, d'une ligne où s'affiche un pseudo.

{IDEE}

Composition : image en paysage, la plus large possible. Seul un bandeau quatre fois plus large que haut, au milieu de la hauteur, sera gardé : TOUT le sujet doit tenir dans ce bandeau, sans rien d'important au-dessus ni en dessous. Le sujet est dans la moitié DROITE. La moitié gauche reste très sombre et presque vide, car le pseudo s'y écrit en blanc ; le décor s'y fond en douceur.
Fond : image pleine, sans transparence.
${END}`,
  },
  banner: {
    example: "un temple englouti dans la brume",
    body: `Crée une bannière de profil.

{IDEE}

Composition : image en paysage, deux fois plus large que haute (sinon, le format paysage le plus large possible). Tout ce qui compte est au milieu de la hauteur : le haut et le bas seront un peu coupés. Le sujet principal est à droite ou au centre. Le quart gauche reste calme et plus sombre, car la photo de profil s'y pose.
Fond : image pleine, d'un bord à l'autre, sans transparence.
${END}`,
  },
  profile_effect: {
    example: "des flammes bleues et des cendres",
    body: `Crée un décor à poser par-dessus une carte de profil, comme un cadre ouvert.

{IDEE}

Composition : image en portrait, environ 2 de large pour 3 de haut. Les éléments sont SEULEMENT le long du bord gauche, du bord droit et surtout en bas, et touchent ces bords. Tout le centre et le haut restent COMPLÈTEMENT VIDES, car du texte s'y affiche : les côtés n'occupent pas plus d'un cinquième de la largeur chacun, le bas pas plus d'un quart de la hauteur.
Fond : transparent partout où il n'y a pas de décor. ${GREEN}
${END}`,
  },
};

/** Sans idée, l'IA la demande d'abord : le prompt marche quand même. */
export function buildPrompt(kind: CustomKind, idea: string): string {
  const i = idea.trim().replace(/\s+/g, " ").replace(/[.\s]+$/, "");
  return PROMPTS[kind].body.replace("{IDEE}", () => (i ? `Mon idée : ${i}.` : "Avant de dessiner, demande-moi ce que je veux voir et dans quel style, puis attends ma réponse."));
}
