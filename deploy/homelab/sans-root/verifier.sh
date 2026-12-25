#!/usr/bin/env bash
# Contrôle le relais Declined installé par installer.sh : il tourne, il est bien enfermé, et on peut le joindre.
# Ne modifie rien. Les adresses .onion sont essayées pour de vrai, à travers Tor : une à deux minutes.
#   ./verifier.sh --rapide     sans cet essai
set -uo pipefail
BASE="$HOME/declined-relais"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
ECHECS=0
ok() { printf '  \033[32mOK\033[0m      %s\n' "$*"; }
ko() { printf '  \033[31mÉCHEC\033[0m   %s\n' "$*"; ECHECS=$((ECHECS + 1)); }
voir() { printf '  \033[33mÀ VOIR\033[0m  %s\n' "$*"; }
lire() { sed -n "s/^$1 = \"\{0,1\}\([^\"]*\)\"\{0,1\}.*/\1/p" "$BASE/config.toml" | head -n 1; }
actif() { systemctl --user is-active -q "$1"; }
public() { awk -v c="$1" '/^\[/ { p = /^\[public\]/ } p && $1 == c { gsub(/^[^"]*"|".*$/, ""); print; exit }' "$BASE/config.toml"; }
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

ONION="$(lire onion)" ONION_PUBLIC="$(public onion)"
OUVERT=non
"$BASE/bin/declined-relay" --config "$BASE/config.toml" public status 2>/dev/null | grep -q '^Service public : OUVERT' && OUVERT=oui
if [ -n "$ONION_PUBLIC" ]; then
    echo "== Place des inconnus"
    [ "$ONION_PUBLIC" != "$ONION" ] && ok "leur adresse n'est pas celle de tes amis" || ko "leur adresse est celle de tes amis"
    if [ "$OUVERT" = oui ]; then
        ok "ouverte"
        actif declined-tor-public.service && ok "leur Tor" || ko "leur Tor est arrêté : systemctl --user start declined-tor-public"
        curl -s -m 5 --unix-socket "$BASE/porte-public/public.sock" http://relais/ping -o /dev/null && ok "le relais répond à leur entrée" || ko "le relais ne répond pas à leur entrée"
        PIDT="$(systemctl --user show declined-tor-public.service -p MainPID --value)"
        if [ "${PIDT:-0}" -gt 0 ] && [ -d "/proc/$PIDT/root$BASE/tor" ]; then
            [ -z "$(ls -A "/proc/$PIDT/root$BASE/porte" "/proc/$PIDT/root$BASE/tor-donnees" 2>/dev/null)" ] && ok "leur Tor ne voit ni la prise ni les clés de tes amis" || ko "leur Tor voit la prise ou les clés de tes amis"
        else
            ko "impossible de regarder leur Tor de l'intérieur"
        fi
    else
        ok "fermée"
    fi
fi

# Un relais « actif » dont l'adresse .onion est morte s'est déjà vu : seul un vrai passage par Tor le dit. Un troisième
# Tor, le temps de l'essai, sans rien publier, enfermé comme les autres.
if [ "${1:-}" != --rapide ]; then
    echo "== Adresses .onion, essayées à travers Tor (une à deux minutes)"
    ESSAI="$(mktemp -d "$BASE/essai-tor.XXXXXX")"
    # Une prise Unix ; un curl d'avant la 7.84 ne sait pas s'en servir : un port de cette machine, le temps de l'essai.
    if printf '7.84\n%s\n' "$(curl --version | awk 'NR==1 {print $2}')" | sort -CV; then
        PRISE="unix:$ESSAI/prise" PAR="socks5h://localhost$ESSAI/prise"
    else
        PRISE="127.0.0.1:$((20000 + RANDOM % 20000))"; PAR="socks5h://$PRISE"
    fi
    finir() { systemctl --user stop declined-essai-tor.service >/dev/null 2>&1; case "$ESSAI" in "$BASE"/essai-tor.*) rm -rf "$ESSAI" ;; esac; }
    trap finir EXIT
    : > "$ESSAI/torrc"   # Tor refuse /dev/null : il lui faut un vrai fichier, même vide
    systemctl --user stop declined-essai-tor.service >/dev/null 2>&1
    if systemd-run --user -q --collect --unit=declined-essai-tor -p PrivateUsers=yes -p PrivateTmp=yes -p ProtectSystem=strict -p ProtectHome=tmpfs \
        -p "BindReadOnlyPaths=$BASE/tor" -p "BindPaths=$ESSAI" -p NoNewPrivileges=yes -p MemoryMax=256M -p UMask=0077 -p "Environment=LD_LIBRARY_PATH=$BASE/tor" \
        "$BASE/tor/tor" -f "$ESSAI/torrc" --defaults-torrc "$ESSAI/torrc" --DataDirectory "$ESSAI/donnees" --SocksPort "$PRISE" --Log "notice stdout"; then
        # Un essai qui n'a pas démarré n'accuse pas l'adresse.
        PRET=non
        for _ in $(seq 1 60); do
            systemctl --user is-active -q declined-essai-tor.service || break
            journalctl --user -u declined-essai-tor.service --since "-3 min" -o cat --no-pager 2>/dev/null | grep -q 'Bootstrapped 100%' && { PRET=oui; break; }
            sleep 1
        done
        entree() {
            for _ in 1 2 3 4; do
                [ "$(curl -s -m 40 --proxy "$PAR" "http://$1/ping" -o /dev/null -w '%{http_code}')" = 200 ] && return 0
                sleep 5
            done
            return 1
        }
        if [ "$PRET" = non ]; then
            voir "l'essai à travers Tor n'a pas démarré : les adresses .onion n'ont pas été essayées. Relance dans une minute."
        else
        entree "$ONION" && ok "adresse de tes amis joignable par Tor" || ko "adresse de tes amis injoignable par Tor. Essaie : systemctl --user restart declined-tor"
        if [ -n "$ONION_PUBLIC" ] && [ "$OUVERT" = oui ]; then
            entree "$ONION_PUBLIC" && ok "adresse des inconnus joignable par Tor" || ko "adresse des inconnus injoignable par Tor. Essaie : systemctl --user restart declined-tor-public"
        fi
        fi
    else
        voir "l'essai à travers Tor n'a pas pu démarrer"
    fi
fi
echo
if [ "$ECHECS" -eq 0 ]; then echo "Aucun échec."; else echo "$ECHECS problème(s) à corriger."; exit 1; fi
