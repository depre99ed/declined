"""Récupère « lyrebird », le programme de l'équipe Tor qui déguise Tor en trafic ordinaire.

    python outils/recuperer_lyrebird.py app/src-tauri/tiers

Pour construire l'appli (l'installeur officiel le contient déjà). L'appli, elle, ne télécharge jamais de
programme. Ce script prend le
paquet officiel « Tor Expert Bundle » (environ 23 Mo) sur dist.torproject.org, compare son empreinte à
celle écrite ci-dessous, puis n'en garde que lyrebird.exe (licences BSD et GPL-3.0 ou ultérieure).

Le téléchargement lui-même se voit : ton fournisseur d'accès saura que tu as visité le site de Tor. Si
c'est un risque pour toi, fais-le depuis un autre réseau, ou copie lyrebird.exe depuis un Tor Browser.

Changer de version : lire VERSION et EMPREINTE dans sha256sums-signed-build.txt (même dossier que le
paquet), APRÈS avoir vérifié sa signature avec la clé « Tor Browser Developers »
EF6E 286D DA85 EA2A 4BA7 DE68 4E2C 6E87 9329 8290 :
    gpg --verify sha256sums-signed-build.txt.asc sha256sums-signed-build.txt
"""

import hashlib
import io
import os
import sys
import tarfile
import urllib.request

# Signature vérifiée le 2026-12-22 (clé ci-dessus).
VERSION = "16.0.4"
EMPREINTE = "a604c095282582fb7a466a47c945715f0ea148cbe8bbfe71a070970c702dbbd9"
ADRESSE = f"https://dist.torproject.org/torbrowser/{VERSION}/tor-expert-bundle-windows-x86_64-{VERSION}.tar.gz"
MAXIMUM = 100 << 20


def main():
    if len(sys.argv) != 2 or not os.path.isdir(sys.argv[1]):
        sys.exit(__doc__)
    cible = os.path.join(sys.argv[1], "lyrebird.exe")
    print(f"Téléchargement de {ADRESSE}")
    with urllib.request.urlopen(ADRESSE, timeout=60) as r:
        paquet = r.read(MAXIMUM)
    vue = hashlib.sha256(paquet).hexdigest()
    if vue != EMPREINTE:
        sys.exit(f"Empreinte inattendue, rien n'est installé.\n  attendue : {EMPREINTE}\n  reçue    : {vue}")
    with tarfile.open(fileobj=io.BytesIO(paquet)) as t:
        trouve = [m for m in t.getmembers() if m.isfile() and m.name.endswith("pluggable_transports/lyrebird.exe")]
        if len(trouve) != 1:
            sys.exit("lyrebird.exe est introuvable dans le paquet : rien n'est installé.")
        contenu = t.extractfile(trouve[0]).read()
    with open(cible, "wb") as f:
        f.write(contenu)
    print(f"Empreinte vérifiée. Installé : {cible} ({len(contenu) / 1e6:.1f} Mo)")


if __name__ == "__main__":
    main()
