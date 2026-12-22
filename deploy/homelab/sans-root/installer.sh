#!/usr/bin/env bash
# Installe (ou met à jour) le relais Declined et Tor SANS droits d'administrateur, dans ~/declined-relais.
# Aucun port n'est ouvert : le relais n'est joignable que par son adresse .onion.
# Peut être relancé sans risque : adresse, clés, messages et réglages sont gardés.
#
#   ./installer.sh                 à côté du programme « declined-relay »
#   ./installer.sh --desinstaller  arrête et retire tout, messages en attente compris
set -euo pipefail
umask 077
ICI="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
BASE="$HOME/declined-relais"
UNITES="$HOME/.config/systemd/user"
SERVICES=(declined-relay.service declined-tor.service)

# Paquet officiel de l'équipe Tor. Empreinte lue dans la liste signée par « Tor Browser Developers »
# (EF6E 286D DA85 EA2A 4BA7 DE68 4E2C 6E87 9329 8290). Changer de version : vérifier cette signature d'abord.
TOR_VERSION=16.0.4
TOR_EMPREINTE=a5ac5838df392c793e98170ff86b4de01d85e9ac11a6471e5c8b6b60c83fc6c7

stop() { printf '\033[31mErreur : %s\033[0m\n' "$*" >&2; exit 1; }
info() { printf '\n== %s\n' "$*"; }
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"

[ "$(id -u)" -ne 0 ] || stop "à lancer avec ton compte normal, sans sudo."
systemctl --user show-environment >/dev/null 2>&1 || stop "systemd n'est pas disponible pour ce compte."

if [ "${1:-}" = --desinstaller ]; then
    systemctl --user disable --now "${SERVICES[@]}" 2>/dev/null || true
    for s in "${SERVICES[@]}"; do rm -f "$UNITES/$s"; done
    systemctl --user daemon-reload
    rm -rf "$BASE"
    echo "Relais retiré. L'adresse .onion est perdue pour toujours."
    exit 0
fi

[ -f "$ICI/declined-relay" ] || stop "le programme declined-relay doit être à côté de ce script."
systemd-run --user --wait --pipe -q -p PrivateNetwork=yes -p PrivateUsers=yes -p ProtectHome=tmpfs true \
    || stop "ce Linux ne permet pas d'enfermer un service sans droits d'administrateur. Utilise ../install.sh."

info "1/4 Fichiers"
mkdir -p "$BASE"/{bin,tor,tor-donnees,donnees,porte} "$UNITES"
install -m 0700 "$ICI/declined-relay" "$BASE/bin/declined-relay.neuf"
mv -f "$BASE/bin/declined-relay.neuf" "$BASE/bin/declined-relay"
for s in "${SERVICES[@]}"; do install -m 0644 "$ICI/$s" "$UNITES/$s"; done
sed "s|DOSSIER|$BASE|g" "$ICI/torrc" > "$BASE/torrc"

info "2/4 Tor $TOR_VERSION"
if [ "$(cat "$BASE/tor/VERSION" 2>/dev/null)" != "$TOR_VERSION" ]; then
    T="$(mktemp -d)"
    trap 'rm -rf "$T"' EXIT
    curl -fsS --proto '=https' -o "$T/tor.tar.gz" \
        "https://dist.torproject.org/torbrowser/$TOR_VERSION/tor-expert-bundle-linux-x86_64-$TOR_VERSION.tar.gz"
    echo "$TOR_EMPREINTE  $T/tor.tar.gz" | sha256sum -c --quiet || stop "empreinte de Tor inattendue, rien n'est installé."
    mkdir "$T/x"
    tar -xzf "$T/tor.tar.gz" -C "$T/x" --no-same-owner tor/tor tor/libcrypto.so.3 tor/libssl.so.3 tor/libevent-2.1.so.7
    systemctl --user stop declined-tor.service 2>/dev/null || true
    install -m 0700 "$T"/x/tor/* "$BASE/tor/"
    echo "$TOR_VERSION" > "$BASE/tor/VERSION"
fi
LD_LIBRARY_PATH="$BASE/tor" "$BASE/tor/tor" --version | head -n 1

info "3/4 Adresse .onion"
systemctl --user daemon-reload
systemctl --user enable "${SERVICES[@]}" >/dev/null 2>&1
systemctl --user restart declined-tor.service
ONION=""
for _ in $(seq 1 30); do
    ONION="$(cat "$BASE/tor-donnees/onion/hostname" 2>/dev/null || true)"
    printf '%s' "$ONION" | grep -Eq '^[a-z2-7]{56}\.onion$' && break
    ONION=""
    sleep 1
done
[ -n "$ONION" ] || stop "Tor n'a pas donné d'adresse. Regarde : journalctl --user -u declined-tor"

info "4/4 Relais"
if [ ! -f "$BASE/config.toml" ]; then
    cat > "$BASE/config.toml.neuf" <<FIN
# Relais Declined, sans port ouvert. Tous les réglages : ./bin/declined-relay example-config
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
systemctl --user restart declined-relay.service
sleep 2
curl -sS -m 5 --unix-socket "$BASE/porte/relais.sock" http://relais/ -o /dev/null || stop "le relais ne démarre pas. Regarde : journalctl --user -u declined-relay"
cat > "$BASE/appairer.sh" <<'FIN'
#!/usr/bin/env bash
# Affiche une ligne à coller dans l'appli (Paramètres, Relais et réseau). Elle sert une seule fois.
cd "$(dirname "$(readlink -f "$0")")" && exec ./bin/declined-relay --config config.toml pair
FIN
chmod 0700 "$BASE/appairer.sh"
printf '\n\033[32mLe relais tourne, sans aucun port ouvert.\033[0m\n'
echo "L'adresse met une à deux minutes à être connue de Tor."
echo "Pour relier ton appli :  ~/declined-relais/appairer.sh"
[ "$(loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null)" = yes ] \
    || echo "Attention : pour qu'il tourne sans session ouverte, un administrateur doit lancer : loginctl enable-linger $(id -un)"
