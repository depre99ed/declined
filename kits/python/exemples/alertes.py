"""Annonces venues d'ailleurs : une vidéo YouTube, un article, tout ce qui publie un flux RSS ou Atom.

    python exemples/alertes.py [ligne d'ajout]

Droits à cocher : joindre des fichiers. Ce bot lit sur Internet les adresses qu'un administrateur lui donne : le site voit
l'adresse IP de la machine du bot, jamais celle des membres. Pour YouTube :
https://www.youtube.com/feeds/videos.xml?channel_id=IDENTIFIANT_DE_LA_CHAINE
"""
import asyncio
import ipaddress
import os
import re
import socket
import sys
import tempfile
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path
from urllib.parse import urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, button, embed, link, row  # noqa: E402

bot = Bot(dir="bot-alertes", name="Alertes", join=sys.argv[1] if len(sys.argv) > 1 else None)
ESSAI = os.environ.get("ALERTES_ESSAI") == "1"  # permet une adresse de cette machine, pour essayer
LIMITE = 4 << 20


def publique(url):
    """Une adresse d'Internet, jamais une machine du réseau de l'hébergeur."""
    u = urlsplit(url)
    if u.scheme not in ("http", "https") or not u.hostname:
        raise ValueError("adresse refusée")
    if not ESSAI and not all(ipaddress.ip_address(x[4][0].split("%")[0]).is_global for x in socket.getaddrinfo(u.hostname, u.port or 443)):
        raise ValueError("adresse locale refusée")


class Prudent(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        publique(newurl)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def lire(url):
    publique(url)
    with urllib.request.build_opener(Prudent).open(urllib.request.Request(url, headers={"User-Agent": "declined-alertes"}), timeout=15) as r:
        b = r.read(LIMITE + 1)
    if len(b) > LIMITE:
        raise ValueError("trop lourd")
    return b


def flux(b):
    """(titre du flux, [publications, de la plus récente à la plus ancienne])."""
    if b"<!ENTITY" in b:
        raise ValueError("flux refusé")
    racine = ET.fromstring(b)
    for e in racine.iter():
        e.tag = e.tag.rsplit("}", 1)[-1]
    texte = lambda e, *noms: next((x.text.strip() for n in noms if (x := e.find(n)) is not None and x.text), "")  # noqa: E731
    l = []
    for e in [*racine.iter("item"), *racine.iter("entry")]:
        lien = texte(e, "link") or next((x.get("href", "") for x in e.findall("link") if x.get("rel", "alternate") == "alternate"), "")
        vignette = next((x.get("url") for x in e.iter("thumbnail")), None) or next((x.get("url") for x in e.iter("enclosure") if x.get("type", "").startswith("image/")), None)
        l.append({"id": texte(e, "guid", "id") or lien, "titre": texte(e, "title") or "Sans titre", "lien": lien, "image": vignette, "resume": re.sub(r"<[^>]+>", "", texte(e, "description", "summary"))[:300]})
    tete = racine.find("channel") if racine.find("channel") is not None else racine
    return texte(tete, "title") or "Flux", l


async def annoncer(a, p):
    message = {"embeds": [embed(p["titre"][:256], p["resume"] or None, author={"name": a["titre"][:256]}, color="#3b6ef5")]}
    if re.match(r"https?://\S+$", p["lien"]):
        message["components"] = [row(link("Ouvrir", p["lien"]))]
    with tempfile.TemporaryDirectory() as d:
        if p["image"]:
            try:  # l'image est jointe : les lecteurs ne contactent pas le site
                f = Path(d, "image.jpg")
                f.write_bytes(await asyncio.to_thread(lire, p["image"]))
                message["embeds"][0]["image"], message["files"] = "attachment://image.jpg", [f]
            except (OSError, ValueError) as e:
                print("Image laissée de côté :", e)
        await bot.send(a["salon"], a["texte"] or None, **message)


@bot.command("alerte", "Annonce ici les nouveautés d'un flux", permissions=["MANAGE_SERVER"], dm=False, options=[
    {"type": "string", "name": "adresse", "description": "Celle du flux RSS ou Atom", "required": True, "maxLength": 500}, {"type": "string", "name": "texte", "description": "Au-dessus de chaque annonce", "maxLength": 300}])
async def alerte(i):
    await i.wait()
    try:
        titre, l = flux(await asyncio.to_thread(lire, i.options["adresse"]))
    except (OSError, ValueError, ET.ParseError) as e:
        return await i.fail(f"Ce flux ne se lit pas : {e}")
    # Ce qui existe déjà n'est pas annoncé.
    await bot.store.set(f"alerte:{i.id}", {"serveur": i.server_id, "salon": i.channel_id, "adresse": i.options["adresse"], "titre": titre, "texte": i.options.get("texte"), "vus": [p["id"] for p in l][:200]})
    await i.reply(f"Je surveille « {titre} ».", components=[row(button(f"fin:{i.id}", "Arrêter", "danger"), button(f"test:{i.id}", "Annonce d'essai"))], ephemeral=True)


@bot.component(re.compile("^(fin|test):"))
async def boutons(i):
    quoi, cle = i.component_id.split(":")
    a = await bot.store.get(f"alerte:{cle}")
    if not a:
        return await i.fail("Cette alerte n'existe plus.")
    if quoi == "fin":
        await bot.store.delete(f"alerte:{cle}")
        return await i.update("Alerte arrêtée.")
    await annoncer(a, {"titre": "Annonce d'essai", "resume": "Voilà à quoi elle ressemblera.", "lien": a["adresse"], "image": None})


@bot.every("flux", 10 if ESSAI else 600)
async def surveiller(_):
    for cle in [k for k in await bot.store.keys() if k.startswith("alerte:")]:
        a = await bot.store.get(cle)
        try:
            _, l = flux(await asyncio.to_thread(lire, a["adresse"]))
            neufs = [p for p in l if p["id"] not in a["vus"]]
            await bot.store.set(cle, {**a, "vus": ([p["id"] for p in neufs] + a["vus"])[:200]})
            for p in reversed(neufs[:3]):  # pas plus de trois à la fois
                await annoncer(a, p)
        except (OSError, ValueError, ET.ParseError, DeclinedError) as e:
            print(f"« {a['titre']} » :", e)


bot.run()
