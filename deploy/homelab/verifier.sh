#!/usr/bin/env bash
# Vérifie que le relais tourne ET qu'il est bien enfermé.
#   sudo ./verifier.sh                 contrôles de base
#   sudo ./verifier.sh --isolement     + essai réel : un conteneur jetable (image busybox,
#                                        téléchargée depuis Docker Hub) sur les mêmes réseaux
#                                        tente de joindre ta box et ce HomeLab (doit échouer)
#                                        puis Internet.
set -uo pipefail
cd "$(dirname "$(readlink -f "$0")")"

ok() { printf '  \033[32mOK\033[0m   %s\n' "$*"; }
ko() { printf '  \033[31mÉCHEC\033[0m %s\n' "$*"; ECHECS=$((ECHECS + 1)); }
ECHECS=0

[ "$(id -u)" -eq 0 ] || { echo "Lance ce script avec sudo."; exit 1; }

FICHIERS="$(sed -n 's/^COMPOSE_FILE=//p' .env 2>/dev/null)"
PORT=true; ONION=false
case "$FICHIERS" in *port*) ;; *onion*) PORT=false ;; esac
case "$FICHIERS" in *onion*) ONION=true ;; esac

echo "== Pare-feu"
if nft list table inet declined_relay >/dev/null 2>&1; then ok "table nftables declined_relay chargée"; else ko "pare-feu absent : sudo systemctl restart declined-relay-firewall"; fi
systemctl is-enabled declined-relay-firewall.service >/dev/null 2>&1 && ok "pare-feu rechargé à chaque démarrage" || ko "pare-feu non activé au démarrage"

# controler <conteneur> <utilisateur> <réseaux attendus, triés>
controler() {
    echo "== Conteneur $1"
    I() { docker inspect -f "$1" "$C" 2>/dev/null; }
    C="$1"
    [ "$(I '{{.State.Running}}')" = "true" ] && ok "en marche" || ko "arrêté"
    [ "$(I '{{.State.Health.Status}}')" = "healthy" ] && ok "répond (healthcheck)" || ko "ne répond pas (docker compose logs)"
    [ "$(I '{{.Config.User}}')" = "$2" ] && ok "utilisateur non-root $2" || ko "utilisateur inattendu : $(I '{{.Config.User}}')"
    [ "$(I '{{.HostConfig.ReadonlyRootfs}}')" = "true" ] && ok "système de fichiers en lecture seule" || ko "système de fichiers modifiable"
    [ "$(I '{{.HostConfig.CapDrop}}')" = "[ALL]" ] && ok "aucune capacité Linux" || ko "capacités : $(I '{{.HostConfig.CapDrop}}')"
    I '{{.HostConfig.SecurityOpt}}' | grep -q "no-new-privileges" && ok "no-new-privileges" || ko "no-new-privileges absent"
    [ "$(I '{{.HostConfig.Privileged}}')" = "false" ] && ok "non privilégié" || ko "conteneur PRIVILÉGIÉ"
    reseaux="$(I '{{range $k, $v := .NetworkSettings.Networks}}{{$k}}{{"\n"}}{{end}}' | sed '/^$/d' | sort | tr '\n' ' ')"
    [ "$reseaux" = "$3 " ] && ok "réseaux : $3" || ko "réseaux inattendus : $reseaux"
}

R=""
[ "$ONION" = true ] && R="declined-onion-net"
[ "$PORT" = true ] && R="declined-net${R:+ }$R"
controler declined-relay 65532:65532 "$R"
if [ "$PORT" = true ]; then
    if docker port declined-relay 2>/dev/null | grep -vqE '^(8443/tcp|7842/udp) '; then ko "un port inattendu est publié"; else ok "seuls 8443/tcp et 7842/udp sont publiés"; fi
elif [ -n "$(docker port declined-relay 2>/dev/null)" ]; then ko "un port est publié alors que le mode est « onion »"; else ok "aucun port publié"; fi

if [ "$ONION" = true ]; then
    controler declined-tor 65533:65533 "declined-onion-net declined-tor-net"
    [ -z "$(docker port declined-tor 2>/dev/null)" ] && ok "aucun port publié" || ko "Tor publie un port"
    [ "$(docker network inspect -f '{{.Internal}}' declined-onion-net 2>/dev/null)" = "true" ] && ok "réseau Tor-relais sans sortie" || ko "le réseau declined-onion-net a une sortie"
    adresse="$(docker exec declined-tor cat /var/lib/tor/declined/hostname 2>/dev/null)"
    grep -q "^onion = \"$adresse\"" config.toml && ok "config.toml connaît la bonne adresse .onion" || ko "adresse .onion absente ou différente dans config.toml : relance install.sh"
    docker logs declined-tor 2>&1 | grep -q "Bootstrapped 100%" && ok "Tor est connecté" || ko "Tor n'est pas (encore) connecté : docker compose logs tor"
    systemctl is-enabled declined-tor-maj.timer >/dev/null 2>&1 && ok "mise à jour hebdomadaire de Tor activée" || ko "mise à jour de Tor non activée"
fi

if [ "${1:-}" = "--isolement" ]; then
    passerelle="$(ip route | awk '/^default/ {print $3; exit}')"
    hote="$(ip route get 1.1.1.1 2>/dev/null | awk '{for (i=1;i<=NF;i++) if ($i=="src") {print $(i+1); exit}}')"
    # isolement <réseau> <Internet attendu : oui/non>
    isolement() {
        echo "== Essai d'isolement réel : $1"
        essai() { docker run --rm --network "$RESEAU" --cap-drop ALL busybox:stable nc -z -w 3 "$1" "$2" >/dev/null 2>&1; }
        RESEAU="$1"
        for cible in "$passerelle:80" "$passerelle:443" "$hote:22" "$hote:80"; do
            [ -z "${cible%%:*}" ] && continue
            if essai "${cible%%:*}" "${cible##*:}"; then ko "ce réseau JOINT $cible"; else ok "bloqué vers $cible"; fi
        done
        if essai 9.9.9.9 443; then
            [ "$2" = oui ] && ok "Internet joignable" || ko "Internet joignable, alors que ce réseau doit être fermé"
        else
            [ "$2" = oui ] && ko "Internet injoignable" || ok "aucun accès à Internet"
        fi
    }
    [ "$PORT" = true ] && isolement declined-net oui
    [ "$ONION" = true ] && { isolement declined-tor-net oui; isolement declined-onion-net non; }
fi

echo
if [ "$ECHECS" -eq 0 ]; then echo "Tout est bon."; else echo "$ECHECS problème(s) à corriger."; exit 1; fi
