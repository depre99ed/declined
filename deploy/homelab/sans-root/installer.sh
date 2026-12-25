#!/usr/bin/env bash
# Installe, met à jour ou change le relais Declined, SANS droits d'administrateur ni Docker, dans ~/declined-relais.
# Peut être relancé sans risque : adresse, clés, messages et réglages sont gardés.
#
#   ./installer.sh                       pose les questions
#   ./installer.sh --mode port           un port sur ta box : le plus rapide, aide aux liaisons directes
#   ./installer.sh --mode tunnel --url https://…    un tunnel (Tailscale Funnel…) : rien à ouvrir sur la box
#   ./installer.sh --mode tor            Tor seulement : le plus discret, le plus lent
#   ./installer.sh --desinstaller        arrête et retire tout, messages en attente compris
#   ./installer.sh --ouvert-a-tous oui   ouvre aussi une petite place à des inconnus, par une seconde adresse Tor
#   ./installer.sh --ouvert-a-tous non   la referme (sans cette option : reste comme c'est)
#
# Avec --mode port :
#   --domaine monrelais.duckdns.org      nom gratuit DuckDNS, ou ton propre nom de domaine
#   --accepter-conditions                accepte les conditions de Let's Encrypt (certificat gratuit) sans demander
#   --port-web 28443                     port de cette machine où la box envoie son 443
#   --port-box 443                       port ouvert sur la box
#   --certificat a.pem --cle b.pem       ton propre nom et ton propre certificat, à renouveler toi-même
# Tor marche dans tous les modes : chaque personne choisit de s'en servir ou non.
set -euo pipefail
umask 077
stop() { printf '\033[31mErreur : %s\033[0m\n' "$*" >&2; exit 1; }
info() { printf '\n== %s\n' "$*"; }
vert() { printf '\033[32m%s\033[0m\n' "$*"; }

[ "$(id -u)" -ne 0 ] || stop "à lancer avec ton compte normal, sans sudo."
[ -n "${HOME:-}" ] && [ -d "$HOME" ] && [ "$HOME" != / ] || stop "dossier personnel introuvable."
ICI="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
BASE="$HOME/declined-relais"
UNITES="$HOME/.config/systemd/user"
SERVICES=(declined-relay.service declined-tor.service)
EN_PLUS=(declined-porte.socket declined-porte.service declined-nom.timer declined-nom.service declined-tunnel.socket declined-tunnel.service declined-tor-public.service)

# Paquet officiel de l'équipe Tor. Empreinte lue dans la liste signée par « Tor Browser Developers »
# (EF6E 286D DA85 EA2A 4BA7 DE68 4E2C 6E87 9329 8290). Changer de version : vérifier cette signature d'abord.
TOR_VERSION=16.0.4
case "$(uname -m)" in
    x86_64) PUCE=x86_64 TOR_EMPREINTE=a5ac5838df392c793e98170ff86b4de01d85e9ac11a6471e5c8b6b60c83fc6c7 ;;
    aarch64|arm64) PUCE=aarch64 TOR_EMPREINTE=e0d3c391e5e94a9052e2a88c3d37548923b6f4a1b6011645d399a0ee7932ce98 ;;
    *) stop "processeur non pris en charge : $(uname -m). Il faut un PC ou un Raspberry Pi en 64 bits." ;;
esac
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"

ACCORD=false MODE="" DOMAINE="" URL="" PORT_WEB="" PORT_BOX="" CERT="" CLE="" RETIRER=false OUVERT=""
while [ $# -gt 0 ]; do
    case "$1" in
        --mode) MODE="${2:-}"; shift 2 ;;
        --domaine) DOMAINE="${2:-}"; shift 2 ;;
        --url) URL="${2:-}"; shift 2 ;;
        --port-web) PORT_WEB="${2:-}"; shift 2 ;;
        --port-box) PORT_BOX="${2:-}"; shift 2 ;;
        --certificat) CERT="${2:-}"; shift 2 ;;
        --cle) CLE="${2:-}"; shift 2 ;;
        --accepter-conditions) ACCORD=true; shift ;;
        --ouvert-a-tous) OUVERT="${2:-}"; [ "$OUVERT" = oui ] || [ "$OUVERT" = non ] || stop "--ouvert-a-tous oui, ou --ouvert-a-tous non"; shift 2 ;;
        --desinstaller) RETIRER=true; shift ;;
        -h|--help) sed -n '2,19p' "$0"; exit 0 ;;
        *) stop "option inconnue : $1 (./installer.sh --help)" ;;
    esac
done
systemctl --user show-environment >/dev/null 2>&1 || stop "systemd n'est pas disponible pour ce compte."

if [ "$RETIRER" = true ]; then
    for s in "${SERVICES[@]}" "${EN_PLUS[@]}"; do
        systemctl --user disable --now "$s" 2>/dev/null || true
        rm -f "$HOME/.config/systemd/user/$s"
    done
    systemctl --user daemon-reload
    rm -rf "$HOME/declined-relais"
    echo "Relais retiré. L'adresse .onion est perdue pour toujours."
    echo "Pense à supprimer les redirections de ports sur ta box, et à fermer ton tunnel si tu en avais un."
    exit 0
fi

[ -f "$ICI/declined-relay" ] || stop "le programme declined-relay doit être à côté de ce script."
"$ICI/declined-relay" --version >/dev/null 2>&1 || stop "ce programme ne marche pas sur cette machine ($(uname -m)). Télécharge la version linux-x64 ou linux-arm64 qui convient."
for c in curl systemd-run sha256sum tar; do command -v "$c" >/dev/null || stop "il manque la commande « $c »."; done
systemd-run --user --wait --pipe -q -p PrivateNetwork=yes -p PrivateUsers=yes -p ProtectHome=tmpfs true \
    || stop "ce Linux ne permet pas d'enfermer un service sans droits d'administrateur. Utilise ../install.sh (Docker)."

# ---- choix -------------------------------------------------------------------------------------------------
lire() { sed -n "s/^$1 = \"\{0,1\}\([^\"]*\)\"\{0,1\}.*/\1/p" "$BASE/config.toml" 2>/dev/null | head -n 1; }
ACTUEL=""
if [ -f "$BASE/config.toml" ]; then
    if [ -z "$(lire public_url)" ]; then ACTUEL=tor; elif [ -n "$(lire cert_path)" ]; then ACTUEL=port; else ACTUEL=tunnel; fi
fi
if [ -z "$MODE" ] && [ -n "$ACTUEL" ] && { [ ! -t 0 ] || [ -n "$OUVERT" ]; }; then MODE="$ACTUEL"; fi
# Ports choisis lors d'une installation d'avant : gardés, sauf demande contraire.
if [ "$ACTUEL" = port ]; then
    [ -n "$PORT_BOX" ] || PORT_BOX="$(lire public_url | sed -nE 's|^https://[^:/]+:([0-9]+)/?$|\1|p')"
    [ -n "$PORT_WEB" ] || PORT_WEB="$(sed -nE 's/^ListenStream=.*:([0-9]+)$/\1/p' "$UNITES/declined-porte.socket" 2>/dev/null | head -n 1)"
fi
PORT_BOX="${PORT_BOX:-443}" PORT_WEB="${PORT_WEB:-28443}"
if [ -z "$MODE" ]; then
    [ -t 0 ] || stop "indique le mode :  --mode port | tunnel | tor"
    cat <<'FIN'

Comment tes amis joindront-ils ce relais ? Dans tous les cas, il ne peut rien lire.

  1) Un port sur ta box        Le plus rapide, et de meilleures liaisons directes. Aucune société au milieu.
                               Il faut pouvoir régler ta box. Tes amis peuvent voir l'adresse IP de ta maison.
  2) Un tunnel                 Rien à régler sur la box. La société du tunnel (par ex. Tailscale) voit les
                               adresses IP et les heures de connexion, jamais le contenu.
  3) Tor seulement             Le plus discret : personne ne voit l'adresse de ta maison. Lent, et tous tes amis
                               doivent activer Tor.
FIN
    [ -z "$ACTUEL" ] || echo "  Actuellement : $ACTUEL"
    read -r -p "Ton choix (1, 2 ou 3) : " c
    case "$c" in 1) MODE=port ;; 2) MODE=tunnel ;; 3) MODE=tor ;; *) stop "choix inconnu" ;; esac
fi
case "$MODE" in port|tunnel|tor) ;; *) stop "mode inconnu : $MODE (port, tunnel ou tor)" ;; esac
for p in "$PORT_WEB" "$PORT_BOX"; do
    printf '%s' "$p" | grep -Eq '^[1-9][0-9]{1,4}$' && [ "$p" -le 65535 ] || stop "port invalide : $p"
done
[ "$PORT_WEB" -ge 1024 ] || stop "--port-web doit être au moins 1024 : en dessous, il faut être administrateur."

if [ "$MODE" = port ]; then
    [ -n "$DOMAINE" ] || DOMAINE="$(lire public_url | sed -E 's|^https://([^:/]*).*|\1|')"
    if [ -z "$DOMAINE" ] && [ -t 0 ]; then
        echo; echo "Crée un nom gratuit sur https://www.duckdns.org, puis écris-le ici."
        read -r -p "Nom (ex. monrelais.duckdns.org) : " DOMAINE
    fi
    DOMAINE="$(printf '%s' "$DOMAINE" | tr '[:upper:]' '[:lower:]')"
    printf '%s' "$DOMAINE" | grep -Eq '^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$' || stop "nom invalide : « $DOMAINE »"
    [ -z "$CERT$CLE" ] || { [ -r "$CERT" ] && [ -r "$CLE" ]; } || stop "--certificat et --cle doivent désigner deux fichiers lisibles."
    if [ "$PORT_BOX" = 443 ]; then URL="https://$DOMAINE"; else URL="https://$DOMAINE:$PORT_BOX"; fi
elif [ "$MODE" = tunnel ]; then
    if [ -z "$URL" ] && [ "$ACTUEL" = tunnel ]; then URL="$(lire public_url)"; fi
    if [ -z "$URL" ] && [ -t 0 ]; then read -r -p "Adresse publique du tunnel (https://…) : " URL; fi
    URL="${URL%/}"
    printf '%s' "$URL" | grep -Eq '^https://[A-Za-z0-9.-]+(:[0-9]{1,5})?$' || stop "adresse de tunnel invalide : « $URL »"
fi

# ---- fichiers ----------------------------------------------------------------------------------------------
info "1/5 Fichiers"
# La version en place, telle quelle, pour pouvoir y revenir : ~/declined-relais/revenir.sh
if [ -f "$BASE/bin/declined-relay" ] && [ -f "$BASE/config.toml" ] && ! cmp -s "$ICI/declined-relay" "$BASE/bin/declined-relay"; then
    rm -rf "$HOME/declined-relais/avant"
    mkdir -p "$BASE/avant/unites"
    cp -p "$BASE/bin/declined-relay" "$BASE/config.toml" "$BASE/avant/"
    for f in torrc verifier.sh; do [ ! -f "$BASE/$f" ] || cp -p "$BASE/$f" "$BASE/avant/"; done
    for s in "${SERVICES[@]}" "${EN_PLUS[@]}"; do [ ! -f "$UNITES/$s" ] || cp -p "$UNITES/$s" "$BASE/avant/unites/"; done
    echo "Version en place mise de côté : $("$BASE/avant/declined-relay" --version 2>/dev/null || echo inconnue)"
fi
mkdir -p "$BASE"/{bin,tor,tor-donnees,donnees,porte,porte-public,nom,certificat} "$UNITES"
install -m 0700 "$ICI/declined-relay" "$BASE/bin/declined-relay.neuf"
mv -f "$BASE/bin/declined-relay.neuf" "$BASE/bin/declined-relay"
for s in "${SERVICES[@]}" "${EN_PLUS[@]}"; do
    sed -e "s|PORT_WEB|$PORT_WEB|g" -e "s|DOMAINE|${DOMAINE:-aucun}|g" "$ICI/$s" > "$UNITES/$s"
done
sed "s|DOSSIER|$BASE|g" "$ICI/torrc" > "$BASE/torrc"
sed "s|DOSSIER|$BASE|g" "$ICI/torrc-public" > "$BASE/torrc-public"

info "2/5 Tor $TOR_VERSION"
if [ "$(cat "$BASE/tor/VERSION" 2>/dev/null)" != "$TOR_VERSION" ]; then
    NEUF="$BASE/tor-neuf"
    mkdir -p "$NEUF"
    curl -fsS --proto '=https' -o "$NEUF/tor.tar.gz" \
        "https://dist.torproject.org/torbrowser/$TOR_VERSION/tor-expert-bundle-linux-$PUCE-$TOR_VERSION.tar.gz"
    echo "$TOR_EMPREINTE  $NEUF/tor.tar.gz" | sha256sum -c --quiet || stop "empreinte de Tor inattendue, rien n'est installé."
    tar -xzf "$NEUF/tor.tar.gz" -C "$NEUF" --no-same-owner tor/tor tor/libcrypto.so.3 tor/libssl.so.3 tor/libevent-2.1.so.7
    PUBLIC_TOURNAIT=false
    ! systemctl --user is-active -q declined-tor-public.service || PUBLIC_TOURNAIT=true
    systemctl --user stop declined-tor.service declined-tor-public.service 2>/dev/null || true
    install -m 0700 "$NEUF"/tor/* "$BASE/tor/"
    [ "$PUBLIC_TOURNAIT" = false ] || systemctl --user start declined-tor-public.service || true
    echo "$TOR_VERSION" > "$BASE/tor/VERSION"
    rm -rf "$HOME/declined-relais/tor-neuf"
fi
LD_LIBRARY_PATH="$BASE/tor" "$BASE/tor/tor" --version | head -n 1

info "3/5 Adresse .onion"
systemctl --user daemon-reload
systemctl --user enable "${SERVICES[@]}" >/dev/null 2>&1
systemctl --user is-active -q declined-tor.service || systemctl --user restart declined-tor.service
ONION=""
for _ in $(seq 1 30); do
    ONION="$(cat "$BASE/tor-donnees/onion/hostname" 2>/dev/null || true)"
    printf '%s' "$ONION" | grep -Eq '^[a-z2-7]{56}\.onion$' && break
    ONION=""
    sleep 1
done
[ -n "$ONION" ] || stop "Tor n'a pas donné d'adresse. Regarde : journalctl --user -u declined-tor"

# Seconde adresse, pour les inconnus seulement, tenue par un second Tor. Rien ici ne touche au premier.
ONION_PUBLIC=""
if [ "$OUVERT" = oui ]; then
    mkdir -p "$BASE/tor-public-donnees"
    LD_LIBRARY_PATH="$BASE/tor" "$BASE/tor/tor" --verify-config -f "$BASE/torrc-public" >/dev/null 2>&1 || stop "Tor refuse la configuration du public. Rien n'a changé pour tes amis."
    systemctl --user enable declined-tor-public.service >/dev/null 2>&1
    systemctl --user restart declined-tor-public.service
    for _ in $(seq 1 30); do
        ONION_PUBLIC="$(cat "$BASE/tor-public-donnees/onion/hostname" 2>/dev/null || true)"
        printf '%s' "$ONION_PUBLIC" | grep -Eq '^[a-z2-7]{56}\.onion$' && break
        ONION_PUBLIC=""
        sleep 1
    done
    [ -n "$ONION_PUBLIC" ] || stop "le second Tor n'a pas donné d'adresse. Regarde : journalctl --user -u declined-tor-public. Rien n'a changé pour tes amis."
    [ "$ONION_PUBLIC" != "$ONION" ] || stop "les deux adresses .onion sont les mêmes, ce qui ne doit jamais arriver."
fi

info "4/5 Accès : $MODE"
if [ ! -f "$BASE/config.toml" ]; then
    cat > "$BASE/config.toml.neuf" <<FIN
# Relais Declined. Tous les réglages : ./bin/declined-relay example-config
# Les lignes public_url, cert_path et key_path sont écrites par installer.sh selon le mode choisi.
tls = "onion"
onion = "$ONION"
onion_bind = "127.0.0.1:8080"
onion_socket = "$BASE/porte/relais.sock"
quic_discovery = false
relay_access = "token"
data_dir = "$BASE/donnees"

[limits]
max_ttl_days = 14
disk_quota_mib = 20480
mailbox_quota_mib = 5120
max_mailboxes = 64
FIN
    mv "$BASE/config.toml.neuf" "$BASE/config.toml"
fi
if [ "$MODE" = port ] && [ -n "$CERT" ]; then
    systemctl --user disable --now declined-nom.timer 2>/dev/null || true
    install -m 0600 "$CLE" "$BASE/certificat/cle.pem"
    install -m 0600 "$CERT" "$BASE/certificat/certificat.pem"
elif [ "$MODE" = port ]; then
    if [ ! -s "$BASE/nom/jeton" ] && [ ! -f "$BASE/nom/compte.json" ]; then
        if [ "$ACCORD" != true ]; then
            [ -t 0 ] || stop "ajoute --accepter-conditions (certificat gratuit de Let's Encrypt : https://letsencrypt.org/repository/)."
            echo "Le certificat vient de Let's Encrypt, gratuit. Conditions : https://letsencrypt.org/repository/"
            read -r -p "Tu les acceptes ? (o/n) " r
            case "$r" in o|O|oui|Oui) ;; *) stop "sans certificat, le mode « port » ne peut pas marcher." ;; esac
        fi
        if [ -t 0 ]; then
            case "$DOMAINE" in *.duckdns.org)
                echo "Jeton DuckDNS, FACULTATIF (« token », en haut de duckdns.org). Il sert à suivre ton adresse si elle change."
                echo "Il reste sur cette machine, lisible par toi seul. Rien ne s'affiche. Entrée seule : sans jeton."
                read -r -s -p "Jeton : " J; echo
                printf '%s\n' "$J" | tr -d ' \t\r\n' > "$BASE/nom/jeton"; unset J ;;
            esac
        fi
    fi
    if [ ! -s "$BASE/nom/jeton" ]; then
        [ "$PORT_BOX" = 443 ] || stop "sans jeton DuckDNS, la vérification du nom passe par le port 443 de la box : garde --port-box 443, ou donne le jeton."
        echo "Sans jeton : ton nom doit déjà mener à ta box, et son port 443 être redirigé vers cette machine, port $PORT_WEB."
    fi
    rm -f "$HOME/declined-relais/nom/attente"
    echo "Nom et certificat : une à trois minutes la première fois…"
    if ! systemctl --user start declined-nom.service; then
        journalctl --user -u declined-nom.service -n 4 --no-pager -o cat >&2
        : > "$BASE/nom/jeton"   # redemandé au prochain essai
        stop "le nom ou le certificat n'a pas marché. Corrige, puis relance ce script : ton relais n'a pas changé."
    fi
    journalctl --user -u declined-nom.service -n 3 --no-pager -o cat | grep -F "$DOMAINE" || true
fi
# Réglages de l'accès, réécrits d'un bloc avant la première section.
grep -vE '^#? ?(public_url|cert_path|key_path|tunnel) = ' "$BASE/config.toml" > "$BASE/config.toml.neuf"
AJOUT=""
[ "$MODE" = tor ] || AJOUT="public_url = \"$URL\""
[ "$MODE" != port ] || AJOUT="$AJOUT
cert_path = \"$BASE/certificat/certificat.pem\"
key_path = \"$BASE/certificat/cle.pem\""
if [ -n "$AJOUT" ]; then
    A="$AJOUT" awk '!f && /^\[/ { print ENVIRON["A"] "\n"; f = 1 } { print }' "$BASE/config.toml.neuf" > "$BASE/config.toml.neuf2"
    mv "$BASE/config.toml.neuf2" "$BASE/config.toml.neuf"
fi
# Adresse et prise du public, dans la partie [public] : les autres réglages de cette partie sont gardés.
if [ -n "$ONION_PUBLIC" ]; then
    grep -qE '^\[public\]' "$BASE/config.toml.neuf" || printf '\n# Place offerte aux inconnus (docs/RELAY.md). Ouvrir, refermer : declined-relay public on | off\n[public]\n' >> "$BASE/config.toml.neuf"
    A="onion = \"$ONION_PUBLIC\"
socket = \"$BASE/porte-public/public.sock\"" awk '
        /^\[/ { dedans = /^\[public\]/ }
        dedans && /^(onion|socket|bind) *=/ { next }
        { print }
        /^\[public\]/ { print ENVIRON["A"] }' "$BASE/config.toml.neuf" > "$BASE/config.toml.neuf2"
    mv "$BASE/config.toml.neuf2" "$BASE/config.toml.neuf"
fi
cp -p "$BASE/config.toml" "$BASE/config.toml.avant"
cat -s "$BASE/config.toml.neuf" > "$BASE/config.toml.neuf2"   # sans quoi une ligne vide s'ajoute à chaque passage
mv "$BASE/config.toml.neuf2" "$BASE/config.toml"
rm -f "$HOME/declined-relais/config.toml.neuf"

for s in declined-porte.socket declined-porte.service declined-relay.service declined-tunnel.socket declined-tunnel.service; do systemctl --user stop "$s" 2>/dev/null || true; done
for s in declined-porte.socket declined-tunnel.socket; do systemctl --user disable "$s" >/dev/null 2>&1 || true; done
[ "$MODE" = port ] || systemctl --user disable --now declined-nom.timer >/dev/null 2>&1 || true
case "$MODE" in
    port)
        systemctl --user enable --now declined-porte.socket >/dev/null 2>&1 || stop "le port $PORT_WEB ou 7842 est déjà pris sur cette machine. Choisis-en un autre avec --port-web."
        [ -n "$CERT" ] || systemctl --user enable --now declined-nom.timer >/dev/null 2>&1
        ;;
    tunnel) systemctl --user enable --now declined-tunnel.socket >/dev/null 2>&1 || stop "le port local 18943 est déjà pris." ;;
esac

info "5/5 Relais"
systemctl --user restart declined-relay.service
sleep 2
curl -sS -m 5 --unix-socket "$BASE/porte/relais.sock" http://relais/ping -o /dev/null || stop "le relais ne démarre pas. Regarde : journalctl --user -u declined-relay"
if [ "$MODE" = port ]; then
    systemctl --user restart declined-porte.service || stop "la porte publique ne démarre pas. Regarde : journalctl --user -u declined-porte"
fi
cat > "$BASE/appairer.sh" <<'FIN'
#!/usr/bin/env bash
# Affiche une ligne à coller dans l'appli (Paramètres, Relais et réseau). Elle sert une seule fois.
cd "$(dirname "$(readlink -f "$0")")" && exec ./bin/declined-relay --config config.toml pair "$@"
FIN
install -m 0700 "$ICI/verifier.sh" "$BASE/verifier.sh"
install -m 0700 "$ICI/revenir.sh" "$BASE/revenir.sh"
chmod 0700 "$BASE/appairer.sh"
vert "Le relais tourne."
case "$OUVERT" in
    oui)
        echo
        "$BASE/bin/declined-relay" --config "$BASE/config.toml" public on
        ;;
    non)
        # D'abord fermer, puis arrêter leur Tor. L'adresse et ses clés restent : rouvrir rend la même.
        "$BASE/bin/declined-relay" --config "$BASE/config.toml" public off >/dev/null
        systemctl --user disable --now declined-tor-public.service >/dev/null 2>&1 || true
        echo "Fermé aux inconnus. Rien ne change pour tes amis."
        ;;
esac

MOI="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for (i=1;i<NF;i++) if ($i=="src") {print $(i+1); exit}}')"
echo; echo "Ce qu'il te reste à faire :"
case "$MODE" in
    port) cat <<FIN
  1. Sur ta box, rubrique « redirection de ports » (ou NAT/PAT), ajoute ces deux lignes :
         TCP  $PORT_BOX  vers  ${MOI:-cette machine}  port $PORT_WEB
         UDP  7842 vers  ${MOI:-cette machine}  port 7842
     Donne aussi à cette machine une adresse fixe (« bail DHCP statique »).
  2. Depuis un téléphone en 4G/5G, Wi-Fi coupé, ouvre  $URL  : « Iroh Relay » doit s'afficher, sans alerte.
FIN
    ;;
    tunnel) cat <<FIN
  1. Fais arriver ton tunnel sur  http://127.0.0.1:18943 . Avec Tailscale (PORT : 443, 8443 ou 10000) :
         tailscale funnel --bg --https=PORT http://127.0.0.1:18943
  2. Depuis un téléphone en 4G/5G, ouvre  $URL  : « Iroh Relay » doit s'afficher, sans alerte.
FIN
    ;;
    tor) echo "  1. Rien sur la box. L'adresse met une à deux minutes à être connue de Tor." ;;
esac
echo "  3. Contrôler :            ~/declined-relais/verifier.sh"
echo "  4. Relier ton appli :     ~/declined-relais/appairer.sh"
[ "$(loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null)" = yes ] \
    || printf '\n\033[33mAttention\033[0m : pour que le relais tourne sans session ouverte, un administrateur doit lancer une fois :\n    sudo loginctl enable-linger %s\n' "$(id -un)"
