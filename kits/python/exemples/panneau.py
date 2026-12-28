"""Un panneau de réglages dans le navigateur, sur la machine du bot seulement.

    python exemples/panneau.py [ligne d'ajout]        puis ouvre l'adresse affichée

Rien n'écoute sur le réseau : 127.0.0.1 seulement. L'adresse contient une clé, tirée à chaque lancement : garde-la pour toi.
Pour l'ouvrir d'ailleurs, passe par un tunnel SSH : ssh -L 47800:127.0.0.1:47800 machine
"""
import asyncio
import hmac
import html
import os
import secrets
import sys
import time
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError  # noqa: E402

PORT = int(os.environ.get("PANNEAU_PORT", 47800))
CLE = secrets.token_urlsafe(24)
DEFAUT = {"accueil": False, "texte": "Bienvenue {personne} !", "salon": ""}
bot = Bot(dir="bot-panneau", name="Panneau", join=sys.argv[1] if len(sys.argv) > 1 else None)
journal = []  # les dernières choses faites, en mémoire seulement

STYLE = """
:root { --fond: #fafafa; --plan: #fff; --filet: #e2e2e2; --texte: #1b1b1b; --doux: #666; --accent: #2457d6; --erreur: #b3261e }
@media (prefers-color-scheme: dark) { :root { --fond: #161616; --plan: #1f1f1f; --filet: #333; --texte: #ececec; --doux: #a0a0a0; --accent: #8aa9ff; --erreur: #ff8a80 } }
* { box-sizing: border-box } body { margin: 0; background: var(--fond); color: var(--texte); font: 14px/1.5 system-ui, sans-serif }
main { max-width: 640px; margin: 0 auto; padding: 32px 16px } h1 { font-size: 20px; font-weight: 600; margin: 0 } h2 { font-size: 14px; font-weight: 600; margin: 32px 0 12px }
p { margin: 4px 0; color: var(--doux) } form { display: grid; gap: 12px } label { display: grid; gap: 4px } label.case { display: flex; gap: 8px; align-items: center }
select, textarea { width: 100%; font: inherit; color: inherit; background: var(--plan); border: 1px solid var(--filet); border-radius: 6px; padding: 8px }
button { justify-self: start; height: 36px; padding: 0 16px; font: inherit; font-weight: 500; color: var(--fond); background: var(--texte); border: 0; border-radius: 6px; cursor: pointer } button:hover { opacity: .88 }
:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px } table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums } td { padding: 8px 0; border-top: 1px solid var(--filet) } td:last-child { text-align: right }
.dit { color: var(--texte); border-left: 2px solid var(--accent); padding-left: 12px; margin: 16px 0 } .dit.erreur { border-color: var(--erreur) }
"""


def noter(texte):
    journal.append((time.strftime("%H:%M"), texte))
    del journal[:-20]


async def page(dit="", erreur=False):
    e = html.escape
    if not bot.servers:
        corps = "<p>Le bot n'est encore dans aucun serveur. Relance-le avec sa ligne d'ajout.</p>"
    else:
        s = next(iter(bot.servers.values()))
        r = {**DEFAUT, **await bot.store.get(f"reglages:{s['id']}", {})}
        salons = lambda choisi: "".join(f"<option value='{c['id']}'{' selected' if c['id'] == choisi else ''}>{e(c['name'])}</option>" for c in s["channels"] if c["kind"] == "text" and not c["forum"])  # noqa: E731
        cache = f"<input type=hidden name=cle value='{CLE}'>"
        lignes = "".join(f"<tr><td>{e(t)}<td>{h}" for h, t in reversed(journal))
        corps = f"""<h1>{e(s['name'])}</h1><p>{len(s['members'])} membres, {len(s['channels'])} salons, {len(s['roles']) - 1} rôles</p>
{f'<p class="dit{" erreur" if erreur else ""}" role=status>{e(dit)}</p>' if dit else ''}
<h2>Accueil</h2><form method=post action=/accueil>{cache}<label class=case><input type=checkbox name=accueil{' checked' if r['accueil'] else ''}> Souhaiter la bienvenue</label>
<label>Salon<select name=salon>{salons(r['salon'])}</select></label><label>Message<textarea name=texte rows=2 maxlength=500>{e(r['texte'])}</textarea></label><p>{{personne}} cite la personne qui arrive.</p><button>Enregistrer</button></form>
<h2>Écrire dans un salon</h2><form method=post action=/ecrire>{cache}<label>Salon<select name=salon>{salons('')}</select></label><label>Message<textarea name=texte rows=3 maxlength=2000 required></textarea></label><button>Envoyer au salon</button></form>
<h2>Activité</h2>{f'<table>{lignes}</table>' if lignes else '<p>Rien depuis le lancement.</p>'}"""
    return f"<!doctype html><html lang=fr><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Panneau du bot</title><style>{STYLE}</style><main>{corps}</main>"


async def agir(chemin, f):
    """Rend (ce qui s'affiche, est-ce une erreur)."""
    s = next(iter(bot.servers.values()))
    if f.get("salon") not in {c["id"] for c in s["channels"]}:
        return "Ce salon n'existe plus.", True
    if chemin == "/accueil":
        await bot.store.set(f"reglages:{s['id']}", {"accueil": "accueil" in f, "texte": f.get("texte", "")[:500], "salon": f["salon"]})
        noter("Réglages de l'accueil changés")
        return "Réglages enregistrés.", False
    try:
        await bot.send(f["salon"], f.get("texte", "")[:2000])
        noter("Message envoyé")
        return "Message envoyé.", False
    except DeclinedError as x:
        return str(x), True


async def servir(lecture, ecriture):
    code, corps, plus = "403 Forbidden", "Ouvre l'adresse complète, affichée au lancement du bot.", ""
    try:
        tete = (await asyncio.wait_for(lecture.readuntil(b"\r\n\r\n"), 10)).decode("latin-1").split("\r\n")
        methode, cible, _ = tete[0].split(" ", 2)
        h = {k.lower(): v.strip() for k, v in (x.split(":", 1) for x in tete[1:] if ":" in x)}
        u, n = urlsplit(cible), min(int(h.get("content-length", 0)), 1 << 16)
        biscuit = next((c.strip()[4:] for c in h.get("cookie", "").split(";") if c.strip().startswith("cle=")), "")
        juste = lambda x: hmac.compare_digest(x.encode(), CLE.encode())  # noqa: E731
        # Un autre site ouvert dans le navigateur ne peut ni lire cette page, ni envoyer ses formulaires.
        if h.get("host") not in (f"127.0.0.1:{PORT}", f"localhost:{PORT}"):
            corps = "Adresse refusée."
        elif methode == "GET" and juste(parse_qs(u.query).get("cle", [""])[0]):
            code, corps, plus = "303 See Other", "", f"Location: /\r\nSet-Cookie: cle={CLE}; HttpOnly; SameSite=Strict\r\n"
        elif methode == "GET" and juste(biscuit):
            code, corps = ("200 OK", await page()) if u.path == "/" else ("404 Not Found", "Rien ici.")
        elif methode == "POST" and juste(biscuit):
            f = {k: v[0] for k, v in parse_qs((await asyncio.wait_for(lecture.readexactly(n), 10)).decode()).items()}
            if juste(f.get("cle", "")) and u.path in ("/accueil", "/ecrire"):
                code, corps = "200 OK", await page(*await agir(u.path, f))
        b = corps.encode()
        ecriture.write(f"HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {len(b)}\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nConnection: close\r\n{plus}\r\n".encode() + b)
        await ecriture.drain()
    except (ValueError, OSError, asyncio.TimeoutError, asyncio.IncompleteReadError, asyncio.LimitOverrunError):
        pass  # demande incomplète ou mal écrite
    finally:
        ecriture.close()


@bot.on("ready")
async def pret(_):
    await asyncio.start_server(servir, "127.0.0.1", PORT)
    print(f"Panneau : http://127.0.0.1:{PORT}/?cle={CLE}", flush=True)


@bot.on("memberJoin")
async def arrive(e):
    r = {**DEFAUT, **await bot.store.get(f"reglages:{e['serverId']}", {})}
    noter("Une personne est arrivée")
    if r["accueil"]:
        await bot.send(r["salon"], r["texte"].replace("{personne}", f"<@{e['member']['userId']}>"))


bot.run()
