# Declined — architecture (codename provisoire, le nom final viendra plus tard)

Messagerie façon Discord, **sans serveur central**, chiffrée de bout en bout en **hybride classique + post-quantique**.
Windows, et Android 10 et plus (même cœur, même interface ; coque propre au téléphone dans `app/src-tauri/src/android` et `gen/android`). Rust + Tauri 2 + Svelte 5. Licence AGPL-3.0-or-later.

## Principes non négociables
1. Rien ne sort d'un PC en clair. Ni le relais, ni la boîte aux lettres ne peuvent lire contenu, noms de salons, pseudos, réactions, fichiers ou appels.
2. Aucune donnée personnelle demandée ni collectée. Aucune télémétrie, aucun appel réseau vers un service tiers (pas d'aperçus de liens, pas de GIF intégrés, pas de relais publics n0, pas de DNS n0). Seule exception, désactivable : la recherche de mises à jour lit un fichier public sur GitHub, sans identifiant (par Tor si l'option est active).
3. Hybride partout : la sécurité tombe seulement si l'algorithme classique ET le post-quantique sont cassés.
4. Tout ce qui est sur disque est chiffré (coffre déverrouillé par mot de passe à l'ouverture).
5. Faible consommation : pas d'Electron, pas de boucle active, interface légère.

## Organisation du dépôt
```
Cargo.toml                 workspace
crates/declined-crypto         TOUT le chiffrement (seul endroit où l'on touche aux primitives)
crates/declined-proto          types échangés sur le réseau (serde + postcard), versionnés, sans logique
crates/declined-core           identité, coffre (SQLite chiffré par lignes), réseau iroh, sessions, serveurs, sync, boîte aux lettres (client)
crates/declined-relay          binaire pour le HomeLab : relais iroh auto-hébergé + boîte aux lettres chiffrée
app/                       Tauri 2 (src-tauri) + interface Svelte 5 (ui)
deploy/homelab             service systemd / conteneur durci + pare-feu + doc d'ouverture de port
docs/                      ARCHITECTURE, CRYPTO, THREAT-MODEL, RELAY
references/                captures privées (NE JAMAIS COMMITER — .gitignore)
```
Pour éviter les verrous Cargo entre agents qui compilent en parallèle : chaque agent utilise son propre `CARGO_TARGET_DIR` (ex. `target-crypto`, `target-relay`).

## Identité et appareils
- **Identité** = paire de clés de signature hybride long terme (Ed25519 + ML-DSA-87), générée une seule fois. Ne jamais en régénérer si un coffre existe (garde-fou explicite).
- **Appareil** = clé iroh Ed25519 aléatoire (NodeId) + clés KEM hybrides, certifiées par l'identité (`DeviceCert` signé hybride). Un compte a un appareil **principal** et jusqu'à quatre autres, nommés dans une `DeviceList` signée par la **clé racine** du principal (détail : `ANDROID-ET-RELAIS.md`, partie B).
- Dans le moteur, une file d'envoi, une session, un jeton et une boîte aux lettres vont à un appareil (`engine/devices.rs`), jamais à une personne. Mes propres appareils se parlent par `AppPayload::Own` (`engine/own.rs`) ; `engine/link.rs` ajoute un appareil par QR code.
- **Pseudo / avatar / bio / statut** : profil signé, chiffré pour les contacts seulement.
- Fichier de secours : export chiffré par un 2e mot de passe (identité + contacts + serveurs, messages optionnels).

## Réseau (iroh 1.7)
- `Endpoint` iroh avec uniquement les relais configurés par l'utilisateur ou appris de ses contacts. Aucun relais ni annuaire n0, pas de DNS public de secours, pas d'UPnP dans iroh (sa fonction n'est même pas compilée). Seule exception, éteinte par défaut : `engine/passage.rs` demande un port à la box pendant un appel direct, puis le rend.
- Relais de la communauté (`engine/community.rs`) : adresse `.onion` fixée à la compilation par `DECLINED_COMMUNITY_RELAY` (ligne `declined-public:…` affichée par `declined-relay public status`) ; absente, la fonction n'apparaît pas. Côté relais, deux entrées qui ne partagent que le stockage : chacune a son relais iroh, son service de boîtes, sa clé et sa `.onion` (`PublicSide` dans `server/mod.rs`). `server/public.rs` trie les visiteurs de chacune et tient les places et le débit ; `server/service.rs` tient les boîtes publiques, à part dans `public.bin`.
- **Aucun annuaire public** (la DHT envisagée au départ a été abandonnée : elle publiait les adresses IP). Les adresses viennent des codes d'invitation, des cartes de contact signées et des relais.
- Quelqu'un sans relais adopte celui de la personne qui l'invite. Adresse cachée (`relayCalls`) et aucun relais : aucune liaison ne s'ouvre, l'appli le dit et propose d'en ajouter un. Sans aucun relais, l'appli fonctionne sur le réseau local.
- ALPN : `declined/msg/1` (messages), `declined/file/1` (fichiers par blocs, reprise), `declined/call/1` (médias), `declined/mailbox/1` (boîte aux lettres).
- Un message part en direct si la personne est joignable, sinon dans sa boîte aux lettres depuis une clé réseau jetable, sinon il attend dans une file chiffrée sur le disque.
- Option Tor (désactivée par défaut) : client Arti intégré ; les relais ne sont joints qu'à travers Tor, et aucune question DNS ne part. Une fois deux personnes reliées par le relais, iroh passe la liaison en direct si les deux l'acceptent (`NetOptions::open`). Avec « Cacher ton adresse IP aux autres » (`relayCalls`, inclus dans le mode fantôme), aucune prise UDP n'existe : tout reste dans Tor.
- Appels : par défaut, liaison directe et rien d'autre ; si elle est impossible, l'appel le dit. Jamais par un relais sans l'avoir choisi.
  - Adresse IP cachée (`relayCalls`, ou Tor) : il suffit que l'un des deux le demande. Il annonce dans sa session chiffrée où le joindre (`CallVia`), n'a **aucune prise UDP**, et l'autre se connecte par le relais. Une liaison du mauvais genre est fermée. Sans relais, l'appel est refusé avec une phrase claire. `relayCalls` vaut pour toute l'appli : messages et fichiers passent aussi par le relais, sinon ils montreraient l'adresse. Le changer redémarre le réseau.
  - Avec Tor : si j'ai un compte sur un relais joignable sans Tor, un appareil éphémère s'y branche **sans Tor** le temps de l'appel (ce relais et mon fournisseur d'accès voient donc cette connexion, mes interlocuteurs non). Sinon (relais d'un ami, ou `.onion` seulement), la voix traverse Tor, et l'appel prévient du retard.
  - Image par un relais : 4 Mbit/s au plus par liaison, l'envoi de la maison étant partagé.
  - Débit constant (`constantCallRate`) : 50 paquets de voix par seconde, tous de même taille, qu'on parle, qu'on se taise ou que le micro soit coupé. Le remplissage est chiffré comme le reste et jeté par le cœur de l'autre. Environ 16 Ko/s par personne à deux. Restent visibles : l'appel lui-même, sa durée, les images et le son d'un partage.
  - Voix modifiée (`voiceChange`, `call/worklets/voice.js`), chez celui qui parle, après la suppression de bruit, 24 ms. « Très grave », « grave », « aiguë », « très aiguë » : hauteur et timbre changés séparément, période par période (PSOLA) ; la mélodie reste et le changement se défait en grande partie. « Reportage » : vocodeur ; on ne garde toutes les 5 ms que la puissance dans 21 bandes larges (lissées pour effacer la hauteur) et le degré de voisement ; on retire de ces bandes le timbre moyen de la personne et les détails (10 coefficients gardés), on resserre la force, et la voix émise est fabriquée à neuf (hauteur tirée au hasard, sans lien avec la vraie, mêlée de bruit) avec un timbre commun dont trois zones sont déplacées. Mesures et outils : `outils/voix-mesures/`. Réglages tirés à chaque appel, en légère dérive. Ne rend pas anonyme : mots, accent, rythme restent. Un changement de mode repart d'une mémoire vide ; si le module s'arrête, le micro se coupe : la vraie voix ne part jamais à la place. L'ancienne valeur `neutral` est lue comme `report`.
  - Voix : un datagramme par trame (20 ms), jamais renvoyé ; 1 à 4 copies des trames précédentes selon les pertes mesurées. Image : un flux QUIC par image, abandonné s'il est en retard, envoyé seulement à ceux qui regardent. Un écran partagé (image et son) ne part vers personne avant son clic sur « Regarder », et ce clic ne vaut que pour ce partage. Avec `screenPreviews` (désactivé par défaut), les autres participants en reçoivent une image par minute.
  - Table de sons : seul le numéro du son voyage (`VoiceMsg::Sound`), chacun joue sa copie. Un fichier de son n'est accepté que sous une forme unique, réécrite par le cœur (`engine/sounds.rs`) : aucune métadonnée, 5 s au plus. Hors du serveur de l'appel, seuls les sons livrés marchent : nommer celui d'un autre serveur dirait qu'on y est.
  - Taille des paquets de voix : Opus en débit constant, par paliers choisis d'après le réseau, complétés de zéros avant chiffrement. Elle ne dépend que du palier et du nombre de copies, jamais de ce qui est dit (RFC 6562). Sans le débit constant, les moments où l'on parle restent visibles.
  - Débit : contrôleur propre aux appels (`engine/voice/media.rs`), qui suit la file d'attente et non la perte seule. Il est posé sur toutes les connexions, car l'usage d'une connexion ne se lit pas à son arrivée (poignée de main post-quantique sur plusieurs paquets), mais ne s'active que pour un appel ; messages et fichiers gardent Cubic. La voix est servie d'abord ; l'image perd du débit, puis de la définition, puis des images par seconde (« Texte net » : images par seconde d'abord).
  - « Je regarde / je ne regarde plus » : message de contrôle chiffré, adressé à la seule personne qui partage, répété toutes les 3 s, oublié après 10 s ou dès que la liaison tombe. Jamais écrit sur le disque.
  - Réception bornée par personne : 128 images en cours, 8 Mio, 5 s chacune.
  - Banc d'essai : `outils/banc-appels` (réseau simulé), `app/ui/tests/call` (Chromium, puis deux vraies applis). Toujours par `outils/doux.py`.

## Couches de chiffrement (détail dans docs/CRYPTO.md)
1. Transport iroh (QUIC/TLS 1.3, échange hybride) : on ne s'y fie pas pour la confidentialité.
2. **Session par paire d'appareils** : établissement hybride X25519 + ML-KEM-1024, puis cliquet hybride à chaque changement de sens. **Tout** passe par là, y compris les serveurs : chaque message est chiffré séparément pour chaque destinataire (50 membres au plus). Une personne exclue ne reçoit plus rien, sans clé de groupe à renouveler. (`group.rs` existe pour de futurs grands serveurs, il n'est pas utilisé.)
3. **Journaux** : dans les serveurs et les groupes, chaque opération (message, réaction, rôle, expulsion…) est signée en hybride par son auteur, avec la conversation dans la signature ; un membre peut donc transmettre l'historique d'un absent sans pouvoir le falsifier. Les MP à deux ne sont pas signés (déni plausible).
   Les identifiants (message, salon, fil, rôle, serveur) sont calculés à partir du contenu signé : personne ne peut les choisir. Chaque opération de serveur nomme celles qui la précèdent, et un retrait de droits annule tout ce que la personne visée présente comme simultané : antidater ne sert à rien.
   Une opération n'est jugée que sur celles dont elle dépend ; une opération interdite n'entre jamais dans le journal, chez personne. Exception mesurée : une opération ordinaire (surnom, message épinglé…) déjà vue par un membre non visé survit au retrait. Ces règles doivent donner le même résultat sur tous les PC : les changer impose un nouveau numéro de protocole.
   **Exclusion temporaire** : un message est refusé si son auteur est exclu à l'heure où on le REÇOIT (sa date et l'état du serveur qu'il annonce n'y changent rien), ou s'il est daté d'une exclusion, d'où qu'il vienne. Un message d'avant l'exclusion, encore inconnu, est cru tout de suite d'une personne qui gère les messages, des autres après la fin. Une exclusion l'emporte sur une levée décidée en même temps.
   **Journal des actions** : relu dans ces opérations, rien n'est enregistré pour lui. Une suppression de modération nomme l'auteur du message ; si elle ment, elle est sans effet.
   **Sondage** : un vote est une opération comme une autre, le dernier d'une personne (dans l'ordre commun) remplace les précédents. La date écrite dedans ne prouve rien : arrivé après la fin (heure de réception, ou de dépôt donnée par ma boîte aux lettres), il n'est cru que d'une personne qui gère les messages (`engine/polls.rs`).
   Le numéro d'un fichier est calculé à partir de son auteur et de sa clé : personne ne peut annoncer un autre fichier sous le même numéro.
   Amitié, durée des éphémères et boîte aux lettres : commandes numérotées, une ancienne qui arrive en retard est ignorée.
4. **Fichiers** : clé aléatoire par fichier, blocs de 1 Mio, empreinte vérifiée avant déchiffrement.
5. **Appels** : chacun chiffre avec sa propre clé ; elle avance à chaque arrivée et change au hasard à chaque départ.
6. **Au repos** : Argon2id → clé maîtresse ; chaque ligne SQLite scellée, identifiants remplacés par des index aveugles.
7. **Bail** : ce qu'on garde de quelqu'un est scellé par une clé qu'il nous prête (30 jours, renouvelée automatiquement). Panique, révocation ou absence prolongée : la clé est détruite.

## Moteur (crates/declined-core)
`engine/state.rs` décide et range (synchrone, sans réseau) ; `engine/mod.rs` achemine ; `app.rs` reçoit les commandes de l'interface (noms de `backend.ts`). `outils/verifier_contrat.py` contrôle que chaque commande et chaque réglage est branché des deux côtés. `engine/tests.rs` simule plusieurs PC dans un même processus, avec un vrai relais.

## Mots de vérification (obligatoires)
Code d'invitation → affichage des mots de vérification (liste BIP39 française, ≥ 8 mots) calculés à partir des deux identités et de leurs appareils → les deux personnes comparent → seulement alors la demande d'ami peut être envoyée. Toute rotation inattendue de clé d'un ami bloque la conversation avec une alerte.

## Fonctions (parité Discord, V1 complète)
Amis (en ligne / tous / en attente / bloqués / ajouter), demandes d'amis, demandes de messages, MP et MP de groupe, serveurs (catégories, salons texte, salons vocaux permanents, fils), rôles et permissions (admin, modérateur, personnalisés), invitations réglables (usages, durée, révocation), répondre, modifier, supprimer, épingler, réactions, emojis personnalisés par serveur, mentions, recherche locale, statuts (en ligne, inactif, ne pas déranger, invisible) + statut personnalisé, « en train d'écrire », « lu », messages éphémères par salon, fichiers sans limite (images/vidéos lues dans l'appli), appels audio/vidéo, partage d'écran, messages vocaux, sondages, table de sons, paramètres utilisateur et serveur.

## Interface : fidèle à Discord
Exigence de l'utilisateur : disposition, proportions, densité, comportements, raccourcis et parcours **identiques** à Discord (bureau, thème sombre), pas une approximation. Modèles : `references/discord/*` (privé). Mesures de base (fenêtre 1920 px) : rail des serveurs 72 px, colonne des salons 240 px, en-tête 48 px, liste des membres / panneau de profil 340 px, barre utilisateur en bas de la colonne des salons, zone de saisie arrondie en bas. Survol de message = fond légèrement plus clair + barre d'actions flottante à droite. Seuls le logo, le nom, le jeu d'icônes (Lucide) et les sons sont propres à l'appli. Accent : bleu froid. Chaque écran est comparé côte à côte avec la capture correspondante avant livraison.

## Protections propres à l'appli
- Fenêtres exclues des captures (`SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`).
- Affichage en jeu (`app/src-tauri/src/overlay`) : pendant un appel, une fenêtre Windows à nous (superposée, traversée par la souris, sans focus, hors des captures), dessinée en Rust. Aucune injection dans les jeux. Jamais verrouillée ni en mode fantôme.
- Détection de logiciels d'enregistrement connus → avertissement (badge dédié, différent du badge « version non officielle »), on ne coupe pas l'appel.
- Bouton panique (raccourci global immédiat) : révocation des baux + ordre d'effacement forcé aux autres appareils + effacement sécurisé local + verrouillage.
- Versions officielles signées (clé de publication hybride) ; un pair non officiel est bloqué par défaut (autorisable par les admins d'un serveur) et marqué d'un triangle « ! ».
- Verrouillage automatique après inactivité.
- Mises à jour (`app/src-tauri/src/update.rs`) : recherche au lancement, avant le mot de passe, puis toutes les 4 h ; installation à la demande seulement. L'annonce `latest.json` porte une signature hybride sur la version, l'adresse, la taille, l'empreinte et les nouveautés ; jamais de retour à une version antérieure.

## Ce qui reste visible (à dire honnêtement dans le README)
IP visibles par le relais et par les correspondants en liaison directe (messages, fichiers, appels) ; heures de connexion visibles par le relais ; une appli modifiée par un expert peut ignorer l'effacement ou les blocages ; un téléphone peut filmer l'écran ; la capture audio système ne peut pas être empêchée de façon fiable sous Windows.
