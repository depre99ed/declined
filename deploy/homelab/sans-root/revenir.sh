#!/usr/bin/env bash
# Remet la version du relais d'avant la dernière mise à jour (mise de côté par installer.sh dans avant/).
# Adresses, clés, boîtes et messages de tes amis sont gardés. Les inconnus sont déconnectés, et leurs messages en
# attente sont perdus si la version d'avant ne connaît pas les boîtes publiques.
set -euo pipefail
umask 077
stop() { printf '\033[31mErreur : %s\033[0m\n' "$*" >&2; exit 1; }
BASE="$HOME/declined-relais"
UNITES="$HOME/.config/systemd/user"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
[ -x "$BASE/avant/declined-relay" ] && [ -f "$BASE/avant/config.toml" ] || stop "aucune version d'avant dans $BASE/avant."
"$BASE/avant/declined-relay" --version

systemctl --user disable --now declined-tor-public.service >/dev/null 2>&1 || true
systemctl --user stop declined-porte.service declined-relay.service 2>/dev/null || true
install -m 0700 "$BASE/avant/declined-relay" "$BASE/bin/declined-relay.neuf"
mv -f "$BASE/bin/declined-relay.neuf" "$BASE/bin/declined-relay"
# La configuration d'avant : une ancienne version refuse la partie [public].
cp -p "$BASE/avant/config.toml" "$BASE/config.toml"
for f in torrc verifier.sh; do [ ! -f "$BASE/avant/$f" ] || cp -p "$BASE/avant/$f" "$BASE/$f"; done
[ -f "$BASE/avant/unites/declined-tor-public.service" ] || rm -f "$UNITES/declined-tor-public.service"
cp -p "$BASE"/avant/unites/* "$UNITES/"
systemctl --user daemon-reload
systemctl --user start declined-relay.service
sleep 2
curl -sS -m 5 --unix-socket "$BASE/porte/relais.sock" http://relais/ping -o /dev/null || stop "le relais ne démarre pas. Regarde : journalctl --user -u declined-relay"
! systemctl --user is-enabled -q declined-porte.socket 2>/dev/null || systemctl --user restart declined-porte.service
echo "Version d'avant remise en marche. Contrôle : $BASE/verifier.sh"
