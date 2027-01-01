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
| **Le relais de la communauté** (si vous l'acceptez ; toujours par Tor) | L'identifiant réseau de votre appareil, vos heures, vos volumes, le nombre de personnes qui peuvent vous déposer un message | Votre adresse IP ; tout contenu ; votre identité Declined et vos pseudos ; qui sont ces personnes |
| **GitHub** (recherche de mises à jour, désactivable) | Votre IP et l'heure ; rien qui vous identifie dans l'appli. Avec Tor : l'adresse d'un nœud Tor | Tout le reste |
| **Microsoft** (moteur d'affichage WebView2) | Rien : l'appli lui coupe tout accès au réseau. Sans cette coupure, il se connectait de lui-même à Microsoft, y compris en mode Tor (mesuré le 2026-12-22) | — |
| **Un ami / membre d'un serveur** | Tout ce qui lui est destiné ; votre IP lors des connexions directes et des appels ; votre présence | Vos autres conversations ; les salons dont il n'a pas les clés ; rien de ce qui est écrit après son expulsion (chaque message est chiffré pour chaque membre actuel) |
| **Un ami, quand ton téléphone se repose** (écran éteint depuis 1 min 30 à 3 min) | Avec une appli modifiée : que ton téléphone a raccroché, donc que tu ne t'en sers pas, et le moment où tu le reprends. L'appli officielle ne l'affiche pas | Pourquoi ; ce que tu fais ; si ton écran s'est éteint à l'instant (délai au hasard) |
| **Un ami à jour, si tu as plusieurs appareils** | Leur nombre et, avec une appli modifiée, lequel est en ligne et d'où il se connecte ; qu'un appareil vient d'être ajouté | Leurs noms ; ce que tu fais sur l'un ou l'autre |
| **Un de tes appareils ajoutés** | Tout ton compte : il peut écrire, effacer et déclencher la panique en ton nom | La clé racine, ton mot de passe, tes identités séparées et leur existence |
| **Un membre expulsé** | Ce qu'il a déjà reçu (jusqu'à l'effacement/au bail, s'il utilise l'appli officielle) | Les messages suivants |
| **Quelqu'un qui intercepte un code d'invitation** | Votre empreinte, votre `node_id`, l'adresse de votre relais ; il peut tenter une demande | Vos messages et vos contacts ; se faire passer pour l'invité sans que les mots de vérification le trahissent |
| **Voleur du PC éteint ou verrouillé** | Des fichiers chiffrés ; leur taille ; l'en-tête du coffre | Rien sans le mot de passe ; sa seule voie est de deviner le mot de passe (256 Mio et ~0,3–1 s par essai) |
| **Logiciel espion sur le PC, coffre ouvert** | **Tout** : messages affichés, frappes, clés en mémoire, micro, écran | — |
| **Un inconnu sur un relais ouvert à tous** | L'adresse `.onion` réservée aux inconnus ; s'il est plein ou fermé | L'adresse ordinaire du relais, donc la maison ; l'adresse `.onion` des amis ; les autres boîtes, leur nombre ; rien des amis de la personne qui l'héberge |
| **Les appareils de votre réseau et votre box** (réglage « Ouvrir un passage sur ma box », éteint par défaut) | Pendant un appel : une recherche UPnP, le port demandé, le nom « iroh-portmap » | Tout le reste ; et rien du tout hors appel, avec l'adresse IP cachée, en mode fantôme ou sous une identité séparée |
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

1. **Adresses IP** : vues par le relais et par vos correspondants, c'est-à-dire vos amis et **tous les membres de vos serveurs et groupes**, même ceux à qui vous n'avez jamais parlé (messages, fichiers et appels passent en direct quand c'est possible). L'appli le dit avant de rejoindre un serveur. L'option Tor cache la vôtre au relais ; vos correspondants la voient toujours quand la liaison passe en direct. Pour la cacher aussi à eux, il faut « Cacher ton adresse IP aux autres » (inclus dans le mode fantôme) : tout passe alors par les relais, à travers Tor, appels compris.
2. **Activité** : heures de connexion, volumes, durée des appels. Les messages ont quelques tailles standard, les fichiers sont arrondis (12 % au plus) et des faux messages brouillent les horaires (cinq crans). Le cran « constant » cache les moments où l'on écrit, pas le fait d'être connecté.
3. **Vos correspondants** : captures, copies, appli modifiée (§5).
4. **Votre PC compromis** pendant que le coffre est ouvert ; traces en mémoire, fichier d'échange, hibernation (le chiffrement du disque par Windows/BitLocker est recommandé en complément).
5. **Mot de passe faible** : Argon2id ralentit les essais, il ne sauve pas « azerty123 ». Pas de récupération : mot de passe perdu = données perdues (hors fichier de secours).
6. **Mots de vérification non comparés ou comparés par le même canal que l'invitation** : un intermédiaire actif n'est alors pas détecté. Les comparer de vive voix (appel téléphonique, en personne).
6 bis. **Lisible sans mot de passe** : la taille et la date des fichiers chiffrés, et sur Android les préférences lues avant l'ouverture (Tor, mode fantôme, verrouillage), protégées seulement par le stockage privé de l'appli. Sous Windows, elles sont scellées pour ta session. Une photo prise dans l'appli existe un instant en clair dans ce stockage privé, effacée après lecture ou au prochain démarrage.
7. **Disponibilité** : qui contrôle le relais ou le réseau peut bloquer, retarder ou supprimer des messages (pas les lire ni les modifier). Un message n'est annoncé « distribué » qu'une fois écrit sur le disque de l'autre. Un ordre d'effacement peut donc être retardé ; le bail finit par s'appliquer quand même.
8. **Preuves** : votre correspondant détient une signature prouvant que vous avez ouvert une session avec lui (pas le contenu). Un message privé à deux n'est pas signé. En revanche, **dans un serveur ou un groupe, chaque message est signé** : un membre pourrait prouver à un tiers que vous l'avez écrit. C'est le prix d'un historique que chacun peut transmettre sans pouvoir le falsifier.
9. **Premiers messages avant la première réponse** : moins bien protégés dans le temps (voir `CRYPTO.md` §13.6).
10. **Vol de votre identité** (clé d'identité copiée) : le voleur peut se faire passer pour vous auprès de nouveaux contacts et émettre de faux ordres en votre nom jusqu'à ce que vos amis soient prévenus. Vos amis voient toutefois une alerte et la conversation se bloque si votre identité apparaît sur un appareil que votre liste ne nomme pas ; depuis la 1.1.0, cet appareil n'est pas écouté, même s'il ne se présente pas. Pas de mécanisme de révocation d'identité en V1 : il faut recréer une identité et refaire les vérifications. Jusqu'à la revérification, ses **messages** sont refusés, même transmis par un autre membre ; ses **actions de serveur** (rôles, salons, expulsions) restent valables selon ses droits, car les refuser chez les uns et pas chez les autres ferait diverger le serveur : c'est à un administrateur mieux placé de lui retirer ses rôles.
11. **Position dans certaines vidéos** : les données de localisation des photos et des vidéos MP4/MOV ordinaires sont retirées à l'envoi. Une vidéo MP4 « fragmentée » (certains logiciels de capture ou de diffusion) peut en garder dans ses pistes de données.
12. **Absence d'audit** du code et des bibliothèques post-quantiques.

13. **Mot de passe de contrainte** : il efface, il ne ment pas à un expert. Quelqu'un qui a copié le disque avant de l'obtenir garde sa copie (illisible sans le vrai mot de passe) et apprend les adresses réseau des contacts ; un compte vide tout neuf peut éveiller les soupçons. En France, refuser de donner un mot de passe à la justice, ou détruire des données qu'elle recherche, peut être puni.
14. **Identités séparées** : être en ligne aux mêmes heures peut les rapprocher ; sans Tor, le relais voit la même adresse IP. Un serveur que l'on crée sous une identité séparée passe par son propre relais : qui connaît ce relais peut faire le lien.
15. **Voix modifiée** : elle agit sur ton PC, avant l'envoi. « Très grave » à « très aiguë » gardent ta mélodie et se défont en grande partie avec un logiciel. « Reportage » refabrique la voix à partir d'une enveloppe grossière : ni ta hauteur ni ton grain ne partent, mais les mots, l'accent, le débit, les silences et les tournures restent, ainsi que de gros traits de ta façon d'articuler. Un proche ou un expert peut encore te reconnaître, et un logiciel qui connaît la méthode et a des échantillons des suspects te désigne encore bien plus souvent qu'au hasard. Ce n'est pas un anonymat.
15 bis. **Clé USB** : le fichier qu'elle contient se copie. Elle protège contre un mot de passe deviné ou vu, pas contre quelqu'un qui a eu la clé en main.
16. **Ce qu'une copie du disque laisse deviner sans mot de passe** : le nombre de conversations, d'amis et d'identités séparées (un dossier chacune), et les dates de modification. Ni noms, ni contenu, ni si un mot de passe de contrainte ou des conversations cachées existent.
17. **Traces laissées dans Windows** : l'appli n'écrit rien dans les fichiers récents, l'historique du presse-papiers ou les rapports de plantage. Windows garde quand même la trace qu'un programme a été lancé, et le dernier dossier ouvert dans une fenêtre « enregistrer ».
18. **Relais prêté par un ami** : il voit vos heures de connexion, vos volumes, et votre adresse IP si Tor est coupé, tant que vous gardez sa boîte. Il peut aussi retarder un dépôt ou mentir sur son heure (un vote de sondage, par exemple). Il ne lit rien. Le retirer : *Paramètres → Relais et réseau*.
19. **Appels et messages « par le relais » sans Tor** : vos contacts ne voient pas votre adresse, mais un ami qui a son propre relais la voit quand vous y passez pour lui écrire.
20. **Logiciel d'enregistrement ouvert** : l'appli le dit aux personnes de l'appel, et à elles seules, tant que l'appel dure. **Mode fantôme** : vos amis en sont prévenus (pas les membres de vos serveurs), sauf en statut Invisible. Votre appli continue de se connecter à eux : quelqu'un qui surveille ses propres connexions peut savoir que vous êtes là.
21. **Code d'invitation** : il contient l'adresse de votre relais ou, sans relais, celles de votre PC sur le réseau de la maison ; rien si vous cachez votre adresse.
22. **Restauration d'un fichier de secours** : les mots de vérification restent les mêmes. Qui vole ce fichier et son mot de passe devient vous.
23. **Salons privés** : l'appli cache leur existence aux membres qui n'y ont pas accès, mais leur nom et leur sujet circulent dans le journal du serveur : une appli modifiée peut les lire. Les messages, eux, ne partent qu'aux personnes autorisées.
24. **Contrainte puis verrouillage** : l'envoi des ordres d'effacement continue appli verrouillée. Seule l'ancienne clé réseau reste alors en mémoire, sans aucun contenu.
25. **Appareil volé déverrouillé** : le retirer l'empêche de lire la suite, de se remettre dans la liste et de parler à tes amis à jour. Mais la clé d'identité a pu être copiée. Le voleur peut encore se faire passer pour toi auprès de personnes qui ne te connaissent pas, ou d'un ami resté en 1.0.6 (qui verra une alerte), et signer des messages de serveur qu'un membre complice transmettrait. Pour s'en débarrasser tout à fait, il faut changer d'identité.
26. **Appareil retiré mais éteint** : il ne s'efface qu'à sa prochaine connexion, et seulement si son appli n'a pas été modifiée. D'ici là, son mot de passe protège ce qu'il contient.
27. **Ajout d'un appareil** : confirmer sans regarder les trois mots sur l'autre écran revient à donner son compte à qui a photographié le QR code.
28. **Un appareil ajouté peut effacer** tes messages chez tes amis, comme toi, tant qu'il est dans la liste. **Il est aussi cru sur parole** quand il rend l'historique d'une conversation privée : ces messages ne sont pas signés. Un téléphone compromis pourrait donc glisser un faux message d'un ami dans l'historique du PC, tant qu'il est dans la liste.
29. **Tor et adresse cachée** se règlent sur chaque appareil. Ils sont recopiés à l'ajout, puis chacun vit sa vie : un téléphone sans Tor montre son adresse même si le PC la cache.
30. **Le fichier de secours** contient aussi la clé racine : qui le vole avec son mot de passe peut autoriser des appareils.
31. **Relais de la communauté** : la personne qui l'héberge ne lit rien et ne voit pas votre adresse IP, mais elle voit quand votre appareil se connecte, et peut retarder, perdre ou refuser des messages. Elle voit aussi, comme tout relais, quels identifiants d'appareil échangent à travers lui. Pour ne pas surcharger ce petit relais, les faux messages envoyés vers votre propre boîte y sont limités à un toutes les dix secondes : le cran « constant » y cache moins bien vos horaires quand aucun ami n'est en ligne. Une identité séparée ne s'en sert jamais.
32. **Relais ouvert à tous, côté hébergeur** : voir §7 bis. Ses inconnus ne peuvent prendre ni la place, ni les liaisons, ni le débit que le relais réserve aux amis, et ils passent par une autre adresse `.onion` et un autre Tor. Restent partagés : la machine, la ligne Internet et le programme du relais.
33. **Passage ouvert sur la box** : pendant l'appel, un port de votre PC est joignable d'Internet. Il mène à la même prise que les liaisons directes habituelles, qui n'accepte que des connexions chiffrées et authentifiées. Un appareil malveillant de votre réseau peut se faire passer pour la box et donner une fausse adresse : la liaison directe échoue alors, rien de plus. Si le PC s'éteint d'un coup, la box garde l'ouverture deux heures au plus.
34. **Bots** : la personne qui fait tourner un bot peut lire tout ce que ce bot reçoit. C'est peu par défaut : ses commandes, et les messages qui le citent ou lui répondent ; les applis ne lui envoient pas le reste. Mais un membre resté dans une version d'avant la 1.3.0 lui envoie encore tous ses messages, et le nom des salons, des rôles et des membres lui est connu, comme à tout membre. Un programme peut aussi entrer avec une invitation ordinaire, sans se dire bot : rien ne le distingue alors d'une personne. En vocal, un bot autorisé voit qui est là et joue du son ou une vidéo ; il apprend qui regarde sa vidéo, par une clé qui n'ouvre rien d'autre ; personne ne lui donne la clé de l'appel ni ne lui envoie voix ou image, sauf, là encore, un membre resté dans une version d'avant la 1.3.0. Ce que chacun lui a envoyé est noté sur l'appareil de la personne, sans le texte quand les messages doivent s'effacer. La limite de cinq expulsions en dix minutes est tenue par `declined-bot` : elle arrête un programme qui déraille, pas un hébergeur malveillant.
35. **Webhooks** : tout programme de votre PC qui connaît l'adresse d'un webhook peut poster en votre nom dans ce salon, tant que Declined est ouvert. La réception n'écoute que sur ce PC, est éteinte par défaut, et refuse les navigateurs. Une passerelle (`declined-bot webhooks`) porte des webhooks à la place d'une personne : qui la fait tourner lit ce qui y entre, et une adresse publique est connue du service qui l'emploie et du tunnel qui y mène. Elle n'écoute jamais ailleurs que sur sa propre machine.
36. **Personne bloquée, ancien ami** : votre appli refuse leurs connexions (pour un ancien ami, seulement s'il ne reste ni serveur ni groupe en commun, et jusqu'à ce que vous lui donniez un nouveau code ou lui récriviez). Par un relais, elle ne répond pas du tout : ils vous croient absent. **En direct, leur identité n'est connue qu'à la fin de la poignée de main** : quelqu'un qui connaît déjà votre adresse IP, avec une appli modifiée, peut encore vérifier que votre appli tourne. Votre relais ne les refuse pas non plus : avec son accès, ils peuvent voir si votre appareil y est relié. Conséquences : leur ordre « efface tout chez les autres » ne vous parvient plus, et les messages échangés s'effacent des deux côtés à la fin du bail (30 jours au départ).

## 7. Port ouvert sur la box (relais HomeLab)

Hors du périmètre de `declined-crypto`, mais lié : le relais ne détient **aucune clé** permettant de lire quoi que ce soit. S'il est compromis, l'attaquant obtient les métadonnées du §3. Pour qu'il n'obtienne pas en plus un pied dans la maison, l'installation sans administrateur (`deploy/homelab/sans-root`) sépare deux programmes :

- **le relais**, qui analyse ce que les inconnus envoient (TLS, HTTP, protocole), n'a ni réseau, ni prise réseau de la machine : seulement des prises Unix. Les prises d'autres programmes (Tailscale, D-Bus) et les disques montés lui sont cachés ;
- **la porte** (`declined-relay porte`) tient les ports ouverts par systemd, compte les visiteurs et déplace des octets sans les lire. Elle ne répond en UDP qu'à qui vient de lui écrire.

Cette séparation n'est pas décorative : un programme sans réseau à qui l'on confie une prise de la machine peut la déconnecter puis la reconnecter ailleurs, et une prise UDP écrit à n'importe qui (vérifié le 2026-12-22 ; la première version de ce mode avait ce défaut, jamais publiée). `verifier.sh` contrôle que le relais n'en tient aucune.

Ce qui reste : une faille dans la porte elle-même (très courte, aucun décodage), une faille du noyau Linux, les fichiers de la machine lisibles par tous, et la clé du certificat du relais. Avec Docker, voir `RELAY-DOCKER.md` : l'isolement y dépend du pare-feu.

## 7 bis. Relais ouvert à des inconnus

Éteint par défaut (`docs/RELAY.md`). Derrière Tor, toutes les liaisons semblent venir de la même machine : **aucune protection ne repose sur l'adresse IP**.

Les inconnus ont leur propre entrée, de bout en bout : une adresse `.onion` à eux, tenue par un second Tor (`declined-tor-public.service`), une prise Unix dans un dossier que l'autre Tor ne voit pas, un relais iroh et un service de boîtes à part, avec une autre clé. Ce qui arrive par là est toujours traité en inconnu : un jeton d'ami ou un code d'appairage y sont refusés, et un jeton public l'est à l'entrée des amis. Sans adresse à part, la partie publique refuse de s'ouvrir.

| Attaque | Réponse | Ce qui reste |
|---|---|---|
| Prendre toutes les boîtes | Preuve de travail Argon2id (16 Mio), liée au relais, à l'appareil et à l'heure par un secret du relais : ni préparée d'avance, ni rejouable, ni revendable. Elle durcit quand les demandes affluent et quand les places manquent | Avec beaucoup de calcul, quelqu'un peut remplir la partie publique. Les amis ne le sentent pas |
| Épuiser le relais avec de fausses preuves | Un sceau SHA3 écarte les fausses en une microseconde ; Argon2id ne tourne qu'ensuite, une vérification à la fois | — |
| Occuper toutes les liaisons | Places comptées par boîte, non par liaison : quand c'est plein, la boîte qui en a le plus en rend une. Les visiteurs muets laissent la place aux plus récents | Gêner l'entrée des nouveaux |
| Remplir le disque, la mémoire, le débit | Quotas et compteurs séparés de ceux des amis ; débit public divisé par huit dès que les amis en ont besoin ; tampons réduits | Les autres inconnus sont ralentis |
| Bloquer les amis par les compteurs d'essais | Limites de fréquence tenues à part | — |
| Trouver la maison, ou l'adresse des amis | Seule la `.onion` des inconnus est donnée, y compris à qui demande les adresses du relais | Une faille de Tor, ou un hébergeur qui publie lui-même les deux adresses. Qui utilise les deux entrées peut remarquer qu'elles tombent en même temps |
| Saturer l'adresse `.onion` | Un autre Tor que celui des amis, avec moins de processeur et de mémoire, et un débit plafonné (3 Mo/s dans chaque sens) ; défenses de Tor (preuve de travail à l'introduction, limites par circuit) | Les inconnus n'entrent plus. Sur une ligne qui envoie moins que ce plafond, toute la maison ralentit tant qu'on ne l'arrête pas |
| Faire tomber le relais | Isolement, bornes partout, redémarrage automatique | Un même programme sert les deux entrées : une panne coupe aussi les amis, le temps du redémarrage |

`tests/public.rs` sature la partie publique par sa propre entrée (boîtes, disque, liaisons, débit, visiteurs muets) et vérifie qu'un ami s'appaire, dépose et relève normalement par la sienne. Mesuré sur un seul PC, sans vrai Tor : le partage du processeur et de la ligne entre les deux Tor n'a pas été mesuré.

Le relais n'écrit que des nombres sur le public. Il retient pour chaque boîte : l'identifiant réseau de ses appareils, les empreintes des jetons de dépôt, et le **jour** (pas l'heure) de sa création et de son dernier passage.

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
9. Une session, un jeton de dépôt, une boîte aux lettres : par **appareil**, jamais partagés ni recopiés. Épingler une racine seulement quand l'appareil principal se présente lui-même.
   Comparer `bundle.identity.fingerprint()` à l'empreinte attendue (invitation ou contact) avant `Session::initiate` ; bloquer la conversation si l'identité d'un ami change.
10. Envelopper les dépôts en boîte aux lettres avec `secretbox`, sous une clé jamais montrée au relais ; ne rien oublier avant l'accusé du destinataire.
11. Faire tourner la pré-clé (`rotate_prekey`) chaque semaine environ et republier le paquet.
12. Écraser l'ancien en-tête de coffre après un changement de mot de passe.

## 9. Téléphone (Android)

Même cœur, même coffre, même chiffrement que sur PC : tout ce qui précède vaut aussi ici. Cette section ne dit que ce qui change. Le détail réglage par réglage est dans `PARITE-TELEPHONE.md`.

**Ce que le téléphone ajoute**

- Android enferme chaque appli dans son dossier : une autre appli ne lit pas les fichiers de Declined, même chiffrés. Rien ne part dans la sauvegarde de Google ni dans un transfert vers un autre téléphone.
- L'image de l'appli est noire dans une capture, un enregistrement, un partage et l'aperçu des applis récentes ; ses sons ne peuvent pas être enregistrés par une autre appli.
- La page qui affiche l'appli n'a aucun accès au réseau, WebRTC compris. Coffre fermé, l'appli n'envoie rien. Google, qui fournit ce moteur d'affichage, ne reçoit rien de Declined.
- La tuile « Verrouiller Declined » ferme le coffre et arrête l'appli, même depuis l'écran verrouillé.

**Limites, à dire telles quelles**

1. **Verrouillage par inactivité** : pour que messages et appels arrivent encore, il cache et bloque l'appli, mais les clés **restent en mémoire**. Un voleur ordinaire est arrêté ; quelqu'un capable de lire la mémoire d'un téléphone allumé, non. Un mauvais mot de passe ferme vraiment le coffre. Pour que les clés disparaissent : la tuile, « Tout fermer avec l'écran », le mode fantôme, ou « Rester joignable » coupé. Contrepartie : plus rien n'arrive avant la prochaine ouverture.
2. **Mémoire de la page** : au verrouillage, même par inactivité, la page repart de zéro et ne reçoit plus rien de lisible ; aucun message n'y a été retrouvé (mesuré). Le moteur d'affichage peut garder des restes hors de portée de cette mesure (images déjà dessinées) jusqu'à l'arrêt de l'appli : une fermeture complète arrête donc le processus.
3. **Empreinte** : un doigt se force, un mot de passe non. Elle n'est acceptée que trois jours après le dernier mot de passe, jamais après un redémarrage ni en mode fantôme, et sa clé est détruite si une empreinte est ajoutée au téléphone. « Ne rien demander » laisse entrer qui a le téléphone déverrouillé en main.
4. **Applis d'accessibilité** : celles qui se déclarent « outil » (lecteur d'écran) lisent tout ce qui s'affiche, et rien n'empêche un logiciel espion de se déclarer ainsi. Declined le signale et masque les messages, sauf si cet outil est livré avec le téléphone ou vient d'un magasin d'applis. Avant Android 14, toute appli d'accessibilité peut lire l'écran.
5. **Notifications** : une appli à qui tu as donné l'accès aux notifications en reçoit une copie, comme Android lui-même. Par défaut elles donnent le nom, pas le texte ; « Notifications discrètes » retire aussi le nom. Un appel entrant s'affiche par-dessus l'écran verrouillé du téléphone, avec le nom de la personne qui appelle : qui tient le téléphone le lit. « Notifications discrètes » le remplace par « Appel Declined ».
6. **Clavier** : il voit tout ce que tu tapes, mot de passe compris. Declined lui demande de ne rien apprendre, sans pouvoir le vérifier.
7. **Enregistrement de l'écran** : signalé aux personnes de l'appel à partir d'Android 15 seulement. Un second appareil qui filme ou un micro posé à côté ne se détectent pas.
8. **Téléphone rooté, ou démarrage déverrouillé** : les cloisons d'Android ne tiennent plus. Coffre fermé, les fichiers restent chiffrés ; coffre ouvert, tout est lisible. Declined prévient, mais un téléphone trafiqué peut aussi mentir à cette vérification.
9. **Téléphone sans mises à jour** : une faille d'Android ou du moteur d'affichage vaut un logiciel espion. L'âge des correctifs est affiché dans Sécurité.
10. **Cacher Tor** : comme sur PC, avec le même programme de l'équipe Tor et les mêmes ponts. Les ponts livrés sont publics : un État peut les reconnaître, un fournisseur d'accès ordinaire non. Sur un téléphone, la connexion par les ponts est plus lente (environ une minute au démarrage) et se refait à chaque changement de réseau.
11. **Horaires** : les faux messages ne partent que quand l'appli est à l'écran. En arrière-plan, un observateur du réseau distingue mieux les moments où tu reçois quelque chose.
12. **Présence** : rester joignable demande une liaison permanente. Ton opérateur voit ces échanges réguliers, et l'adresse change quand tu te déplaces : sans Tor, ton relais et tes amis reliés en direct peuvent suivre tes changements de réseau.
13. **Ce que le téléphone montre** : les autres applis peuvent savoir que Declined est installée, et la ligne « Declined reste joignable » est visible de qui tient le téléphone. Android garde la trace des applis utilisées. Téléphone verrouillé, une notification de message ne contient ni nom ni texte, quel que soit le réglage d'Android. Le nom de la personne qui t'appelle s'affiche, sauf avec « Notifications discrètes ».
13 bis. **Partage de l'écran** : tout ce qui s'affiche part chez les personnes qui regardent, notifications des autres applis comprises. Declined s'y affiche en noir. Android montre un témoin tant que ça dure, et coupe le partage quand il le décide.
14. **Photo prise dans l'appli** : elle passe en clair par le dossier privé de Declined le temps d'être lue, puis elle est effacée. Sur une mémoire flash, un effacement n'est jamais garanti physiquement ; le chiffrement du téléphone la protège s'il est éteint.
15. **Android peut arrêter l'appli** : mémoire pleine, ou règles d'économie du fabricant. Le coffre se ferme alors, et une notification le dit quand Android relance le service. Rien n'arrive entre-temps ; les messages attendent sur ton relais, si tu en as un.
16. **Installation hors magasin** : la première installation repose sur le lieu où tu prends le fichier. Ensuite, Android refuse toute mise à jour qui n'a pas le même certificat, et l'annonce de mise à jour porte en plus la signature hybride de Declined.
