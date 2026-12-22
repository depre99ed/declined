#!/usr/bin/env bash
# Installe (ou met à jour) le relais Declined sur le HomeLab, avec son pare-feu.
# Peut être relancé sans risque : il garde les réglages, les messages et l'adresse .onion.
#
#   sudo ./install.sh --mode onion                                       aucun port ouvert, Tor seulement
#   sudo ./install.sh --mode port     --domaine monrelais.duckdns.org    port ouvert, sans Tor
#   sudo ./install.sh --mode les-deux --domaine monrelais.duckdns.org    les deux adresses
#   options :  --sans-quic           ne pas utiliser la découverte QUIC (UDP 7842)
#              --test-letsencrypt    certificat de test (pour un premier essai)
set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")"

rouge() { printf '\033[31m%s\033[0m\n' "$*"; }
vert() { printf '\033[32m%s\033[0m\n' "$*"; }
info() { printf '\n== %s\n' "$*"; }
stop() { rouge "Erreur : $*"; exit 1; }

DOMAINE=""
MODE=""
QUIC=true
PROD=true
while [ $# -gt 0 ]; do
    case "$1" in
        --mode) MODE="${2:-}"; shift 2 ;;
        --domaine|--domain) DOMAINE="${2:-}"; shift 2 ;;
        --sans-quic) QUIC=false; shift ;;
        --test-letsencrypt) PROD=false; shift ;;
        -h|--help) sed -n '2,11p' "$0"; exit 0 ;;
        *) stop "option inconnue : $1" ;;
    esac
done

[ "$(id -u)" -eq 0 ] || stop "lance ce script avec sudo."
command -v docker >/dev/null || stop "Docker n'est pas installé."
docker compose version >/dev/null 2>&1 || stop "le plugin « docker compose » est absent."
command -v nft >/dev/null || stop "nftables est absent :  sudo apt install nftables"
command -v systemctl >/dev/null || stop "systemd est requis pour charger le pare-feu au démarrage."

info "1/5 Mode"
# Sans --mode : celui déjà installé, sinon on demande.
if [ -z "$MODE" ] && [ -f .env ]; then
    case "$(sed -n 's/^COMPOSE_FILE=//p' .env)" in
        *port*onion*) MODE=les-deux ;;
        *onion*) MODE=onion ;;
        *port*) MODE=port ;;
    esac
elif [ -z "$MODE" ] && [ -f config.toml ]; then
    MODE=port   # installation faite avant l'arrivée du mode .onion
fi
if [ -z "$MODE" ]; then
    [ -t 0 ] || stop "indique le mode :  --mode onion | port | les-deux"
    cat <<'FIN'
  1) onion     Aucun port ouvert, adresse de la maison cachée. Tes amis doivent TOUS activer Tor.
               Les appels ne passent pas par ce relais.
  2) port      Un port ouvert sur la box, plus rapide. Ton adresse IP est connue de tes amis.
  3) les-deux  Ceux qui ont Tor passent par l'adresse .onion, les autres par le port.
FIN
    read -r -p "Ton choix (1, 2 ou 3) : " choix
    case "$choix" in 1) MODE=onion ;; 2) MODE=port ;; 3) MODE=les-deux ;; *) stop "choix inconnu" ;; esac
fi
case "$MODE" in
    onion) FICHIERS=docker-compose.yml:compose.onion.yml ;;
    port) FICHIERS=docker-compose.yml:compose.port.yml ;;
    les-deux) FICHIERS=docker-compose.yml:compose.port.yml:compose.onion.yml ;;
    *) stop "mode inconnu : $MODE (onion, port ou les-deux)" ;;
esac
# Lu par toutes les commandes « docker compose » lancées ici. Ne contient aucun secret.
printf 'COMPOSE_FILE=%s\n' "$FICHIERS" > .env
vert "Mode « $MODE »."

info "2/5 Configuration"
# regler clé valeur : change une ligne de config.toml, ou l'ajoute avant la première section.
regler() {
    if grep -q "^$1 = " config.toml; then
        sed -i "s|^$1 = .*|$1 = $2|" config.toml
    else
        sed -i "0,/^\[/s|^\[|$1 = $2\n\n&|" config.toml
    fi
}
lire() { sed -n "s/^$1 = \"\{0,1\}\([^\"]*\)\"\{0,1\}.*/\1/p" config.toml | head -n 1; }

NEUF=false
if [ -f config.toml ]; then
    echo "config.toml existe déjà : seuls les réglages du mode changent."
else
    cp config.docker.toml config.toml
    chmod 0644 config.toml
    NEUF=true
fi
if [ -n "$DOMAINE" ]; then
    printf '%s' "$DOMAINE" | grep -Eq '^[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?(\.[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?)+$' \
        || stop "nom de domaine invalide : $DOMAINE"
    regler domain "\"$DOMAINE\""
fi
if [ "$MODE" = onion ]; then
    regler tls '"onion"'
    regler quic_discovery false
else
    case "$(lire domain)" in
        ""|CHANGE-MOI*) stop "indique ton nom :  --domaine monrelais.duckdns.org" ;;
    esac
    if [ "$NEUF" = true ] || [ "$(lire tls)" = onion ]; then
        regler tls '"acme"'
        regler quic_discovery "$QUIC"
        regler acme_production "$PROD"
    fi
fi
[ "$MODE" = port ] && sed -i '/^onion = /d' config.toml

info "3/5 Pare-feu (isolement des conteneurs)"
install -d -m 0755 /etc/declined-relay
install -m 0644 declined-relay.nft /etc/declined-relay/declined-relay.nft
nft -c -f /etc/declined-relay/declined-relay.nft || stop "règles nftables refusées (version de nft trop ancienne ?)"
install -m 0644 declined-relay-firewall.service /etc/systemd/system/declined-relay-firewall.service
systemctl daemon-reload
systemctl enable declined-relay-firewall.service >/dev/null
systemctl restart declined-relay-firewall.service
nft list table inet declined_relay >/dev/null || stop "le pare-feu ne s'est pas chargé"
vert "Pare-feu chargé (table nftables « declined_relay »)."
if [ "$MODE" != onion ] && command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q "Status: active"; then
    echo "Note : UFW est actif. Docker publie le port 8443 sans passer par UFW (c'est voulu ici)."
fi

info "4/5 Construction et démarrage"
DECLINED_JOUR="$(date +%F)"
export DECLINED_JOUR
docker compose build --pull
if [ "$MODE" != port ]; then
    # Tor d'abord : il crée l'adresse, que le relais doit connaître pour démarrer.
    docker compose up -d --no-deps tor
    ONION=""
    for _ in $(seq 1 30); do
        ONION="$(docker compose exec -T tor cat /var/lib/tor/declined/hostname 2>/dev/null | tr -d '\r\n' || true)"
        printf '%s' "$ONION" | grep -Eq '^[a-z2-7]{56}\.onion$' && break
        ONION=""
        sleep 2
    done
    [ -n "$ONION" ] || stop "Tor n'a pas donné d'adresse. Regarde :  docker compose logs tor"
    regler onion "\"$ONION\""
    sed "s|DOSSIER|$PWD|" tor/declined-tor-maj.service > /etc/systemd/system/declined-tor-maj.service
    install -m 0644 tor/declined-tor-maj.timer /etc/systemd/system/declined-tor-maj.timer
    systemctl daemon-reload
    systemctl enable --now declined-tor-maj.timer >/dev/null
    vert "Tor est mis à jour tout seul chaque semaine."
else
    systemctl disable --now declined-tor-maj.timer 2>/dev/null || true
fi
# --remove-orphans : retire le conteneur Tor si on vient de quitter un mode .onion.
docker compose up -d --remove-orphans
# config.toml a pu changer sans que Docker le voie.
docker compose restart declined-relay

info "5/5 Vérification"
for _ in $(seq 1 30); do
    etat="$(docker inspect -f '{{.State.Health.Status}}' declined-relay 2>/dev/null || true)"
    [ "$etat" = "healthy" ] && break
    sleep 2
done
if [ "${etat:-}" = "healthy" ]; then
    vert "Le relais tourne."
else
    rouge "Le relais ne répond pas encore. Regarde :  docker compose logs --tail 50"
fi
echo "Identifiant du service boîte aux lettres : $(docker compose exec -T declined-relay /declined-relay node-id 2>/dev/null || echo '?')"

printf '\nÉtapes suivantes (détail dans docs/RELAY-DOCKER.md) :\n'
if [ "$MODE" = onion ]; then
    cat <<'FIN'
  1. Sur ta box : RIEN à ouvrir. S'il reste une redirection TCP 443 ou UDP 7842 vers ce HomeLab,
     supprime-la, ainsi que le nom DuckDNS devenu inutile (il montre l'adresse de la maison).
  2. Attendre 1 à 2 minutes que l'adresse soit publiée dans Tor.
FIN
else
    cat <<'FIN'
  1. Sur ta box : rediriger TCP 443 (externe) -> ce HomeLab, port 8443
                 (et UDP 7842 -> ce HomeLab, port 7842, si la découverte QUIC est active).
  2. Attendre ~1 minute que Let's Encrypt délivre le certificat :  docker compose logs -f
FIN
fi
cat <<'FIN'
  3. Créer un code d'appairage pour ton appli :   sudo ./appairer.sh
  4. Vérifier l'isolement :                       sudo ./verifier.sh --isolement
FIN
