// Téléphone ou PC ? Une seule réponse pour toute l'interface. La disposition, elle, suit la largeur de l'écran.

/** L'appli tourne sur Android. */
export const isPhone = typeof navigator !== "undefined" && /\bAndroid\b/.test(navigator.userAgent);

// Du plus précis au plus général.
const WORDS: [RegExp, string][] = [
  [/dans l'historique de Windows/g, "dans l'historique du clavier"],
  [/\b(ta|une) session Windows\b/g, "ce téléphone"],
  [/\bcelui de Windows\b/g, "celui du téléphone"],
  [/\bcelle de Windows\b/g, "celle du téléphone"],
  [/\bWindows\b/g, "Android"],
  [/\bd'un PC à l'autre\b/g, "d'un appareil à l'autre"],
  [/\bentre PC\b/g, "entre appareils"],
  [/\bdeux PC\b/g, "deux appareils"],
  [/\b(ce|Ce|ton|Ton|le|Le|du|au|un autre) PC\b/g, "$1 téléphone"],
  [/\bclic droit\b/g, "appui long"],
  [/\bClic droit\b/g, "Appui long"],
];

/** Les phrases de l'appli parlent d'un PC : les mêmes, dites d'un téléphone. */
export function here(text: string): string {
  return isPhone ? WORDS.reduce((t, [a, b]) => t.replace(a, b), text) : text;
}
