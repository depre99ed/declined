"""Sauvegarde la structure du serveur (rôles, catégories, salons, exceptions, emojis, rôles des membres) et recrée ce qui manque.

    python exemples/sauvegarde.py [ligne d'ajout]

Droits à cocher : donner des rôles, créer et modifier des salons, gérer les emojis, joindre des fichiers.
Les messages ne sont pas sauvegardés. Le bot ne rend que des droits qu'il a lui-même.
"""
import base64
import json
import re
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, button, embed, row  # noqa: E402

GARDEES = 7
bot = Bot(dir="bot-sauvegarde", name="Sauvegarde", join=sys.argv[1] if len(sys.argv) > 1 else None)
ADMIN = ["MANAGE_SERVER"]


async def image(id):
    with tempfile.TemporaryDirectory() as d:
        try:
            await bot.call("saveImage", id=id, path=str(Path(d, "i")))
            return base64.b64encode(Path(d, "i").read_bytes()).decode()
        except DeclinedError:
            return None


async def photographier(serveur):
    """Une clé de mémoire fait 256 Kio au plus : chaque emoji a la sienne, gardée une fois."""
    s, quand = bot.servers[serveur], int(time.time())
    for e in s["emojis"]:
        if not await bot.store.get(f"emoji:{e['id']}") and (b := await image(e["image"]["id"])):
            await bot.store.set(f"emoji:{e['id']}", b)
    garde = lambda x, *cles: {k: x.get(k) for k in ("id", "name", *cles)}  # noqa: E731
    photo = {"le": quand, "nom": s["name"],
             "roles": [garde(r, "color", "hoist", "mentionable", "position", "permissions") for r in s["roles"]],
             "categories": [garde(c, "position") for c in s["categories"]],
             "salons": [garde(c, "kind", "categoryId", "topic", "position", "private", "overwrites", "slowmodeSeconds", "userLimit", "forum", "forumTags") for c in s["channels"]],
             "emojis": [garde(e) for e in s["emojis"]], "membres": {m["userId"]: m["roleIds"] for m in s["members"]}}
    await bot.store.set(f"photo:{serveur}:{quand}", photo)
    for vieille in (await liste(serveur))[GARDEES:]:
        await bot.store.delete(f"photo:{serveur}:{vieille}")
    return photo


async def liste(serveur):
    return sorted((int(k.rsplit(":", 1)[1]) for k in await bot.store.keys() if k.startswith(f"photo:{serveur}:")), reverse=True)


@bot.every("chaque-jour", 86400)
async def chaque_jour(_):
    for s in bot.servers:
        await photographier(s)


def resume(p):
    return f"{len(p['roles']) - 1} rôles, {len(p['categories'])} catégories, {len(p['salons'])} salons, {len(p['emojis'])} emojis, {len(p['membres'])} membres"


@bot.command("sauvegarder", "Sauvegarde maintenant, et t'envoie le fichier", permissions=ADMIN, dm=False)
async def sauvegarder(i):
    await i.wait()
    p = await photographier(i.server_id)
    with tempfile.TemporaryDirectory() as d:
        f = Path(d, time.strftime("serveur-%Y-%m-%d-%Hh%M.json"))
        f.write_text(json.dumps(p, ensure_ascii=False, indent=1), "utf-8")
        await i.reply(embeds=[embed("Sauvegarde faite", resume(p))], files=[f], ephemeral=True)


@bot.command("restaurer", "Recrée ce qui manque depuis une sauvegarde", permissions=ADMIN, dm=False)
async def restaurer(i):
    l = await liste(i.server_id)
    if not l:
        return await i.fail("Aucune sauvegarde.")
    boutons = [button(f"photo:{t}", time.strftime("%d/%m %H:%M", time.localtime(t))) for t in l[:5]]
    await i.reply("Laquelle ? Rien n'est supprimé : seul ce qui manque revient.", components=[row(*boutons)], ephemeral=True)


async def manque(quoi, erreurs):
    """Une étape qui échoue n'arrête pas les autres."""
    try:
        return await quoi
    except DeclinedError as e:
        erreurs.append(str(e))


async def reconstruire(s, p):
    actuel, neuf, erreurs, faits = bot.servers[s], {s: s}, [], 0

    def pareil(vieux, l):
        """Le même, ou à défaut un du même nom."""
        return next((x["id"] for x in l if x["id"] == vieux["id"]), None) or next((x["id"] for x in l if x["name"] == vieux["name"]), None)
    mes_droits = set(actuel["myPermissions"])
    for r in p["roles"]:
        neuf[r["id"]] = neuf.get(r["id"]) or pareil(r, actuel["roles"])
        if not neuf[r["id"]] and (n := await manque(bot.call("createRole", serverId=s, name=r["name"]), erreurs)):
            neuf[r["id"]], faits = n["id"], faits + 1
            await manque(bot.call("updateRole", serverId=s, roleId=n["id"], color=r["color"], hoist=r["hoist"], mentionable=r["mentionable"], permissions=[d for d in r["permissions"] if d in mes_droits]), erreurs)
    for c in p["categories"]:
        neuf[c["id"]] = pareil(c, actuel["categories"])
        if not neuf[c["id"]] and (n := await manque(bot.call("createCategory", serverId=s, name=c["name"]), erreurs)):
            neuf[c["id"]], faits = n["id"], faits + 1
    membres = {m["userId"] for m in actuel["members"]}
    for c in sorted(p["salons"], key=lambda c: c["position"]):
        if pareil(c, actuel["channels"]):
            continue
        n = await manque(bot.call("createChannel", serverId=s, name=c["name"], kind=c["kind"], categoryId=neuf.get(c["categoryId"]), private=c["private"], forum=c["forum"], tags=[{"name": t["name"]} for t in c["forumTags"]]), erreurs)
        if n:
            faits += 1
            ex = [{**o, "targetId": neuf.get(o["targetId"], o["targetId"])} for o in c["overwrites"] if o["targetId"] in membres - {bot.me["userId"]} or neuf.get(o["targetId"])]
            ex = [{**o, "allow": [d for d in o["allow"] if d in mes_droits]} for o in ex] + [{"targetId": bot.me["userId"], "targetKind": "member", "allow": ["VIEW_CHANNEL"], "deny": []}]
            await manque(bot.call("updateChannel", channelId=n["id"], topic=c["topic"], slowmodeSeconds=c["slowmodeSeconds"], userLimit=c["userLimit"], overwrites=ex), erreurs)
    for e in p["emojis"]:
        b = None if pareil(e, actuel["emojis"]) else await bot.store.get(f"emoji:{e['id']}")
        if b:
            with tempfile.TemporaryDirectory() as d:
                f = Path(d, "emoji.png")
                f.write_bytes(base64.b64decode(b))
                faits += bool(await manque(bot.call("addEmoji", serverId=s, name=e["name"], path=str(f)), erreurs))
    recrees = {v: n for v, n in neuf.items() if n and v != n}
    for m in actuel["members"]:  # chacun retrouve les rôles recréés
        rendre = [recrees[r] for r in p["membres"].get(m["userId"], []) if r in recrees]
        if rendre:
            await manque(bot.call("setMemberRoles", serverId=s, userId=m["userId"], roleIds=list({*m["roleIds"], *rendre})), erreurs)
    return faits, erreurs


@bot.component(re.compile("^photo:"))
async def choisie(i):
    if "MANAGE_SERVER" not in i.permissions:
        return await i.fail("Réservé à qui gère le serveur.")
    p = await bot.store.get(f"photo:{i.server_id}:{i.component_id[6:]}")
    if not p:
        return await i.fail("Cette sauvegarde n'existe plus.")
    await i.wait()
    faits, erreurs = await reconstruire(i.server_id, p)
    await i.reply(embeds=[embed("Restauration finie", f"{faits} élément(s) recréé(s)." + ("\nNon faits : " + " ; ".join(dict.fromkeys(erreurs)) if erreurs else ""))], ephemeral=True)


bot.run()
