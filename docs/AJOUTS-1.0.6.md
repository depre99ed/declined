# Fonctions de la 1.0.6

Ce document fixe ce que cinq fonctions doivent faire. Il fait foi. Règles communes :

- **Aucune variante nouvelle** dans une énumération qui voyage (`MsgOpKind`, `VoiceMsg`, `Op`, `AppPayload`…) : une 1.0.4 ou 1.0.5 refuserait le message et casserait la session. Deux voies seulement : des octets à la suite d'un contenu connu (`declined-proto/src/extra.rs`), ou un identifiant de son inconnu dans `VoiceMsg::Sound { id }` (ignoré par les anciennes versions), avec un préfixe à soi (`whisper:`, `mic:`, `film:`).
- Tout ce qui arrive du réseau vient d'un inconnu possible : longueurs, listes et valeurs bornées, droits vérifiés à la réception, jamais de panique.
- Chiffrement, relais, Tor : rien à changer. Rien de nouveau ne part vers Internet.
- Interface : les composants, icônes (Lucide), variables CSS et textes de l'appli, comme Discord. Français, tutoiement, phrases courtes. États vide, chargement, erreur et focus prévus.

## 1. Chuchoter
Dans un appel de groupe ou un salon vocal (3 personnes ou plus), clic droit sur quelqu'un (vignette, liste du salon vocal, menu de la personne) › **Chuchoter à X**. Ma voix ne part plus qu'à cette personne ; elle peut en contenir plusieurs (on peut en ajouter).
- `Hub` : les trames `MIC` ne vont qu'aux personnes choisies. Les autres reçoivent au même rythme des trames muettes (`blank`), sinon leurs statistiques de pertes et leur tampon s'affolent, et elles devineraient. Elles ne reçoivent JAMAIS la voix, même chiffrée. Table de sons, son de l'écran, caméra : inchangés.
- La personne visée voit un petit repère sur ma vignette (« te chuchote ») : `whisper:1` / `whisper:0`, envoyé à elle seule. Les autres ne sont pas prévenus.
- Chez moi, un bandeau toujours visible pendant l'appel : « Tu chuchotes à X » et un bouton **Arrêter**. S'arrête tout seul quand la personne part, quand je quitte ou change d'appel. Personne visée partie = micro coupé pour tous jusqu'à ce que je clique ? NON : on arrête de chuchoter ET on coupe le micro avec un message, pour que la phrase en cours ne parte pas à tout le monde.

## 2. Ma voix dans son micro
Bob est en appel avec Alice sur Declined, et parle en même temps sur Discord ou dans un jeu. Il veut que ses interlocuteurs entendent Alice.
- Chez Bob, *Paramètres › Voix et vidéo › Micro partagé* : choisir la sortie « câble audio virtuel » (liste des sorties ; celles dont le nom contient « CABLE », « Virtual » ou « VoiceMeeter » en tête). Aucune trouvée : expliquer en trois étapes (installer un câble virtuel comme VB-CABLE, choisir ici « CABLE Input », choisir « CABLE Output » comme micro dans Discord), avec le lien vers le site officiel ouvert par `openExternal`. Ne rien télécharger, ne rien embarquer.
- Une fois réglé et en appel, le micro de Bob (après suppression de bruit et effets) part en continu vers cette sortie. Un bouton dans la barre d'appel, **Passer la voix de…**, y ajoute la voix de la personne choisie tant qu'il est maintenu, ou jusqu'au prochain clic (les deux : appui long = maintenu, clic = bascule).
- **Accord d'Alice obligatoire** : `mic:ask`, `mic:yes`, `mic:no`, `mic:on`, `mic:off`. Première fois de l'appel : Alice voit « Bob veut faire entendre ta voix dans un autre appel » avec **Accepter** / **Refuser**. Pendant que sa voix passe, un repère bien visible chez elle, et un bouton pour couper son accord aussitôt. Sans accord, l'appli de Bob ne mélange rien. Accord valable pour cet appel seulement.
- La voix d'Alice prise après déchiffrement, avant le volume choisi par Bob. Jamais la voix de Bob en double dans Declined, jamais les autres participants.

## 3. Album de la conversation
Un bouton dans l'en-tête des messages privés, groupes et salons, et dans le profil d'un ami en message privé : toutes les photos et vidéos, du plus récent au plus ancien, groupées par mois.
- Commande `listMedia { channelId, before, limit }`, paginée, lue dans le journal local : jamais les messages à lecture unique, effacés, expirés, masqués ou de personnes bloquées. Droit de lire l'historique respecté.
- Grille de vignettes carrées (miniatures déjà là, pas les fichiers entiers), durée ou icône sur les vidéos, chargement au défilement. Clic : visionneuse existante, avec précédent / suivant. Bouton « Aller au message ».
- Un fichier pas encore téléchargé montre sa miniature et se télécharge au clic.

## 4. Capsule temporelle
Bouton « + » de la zone de saisie › **Capsule temporelle** : texte et/ou pièces jointes, et une date (au moins 5 minutes, au plus 5 ans).
- **Rien du contenu ne part avant la date**, donc rien à forcer. Ce qui part tout de suite : un message ordinaire, avec un texte lisible par une ancienne version (« ⏳ Capsule temporelle, à ouvrir le 3 mars 2027 à 18:00 ») et, à la suite, `PostExtra { capsule: Option<Capsule { opens_at }> }`. Affiché comme une carte scellée avec le compte à rebours.
- Le contenu attend dans le coffre de l'auteur (enregistrement `capsule`, dans le fichier de secours aussi). À la date, son appli publie le vrai message en réponse à la carte, avec `PostExtra { opens: Some(id de la carte) }` ; la carte devient « Ouverte ». Appli fermée à la date : à l'ouverture suivante. Le dire à la création : « S'ouvrira à cette date, dès que ton appli est allumée. »
- L'auteur voit sa capsule, peut l'annuler (la carte est supprimée partout) mais pas la modifier. Limites : 50 en attente. Carte supprimée, conversation quittée ou personne bloquée : la capsule est jetée. Messages éphémères : la durée compte à partir de l'ouverture, et la carte ne s'efface pas avant la date.
- Fichiers : copie chiffrée dans le coffre à la création ; l'original peut disparaître.

## 5. Cinéma
En appel (privé, groupe ou salon vocal), bouton **Cinéma** : quelqu'un choisit une vidéo de son PC ou déjà dans la conversation. Elle est envoyée comme un fichier ordinaire de la conversation, puis tout le monde la lit chez soi, en qualité d'origine, au même moment.
- `film:` suivi d'un petit texte borné : ouvrir (message + pièce jointe), prêt (0 à 100 %), état (lecture ou pause, position ms, numéro d'ordre), quitter. Le dernier état fait foi (numéro d'ordre, puis identifiant). Tout le monde peut lire, mettre en pause, avancer ; le nom de qui l'a fait s'affiche brièvement.
- Position reçue + moitié de l'aller-retour mesuré. Rappel de position toutes les 5 s par qui a donné le dernier ordre. Écart de moins de 80 ms : rien ; jusqu'à 1,5 s : vitesse 0,95 à 1,05 ; au-delà : saut.
- Avant de commencer : liste des personnes avec leur téléchargement. On peut lancer quand même ; qui arrive en retard se cale. Une pause du réseau chez quelqu'un n'arrête pas les autres.
- Lecture dans l'appli (zone de l'appel, plein écran), volume du film séparé des voix. Format illisible par le moteur (certains MKV, H.265 sans matériel) : le dire clairement avant d'envoyer, en essayant la lecture chez soi d'abord.
- Une 1.0.5 reçoit la vidéo comme un fichier ordinaire, sans plus.

## 6. Affichage en jeu
Pendant un appel, un petit cadre par-dessus les autres fenêtres montre qui parle.
- **Aucune injection, aucun accroc dans les jeux** (anti-triche) : une fenêtre Windows à nous, toujours au premier plan, transparente, que la souris traverse, qui ne prend jamais le focus et n'apparaît ni dans la barre des tâches ni dans Alt+Tab. Conséquence à dire dans les réglages : visible en plein écran fenêtré, pas en plein écran exclusif.
- Dessinée en Rust (fenêtre superposée native), **pas une deuxième page web** : moins de 10 Mo, rien de dessiné quand rien ne change. Exclue des captures comme la fenêtre principale.
- Avatars ronds, noms, liseré vert de celui qui parle, micro ou casque coupé. Jusqu'à 8 personnes. L'interface décide du contenu et l'envoie au plus 10 fois par seconde, seulement s'il change.
- Visible seulement en appel, quand Declined n'est pas la fenêtre active. Jamais verrouillée, jamais en mode fantôme.
- Réglages (*Paramètres › Affichage en jeu*) : activer (oui par défaut), coin de l'écran, taille, « seulement ceux qui parlent », opacité, bouton d'aperçu. Suit l'écran où se trouve la fenêtre active, et la mise à l'échelle de Windows.

## 7. Autocollants perso
Comme les sons : ceux du serveur, et les miens.
- Image PNG, WebP, GIF ou APNG, réduite à 320 px et 512 Kio, réencodée (aucune métadonnée). Animé : au survol et à l'arrivée, figé si les animations sont réduites.
- **Les miens** (*Paramètres › Mes autocollants*, 60 au plus) : dans le coffre et le fichier de secours. **Ceux du serveur** (50 au plus) : même permission que les emojis, même journal des actions.
- Bouton dans la zone de saisie, à côté des emojis : grille, recherche, « Mes autocollants » puis un groupe par serveur, ajout sur place. Un clic envoie.
- Dans une conversation, un autocollant est un message ordinaire avec l'image en pièce jointe (une ancienne version voit une image), et à la suite `PostExtra.sticker: Option<Sticker { name }>` : affiché sans cadre, 160 px, sans bouton de téléchargement. Clic : son nom et « Ajouter à mes autocollants ».
- Pas de contenu venu d'Internet.

## 8. Salons forum
Un type de salon où chaque sujet est un fil.
- Aucune variante nouvelle de type de salon : un salon texte avec, à la suite de sa création, `ChannelExtra { forum: true, tags }`. Une ancienne version voit un salon texte avec des fils, et peut y lire et y répondre.
- Création : troisième choix « Forum » dans la fenêtre « Créer un salon », comme Discord. Publier un sujet demande un titre et un premier message (texte, pièces jointes) ; il crée le message et son fil d'un seul geste. Pas de message hors sujet proposé dans l'interface.
- Vue : liste ou galerie de sujets (titre, auteur, extrait, miniature, réponses, dernière activité, non lu), tri « activité récente » ou « date de création », recherche dans les titres, étiquettes (20 au plus, gérées avec le salon, 5 par sujet), sujets épinglés en haut, sujets archivés à part. Ouvrir un sujet : panneau de fil existant, en grand.
- Droits, mode lent, exclusion temporaire, notifications, messages éphémères : ceux des salons et fils existants.

## Une seule suite pour un message
`PostExtra` porte tous les ajouts, dans cet ordre. Chaque branche définit le `PostExtra` complet avec les quatre champs, même ceux qu'elle n'utilise pas :

    pub struct PostExtra {
        pub capsule: Option<Capsule>,     // Capsule { opens_at: i64 }
        pub opens: Option<String>,        // id de la carte ouverte par ce message
        pub sticker: Option<Sticker>,     // Sticker { name: String }
        pub tags: Vec<u8>,                // étiquettes d'un sujet de forum
    }
