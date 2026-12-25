"""Récupère « lyrebird », le programme de l'équipe Tor qui déguise Tor en trafic ordinaire.

    python outils/recuperer_lyrebird.py app/src-tauri/tiers              Windows : lyrebird.exe
    python outils/recuperer_lyrebird.py app/src-tauri/tiers --android    téléphone et émulateur : lyrebird-<abi>

Pour construire l'appli (l'installeur et l'APK officiels le contiennent déjà). L'appli, elle, ne télécharge jamais de
programme. Ce script prend le
paquet officiel « Tor Expert Bundle » (environ 23 Mo) sur dist.torproject.org, compare son empreinte à
celle écrite ci-dessous, puis n'en garde que lyrebird (licences BSD et GPL-3.0 ou ultérieure).

Le téléchargement lui-même se voit : ton fournisseur d'accès saura que tu as visité le site de Tor. Si
c'est un risque pour toi, fais-le depuis un autre réseau, ou copie lyrebird.exe depuis un Tor Browser.

Changer de version : lire VERSION et les empreintes dans sha256sums-signed-build.txt (même dossier que le
paquet), APRÈS avoir vérifié sa signature avec la clé « Tor Browser Developers »
EF6E 286D DA85 EA2A 4BA7 DE68 4E2C 6E87 9329 8290 :
    gpg --verify sha256sums-signed-build.txt.asc sha256sums-signed-build.txt
"""

import argparse
import hashlib
import io
import os
import struct
import sys
import tarfile
import urllib.request

# Signature vérifiée le 2026-12-22 (Windows) et le 2026-12-24 (Android), avec la clé ci-dessus.
VERSION = "16.0.4"
ADRESSE = "https://dist.torproject.org/torbrowser/{v}/tor-expert-bundle-{quoi}-{v}.tar.gz"
WINDOWS = [("windows-x86_64", "a604c095282582fb7a466a47c945715f0ea148cbe8bbfe71a070970c702dbbd9", "lyrebird.exe")]
# Rangé à côté, puis posé par outils/android.py dans jniLibs/<abi>/liblyrebird.so : Android n'exécute que ce qui est là.
ANDROID = [
    ("android-aarch64", "b2f633359e1484912cd4edf5ea1290aebb0a9f3f1993f4efcf73cb8fe3e9b9b0", "lyrebird-arm64-v8a"),
    ("android-x86_64", "012130ae0cdc85ac53447e2b0b27741622a3472406e831ffebf4f4deab0b7e46", "lyrebird-x86_64"),
]
MAXIMUM = 100 << 20


def pages(elf):
    """Plus petit alignement des morceaux chargés en mémoire. Les téléphones récents exigent 16 Kio."""
    if elf[:6] != b"\x7fELF\x02\x01":
        sys.exit("Ce n'est pas un programme Android 64 bits : rien n'est installé.")
    debut, taille, nombre = struct.unpack_from("<Q", elf, 32)[0], *struct.unpack_from("<HH", elf, 54)
    morceaux = [struct.unpack_from("<II6Q", elf, debut + i * taille) for i in range(nombre)]
    return min(m[7] for m in morceaux if m[0] == 1)


def prendre(quoi, empreinte, nom, dossier):
    adresse = ADRESSE.format(v=VERSION, quoi=quoi)
    print(f"Téléchargement de {adresse}")
    with urllib.request.urlopen(adresse, timeout=60) as r:
        paquet = r.read(MAXIMUM)
    vue = hashlib.sha256(paquet).hexdigest()
    if vue != empreinte:
        sys.exit(f"Empreinte inattendue, rien n'est installé.\n  attendue : {empreinte}\n  reçue    : {vue}")
    noms = ("lyrebird.exe",) if nom.endswith(".exe") else ("lyrebird", "liblyrebird.so")
    with tarfile.open(fileobj=io.BytesIO(paquet)) as t:
        trouve = [m for m in t.getmembers() if m.isfile() and m.name.split("/")[-2:-1] == ["pluggable_transports"] and m.name.split("/")[-1] in noms]
        if len(trouve) != 1:
            sys.exit("lyrebird est introuvable dans le paquet : rien n'est installé.\n  " + "\n  ".join(t.getnames()))
        contenu = t.extractfile(trouve[0]).read()
    if not nom.endswith(".exe"):
        a = pages(contenu)
        print(f"Alignement : {a // 1024} Kio")
        if a < 16384:
            sys.exit("Alignement inférieur à 16 Kio : un téléphone récent refuserait ce programme. Rien n'est installé.")
    cible = os.path.join(dossier, nom)
    with open(cible, "wb") as f:
        f.write(contenu)
    print(f"Empreinte vérifiée. Installé : {cible} ({len(contenu) / 1e6:.1f} Mo)")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("dossier")
    p.add_argument("--android", action="store_true")
    a = p.parse_args()
    if not os.path.isdir(a.dossier):
        sys.exit(__doc__)
    for quoi in ANDROID if a.android else WINDOWS:
        prendre(*quoi, a.dossier)


if __name__ == "__main__":
    main()
