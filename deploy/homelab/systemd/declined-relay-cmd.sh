#!/usr/bin/env bash
# Variante systemd : lance une commande du relais avec la MÊME identité éphémère que le
# service (sinon il ne pourrait pas lire les fichiers créés).
#   sudo ./declined-relay-cmd.sh pair
#   sudo ./declined-relay-cmd.sh status
#   sudo ./declined-relay-cmd.sh node-id
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "Lance ce script avec sudo."; exit 1; }
exec systemd-run --quiet --pipe --wait --collect \
    -p DynamicUser=yes -p User=declined-relay \
    -p StateDirectory=declined-relay -p ConfigurationDirectory=declined-relay \
    -p Environment=DECLINED_RELAY_CONFIG=/etc/declined-relay/config.toml \
    -p NoNewPrivileges=yes -p PrivateNetwork=yes \
    /usr/local/bin/declined-relay "$@"
