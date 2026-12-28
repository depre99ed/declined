"""Archives du programme de bot à publier : programme, preuve, kits, exemples et guides.

    python outils/empaqueter_bot.py <release_tool> <clé secrète> <dossier de sortie> <programme> [<programme>…]

La preuve (`declined-bot.sig`) se range à côté du programme : sans elle, les membres voient « version non officielle ».
"""
import io, re, subprocess, sys, tarfile, zipfile
from pathlib import Path

R = Path(__file__).resolve().parent.parent
outil, cle, sortie = str(Path(sys.argv[1]).resolve()), sys.argv[2], Path(sys.argv[3])
version = re.search(r'(?m)^version = "([^"]+)"', (R / "Cargo.toml").read_text("utf-8"))[1]
textes = {
    "kits/javascript/declined.js": "declined.js",
    "kits/javascript/declined.d.ts": "declined.d.ts",
    "kits/python/declined.py": "declined.py",
    "kits/javascript/exemples/sondage.js": "exemples/sondage.js",
    "kits/python/exemples/des.py": "exemples/des.py",
    "docs/BOTS.md": "GUIDE.md",
    "docs/PROMPT-BOT.md": "PROMPT-POUR-UNE-IA.md",
    "LICENSE": "LICENSE",
}
textes |= {f.relative_to(R).as_posix(): f"exemples/{f.name}" for f in sorted((R / "kits/python/exemples").glob("*.py"))}
if (R / "kits/python/pont_discord.py").exists():
    textes |= {"kits/python/pont_discord.py": "pont_discord.py", "docs/PONT-DISCORD.md": "PONT-DISCORD.md"}
for prog in map(Path, sys.argv[4:]):
    nom = {"windows": "windows-x64", "x86_64": "linux-x64", "aarch64": "linux-arm64"}["windows" if prog.suffix == ".exe" else prog.parts[-3].split("-")[0]]
    subprocess.run([outil, "sign", cle, str(prog)], check=True, stdout=subprocess.DEVNULL)
    preuve = Path(f"{prog}.sig")
    contenu = [(prog.name, prog.read_bytes(), 0o755), ("declined-bot.sig", preuve.read_bytes(), 0o644)]
    contenu += [(vers, (R / src).read_bytes().replace(b"\r\n", b"\n"), 0o644) for src, vers in textes.items()]
    base = f"declined-bot-{version}-{nom}"
    if prog.suffix == ".exe":
        dest = sortie / f"{base}.zip"
        with zipfile.ZipFile(dest, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
            for chemin, data, _ in contenu:
                z.writestr("declined-bot/" + chemin, data)
    else:
        dest = sortie / f"{base}.tar.gz"
        with tarfile.open(dest, "w:gz") as t:
            for chemin, data, mode in contenu:
                i = tarfile.TarInfo("declined-bot/" + chemin)
                i.size, i.mode = len(data), mode
                t.addfile(i, io.BytesIO(data))
    print(dest, dest.stat().st_size // 1024, "Kio")
