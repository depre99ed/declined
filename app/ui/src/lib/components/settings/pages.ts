// Plan des paramètres utilisateur : groupes, pages, sections (sous-menu) et mots-clés de recherche.
import type { Component } from "svelte";
import { Gamepad, Smartphone, Sticker, UserRound, ShieldIcon, ShieldLock, Network, Bell, Mic, Palette, Keyboard, Info, SlidersHorizontal } from "../../icons";
import { isPhone } from "../../util/platform";
import AccountPage from "./AccountPage.svelte";
import DevicesPage from "./DevicesPage.svelte";
import PrivacyPage from "./PrivacyPage.svelte";
import SecurityPage from "./SecurityPage.svelte";
import NetworkPage from "./NetworkPage.svelte";
import NotificationsPage from "./NotificationsPage.svelte";
import VoicePage from "./VoicePage.svelte";
import AppearancePage from "./AppearancePage.svelte";
import ShortcutsPage from "./ShortcutsPage.svelte";
import AboutPage from "./AboutPage.svelte";
import StickersSettings from "./StickersSettings.svelte";
import OverlayPage from "./OverlayPage.svelte";
import AdvancedPage from "./AdvancedPage.svelte";

export type PageId = "account" | "devices" | "privacy" | "security" | "network" | "notifications" | "voice" | "stickers" | "appearance" | "shortcuts" | "advanced" | "about" | "overlay";

export interface PageDef {
  id: PageId;
  label: string;
  icon: Component<any>;
  component: Component<any>;
  /** Titre sur téléphone, s'il diffère. */
  phone?: string;
  sections: { id: string; label: string; phone?: string; keywords: string }[];
}

type Group = { title?: string; pages: PageDef[] };
/** Sans objet sur un téléphone : pages, puis sections (`page/section`). */
const NOT_ON_PHONE = new Set(["overlay", "shortcuts", "security/cleusb", "network/parefeu", "voice/partage", "voice/mode"]);
const onPhone = (l: Group[]): Group[] =>
  l.map((g) => ({ ...g, pages: g.pages.filter((p) => !NOT_ON_PHONE.has(p.id)).map((p) => ({ ...p, sections: p.sections.filter((s) => !NOT_ON_PHONE.has(`${p.id}/${s.id}`)) })) }));

const ALL: Group[] = [
  {
    pages: [
      {
        id: "account",
        label: "Compte",
        icon: UserRound,
        component: AccountPage,
        sections: [
          { id: "infos", label: "Infos du compte", keywords: "nom affichage utilisateur empreinte identité" },
          { id: "motdepasse", label: "Mot de passe", keywords: "changer mot de passe coffre" },
          { id: "secours", label: "Fichier de secours", keywords: "vérifier tester marche sauvegarde exporter restaurer backup messages" },
        ],
      },
      {
        id: "devices",
        label: "Appareils",
        icon: Smartphone,
        component: DevicesPage,
        sections: [
          { id: "appareils", label: "Mes appareils", keywords: "téléphone android ajouter qr code même compte retirer volé perdu ordinateur portable synchroniser" },
          { id: "vol", label: "Appareil perdu ou volé", keywords: "vol téléphone perdu identité changer retirer" },
        ],
      },
      {
        id: "privacy",
        label: "Données et confidentialité",
        icon: ShieldIcon,
        component: PrivacyPage,
        sections: [
          { id: "fantome", label: "Mode fantôme", keywords: "ghost préréglage confort équilibré questionnaire tout activer confidentialité" },
          { id: "reseau", label: "Réseau", keywords: "faux messages leurres tor adresse ip anonymat délai retard taille fichiers surveillance" },
          { id: "messages", label: "Messages", keywords: "éphémères durée prêt bail jours effacement téléchargement automatique taille pièces jointes" },
          { id: "appels", label: "Appels", keywords: "relais voix modifiée débit adresse ip" },
          { id: "pc", label: "Ce PC", phone: "Ce téléphone", keywords: "verrouiller automatique inactivité windows veille presse-papiers copier contrôle à distance teamviewer anydesk erreurs mot de passe" },
          { id: "visible", label: "Ce que les autres voient", keywords: "en train d'écrire lu accusés lecture présence en ligne statut demandes de message inconnus" },
          { id: "notifications", label: "Contenu des notifications", keywords: "aperçu discrètes nom salon" },
          { id: "stockage", label: "Stockage", keywords: "place disque espace libérer vider fichiers gigaoctets cache plein mémoire" },
        ],
      },
      {
        id: "security",
        label: "Sécurité",
        icon: ShieldLock,
        component: SecurityPage,
        sections: [
          { id: "appareil", label: "État de cet appareil", keywords: "capture écran enregistrement contrôle à distance version officielle chiffrement" },
          { id: "ouverture", label: "Mot de passe à l'ouverture", keywords: "demander lancement démarrage automatique sans verrouiller" },
          { id: "contrainte", label: "Mot de passe de contrainte", keywords: "forcer menace deuxième mot de passe effacer duress" },
          { id: "cleusb", label: "Clé USB", keywords: "clef usb double authentification" },
          { id: "cachees", label: "Conversations cachées", keywords: "cacher masquer code secret" },
          { id: "misesajour", label: "Mises à jour", keywords: "version nouvelle installer rechercher automatique github" },
          { id: "urgence", label: "Effacement d'urgence", keywords: "panique raccourci tout effacer supprimer" },
        ],
      },
      {
        id: "network",
        label: "Relais et réseau",
        icon: Network,
        component: NetworkPage,
        sections: [
          { id: "relais", label: "Relais", keywords: "boîte aux lettres ticket ajouter serveur homelab communauté inconnus public gratuit" },
          { id: "heberger", label: "Héberger mon relais", keywords: "installer serveur homelab raspberry guide port box tunnel tailscale" },
          { id: "partage", label: "Prêter mon relais", keywords: "amis boîte aux lettres partager homelab" },
          { id: "parefeu", label: "Pare-feu Windows", keywords: "autoriser bloquer administrateur firewall réseau direct" },
          { id: "tor", label: "Tor", keywords: "adresse ip anonymat ponts cacher obfs4 lyrebird" },
        ],
      },
      {
        id: "notifications",
        label: "Notifications et fenêtre",
        phone: "Notifications",
        icon: Bell,
        component: NotificationsPage,
        sections: [
          { id: "notifications", label: "Notifications", keywords: "bureau sons lancement ouverture" },
          { id: "sons", label: "Sons de l'appli", keywords: "sonnerie son personnalisé importer mp3 changer appel message notification" },
          { id: "fond", label: "En arrière-plan", keywords: "fermer fenêtre zone de notification horloge démarrer windows démarrage" },
        ],
      },
    ],
  },
  {
    title: "Expérience",
    pages: [
      {
        id: "voice",
        label: "Voix et vidéo",
        icon: Mic,
        component: VoicePage,
        sections: [
          { id: "voix", label: "Voix", keywords: "micro haut-parleur volume test casque" },
          { id: "sons", label: "Mes sons", keywords: "table de sons soundboard ajouter entrée klaxon mp3" },
          { id: "traitement", label: "Traitement du son", keywords: "bruit suppression écho annulation" },
          { id: "partage", label: "Micro partagé", keywords: "câble virtuel cable discord jeu passer la voix vb-cable voicemeeter" },
          { id: "prive", label: "Confidentialité des appels", keywords: "débit constant relais adresse ip homelab voix modifiée grave aiguë reportage témoin anonyme box port passage upnp direct" },
          { id: "mode", label: "Mode de saisie", keywords: "appuyer pour parler push to talk touche" },
          { id: "camera", label: "Caméra", keywords: "webcam vidéo aperçu" },
        ],
      },
      {
        id: "stickers",
        label: "Mes autocollants",
        icon: Sticker,
        component: StickersSettings,
        sections: [{ id: "autocollants", label: "Mes autocollants", keywords: "stickers images ajouter gif" }],
      },
      {
        id: "overlay",
        label: "Affichage en jeu",
        icon: Gamepad,
        component: OverlayPage,
        sections: [{ id: "jeu", label: "Affichage en jeu", keywords: "overlay superposition jeu cadre qui parle coin taille opacité aperçu plein écran" }],
      },
      {
        id: "appearance",
        label: "Apparence",
        icon: Palette,
        component: AppearancePage,
        sections: [
          { id: "theme", label: "Thème", keywords: "noir sombre couleur dégradé créer personnaliser" },
          { id: "icone", label: "Icône de l'appli", keywords: "logo changer couleur barre des tâches écran d'accueil" },
          { id: "pseudos", label: "Styles des pseudos", keywords: "couleur police effet masquer des autres" },
          { id: "texte", label: "Taille du texte", keywords: "police agrandir zoom" },
          { id: "messages", label: "Messages", keywords: "compact confort affichage" },
        ],
      },
      {
        id: "shortcuts",
        label: "Raccourcis",
        icon: Keyboard,
        component: ShortcutsPage,
        sections: [{ id: "raccourcis", label: "Raccourcis clavier", keywords: "touches clavier" }],
      },
      {
        id: "advanced",
        label: "Avancé",
        icon: SlidersHorizontal,
        component: AdvancedPage,
        sections: [
          { id: "liaisons", label: "Liaisons en cours", keywords: "connexion direct relais tor ping adresse ip latence pairs état" },
          { id: "connexion", label: "Connexion", keywords: "port udp relève boîte aux lettres téléchargements simultanés hors ligne" },
          { id: "son", label: "Son des appels", keywords: "débit opus copies redondance tampon gigue délai gain automatique ça coupe haché fichiers priorité voix" },
          { id: "image", label: "Image des appels", keywords: "codec h264 vp9 vp8 encodage matériel caméra définition images par seconde aperçu partage" },
          { id: "appli", label: "Appli", keywords: "mémoire ram animations stockage" },
          { id: "chiffrement", label: "Chiffrement", keywords: "algorithmes clés empreinte argon2 ml-kem x25519 post-quantique" },
          { id: "journal", label: "Journal", keywords: "log débogage erreurs développeur" },
          { id: "tous", label: "Tous les réglages", keywords: "liste complète brut développeur défaut json" },
        ],
      },
      {
        id: "about",
        label: "À propos",
        icon: Info,
        component: AboutPage,
        sections: [{ id: "apropos", label: "À propos", keywords: "version licence open source crédits composants" }],
      },
    ],
  },
];

export const GROUPS = isPhone ? onPhone(ALL) : ALL;
export const PAGES = GROUPS.flatMap((g) => g.pages);
