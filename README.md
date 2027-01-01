<p align="center"><img src="logo/declined.svg" width="120" alt=""></p>
<h1 align="center">Declined</h1>
<p align="center">Une messagerie comme Discord, sans serveur central, sans compte,<br>et chiffrée de bout en bout jusque contre les futurs ordinateurs quantiques.</p>

Declined est une appli gratuite et libre, pour Windows, et pour Android en version d'essai : messages, fichiers, salons vocaux, caméra et partage d'écran entre amis. Rien ne passe par une entreprise. Les messages vont directement d'un appareil à l'autre, ou par un petit relais qui ne peut rien lire.

> **Projet jeune, pas encore audité** par un expert indépendant. Ne lui confie pas ta sécurité si ta vie en dépend.

## Installer

Télécharge `Declined_…_x64-setup.exe` dans la [dernière version](../../releases/latest) et lance-le. Windows 10 ou 11.

Windows peut afficher « Windows a protégé votre ordinateur », car l'installeur n'a pas de certificat payant de Microsoft : *Informations complémentaires*, puis *Exécuter quand même*.

Au premier lancement, Declined propose de s'autoriser dans le pare-feu de Windows : c'est ce qui permet à deux PC de se joindre directement. Réglable aussi dans *Paramètres › Relais et réseau*. Avec Tor, tes messages n'en ont pas besoin.

**Android (essai)** : `Declined_….apk`, dans la même page, pour Android 10 et plus. Aucun service de Google n'est utilisé. Elle n'a été essayée que sur un téléphone virtuel : garde un fichier de secours.

Ensuite : choisis un nom et un mot de passe, et donne un code d'invitation à un ami. Vous comparez dix mots de vive voix, et c'est tout.

## Ce que fait l'appli

- **Discuter** : amis, messages privés, groupes, serveurs avec catégories, salons, fils, rôles et permissions. Réponses, réactions, modifications, messages épinglés, emojis et autocollants personnalisés, sondages, messages vocaux, recherche, salons forum, album des photos et vidéos, capsules temporelles qui s'ouvrent à la date choisie.
- **Envoyer** : fichiers sans limite de taille, photos et vidéos à regarder dans l'appli.
- **Parler** : salons vocaux permanents, appels, caméra, partage d'écran, table de sons, suppression de bruit calculée sur ton PC. Chuchoter à une seule personne du salon, regarder un film ensemble en qualité d'origine, voir qui parle par-dessus ton jeu.
- **Modérer** : expulsion, bannissement, exclusion temporaire, mode lent, journal des actions.
- **Décorer** : sept collections sinistres gratuites (cadres, bannières, plaques, effets de profil), et les tiennes, avec un prompt prêt pour les dessiner avec l'IA de ton choix.

## Ce qui protège ta vie privée

- **Rien à donner.** Ni e-mail, ni téléphone, ni compte. Une clé unique est créée sur ton PC. Aucune statistique d'usage.
- **Le même compte sur ton PC et ton téléphone**, sans compte en ligne : tu scannes un QR code, tu compares trois mots, et c'est ton PC qui autorise le téléphone. Un appareil perdu se retire depuis le PC.
- **Double chiffrement.** Chaque clé vient à la fois d'un calcul classique (X25519) et d'un calcul post-quantique (ML-KEM-1024). Il faut casser les deux pour lire un message.
- **Mots de vérification obligatoires.** C'est ce qui prouve que personne ne s'est glissé entre vous.
- **Tout est chiffré sur ton disque**, derrière ton mot de passe, et une clé USB si tu veux.
- **Effacement chez les autres.** Supprimer un message l'efface aussi chez tes amis, sans leur demander. Leur copie dépend d'une clé que ton appli leur renouvelle : après 30 jours sans nouvelles de toi (réglable), elle devient illisible.
- **Faux messages.** L'appli en envoie au hasard, de la même taille que des vrais : quelqu'un qui surveille ta connexion a bien plus de mal à savoir quand tu discutes.
- **Peu de traces dans Windows** : la fenêtre n'apparaît pas dans les captures d'écran, et l'appli n'écrit ni dans l'historique du presse-papiers, ni dans les fichiers récents. Les photos perdent leur position GPS avant l'envoi.
- **Bouton panique** : un raccourci efface tout sur ce PC et demande aux applis de tes amis d'effacer tes messages. Une version modifiée peut refuser.

### Ce qui a été vérifié, et ce qui ne l'a pas été

- **Les calculs sont justes** : 2 301 cas pièges publics (projet [Wycheproof](https://github.com/C2SP/wycheproof)) passés sans erreur sur les briques exactes de l'appli, plus un million d'échanges de clés post-quantiques comparés à une autre bibliothèque.
- **Rien ne passe en clair** : un test fouille tout ce qui circule entre deux applis et le relais, le disque du relais et ceux des deux PC, à la recherche d'un message, d'un fichier et de son nom, de la voix, des pseudos et du mot de passe.
- **Ce que ça ne prouve pas** : que l'assemblage n'a aucune faille. Seul un expert indépendant peut le dire, et aucun ne l'a encore fait. Le code est ouvert pour ça.

Ces tests sont dans le dépôt, tu peux les refaire : [comment](docs/CRYPTO.md#15-refaire-les-vérifications).

### Tout est réglable

Le menu **Avancé** des paramètres montre par où passent tes données en ce moment, personne par personne, et permet de régler le port réseau, le débit et le format des appels, la relève du relais… Il se termine par la liste complète de ce que l'appli enregistre : aucun réglage n'est caché, et un contrôle automatique (`outils/verifier_contrat.py`) refuse qu'il en manque un.

### Mode fantôme

Un bouton met tout au maximum. Trois préréglages (Confort, Équilibré, Fantôme) sont proposés au premier lancement, et chaque option se règle aussi seule :

- **Tor** pour les messages et les fichiers, avec de quoi cacher à ton fournisseur d'accès que tu l'utilises ;
- **tout par ton relais**, messages, appels et fichiers, pour ne plus montrer ton adresse IP à personne d'autre, avec des appels à débit constant pour ne pas révéler qui parle ;
- **messages à lecture unique**, conversations cachées derrière un code, identité différente sur chaque serveur ;
- **mot de passe de contrainte** : il efface tout et ouvre un compte vide ;
- voix modifiée, effacement après dix mots de passe faux, alerte si quelqu'un contrôle le PC à distance.

## Ce que l'appli ne peut pas empêcher

- **Un ami peut garder ce qu'il a lu** : une photo de l'écran avec un téléphone, un enregistrement du son par un autre logiciel, ou une version modifiée de l'appli suffisent.
- **Ton adresse IP est visible** de tes amis et de tous les membres de tes serveurs et groupes, même ceux que tu ne connais pas, car les liaisons sont directes quand c'est possible. **Tor seul ne la leur cache pas** : il la cache à ton relais. Pour la cacher à tout le monde, active « Cacher ton adresse IP aux autres » (compris dans le mode fantôme), qui demande un relais et ralentit les appels et les fichiers.
- **Le relais** voit des adresses (sauf avec Tor), des heures et des volumes, jamais le contenu ni les noms.
- **Un État qui surveille les deux bouts** d'une conversation peut encore rapprocher des heures d'activité, même avec Tor. Les ponts Tor livrés avec l'appli sont publics ; face à un État, demande les tiens.
- **La voix modifiée gêne une écoute, elle ne rend pas anonyme.** Les voix graves et aiguës se défont en partie. « Reportage » gêne beaucoup plus la reconnaissance, mais tes mots, ton accent et ton rythme restent.
- **Dans un serveur ou un groupe, tes messages sont signés** : un membre pourrait prouver que tu les as écrits. Pas dans un message privé à deux.
- **Un PC ou un téléphone infecté** voit tout ce que tu vois. Un téléphone volé **déverrouillé** a pu livrer ta clé : le retirer ne suffit pas, il faut changer d'identité.
- **Un mot de passe perdu ne se récupère pas**, sauf avec un fichier de secours.

Tout est détaillé, limites comprises : [chiffrement](docs/CRYPTO.md), [modèle de menace](docs/THREAT-MODEL.md), [mode fantôme](docs/FANTOME.md).

## Bots et webhooks

- **Un webhook** laisse un logiciel de ton PC poster dans un salon ou un message privé, avec son nom et sa photo : des clips, une alerte. L'adresse a la même forme que celle de Discord. Une passerelle la rend utilisable depuis un autre PC ou un site comme GitHub. [Guide](docs/WEBHOOKS.md)
- **Un bot** répond à des commandes, affiche des boutons, des menus, des formulaires et des sondages, modère, joue du son ou une vidéo en vocal sans jamais entendre personne. Un bot d'accueil est prêt à l'emploi. Pour écrire le tien : [guide et exemples](docs/BOTS.md) en JavaScript et en Python.
- **Tu ne sais pas programmer ?** [Copie ce prompt dans ton IA](docs/PROMPT-BOT.md) : il contient toute la documentation, elle écrit le bot. Il est aussi dans l'appli, *Paramètres du serveur → Bots*.

Un bot **ne reçoit que ce qui lui est adressé** : l'appli de chacun ne lui envoie pas le reste. Un administrateur peut lui ouvrir un salon, et tout le monde le voit.

## Le relais

**Un seul relais suffit pour tout un groupe d'amis.** Une personne l'héberge sur un petit ordinateur Linux allumé en permanence, les autres n'ont rien à installer de plus. Sans aucun relais, Declined marche entre PC du même réseau. Le relais fait deux choses :

1. il aide deux PC à se trouver sur Internet ;
2. il garde les messages et fichiers destinés à un PC éteint, 14 jours au plus, et les efface dès qu'ils sont remis.

**Tout y arrive déjà chiffré : la personne qui l'héberge ne peut rien lire.** Ses amis y reçoivent une boîte aux lettres automatiquement, sans rien configurer.

**Personne pour en héberger un ?** Au premier lancement, l'appli propose le *relais de la communauté* : une petite boîte (40 Mo, messages gardés 7 jours), tenue bénévolement par le projet. Il ne se joint que par Tor, donc elle ne voit ni ton adresse IP ni tes messages, seulement des heures et des volumes. Rien n'est pris d'office, et il peut fermer un jour : ton propre relais reste la meilleure solution.

Il s'installe sur une machine Linux ou un Raspberry Pi, **sans administrateur ni Docker**, et se règle comme tu veux :

- **un port sur ta box** : le plus rapide, aucune société au milieu ;
- **un tunnel** (Tailscale Funnel, par exemple) : rien à régler sur la box ;
- **Tor seulement** : le plus discret, le plus lent.

```bash
tar -xzf declined-relais-*.tar.gz && cd declined-relais && ./installer.sh
```

Même avec un port ouvert, le relais n'a **aucun accès au réseau** de ta maison. Le guide pas à pas, avec les solutions aux problèmes courants : **[héberger ton relais](docs/RELAY.md)**.

## Mises à jour

L'appli cherche une nouvelle version au démarrage puis toutes les 4 heures, en lisant un fichier public sur GitHub (qui voit donc ton adresse IP, sauf avec Tor). Rien ne s'installe sans ton clic, et une mise à jour qui n'est pas signée par la clé du projet est refusée. Réglable dans *Paramètres › Sécurité*.

## Compiler

Il faut [Rust](https://rustup.rs), Node.js, Python et les outils C++ de Visual Studio.

```powershell
npm --prefix app/ui install
python outils/recuperer_lyrebird.py app/src-tauri/tiers
powershell -NoProfile -File outils/publier.ps1
```

Pour Android 10 et plus, il faut aussi le SDK et le NDK d'Android et un JDK 17 (`ANDROID_HOME`, `NDK_HOME`, `JAVA_HOME`) :

```powershell
rustup target add aarch64-linux-android
python outils/recuperer_lyrebird.py app/src-tauri/tiers --android
python outils/android.py --abi arm64 --final
```

Une copie compilée par toi n'est pas signée : les versions officielles la signalent par un triangle et la bloquent par défaut. L'administrateur d'un serveur peut l'autoriser.

| Dossier | Contenu |
|---|---|
| `crates/declined-crypto` | tout le chiffrement |
| `crates/declined-core` | identité, coffre, réseau, amis, serveurs, appels |
| `crates/declined-relay` | le relais |
| `app` | la fenêtre (Tauri) et l'interface (Svelte) |
| `docs` | architecture, chiffrement, menaces, relais |

Une faille ? Signale-la en privé par l'onglet *Security* du dépôt, pas dans un ticket public.

## Licence

[AGPL-3.0](LICENSE). Une version modifiée que tu distribues ou héberges doit rester ouverte, avec son code. Declined n'a aucun lien avec Discord. Il embarque [lyrebird](https://gitlab.torproject.org/tpo/anti-censorship/pluggable-transports/lyrebird), de l'équipe Tor ; les autres composants sont listés dans l'appli, *Paramètres › À propos*.
