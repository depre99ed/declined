# Webhooks

Un webhook laisse un logiciel poster dans un salon, un message privé ou un groupe : des clips, une alerte, le résultat d'un script. Il a son nom et sa photo. L'adresse a la **même forme que celle de Discord** : beaucoup d'outils faits pour Discord marchent en changeant l'adresse, s'ils acceptent une adresse qui n'est pas `discord.com`.

Pour répondre à des commandes ou afficher des boutons, il faut un [bot](BOTS.md).

## Créer un webhook

- **Dans un serveur** : *Paramètres du serveur → Webhooks → Nouveau webhook* (droit « Gérer le serveur »).
- **Dans un message privé ou un groupe** : l'icône de lien en haut de la conversation, ou clic droit dessus.

Puis *Copier l'adresse*, et colle-la dans ton logiciel :

```
http://127.0.0.1:47321/api/webhooks/w0123…/JETON
```

**L'adresse ne marche que sur le PC où le webhook a été créé, Declined ouvert et déverrouillé.** Rien n'est exposé sur Internet. Traite-la comme un mot de passe : un programme de ce PC qui la connaît peut poster. Si elle a fuité, *Changer l'adresse*.

## Depuis un autre PC, ou depuis un site comme GitHub

Il faut une **passerelle** : le programme [`declined-bot`](https://github.com/depre99ed/declined/releases), laissé allumé quelque part. Elle porte le webhook à ta place, même quand ton PC est éteint.

1. *Paramètres du serveur → Bots → Ajouter un bot*, coche « Joindre des fichiers », copie la ligne.
2. Lance-la sur la machine choisie :

```
declined-bot webhooks --dossier passerelle --rejoindre LA_LIGNE
```

3. *Paramètres du serveur → Webhooks → Nouveau webhook*, et choisis-la dans « Porté par ». *Copier l'adresse* la demande à la passerelle, par un échange chiffré.

**Pour un autre PC**, lance la passerelle sur cet autre PC : l'adresse `http://127.0.0.1:47321/…` marche pour les logiciels de ce PC-là, le message part chiffré, et aucun port n'est à ouvrir.

**Pour un service en ligne**, il lui faut une adresse publique en HTTPS. La passerelle n'écoute que sur sa propre machine : c'est un tunnel ou un serveur web qui amène l'adresse jusqu'à elle. Avec [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/), par exemple, dirige `hooks.exemple.fr` vers `http://127.0.0.1:47321`, puis :

```
declined-bot webhooks --dossier passerelle --adresse https://hooks.exemple.fr
```

- **GitHub** : dans le dépôt, *Settings → Webhooks*, colle l'adresse **avec `/github` à la fin**, type `application/json`. Commits, tickets, demandes, versions, étoiles et échecs de vérification deviennent un encart.
- **Un outil fait pour Slack** : ajoute `/slack` à la fin.
- **Les autres** : la même forme que Discord, ci-dessous.

> Ce qui passe par une adresse publique est lisible par le service qui l'envoie, par le tunnel et par la personne qui fait tourner la passerelle. À partir d'elle, c'est chiffré comme tout le reste. Avec un tunnel, le site qui poste ne voit pas l'adresse IP de la passerelle ; avec un port ouvert chez toi, si.

## Envoyer

```bash
curl -H "Content-Type: application/json" -d '{"content":"Sauvegarde terminée"}' "$ADRESSE"
curl -F 'payload_json={"content":"Quel clip","username":"Rewind"}' -F 'files[0]=@clip.mp4' "$ADRESSE?wait=true"
```

```python
import json, urllib.request
req = urllib.request.Request(ADRESSE, json.dumps({"content": "Bonjour"}).encode(), {"Content-Type": "application/json"})
urllib.request.urlopen(req)
```

| Champ | |
|---|---|
| `content` | 4 000 caractères au plus |
| `username` | un autre nom, pour ce message |
| `embeds` | jusqu'à 10 encarts, forme de Discord : `title`, `url`, `description`, `color` (nombre), `author`, `fields`, `footer`, `image` et `thumbnail` en `attachment://` |
| `allowed_mentions` | `{"parse":[]}` pour ne prévenir personne |
| `files[0]`… | en `multipart/form-data`, 10 fichiers, 2 Gio en tout |

Paramètres : `?wait=true` rend le message créé ; `?thread_id=` poste dans un fil du salon.

Modifier ou supprimer **un message de ce webhook** : `PATCH` et `DELETE` sur `ADRESSE/messages/IDENTIFIANT`. `GET` sur l'adresse rend son nom et son salon.

| Réponse | Sens |
|---|---|
| 204, ou 200 avec `wait` | envoyé |
| 400 | message vide, trop long ou mal écrit ; `message` dit pourquoi |
| 403 | tu ne peux plus écrire dans ce salon, ou la demande vient d'une page web |
| 404 | adresse fausse, ou webhook supprimé |
| 413 | trop lourd |
| 429 | trop vite : cinq messages, puis un toutes les 0,4 s ; `retry_after` en secondes |
| 503 | Declined est verrouillé, ou le mode fantôme est actif |

## Différences avec Discord

- `avatar_url` et les images désignées par une adresse web sont **ignorées** : les charger montrerait l'adresse IP. La photo se règle dans Declined.
- `@everyone` ne prévient personne, sauf si le webhook a été réglé pour.
- Un message de webhook part **de ton compte** (ou de celui de la passerelle), signé et chiffré comme les tiens. Il porte l'étiquette « Webhook », et chacun peut voir qui le porte. Il ne peut jamais faire plus que toi : si tu perds l'accès au salon, il s'arrête.
- Le lien ne permet ni de renommer ni de supprimer le webhook : cela se fait dans l'appli.

## Reconnaître une adresse de Declined

Pour un logiciel qui veut accepter les deux : l'identifiant d'un webhook Declined est `w` suivi de 32 chiffres hexadécimaux ; celui de Discord n'a que des chiffres. Vers Declined, inutile de compresser à 10 Mo.
