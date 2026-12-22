# Compile une version d'essai de l'appli puis lance le vrai appel entre deux instances (voir appli.py).
# Depuis app/ui :  bash tests/call/appli.sh   — chaque étape passe par doux.py.
# L'interface d'essai va dans son propre dossier : app/ui/dist n'est pas touché.
set -e
D="python ../../outils/doux.py"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target-appels}"
$D npx vite build --mode essai --outDir node_modules/.cache/declined-essai --emptyOutDir --logLevel error
TAURI_CONFIG='{"build":{"frontendDist":"../ui/node_modules/.cache/declined-essai"}}' $D cargo build -p declined-app --features tauri/custom-protocol
$D cargo build -p declined-relay
$D python tests/call/appli.py "$CARGO_TARGET_DIR/debug/declined.exe" "$CARGO_TARGET_DIR/debug/declined-relay.exe"
