// Erreurs de périphériques et de partage, en français simple.

import { vp } from "../state/viewport.svelte";
export type MediaSource = "mic" | "camera" | "screen";

export class CallError extends Error {
  readonly source: MediaSource;
  constructor(source: MediaSource, message: string) {
    super(message);
    this.source = source;
  }
}

const NAMES: Record<MediaSource, string> = { mic: "micro", camera: "caméra", screen: "partage d'écran" };

/** null : la personne a simplement annulé (sélecteur d'écran fermé), rien à afficher. */
export function mediaError(source: MediaSource, e: unknown): CallError | null {
  const name = e instanceof Error || e instanceof DOMException ? e.name : "";
  if (source === "screen") {
    if (name === "NotAllowedError" || name === "AbortError") return null;
    if (name === "NotReadableError") return new CallError(source, "Windows empêche la capture de cet écran ou de cette fenêtre. Choisis-en un autre.");
    return new CallError(source, "Le partage d'écran n'a pas pu démarrer. Réessaie.");
  }
  const what = NAMES[source];
  const acc = source === "camera" ? "la caméra" : "le micro";
  switch (name) {
    case "NotAllowedError":
    case "SecurityError":
      return new CallError(source, `L'accès à ${source === "camera" ? "la caméra" : "ton micro"} est refusé. Autorise-le dans ${vp.mobile ? "les réglages d'Android, à la page de Declined, rubrique Autorisations" : `Paramètres Windows > Confidentialité et sécurité > ${source === "camera" ? "Caméra" : "Microphone"}`}, puis réessaie.`);
    case "NotFoundError":
    case "OverconstrainedError":
      return new CallError(source, source === "camera" ? vp.mobile ? "Aucune caméra trouvée." : "Aucune caméra trouvée. Branche-en une, puis réessaie." : "Aucun micro trouvé. Tu entends les autres, mais ils ne t'entendent pas.");
    case "NotReadableError":
    case "AbortError":
      return new CallError(source, `Impossible d'ouvrir ${acc} : une autre application l'utilise peut-être. Ferme-la, puis réessaie.`);
    default:
      return new CallError(source, `Un problème est survenu avec ${source === "camera" ? "la" : "le"} ${what}. ${vp.mobile ? "Ferme Declined, rouvre-la" : "Débranche et rebranche l'appareil"}, puis réessaie.`);
  }
}
