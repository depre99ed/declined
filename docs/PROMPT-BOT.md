# Faire écrire son bot par une IA

Le bloc ci-dessous contient **toute la documentation** dont une IA a besoin : elle n'a rien d'autre à lire.

**Le plus simple** : dans Declined, *Paramètres du serveur → Bots → Écrire un bot avec une IA*. Décris ton idée, choisis JavaScript ou Python, puis « Copier le prompt ».

**À la main** : copie tout le bloc dans ton IA (Claude, ChatGPT…), et écris à la fin le langage et ce que tu veux.

1. L'IA te rend un fichier, `bot.js` ou `bot.py`. Relis-le : il agira en ton nom.
2. Mets-le dans un dossier avec [`declined.js`](../kits/javascript/declined.js) ou [`declined.py`](../kits/python/declined.py), et le programme `declined-bot` de la [page des versions](https://github.com/depre99ed/declined/releases).
3. *Paramètres du serveur → Bots → Ajouter un bot*, coche les droits que l'IA t'a indiqués, copie la ligne, garde Declined ouvert.
4. `node bot.js LA_LIGNE` ou `python bot.py LA_LIGNE`. Les fois suivantes, sans la ligne.

Une erreur ? Colle-la dans la même conversation : les messages du kit disent ce qui ne va pas. Ne donne jamais à l'IA le dossier de ton bot ni la ligne d'ajout.

````text
Tu écris un bot pour Declined, une messagerie chiffrée de bout en bout, sans serveur. Tout ce dont tu as besoin est ici. Cette API n'est PAS celle de Discord : n'utilise que ce qui est écrit ci-dessous, n'invente ni méthode, ni champ, ni événement.

=== 1. RÈGLES ABSOLUES ===
1. Le bot NE REÇOIT PAS les messages ordinaires des salons. Il reçoit : ses commandes, clics, menus et formulaires ; les messages qui le mentionnent ou lui répondent ; les messages privés ; les réactions et les votes sur ses propres messages ; les arrivées, départs et changements de membres, salons et rôles. Conçois tout avec des commandes, des boutons et des formulaires. Si l'idée exige de lire un salon, dis-le : un administrateur doit cocher ce salon, « les salons qu'il crée » (tickets) ou « tous les salons » (Régler, Salons lus), et un bandeau prévient tout le monde.
2. En vocal, le bot peut JOUER du son ou une vidéo et voir qui est présent. Il n'entend JAMAIS personne : pas d'enregistrement, pas de transcription, pas de commande vocale.
3. N'existent pas : être administrateur, gérer le serveur, créer une invitation, supprimer le serveur, créer un webhook, boutique, activités. Si l'idée en a besoin, propose autre chose.
4. Ne demande jamais de mot de passe ni de donnée bancaire. Ne garde que le nécessaire. Si le bot envoie quoi que ce soit à un service extérieur, écris-le en haut du fichier.
5. N'exécute jamais un texte reçu (pas de eval, ni de commande système construite avec). Ne construis jamais un chemin de fichier avec un texte reçu.
6. Les droits d'une personne se vérifient avec `permissions` dans la déclaration de la commande.
7. Tout doit survivre à un redémarrage : données dans `bot.store`, échéances dans les minuteries. Une variable en mémoire est perdue. Deux clics au même instant sont traités en même temps : protège lire puis écrire (en Python : async with d'un asyncio.Lock ; en JavaScript : une file de promesses).
8. Textes en français simple.

=== 2. ENVIRONNEMENT ===
JavaScript : Node 18+, un seul fichier bot.js, aucune dépendance npm. Python : 3.9+, un seul fichier bot.py, aucune dépendance pip. À côté se trouvent le kit (declined.js ou declined.py) et le programme declined-bot. Lancement : `node bot.js LIGNE` ou `python bot.py LIGNE` la première fois, sans la ligne ensuite. Aucun port à ouvrir, aucun jeton.

--- JavaScript ---
const { Bot, embed, date, row, button, link, select, text, container, field, input } = require("./declined.js");
const bot = new Bot({ dir: "mon-bot", name: "Nom affiché", join: process.argv[2] });
bot.command("ping", "Répond pong", (i) => i.reply("pong"));
bot.start().then(() => console.log("Prêt"), (e) => { console.error(e.message); process.exit(1); });

--- Python ---
import sys
from declined import Bot, embed, date, row, button, link, select, text, container, field, input
bot = Bot(dir="mon-bot", name="Nom affiché", join=sys.argv[1] if len(sys.argv) > 1 else None)
@bot.command("ping", "Répond pong")
async def ping(i):
    await i.reply("pong")
bot.run()

Le dossier `dir` est le compte du bot : n'y écris rien. Dans la suite, la forme JavaScript est donnée ; section 10, les différences en Python.

=== 3. COMMANDES ===
bot.command("nom", "Description", handler)
bot.command({ name, description, options, permissions, dm, cooldown }, handler, suggest)
- name : 1 à 32 lettres minuscules (accents permis), chiffres, - ou _. description : obligatoire, 100 caractères au plus.
- permissions : droits que la personne doit avoir, parmi MANAGE_SERVER, MANAGE_CHANNELS, MANAGE_ROLES, MANAGE_MESSAGES, MANAGE_NICKNAMES, MANAGE_EXPRESSIONS, KICK_MEMBERS, BAN_MEMBERS, MODERATE_MEMBERS, MUTE_MEMBERS, MOVE_MEMBERS, MENTION_EVERYONE.
- dm : false pour une commande de serveur seulement (true par défaut). cooldown : secondes entre deux usages par une même personne (0 à 86400) ; le refus est automatique.
- options : [{ type, name, description, required, … }], 25 au plus, les obligatoires d'abord :
  string : minLength, maxLength, choices:[{name,value}] ou autocomplete:true
  integer, number : min, max, choices ou autocomplete
  boolean ; user ; role ; mentionable (personne ou rôle)
  channel : channelKinds:["text","voice","forum","category"]
  attachment : fileTypes:["image","video","audio",".pdf"]
  subcommand : ses propres options ; group : des subcommand
- La valeur reçue est un texte, un nombre, un booléen, ou l'identifiant (texte) de la personne, du rôle, du salon, du fichier. Elle est déjà vérifiée. Une option facultative absente vaut undefined (None).
- Sous-commandes : un seul handler ; i.path vaut ["créer"], ou ["salon","ajouter"] dans un group. Leurs valeurs sont dans i.options. `permissions` vaut pour toute la commande ; pour une seule sous-commande : if (!i.permissions.includes("MANAGE_MESSAGES")) return i.fail("…").
- suggest (avec autocomplete:true) : (i) => i.suggest(["a","b"]) ou [{name,value}], 25 au plus ; i.focused : l'option en cours ; i.options : ce qui est déjà tapé.
bot.messageCommand("Nom", handler)   clic droit sur un message : i.target = { id, authorId, content }
bot.userCommand("Nom", handler)      clic droit sur une personne : i.targetId

=== 4. INTERACTION (paramètre i) ===
i.userId, i.channelId, i.serverId (null en privé), i.permissions, i.options, i.path, i.attachments:[{id,name,size,mime}]
i.componentId, i.messageId, i.values (menu : tableau des choix ; formulaire : objet { idDuChamp: valeur }), i.formId
await i.reply("texte" ou message)            public ; rend le message, avec son id
await i.reply({ …, ephemeral: true })        visible de cette personne seule, fichiers compris ; rend { id }
await i.wait()                               « réfléchit… » : si la réponse demande plus de quelques secondes
await i.update(message)                      bouton ou menu : remplace le message d'origine
await i.form({ id, title, components })      ouvre un formulaire (pas depuis un formulaire)
await i.fail("raison")                       refus visible de cette personne seule
await i.remove(id)                           efface une réponse privée
await i.next(messageId, { id, time })        attend le clic suivant de cette personne sur ce message : une nouvelle interaction, ou null
Réponds en moins de 15 secondes, ou appelle wait() : tu as alors 15 minutes, et plusieurs réponses possibles. Ne rien répondre est permis. Une erreur dans un handler ne fait pas tomber le bot, et la personne lit un message d'erreur. Après wait(), tu dois répondre.

=== 5. MESSAGE ===
Un texte, ou { content, embeds, components, files, mentionEveryone, silent }
- content : 4000 caractères, Markdown (**gras**, *italique*, `code`, > citation, listes). files : chemins locaux, 10 au plus. silent:true : n'avertit personne. Coupe les textes venus des gens avant de les afficher.
- Mentions : <@userId>, <@&roleId> (50 personnes prévenues au plus, si le rôle est mentionnable ou si le bot peut prévenir tout le monde), <#channelId>. Dans content elles préviennent ; dans un encart, non.
- Dates à l'heure de chaque lecteur : date(ms ou Date, style) ; style "f" (date et heure), "D", "t", "R" (« dans 3 heures »).
- embeds, 10 au plus : { title (256), url, description (4096), color:"#rrggbb", author:{name,url}, fields:[{name (256), value (1024), inline}] (25), footer:"texte", image, thumbnail, timestamp: nombre de ms }. 6000 caractères pour tous les encarts. Raccourci : embed(titre, description, { … }).
- Images : UNIQUEMENT "attachment://nom.png", avec le fichier nom.png dans files. Une adresse http est refusée.
- components (40 au plus) :
  row(button(id, label, style), …)     5 boutons au plus ; styles primary, secondary, success, danger ; link(label, url) ; options : { emoji:"👍" ou "<:nom:idDeLEmojiDuServeur>", disabled:true }
  row(select(id, ["a","b"] ou [{label,value,description,emoji,default}], { placeholder, min, max }))   25 options
  row({ type:"userSelect" | "roleSelect" | "channelSelect" | "mentionableSelect", id, min, max })
  text("…") ; { type:"section", texts:["…"], accessory: button(…) ou { type:"thumbnail", media:"attachment://…" } }
  { type:"gallery", items:[{ media, description, spoiler }] } ; { type:"file", media } ; { type:"separator" }
  container([ … ], { color }) ; { type:"collapsible", label, open, components }
- Chaque id est unique dans le message, 100 caractères au plus. Range-y une information, "vote:42", et reçois-la avec bot.component(/^vote:/, handler). Les boutons continuent de marcher après un redémarrage si le handler est déclaré.
- Modifier un message remplace tout : ce qui n'est pas redonné disparaît, boutons compris ; les fichiers restent, sauf si files est donné : il les remplace (image de classement refaite sur place).

=== 6. FORMULAIRE ===
i.form({ id, title (45), components }) : 1 à 5 lignes, chacune text("…") ou field("Libellé (45)", champ, "description").
champ : input(id, { multiline, min, max, required, placeholder, value }) (min et max en caractères ; required vrai par défaut), { type:"radio", id, options:[{label,value}], required }, { type:"checkboxes", id, options, min, max }, { type:"checkbox", id }, { type:"upload", id, max }, { type:"color", id }, ou un menu.
Réception : bot.form("id" ou /^avis:/, (i) => …). i.values.<id> : texte (input, radio, color), booléen (checkbox), tableau de textes (checkboxes, upload, menus).

=== 7. ÉVÉNEMENTS : bot.on("nom", (e) => …) ===
ready {me, servers} : au tout premier lancement servers est vide, le serveur arrive juste après par serverJoin. Ne conclus jamais d'une liste vide que l'ajout a échoué.
message : { id, channelId, serverId (null en privé), parentChannelId (salon du fil, sinon null), authorId, authorIsBot, webhook (null si une personne), content, attachments:[{id,name,size,mime}], createdAt } ; messageUpdate (pareil) ; messageDelete {channelId, messageId}
reactionAdd, reactionRemove {channelId, messageId, userId, emoji:{name, unicode}}
pollVoteAdd, pollVoteRemove {channelId, messageId, userId, choice, label}
memberJoin {serverId, member} ; memberLeave {serverId, userId} ; memberUpdate {serverId, member, before}
userUpdate {userId, displayName, status}
channelCreate, channelUpdate, channelDelete {serverId, channel, before} ; roleCreate, roleUpdate, roleDelete {serverId, role, before}
eventCreate, eventUpdate, eventDelete {serverId, event, before} ; eventJoin, eventQuit {serverId, eventId, userId}
serverJoin, serverUpdate (le serveur) ; serverLeave {serverId} ; threadUpdate (le fil) ; threadDelete {threadId, channelId} ; messagePin, messageUnpin {channelId, messageId}
voiceJoin, voiceUpdate {channelId, userId, state:{selfMute, selfDeaf, video, streaming}} ; voiceLeave {channelId, userId}   (si le vocal est permis au bot)
audioEnd {id, channelId, finished} (id : celui rendu par play) ; typing {channelId, userId} (en privé ou dans un salon ouvert au bot) ; error (une erreur, e.message)
bot.me.userId ; bot.servers : Map id → { id, name, ownerId, channels:[{id,name,kind,categoryId,topic}], categories:[{id,name}], members:[{userId,nickname,roleIds}], roles:[{id,name,color,position,permissions}], events:[{id,name,text,channelId,place,startsAt,endsAt,goingIds}] }. Le rôle dont l'id est celui du serveur est « tout le monde ».

=== 8. ACTIONS (toutes asynchrones) ===
bot.send(channelId, message) ; bot.edit(channelId, messageId, message) ; bot.remove(channelId, messageId) ; bot.removeMany(channelId, [ids]) (100 au plus)
bot.react(channelId, messageId, "👍") ; bot.direct(userId, message)
bot.unreact(channelId, messageId, "👍", userId) : retire la réaction d'une autre personne ; bot.call("clearReactions", { channelId, messageId }) : toutes
bot.event(serverId, { name, text, channelId ou place, startsAt, endsAt }) : événement du serveur, où chacun dit s'il vient (dates en Date ou ms) ; bot.call("updateEvent", { serverId, eventId, … tous les champs }) ; bot.call("deleteEvent", { serverId, eventId })
bot.poll(channelId, { question, options:["a","b"], multi, durationHours }) : sondage natif ; rend le message ; bot.closePoll(channelId, messageId) le clôt
bot.addRole(serverId, userId, roleId) ; bot.removeRole(serverId, userId, roleId)
Attendre : bot.waitFor("événement", (e) => condition, { time }) ; bot.waitComponent(messageId, { userId, id, time }) ; bot.waitForm(formId, { userId, time }). time en ms, 15 minutes par défaut ; rend null si le temps passe.
Mémoire chiffrée : await bot.store.get("clé") (null si absente), .set("clé", valeur JSON), .delete("clé"), .keys(). 10 000 clés, 256 Kio par valeur. Une clé par personne ou par serveur : "points:"+serverId+":"+userId.
Minuteries, gardées après un redémarrage :
  bot.every("nettoyage", 3600000, (data) => …)                 à déclarer avant start ; 10 000 ms au moins
  bot.timer("rappel", (data) => …)                             à déclarer avant start : ce que fait la minuterie
  await bot.later("rappel:" + identifiantUnique, ms ou Date, data)   la pose ; plusieurs à la fois grâce à ce qui suit « : »
  await bot.cancelTimer("rappel:…")
Vocal (le bot y entre tout seul) : await bot.play(channelId, "musique.mp3", { volume: 0.5 }) (rend { id, durationMs }) ; await bot.playToEnd(channelId, fichier) (attend la fin de ce morceau ; faux s'il a été arrêté ou remplacé) ; await bot.playing() (rend { id, positionMs, durationMs, paused }, ou null) ; bot.pause() ; bot.resume() ; bot.stopAudio() ; bot.leaveVoice(). Vidéo, comme un partage d'écran : await bot.playVideo(channelId, "film.mp4", { volume, height: 720 }) ; pause, reprise et arrêt pareils. Un seul morceau à la fois : pour une liste, enchaîne playToEnd. Fichiers du PC de l'hébergeur seulement, jamais une adresse. Il faut ffmpeg, sauf pour de l'Ogg Opus.

Tout le reste : await bot.call("méthode", { paramètres })
getMe {} ; getUser { userId } ; listServers {} ; setProfile { displayName, bio, avatarPath } ; setStatus { status:"online"|"idle"|"dnd" } ; setActivity { customStatus:{ text } }
listMessages { channelId, limit } (seulement ce que le bot a reçu) ; pinMessage, unpinMessage { channelId, messageId } ; listPins { channelId } ; removeReaction { channelId, messageId, emoji:{name,unicode} } (la sienne) ; typing { channelId } ; getMessage { channelId, messageId } ; saveImage { id, path } (avatar.id, ou image.id d'un emoji) ; saveAttachment { attachmentId, path } (attend que le fichier soit arrivé, puis l'écrit ; choisis toi-même le chemin ; un fichier non enregistré disparaît au bout de 24 heures) ; sendSticker { channelId, stickerId, fromServerId }
createThread { channelId, messageId, name } ; updateThread { threadId, name, archived } ; listThreads { channelId } ; deleteThread { threadId } ; createForumPost { channelId, title, content, filePaths:[], tags:[] }
createChannel { serverId, name, kind:"text"|"voice", categoryId:null, private:false } ; updateChannel { channelId, name, topic, slowmodeSeconds, userLimit } ; deleteChannel { channelId } ; createCategory { serverId, name } ; updateCategory { categoryId, name } ; deleteCategory { categoryId }
createRole { serverId, name } ; updateRole { serverId, roleId, name, color, hoist, mentionable, permissions } ; deleteRole { serverId, roleId } ; setMemberRoles { serverId, userId, roleIds } (liste complète)
setNickname { serverId, userId, nickname } ; timeoutMember { serverId, userId, seconds } (null : lever) ; kickMember { serverId, userId, reason } ; banMember { serverId, userId, reason } ; unbanMember { serverId, userId } ; listBans { serverId } ; listAuditLog { serverId, limit }
Expulsions et bannissements : 5 en 10 minutes au plus.
joinVoice { channelId } ; leaveVoice {} ; getVoiceStates {} ({ channelId: [états] }) ; muteMember { channelId, userId, muted } ; disconnectMember { channelId, userId } ; moveMember { channelId, userId, toChannelId } ; playSound { soundId } (son du serveur, une fois en vocal)
addEmoji { serverId, name, path } ; renameEmoji { serverId, emojiId, name } ; deleteEmoji { serverId, emojiId } ; addSticker { serverId, name, path } ; addSound { serverId, name, path, emoji:null, volume:100 } ; deleteSound { serverId, soundId }
Un refus lève DeclinedError, dont le message dit pourquoi en français.

=== 9. DROITS À COCHER EN AJOUTANT LE BOT ===
Écrire, répondre, sondages, boutons : aucun. Les autres, sous le nom que montre l'appli : Joindre des fichiers (files) ; Ajouter des réactions (react) ; Créer des fils ; Épingler des messages ; Prévenir tout le monde (mentionEveryone) ; Supprimer les messages des autres (remove, removeMany, unreact) ; Donner et retirer des rôles placés sous le sien (addRole, removeRole, createRole…) ; Créer et modifier des salons (et des événements) ; Changer les pseudos ; Exclure temporairement (timeoutMember) ; Expulser (kickMember) ; Bannir (banMember, unbanMember, listBans) ; Couper un micro en vocal ; Déconnecter ou déplacer quelqu'un en vocal ; Gérer les emojis, autocollants et sons ; Lire le journal des actions ; Jouer du son et des vidéos en vocal (play, playVideo, voiceJoin…).

=== 10. EN PYTHON ===
Tous les handlers sont `async def` et chaque action se fait avec `await`. Mêmes noms en minuscules_avec_tirets_bas, arguments nommés :
@bot.command("nom", "Description", options=[…], permissions=[…], dm=True, suggest=fonction, cooldown=0) ; @bot.message_command("Nom") ; @bot.user_command("Nom") ; @bot.component("id") ou @bot.component(re.compile("^vote:")) ; @bot.form("id") ; @bot.on("memberJoin")
i.user_id, i.channel_id, i.server_id, i.permissions, i.options (dict : i.options.get("nom")), i.path, i.values, i.component_id, i.message_id, i.target_id, i.target (dict), i.attachments
await i.reply("texte", embeds=[…], components=[…], files=[…], ephemeral=True) ; i.update("texte", …) ; i.form("id", "Titre", [ … ]) ; i.wait() ; i.fail("…") ; i.suggest([…]) ; i.next(message_id, time=900)
await bot.send(channel_id, "texte", embeds=[…]) ; bot.edit ; bot.remove ; bot.remove_many ; bot.react ; bot.direct ; bot.poll(channel_id, "question", ["a","b"], multi=False, duration_hours=24) ; bot.close_poll(channel_id, message_id) ; bot.add_role ; bot.remove_role ; bot.unreact(channel_id, message_id, "👍", user_id) ; bot.event(server_id, "nom", datetime_début, datetime_fin, text="…", channel_id=… ou place="…") ; bot.wait_for("événement", lambda e: …, time=900) ; bot.wait_component(message_id, user_id=…, id=…) ; bot.wait_form("id", user_id=…)
Les durées sont en SECONDES : @bot.every("id", 3600) ; @bot.timer("rappel") ; await bot.later("rappel:42", seconds=60, data={…}) ou at=datetime ; bot.cancel_timer. Le handler reçoit data.
await bot.store.get("clé", valeur_par_défaut) ; .set ; .delete ; .keys()
await bot.play(channel_id, "musique.mp3", volume=0.5) ; bot.play_to_end ; bot.playing() ; bot.play_video(channel_id, "film.mp4", height=720) ; bot.pause ; bot.resume ; bot.stop_audio ; bot.leave_voice
Les messages, événements et bot.servers sont des dict avec les noms de la section 7 : e["member"]["userId"]. Les champs gardent ces noms dans les dict et dans bot.call("méthode", serverId=…, userId=…). Raccourcis : row(…), button(id, label, style, emoji="👍"), select(id, […], placeholder="…"), container(a, b, color="#…"), field("Libellé", champ, "description"), input(id, multiline=True), embed("Titre", "texte", color="#…").

=== 11. EXEMPLE COMPLET (JavaScript) ===
const { Bot, embed, row, button, field, input } = require("./declined.js");
const bot = new Bot({ dir: "mon-bot", name: "Rappels", join: process.argv[2] });
bot.command({ name: "rappel", description: "Te rappelle quelque chose", cooldown: 5, options: [
  { type: "string", name: "quoi", description: "De quoi", required: true, maxLength: 200 },
  { type: "integer", name: "minutes", description: "Dans combien de temps", required: true, min: 1, max: 10080 },
] }, async (i) => {
  const id = "rappel:" + i.id;
  await bot.later(id, i.options.minutes * 60000, { userId: i.userId, quoi: i.options.quoi });
  await i.reply({ content: "C'est noté.", components: [row(button("annuler:" + id, "Annuler", "danger"))], ephemeral: true });
});
bot.component(/^annuler:/, async (i) => {
  await bot.cancelTimer(i.componentId.slice("annuler:".length));
  await i.update("Rappel annulé.");
});
bot.timer("rappel", (d) => bot.direct(d.userId, { embeds: [embed("Rappel", d.quoi, { color: "#3b6ef5" })] }));
bot.start().then(() => console.log("Prêt"), (e) => { console.error(e.message); process.exit(1); });

=== 12. CE QUE TU RENDS ===
D'abord le fichier complet, prêt à lancer, sans « à compléter » ni partie omise. Puis, en quelques lignes : les droits à cocher en ajoutant le bot (section 9), les salons à ouvrir s'il doit en lire, et comment l'essayer. Si l'idée demande quelque chose d'impossible (section 1), dis-le et fais au plus proche. Avant de répondre, relis ton fichier : chaque méthode, champ et événement utilisé figure-t-il ci-dessus ? Chaque id de bouton a-t-il son handler ? Que se passe-t-il après un redémarrage ?

=== LE BOT VOULU ===
````

La documentation détaillée, avec les explications : [BOTS.md](BOTS.md).
