# Declined — modèle de menace

Ce document dit **qui voit quoi**, contre quoi Declined protège, et où il ne protège pas. Il décrit ce que fait réellement la V1 ; les règles que les modules doivent respecter sont au §8.

## 1. En bref

- Le **contenu** (messages, fichiers, appels, noms de salons, pseudos, réactions) n'est lisible que par vous et vos correspondants. Ni le relais, ni la boîte aux lettres, ni votre fournisseur d'accès ne peuvent le lire, même en enregistrant tout pendant des années et même avec un futur ordinateur quantique.
- Les **métadonnées réseau** restent visibles : adresses IP, heures de connexion, volumes. Declined ne cache pas *que* vous utilisez Declined ni *quand*.
- Vos **correspondants** voient ce que vous leur envoyez. Aucune technique n'empêche quelqu'un de garder ce qu'il a pu lire : capture au téléphone, recopie, appli modifiée. L'effacement à distance et le bail sont des protections réelles contre l'oubli, la négligence et le vol ultérieur du PC d'un ami — pas contre un ami décidé à garder vos messages.
- Un **logiciel espion sur votre PC** pendant que le coffre est ouvert voit tout ce que vous voyez.
- Rien de tout cela n'a encore été **audité par un tiers**.

## 2. Ce qu'on protège

| Bien | Protection |
|---|---|
| Contenu des messages, fichiers, appels | Chiffrement de bout en bout hybride ; une clé par message ; clés renouvelées à chaque aller-retour |
| Qui écrit (authenticité) | Sessions authentifiées par des signatures hybrides ; dans les serveurs et les groupes, chaque opération est en plus signée par son auteur |
| Passé, si un appareil est saisi plus tard | Confidentialité persistante (clés détruites) + bail (clé prêtée, à échéance) |
| Futur, après un vol de clés | Réparation au premier aller-retour (nouvelles clés hybrides) |
| Données sur disque | Coffre Argon2id + XChaCha20-Poly1305 par ligne |
| Identité des interlocuteurs | Mots de vérification obligatoires |

## 3. Qui voit quoi

| Observateur | Voit | Ne voit pas |
|---|---|---|
| **Fournisseur d'accès, Wi-Fi, État sur le réseau** | Que votre IP parle en QUIC à d'autres IP (relais, pairs) ; heures, volumes, durée des appels (trafic continu) | Tout contenu ; identités Declined ; noms ; à qui vous parlez au-delà des adresses IP |
| **Relais** (HomeLab) | IP et `node_id` des deux bouts des connexions qu'il relaie ; heures ; volumes | Contenu (double couche : iroh, puis bout en bout) ; identités Declined (l'identité est chiffrée dans la poignée de main). Un appel passe par lui quand le direct est impossible ou refusé : il en voit alors l'heure, la durée et le débit, jamais le son ni l'image |
| **Boîte aux lettres** (HomeLab) | IP du déposant et du releveur ; heure et taille des dépôts ; empreinte du jeton de dépôt (donc « cette boîte reçoit ») | Contenu ; expéditeur (l'enveloppe est scellée par une clé qui n'est jamais envoyée au relais, distincte du jeton qu'il voit) ; lien avec une identité Declined, s'il n'est pas révélé par l'IP |
| **Le relais d'un ami** (s'il a le sien) | Votre IP et l'heure, le temps de joindre cet ami ; l'appli l'oublie environ une minute après la dernière connexion qui s'en sert | Contenu, identités, vos autres contacts |
| **GitHub** (recherche de mises à jour, désactivable) | Votre IP et l'heure ; rien qui vous identifie dans l'appli. Avec Tor : l'adresse d'un nœud Tor | Tout le reste |
| **Microsoft** (moteur d'affichage WebView2) | Rien : l'appli lui coupe tout accès au réseau. Sans cette coupure, il se connectait de lui-même à Microsoft, y compris en mode Tor (mesuré le 2026-12-22) | — |
| **Un ami / membre d'un serveur** | Tout ce qui lui est destiné ; votre IP lors des connexions directes et des appels ; votre présence | Vos autres conversations ; les salons dont il n'a pas les clés ; rien de ce qui est écrit après son expulsion (chaque message est chiffré pour chaque membre actuel) |
| **Un membre expulsé** | Ce qu'il a déjà reçu (jusqu'à l'effacement/au bail, s'il utilise l'appli officielle) | Les messages suivants |
| **Quelqu'un qui intercepte un code d'invitation** | Votre empreinte, votre `node_id`, l'adresse de votre relais ; il peut tenter une demande | Vos messages et vos contacts ; se faire passer pour l'invité sans que les mots de vérification le trahissent |
| **Voleur du PC éteint ou verrouillé** | Des fichiers chiffrés ; leur taille ; l'en-tête du coffre | Rien sans le mot de passe ; sa seule voie est de deviner le mot de passe (256 Mio et ~0,3–1 s par essai) |
| **Logiciel espion sur le PC, coffre ouvert** | **Tout** : messages affichés, frappes, clés en mémoire, micro, écran | — |
| **Celui qui tient le HomeLab** (vous, ou un intrus) | Tout ce que voient le relais et la boîte aux lettres ci-dessus ; peut couper le service, retarder ou supprimer des dépôts | Contenu ; ne peut ni forger ni modifier un message sans être détecté |

Les protections de fenêtre (exclusion des captures d'écran, détection des enregistreurs) ne font pas partie du chiffrement : elles gênent les captures courantes sur un PC honnête, elles n'arrêtent ni un téléphone qui filme l'écran, ni une capture audio système, ni une appli modifiée.

## 4. Ordinateur quantique : ce qui tient, ce qui dépend de quoi

**« Récolter maintenant, déchiffrer plus tard »** — un adversaire enregistre aujourd'hui tout le trafic chiffré et attend un ordinateur quantique.

| Élément | Face à cet adversaire |
|---|---|
| Établissement des sessions | Protégé : secret tiré de X25519 **et** de ML-KEM-1024 ; casser X25519 ne suffit pas |
| Chaque pas du ratchet | Protégé : idem, à chaque changement de sens |
| Messages de serveur et de groupe, clés de fichiers et d'appel, baux | Protégés : aléatoires, transportés dans les sessions ci-dessus |
| Chiffrement symétrique (XChaCha20, 256 bits) | Protégé : la recherche quantique (Grover) laisse ~128 bits de marge |
| Coffre local | Protégé si le mot de passe est fort ; le quantique n'apporte qu'un gain limité contre Argon2id, mais un mot de passe faible reste faible |
| Couche transport iroh (TLS 1.3) | **Non comptée** : classique. Les métadonnées qu'elle protège aujourd'hui (en-têtes, `node_id` en transit) pourraient être relues plus tard. Le contenu non, grâce au bout en bout |

**Authenticité** — pour *falsifier*, il faut l'ordinateur quantique **au moment de l'attaque** (pas de falsification rétroactive utile d'une conversation passée) :

| Élément | Faux possible si… |
|---|---|
| Identité, certificat d'appareil, pré-clé, ouverture de session, bail, révocation, ordre d'effacement, version officielle | Ed25519 **et** ML-DSA-87 cassés tous les deux |
| Message de serveur ou de groupe « au nom d'un autre membre », action de modération | Ed25519 **et** ML-DSA-87 cassés tous les deux |
| Mots de vérification | Reposent sur SHA3 et Argon2id : pas d'avantage quantique utile |
| `node_id` iroh (Ed25519 seul) | Un adversaire quantique pourrait usurper le **point réseau**, donc recevoir des connexions à votre place ; il ne pourrait ni lire ni se faire passer pour vous (les sessions exigent les clés hybrides) |

**Si c'est ML-KEM ou ML-DSA qui tombe** (attaque mathématique classique sur ces schémas récents, ou bogue dans leur implémentation non auditée) : la moitié classique tient, on est au niveau de Signal avant 2023. C'est la raison d'être de l'hybride.

## 5. Bail et effacement à distance : ce que ça garantit vraiment

| Situation | Résultat |
|---|---|
| L'ami utilise l'appli officielle, en ligne | Révocation ou ordre d'effacement appliqués immédiatement, sans confirmation |
| L'ami est hors ligne pendant la panique | L'ordre l'attend (boîte aux lettres, pairs). Même s'il ne le reçoit jamais : à l'échéance du bail, son appli détruit la clé au prochain lancement |
| Son PC est éteint puis saisi **après** que l'appli a détruit la clé | Messages irrécupérables, même avec son mot de passe : la clé n'existe plus |
| Son PC est saisi **avant** que l'appli ait pu tourner (éteint depuis la panique), et l'attaquant obtient son mot de passe de coffre | La clé de bail est encore dans son coffre : **messages lisibles**. L'échéance n'est pas appliquée par les mathématiques mais par l'appli de l'ami |
| L'ami a reculé son horloge | L'appli mémorise la plus grande heure vue et tolère deux jours de recul ; au-delà, elle suit l'heure du PC (sinon une erreur de réglage corrigée effacerait les éphémères dès leur arrivée). Reculer volontairement l'horloge de plus de deux jours prolonge donc un bail tant qu'elle reste fausse. À l'inverse, un bond de plus d'un an en avant ne détruit rien : l'appli prévient, et ne croit cette heure qu'au lancement suivant |
| Je suis resté absent plus longtemps que le bail d'un ami | Ses anciens messages disparaissent chez moi ; ceux qu'il a écrits pendant mon absence arrivent normalement |
| L'ami utilise une appli modifiée, a copié le texte, a photographié l'écran | **Aucune protection.** Ce qui a été affiché à quelqu'un ne peut pas lui être repris |
| Un tiers envoie un faux ordre d'effacement en votre nom | Refusé (signature hybride) |
| Quelqu'un rejoue un de vos anciens ordres | N'efface que ce qui était antérieur à cet ordre |
| Un ami n'a pas reçu l'ordre et renvoie vos anciens messages à d'autres | Refusés : chacun se souvient de la date d'effacement |

Le badge « version non officielle » et le blocage par défaut limitent les modifications faciles. Ils ne peuvent pas prouver ce qu'exécute réellement l'ordinateur d'en face (voir `CRYPTO.md` §10).

## 6. Ce qui n'est pas protégé (à dire tel quel dans le README)

1. **Adresses IP** : vues par le relais et par vos correspondants (messages, fichiers et appels passent en direct quand c'est possible). L'option Tor cache la vôtre au relais ; vos correspondants la voient toujours quand la liaison passe en direct. Pour la cacher aussi à eux, il faut « Cacher ton adresse IP aux autres » (inclus dans le mode fantôme) : tout passe alors par les relais, à travers Tor, appels compris.
2. **Activité** : heures de connexion, volumes, durée des appels. Les messages ont quelques tailles standard, les fichiers sont arrondis (12 % au plus) et des faux messages brouillent les horaires (cinq crans). Le cran « constant » cache les moments où l'on écrit, pas le fait d'être connecté.
3. **Vos correspondants** : captures, copies, appli modifiée (§5).
4. **Votre PC compromis** pendant que le coffre est ouvert ; traces en mémoire, fichier d'échange, hibernation (le chiffrement du disque par Windows/BitLocker est recommandé en complément).
5. **Mot de passe faible** : Argon2id ralentit les essais, il ne sauve pas « azerty123 ». Pas de récupération : mot de passe perdu = données perdues (hors fichier de secours).
6. **Mots de vérification non comparés ou comparés par le même canal que l'invitation** : un intermédiaire actif n'est alors pas détecté. Les comparer de vive voix (appel téléphonique, en personne).
7. **Disponibilité** : qui contrôle le relais ou le réseau peut bloquer, retarder ou supprimer des messages (pas les lire ni les modifier). Un message n'est annoncé « distribué » qu'une fois écrit sur le disque de l'autre. Un ordre d'effacement peut donc être retardé ; le bail finit par s'appliquer quand même.
8. **Preuves** : votre correspondant détient une signature prouvant que vous avez ouvert une session avec lui (pas le contenu). Un message privé à deux n'est pas signé. En revanche, **dans un serveur ou un groupe, chaque message est signé** : un membre pourrait prouver à un tiers que vous l'avez écrit. C'est le prix d'un historique que chacun peut transmettre sans pouvoir le falsifier.
9. **Premiers messages avant la première réponse** : moins bien protégés dans le temps (voir `CRYPTO.md` §13.6).
10. **Vol de votre identité** (clé d'identité copiée) : le voleur peut se faire passer pour vous auprès de nouveaux contacts et émettre de faux ordres en votre nom jusqu'à ce que vos amis soient prévenus. Vos amis voient toutefois une alerte et la conversation se bloque si votre identité apparaît sur un autre appareil. Pas de mécanisme de révocation d'identité en V1 : il faut recréer une identité et refaire les vérifications. Jusqu'à la revérification, ses **messages** sont refusés, même transmis par un autre membre ; ses **actions de serveur** (rôles, salons, expulsions) restent valables selon ses droits, car les refuser chez les uns et pas chez les autres ferait diverger le serveur : c'est à un administrateur mieux placé de lui retirer ses rôles.
11. **Position dans certaines vidéos** : les données de localisation des photos et des vidéos MP4/MOV ordinaires sont retirées à l'envoi. Une vidéo MP4 « fragmentée » (certains logiciels de capture ou de diffusion) peut en garder dans ses pistes de données.
12. **Absence d'audit** du code et des bibliothèques post-quantiques.

13. **Mot de passe de contrainte** : il efface, il ne ment pas à un expert. Quelqu'un qui a copié le disque avant de l'obtenir garde sa copie (illisible sans le vrai mot de passe) et apprend les adresses réseau des contacts ; un compte vide tout neuf peut éveiller les soupçons. En France, refuser de donner un mot de passe à la justice, ou détruire des données qu'elle recherche, peut être puni.
14. **Identités séparées** : être en ligne aux mêmes heures peut les rapprocher ; sans Tor, le relais voit la même adresse IP. Un serveur que l'on crée sous une identité séparée passe par son propre relais : qui connaît ce relais peut faire le lien.
15. **Clé USB** : le fichier qu'elle contient se copie. Elle protège contre un mot de passe deviné ou vu, pas contre quelqu'un qui a eu la clé en main.
16. **Ce qu'une copie du disque laisse deviner sans mot de passe** : le nombre de conversations, d'amis et d'identités séparées (un dossier chacune), et les dates de modification. Ni noms, ni contenu, ni si un mot de passe de contrainte ou des conversations cachées existent.
17. **Traces laissées dans Windows** : l'appli n'écrit rien dans les fichiers récents, l'historique du presse-papiers ou les rapports de plantage. Windows garde quand même la trace qu'un programme a été lancé, et le dernier dossier ouvert dans une fenêtre « enregistrer ».
18. **Relais prêté par un ami** : il voit vos heures de connexion, vos volumes, et votre adresse IP si Tor est coupé, tant que vous gardez sa boîte. Il peut aussi retarder un dépôt ou mentir sur son heure (un vote de sondage, par exemple). Il ne lit rien. Le retirer : *Paramètres → Relais et réseau*.
19. **Appels et messages « par le relais » sans Tor** : vos contacts ne voient pas votre adresse, mais un ami qui a son propre relais la voit quand vous y passez pour lui écrire.
20. **Logiciel d'enregistrement ouvert** : l'appli le dit aux personnes de l'appel, et à elles seules, tant que l'appel dure. **Mode fantôme** : vos amis en sont prévenus (pas les membres de vos serveurs), sauf en statut Invisible. Votre appli continue de se connecter à eux : quelqu'un qui surveille ses propres connexions peut savoir que vous êtes là.
21. **Code d'invitation** : il contient l'adresse de votre relais ou, sans relais, celles de votre PC sur le réseau de la maison ; rien si vous cachez votre adresse.
22. **Restauration d'un fichier de secours** : les mots de vérification restent les mêmes. Qui vole ce fichier et son mot de passe devient vous.
23. **Salons privés** : l'appli cache leur existence aux membres qui n'y ont pas accès, mais leur nom et leur sujet circulent dans le journal du serveur : une appli modifiée peut les lire. Les messages, eux, ne partent qu'aux personnes autorisées.
24. **Contrainte puis verrouillage** : l'envoi des ordres d'effacement continue appli verrouillée. Seule l'ancienne clé réseau reste alors en mémoire, sans aucun contenu.

## 7. Port ouvert sur la box (relais HomeLab)

Hors du périmètre de `declined-crypto`, mais lié : le relais ne détient **aucune clé** permettant de lire quoi que ce soit. S'il est compromis, l'attaquant obtient les métadonnées du §3. Pour qu'il n'obtienne pas en plus un pied dans la maison, l'installation sans administrateur (`deploy/homelab/sans-root`) sépare deux programmes :

- **le relais**, qui analyse ce que les inconnus envoient (TLS, HTTP, protocole), n'a ni réseau, ni prise réseau de la machine : seulement des prises Unix. Les prises d'autres programmes (Tailscale, D-Bus) et les disques montés lui sont cachés ;
- **la porte** (`declined-relay porte`) tient les ports ouverts par systemd, compte les visiteurs et déplace des octets sans les lire. Elle ne répond en UDP qu'à qui vient de lui écrire.

Cette séparation n'est pas décorative : un programme sans réseau à qui l'on confie une prise de la machine peut la déconnecter puis la reconnecter ailleurs, et une prise UDP écrit à n'importe qui (vérifié le 2026-12-22 ; la première version de ce mode avait ce défaut, jamais publiée). `verifier.sh` contrôle que le relais n'en tient aucune.

Ce qui reste : une faille dans la porte elle-même (très courte, aucun décodage), une faille du noyau Linux, les fichiers de la machine lisibles par tous, et la clé du certificat du relais. Avec Docker, voir `RELAY-DOCKER.md` : l'isolement y dépend du pare-feu.

## 8. Règles que les autres modules doivent respecter

Elles conditionnent les garanties ci-dessus (détail dans `CRYPTO.md`) :

1. Écrire l'état d'une session dans le coffre **avant** d'émettre ou d'afficher.
2. Mémoriser les `handshake_id` vus et refuser les doublons.
3. Toute conversation désignée par quelqu'un d'autre passe par `State::check_scope`. Aucun identifiant reçu n'est cru : il est recalculé à partir du contenu.
4. Chiffrer seulement pour les membres actuels qui voient le salon ; juger chaque opération avec les droits de son auteur.
5. Nouvelle clé d'appel à chaque arrivée (`advance`) et chaque départ (`generate`) ; un seul chiffreur par (clé, numéro).
6. Une `FileKey` par fichier ; vérifier `chunk_hash` avant de déchiffrer un bloc reçu d'un pair.
7. Détruire les clés de bail à l'échéance (au lancement et périodiquement) ; mémoriser la plus grande heure vue.
8. Vérifier que la connexion iroh vient du `node_id` du `DeviceCert` du correspondant, et que l'identité de la session est bien celle attendue pour cet appareil.
9. Comparer `bundle.identity.fingerprint()` à l'empreinte attendue (invitation ou contact) avant `Session::initiate` ; bloquer la conversation si l'identité d'un ami change.
10. Envelopper les dépôts en boîte aux lettres avec `secretbox`, sous une clé jamais montrée au relais ; ne rien oublier avant l'accusé du destinataire.
11. Faire tourner la pré-clé (`rotate_prekey`) chaque semaine environ et republier le paquet.
12. Écraser l'ancien en-tête de coffre après un changement de mot de passe.
