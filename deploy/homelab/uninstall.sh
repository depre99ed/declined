#!/usr/bin/env bash
# Désinstalle le relais Declined du HomeLab.
#
#   sudo ./uninstall.sh                    arrête et retire le relais, GARDE les données
#   sudo ./uninstall.sh --effacer-donnees  efface aussi les messages en attente, les clés et
#                                          l'adresse .onion (elle ne pourra pas être retrouvée)
#
# Pense ensuite à SUPPRIMER la redirection de port sur ta box (TCP 443 et UDP 7842).
set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")"

EFFACER=false
case "${1:-}" in
    --effacer-donnees) EFFACER=true ;;
    "") ;;
    *) echo "option inconnue : $1"; exit 1 ;;
esac

[ "$(id -u)" -eq 0 ] || { echo "Lance ce script avec sudo."; exit 1; }

echo "== Arrêt du conteneur"
if [ "$EFFACER" = true ]; then
    printf 'Effacer DÉFINITIVEMENT les messages en attente, les clés du relais et son adresse .onion ? Tape OUI : '
    read -r reponse
    if [ "$reponse" = "OUI" ]; then
        docker compose down --volumes --remove-orphans || true
        # Volumes d'un mode essayé avant puis quitté.
        docker volume rm declined-relay-data declined-tor-data 2>/dev/null || true
        echo "Données effacées."
    else
        echo "Annulé : les données sont conservées."
        docker compose down --remove-orphans || true
    fi
else
    docker compose down --remove-orphans || true
    echo "Données conservées dans le volume Docker « declined-relay-data » (et « declined-tor-data » pour l'adresse .onion)."
fi
docker image rm declined-relay:local declined-tor:local 2>/dev/null || true
systemctl disable --now declined-tor-maj.timer 2>/dev/null || true
rm -f /etc/systemd/system/declined-tor-maj.timer /etc/systemd/system/declined-tor-maj.service .env

# Le pare-feu est retiré APRÈS l'arrêt du conteneur (jamais de conteneur sans pare-feu).
echo "== Retrait du pare-feu"
systemctl disable --now declined-relay-firewall.service 2>/dev/null || true
nft delete table inet declined_relay 2>/dev/null || true
rm -f /etc/systemd/system/declined-relay-firewall.service /etc/declined-relay/declined-relay.nft
rmdir /etc/declined-relay 2>/dev/null || true
systemctl daemon-reload

cat <<'FIN'

Relais désinstallé.
IMPORTANT, si un port était ouvert : sur l'interface de ta box, supprime maintenant les redirections
  TCP 443 -> HomeLab:8443   et   UDP 7842 -> HomeLab:7842
(et, si tu ne t'en sers plus, le bail DHCP fixe et le nom DuckDNS).
FIN
