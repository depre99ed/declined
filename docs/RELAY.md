# Héberger ton relais Declined

Un relais est un petit programme sur une machine toujours allumée. Il fait deux choses pour toi **et tes amis** :

1. il aide vos PC à **se trouver** sur Internet ;
2. il **garde les messages** des personnes dont le PC est éteint, 14 jours au plus.

**Il ne peut rien lire** : tout arrive déjà chiffré. Et **un seul suffit pour tout le groupe** : tes amis n'installent rien de plus.

> Un ami en héberge déjà un ? Alors tu n'as rien à faire. Colle son code d'invitation dans l'appli, c'est tout.

## 1. Choisis ton mode

| | **Port sur ta box** | **Tunnel** | **Tor seulement** |
|---|---|---|---|
| Vitesse | la meilleure | bonne | lente |
| Liaisons directes entre amis | le plus souvent | surtout avec l'IPv6 | surtout avec l'IPv6 |
| À régler sur la box | deux lignes | rien | rien |
| Tes amis doivent activer Tor | non | non | **oui, tous** |
| Qui voit les adresses IP et les heures | toi seul | toi et la société du tunnel | personne |
| L'adresse IP de ta maison | visible de tes amis | cachée par le tunnel | cachée |
| **Prends-le si…** | tu peux régler ta box | tu ne peux pas, ou ton opérateur l'empêche | la discrétion passe avant tout |

Personne ne voit jamais le **contenu**, dans aucun mode. Une fois deux personnes reliées en direct, elles voient l'adresse IP l'une de l'autre, sauf avec « Cacher ton adresse IP aux autres » dans l'appli.

Tor reste possible dans les trois modes, au choix de chacun. Et tu peux **changer d'avis** : relance l'installation, rien n'est perdu.

## 2. Ce qu'il te faut

- Une machine **Linux** allumée en permanence, avec systemd : un vieux PC, un serveur loué, ou un Raspberry Pi 4 ou 5 en 64 bits. Testé sur Debian 13.
- Un compte ordinaire. **Ni administrateur, ni Docker.**
- Pour le mode « port » : l'accès aux réglages de ta box.

Un administrateur doit lancer **une seule fois** cette commande, pour que le relais tourne même quand tu n'es pas connecté :

```bash
sudo loginctl enable-linger TON_COMPTE
```

## 3. Installe

Télécharge le relais sur la [page des versions](https://github.com/depre99ed/declined/releases/latest) : `declined-relais-…-linux-x64.tar.gz`, ou `-linux-arm64` pour un Raspberry Pi. Puis, sur la machine :

```bash
tar -xzf declined-relais-*.tar.gz
cd declined-relais
./installer.sh
```

Il te demande le mode, fait le travail, puis t'affiche ce qu'il te reste à faire.

### Mode « port sur ta box »

1. **Un nom gratuit.** Va sur [duckdns.org](https://www.duckdns.org), connecte-toi, choisis un nom, par exemple `monrelais`. Tes amis le verront : évite ton vrai nom. DuckDNS retient l'adresse d'où tu le crées : fais-le depuis chez toi.
2. **Sur ta box**, cherche « redirection de ports », « NAT/PAT » ou « port forwarding », et ajoute :

   | Protocole | Port externe | Vers | Port interne |
   |---|---|---|---|
   | TCP | 443 | ta machine | 28443 |
   | UDP | 7842 | ta machine | 7842 |

   Donne aussi à ta machine une adresse fixe (« bail DHCP statique »). **Ne la mets jamais en « DMZ »** : cela ouvrirait tout.
3. **Lance `./installer.sh`** et choisis 1. Donne le nom complet (`monrelais.duckdns.org`). Il obtient le certificat gratuit et le renouvelle tout seul.

   Il propose aussi de coller ton **jeton** DuckDNS (*token*, en haut de leur page). C'est **facultatif** : il sert à suivre ton adresse Internet si ta box en change. Sans lui, tu la corriges à la main sur duckdns.org (bouton *update ip*).
4. **Vérifie depuis un téléphone en 4G/5G, Wi-Fi coupé** : ouvre `https://monrelais.duckdns.org`. La page « Iroh Relay » doit s'afficher, sans alerte.

*Le port 443 est déjà pris sur ta box ?* Choisis-en un autre : `./installer.sh --mode port --port-box 8444`, et redirige TCP 8444 vers 28443. Dans ce cas, le jeton DuckDNS est obligatoire : sans lui, le certificat se vérifie par le port 443.

*Tu as déjà ton propre nom de domaine ?* Fais-le mener à ta box, puis `./installer.sh --mode port --domaine relais.exemple.fr` : le certificat est automatique aussi. Pour fournir le tien : ajoute `--certificat chaine.pem --cle cle.pem`, et renouvelle-le toi-même.

### Mode « tunnel »

N'importe quel tunnel qui accepte les WebSockets convient. Avec **Tailscale Funnel** (gratuit) :

```bash
tailscale funnel --bg --https=10000 http://127.0.0.1:18943
tailscale funnel status          # affiche ton adresse, en https://….ts.net:10000
./installer.sh --mode tunnel --url https://TA-MACHINE.TON-RESEAU.ts.net:10000
```

Tailscale accepte les ports 443, 8443 et 10000. Tes amis n'ont pas besoin de Tailscale.

### Mode « Tor seulement »

Choisis 3. Rien d'autre à faire, mais **chaque ami doit activer Tor** : l'appli le lui propose quand il colle ton code.

## 4. Relie ton appli

```bash
~/declined-relais/appairer.sh
```

Colle la ligne affichée dans *Paramètres › Relais et réseau › Ticket du relais*. Elle sert une fois et dure 15 minutes ; `appairer.sh --minutes 120` la fait durer plus longtemps. **Garde-la pour toi** : tes amis, eux, reçoivent tout avec ton code d'invitation.

Si tu avais déjà un relais Tor et que tu viens de lui ajouter une adresse ordinaire, colle une nouvelle ligne : ta boîte et tes messages restent, et les applis de tes amis suivent toutes seules.

## 5. Quelque chose ne marche pas ?

Commence toujours par :

```bash
~/declined-relais/verifier.sh
```

| Ce que tu vois | Pourquoi | Quoi faire |
|---|---|---|
| Rien ne s'ouvre en 4G | la box ne redirige pas | revois les deux lignes et l'adresse de ta machine |
| Ça marche en 4G, mais pas chez toi | ta box ne sait pas se rappeler elle-même (« NAT loopback ») | le plus simple : active Tor dans l'appli de ce PC-là seulement, tes amis n'y verront aucune différence |
| La box refuse, ou les ports restent fermés partout | ton opérateur partage ton adresse entre plusieurs clients | demande-lui une « adresse IPv4 complète », ou prends le mode tunnel |
| Tout marchait, et plus rien ne répond de l'extérieur | ta box a changé d'adresse Internet, et tu n'as pas donné de jeton | sur duckdns.org, corrige l'adresse. Pour que ce soit automatique : `systemctl --user stop declined-nom.timer; rm ~/declined-relais/nom/compte.json`, puis relance `./installer.sh` et colle le jeton |
| « Let's Encrypt n'a pas pu entrer par le port 443 » | le nom ou la redirection ne mène pas encore à ta machine | vérifie la box et l'adresse sur duckdns.org, puis relance `./installer.sh` |
| « DuckDNS a refusé » | nom ou jeton mal copié | relance `./installer.sh`, il les redemande |
| « Let's Encrypt n'a pas trouvé la preuve » | DuckDNS a été lent | réessaie une heure plus tard |
| « Cette ligne a expiré ou a déjà servi » | une ligne ne sert qu'une fois | relance `appairer.sh` |
| « Tor est coupé, et ton relais n'est joignable que par lui » | relais en mode Tor seulement | réactive Tor, ou change de mode |
| Un appel passe « par un relais » | vos deux box refusent le direct | rien de grave : l'appel est un peu moins rapide, toujours chiffré |

Le journal du relais, sans aucune adresse IP : `journalctl --user -u declined-relay`.

## 6. Au quotidien

| Je veux… | Commande |
|---|---|
| contrôler | `~/declined-relais/verifier.sh` |
| une nouvelle ligne pour mon appli | `~/declined-relais/appairer.sh` |
| mettre à jour | télécharger la nouvelle version, relancer `./installer.sh` |
| changer de mode | relancer `./installer.sh` |
| tout retirer | `./installer.sh --desinstaller`, puis supprimer les redirections de la box |

Mets à jour le relais à chaque version de Declined : cela met aussi Tor à jour.

## Est-ce dangereux d'ouvrir un port ?

La crainte habituelle : un pirate trouve une faille dans le programme, puis se sert de ta machine pour atteindre le reste de la maison. Ici, le travail est coupé en deux :

- **la porte**, un tout petit programme, garde les ports et fait passer les octets sans les lire ;
- **le relais**, qui comprend ce que les visiteurs envoient, **n'a pas de réseau du tout** et ne touche aucune connexion de ta maison : il ne peut joindre ni ta box, ni tes PC, ni Internet ;
- aucun des deux ne voit ton dossier personnel, tes disques ni tes autres programmes, et ils n'ont aucun droit particulier ;
- sans code ni jeton, un inconnu est mis dehors en quelques secondes. Le nombre de connexions par visiteur est limité.

`verifier.sh` contrôle ces points sur ta machine. Le risque zéro n'existe pas : resterait une faille dans la porte ou dans Linux lui-même. Garde ta machine à jour.

Le nom et le certificat sont gérés par un second programme, séparé, qui tourne quelques secondes toutes les 10 minutes et ne voit rien du relais.

## Pour aller plus loin

- [Installation avec Docker ou en service système, détails techniques](RELAY-DOCKER.md)
- [Ce que chacun peut voir, et ce qui n'est pas protégé](THREAT-MODEL.md)
