# Relais ouvert, même compte sur deux appareils, appli Android (1.1.0)

Ce document fait foi. Il complète `ARCHITECTURE.md`, `CRYPTO.md` et `THREAT-MODEL.md`, qui restent valables : aucune promesse existante n'est affaiblie sans que ce soit écrit ici **et** dans `THREAT-MODEL.md`.

Règle de compatibilité : une variante nouvelle d'une énumération qui voyage n'est envoyée qu'à un appareil **connu pour être en 1.1.0 ou plus** (`rec.version`, annoncée dans `Hello`). Tout le reste passe par des octets à la suite (`declined-proto/src/extra.rs`). Une 1.0.4 à 1.0.6 doit continuer à parler et appeler comme avant.

## A. Relais ouvert à tous

But : quelqu'un qui n'est l'ami de personne installe Declined et peut parler, sans rien configurer, par le relais de la communauté. La personne qui l'héberge ne lit rien, n'est l'amie de personne, et ne met ni sa maison ni sa connexion en danger.

**Adresse.** L'appli ne connaît que l'adresse `.onion` de ce relais. Son nom ordinaire, qui mènerait à l'adresse IP d'une maison, n'est jamais écrit dans l'appli, le dépôt ou la documentation, et le relais ne le donne pas aux inconnus. Le relais ne voit pas non plus l'IP des inconnus.

**Service public du relais** (`[public]` dans la configuration, éteint par défaut) :
- `enabled`, et un interrupteur sans redémarrage : `declined-relay public off|on|status`.
- Une boîte publique se demande sans code, contre une **preuve de travail** (Argon2id, environ 1 à 2 s sur un PC, difficulté qui monte quand les demandes affluent), liée à l'appareil, à l'heure et au relais, donc ni réutilisable ni préparée d'avance.
- Limites par défaut, toutes réglables : 40 Mio par boîte, fichier de 25 Mio, 7 jours, 30 dépôts par minute, 512 Kio/s par personne ; boîte inutilisée 30 jours : effacée. Pour l'ensemble du public : 1 000 boîtes, 10 Gio, 300 liaisons simultanées, 2 Mio/s en tout.
- **Les amis d'abord** : boîtes du propriétaire et de ses amis comptées à part, avec leur place, leurs liaisons et leur débit réservés. Le public ne prend jamais ce qui leur est réservé, et il est ralenti dès que les amis ont besoin de débit. Un test sature la partie publique et vérifie qu'un ami garde un service normal.
- Un jeton public ouvre le relais (liaisons iroh) avec ces mêmes limites. Aucun journal d'identité, d'adresse ou de conversation ; seulement des compteurs.
- `status` montre les compteurs publics. Aucune nouvelle prise réseau.

**Dans l'appli.** Constante `COMMUNITY_RELAY` (vide dans les versions compilées sans elle). Au premier lancement, le questionnaire propose « Relais de la communauté » : ce que c'est, que la personne qui l'héberge voit des heures et des volumes mais ni le contenu ni l'adresse IP, qu'il passe par Tor, et comment prendre le sien. Accepté : boîte demandée en arrière-plan. Un relais à soi ou prêté par un ami le remplace toujours. Page *Relais et réseau* : l'activer, le couper, voir sa place utilisée. Jamais utilisé par une identité séparée sans boîte à elle.
- Refus ou panne du relais : message clair, l'appli reste utilisable.

**Appels entre inconnus.** Tor ne suffit pas pour la voix. Ouvrir soi-même un passage sur sa box (UPnP, NAT-PMP, PCP : fonction `portmapper` d'iroh) permet le direct sans serveur tiers. Seulement si les appels directs sont permis (jamais avec `relay_calls`, mode fantôme ou identité séparée), avec un réglage « Ouvrir un passage sur ma box pendant les appels ». Si le direct échoue : la voix passe quand même par Tor, et l'appli dit pourquoi la qualité est moindre.

## B. Même compte sur plusieurs appareils

### B.1 Clés
- **Clé racine** (hybride, nouvelle) : créée sur l'**appareil principal** au premier ajout, n'en sort jamais, sauf dans le fichier de secours. Elle ne signe qu'une chose : la **liste des appareils** (`DeviceList`, le principal d'abord, version croissante). Un compte qui n'ajoute jamais d'appareil n'a pas de racine et garde la carte d'avant, octet pour octet.
- **Clé d'identité** : partagée avec les appareils ajoutés, comme Signal. Elle signe messages, opérations et pré-clés, et garde la compatibilité avec les anciennes versions.
- **Clés d'appareil** (réseau, KEM, pré-clés) : créées sur chaque appareil, n'en sortent jamais. Chaque appareil a ses sessions, sa boîte aux lettres, ses jetons de dépôt, ses copies.
- **Seul le principal signe la carte du compte.** Deux auteurs se disputeraient son numéro de révision et ses pré-clés. Un appareil ajouté signe sa propre carte (`DeviceCard` : pré-clés, relais, adresses), et confie un changement de profil au principal.
- Ce que ça garantit : un appareil retiré ne peut ni se remettre dans la liste, ni en ajouter un, ni ouvrir une session avec un ami à jour, ni lire la suite. Ce que ça ne garantit pas, à écrire tel quel : qui a volé un téléphone **déverrouillé** possède la clé d'identité ; pour s'en débarrasser tout à fait, il faut changer d'identité (la page *Appareils › Appareil perdu ou volé* le dit).

### B.2 Ce que voient les amis
- La carte porte, à la suite, `AccountExtra { root, list }`. Un ami **épingle** la racine la première fois, et seulement si la carte lui est **présentée par l'appareil principal lui-même** (liaison ou dépôt prouvés comme venant de sa clé réseau). Une carte transmise par quelqu'un d'autre n'épingle rien : la clé d'identité suffit pour en fabriquer une.
- Ensuite, seule une liste signée par cette racine, de version supérieure, est acceptée, d'où qu'elle vienne. Le reste de la carte n'est plus cru **que de l'appareil principal** : sinon, un téléphone volé publierait une carte au numéro énorme, et plus aucune vraie carte (donc plus aucun retrait) ne passerait.
- Une fois la racine épinglée, on regarde **l'appareil d'abord, la racine ensuite**. Racine et liste sont publiques : un voleur peut les recopier telles quelles à côté de son propre certificat. Une carte qui nomme un autre appareil principal que celui qu'on connaît n'est donc jamais crue, quoi que dise la suite.
- Dans ce cas : **alerte, sans blocage**, et la vraie carte reste. Bloquer donnerait au voleur le moyen de couper la conversation autant de fois qu'il veut, et comparer les mots n'apprendrait rien : ils sont justes, puisqu'ils ne portent pas sur la racine.
- Seul l'appareil principal en personne peut proposer une nouvelle racine (restauration d'un fichier d'avant ; il garde sa clé réseau, qui est dans le fichier). Là, la conversation se bloque jusqu'à la comparaison des mots.
- Une carte transmise par quelqu'un d'autre ne fige rien : celle que l'appareil principal présente lui-même la remplace, même avec un numéro plus petit.
- **Tant qu'aucune racine n'est épinglée** (compte à un seul appareil), rien ne change par rapport à la 1.0.6 : qui présente une carte signée avec la clé d'identité volée déclenche l'alerte et le blocage, mais son ordre d'effacement est exécuté.
- Un message venu d'un appareil que ni la carte ni la liste ne nomment n'est jamais traité, même un effacement. (Avant, qui avait volé la clé d'identité pouvait écrire sans alerte tant qu'il ne présentait pas de carte.)
- Chaque appareil d'un ami reçoit de moi un **jeton de dépôt différent** : il prouve de quel appareil vient un dépôt. Un nouvel appareil ne reçoit jamais ceux du principal.
- Les mots de vérification ne changent pas quand on ajoute un appareil : ils portent sur l'appareil principal. Ajout : une ligne discrète chez les amis (« X utilise un nouvel appareil »).
- 5 appareils au plus. Un ami à jour chiffre pour chacun d'eux ; en ligne si l'un l'est. Il confirme la liste qu'il accepte (`ListSeen`) : un appareil ajouté n'écrit directement qu'à qui l'a confirmée.
- **Ami en 1.0.6 ou avant** : un deuxième appareil lui paraîtrait une clé volée. Le téléphone ne le contacte donc jamais directement : ses messages passent par l'appareil principal, qui les envoie dès qu'il est allumé, et lui transmet les réponses. Pas d'appel avec lui depuis le téléphone. L'interface le dit.
- **Nouvelles relations** (inviter, ajouter un ami, rejoindre un serveur) : depuis l'appareil principal seulement, puisque les mots portent sur lui. Accepter ou refuser une demande marche partout.

### B.3 Ajouter un téléphone
1. PC : *Paramètres › Appareils › Ajouter un appareil*, mot de passe redemandé. Un QR code s'affiche 2 minutes, usage unique : adresses (réseau de la maison, relais), appareil réseau éphémère, 32 octets de secret, empreinte de l'identité jetable qui signe la clé KEM éphémère.
2. Le téléphone scanne (ou on y colle le même texte) et ouvre une session hybride ordinaire (X25519 + ML-KEM-1024) entre deux identités jetables ; le secret du QR entre dans les données associées de chaque message.
3. Les deux écrans montrent **les mêmes trois mots** ; le PC montre aussi le nom du téléphone. La personne confirme **sur le PC**. Sans cette confirmation, rien n'est envoyé : photographier le QR ne suffit pas. Un second appareil avec le même QR est refusé, et ne montre aucun mot.
4. Le téléphone envoie ses clés publiques et l'accord de sa clé réseau. Le PC le certifie, signe la nouvelle liste, envoie la clé d'identité et l'état du compte.
5. Le téléphone enregistre tout d'un bloc, puis le confirme. Alors seulement les amis sont prévenus.
- Transmis : profil, contacts, serveurs, conversations, réglages communs, images, sons, autocollants, messages des **30 derniers jours** ; fichiers à la demande. **Jamais** : clé racine, mots de passe, mot de passe de contrainte, clé USB, identités séparées (ni leur existence), sessions, jetons de dépôt, relais du PC (le téléphone reçoit sa propre boîte sur ce relais), capsules en attente (elles s'ouvriraient deux fois), lectures uniques. Conversations cachées : transmises cachées, avec leur code.
- Coupure au milieu : rien. Le téléphone n'a rien écrit ; le PC signe une liste sans lui. Si seul le dernier mot s'est perdu, le téléphone reçoit l'ordre de s'effacer à sa première connexion : jamais un compte à moitié. Le PC garde pour cela le certificat de l'appareil jamais confirmé, 180 jours.

### B.4 Rester d'accord
- Variante `AppPayload::Own(…)`, acceptée seulement d'un appareil de MA liste, par une session ordinaire ou la boîte aux lettres.
- Tout ce qu'un appareil envoie est recopié vers les autres ; ce que le principal reçoit d'un appareil qui ne connaît pas l'un des miens lui est transmis ; dédoublonné par identifiant. À chaque connexion (et toutes les dix minutes), les journaux sont comparés comme avec un ami.
- Lus, sourdine, dossiers, notes, amitiés, profil, statut, conversations cachées, réglages communs : le plus récent gagne. « Récent » se lit sur une horloge commune qui rattrape toujours celle des autres appareils ; un téléphone mal réglé ne fige rien. Tor, adresse cachée, micro… restent propres à chaque appareil (recopiés une fois, à l'ajout).
- Un appel sonne partout ; répondu ou refusé sur l'un, il se tait sur les autres. Rejoindre un salon sur le téléphone fait quitter le PC. Une seule présence.
- Un ordre d'effacement daté à plus de dix minutes dans le futur (téléphone mal réglé, ou volé) vaut « maintenant » : sinon tout ce qu'on écrirait d'ici là serait refusé en silence. L'appareil principal le signe de nouveau à la bonne heure avant de le faire suivre.
- Copies en attente pour un appareil éteint : une seule fiche par personne, 64 Mo au plus, rien au-delà d'un mois ; la comparaison des journaux rend le reste. Une personne bloquée n'est pas relayée.
- Baux : n'importe lequel de mes appareils les renouvelle ; le numéro le plus haut est partagé. Effacement, panique, mot de passe de contrainte : l'ordre touche aussi mes autres appareils, et chacun prévient à son tour les amis qui ne connaissent que lui.
- *Paramètres › Appareils* : nom, dernière activité, **Retirer** (principal seulement). Le téléphone peut partir de lui-même (**Quitter**). Un retrait change aussi les clés de tous les baux, que l'appareil connaissait. Retiré, il efface tout à sa prochaine connexion, preuve à l'appui (la liste signée sans lui), et les amis cessent aussitôt de chiffrer pour lui.
- Perte du PC : le fichier de secours restaure l'appareil principal, racine comprise. La liste repart avec lui **seul** : un appareil retiré depuis la sauvegarde ne doit pas revenir avec elle. Un téléphone encore là l'apprend et garde ce qu'il a ; il faut l'effacer puis l'ajouter de nouveau. Les amis voient la même alerte qu'avant (nouvelles clés).

### B.5 Preuves
`engine/devices_tests.rs` : ajout, refus, mots, code expiré, rejoué ou photographié, coupure ; liste forgée, ancienne ou d'une autre racine ; appareil retiré qui insiste ; jetons de dépôt ; messages croisés pendant que l'un est éteint ; ami en 1.0.6 ; appels ; panique ; restauration ; compteurs et horloge fausse ; compte à un seul appareil inchangé. L'essai « espion » (`a_spy_on_the_wire…`) couvre aussi l'ajout d'un appareil.

## C. Android
- Même code : `app/src-tauri` compilé pour Android (Tauri 2), même cœur, mêmes tests. Android 10 et plus, `arm64-v8a`, et `x86_64` pour l'émulateur.
- **Coffre** : mot de passe comme sur PC ; déverrouillage par empreinte au choix, avec une clé du Keystore matériel (`sealer`). Pas de sauvegarde Google (`allowBackup=false`), aucune donnée hors du dossier privé.
- **Confidentialité** : `FLAG_SECURE` (captures et aperçu des applis récentes), presse-papiers marqué sensible, notifications discrètes par défaut sur l'écran verrouillé, aucune bibliothèque Google, WebView sans aucun accès réseau.
- **Rester joignable sans Google** : service au premier plan (`remoteMessaging`), notification permanente discrète, une seule liaison légère vers le relais. Écran éteint : pas de faux trafic, relève espacée, et au bout de quelques minutes le téléphone raccroche avec chaque ami d'accord pour le rappeler (`engine/nap.rs`) : il ne reste que la liaison au relais, et l'ami le voit toujours en ligne. Un ami en version plus ancienne garde sa liaison. Demande d'exemption d'économie de batterie expliquée. Réglage pour couper : l'appli ne reçoit alors qu'ouverte.
- **Appels** : service `phoneCall`/`microphone`, écran d'appel entrant plein écran, haut-parleur, Bluetooth, capteur de proximité, la musique se met en pause.
- **Mises à jour** : même annonce signée que le PC, avec un bloc `android` ; APK vérifié (signature hybride, taille, empreinte, même certificat) avant `PackageInstaller`. Activé par défaut, désactivable, par Tor si Tor est actif.
- Sans objet sur téléphone, donc absent : affichage en jeu, raccourci panique global (remplacé par un bouton), clé USB, détection d'OBS, micro partagé, pare-feu.

## D. Interface mobile
Fidèle à Discord mobile (captures privées), avec nos couleurs, icônes et fonctions. Même code Svelte, disposition choisie par la largeur (`< 700 px`) :
- Rail des serveurs et liste à gauche, conversation en plein écran qui glisse par-dessus, retour par geste ; carte du profil en bas de l'accueil, avec la cloche.
- Fenêtres et menus : **feuilles qui montent du bas**, avec poignée, fermées en glissant. Appui long = clic droit.
- Zone de saisie flottante ; `+` ouvre photos et actions à la place du clavier ; émojis et autocollants au même endroit, même hauteur.
- Détails d'un salon en plein écran, à onglets : membres, multimédia (l'album), épinglés, fils. Paramètres : listes groupées dans des cartes arrondies, une page par rubrique.
- Appel : grille plein écran, barre de commandes flottante, réduction en bandeau.
- Cibles de 44 px au moins, encoches et clavier respectés (`env(safe-area-inset-*)`), aucun survol nécessaire.
