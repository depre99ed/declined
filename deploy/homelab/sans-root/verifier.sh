#!/usr/bin/env bash
# Contrôle le relais Declined installé par installer.sh : il tourne, il est bien enfermé, et on peut le joindre.
# Ne modifie rien.
set -uo pipefail
BASE="$HOME/declined-relais"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
ECHECS=0
ok() { printf '  \033[32mOK\033[0m      %s\n' "$*"; }
ko() { printf '  \033[31mÉCHEC\033[0m   %s\n' "$*"; ECHECS=$((ECHECS + 1)); }
voir() { printf '  \033[33mÀ VOIR\033[0m  %s\n' "$*"; }
lire() { sed -n "s/^$1 = \"\{0,1\}\([^\"]*\)\"\{0,1\}.*/\1/p" "$BASE/config.toml" | head -n 1; }
actif() { systemctl --user is-active -q "$1"; }
[ -f "$BASE/config.toml" ] || { echo "Aucun relais dans $BASE."; exit 1; }
URL="$(lire public_url)"
if [ -z "$URL" ]; then MODE=tor; elif [ -n "$(lire cert_path)" ]; then MODE=port; else MODE=tunnel; fi

echo "== En marche (mode « $MODE »)"
actif declined-relay.service && ok "relais" || ko "relais arrêté : journalctl --user -u declined-relay"
curl -s -m 5 --unix-socket "$BASE/porte/relais.sock" http://relais/ping -o /dev/null && ok "il répond" || ko "il ne répond pas"
actif declined-tor.service && ok "Tor" || ko "Tor arrêté : journalctl --user -u declined-tor"
[ "$(loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null)" = yes ] && ok "démarre avec la machine" || ko "s'arrêtera avec ta session : sudo loginctl enable-linger $(id -un)"

echo "== Enfermé"
PID="$(systemctl --user show declined-relay.service -p MainPID --value)"
if [ "${PID:-0}" -gt 0 ] && [ -r "/proc/$PID/net/dev" ]; then
    CARTES="$(awk -F: 'NR>2 {gsub(/ /,"",$1); print $1}' "/proc/$PID/net/dev" | grep -vx lo | tr '\n' ' ')"
    [ -z "$CARTES" ] && ok "aucune carte réseau : il ne peut joindre ni ta maison, ni Internet" || ko "il voit des cartes réseau : $CARTES"
    [ "$(awk 'NR>1' "/proc/$PID/net/route" | wc -l)" -eq 0 ] && ok "aucune route vers l'extérieur" || ko "il a une route vers l'extérieur"
    # Une prise de la machine suffirait à sortir, même sans carte réseau : le relais n'en tient aucune.
    TENUES="$(ls -l "/proc/$PID/fd" 2>/dev/null | sed -n 's/.*socket:\[\([0-9]*\)\].*/\1/p' | sort -u)"
    DEHORS="$(cat /proc/net/tcp /proc/net/tcp6 /proc/net/udp /proc/net/udp6 2>/dev/null | awk '{print $10}' | sort -u)"
    [ -z "$(comm -12 <(printf '%s\n' "$TENUES") <(printf '%s\n' "$DEHORS") | grep -v '^0*$')" ] && ok "aucune prise réseau de la machine entre ses mains" || ko "il tient une prise réseau de la machine : réinstalle avec la dernière version"
    VUS=""
    for v in run/tailscale run/dbus run/docker.sock run/user srv mnt media; do
        [ -z "$(ls -A "/proc/$PID/root/$v" 2>/dev/null)" ] || VUS="$VUS /$v"
    done
    [ -z "$VUS" ] && ok "les autres programmes et disques lui sont cachés" || ko "il voit encore :$VUS"
else
    ko "impossible de regarder le relais de l'intérieur"
fi
[ "$(systemctl --user show declined-relay.service -p ProtectHome --value)" = tmpfs ] && ok "ton dossier personnel lui est caché" || ko "il peut voir ton dossier personnel"

if [ "$MODE" = port ]; then
    echo "== Ports, nom et certificat"
    actif declined-porte.socket && actif declined-porte.service && ok "ports ouverts sur cette machine" || ko "ports fermés : systemctl --user status declined-porte.socket"
    if [ -s "$BASE/nom/jeton" ] || [ -f "$BASE/nom/compte.json" ]; then
        actif declined-nom.timer && ok "certificat renouvelé tout seul" || ko "le nom n'est plus tenu à jour : systemctl --user enable --now declined-nom.timer"
        FIN="$(awk '{print $3}' "$BASE/certificat/validite" 2>/dev/null)"
        RESTE=$(( (${FIN:-0} - $(date +%s)) / 86400 ))
        [ "$RESTE" -gt 7 ] && ok "certificat valable encore $RESTE jours" || ko "certificat bientôt fini ou absent : systemctl --user start declined-nom, puis journalctl --user -u declined-nom"
        [ -s "$BASE/nom/jeton" ] || voir "sans jeton DuckDNS : si ta box change d'adresse Internet, corrige-la sur duckdns.org"
    else
        voir "certificat fourni par toi : à renouveler toi-même"
    fi
fi
if [ "$MODE" = tunnel ]; then
    echo "== Tunnel"
    curl -s -m 5 http://127.0.0.1:18943/ping -o /dev/null && ok "entrée locale du tunnel" || ko "l'entrée locale ne répond pas : systemctl --user status declined-tunnel.socket"
fi
if [ "$MODE" != tor ]; then
    HOTE="$(printf '%s' "$URL" | sed -E 's|^https://([^:/]*).*|\1|')"
    ADR="$(getent ahostsv4 "$HOTE" | awk 'NR==1 {print $1}')"
    [ -n "$ADR" ] && ok "$HOTE existe" || ko "$HOTE est inconnu d'Internet"
    if curl -s -m 8 "$URL/ping" -o /dev/null; then
        ok "$URL répond, certificat valable"
    else
        voir "$URL ne répond pas depuis cette machine."
        echo "            Certaines box ne savent pas se rappeler elles-mêmes. Pour en être sûr, ouvre $URL"
        echo "            sur un téléphone en 4G/5G, Wi-Fi coupé. S'il ne répond pas non plus, revois la redirection."
    fi
fi
echo
if [ "$ECHECS" -eq 0 ]; then echo "Aucun échec."; else echo "$ECHECS problème(s) à corriger."; exit 1; fi
