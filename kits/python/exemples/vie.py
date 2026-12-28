"""Vie du serveur : accueil, rôles au choix, suggestions, meilleurs messages, message collé en bas, réponses toutes faites,
absences, rôles à durée.

    python exemples/vie.py [ligne d'ajout]

Droits à cocher : donner des rôles, créer des fils, supprimer les messages des autres. Salons à ouvrir : ceux où le bot
répond, colle un message, ou guette les étoiles.
"""
import asyncio
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, button, date, embed, field, input, row, select  # noqa: E402

bot = Bot(dir="bot-vie", name="Vie du serveur", join=sys.argv[1] if len(sys.argv) > 1 else None)
GERER = ["MANAGE_SERVER"]
verrou = asyncio.Lock()  # deux clics, ou deux étoiles, au même instant ne s'effacent pas l'un l'autre
ETOILES = 2  # réactions ⭐ pour entrer au tableau
SENSIBLES = {"ADMINISTRATOR", "MANAGE_SERVER", "MANAGE_ROLES", "MANAGE_CHANNELS", "BAN_MEMBERS", "KICK_MEMBERS", "MODERATE_MEMBERS", "MANAGE_MESSAGES"}


def serveur_de(salon):
    return next((s for s in bot.servers.values() if any(c["id"] == salon for c in s["channels"])), None)


async def reglage(serveur, quoi, *defaut):
    return await bot.store.get(f"{quoi}:{serveur}", *defaut)


@bot.command("salon", "Choisit le salon d'une fonction", permissions=GERER, dm=False, options=[
    {"type": "string", "name": "fonction", "description": "Laquelle", "required": True, "choices": [{"name": "Accueil et départs", "value": "accueil"}, {"name": "Suggestions", "value": "suggestions"}, {"name": "Meilleurs messages", "value": "etoiles"}]},
    {"type": "channel", "name": "salon", "description": "Où", "required": True, "channelKinds": ["text"]}])
async def salon(i):
    await bot.store.set(f"{i.options['fonction']}:{i.server_id}", i.options["salon"])
    await i.reply("C'est réglé.", ephemeral=True)


# ---------- accueil ----------
@bot.on("memberJoin")
async def arrive(e):
    if c := await reglage(e["serverId"], "accueil"):
        n = len(bot.servers[e["serverId"]]["members"])
        await bot.send(c, embeds=[embed(f"Bienvenue sur {bot.servers[e['serverId']]['name']}", f"<@{e['member']['userId']}> nous rejoint. Nous sommes {n}.", color="#2f9e6e")])


@bot.on("memberLeave")
async def part(e):
    if c := await reglage(e["serverId"], "accueil"):
        await bot.send(c, f"<@{e['userId']}> est parti.", silent=True)


# ---------- rôles au choix ----------
@bot.command("rôles", "Pose ici un menu de rôles au choix", permissions=["MANAGE_ROLES"], dm=False, options=[{"type": "role", "name": f"rôle{n}", "description": "Un rôle", "required": n == 1} for n in range(1, 6)])
async def roles(i):
    connus = {r["id"]: r for r in bot.servers[i.server_id]["roles"]}
    choisis = [connus[v] for v in dict.fromkeys(i.options.values())]
    if any(SENSIBLES & set(r["permissions"]) for r in choisis):
        return await i.fail("Un de ces rôles donne un droit sensible : il ne se propose pas à tous.")
    await bot.send(i.channel_id, embeds=[embed("Choisis tes rôles", "Ce que tu ne choisis pas t'est retiré.")], components=[row(select("roles", [{"label": r["name"], "value": r["id"]} for r in choisis], min=0, max=len(choisis), placeholder="Mes rôles"))])
    await i.reply("Menu posé.", ephemeral=True)


@bot.component("roles")
async def choisir(i):
    page = await bot.call("listMessages", channelId=i.channel_id, limit=200)
    menu = next(m for m in page["messages"] if m["id"] == i.message_id)["rich"]["components"][0]["components"][0]
    proposes = {o["value"] for o in menu["options"]}
    actuels = next(m["roleIds"] for m in bot.servers[i.server_id]["members"] if m["userId"] == i.user_id)
    await bot.call("setMemberRoles", serverId=i.server_id, userId=i.user_id, roleIds=[*(r for r in actuels if r not in proposes), *i.values])
    await i.reply("Tes rôles sont à jour.", ephemeral=True)


# ---------- suggestions ----------
def carte(s):
    etat = {"attente": ("En attente", "#3b6ef5"), "oui": ("Acceptée", "#2f9e6e"), "non": ("Refusée", "#d64545")}[s["etat"]]
    votes = f"👍 {sum(v == 1 for v in s['votes'].values())}   👎 {sum(v == -1 for v in s['votes'].values())}"
    return {"embeds": [embed(f"Suggestion {s['n']}", s["texte"], color=etat[1], fields=[{"name": etat[0], "value": s.get("raison") or votes}], footer=votes)],
            "components": [row(button("s:1", "Pour", emoji="👍"), button("s:-1", "Contre", emoji="👎"), button("s:decider", "Décider"))] if s["etat"] == "attente" else []}


@bot.command("suggérer", "Propose une idée", dm=False, cooldown=30, options=[{"type": "string", "name": "idée", "description": "Ton idée", "required": True, "minLength": 10, "maxLength": 1500}])
async def suggerer(i):
    c = await reglage(i.server_id, "suggestions")
    if not c:
        return await i.fail("Les suggestions ne sont pas ouvertes.")
    n = await reglage(i.server_id, "numero", 0) + 1
    await bot.store.set(f"numero:{i.server_id}", n)
    s = {"n": n, "texte": i.options["idée"], "qui": i.user_id, "votes": {}, "etat": "attente", "salon": c}
    m = await bot.send(c, **carte(s))
    await bot.store.set(f"sugg:{m['id']}", s)
    await bot.call("createThread", channelId=c, messageId=m["id"], name=f"Suggestion {n}")
    await i.reply(f"Publiée dans <#{c}>.", ephemeral=True)


@bot.component(re.compile("^s:"))
async def voter(i):
    quoi = i.component_id[2:]
    if quoi == "decider":
        if "MANAGE_MESSAGES" not in i.permissions:
            return await i.fail("Réservé à l'équipe.")
        return await i.form(f"decision:{i.message_id}", "Décision", [
            field("Réponse", {"type": "radio", "id": "etat", "options": [{"label": "Acceptée", "value": "oui"}, {"label": "Refusée", "value": "non"}]}), field("Pourquoi", input("raison", required=False, max=500))])
    async with verrou:
        s, v = await bot.store.get(f"sugg:{i.message_id}"), int(quoi)
        s["votes"][i.user_id] = 0 if s["votes"].get(i.user_id) == v else v  # recliquer retire son vote
        await bot.store.set(f"sugg:{i.message_id}", s)
        await i.update(**carte(s))


@bot.form(re.compile("^decision:"))
async def decider(i):
    mid = i.form_id[9:]
    s = {**await bot.store.get(f"sugg:{mid}"), "etat": i.values["etat"], "raison": i.values["raison"]}
    await bot.store.set(f"sugg:{mid}", s)
    await bot.edit(s["salon"], mid, **carte(s))
    await i.reply("C'est noté.", ephemeral=True)
    await bot.direct(s["qui"], embeds=[embed(f"Ta suggestion {s['n']} est {'acceptée' if s['etat'] == 'oui' else 'refusée'}", s["raison"] or s["texte"][:300])])


# ---------- meilleurs messages ----------
@bot.on("reactionAdd")
@bot.on("reactionRemove")
async def etoile(e):
    if e["emoji"]["name"] == "⭐":
        async with verrou:
            await compter(e["channelId"], e["messageId"])


async def compter(salon, message):
    s = serveur_de(salon)
    c = s and await reglage(s["id"], "etoiles")
    if not c or salon == c:
        return
    page = await bot.call("listMessages", channelId=salon, limit=200)
    m = next((m for m in page["messages"] if m["id"] == message), None)
    if not m:
        return
    n = sum(u != m["authorId"] for r in m["reactions"] if r["emoji"]["name"] == "⭐" for u in r["userIds"])  # la sienne ne compte pas
    deja = await bot.store.get(f"etoile:{message}")
    corps = {"content": f"⭐ **{n}** · <#{salon}>", "embeds": [embed(None, m["content"] or "(fichier)", author={"name": (await bot.call("getUser", userId=m["authorId"]))["displayName"]}, timestamp=m["createdAt"])]}
    if deja and n < ETOILES:
        await bot.store.delete(f"etoile:{message}")
        await bot.remove(c, deja)
    elif deja:
        await bot.edit(c, deja, **corps)
    elif n >= ETOILES:
        await bot.store.set(f"etoile:{message}", (await bot.send(c, silent=True, **corps))["id"])


# ---------- message collé en bas, réponses toutes faites, absences ----------
@bot.command("coller", "Garde un message en bas de ce salon (vide : l'enlève)", permissions=GERER, dm=False, options=[{"type": "string", "name": "message", "description": "Le message", "maxLength": 1500}])
async def coller(i):
    vieux = await bot.store.get(f"colle:{i.channel_id}")
    if vieux and vieux.get("id"):
        await bot.remove(i.channel_id, vieux["id"])
    texte = i.options.get("message")
    await bot.store.set(f"colle:{i.channel_id}", {"texte": texte, "id": (await bot.send(i.channel_id, texte, silent=True))["id"]} if texte else None)
    await i.reply("C'est fait.", ephemeral=True)


@bot.timer("recoller")
async def recoller(c):
    """Quelques secondes après le dernier message, pour ne pas s'agiter pendant une conversation."""
    colle = await bot.store.get(f"colle:{c}")
    if colle:
        neuf = (await bot.send(c, colle["texte"], silent=True))["id"]
        await bot.store.set(f"colle:{c}", {**colle, "id": neuf})
        try:
            await bot.remove(c, colle["id"])
        except DeclinedError:
            pass  # supprimé à la main


@bot.command("réponse", "Répond tout seul quand un message contient un texte (réponse vide : l'enlève)", permissions=GERER, dm=False, options=[{"type": "string", "name": "quand", "description": "Texte guetté", "required": True, "minLength": 2, "maxLength": 100}, {"type": "string", "name": "réponse", "description": "{personne} cite l'auteur", "maxLength": 1500}])
async def reponse(i):
    l = await reglage(i.server_id, "reponses", {})
    l.pop(i.options["quand"].lower(), None)
    if i.options.get("réponse"):
        l[i.options["quand"].lower()] = i.options["réponse"]
    await bot.store.set(f"reponses:{i.server_id}", l)
    await i.reply(f"{len(l)} réponse(s) en place.", ephemeral=True)


@bot.command("absent", "Prévient ceux qui te citent", dm=False, options=[{"type": "string", "name": "raison", "description": "Pourquoi", "maxLength": 200}])
async def absent(i):
    await bot.store.set(f"absent:{i.user_id}", {"raison": i.options.get("raison", "sans précision"), "depuis": int(time.time())})
    await i.reply("Noté. Ton prochain message lèvera ton absence.", ephemeral=True)


@bot.on("message")
async def message(m):
    s, c = serveur_de(m["channelId"]), m["channelId"]
    if not s or any(b["userId"] == m["authorId"] for b in s["bots"]):
        return
    if await bot.store.get(f"absent:{m['authorId']}"):
        await bot.store.delete(f"absent:{m['authorId']}")
        await bot.send(c, f"Bon retour <@{m['authorId']}>.", silent=True)
    for u in set(re.findall(r"<@([0-9a-f]{64})>", m["content"])):
        if a := await bot.store.get(f"absent:{u}"):
            await bot.send(c, f"Cette personne est absente depuis {date(a['depuis'], 'R')} : {a['raison']}", replyTo=m["id"], silent=True)
    for quand, texte in (await reglage(s["id"], "reponses", {})).items():
        if quand in m["content"].lower():
            await bot.send(c, texte.replace("{personne}", f"<@{m['authorId']}>"), silent=True)
            break
    if await bot.store.get(f"colle:{c}"):
        await bot.later(f"recoller:{c}", seconds=3, data=c)


# ---------- rôle à durée ----------
@bot.command("prêter", "Donne un rôle pour un temps", permissions=["MANAGE_ROLES"], dm=False, options=[{"type": "user", "name": "personne", "description": "À qui", "required": True}, {"type": "role", "name": "rôle", "description": "Lequel", "required": True}, {"type": "integer", "name": "minutes", "description": "Combien de temps", "required": True, "min": 1, "max": 500000}])
async def preter(i):
    d = {"serveur": i.server_id, "qui": i.options["personne"], "role": i.options["rôle"]}
    await bot.add_role(d["serveur"], d["qui"], d["role"])
    await bot.later(f"reprendre:{i.id}", seconds=i.options["minutes"] * 60, data=d)
    await i.reply(f"Rôle prêté, repris {date(time.time() + i.options['minutes'] * 60, 'R')}.", ephemeral=True)


@bot.timer("reprendre")
async def reprendre(d):
    if any(m["userId"] == d["qui"] for m in bot.servers[d["serveur"]]["members"]):
        await bot.remove_role(d["serveur"], d["qui"], d["role"])


bot.run()
