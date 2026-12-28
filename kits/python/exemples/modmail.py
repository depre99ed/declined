"""Modmail : on écrit au bot en privé, l'équipe répond depuis un salon du serveur.

    python exemples/modmail.py [ligne d'ajout]

Droits à cocher : joindre des fichiers, donner des rôles, créer et modifier des salons. En ajoutant le bot, coche aussi
« Les salons qu'il crée lui-même » : sans cela, il ne voit pas les réponses de l'équipe.
"""
import asyncio
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, embed  # noqa: E402

bot = Bot(dir="bot-modmail", name="Contact", join=sys.argv[1] if len(sys.argv) > 1 else None)
EQUIPE = ["MANAGE_MESSAGES"]
verrou = asyncio.Lock()  # un message à la fois : dans l'ordre, et un seul salon par personne


@bot.command("installer", "Reçoit les messages privés dans ce serveur", permissions=["MANAGE_SERVER"], dm=False, options=[
    {"type": "role", "name": "équipe", "description": "Qui répond", "required": True},
    {"type": "boolean", "name": "anonyme", "description": "Cacher le nom de qui répond"}])
async def installer(i):
    k = await bot.call("createCategory", serverId=i.server_id, name="Contact")
    await bot.store.set("modmail", {"serveur": i.server_id, "categorie": k["id"], "equipe": i.options["équipe"], "anonyme": i.options.get("anonyme", False)})
    await i.reply("C'est prêt : écrivez-moi en privé.", ephemeral=True)


async def conversation(qui):
    """Le salon de cette personne, créé au premier message."""
    c, r = await bot.store.get(f"qui:{qui}"), await bot.store.get("modmail")
    if c:
        return c
    nom = (await bot.call("getUser", userId=qui))["displayName"]
    c = (await bot.call("createChannel", serverId=r["serveur"], name=f"contact-{nom}"[:90], kind="text", categoryId=r["categorie"], private=True))["id"]
    acces = ["VIEW_CHANNEL", "SEND_MESSAGES", "READ_HISTORY", "ATTACH_FILES"]
    await bot.call("updateChannel", channelId=c, overwrites=[{"targetId": r["serveur"], "targetKind": "role", "allow": [], "deny": ["VIEW_CHANNEL"]}, *({"targetId": t, "targetKind": k, "allow": acces, "deny": []} for t, k in ((bot.me["userId"], "member"), (r["equipe"], "role")))])
    await bot.store.set(f"qui:{qui}", c)
    await bot.store.set(f"salon:{c}", qui)
    await bot.send(c, f"<@&{r['equipe']}>", embeds=[embed(f"Message de {nom}", f"<@{qui}> écrit en privé. Répondez ici ; un message qui commence par « // » reste entre vous.")])
    return c


async def transmettre(m, salon, auteur):
    """Recopie un message, fichiers compris."""
    with tempfile.TemporaryDirectory() as d:
        fichiers = []
        for n, a in enumerate(m["attachments"][:10]):
            f = Path(d, str(n), Path(a["name"]).name)
            f.parent.mkdir()
            await bot.call("saveAttachment", attachmentId=a["id"], path=str(f))
            fichiers.append(f)
        await bot.send(salon, f"**{auteur}** : {m['content']}"[:4000], files=fichiers)


@bot.on("message")
async def message(m):
    async with verrou:
        await relayer(m)


async def relayer(m):
    r = await bot.store.get("modmail")
    if not r or m.get("webhook"):
        return
    qui = m["authorId"]
    if m["channelId"].startswith("d"):  # conversation privée
        if qui in await bot.store.get("bloques", []):
            return
        neuf = not await bot.store.get(f"qui:{qui}")
        await transmettre(m, await conversation(qui), (await bot.call("getUser", userId=qui))["displayName"])
        if neuf:
            await bot.send(m["channelId"], "Ton message est arrivé à l'équipe. Elle te répondra ici.")
    elif (cible := await bot.store.get(f"salon:{m['channelId']}")) and not m["content"].startswith("//"):
        nom = "L'équipe" if r["anonyme"] else (await bot.call("getUser", userId=qui))["displayName"]
        try:
            await transmettre(m, (await bot.call("openDm", userId=cible))["id"], nom)
            await bot.react(m["channelId"], m["id"], "✅")
        except DeclinedError as e:
            await bot.send(m["channelId"], f"Non transmis : {e}")


async def clore(salon):
    qui = await bot.store.get(f"salon:{salon}")
    await bot.store.delete(f"salon:{salon}")
    if qui:
        await bot.store.delete(f"qui:{qui}")
    return qui


@bot.command("clore", "Ferme cette conversation", permissions=EQUIPE, dm=False)
async def c_clore(i):
    qui = await clore(i.channel_id)
    if not qui:
        return await i.fail("Ce salon n'est pas une conversation.")
    await i.done()
    await bot.direct(qui, "L'équipe a fermé cette conversation. Écris de nouveau si besoin.")
    await bot.call("deleteChannel", channelId=i.channel_id)


@bot.command("écrire", "Écrit en premier à quelqu'un", permissions=EQUIPE, dm=False, options=[{"type": "user", "name": "personne", "description": "À qui", "required": True}, {"type": "string", "name": "message", "description": "Le message", "required": True}])
async def c_ecrire(i):
    await bot.direct(i.options["personne"], i.options["message"])
    await i.reply(f"Envoyé. La suite : <#{await conversation(i.options['personne'])}>", ephemeral=True)


@bot.command("bloquer", "Ignore les messages privés d'une personne, ou les accepte de nouveau", permissions=EQUIPE, dm=False, options=[{"type": "user", "name": "personne", "description": "Qui", "required": True}])
async def c_bloquer(i):
    l, qui = await bot.store.get("bloques", []), i.options["personne"]
    await bot.store.set("bloques", [x for x in l if x != qui] if qui in l else [*l, qui])
    await i.reply("De nouveau accepté." if qui in l else "Bloqué.", ephemeral=True)


@bot.on("channelDelete")
async def supprime(e):
    await clore(e["channel"]["id"])


bot.run()
