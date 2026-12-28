# Créer un bot Declined

Un bot est un programme qui a son propre compte. Il répond à des commandes (`/sondage`), affiche des boutons, des menus et des formulaires, lance des sondages, accueille les nouveaux, donne des rôles, modère, joue du son en vocal. Tu l'écris en **JavaScript** ou en **Python**, sans aucune bibliothèque à installer.

- [Le bot d'accueil, sans programmer](#le-bot-daccueil-sans-programmer)
- [Ton premier bot en cinq minutes](#ton-premier-bot-en-cinq-minutes)
- [Commandes](#commandes) · [Répondre](#répondre) · [Dessiner](#dessiner-un-message) · [Formulaires](#formulaires)
- [Attendre une réponse](#attendre-une-réponse) · [Mémoire](#mémoire) · [Minuteries](#minuteries) · [Sondages](#sondages) · [Événements du serveur](#événements-du-serveur) · [Vocal](#vocal)
- [Événements](#événements) · [Toutes les méthodes](#toutes-les-méthodes) · [Droits](#droits)
- [Faire tourner le bot tout le temps](#faire-tourner-le-bot-tout-le-temps) · [Un autre langage](#un-autre-langage)
- [Ce qui change par rapport à Discord](#ce-qui-change-par-rapport-à-discord)

**Tu ne sais pas programmer ?** [Fais écrire ton bot par une IA](PROMPT-BOT.md) : un prompt à copier, qui contient toute la documentation. Il est aussi dans l'appli, *Paramètres du serveur → Bots → Écrire un bot avec une IA*.

> **La règle à retenir : un bot ne reçoit que ce qui lui est adressé.** Ses commandes, les messages qui le mentionnent ou lui répondent, et ce qui arrive à ses propres messages. Le reste n'est pas « caché » : l'appli de chacun **ne le lui envoie pas**. Un administrateur peut lui ouvrir un salon entier, les salons que le bot crée (pratique pour des tickets) ou tous les salons ; un bandeau le dit alors à tout le monde.

## Le bot d'accueil, sans programmer

1. Télécharge `declined-bot` pour ton système sur la [page des versions](https://github.com/depre99ed/declined/releases).
2. Dans Declined : *Paramètres du serveur → Bots → Ajouter un bot*. Coche « Donner et retirer des rôles » si tu veux les rôles par boutons. Copie la ligne.
3. Lance :

```
declined-bot accueil --dossier accueil --nom "Accueil" --rejoindre LA_LIGNE
```

Puis, dans le serveur : `/accueil activer` pour le message de bienvenue, `/roles` pour des boutons de rôles. La ligne ne sert qu'une fois : les lancements suivants se font sans `--rejoindre`.

Pour les rôles, place le rôle du bot **au-dessus** de ceux qu'il donne (*Paramètres du serveur → Rôles*).

## Ton premier bot en cinq minutes

Il faut `declined-bot` et le kit de ton langage, dans le même dossier : [`kits/javascript/declined.js`](../kits/javascript/declined.js) (Node 18 ou plus) ou [`kits/python/declined.py`](../kits/python/declined.py) (Python 3.9 ou plus).

**JavaScript** — `bot.js`

```js
const { Bot, row, button } = require("./declined.js");

const bot = new Bot({ dir: "mon-bot", name: "Robot", join: process.argv[2] });

bot.command("bonjour", "Dit bonjour", (i) =>
  i.reply({ content: `Bonjour <@${i.userId}> !`, components: [row(button("encore", "Encore", "primary"))] }));

bot.component("encore", (i) => i.reply({ content: "Et rebonjour !", ephemeral: true }));

bot.on("memberJoin", (e) => console.log("Un nouveau :", e.member.userId));

bot.start().then(() => console.log("Prêt"));
```

**Python** — `bot.py`

```python
import sys
from declined import Bot, button, row

bot = Bot(dir="mon-bot", name="Robot", join=sys.argv[1] if len(sys.argv) > 1 else None)

@bot.command("bonjour", "Dit bonjour")
async def bonjour(i):
    await i.reply(f"Bonjour <@{i.user_id}> !", components=[row(button("encore", "Encore", "primary"))])

@bot.component("encore")
async def encore(i):
    await i.reply("Et rebonjour !", ephemeral=True)

@bot.on("memberJoin")
async def nouveau(e):
    print("Un nouveau :", e["member"]["userId"])

bot.run()
```

Dans Declined, *Paramètres du serveur → Bots → Ajouter un bot*, copie la ligne, garde l'appli ouverte, puis :

```
node bot.js LA_LIGNE          ou          python bot.py LA_LIGNE
```

Le dossier `mon-bot` contient le compte du bot et ses clés. **Garde-le, sauvegarde-le, ne le publie jamais** (ajoute-le à ton `.gitignore`). Qui le possède devient ton bot.

En TypeScript, ou pour l'aide de ton éditeur, prends aussi [`declined.d.ts`](../kits/javascript/declined.d.ts).

Des exemples pour débuter : [`sondage.js`](../kits/javascript/exemples/sondage.js), [`des.py`](../kits/python/exemples/des.py).

Des bots complets en Python (3.10 ou plus), à prendre tels quels ou à découper. Les droits à cocher sont en tête de chaque fichier :

| Fichier | Ce qu'il fait |
|---|---|
| [`moderation.py`](../kits/python/exemples/moderation.py) | filtre des messages, avertissements et paliers, sanctions à durée, quarantaine, historique, verrouillage |
| [`protection.py`](../kits/python/exemples/protection.py) | vague d'arrivées, bots non prévus, administrateur qui détruit le serveur |
| [`verification.py`](../kits/python/exemples/verification.py) | règlement, captcha en image, choix de rôles |
| [`tickets.py`](../kits/python/exemples/tickets.py), [`modmail.py`](../kits/python/exemples/modmail.py) | salons privés avec l'équipe, transcription ; contact par message privé |
| [`niveaux.py`](../kits/python/exemples/niveaux.py) | niveaux, classements, statistiques, temps vocal |
| [`salons.py`](../kits/python/exemples/salons.py) | compteurs dans des noms de salon, vocaux à la demande |
| [`evenements.py`](../kits/python/exemples/evenements.py) | concours, rappels, anniversaires, annonces programmées |
| [`vie.py`](../kits/python/exemples/vie.py) | accueil, rôles au choix, suggestions, meilleurs messages, message collé en bas, réponses toutes faites |
| [`journal.py`](../kits/python/exemples/journal.py) | qui a fait quoi, messages effacés ou modifiés, bilan de la semaine |
| [`sauvegarde.py`](../kits/python/exemples/sauvegarde.py) | sauvegarde de la structure du serveur, et retour de ce qui manque |
| [`alertes.py`](../kits/python/exemples/alertes.py) | annonces depuis un flux RSS ou YouTube |
| [`panneau.py`](../kits/python/exemples/panneau.py) | réglages dans le navigateur, sur la machine du bot |

## Commandes

```js
bot.command({
  name: "rappel",
  description: "Te rappelle quelque chose",
  options: [
    { type: "string", name: "quoi", description: "De quoi", required: true, maxLength: 200 },
    { type: "integer", name: "minutes", description: "Dans combien de temps", required: true, min: 1, max: 1440 },
    { type: "string", name: "ton", description: "Comment", choices: [{ name: "Gentil", value: "doux" }, { name: "Ferme", value: "dur" }] },
  ],
  permissions: ["MANAGE_MESSAGES"],   // droits qu'il faut avoir, facultatif
  dm: false,                          // seulement dans un serveur (vrai par défaut)
  cooldown: 10,                       // secondes entre deux usages par une même personne
}, async (i) => { /* i.options.quoi, i.options.minutes, i.options.ton */ });
```

```python
@bot.command("rappel", "Te rappelle quelque chose", dm=False, permissions=["MANAGE_MESSAGES"], options=[
    {"type": "string", "name": "quoi", "description": "De quoi", "required": True},
])
async def rappel(i): ...
```

| Type d'option | Ce que tu reçois | Réglages |
|---|---|---|
| `string` | un texte | `minLength`, `maxLength`, `choices`, `autocomplete` |
| `integer`, `number` | un nombre | `min`, `max`, `choices`, `autocomplete` |
| `boolean` | vrai ou faux | |
| `user`, `role` | un identifiant | |
| `channel` | un identifiant | `channelKinds` : `text`, `voice`, `forum`, `category` |
| `mentionable` | l'identifiant d'une personne ou d'un rôle | |
| `attachment` | l'identifiant d'un fichier, détaillé dans `i.attachments` | `fileTypes` : `image`, `video`, `audio`, ou une extension comme `.pdf` |
| `subcommand` | `i.path` vaut `["activer"]` | ses propres `options` |
| `group` | `i.path` vaut `["salon", "ajouter"]` | des `subcommand` |

Les options obligatoires viennent d'abord. Un nom fait de 1 à 32 lettres minuscules (accents compris), chiffres, `-` ou `_`. Au plus : 100 commandes `/`, 25 options, 25 choix.

**Suggestions pendant la frappe** : mets `autocomplete: true` sur l'option, et une fonction de plus.

```js
bot.command({ name: "jeu", description: "Cherche un jeu", options: [{ type: "string", name: "nom", description: "Son nom", autocomplete: true }] },
  (i) => i.reply(i.options.nom),
  (i) => i.suggest(JEUX.filter((j) => j.startsWith(i.options.nom)).slice(0, 25)));   // i.focused : l'option en cours
```

En Python : `@bot.command(…, suggest=ma_fonction)`.

**Sous-commandes** : un seul handler, `i.path` dit laquelle.

```js
bot.command({ name: "quiz", description: "Quiz du serveur", options: [
  { type: "subcommand", name: "créer", description: "Nouveau quiz" },
  { type: "subcommand", name: "fin", description: "Termine le quiz" },
] }, (i) => {
  if (i.path[0] === "fin" && !i.permissions.includes("MANAGE_MESSAGES")) return i.fail("Réservé aux modérateurs.");
  // …
});
```

`permissions` vaut pour toute la commande ; pour une seule sous-commande, teste `i.permissions`, comme ici.

**Clic droit** (appui long sur téléphone), puis *Applications* :

```js
bot.messageCommand("Traduire", (i) => i.reply({ content: traduire(i.target.content), ephemeral: true }));
bot.userCommand("Voir ses points", (i) => i.reply(`${points(i.targetId)} points`));
```

Le message arrive au bot parce que la personne le lui confie en cliquant : `i.target` a `id`, `authorId`, `content`. `i.target.trusted` est vrai si le bot connaissait déjà ce message ; sinon, le texte est celui que la personne a envoyé, et rien ne prouve qu'elle ne l'a pas changé.

Tout ce que reçoit ta fonction a **déjà été vérifié** : types, bornes, choix, droits de la personne, délai, existence des salons et des membres.

Un administrateur peut aussi réserver une commande à des rôles ou à des salons, ou la fermer : *Paramètres du serveur → Bots → Régler*. Ton programme n'a rien à faire.

## Répondre

| JavaScript | Python | Effet |
|---|---|---|
| `i.reply(m)` | `await i.reply(…)` | dans le salon |
| `i.reply({ …, ephemeral: true })` | `ephemeral=True` | visible de cette personne seule, fichiers compris |
| `i.wait()` | `await i.wait()` | « réfléchit… », si tu as besoin de plus de quelques secondes |
| `i.update(m)` | `await i.update(…)` | change le message dont on a utilisé le bouton |
| `i.form(f)` | `await i.form(id, titre, champs)` | ouvre un formulaire |
| `i.fail("…")` | `await i.fail("…")` | refus, visible de cette personne seule |
| `i.remove(id)` | `await i.remove(id)` | efface une réponse privée |

Réponds dans les **15 secondes**, ou appelle `wait()`. Tu peux ensuite répondre plusieurs fois, pendant un quart d'heure. Si ta fonction ne répond rien, le kit clôt la demande pour toi ; si elle plante, même après `wait()`, la personne lit « Le bot a rencontré une erreur » et le bot continue. Après `wait()`, c'est à toi de répondre : une tâche lancée à part peut le faire plus tard.

Champs utiles : `i.userId`, `i.channelId`, `i.serverId` (vide en privé), `i.permissions`, `i.options`, `i.values`. En Python : `i.user_id`, `i.channel_id`, `i.server_id`.

## Dessiner un message

Un message est un texte, ou un objet :

```js
{
  content: "Texte **mis en forme**",      // 4 000 caractères au plus
  embeds: [ … ],                          // encarts, 10 au plus
  components: [ … ],                      // boutons, menus, mises en page
  files: ["carte.png"],                   // chemins sur ton disque, 10 au plus
  mentionEveryone: true,                  // si le bot en a le droit
  silent: true,                           // n'avertit personne
}
```

Dans un texte : `<@identifiant>` mentionne une personne, `<@&identifiant>` un rôle, `<#identifiant>` un salon. `date(quand)` écrit une date à l'heure de chaque lecteur. Une mention prévient la personne dans `content`, pas dans un encart.

Modifier un message **remplace tout** : ce que tu ne redonnes pas disparaît, boutons compris. Les fichiers restent, sauf si tu donnes `files` : ils sont alors remplacés, pratique pour une image de classement.

### Encarts

```js
{ title: "Résultats", url: "https://exemple.fr", description: "…", color: "#3b6ef5",
  author: { name: "Tournoi", url: "https://…" },
  fields: [{ name: "Gagnant", value: "<@…>", inline: true }],
  image: "attachment://carte.png", thumbnail: "attachment://logo.png",
  footer: "Saison 3", timestamp: Date.now() }
```

Titre 256 caractères, description 4096, 25 champs (nom 256, valeur 1024), 6000 pour tous les encarts d'un message.

**Les images se joignent au message** (`files`) et s'écrivent `attachment://nom`. Une adresse d'Internet est refusée : la charger montrerait l'adresse IP de chaque lecteur.

### Composants

| Composant | Forme |
|---|---|
| Rangée | `{ type: "row", components: [ 1 à 5 boutons, ou un menu ] }` |
| Bouton | `{ type: "button", id: "oui", label: "Oui", emoji: "👍", style: "primary", disabled: false }` — styles : `primary`, `secondary`, `success`, `danger` |
| Bouton lien | `{ type: "button", style: "link", label: "Site", url: "https://…" }` |
| Bouton « … » | `{ type: "menu", items: [{ id, label, emoji, danger }] }` |
| Menu | `{ type: "select", id, options: [{ label, value, description, emoji, default }], placeholder, min: 1, max: 1 }` |
| Menus remplis tout seuls | `userSelect`, `roleSelect`, `mentionableSelect`, `channelSelect` : comme `select`, sans `options` |
| Texte | `{ type: "text", content: "…" }` |
| Texte et vignette (ou bouton) | `{ type: "section", texts: ["…"], accessory: { type: "thumbnail", media: "attachment://…" } }` |
| Galerie | `{ type: "gallery", items: [{ media: "attachment://…", description, spoiler }] }` |
| Fichier à sa place | `{ type: "file", media: "attachment://…" }` |
| Séparateur | `{ type: "separator", line: true, large: false }` |
| Cadre | `{ type: "container", color: "#…", spoiler: false, components: [ … ] }` |
| Repli | `{ type: "collapsible", label: "Suite", open: false, components: [ … ] }` |

40 composants au plus par message, sur 4 niveaux. Chaque `id` est unique dans le message (100 caractères) : tu peux y ranger une information, `vote:42`, et la retrouver avec une expression régulière :

```js
bot.component(/^vote:/, (i) => { const n = i.componentId.split(":")[1]; /* i.values : choix d'un menu */ });
```

Le kit a des raccourcis : `embed`, `row`, `button`, `link`, `select`, `text`, `container`, `field`, `input`.

## Formulaires

```js
bot.command("avis", "Donne ton avis", (i) => i.form({
  id: "avis", title: "Ton avis",
  components: [
    { type: "text", content: "Réponds franchement." },
    { type: "label", label: "Ton avis", description: "Trois mots au moins", component: { type: "input", id: "texte", multiline: true, min: 10, max: 500 } },
    { type: "label", label: "Note", component: { type: "radio", id: "note", options: [{ label: "Bien", value: "3" }, { label: "Bof", value: "1" }] } },
  ],
}));
bot.form("avis", (i) => i.reply({ content: `Noté : ${i.values.note}`, ephemeral: true }));
```

Champs, chacun dans un `label` (5 lignes au plus) : `input` (`multiline`, `min`, `max`, `required`, `value`, `placeholder`), `radio`, `checkboxes` (`options`, `min`, `max`), `checkbox`, `upload` (`max`, `required`), `color`, et tous les menus. **Ne demande jamais de mot de passe** : l'appli prévient les gens, et ton bot sera coupé.

Un fichier joint à une commande, ou à une réponse privée, est effacé au bout de 24 heures, chez la personne comme chez le bot : enregistre-le avec `saveAttachment` si tu dois le garder.

## Attendre une réponse

Quand la suite dépend du prochain clic, attends-le au lieu de déclarer un handler :

```js
bot.command("effacer", "Efface ma fiche", async (i) => {
  const { id } = await i.reply({ content: "Vraiment ?", components: [row(button("oui", "Oui", "danger"), button("non", "Non"))], ephemeral: true });
  const clic = await i.next(id, { time: 60_000 });       // null si la minute passe
  if (clic?.componentId !== "oui") return clic?.update("Rien n'a changé.");
  await clic.update("C'est effacé.");
});
```

Aussi : `bot.waitComponent(message, { userId, id, time })`, `bot.waitForm(id, { userId, time })`, `bot.waitFor("message", (m) => …, { time })`. En Python : `i.next(id, time=60)`, `bot.wait_component`, `bot.wait_form`, `bot.wait_for`, en secondes. Une attente ne survit pas à un redémarrage : pour un bouton qui reste des jours, déclare un `bot.component`.

Un clic ou un formulaire ne va qu'à **une seule** attente, la première qui correspond, et passe alors avant ton `bot.component`. Précise donc toujours le message et la personne.

## Mémoire

`bot.store` garde des valeurs JSON dans le coffre **chiffré** du bot. Pas de base de données, pas de fichier à protéger.

```js
const cle = `points:${i.serverId}:${i.userId}`;
await bot.store.set(cle, ((await bot.store.get(cle)) ?? 0) + 1);
```

`get`, `set`, `delete`, `keys`. 10 000 clés, 256 Kio par valeur.

Deux clics au même instant sont traités en même temps : si tu lis une valeur, la changes puis l'écris, le second peut effacer le premier. En Python, entoure ces trois lignes d'un `async with verrou:` (`verrou = asyncio.Lock()`).

## Minuteries

Elles sont gardées sur le disque. Une échéance passée pendant que le bot était arrêté est rattrapée une fois, à son retour. Mille au plus.

Une minuterie part **au plus une fois** : si le bot s'arrête juste après l'échéance, ou si ton message ne part pas, elle ne revient pas. Pour un rappel qui compte, range-le dans `bot.store`, et ne l'efface qu'une fois le message envoyé.

```js
bot.every("menage", 24 * 3600_000, async () => { /* une fois par jour */ });
bot.timer("rappel", (d) => bot.direct(d.userId, `Rappel : ${d.quoi}`));
// dans une commande :
await bot.later("rappel:" + i.id, 10 * 60_000, { userId: i.userId, quoi: "le gâteau" });
```

`every` et `timer` se déclarent avant `start`. Ce qui suit « : » distingue plusieurs minuteries du même genre. `bot.cancelTimer(id)` en retire une. En Python, les durées sont en secondes : `@bot.every("menage", 86400)`, `@bot.timer("rappel")`, `await bot.later("rappel:42", seconds=600, data=…)`.

## Sondages

```js
const m = await bot.poll(i.channelId, { question: "On joue à quoi ?", options: ["CS", "Minecraft"], durationHours: 24 });
bot.on("pollVoteAdd", (e) => { /* e.messageId, e.userId, e.choice (0, 1…), e.label */ });
```

C'est le sondage de l'appli, avec ses résultats en direct. `bot.closePoll(salon, m.id)` le clôt avant l'heure.

## Événements du serveur

```js
const e = await bot.event(i.serverId, { name: "Soirée CS", text: "Venez !", channelId: vocal, startsAt: new Date("2027-01-08T21:00") });
bot.on("eventJoin", ({ eventId, userId }) => { /* quelqu'un vient */ });
```

Ils s'affichent en haut des salons. Chacun dit s'il vient, et son appli le prévient au début. Il faut le droit de gérer les salons.

## Vocal

```js
await bot.play(salon, "musique.mp3", { volume: 0.5 });   // entre dans le salon au besoin
for (const f of ["un.mp3", "deux.mp3"]) await bot.playToEnd(salon, f);   // une liste : chacun attend la fin du précédent
const p = await bot.playing();                           // { id, positionMs, durationMs, paused }, ou null
await bot.pause(); await bot.resume(); await bot.stopAudio(); await bot.leaveVoice();
```

Une vidéo, comme un partage d'écran :

```js
await bot.playVideo(salon, "film.mp4", { height: 720 });   // 1080 au plus
```

Chacun choisit de la regarder. Elle ne part que vers ceux qui la regardent, et le son avec elle. Le bot compresse à mesure : compte un à deux cœurs de processeur pendant la lecture.

- Coche « Jouer du son et des vidéos en vocal » en ajoutant le bot, ou plus tard dans *Régler → Vocal*.
- **Le bot n'entend personne.** L'appli de chacun ne lui donne pas la clé de l'appel et ne lui envoie ni voix ni image : ce n'est pas un réglage de ton programme.
- Il faut [ffmpeg](https://ffmpeg.org) sur la machine, sauf pour un fichier Ogg Opus en paquets de 20 ms.
- Des fichiers de cette machine, jamais une adresse. YouTube et Spotify interdisent cet usage. Ne diffuse que ce que tu as le droit de diffuser.

## Événements

`bot.on("nom", (e) => …)` en JavaScript, `@bot.on("nom")` en Python.

| Nom | Contenu |
|---|---|
| `ready` | `me`, `servers`. **Au tout premier lancement, `servers` est vide** : le bot n'est pas encore entré. Son serveur arrive juste après, par `serverJoin` |
| `message` | un message qui t'est adressé (ou d'un salon ouvert au bot, ou privé), avec `serverId` (vide en privé), `parentChannelId` (le salon, si c'est un fil), `authorIsBot` et `webhook` |
| `messageUpdate`, `messageDelete` | le message ; `channelId`, `messageId` |
| `reactionAdd`, `reactionRemove` | sur tes messages : `messageId`, `userId`, `emoji` |
| `pollVoteAdd`, `pollVoteRemove` | sur tes sondages : `messageId`, `userId`, `choice`, `label` |
| `memberJoin`, `memberLeave`, `memberUpdate` | `serverId`, `member` (ou `userId`) ; `before` pour un changement |
| `userUpdate` | `userId`, `displayName`, `status` |
| `channelCreate`, `channelUpdate`, `channelDelete` | `serverId`, `channel` ; `before` |
| `roleCreate`, `roleUpdate`, `roleDelete` | `serverId`, `role` ; `before` |
| `voiceJoin`, `voiceUpdate`, `voiceLeave` | `channelId`, `userId`, `state` (si le vocal lui est permis) |
| `audioEnd` | `id` (celui que `play` a rendu), `channelId`, `finished` (faux si le morceau a été arrêté ou remplacé) |
| `timer` | `id`, `data`, `at` |
| `typing` | `channelId`, `userId` (en privé ou dans un salon ouvert au bot) |
| `eventCreate`, `eventUpdate`, `eventDelete` | `serverId`, `event` ; `before` |
| `eventJoin`, `eventQuit` | `serverId`, `eventId`, `userId` |
| `serverJoin`, `serverLeave`, `serverUpdate` | le serveur |
| `threadUpdate`, `threadDelete` | le fil ; `threadId`, `channelId` |
| `messagePin`, `messageUnpin` | `channelId`, `messageId` (messages récents) |
| `attachment` | un fichier est arrivé en entier : `attachmentId` |
| `connection` | `state` |
| `error` | une erreur dans ton code ou une demande refusée |

`bot.servers` (dictionnaire par identifiant) reste à jour : `channels`, `members`, `roles`, `emojis`…

## Toutes les méthodes

Raccourcis : `bot.send(salon, m)`, `bot.edit(salon, message, m)`, `bot.remove(salon, message)`, `bot.react(salon, message, "👍")`, `bot.direct(personne, m)`, `bot.addRole(serveur, personne, rôle)`, `bot.removeRole(…)`, `bot.removeMany(salon, [messages])`. En Python : `add_role`, `remove_role`, `remove_many`.

Tout le reste passe par `bot.call("méthode", { … })`, ou `await bot.call("méthode", clé=valeur)` :

| Méthode | Paramètres |
|---|---|
| `getMe`, `listServers` | |
| `setProfile` | `displayName`, `bio`, `avatarPath` |
| `setStatus`, `setActivity` | `status` (`online`, `idle`, `dnd`) ; `customStatus: { text, emoji }` |
| `getUser`, `openDm` | `userId` |
| `listMessages`, `listPins` | `channelId`, `limit` (seulement ce que le bot a reçu) |
| `getMessage` | `channelId`, `messageId` (de même) |
| `saveImage` | `id`, `path` : écrit un avatar, une icône, un emoji ou un autocollant (`avatar.id`, `image.id`) |
| `searchMessages` | `text`, `scope: { channelId }` ou `{ serverId }`, `fromUserId`, `before` (de même) |
| `deleteMessage`, `pinMessage`, `unpinMessage` | `channelId`, `messageId` |
| `deleteMessages` | `channelId`, `messageIds` (100 au plus) |
| `addReaction`, `removeReaction` | `channelId`, `messageId`, `emoji: { name, unicode }` ; `userId` pour retirer celle d'un autre |
| `clearReactions` | `channelId`, `messageId`, `emoji` (absent : toutes) |
| `sendPoll`, `closePoll` | `channelId`, `question`, `options`, `multi`, `durationHours` ; `messageId` |
| `sendSticker` | `channelId`, `stickerId`, `fromServerId` |
| `typing` | `channelId` |
| `saveAttachment` | `attachmentId`, `path` : attend que le fichier soit arrivé, puis l'écrit |
| `createThread`, `updateThread`, `listThreads`, `deleteThread` | `channelId`, `messageId`, `name` ; `threadId`, `name`, `archived` ; `channelId` |
| `createForumPost` | `channelId`, `title`, `content`, `filePaths`, `tags` |
| `createChannel`, `updateChannel`, `deleteChannel`, `moveChannel` | `serverId`, `name`, `kind` (`text`, `voice`), `categoryId`, `private` ; `channelId`, `name`, `topic`, `slowmodeSeconds`, `userLimit` ; `channelId` ; `channelId`, `categoryId`, `position` |
| `createCategory`, `updateCategory`, `deleteCategory`, `moveCategory` | `serverId`, `name` ; `categoryId`… |
| `createRole`, `updateRole`, `deleteRole`, `reorderRoles` | `serverId`, `roleId`, `name`, `color`, `permissions`… ; `roleIds` |
| `setMemberRoles` | `serverId`, `userId`, `roleIds` (la liste complète) |
| `setNickname` | `serverId`, `userId`, `nickname` |
| `timeoutMember` | `serverId`, `userId`, `seconds` (`null` : lever) |
| `kickMember`, `banMember`, `unbanMember`, `listBans` | `serverId`, `userId`, `reason` |
| `listAuditLog` | `serverId`, `userId`, `action`, `before`, `limit` |
| `addEmoji`, `renameEmoji`, `deleteEmoji` | `serverId`, `name`, `path` ; `emojiId` |
| `addSticker` | `serverId`, `name`, `path` |
| `addSound`, `deleteSound` | `serverId`, `name`, `path`, `emoji`, `volume` ; `soundId` |
| `play`, `playVideo`, `audio` | `channelId`, `path`, `volume`, `height` ; `action` (`pause`, `resume`, `stop`, `state`) |
| `joinVoice`, `leaveVoice`, `getVoiceStates` | `channelId` |
| `muteMember`, `disconnectMember`, `moveMember` | `channelId`, `userId`, `muted` ; `toChannelId` |
| `createEvent`, `updateEvent`, `deleteEvent`, `joinEvent` | `serverId`, `eventId`, `name`, `text`, `channelId`, `place`, `startsAt`, `endsAt` ; `going` |
| `playSound` | `soundId` : un son du serveur, une fois en vocal |
| `store` | `key`, `value` (absente : lire ; `null` : effacer ; clé vide : la liste) |
| `setTimer`, `deleteTimer`, `listTimers` | `id`, `at` ou `inMs` ou `everyMs`, `data` |
| `join`, `leaveServer` | `code` ; `serverId` |
| `addRelay` | `ticket` |

Une demande refusée lève une erreur (`DeclinedError`) dont le texte dit pourquoi, en français.

## Droits

La personne qui ajoute le bot coche ses droits. Ils sont dans un rôle à son nom, modifiable comme un autre.

**Aucun bot ne peut être ajouté avec** : administrateur, gérer le serveur, inviter. Il ne peut pas non plus écouter un salon vocal, ni créer de webhook. Les limites : dix demandes d'un coup par personne puis deux par seconde, cinq expulsions ou bannissements en dix minutes, dix bots par serveur.

La limite d'expulsions est tenue par `declined-bot` : elle protège d'un programme qui déraille, pas d'un hébergeur malveillant qui modifierait `declined-bot`. Ne coche « Expulser » et « Bannir » que pour un bot tenu par quelqu'un de confiance.

`moveMember` demande à l'appli de la personne de changer de salon : une version d'avant la 1.3.0 ne bouge pas.

**Chacun peut vérifier ce qu'un bot a reçu de lui** : clic droit sur le bot, *Ce qu'il a reçu de toi*. La liste est tenue par l'appareil de la personne, pas par le bot.

## Faire tourner le bot tout le temps

Le bot marche tant que ton programme tourne. Pour qu'il soit toujours là, lance-le sur une machine qui reste allumée.

**Linux (systemd)** — `~/.config/systemd/user/mon-bot.service`

```ini
[Unit]
Description=Mon bot Declined
[Service]
WorkingDirectory=%h/mon-bot
ExecStart=/usr/bin/node bot.js
Restart=on-failure
NoNewPrivileges=yes
[Install]
WantedBy=default.target
```

`systemctl --user enable --now mon-bot`, puis `loginctl enable-linger` pour qu'il démarre sans que tu ouvres de session.

**Aucun port n'est à ouvrir.** Le bot se connecte lui-même aux membres. S'il est derrière une box et que des membres n'ont pas de relais, donne-lui le tien : option `relay` du kit, avec une ligne d'appairage ([héberger un relais](RELAY.md)).

Le coffre du bot s'ouvre avec une clé rangée à côté (`cle-du-coffre`). Pour ne pas la laisser sur le disque, donne-la par la variable d'environnement `DECLINED_BOT_PASSWORD` **avant le premier lancement**.

## Un autre langage

Les kits ne font que lancer `declined-bot run --dossier D --nom N` et lui parler, une ligne JSON à la fois :

```
→ {"id":1,"method":"setCommands","params":{"commands":[{"name":"ping","description":"Répond pong"}]}}
← {"id":1,"result":null}
← {"event":"interaction","data":{"id":"…","type":"command","command":"ping","userId":"…","channelId":"…","options":{}}}
→ {"id":2,"method":"sendMessage","params":{"channelId":"…","interactionId":"…","content":"pong"}}
```

Le premier événement est toujours `ready`. Le journal sort sur la sortie d'erreur. Le bot s'arrête quand tu fermes son entrée. Réponse à la personne seule : `respond`, avec `interactionId` et `answer` : `{ "type": "message" | "form" | "choices" | "wait" | "done" | "delete" | "error", … }`. Les kits font moins de 500 lignes : lis-les comme modèle.

## Ce qui change par rapport à Discord

| | Discord | Declined |
|---|---|---|
| Commandes `/`, clic droit, sous-commandes, suggestions | oui | oui |
| Boutons, menus, formulaires, encarts, mises en page | oui | oui |
| Réponses privées, avec fichiers | oui | oui |
| Sondages, événements, fils, forums, rôles, salons, modération, emojis, sons | oui | oui |
| Réserver une commande à des rôles ou des salons | oui | oui |
| Délai entre deux usages, mémoire, minuteries qui survivent à un arrêt | à programmer soi-même | fournis |
| Voir ce que le bot a reçu de soi | non | oui |
| Jouer du son en vocal | oui | oui |
| Diffuser une vidéo en vocal | non | oui |
| Écouter le vocal | oui | **non, volontairement** |
| Lire tous les messages | sur autorisation de Discord | salon par salon, sur décision d'un administrateur, avec un bandeau |
| Administrateur, inviter, gérer le serveur | oui | **non, volontairement** |
| Boutique, abonnements, activités, connexion à un site avec son compte | oui | non |
| Hébergement | chez toi | chez toi |

- **Pas de jeton, pas de portail de développeur** : le bot a ses propres clés, dans son dossier.
- **Un bot écrit pour Discord ne marche pas tel quel** : il parle aux serveurs de Discord. S'il est en Python avec discord.py, [un pont](PONT-DISCORD.md) le fait tourner ici, avec des limites. Sinon la logique se reprend bien, les noms se ressemblent.
- **Un ami resté dans une version d'avant la 1.3.0** envoie encore tous ses messages aux bots de ses serveurs, et sa clé d'appel à un bot en vocal. `declined-bot` les jette sans les montrer à ton programme, mais un programme modifié pourrait s'en servir. Demande à tout le monde de se mettre à jour.
- « Untel a utilisé /commande », au-dessus d'une réponse, est écrit par le bot : c'est lui qui le dit.
