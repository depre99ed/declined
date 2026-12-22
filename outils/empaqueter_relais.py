"""Archives du relais à publier : programme, installation, services et guide, pour PC et Raspberry Pi.

    python outils/empaqueter_relais.py <dossier cible de cargo> <dossier de sortie>

Le programme doit déjà être compilé pour x86_64-unknown-linux-musl et aarch64-unknown-linux-musl.
"""
import io, re, sys, tarfile
from pathlib import Path

R = Path(__file__).resolve().parent.parent
cible, sortie = Path(sys.argv[1]), Path(sys.argv[2])
version = re.search(r'(?m)^version = "([^"]+)"', (R / "Cargo.toml").read_text("utf-8"))[1]
fichiers = sorted((R / "deploy/homelab/sans-root").iterdir()) + [R / "docs/RELAY.md", R / "LICENSE"]
for puce, nom in (("x86_64", "x64"), ("aarch64", "arm64")):
    prog = cible / f"{puce}-unknown-linux-musl/release/declined-relay"
    dest = sortie / f"declined-relais-{version}-linux-{nom}.tar.gz"
    with tarfile.open(dest, "w:gz") as t:
        def ajoute(chemin, data, mode):
            i = tarfile.TarInfo("declined-relais/" + chemin)
            i.size, i.mode = len(data), mode
            t.addfile(i, io.BytesIO(data))
        ajoute("declined-relay", prog.read_bytes(), 0o755)
        for f in fichiers:
            data = f.read_bytes().replace(b"\r\n", b"\n")
            ajoute("GUIDE.md" if f.name == "RELAY.md" else f.name, data, 0o755 if f.suffix == ".sh" else 0o644)
    print(dest, dest.stat().st_size // 1024, "Kio")
