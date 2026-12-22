# syntax=docker/dockerfile:1
# Relais Declined : image minimale, binaire statique, utilisateur non-root, rien d'autre.
# Construit depuis la racine du dépôt :  docker compose -f deploy/homelab/docker-compose.yml build
# (les fichiers exclus du contexte sont listés dans Dockerfile.dockerignore, à côté de ce fichier).

# ---- étape 1 : compilation (Rust + musl = binaire statique) -------------------------------
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
# --locked : on compile exactement les versions de Cargo.lock (reproductible).
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p declined-relay --bin declined-relay \
 && cp target/release/declined-relay /declined-relay \
 && mkdir -p /skel/data /skel/etc/declined-relay

# ---- étape 2 : exécution (distroless « static » : pas de shell, pas de gestionnaire de paquets)
FROM gcr.io/distroless/static-debian12:nonroot
# UID/GID 65532 (« nonroot ») : jamais root dans le conteneur.
COPY --from=build --chown=0:0 --chmod=0555 /declined-relay /declined-relay
# Le volume /data appartient à l'utilisateur du service (copié au premier montage).
COPY --from=build --chown=65532:65532 --chmod=0700 /skel/data /data
USER 65532:65532
ENV DECLINED_RELAY_CONFIG=/etc/declined-relay/config.toml
VOLUME ["/data"]
# 8443/tcp : HTTPS (relais + boîte aux lettres) ; 7842/udp : découverte d'adresse QUIC (option).
EXPOSE 8443/tcp 7842/udp
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD ["/declined-relay", "healthcheck"]
ENTRYPOINT ["/declined-relay"]
CMD ["run"]
