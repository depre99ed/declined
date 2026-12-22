"""Rassemble les licences de tout ce qui est livré avec l'appli, pour la page « À propos ».

    python -X utf8 outils/licences.py

Écrit app/ui/src/lib/licences.txt. À relancer avant une publication si une dépendance a changé.
"""

import json
import re
import subprocess
from collections import defaultdict
from pathlib import Path

R = Path(__file__).resolve().parent.parent
UI = R / "app/ui"
TARGET = "x86_64-pc-windows-msvc"
NAMES = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)", re.I)


def texts(folder: Path):
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and NAMES.match(f.name) and f.stat().st_size < 200_000] if folder.is_dir() else []
    # Au choix entre MIT et Apache : on prend la MIT, plus courte. Un fichier NOTICE est toujours gardé.
    if any("mit" in f.name.lower() for f in files):
        files = [f for f in files if "mit" in f.name.lower() or f.name.lower().startswith(("notice", "copyright"))]
    for f in files:
        yield re.sub(r"[ \t]+\n", "\n", f.read_text("utf-8", "replace").replace("\r\n", "\n")).strip()


def crates():
    m = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET], cwd=R, capture_output=True, check=True, encoding="utf-8").stdout)
    pk = {p["id"]: p for p in m["packages"]}
    nodes = {n["id"]: n for n in m["resolve"]["nodes"]}
    todo = [i for i, p in pk.items() if p["name"] == "declined-app"]
    seen = set()
    while todo:  # seulement ce qui finit dans l'appli : ni essais, ni outils de compilation
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    for i in seen:
        p = pk[i]
        if p["source"]:
            yield p["name"], p["version"], p["license"] or "voir le texte", list(texts(Path(p["manifest_path"]).parent))


def npm():
    for name in json.loads((UI / "package.json").read_text("utf-8"))["dependencies"] | {"svelte": ""}:
        d = UI / "node_modules" / name
        j = json.loads((d / "package.json").read_text("utf-8"))
        yield name, j["version"], j.get("license", "?"), list(texts(d))


def main():
    items = sorted([*crates(), *npm()], key=lambda x: x[0].lower())
    dfn = (R / "app/denoise/README.md").read_text("utf-8")
    dfn = "\n".join(l[2:] if l.startswith("> ") else l.lstrip(">") for l in dfn.splitlines() if l.startswith(">"))
    items += [
        ("Mots français des emojis, Unicode CLDR", "48", "Unicode-3.0", ["Copyright © 1991-2025 Unicode, Inc. Texte de la licence Unicode-3.0 : voir les paquets icu ci-dessus."]),
        ("Police Hind", "", "OFL-1.1", [(UI / "src/assets/fonts/HIND-OFL.txt").read_text("utf-8").strip()]),
        ("lyrebird (équipe Tor), programme séparé. Source : https://gitlab.torproject.org/tpo/anti-censorship/pluggable-transports/lyrebird", "", "BSD-3-Clause et GPL-3.0-or-later", [(R / "app/src-tauri/tiers/lyrebird-licence.txt").read_text("utf-8").strip()]),
        ("Icônes Phosphor", "", "MIT", [(UI / "src/lib/icons/PHOSPHOR-LICENSE.txt").read_text("utf-8").strip()]),
        ("DeepFilterNet 3 (suppression de bruit)", "", "MIT", [dfn.strip()]),
    ]
    by_text = defaultdict(list)
    out = ["Declined est distribué sous licence AGPL-3.0-or-later. Il contient les composants suivants.", ""]
    for name, version, lic, tx in items:
        out.append(f"{name} {version}".strip() + f" : {lic}" + ("" if tx else " (texte absent du paquet)"))
        for t in tx:
            by_text[re.sub(r"\s+", " ", t)].append((name, t))
    for uses in by_text.values():
        out += ["", "-" * 72, ", ".join(dict.fromkeys(n for n, _ in uses)), "", uses[0][1]]
    (UI / "src/lib/licences.txt").write_text("\n".join(out) + "\n", "utf-8", newline="\n")
    kinds = defaultdict(int)
    for _, _, lic, _ in items:
        kinds[lic] += 1
    for k, n in sorted(kinds.items(), key=lambda x: -x[1]):
        print(n, k)
    print(len(items), "composants,", len(by_text), "textes,", (UI / "src/lib/licences.txt").stat().st_size // 1024, "Ko")
    print("sans texte :", ", ".join(f"{n} ({l})" for n, _, l, t in items if not t))


main()
