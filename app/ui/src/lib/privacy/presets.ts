// Les trois préréglages de confidentialité : source unique côté interface (tableau de docs/FANTOME.md, §1).
import type { PresetId, Settings } from "../api/types";
import { isPhone } from "../util/platform";

export type PresetValues = Pick<
  Settings,
  | "sendTyping"
  | "sendReadReceipts"
  | "sharePresence"
  | "decoyEnabled"
  | "decoyLevel"
  | "delayMessages"
  | "disguiseFiles"
  | "constantCallRate"
  | "relayCalls"
  | "voiceChange"
  | "torEnabled"
  | "hideTor"
  | "myMessagesExpire"
  | "leaseDays"
  | "autoLockMinutes"
  | "lockWithWindows"
  | "allowMessageRequests"
  | "autoDownloadMaxMb"
  | "autoVideoMaxMb"
  | "showMessagePreviewInNotifications"
  | "discreetNotifications"
  | "clipboardGuard"
  | "remoteControlAlert"
  | "wipeAfterErrors"
>;

export interface Preset {
  id: PresetId;
  label: string;
  gain: string;
  cost: string;
  values: PresetValues;
}

const comfort: PresetValues = {
  sendTyping: true,
  sendReadReceipts: true,
  sharePresence: true,
  decoyEnabled: true,
  decoyLevel: 1,
  delayMessages: false,
  disguiseFiles: false,
  constantCallRate: false,
  relayCalls: false,
  voiceChange: "off",
  torEnabled: false,
  hideTor: false,
  myMessagesExpire: null,
  leaseDays: 30,
  autoLockMinutes: 30,
  lockWithWindows: false,
  allowMessageRequests: "everyone",
  autoDownloadMaxMb: 100,
  autoVideoMaxMb: 200,
  showMessagePreviewInNotifications: true,
  discreetNotifications: false,
  clipboardGuard: true,
  remoteControlAlert: false,
  wipeAfterErrors: false,
};

const balanced: PresetValues = {
  ...comfort,
  hideTor: true,
  decoyLevel: 3,
  disguiseFiles: true,
  constantCallRate: true,
  autoLockMinutes: 10,
  lockWithWindows: true,
  allowMessageRequests: "friends_of_friends",
  autoDownloadMaxMb: 25,
  autoVideoMaxMb: 200,
  showMessagePreviewInNotifications: false,
  clipboardGuard: true,
  remoteControlAlert: true,
};

const ghost: PresetValues = {
  ...balanced,
  sendTyping: false,
  sendReadReceipts: false,
  sharePresence: false,
  decoyLevel: 5,
  delayMessages: true,
  relayCalls: true,
  torEnabled: true,
  myMessagesExpire: 86_400,
  leaseDays: 7,
  autoLockMinutes: 5,
  allowMessageRequests: "nobody",
  autoDownloadMaxMb: 10,
  autoVideoMaxMb: 10,
  discreetNotifications: true,
  wipeAfterErrors: true,
};

export const PRESETS: Preset[] = [
  {
    id: "comfort",
    label: "Confort",
    gain: "Tes messages, appels et fichiers sont chiffrés, comme dans les deux autres. Tes amis voient quand tu es là.",
    cost: "Un observateur patient peut deviner à quels moments tu communiques.",
    values: comfort,
  },
  {
    id: "balanced",
    label: "Équilibré",
    gain: "Brouille en plus le rythme de tes envois et la taille de tes fichiers, et protège ce que tu copies.",
    cost: "Environ 70 Mo de connexion par jour et par identité. Rien ne ralentit.",
    values: balanced,
  },
  {
    id: "ghost",
    label: "Fantôme",
    gain: "Cache aussi ton adresse IP et ta présence. Tes messages s'effacent partout après un jour.",
    cost: "Il faut un relais. Messages reçus en 3 secondes environ, autour de 500 Mo par jour et par identité, et tout s'efface après 10 mots de passe faux.",
    values: ghost,
  },
];

/** Sur téléphone : fermer le coffre avec l'écran couperait la réception ; les deux autres y sont allumés même en Confort. */
const PHONE_FREE = new Set<keyof PresetValues>(["lockWithWindows", "remoteControlAlert"]);

export const CUSTOM_LABEL = "Personnalisé";

/** Préréglage qui correspond exactement aux réglages actuels, sinon null (« Personnalisé »). */
export function currentPreset(s: Settings): PresetId | null {
  // En mode fantôme, une voix modifiée devient « Reportage » : cela reste le préréglage Fantôme.
  const same = (v: PresetValues) =>
    (Object.keys(v) as (keyof PresetValues)[]).every((k) => v[k] === s[k] || (k === "voiceChange" && v === ghost && s[k] === "report") || (isPhone && PHONE_FREE.has(k)) || k === "clipboardGuard");
  return PRESETS.find((p) => same(p.values))?.id ?? null;
}

export function presetLabel(s: Settings): string {
  const id = currentPreset(s);
  return PRESETS.find((p) => p.id === id)?.label ?? CUSTOM_LABEL;
}

/** Faux messages : les cinq crans du curseur (rythme et connexion utilisée). */
export const DECOY_LEVELS = [
  { label: "Léger", every: "un toutes les 5 minutes en moyenne", perDay: "3 Mo" },
  { label: "Modéré", every: "un par minute en moyenne", perDay: "17 Mo" },
  { label: "Moyen", every: "un toutes les 15 secondes en moyenne", perDay: "70 Mo" },
  { label: "Soutenu", every: "un toutes les 6 secondes en moyenne", perDay: "170 Mo" },
  { label: "Constant", every: "un toutes les 2 secondes, tant que l'appli est déverrouillée", perDay: "500 Mo" },
];
