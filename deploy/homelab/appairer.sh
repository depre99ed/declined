#!/usr/bin/env bash
# Crée un code d'appairage à usage unique (valable 15 minutes) pour l'appli Declined.
#   sudo ./appairer.sh            (ou  --minutes 30)
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
exec docker compose exec -T declined-relay /declined-relay pair "$@"
