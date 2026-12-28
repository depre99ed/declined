# Webhooks, bots et modération automatique (1.3.0) — notes de conception

Pour s'en servir : [WEBHOOKS.md](WEBHOOKS.md), [BOTS.md](BOTS.md). Ce document-ci explique les choix.

État au 28/12 : §2 et §4 faits. §3 abandonné : la modération passe par des bots, l'appli elle-même ne filtre rien.

## 1. Règles qui ne bougent pas

1. **Le relais ne lit rien.** Aucun texte ni fichier d'un webhook ne lui passe en clair.
2. **Un webhook ne peut jamais plus que la personne qui l'a créé.** Son message est signé par le compte qui le porte. Cette personne perd l'accès au salon, ou quitte le serveur : le webhook s'arrête avec elle.
3. **Un webhook ne se fait passer pour personne.** Le nom et la photo sont libres, mais l'étiquette « WEBHOOK » et « porté par X » sont dessinées par l'appli de celui qui lit, pas par celui qui envoie.
4. **Un bot ne reçoit que ce qui lui est adressé.** Chaque message est chiffré pour chaque destinataire : l'appli de l'auteur n'envoie simplement pas le reste au bot.
5. **L'appli ne va jamais chercher une adresse d'Internet** donnée dans un message (photo, image d'un encart) : cela montrerait l'IP.
6. **Rien n'écoute sur Internet par défaut.**

## 2. Webhook

### Déclaration
Dans le journal signé du serveur, à la suite d'un `UpdateServer` vide (droit « Gérer le serveur ») : `Put { id, salon, nom, photo, porteur }` ou `Remove { id }`. Une version plus ancienne voit une modification sans effet. Tout administrateur voit donc la liste complète, et peut retirer le webhook d'un autre.

Le secret du lien n'y est jamais : il reste dans le coffre chiffré du porteur, qui peut ainsi recopier l'adresse.

Dans un MP ou un groupe, il n'y a ni liste commune ni administrateur : le webhook ne vit que chez son porteur (dix par conversation), et chaque message porte lui-même son nom et l'empreinte de sa photo. L'étiquette « WEBHOOK » et l'auteur restent dessinés par l'appli qui lit. Huit photos au plus sont gardées par personne et par conversation.

### Message
Un message ordinaire du porteur, avec une marque à la suite (`id` du webhook, nom, photo propres à ce message). L'appli qui lit n'affiche la marque que si le webhook est déclaré, dans CE salon, avec CET auteur. Sinon elle montre un message ordinaire du porteur. Une version plus ancienne aussi.

### Trois façons d'envoyer

| | Pour qui | Port ouvert | Qui voit le clair |
|---|---|---|---|
| **Adresse locale** `http://127.0.0.1:<port>/api/webhooks/<id>/<jeton>` | un logiciel sur le même PC que Declined (Rewind, OBS, script) | aucun | ce PC |
| **Passerelle sur un autre PC** (`declined-bot webhooks`) | un logiciel de cet autre PC | aucun | cet autre PC |
| **Passerelle avec une adresse web** `https://…/api/webhooks/<id>/<jeton>` | GitHub et les services en ligne | un tunnel ou un serveur web, chez l'hébergeur | le service et l'hébergeur |

La passerelle est un bot membre du serveur : elle a sa propre identité, signe et chiffre les messages comme les autres. Un webhook créé par un administrateur peut être porté par elle (`carrier`) au lieu de l'être par son auteur. Le jeton naît chez la passerelle ; elle ne le donne, par un échange chiffré, qu'à une personne qui gère le serveur. Elle n'écoute que sur sa propre machine : c'est un tunnel ou un serveur web, choisi par l'hébergeur, qui amène l'adresse publique jusqu'à elle.

### Ce que l'adresse comprend
Même forme que Discord : `POST` en JSON ou en `multipart/form-data` (`payload_json`, `files[n]`, `file`), `?wait=true`, `?thread_id=`, `content`, `username`, `embeds`, `allowed_mentions` ; `GET`, `PATCH` et `DELETE` du webhook et de ses propres messages ; mêmes codes de réponse (204, 200, 400, 401, 404, 413, 429 et `retry_after`).

Différences voulues : `avatar_url` et les images d'encart désignées par une adresse sont ignorées (règle 5) ; `@everyone` ne prévient personne, sauf si le webhook a été réglé pour.

### Défenses de la réception
- Écoute sur `127.0.0.1` seulement ; en-tête `Host` vérifié et toute requête avec un `Origin` refusée : une page web ouverte dans un navigateur ne peut pas viser l'adresse locale.
- Jeton de 256 bits, comparé en temps constant, jamais écrit dans un journal ; même réponse pour un identifiant ou un jeton faux.
- Tailles bornées AVANT lecture : en-têtes, JSON, nombre de parties, fichier. Les fichiers passent au fil de l'eau sur le disque, déjà chiffrés, jamais entiers en mémoire.
- Délais d'attente, nombre de connexions borné, débit par webhook ; une connexion lente ne bloque pas les autres.
- Métadonnées des photos et vidéos retirées comme pour un envoi ordinaire. Le type est lu dans le fichier, pas cru sur parole.
- Jeton régénérable et arrêt immédiat en un bouton. Panique, mode fantôme et verrouillage ferment la réception.

## 3. Modération
Aucune règle dans l'appli : elle ne filtre, ne masque et ne juge aucun message. Un serveur qui veut de la modération ajoute un bot, et lui ouvre les salons qu'il choisit.

## 4. Bots
`declined-bot` : le même cœur, sans fenêtre, avec sa propre identité, hébergé par qui l'ajoute.

- **Entrée** : une invitation à usage unique retient les droits cochés. Le bot est déclaré au journal (`BotOp::Put`) **avant** d'être ajouté, pour que personne ne le prenne un instant pour un membre ordinaire. Un compte déclaré bot le reste, même expulsé puis revenu.
- **Réception** : `recipients_of` n'ajoute un bot aux destinataires que si l'opération le concerne (il est cité, on lui répond, on touche à un message de lui ou qui lui était adressé). Au rattrapage, `on_digest` et `on_have` ne lui donnent rien d'un salon qu'il ne lit pas. Il ne reçoit ni « en train d'écrire », ni appel.
- **Demandes** : `AppPayload::Bot`, de la personne au bot, jamais dans le salon. Pas mises en attente : un bot éteint ne répond pas, et on le dit.
- **Le bot ne croit rien** : `engine/bots.rs` compare chaque demande à ce que le bot a déclaré ou dessiné (options, bornes, choix, boutons encore présents, formulaire de CETTE personne) et vérifie les droits de la personne, avant que le programme du développeur ne la voie.
- **La personne non plus** : contenu riche et réponses passent par `rich.rs` des deux côtés. Pas d'image d'Internet, liens web seulement, tailles et profondeur bornées, tout ou rien.
- **Droits** : un rôle à lui. Refusés à l'ajout : administrateur, gérer le serveur, bannir, inviter, accepter les versions non officielles. Une version plus ancienne juge le journal comme avant : ces refus sont ceux de nos applis, pas une règle du journal. Un hébergeur qui modifierait `declined-bot` garde donc les droits que tout membre a chez vous (inviter, souvent) : retirez-les à @everyone si besoin.
- **Programme** : entrée et sortie standard, aucun port, liste de méthodes fermée (`host.rs`). Les kits lancent `declined-bot` et n'ont aucune dépendance.
- **Compatibilité** : le contenu riche suit le message (`PostMore`), avec un texte de secours. Une version plus ancienne lit ce texte. Elle envoie aussi ses messages au bot, qui les jette (`not_for_me`).

## 5. À prouver avant de publier
- Rewind publie un clip par l'adresse locale, sans modification ou avec la plus petite possible.
- Une 1.2.0 et une 1.3.0 dans le même serveur gardent exactement le même état.
- Un bot sans lecture complète ne reçoit AUCUN octet d'un message qui ne lui est pas adressé (mesuré à l'arrivée, pas seulement à l'affichage).
- Requêtes pièges : corps annoncé faux, parties imbriquées, noms de fichiers `..\`, en-têtes géants, connexions lentes, jetons faux en rafale, page web hostile.
- Un webhook retiré par un autre administrateur s'arrête partout, y compris en plein envoi.

## 6. Ce que Rewind envoie (lu dans son code, 0.4.22)
`POST {lien}?wait=true`, multipart : `payload_json` = `{"content", "username": "Rewind"}`, puis `files[0]` (`video/mp4` ou `image/png`). 10 Mio au plus, tout en mémoire, 300 s d'attente, sans reprise. Lit seulement `attachments[0].url`, sans s'en servir. En cas d'échec, il affiche le corps de la réponse : nos erreurs doivent être courtes et sans jeton.

**Fait dans la copie de travail de Rewind (28/12), pas encore publié** : `Target::of` reconnaît Declined à l'identifiant (`w` + 32 chiffres hexadécimaux) ; `http` seulement vers ce PC ; clip envoyé tel quel jusqu'à 1000 Mo, au fil de l'eau ; plus aucun secret dans les erreurs. Avant, il refusait tout lien hors `https://discord.com/api/webhooks/` (et variantes `discordapp`, `ptb`, `canary`), codés en dur.
