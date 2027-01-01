// Toutes les options de confidentialité, une seule fois : le questionnaire et la page des paramètres lisent cette liste.
// Chaque option dit ce qu'elle protège (`text`) et ce qu'elle coûte (`cost`), sans jargon.
import { vp } from "../../state/viewport.svelte";
import type { Settings } from "../../api/types";
import { durationLabel } from "../../util/format";
import { isPhone } from "../../util/platform";
import type { PageId } from "./pages";
import { VOICE_MODES } from "../../call/voiceModes";

type Key = Exclude<keyof Settings, "ghostMode" | "relays">;
export interface PrivacyOption {
  key: Key;
  label: string;
  text: string;
  cost?: string;
  /** N'existe que sur PC. */
  desktop?: boolean;
  /** Interrupteur par défaut. */
  control?: "decoy" | "ephemeral" | "radio" | { value: Settings[Key]; label: string }[];
  choices?: { value: Settings[Key]; label: string; text: string }[];
  disabled?: (s: Settings) => boolean;
}
export interface PrivacyGroup {
  id: string;
  title: string;
  text?: string;
  options: PrivacyOption[];
  /** Réglages rangés dans une autre page des paramètres : le questionnaire les propose, la page y renvoie. */
  page?: { id: PageId; label: string };
}

/** Ce qui se dit autrement sur un téléphone, ou n'y existe pas (`null`). */
const PHONE: Partial<Record<Key, Partial<PrivacyOption> | null>> = {
  decoyEnabled: { cost: "Seulement quand Declined est à l'écran : en arrière-plan, ils videraient la batterie. Tes vrais messages y sont donc moins bien cachés dans le temps." },
  autoLockMinutes: { text: "Sans toucher à Declined pendant ce délai, il faut redonner ton mot de passe ou ton empreinte. Tes messages et tes appels arrivent toujours, donc tes clés restent en mémoire : pour tout fermer, utilise la tuile « Verrouiller Declined » d'Android. Un appel en cours suspend le compte à rebours." },
  lockWithWindows: { desktop: false, label: "Tout fermer avec l'écran", text: "Quand l'écran s'éteint, Declined se ferme vraiment : plus aucune clé en mémoire.", cost: "Tu ne reçois plus rien tant que tu ne l'as pas rouvert : tes messages attendent sur ton relais." },
  clipboardGuard: { text: "Ce que tu copies dans Declined est marqué comme sensible pour Android, qui ne l'affiche pas, et s'efface après une minute.", cost: "Il faut coller dans la minute. Certains claviers, dont celui de Samsung, peuvent garder leur propre historique." },
  remoteControlAlert: { desktop: false, label: "Alerte d'appli espionne", text: "Si une appli inconnue peut lire l'écran par les réglages d'accessibilité, Declined te prévient et masque tes messages.", cost: "Un appui de plus si c'est toi qui l'utilises. TalkBack et les lecteurs d'écran du téléphone ne sont pas concernés." },
};

const ALL: PrivacyGroup[] = [
  {
    id: "reseau",
    title: "Réseau",
    text: "Personne ne peut lire tes messages en route. Mais ton fournisseur d'accès, ou quelqu'un qui surveille ta connexion, peut voir quand et combien tu envoies.",
    options: [
      { key: "decoyEnabled", label: "Faux messages", text: "Declined envoie aussi de faux messages, impossibles à distinguer des vrais. On ne sait plus quand tu écris vraiment.", control: "decoy" },
      { key: "delayMessages", label: "Décaler l'envoi des messages", text: "Un petit délai au hasard empêche de relier l'heure où tu envoies à celle où l'autre reçoit.", cost: "Jusqu'à 2 secondes de plus. Jamais pour un appel." },
      { key: "disguiseFiles", label: "Masquer la taille des fichiers", text: "La taille exacte d'un fichier peut suffire à le reconnaître. Declined l'arrondit.", cost: "Jusqu'à 12 % de données en plus." },
      { key: "torEnabled", label: "Passer par Tor", text: "Ton adresse IP révèle ton fournisseur d'accès et ta région. Tor la cache à ton relais. Une fois la personne trouvée, la liaison passe en direct quand c'est possible, pour rester rapide : elle peut alors voir ton adresse.", cost: "Pour la cacher aussi à tes amis et aux membres de tes serveurs, active « Cacher ton adresse IP aux autres »." },
      { key: "hideTor", label: "Cacher que tu utilises Tor", text: "Ton fournisseur d'accès voit un trafic quelconque au lieu de reconnaître Tor. Sans effet si Tor est coupé.", cost: "Environ 5 secondes de plus à la première connexion.", disabled: (s) => !s.torEnabled },
    ],
  },
  {
    id: "messages",
    title: "Messages",
    options: [
      { key: "myMessagesExpire", label: "Effacer mes messages", text: "Tes messages s'effacent chez toi et chez les autres après ce délai, dans toutes tes conversations. Si une conversation a sa propre durée, la plus courte compte.", cost: "Toi non plus, tu ne pourras plus les relire.", control: "ephemeral" },
      { key: "defaultEphemeralSeconds", label: "Messages éphémères par défaut", text: "Durée donnée aux conversations privées et aux groupes que tu commences, pour les messages de tout le monde. Tu peux la changer dans chacun, depuis l'en-tête.", control: "ephemeral" },
      {
        key: "leaseDays",
        label: "Durée de prêt de tes messages",
        text: "Sans nouvelles de toi pendant ce délai, tes messages deviennent illisibles chez les autres.",
        cost: "Si tu t'absentes plus longtemps, tes amis perdent l'historique de tes messages.",
        control: [1, 7, 14, 30, 60, 90].map((d) => ({ value: d, label: durationLabel(d * 86400) })),
      },
      {
        key: "autoDownloadMaxMb",
        label: "Téléchargement automatique",
        get text() { return vp.mobile ? "Un fichier piégé n'arrive pas tout seul sur ton téléphone s'il dépasse cette taille." : "Un fichier piégé n'arrive pas tout seul sur ton PC s'il dépasse cette taille."; },
        cost: "Pour les fichiers plus lourds, il faut appuyer sur Télécharger.",
        control: [
          { value: 0, label: "Jamais" },
          { value: 5, label: "Jusqu'à 5 Mo" },
          { value: 10, label: "Jusqu'à 10 Mo" },
          { value: 25, label: "Jusqu'à 25 Mo" },
          { value: 100, label: "Jusqu'à 100 Mo" },
          { value: 500, label: "Jusqu'à 500 Mo" },
        ],
      },
      {
        key: "autoVideoMaxMb",
        label: "Vidéos de tes amis",
        text: "Une vidéo envoyée par un ami peut arriver toute seule jusqu'à cette taille, jamais sur les données mobiles.",
        cost: "Pour une vidéo plus lourde, il faut appuyer sur Télécharger.",
        control: [
          { value: 0, label: "Comme les autres fichiers" },
          { value: 10, label: "Jusqu'à 10 Mo" },
          { value: 50, label: "Jusqu'à 50 Mo" },
          { value: 100, label: "Jusqu'à 100 Mo" },
          { value: 200, label: "Jusqu'à 200 Mo" },
          { value: 500, label: "Jusqu'à 500 Mo" },
          { value: 1000, label: "Jusqu'à 1 Go" },
        ],
      },
    ],
  },
  {
    id: "appels",
    title: "Appels",
    text: "Tes appels sont toujours chiffrés. Ces options cachent ce qui reste visible autour.",
    page: { id: "voice", label: "Voix et vidéo" },
    options: [
      { key: "constantCallRate", label: "Même débit pendant tout l'appel", text: "Un observateur ne peut plus deviner quand tu parles et quand tu te tais.", cost: "Environ 16 Ko par seconde et par personne pendant tout l'appel (60 Mo par heure à deux), même quand tu te tais." },
      { key: "relayCalls", label: "Cacher ton adresse IP aux autres", text: "En direct, tes amis et les membres de tes serveurs et groupes peuvent voir ton adresse IP. Avec ce réglage, appels, messages et fichiers passent toujours par le relais, et par Tor s'il est activé. Sans relais, tu ne peux joindre personne.", cost: "Beaucoup plus lent avec Tor : voix en retard, fichiers très longs. Changer ce réglage coupe l'appel en cours." },
      {
        key: "openPort",
        desktop: true,
        label: "Ouvrir un passage sur ma box pendant les appels",
        text: "Declined demande à ta box de laisser entrer les liaisons directes, puis lui rend le passage quand tu raccroches. Utile si tes appels passent par un relais ou par Tor : la voix arrive plus vite.",
        cost: "Toutes les box ne l'acceptent pas. Pendant l'appel, les appareils de ton réseau peuvent voir cette demande. Sans effet si tu caches ton adresse IP.",
        disabled: (s) => s.relayCalls || s.ghostMode,
      },
      {
        key: "voiceChange",
        label: "Modifier ma voix",
        text: "Les autres entendent une autre voix que la tienne. Les voix graves et aiguës se défont en partie avec un logiciel ; « Reportage » la refabrique entièrement. Dans tous les cas, quelqu'un peut encore te reconnaître à ta façon de parler.",
        cost: "Ta voix sonne moins naturelle, avec 24 millisecondes de retard.",
        control: "radio",
        choices: VOICE_MODES,
      },
    ],
  },
  {
    id: "pc",
    get title() { return vp.mobile ? "Ce téléphone" : "Ce PC"; },
    get text() { return vp.mobile ? "Contre quelqu'un qui prend ton téléphone en main ou qui l'emporte." : "Contre quelqu'un qui s'assoit devant ton ordinateur ou qui l'emporte."; },
    options: [
      {
        key: "autoLockMinutes",
        label: "Verrouiller après une inactivité de",
        get text() { return vp.mobile ? "Après ce délai sans t'en servir, il faut redonner le mot de passe. Verrouillée, l'appli ne reçoit rien : les messages attendent sur ton relais. Un appel en cours suspend le compte à rebours." : "Sans toucher à la souris ni au clavier du PC pendant ce délai, même dans une autre appli, il faut redonner le mot de passe. Verrouillée, l'appli ne reçoit rien : les messages attendent sur ton relais. Un appel en cours suspend le compte à rebours."; },
        control: [
          { value: 1, label: "1 minute" },
          { value: 5, label: "5 minutes" },
          { value: 10, label: "10 minutes" },
          { value: 30, label: "30 minutes" },
          { value: 60, label: "1 heure" },
          { value: 0, label: "Jamais" },
        ],
      },
      { key: "lockWithWindows", desktop: true, label: "Verrouiller en même temps que Windows", text: "Declined se verrouille quand tu verrouilles Windows ou que le PC se met en veille.", cost: "Ton mot de passe est demandé à chaque retour." },
      { key: "wipeAfterErrors", label: "Tout effacer après 10 mots de passe faux", get text() { return vp.mobile ? "Quelqu'un qui essaie de deviner ton mot de passe sur ce téléphone efface ton coffre au dixième échec." : "Quelqu'un qui essaie de deviner ton mot de passe sur ce PC efface ton coffre au dixième échec."; }, cost: "Sans fichier de secours tu perds tout, même si c'était une blague." },
      { key: "clipboardGuard", label: "Protéger ce que tu copies", get text() { return vp.mobile ? "Ce que tu copies dans Declined est marqué comme sensible pour Android et s'efface après une minute." : "Ce que tu copies dans Declined n'entre pas dans l'historique de Windows et s'efface après une minute."; }, get cost() { return vp.mobile ? "Certains claviers, dont celui de Samsung, peuvent garder leur propre historique : n'y copie pas de secret." : "Il faut coller dans la minute."; } },
      { key: "remoteControlAlert", desktop: true, label: "Alerte de prise de contrôle", text: "Si un logiciel comme TeamViewer ou AnyDesk est actif, Declined te prévient et masque tes messages.", cost: "Un clic de plus quand tu l'utilises exprès." },
    ],
  },
  {
    id: "visible",
    title: "Ce que les autres voient",
    options: [
      { key: "sharePresence", label: "Présence", text: "Tes amis et les membres de tes serveurs voient si tu es en ligne. Désactivée, tu apparais toujours hors ligne." },
      { key: "sendTyping", label: "« En train d'écrire »", text: "Tes interlocuteurs voient quand tu tapes un message." },
      { key: "sendReadReceipts", label: "Accusés de lecture", text: "Tes interlocuteurs voient quand tu as lu leurs messages. Désactivés, tu ne vois plus les leurs non plus." },
      {
        key: "allowMessageRequests",
        label: "Demandes de message",
        text: "Qui peut t'écrire sans être ton ami. Leur premier message arrive dans les demandes, jamais dans tes conversations.",
        control: "radio",
        choices: [
          { value: "everyone", label: "Tout le monde", text: "Toute personne qui a de quoi te joindre, même par un ancien serveur en commun." },
          { value: "friends_of_friends", label: "Les membres de mes serveurs", text: "Il faut partager un serveur avec toi." },
          { value: "nobody", label: "Personne", text: "Seuls tes amis peuvent t'écrire, même dans une conversation qui existe déjà." },
        ],
      },
    ],
  },
  {
    id: "notifications",
    title: "Contenu des notifications",
    get text() { return vp.mobile ? "Une notification s'affiche même si quelqu'un regarde ton écran." : "Une notification s'affiche même si quelqu'un regarde ton écran, et Windows en garde un historique."; },
    options: [
      { key: "showMessagePreviewInNotifications", label: "Afficher le texte du message", text: "Désactivé, la notification dit seulement qui t'écrit et où.", disabled: (s) => s.discreetNotifications || !s.desktopNotifications },
      { key: "discreetNotifications", label: "Notifications discrètes", text: "La notification dit seulement « Nouvelle notification » : ni nom, ni salon.", cost: "Il faut ouvrir Declined pour savoir qui t'écrit.", disabled: (s) => !s.desktopNotifications },
    ],
  },
];

/** Copie sans figer les textes calculés (`get text()`), qui dépendent de la largeur de l'écran. */
const withLive = <T extends object>(o: T, over: Partial<T>): T => Object.defineProperties({}, { ...Object.getOwnPropertyDescriptors(o), ...Object.getOwnPropertyDescriptors(over) }) as T;
export const GROUPS: PrivacyGroup[] = isPhone ? ALL.map((g) => withLive(g, { options: g.options.filter((o) => PHONE[o.key] !== null).map((o) => withLive(o, PHONE[o.key] ?? {})) })) : ALL;

/** Dans le questionnaire seulement : ce réglage vit dans Sécurité, Mises à jour. */
export const UPDATE_OPTION: PrivacyOption = {
  key: "autoUpdate",
  label: "Rechercher les mises à jour",
  text: "Une appli à jour corrige ses failles. Rien ne s'installe sans ton accord.",
  cost: "Le site de téléchargement (GitHub) voit ton adresse IP, sauf si tu passes par Tor.",
};
