# Le relais Declined avec Docker, et détails techniques

> Pour la plupart des gens, [le guide simple](RELAY.md) suffit : ni Docker, ni administrateur. Cette page décrit l'installation
> avec Docker ou en service système, et le fonctionnement interne. L'installation Docker n'a pas encore été essayée sur une
> vraie machine.

Le relais est un petit programme qui tourne chez toi (sur ton HomeLab) et qui rend deux services
aux applis Declined :

1. **Relais de connexion** : quand deux PC n'arrivent pas à se parler directement (box, pare-feu),
   leurs paquets *déjà chiffrés* passent par lui. Il ne peut pas les lire.
2. **Boîte aux lettres** : quand ton PC est éteint, tes amis y déposent les messages et fichiers
   qu'ils t'envoient, *déjà chiffrés de bout en bout*. Ton appli les relève, puis le relais les efface.

Chaque personne peut avoir **son propre relais** (voir « Héberger son propre relais »). Les applis
n'utilisent **que** les relais configurés : jamais les relais publics de la société n0, jamais
leur DNS.

---

## Trois modes, au choix

| Mode | Sur la box | Adresse IP de la maison | Qui peut te joindre | Vitesse |
|---|---|---|---|---|
| **`onion`** | **rien à ouvrir** | inconnue de tes amis et du reste d'Internet | seulement ceux qui ont activé Tor | plus lent (voir « Délais ») |
| `port` | un port ouvert | connue de tes amis | tout le monde | rapide |
| `les-deux` | un port ouvert | connue de tes amis | tout le monde ; ceux qui ont Tor passent par la `.onion` | selon chacun |

Le mode `onion` est le plus discret. Il a un prix : un ami **sans Tor** ne peut plus te joindre ni
déposer de message, et ce relais ne peut pas aider les appels. On change de mode quand on veut en
relançant `install.sh --mode …`, puis en refaisant l'appairage (les amis reçoivent la nouvelle adresse
tout seuls).

**Délais mesurés** à travers la `.onion` (vrai réseau Tor, quatre séries de 30 messages, 2026-12-22, avec un
relais et un service Tor d'essai sur le même PC, donc à refaire avec le HomeLab) : un message arrive en
**0,2 à 0,5 s** en général, 1,4 s au pire, une fois les deux applis reliées. Ouvrir la liaison au
démarrage prend 6 à 9 s, et reprendre après une mise en veille 7 s en général.

Une adresse `.onion` est elle-même la clé du relais : personne ne peut se faire passer pour lui, et il n'y a
besoin ni de nom DuckDNS, ni de certificat, ni d'adresse IP fixe.

---

## Le plus simple : sans port et sans droits d'administrateur

Pour le mode `onion`, un compte Linux ordinaire suffit : ni `sudo`, ni Docker. Testé sur Debian 13.

1. Mets dans un même dossier le programme `declined-relay` (page des versions) et le contenu de `deploy/homelab/sans-root`.
2. Lance `./installer.sh`. Il crée `~/declined-relais`, prend Tor chez l'équipe Tor (empreinte contrôlée) et démarre deux services de ton compte.
3. Lance `~/declined-relais/appairer.sh`, puis colle la ligne affichée dans l'appli (Tor doit y être activé).

Le relais y est enfermé plus strictement que dans Docker : il n'a **aucun réseau** (ni Internet, ni la maison), ne voit pas ton dossier personnel et n'a aucun droit. Seul Tor lui parle, par une prise Unix. Tor, lui, sort vers Internet, mais n'ouvre aucun port.

- Mise à jour : relancer `installer.sh` avec le nouveau programme. L'adresse, les clés et les messages sont gardés.
- Retirer : `./installer.sh --desinstaller` (l'adresse est perdue pour toujours).
- Tor ne se met pas à jour tout seul dans cette installation : relance `installer.sh` à chaque nouvelle version de Declined.
- Pour tourner sans session ouverte, le compte doit avoir `loginctl enable-linger` (demandé une fois à un administrateur).

---

## Quels ports ouvrir ? (modes `port` et `les-deux`)

| Sur la box (Internet)    | vers le HomeLab | Obligatoire ? | À quoi ça sert |
|--------------------------|-----------------|---------------|----------------|
| **TCP 443**              | port **8443**   | **oui**       | tout : relais, boîte aux lettres, certificat Let's Encrypt |
| UDP 7842                 | port 7842       | conseillé     | aide les applis à trouver un chemin **direct** (appels) |

- **Pas de port 80** : le certificat est obtenu par le défi « TLS-ALPN-01 », qui passe par le 443.
- **Pas de SSH, pas d'interface d'administration** exposés : l'administration se fait uniquement
  depuis le HomeLab lui-même (`docker compose exec ...`).
- Sans l'UDP 7842, tout fonctionne (messages, fichiers, boîte aux lettres) ; seuls les **appels**
  échouent plus souvent à trouver une connexion directe (« connexion directe impossible »).
  Ce port ne sert qu'à répondre « voici ton adresse IP vue d'Internet » ; il ne transporte aucune
  donnée.

---

## Ce que le relais voit, et ce qu'il ne voit pas

**Il ne voit jamais** : le contenu des messages, les fichiers, les noms de salons, les pseudos,
les réactions, les appels. Tout est chiffré par les applis avant d'arriver. Il ne sait pas non plus
**qui** a déposé un message : les applis déposent avec une **clé jetable** et un **jeton** (une sorte
de timbre) que tu as donné à tes contacts ; le relais voit seulement « le timbre n°X a déposé
12 Ko ». Le jeton ne permet que de déposer : la clé qui ouvre l'enveloppe est
différente, et l'appli ne la montre jamais au relais.

**Il voit** (c'est inévitable, et on le dit honnêtement) :
- les **adresses IP** qui se connectent et **à quelle heure** (à travers la `.onion` : l'heure seulement,
  toutes les connexions semblent venir du programme Tor d'à côté) ;
- la **taille** des messages déposés et l'heure de dépôt (arrondie à la minute) ;
- l'identifiant iroh de **tes** appareils (ceux qui relèvent la boîte) ;
- quel jeton a servi à déposer quoi (pour que tu puisses bloquer un jeton abusif).

**Ce qu'il écrit sur le disque** : des fichiers aux noms aléatoires, chiffrés **une seconde fois**
avec une clé propre au relais (`/data/keys/atrest.key`). C'est une protection de plus si quelqu'un
copie le disque ou une sauvegarde *sans* le dossier `keys/` ; ce n'est pas une protection contre
quelqu'un qui prend le contrôle du HomeLab entier (mais même lui ne lira que du contenu chiffré par
les applis).

**Ce qu'il écrit dans le journal** : par défaut **aucune adresse IP** et aucun identifiant ; seulement
des événements comme « nouvelle boîte aux lettres appairée ».

Les messages non relevés sont effacés au bout de **14 jours** au maximum (réglable plus court).

---

## Ouvrir un port : pourquoi c'est risqué, et ce qu'on a fait

Ouvrir un port, c'est laisser n'importe qui sur Internet parler à **un programme** de ton réseau.
Le danger : si ce programme a une faille, l'attaquant entre chez lui… puis, de là, essaie d'atteindre
le reste de ta maison (PC, NAS, caméras, interface de la box). Voici les murs qu'on a empilés :

1. **Un seul programme, un seul port.** La box n'envoie que le TCP 443 (et l'UDP 7842) vers le
   HomeLab, et uniquement vers le conteneur du relais. Rien d'autre du HomeLab n'est exposé.
2. **Un programme écrit en Rust**, sans code « non sûr » dans le relais lui-même, qui **refuse par
   défaut** : chaque message réseau a une taille maximale, chaque requête est vérifiée, un doute =
   refus. Les jetons inconnus, révoqués ou expirés, et les « tu n'es pas propriétaire » reçoivent tous
   la même réponse (« non autorisé ») pour ne rien révéler.
3. **Un relais réservé** : seuls les appareils qui ont le **jeton d'accès** (donné à l'appairage, et
   que ton appli transmet chiffré à tes contacts) peuvent s'en servir. Un inconnu qui scanne Internet
   est refusé avant même d'atteindre la boîte aux lettres.
4. **Limites partout** : nombre de connexions par adresse IP et par appareil, nombre de requêtes par
   minute et par jeton, quotas de place (20 Go en tout par défaut, 5 Go par boîte, quota par
   jeton), débit maximal par client, délais d'inactivité. Le pare-feu limite en plus les nouvelles
   connexions par adresse IP (30/min) et les connexions simultanées (32).
5. **Un conteneur enfermé** :
   - utilisateur **non-root** (UID 65532), **aucune capacité Linux**, `no-new-privileges`,
     profil **seccomp** par défaut de Docker ;
   - système de fichiers **en lecture seule** (seul `/data` est modifiable) ;
   - image **minimale** (« distroless » : pas de shell, pas d'outils) avec un seul binaire statique ;
   - **mémoire, processeur et nombre de processus limités** (512 Mo, 1 cœur, 128 tâches).
6. **Le conteneur ne peut pas toucher ton réseau local** : le pare-feu `declined-relay.nft` interdit
   au conteneur d'**ouvrir** la moindre connexion vers les adresses privées (192.168.x.x, 10.x.x.x,
   172.16-31.x.x, box, NAS…) et vers le HomeLab lui-même (SSH, interfaces web…). Il peut seulement
   **répondre** à ceux qui lui parlent, et sortir vers Internet (Let's Encrypt, DNS public Quad9).
   Même compromis, il reste coincé.
7. **Chiffrement TLS automatique** (Let's Encrypt), renouvelé tout seul. Le protocole de relais
   exigé est la version 3 (qui empêche de rejouer une authentification d'un relais à un autre).
8. **Pas d'UPnP à ton insu** : le relais n'ouvre jamais de port sur ta box. L'appli ne le demande que si tu l'as choisi (« Ouvrir un passage sur ma box pendant les appels »), et seulement pendant un appel direct.

En mode `onion`, il n'y a plus de port du tout. C'est la box qui bloque tout ce qui vient d'Internet, et le
programme Tor appelle vers l'extérieur :
- c'est le **programme Tor officiel** (dépôt Debian du Tor Project, signature vérifiée), dans un conteneur
  à part, aussi enfermé que le relais ; il est **mis à jour tout seul chaque semaine**, car Tor corrige
  régulièrement des failles graves ;
- le relais, lui, n'a **aucun accès à Internet** : même pris par un attaquant, il ne peut pas révéler
  l'adresse de la maison en se connectant ailleurs ;
- Tor ne peut sortir qu'en TCP vers Internet, jamais vers ton réseau local ;
- protections de Tor activées : `vanguards-lite` (gêne ceux qui cherchent à remonter jusqu'à la maison),
  remplissage des connexions, limite aux points d'entrée et **preuve de travail** quand quelqu'un essaie
  de saturer l'adresse.

Ce qui reste possible (honnêtement) : une faille inconnue dans le relais ou dans Docker/Linux.
D'où l'importance des **mises à jour** (du HomeLab : `sudo apt upgrade` ; du relais : voir plus bas).

---

## Installation pas à pas (Docker, recommandé)

### Ce qu'il te faut
- Le HomeLab sous Linux avec **Docker** et le plugin **docker compose**, **systemd** et **nftables**
  (`sudo apt install nftables` sur Debian/Ubuntu s'il manque).
- Un accès à l'interface de ta box (sauf en mode `onion`).
- 10 minutes.

### Mode `onion` : le plus court
```bash
git clone <adresse du dépôt Declined> declined && cd declined/deploy/homelab
sudo bash ./install.sh --mode onion
sudo bash ./verifier.sh --isolement
sudo bash ./appairer.sh        # Tor doit être activé dans ton appli avant de coller la ligne
```
C'est tout : saute les étapes 1 à 5. **Sauvegarde** : l'adresse vit dans le volume `declined-tor-data`. Qui en a
une copie peut se faire passer pour ton relais (sans rien pouvoir lire) ; si tu le perds, l'adresse change et
il faut refaire l'appairage.

### Étape 1 — Un nom sur Internet (DuckDNS, gratuit)
Ton adresse IP « maison » peut changer ; un nom DNS suit ces changements.
1. Va sur **duckdns.org**, connecte-toi, choisis un sous-domaine, par ex. `monrelais` →
   ton nom sera `monrelais.duckdns.org`.
2. DuckDNS remplit l'adresse IPv4 actuelle. **Ne renseigne pas d'adresse IPv6** (le relais est
   prévu en IPv4 ; voir « IPv6 » plus bas).
3. Pour garder le nom à jour, installe la petite tâche proposée par DuckDNS (rubrique « install »,
   choisir « linux cron ») sur le HomeLab. C'est un simple appel web toutes les 5 minutes.
   Le **jeton DuckDNS** est un secret : ne le mets jamais dans le dépôt Declined.

### Étape 2 — Une adresse fixe pour le HomeLab dans ta maison
Dans l'interface de la box, rubrique **DHCP** (ou « baux statiques », « adresse IP fixe ») :
associe une adresse fixe au HomeLab (par ex. `192.168.1.50`). Sinon, après une coupure, la box
pourrait lui donner une autre adresse et la redirection de port pointerait vers un autre appareil.

### Étape 3 — Installer le relais
Sur le HomeLab :
```bash
git clone <adresse du dépôt Declined> declined && cd declined/deploy/homelab
sudo bash ./install.sh --mode port --domaine monrelais.duckdns.org     # ou --mode les-deux
```
Le script :
1. crée `config.toml` (modifiable ensuite, commenté) ;
2. installe et charge le **pare-feu** (`/etc/declined-relay/declined-relay.nft`, rechargé à chaque démarrage
   par `declined-relay-firewall.service`, avant Docker) ;
3. construit l'image et démarre le conteneur ;
4. vérifie qu'il répond.

Options : `--sans-quic` (pas d'UDP 7842), `--test-letsencrypt` (certificat de test, pour un premier
essai sans risquer les limites de Let's Encrypt ; refais ensuite sans cette option après avoir
supprimé `config.toml`).

> Le port 8443 (et pas 443) est utilisé sur le HomeLab pour ne pas gêner un autre service qui
> occuperait déjà le 443 (Nginx Proxy Manager, Traefik…). C'est la box qui traduit 443 → 8443.

### Étape 4 — Ouvrir le port sur la box
Les menus changent selon la box (Freebox, Livebox, Bbox, SFR…), mais on cherche toujours
**« Redirection de ports »** / **« NAT/PAT »** / **« Port forwarding »**. Crée :

| Nom         | Protocole | Port externe | Appareil / IP interne      | Port interne |
|-------------|-----------|--------------|----------------------------|--------------|
| declined-relais | **TCP**   | **443**      | le HomeLab (`192.168.1.50`)| **8443**     |
| declined-quic   | UDP       | 7842         | le HomeLab                 | 7842         |

Puis vérifie :
- **Pare-feu de la box** : certaines box ont un pare-feu à part (niveau « élevé » qui bloque tout) ;
  autorise ces deux redirections ou mets le niveau qui les laisse passer.
- **Ne mets surtout pas le HomeLab en « DMZ »** (cela exposerait *tous* ses ports).
- **IPv6** : beaucoup de box donnent une adresse IPv6 publique à chaque appareil. Vérifie que le
  **pare-feu IPv6 de la box est activé** (il bloque les connexions entrantes non demandées). Le relais
  n'a pas besoin d'IPv6 entrant.
- **Si ta box ne sait pas changer de port** (externe 443 → interne 8443) : dans
  `docker-compose.yml`, remplace `"8443:8443/tcp"` par `"443:8443/tcp"`, puis
  `docker compose up -d`, et redirige 443 → 443.
- Le port 443 de ta box est peut-être déjà utilisé (interface d'admin accessible à distance,
  autre service) : désactive l'accès à distance de la box ou choisis un autre port externe (et mets
  le même dans `public_port` de `config.toml`). Attention : Let's Encrypt exige le **443 externe**
  pour délivrer le certificat ; avec un autre port, utilise `tls = "manual"` et tes propres
  certificats.

### Étape 5 — Vérifier
```bash
docker compose logs -f            # attendre ~1 minute : le certificat doit être obtenu
sudo bash ./verifier.sh           # contrôles de sécurité du conteneur
sudo bash ./verifier.sh --isolement   # + essai réel : le réseau du relais ne joint ni la box ni le HomeLab
```
Depuis un téléphone **en 4G/5G** (pas en Wi-Fi), ouvre `https://monrelais.duckdns.org/` : une page
« Iroh Relay » doit s'afficher avec un cadenas valide.

> **Depuis la maison** : si ton PC (en Wi-Fi chez toi) n'arrive pas à joindre ton propre relais alors
> qu'il marche en 4G, ta box ne gère pas le « NAT loopback » (ou « hairpin »). Solution : passer en
> `"443:8443/tcp"` (voir étape 4) et ajouter sur ce PC, dans
> `C:\Windows\System32\drivers\etc\hosts`, la ligne `192.168.1.50 monrelais.duckdns.org`.

### Étape 6 — Appairer ton appli
```bash
sudo bash ./appairer.sh
```
Le relais affiche un **code à usage unique** (valable 15 minutes) et une ligne
`declined-relais:https://monrelais.duckdns.org/#…#…` (ou `declined-relais:http://….onion/#…#…`) à coller dans l'appli
(**Paramètres → Relais → Appairer**). L'appli crée alors ta boîte aux lettres et reçoit le **jeton
d'accès au relais**, qu'elle partagera (chiffré) avec tes contacts. Pour un deuxième PC à toi,
l'appli l'ajoute depuis le premier (pas besoin de nouveau code).

**Tes amis n'ont rien à faire.** Dès qu'un ami ou un membre de tes serveurs est en ligne, ton appli lui offre
une boîte aux lettres sur ton relais, avec son propre quota et son propre jeton. Elle est reprise s'il quitte ton
entourage. Une boîte offerte ne permet pas d'en offrir d'autres. Réglable : *Paramètres → Relais et réseau →
Prêter mon relais*. 64 boîtes au plus (`max_mailboxes`), 20 Go en tout.

---

## Au quotidien

| Je veux…                         | Commande (dans `declined/deploy/homelab`) |
|----------------------------------|---------------------------------------|
| voir si ça tourne                | `docker compose ps` ou `sudo bash ./verifier.sh` |
| lire le journal                  | `docker compose logs --tail 100` (`-f` pour suivre) |
| voir l'occupation                | `docker compose exec declined-relay /declined-relay status` |
| un nouveau code d'appairage      | `sudo bash ./appairer.sh` |
| changer un réglage               | modifier `config.toml` puis `docker compose restart` |
| mettre à jour le relais          | `git pull && sudo bash ./install.sh` |
| mettre à jour Tor maintenant     | `sudo systemctl start declined-tor-maj` (sinon : tout seul, chaque semaine) |
| changer de mode                  | `sudo bash ./install.sh --mode onion` (ou `port`, `les-deux`), puis `appairer.sh` |
| plus de détails dans le journal  | `log = "debug"` dans `config.toml` (⚠ affiche alors des IP ; remettre ensuite) |

**Sauvegarde** : inutile en général. Le relais ne garde que des messages *en transit* (déjà
chiffrés) ; si tu le réinstalles de zéro, il faudra seulement ré-appairer les applis. Si tu sauvegardes
quand même le volume `declined-relay-data`, garde `keys/` à part et en lieu sûr.

---

## Désinstaller et refermer le port
```bash
sudo bash ./uninstall.sh                    # garde les données
sudo bash ./uninstall.sh --effacer-donnees  # efface aussi messages en attente et clés (demande « OUI »)
```
Puis, **sur la box** : supprime les redirections TCP 443 → 8443 et UDP 7842, et si tu ne t'en
sers plus, le bail DHCP fixe et le nom DuckDNS (et sa tâche cron sur le HomeLab).

---

## Variante systemd (sans Docker)

Pour qui préfère un service système. Même niveau d'isolement, obtenu autrement : utilisateur
éphémère (`DynamicUser`), système en lecture seule (`ProtectSystem=strict`), aucune capacité,
filtrage des appels système, mémoire limitée, et un pare-feu `nftables` qui ne s'applique **qu'au
processus du relais** (il ne peut ouvrir aucune connexion vers le réseau local ni vers les autres
services de la machine).

```bash
# Compiler (sur le HomeLab, avec Rust installé), depuis la racine du dépôt :
cargo build --release --locked -p declined-relay
sudo install -m 0755 target/release/declined-relay /usr/local/bin/declined-relay
sudo install -d -m 0755 /etc/declined-relay
sudo install -m 0644 deploy/homelab/systemd/declined-relay-systemd.nft /etc/declined-relay/
declined-relay example-config | sudo tee /etc/declined-relay/config.toml >/dev/null
sudoedit /etc/declined-relay/config.toml
#   domain = "monrelais.duckdns.org"
#   https_bind = "0.0.0.0:8443"   quic_bind = "0.0.0.0:7842"
#   data_dir = "/var/lib/declined-relay"
sudo install -m 0644 deploy/homelab/systemd/declined-relay.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now declined-relay
journalctl -u declined-relay -f
sudo bash deploy/homelab/systemd/declined-relay-cmd.sh pair     # code d'appairage
sudo bash deploy/homelab/systemd/declined-relay-cmd.sh status
```
(`declined-relay-cmd.sh` lance la commande avec la même identité éphémère que le service, sinon elle
ne pourrait pas lire ses fichiers.) Redirections sur la box : identiques (TCP 443 → 8443).

**Avec une adresse `.onion`** (paquet `tor` du [dépôt du Tor Project](https://support.torproject.org/apt/tor-deb-repo/),
à garder à jour avec `unattended-upgrades`) :
```bash
sudo tor-instance-create declined
sudo install -m 0644 deploy/homelab/systemd/torrc-declined /etc/tor/instances/declined/torrc
sudo install -m 0644 deploy/homelab/systemd/declined-tor-systemd.nft /etc/declined-relay/
sudo install -D -m 0644 deploy/homelab/systemd/tor-declined.conf /etc/systemd/system/tor@declined.service.d/declined.conf
sudo systemctl daemon-reload && sudo systemctl enable --now tor@declined
sudo cat /var/lib/tor-instances/declined/declined/hostname        # l'adresse, à écrire dans config.toml :
#   onion = "….onion"
# et, pour ne garder QUE cette adresse (aucun port ouvert) :
#   tls = "onion"   quic_discovery = false
sudo install -D -m 0644 deploy/homelab/systemd/declined-relay-onion.conf /etc/systemd/system/declined-relay.service.d/onion.conf
sudo systemctl daemon-reload && sudo systemctl restart declined-relay
```

---

## Héberger son propre relais (pour quelqu'un d'autre)

N'importe qui peut héberger le sien : il suffit d'une machine Linux toujours allumée chez soi
(un Raspberry Pi 4 suffit ; Docker fonctionne aussi sur processeur ARM, l'image se construit sur
place), d'un nom DuckDNS et d'une box qui permet la redirection de port. La procédure est exactement
celle ci-dessus. Dans l'appli, chacun colle **son** code d'appairage ; les contacts reçoivent
automatiquement l'adresse et le jeton du relais de chacun, chiffrés, dans les invitations.

Sans machine chez soi, on peut aussi utiliser un petit serveur loué (VPS) : même installation, et pas
de box à configurer (ouvrir TCP 443 et UDP 7842 dans le pare-feu de l'hébergeur), avec la réserve que
l'hébergeur voit les adresses IP et les heures de connexion.

---

## Détails techniques (pour les curieux et pour l'appli)

- **Binaire** `declined-relay` = serveur de relais iroh (crate `iroh-relay` 1.7) + service boîte aux
  lettres (point d'accès iroh, ALPN `declined/mailbox/1`). Le service boîte aux lettres n'a **aucun port
  à lui** : il est joint *à travers* le relais, et lui-même parle à son relais par la boucle locale
  (`127.0.0.1`, résolveur DNS interne qui ne connaît que le nom du relais).
- **Accès au relais** : jeton d'accès (32 octets, envoyé en hexadécimal comme `auth_token` iroh) ;
  un code d'appairage en attente vaut jeton temporaire. `relay_access = "open"` désactive ce contrôle
  (déconseillé).
- **Protocole boîte aux lettres** (détaillé dans `crates/declined-proto/src/mailbox.rs`) : une requête par
  flux QUIC bidirectionnel, trames `longueur (4 octets) + postcard`, versionnées (`V1`).
  Requêtes : `Pair`, `AddDevice`, `RemoveDevice`, `RegisterToken`, `RevokeToken`, `ListTokens`,
  `RotateRelayToken`, `Status`, `List`, `Fetch`, `Ack`, `DeleteMailbox`, `Deposit`, `DepositStatus`.
  Dépôts et relèves en flux (aucun fichier chargé en mémoire), reprise après coupure par tranches de
  64 Kio.
- **Propriétaires** : authentifiés par la clé iroh de leurs appareils (prouvée par QUIC/TLS).
  **Déposants** : seulement par un jeton (le relais ne stocke que son empreinte BLAKE3).
- **Stockage** : `/data/blobs/*.blob` chiffrés XChaCha20-Poly1305 par tranches de 64 Kio avec la clé
  `keys/atrest.key` ; état (boîtes, appareils, jetons) chiffré dans `state.bin` ; identité du service
  dans `keys/mailbox.key`. Purge des expirés chaque minute.
- **Limites par défaut** : voir `declined-relay example-config` (tout est réglable dans `[limits]`).

- **Adresse `.onion`** : avec Tor, l'appli joint `http://….onion` ; Tor chiffre de bout en bout jusqu'au
  programme Tor du HomeLab, qui transmet au relais par un port réservé (`onion_bind`, 8080), jamais ouvert
  ailleurs. En mode `les-deux`, c'est le même relais : deux amis, l'un par Tor et l'autre par le port, se
  retrouvent. La ligne d'un relais est `adresse#jeton#onion` ; sans Tor, l'appli ignore la dernière partie
  et n'interroge jamais le DNS à son sujet.

## Limites connues
- Le relais voit les adresses IP et les heures (voir plus haut). L'option Tor de l'appli
  masque l'IP.
- `.onion` cache la maison à tes amis, aux curieux et à qui prendrait le relais seul. Quelqu'un qui surveille
  **à la fois** ta ligne et celle d'un ami peut encore rapprocher les heures et les volumes. Ton fournisseur
  d'accès voit que le HomeLab utilise Tor.
- En mode `les-deux`, l'adresse IP reste connue de ceux qui passent par le port : la `.onion` ne la cache que
  pour les autres. Passer ensuite en mode `onion` n'efface pas ce qu'ils savent déjà.
- Si l'appli d'un déposant plante en plein envoi, la partie déjà reçue (par tranches de 64 Kio) est
  gardée 24 h pour reprise ; selon le moment de la coupure, il peut ne rien rester (l'appli
  recommence alors du début).
- Pas d'IPv6 en entrée (choix de simplicité et de sécurité).
- Une box sans « NAT loopback » demande l'astuce du fichier `hosts` pour les PC de la maison.
- L'installation, le conteneur Tor et les règles de pare-feu n'ont pas pu être testés sur une vraie machine Linux pendant le
  développement : lance `sudo bash ./verifier.sh --isolement` après l'installation.
