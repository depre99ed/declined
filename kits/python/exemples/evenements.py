"""Concours, anniversaires, rappels et annonces programmées. Tout survit à un redémarrage.

    python exemples/evenements.py [ligne d'ajout]

Droits à cocher : donner des rôles (pour le rôle d'anniversaire).
"""
import asyncio
import datetime as dt
import random
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, button, date, embed, row  # noqa: E402

bot = Bot(dir="bot-evenements", name="Évènements", join=sys.argv[1] if len(sys.argv) > 1 else None)
GERER = ["MANAGE_MESSAGES"]
verrou = asyncio.Lock()  # deux clics au même instant ne s'effacent pas l'un l'autre


MAL_ECRIT = "Écris une durée comme 30m, 2h ou 1j 12h."


def secondes(t):
    """Rend 0 si ce n'est pas une durée."""
    l = re.findall(r"(\d{1,4})\s*([smhj])", t.lower())
    s = sum(int(n) * {"s": 1, "m": 60, "h": 3600, "j": 86400}[u] for n, u in l)
    return s if s <= 366 * 86400 else 0


DUREE = {"type": "string", "name": "durée", "description": "30m, 2h, 1j 12h", "required": True}


# ---------- concours ----------
def affiche(c):
    fini = c.get("gagnants") is not None
    texte = f"{len(c['gens'])} participant(s)\n" + ("Gagnant(s) : " + (", ".join(f"<@{u}>" for u in c["gagnants"]) or "personne") if fini else f"Tirage {date(c['fin'], 'R')}")
    return {"embeds": [embed(f"Concours : {c['lot']}", texte, color="#8a8f98" if fini else "#3b6ef5", footer=f"{c['places']} gagnant(s)")], "components": [] if fini else [row(button("jouer", "Participer", "primary"))]}


@bot.command("concours", "Lance un concours", permissions=GERER, dm=False, options=[
    {"type": "string", "name": "lot", "description": "À gagner", "required": True, "maxLength": 200}, DUREE,
    {"type": "integer", "name": "gagnants", "description": "Combien", "min": 1, "max": 20}, {"type": "role", "name": "réservé", "description": "Rôle demandé pour jouer"}])
async def concours(i):
    s = secondes(i.options["durée"])
    if not s:
        return await i.fail(MAL_ECRIT)
    c = {"serveur": i.server_id, "salon": i.channel_id, "lot": i.options["lot"], "fin": int(time.time()) + s, "places": i.options.get("gagnants", 1), "role": i.options.get("réservé"), "gens": []}
    m = await bot.send(i.channel_id, **affiche(c))
    await bot.store.set(f"concours:{m['id']}", c)
    await bot.later(f"tirage:{m['id']}", seconds=s, data=m["id"])
    await i.done()


@bot.component("jouer")
async def jouer(i):
    async with verrou:
        await inscrire(i)


async def inscrire(i):
    c = await bot.store.get(f"concours:{i.message_id}")
    if not c or c.get("gagnants") is not None:
        return await i.fail("Ce concours est terminé.")
    if c["role"] and c["role"] not in next(m["roleIds"] for m in bot.servers[c["serveur"]]["members"] if m["userId"] == i.user_id):
        return await i.fail("Ce concours est réservé à un rôle que tu n'as pas.")
    entre = i.user_id not in c["gens"]
    c["gens"] = [*c["gens"], i.user_id] if entre else [u for u in c["gens"] if u != i.user_id]
    await bot.store.set(f"concours:{i.message_id}", c)
    await bot.edit(c["salon"], i.message_id, **affiche(c))
    await i.reply("Tu participes. Bonne chance !" if entre else "Tu ne participes plus.", ephemeral=True)


@bot.timer("tirage")
async def tirage(message):
    c = await bot.store.get(f"concours:{message}")
    if not c:
        return
    presents = {m["userId"] for m in bot.servers[c["serveur"]]["members"]}
    candidats = [u for u in c["gens"] if u in presents]
    c["gagnants"] = random.sample(candidats, min(c["places"], len(candidats)))
    await bot.store.set(f"concours:{message}", c)
    await bot.edit(c["salon"], message, **affiche(c))
    await bot.send(c["salon"], f"**{c['lot']}** : " + (f"bravo {', '.join(f'<@{u}>' for u in c['gagnants'])} !" if c["gagnants"] else "personne n'a joué."))


@bot.message_command("Retirer au sort", permissions=GERER)
async def retirer(i):
    """Clic droit sur un concours : le termine, ou choisit d'autres gagnants."""
    if not await bot.store.get(f"concours:{i.target['id']}"):
        return await i.fail("Ce message n'est pas un concours.")
    await bot.cancel_timer(f"tirage:{i.target['id']}")
    await tirage(i.target["id"])
    await i.done()


# ---------- rappels ----------
@bot.command("rappel", "Te rappelle quelque chose en privé", options=[DUREE, {"type": "string", "name": "quoi", "description": "De quoi", "required": True, "maxLength": 500}])
async def rappel(i):
    s = secondes(i.options["durée"])
    if not s:
        return await i.fail(MAL_ECRIT)
    await bot.later(f"rappel:{i.id}", seconds=s, data={"qui": i.user_id, "quoi": i.options["quoi"]})
    await i.reply(f"Noté pour {date(time.time() + s, 'R')}.", components=[row(button(f"annuler:{i.id}", "Annuler"))], ephemeral=True)


@bot.component(re.compile("^annuler:"))
async def annuler(i):
    await bot.cancel_timer("rappel:" + i.component_id[8:])
    await i.update("Rappel annulé.")


@bot.timer("rappel")
async def rappeler(d):
    await bot.direct(d["qui"], f"Rappel : {d['quoi']}")


# ---------- anniversaires ----------
@bot.command("anniversaire", "Enregistre ta date, ou l'efface", dm=False, options=[{"type": "integer", "name": "jour", "description": "1 à 31", "min": 1, "max": 31}, {"type": "integer", "name": "mois", "description": "1 à 12", "min": 1, "max": 12}])
async def anniversaire(i):
    cle, j, m = f"anniv:{i.server_id}:{i.user_id}", i.options.get("jour"), i.options.get("mois")
    if not j or not m:
        await bot.store.delete(cle)
        return await i.reply("Date effacée.", ephemeral=True)
    try:
        dt.date(2000, m, j)
    except ValueError:
        return await i.fail("Cette date n'existe pas.")
    await bot.store.set(cle, [m, j])
    await i.reply(f"Noté : le {j}/{m}.", ephemeral=True)
    await feter()


@bot.command("anniversaires", "Où les souhaiter, et le rôle du jour", permissions=["MANAGE_SERVER"], dm=False, options=[{"type": "channel", "name": "salon", "description": "Où", "required": True, "channelKinds": ["text"]}, {"type": "role", "name": "rôle", "description": "Porté toute la journée"}])
async def anniversaires(i):
    await bot.store.set(f"annivs:{i.server_id}", {"salon": i.options["salon"], "role": i.options.get("rôle"), "faits": []})
    await i.reply("C'est réglé.", ephemeral=True)


@bot.every("anniversaires", 900)
async def feter(_=None):
    auj = dt.date.today()
    for s, serveur in bot.servers.items():
        r = await bot.store.get(f"annivs:{s}")
        if not r:
            continue
        for m in serveur["members"]:
            u = m["userId"]
            d = await bot.store.get(f"anniv:{s}:{u}")
            # Né un 29 février : fêté le 28 les autres années.
            jour = d and (d == [auj.month, auj.day] or d == [2, 29] and [auj.month, auj.day] == [2, 28] and auj.year % 4)
            marque = f"{auj.year}:{u}"
            if jour and marque not in r["faits"]:
                r["faits"] = [*r["faits"], marque][-500:]
                await bot.store.set(f"annivs:{s}", r)
                if r["role"]:
                    await bot.add_role(s, u, r["role"])
                await bot.send(r["salon"], f"Joyeux anniversaire <@{u}> !")
            elif not jour and r["role"] and r["role"] in m["roleIds"]:
                await bot.remove_role(s, u, r["role"])


# ---------- annonces programmées ----------
@bot.command("annonce", "Écrit un message plus tard, une fois ou régulièrement", permissions=GERER, dm=False, options=[
    {**DUREE, "name": "dans", "description": "30m, 2h, 1j"}, {"type": "string", "name": "message", "description": "Le message", "required": True}, {**DUREE, "name": "tous-les", "description": "Répéter toutes les…", "required": False}])
async def annonce(i):
    s, tous = secondes(i.options["dans"]), secondes(i.options.get("tous-les", ""))
    if not s or "tous-les" in i.options and tous < 60:
        return await i.fail(MAL_ECRIT + " Une répétition fait une minute au moins.")
    d = {"id": i.id, "salon": i.channel_id, "message": i.options["message"], "tous": tous}
    await bot.later(f"annonce:{i.id}", seconds=s, data=d)
    await i.reply(f"Prévue {date(time.time() + s, 'R')}.", components=[row(button(f"stop:{i.id}", "Annuler", "danger"))], ephemeral=True)


@bot.component(re.compile("^stop:"))
async def stop(i):
    await bot.cancel_timer("annonce:" + i.component_id[5:])
    await i.update("Annonce annulée.")


@bot.timer("annonce")
async def annoncer(d):
    if d["tous"]:
        await bot.later(f"annonce:{d['id']}", seconds=d["tous"], data=d)
    await bot.send(d["salon"], d["message"])


bot.run()
