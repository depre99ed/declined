# syntax=docker/dockerfile:1
# Programme Tor OFFICIEL, depuis le dépôt Debian tenu par le Tor Project
# (https://support.torproject.org/apt/tor-deb-repo/). Rien d'autre.

FROM debian:trixie-slim AS cle
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl gnupg
# L'empreinte attendue est écrite ici : une autre clé, même servie par le bon site, arrête tout.
RUN curl -fsSL https://deb.torproject.org/torproject.org/A3C4F0F979CAA22CDBA8F512EE8CBC9E886DDD89.asc -o /tor.asc \
 && test "$(gpg --show-keys --with-colons /tor.asc | awk -F: '/^pub/ {n++} /^fpr/ && !f {f=$10} END {print n, f}')" = "1 A3C4F0F979CAA22CDBA8F512EE8CBC9E886DDD89" \
 && gpg --dearmor < /tor.asc > /tor.gpg

FROM debian:trixie-slim
COPY --from=cle /tor.gpg /usr/share/keyrings/deb.torproject.org-keyring.gpg
ARG JOUR=""
RUN echo "version du jour : ${JOUR}" \
 && apt-get update && apt-get upgrade -y && apt-get install -y --no-install-recommends ca-certificates \
 && printf 'Types: deb\nURIs: https://deb.torproject.org/torproject.org/\nSuites: trixie\nComponents: main\nSigned-By: /usr/share/keyrings/deb.torproject.org-keyring.gpg\n' \
      > /etc/apt/sources.list.d/tor.sources \
 && apt-get update && apt-get install -y --no-install-recommends tor \
 && rm -rf /var/lib/apt/lists/* /var/lib/tor \
 && install -d -o 65533 -g 65533 -m 0700 /var/lib/tor
COPY --chmod=0444 torrc /etc/tor/torrc
# La configuration est contrôlée à la construction : une option refusée se voit tout de suite.
RUN tor --version && { tor --list-modules | grep '^pow: yes' || echo "ATTENTION : ce Tor n'a pas la preuve de travail anti-saturation"; } \
 && setpriv --reuid 65533 --regid 65533 --clear-groups tor -f /etc/tor/torrc --verify-config && rm -rf /var/lib/tor/declined
# Pour que la mise à jour puisse retirer ses anciennes versions, et elles seules.
LABEL declined=tor
USER 65533:65533
VOLUME ["/var/lib/tor"]
ENTRYPOINT ["tor", "-f", "/etc/tor/torrc"]
