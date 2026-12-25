# Mode fantôme et protections de confidentialité

Contrat entre le cœur, la coque, le relais et l'interface. Règle de l'utilisateur : **chaque protection s'active et se désactive seule** ; ce qui coûte de la connexion ou du temps est actif par défaut.

## 0. Rester agréable, même avec tout activé

Demande de l'utilisateur : « même si tout est activé, que ça devienne pas inutilisable ». Budgets, mesurés dans la vraie appli :

| Geste, mode fantôme complet | Budget |
|---|---|
| Mon message s'affiche chez moi | tout de suite |
| Il arrive chez l'autre (Tor compris) | 3 s en général, 6 s au pire |
| Déverrouiller et lire ses messages | comme sans le mode : Tor se connecte **en arrière-plan** |
| Changer de salon, chercher, faire défiler | aucune différence |
| Appel par le relais | pas plus de 80 ms de retard ajouté |
| Processeur au repos | moins de 1 % |

Quand une protection coûte cher et protège peu, elle n'est pas dans le préréglage Fantôme, seulement proposée.

## 1. Réglages (camelCase dans `Settings`)

| Réglage | Type | Confort | **Équilibré** (défaut) | Fantôme |
|---|---|---|---|---|
| `sendTyping`, `sendReadReceipts`, `sharePresence` | bool | oui | oui | non |
| `decoyEnabled` : faux messages | bool | oui | oui | oui |
| `decoyLevel` : 1 léger … 5 constant | 1–5 | 1 | 3 | 5 |
| `delayMessages` : vrais messages retardés | bool | non | non | oui |
| `disguiseFiles` : tailles de fichiers masquées | bool | non | oui | oui |
| `constantCallRate` : même débit qu'on parle ou non | bool | non | oui | oui |
| `relayCalls` : appels par le relais (IP cachée à l'autre) | bool | non | non | oui |
| `voiceChange` : `off` / `very_low` / `low` / `high` / `very_high` / `report` | texte | off | off | off ; « Reportage » si la voix était déjà modifiée |
| `torEnabled` | bool | non | non | oui |
| `hideTor` : cacher l'usage de Tor | bool | non | oui | oui |
| `myMessagesExpire` : mes messages s'effacent partout après (secondes) | nombre ou null | null | null | 86400 |
| `leaseDays` | jours | 30 | 30 | 7 |
| `autoLockMinutes` | minutes | 30 | 10 | 5 |
| `lockWithWindows` : verrouille avec Windows et à la mise en veille | bool | non | oui | oui |
| `allowMessageRequests` | texte | everyone | friends_of_friends | nobody |
| `autoDownloadMaxMb` | Mo | 100 | 25 | 10 |
| `showMessagePreviewInNotifications` | bool | oui | non | non |
| `discreetNotifications` : ni nom ni salon | bool | non | non | oui |
| `clipboardGuard` : ce qu'on copie n'entre pas dans l'historique de Windows et s'efface après 60 s | bool | non | oui | oui |
| `remoteControlAlert` : prévient et masque si un logiciel de contrôle à distance est actif | bool | non | oui | oui |
| `wipeAfterErrors` : tout effacer après 10 mauvais mots de passe | bool | non | non | oui |

- `hideTor` sans effet tant que Tor est coupé. Il se sert de « lyrebird », programme de l'équipe Tor livré avec l'installeur, et de ses ponts publics ; l'utilisateur peut coller les siens, plus discrets face à un État. Copie de l'appli compilée soi-même, sans ce programme : l'activer rend `bridges_missing`. Avec lui, jamais de repli vers Tor en clair. Coût mesuré : 4 à 5 s pour la première connexion après l'ouverture (27 s la toute première fois), puis environ 0,5 s par échange.
- `ghostMode: bool` (lecture seule dans `Settings`) : vrai après `setGhostMode {on: true}`. Le cœur range les réglages d'avant et les rend quand on le coupe. Chaque réglage reste modifiable pendant.
- L'interface compare les réglages à ce tableau (source unique : `app/ui/src/lib/privacy/presets.ts`) pour dire « Confort », « Équilibré », « Fantôme » ou « Personnalisé ».
- Toujours actif, sans réglage : voix à débit constant, messages complétés à des tailles standard, aucune trace de message dans les fichiers de Windows que l'appli contrôle.

## 2. Commandes nouvelles

| Commande | Arguments → résultat |
|---|---|
| `applyPreset` | `{preset: "comfort"｜"balanced"｜"ghost"}` → `Settings` |
| `setGhostMode` | `{on: bool}` → `Settings` |
| `getProtection` | `{}` → `{duress: bool, usbKey: bool, hiddenCount: number, hiddenOpen: bool, hiddenCode: bool}` |
| `setDuressPassword` | `{current, duress: string｜null, username, displayName}` → null. Erreur `same_password` |
| `listUsbDrives` | `{}` → `{path, label, freeMb}[]` |
| `enableUsbKey` / `disableUsbKey` | `{password, drive}` / `{password}` → null |
| `setHiddenCode` | `{current: string｜null, code: string｜null}` → null. Supprimer le code rend tout visible |
| `hideConversation` | `{id, hidden: bool}` → null (`id` : MP, groupe ou serveur) |
| `openHidden` / `closeHidden` | `{code}` → null, erreur `wrong_code` / `{}` |
| `openOnce` | `{channelId, messageId}` → `Message` avec son contenu, une seule fois |
| `closeOnce` | `{channelId, messageId}` : la fenêtre est fermée, le contenu est détruit |
| `previewInvite`, `joinServer` | nouvel argument `separateIdentity: {username, displayName}｜null` |
| `createServer` | idem |
| `inspectInvite` | `{code}` → `{kind: "friend"｜"server"}`, sans se connecter |
| `openDm` | nouvel argument facultatif `serverId` |

Erreurs de `unlock` : `wrong_password`, `retry_later`, `usb_missing`, `wiped`. Le champ reste utilisable sans la clé USB. `same_password` : `setDuressPassword`, `changePassword`.

- `AppState` gagne `usbKey: "none"｜"missing"｜"present"` et `retryAt: Millis｜null` (attente après des erreurs).
- `sendMessage` gagne `once: bool`. `Message` gagne `once: null｜"sealed"｜"opened"` : scellé, son contenu est vide jusqu'à `openOnce`.
- `Dm` et `Server` gagnent `hidden: bool` ; `Server` gagne `separateIdentity: bool` ; `User` gagne `ghost: bool`.
- `SecurityStatus` gagne `remoteControl: string[]`.
- Événement `hidden.changed` : relire serveurs et MP.

## 3. Comment ça marche

**Faux messages.** Un vrai message a l'une de trois tailles : court en privé (4 Kio environ), long en privé (7 Kio), court dans un serveur ou un groupe (19 Kio, à cause de la signature). Un faux (`PeerRequest::Noise`) en tire une au hasard (1/2, 1/6, 1/3) et reçoit la même réponse. Destinataire : une personne en ligne au hasard, sinon ma propre boîte aux lettres. Intervalle moyen : 5 min, 1 min, 15 s, 6 s (tirés au hasard) ; au cran 5, un envoi toutes les 2 s, un seul par créneau, faux si le vrai n'a pas pu partir. Un faux n'est jamais écrit sur le disque. Consommation estimée pour 24 h d'appli ouverte : 3, 17, 70, 170 et 500 Mo.
Limites : les faux s'arrêtent quand l'appli est verrouillée ou fermée ; un message de serveur part vers chaque membre, donc en rafale ; le relais, lui, reconnaît un dépôt dans ma propre boîte ; un message très long dépasse ces trois tailles.

**Retard.** 0 à 2 s au hasard avant chaque vrai message, une seule fois pour une rafale. Au cran 5, le vrai message prend simplement la place du prochain faux. Jamais pour un appel ni un ordre d'effacement. À l'écran, mon message apparaît tout de suite.

**Fichiers.** Le total envoyé est arrondi (Padmé : 12 % de plus au maximum) par du remplissage que l'autre jette. Aucune pause ajoutée : l'envoi reste à pleine vitesse.

**Mot de passe de contrainte.** Le fichier `vault.alt` existe toujours, de taille fixe, et rien ne dit s'il sert. Il ne contient **jamais** de quoi ouvrir le coffre : seulement les ordres d'effacement déjà signés, préparés à chaque verrouillage pour une clé que ce mot de passe débloque. Chaque ordre est scellé vers la clé durable de l'appareil de l'ami : il reste lisible des mois plus tard. À la saisie : coffre détruit, ordres envoyés (par Tor s'il était actif), compte neuf et vide ouvert avec ce même mot de passe.
Limites : quelqu'un qui a copié le disque **avant** et obtient ce mot de passe apprend les adresses réseau de mes contacts et de mes identités séparées, donc le lien entre elles, mais ni nom ni message. Il peut aussi envoyer les ordres d'effacement ; un ami qui a reçu des messages plus récents garde alors la relation et ces messages. Les ordres vivent en mémoire : appli fermée ou réseau coupé juste après la saisie, ils sont perdus, et seul le bail protège.

**Clé USB.** 32 octets au hasard, mélangés au mot de passe avant d'ouvrir le coffre. Clé retirée : verrouillage immédiat. Sans la bonne clé USB, un essai ne compte jamais parmi les erreurs.

**Lecture unique.** Le contenu est effacé chez le lecteur à la fermeture, et chez l'auteur quand tout le monde a lu ou après 7 jours. Un ami peut toujours filmer son écran.

**Conversations cachées.** Absentes de toute liste, recherche et notification tant que le code n'est pas saisi dans la recherche rapide (Ctrl+K). Se referment au verrouillage. Un ami dont la conversation est cachée s'ouvre comme neuf ; ce qu'on y écrit reste visible jusqu'au verrouillage. Restent cachées après une restauration.

**Identités séparées.** Une identité, un appareil réseau et un coffre à part par serveur (sous-dossier `personas/`), sans mon relais ni mes adresses : seulement le relais de la personne qui invite. L'interface voit une seule personne : le cœur remplace l'identifiant dans les deux sens. Un code d'invitation ouvert sous une identité est refusé sous l'autre (`inspectInvite` dit ami ou serveur sans prévenir personne). « Message » depuis un serveur part de l'identité qu'on y a (`openDm` avec `serverId`), et l'en-tête le rappelle (`DmChannel.asIdentity`). Une identité qui a des messages privés n'est jamais effacée sans qu'on le demande.
Limite : être en ligne aux mêmes heures peut encore rapprocher deux identités ; sans Tor, l'adresse IP les relie pour le relais.

**HomeLab invisible.** Le relais publie une adresse `.onion` par le programme Tor officiel, à côté de lui. En mode Tor, l'appli l'utilise de préférence : aucun port ouvert n'est nécessaire. Si cette `.onion` ne répond pas en 5 secondes et que le relais a aussi une adresse ordinaire, l'appli essaie celle-ci, **toujours à travers Tor** et avec un certificat vérifié : ton adresse IP reste cachée. La sortie de Tor voit alors le nom du relais (pas qui tu es, ni ce que tu dis). Seulement pour tes propres relais, jamais pour une adresse annoncée par un ami, et jamais en mode fantôme.
