# Faire tourner un bot Discord sur Declined

`kits/python/pont_discord.py` fait tourner un bot écrit avec **discord.py 2.7** sur Declined, sans le réécrire. La vraie bibliothèque reste en place ; seul son réseau est remplacé par `declined-bot`. **Rien n'est envoyé à Discord**, et le jeton n'est pas lu.

Pour un bot neuf, prends plutôt le kit ([BOTS.md](BOTS.md)) : il est plus simple et montre tout ce que Declined sait faire.

## Usage

```python
import pont_discord
pont_discord.installer(dir="mon-bot", name="Mon bot", join=LIGNE)   # avant de lancer le bot ; join : la première fois
bot.run("declined")
```

À côté du bot : `pont_discord.py`, `declined.py` et le programme `declined-bot`. Il faut Python 3.10 ou plus et `pip install discord.py`. Exemple complet : [`discord_bot.py`](../kits/python/exemples/discord_bot.py).

En ajoutant le bot, coche ses droits, les salons qu'il lit, « Les salons qu'il crée lui-même » s'il ouvre des tickets, et le vocal s'il s'en sert.

## Ce qui a été essayé avec de vrais comptes

| Marche | Marche autrement |
|---|---|
| Commandes `/`, groupes, options, suggestions, clic droit, droits par défaut, `tree.sync()` | Les commandes d'un serveur et les commandes globales forment une seule liste |
| Vues, boutons, menus, emojis du serveur, `custom_id` gardé après un redémarrage, mises en page v2 | Un bouton vers discord.com disparaît |
| Formulaires (texte, personne, fichier) | Libellé de 45 caractères au plus |
| Réponse, réponse différée, privée, suivi, modification | |
| Messages, réponses, encarts, fichiers, épingles, réactions, sondages (clôture comprise), suppression groupée | Les images d'un encart sont jointes au message : le bot les télécharge. Les petites icônes d'auteur et de bas d'encart disparaissent |
| Modifier un message, remplacer ou retirer ses fichiers | |
| Historique (`history`, `fetch_message`) | Seulement ce que le bot a reçu |
| Membres, rôles, pseudos, exclusion, expulsion, bannissement | Cinq expulsions ou bannissements en dix minutes ; `bulk_ban` s'arrête là |
| Salons, forums, étiquettes, exceptions de droits | Declined n'a pas d'exceptions de catégorie : le pont les retient et les pose sur les salons |
| Fils : créer, renommer, archiver, supprimer | Tout le salon les voit |
| Évènements programmés, et qui y participe | Ils commencent et finissent à l'heure dite, pas à la main ; pas d'image |
| Journal des actions, et `on_audit_log_entry_create` | Lu juste après chaque changement, et toutes les dix secondes |
| Vocal : entrer, jouer une source PCM, pause, déplacer quelqu'un | Le son est préparé en entier avant de partir (une heure au plus) : pas de flux en direct |
| Message privé, arrivées, départs | |

## Ce qui n'existe pas

Ces appels lèvent `discord.Forbidden`, avec une phrase en français : invitations, réglages du serveur, webhooks, fils privés, AutoMod de Discord, rendre sourd en vocal, transférer un message, et toute requête que le pont ne connaît pas. `AutoShardedBot` est refusé : utilise `Bot`. Un bot n'est jamais administrateur, et n'entend jamais le vocal.

- **L'âge d'un compte n'existe pas** sur Declined : `created_at` d'une personne est une date fixe de 2020, sans signification. Désactive toute règle « compte trop récent ».
- Un message n'arrive que s'il est adressé au bot, ou écrit dans un salon qu'on lui a ouvert.

Écrit mais pas essayé : autocollants et sons du serveur, statut du bot, reconnexion après un arrêt brutal de `declined-bot`, recherche de membres, commandes d'un seul serveur.

## Comment ça marche

Discord désigne tout par un nombre, Declined par un texte. Le pont garde la correspondance dans la mémoire chiffrée du bot (clés `pont:`) : tout ce qui est serveur, personne, salon ou rôle, et les 60 000 derniers messages.
