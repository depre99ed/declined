"""Tickets : un salon privé entre une personne et l'équipe, avec transcription à la fermeture.

    python exemples/tickets.py [ligne d'ajout]

Droits à cocher : joindre des fichiers, donner des rôles, créer et modifier des salons. En ajoutant le bot, coche aussi
« Les salons qu'il crée lui-même » : sans cela, la transcription est vide.
"""
import asyncio
import html
import re
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, button, embed, field, input, row, select  # noqa: E402

GENRES = [{"label": "Aide", "value": "aide", "emoji": "❓"}, {"label": "Signalement", "value": "signalement", "emoji": "🚩"}, {"label": "Partenariat", "value": "partenariat", "emoji": "🤝"}]
MAX = 2  # tickets ouverts par personne
verrou = asyncio.Lock()  # deux tickets ouverts au même instant n'ont pas le même numéro
bot = Bot(dir="bot-tickets", name="Tickets", join=sys.argv[1] if len(sys.argv) > 1 else None)


@bot.command("installer", "Pose le panneau de tickets ici", permissions=["MANAGE_SERVER"], dm=False, options=[
    {"type": "role", "name": "équipe", "description": "Qui répond aux tickets", "required": True},
    {"type": "channel", "name": "archives", "description": "Où vont les transcriptions", "required": True, "channelKinds": ["text"]}])
async def installer(i):
    r = await bot.store.get(f"tickets:{i.server_id}") or {"categorie": (await bot.call("createCategory", serverId=i.server_id, name="Tickets"))["id"], "n": 0}
    await bot.store.set(f"tickets:{i.server_id}", {**r, "equipe": i.options["équipe"], "archives": i.options["archives"]})
    await bot.send(i.channel_id, embeds=[embed("Besoin de l'équipe ?", "Choisis un sujet : un salon s'ouvre, visible de toi et de l'équipe seulement.")], components=[row(select("ouvrir", GENRES, placeholder="Sujet"))])
    await i.reply("Panneau posé.", ephemeral=True)


@bot.component("ouvrir")
async def demander(i):
    await i.form(f"ticket:{i.values[0]}", "Nouveau ticket", [field("Explique en quelques mots", input("sujet", multiline=True, min=5, max=1000))])


@bot.form(re.compile("^ticket:"))
async def ouvrir(i):
    s, moi = i.server_id, bot.me["userId"]
    ouverts = [k for k in await bot.store.keys() if k.startswith("ticket:") and (t := await bot.store.get(k)) and t["qui"] == i.user_id and t["serveur"] == s]
    if len(ouverts) >= MAX:
        return await i.fail(f"Tu as déjà {len(ouverts)} tickets ouverts.")
    await i.wait()
    async with verrou:
        r = await bot.store.get(f"tickets:{s}")
        r["n"] += 1
        await bot.store.set(f"tickets:{s}", r)
    # Privé dès sa création : personne d'autre ne le voit, même un instant.
    c = (await bot.call("createChannel", serverId=s, name=f"ticket-{r['n']:04}", kind="text", categoryId=r["categorie"], private=True))["id"]
    acces = ["VIEW_CHANNEL", "SEND_MESSAGES", "READ_HISTORY", "ATTACH_FILES"]
    await bot.call("updateChannel", channelId=c, topic=i.form_id.split(":")[1], overwrites=[
        {"targetId": s, "targetKind": "role", "allow": [], "deny": ["VIEW_CHANNEL"]},
        *({"targetId": t, "targetKind": k, "allow": acces, "deny": []} for t, k in ((moi, "member"), (i.user_id, "member"), (r["equipe"], "role")))])
    await bot.store.set(f"ticket:{c}", {"serveur": s, "qui": i.user_id, "n": r["n"], "ouvert": int(time.time()), "pris": None})
    m = await bot.send(c, f"<@{i.user_id}> <@&{r['equipe']}>", embeds=[embed(f"Ticket {r['n']}", i.values["sujet"], color="#3b6ef5")], components=[row(button("prendre", "Je m'en occupe", "success"), button("fermer", "Fermer", "danger"))])
    await bot.call("pinMessage", channelId=c, messageId=m["id"])
    await i.reply(f"C'est ouvert : <#{c}>", ephemeral=True)


async def equipe(i):
    r = await bot.store.get(f"tickets:{i.server_id}")
    return i.user_id == bot.servers[i.server_id]["ownerId"] or any(m["userId"] == i.user_id and r["equipe"] in m["roleIds"] for m in bot.servers[i.server_id]["members"])


@bot.component("prendre")
async def prendre(i):
    t = await bot.store.get(f"ticket:{i.channel_id}")
    if not await equipe(i):
        return await i.fail("Réservé à l'équipe.")
    if t["pris"]:
        return await i.fail("Quelqu'un s'en occupe déjà.")
    await bot.store.set(f"ticket:{i.channel_id}", {**t, "pris": i.user_id})
    await i.reply(f"<@{i.user_id}> s'occupe de ce ticket.")


@bot.component("fermer")
async def fermer(i):
    await i.form("fermeture", "Fermer le ticket", [field("Raison", input("raison", required=False, max=300))])


async def tout(salon):
    """Tous les messages que le bot a reçus, du plus ancien au plus récent."""
    l, avant = [], {}
    while True:
        page = await bot.call("listMessages", channelId=salon, limit=200, **avant)
        l = page["messages"] + l
        if not page["hasMoreBefore"] or not page["messages"]:
            return l
        avant = {"before": l[0]["id"]}


async def transcription(salon, titre):
    noms, lignes = {}, []
    for m in await tout(salon):
        u = m["authorId"]
        noms[u] = noms.get(u) or (bot.me if u == bot.me["userId"] else await bot.call("getUser", userId=u))["displayName"]
        joints = "".join(f" [{a['name']}]" for a in m["attachments"])
        lignes.append(f"<p><b>{html.escape(noms[u])}</b> <small>{time.strftime('%d/%m/%Y %H:%M', time.localtime(m['createdAt'] / 1000))}</small><br>{html.escape(m['content'] + joints)}</p>")
    return f"<!doctype html><meta charset=utf-8><title>{html.escape(titre)}</title><style>body{{font:15px system-ui;max-width:46rem;margin:2rem auto;padding:0 1rem;white-space:pre-wrap}}</style><h1>{html.escape(titre)}</h1>{''.join(lignes)}", len(lignes)


@bot.form("fermeture")
async def ferme(i):
    t = await bot.store.get(f"ticket:{i.channel_id}")
    if not t:
        return await i.fail("Ce ticket est déjà fermé.")
    await i.reply("Ticket fermé : ce salon disparaît dans un instant.")
    r = await bot.store.get(f"tickets:{t['serveur']}")
    titre = f"Ticket {t['n']}"
    page, n = await transcription(i.channel_id, titre)
    resume = embed(titre, f"Ouvert par <@{t['qui']}>, fermé par <@{i.user_id}>.\n{i.values['raison'] or 'Sans raison donnée.'}", footer=f"{n} messages en {max(1, round((time.time() - t['ouvert']) / 60))} min")
    with tempfile.TemporaryDirectory() as d:
        f = Path(d, f"ticket-{t['n']:04}.html")
        f.write_text(page, "utf-8")
        await bot.send(r["archives"], embeds=[resume], files=[f], silent=True)
        try:
            await bot.direct(t["qui"], embeds=[resume], files=[f])
        except DeclinedError as e:
            print("Transcription non envoyée en privé :", e)
    await bot.store.delete(f"ticket:{i.channel_id}")
    await bot.later("effacer:" + i.channel_id, seconds=5, data=i.channel_id)


@bot.timer("effacer")
async def effacer(salon):
    await bot.call("deleteChannel", channelId=salon)


@bot.on("channelDelete")
async def supprime(e):
    await bot.store.delete(f"ticket:{e['channel']['id']}")


bot.run()
