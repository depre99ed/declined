"""Salons vivants : compteurs dans des noms de salon, et salons vocaux créés à la demande.

    python exemples/salons.py [ligne d'ajout]

Droits à cocher : créer et modifier des salons, donner des rôles, déplacer des membres, jouer du son en vocal (pour savoir
qui est où ; ce bot n'y entre jamais).
"""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, button, embed, field, input, row  # noqa: E402

bot = Bot(dir="bot-salons", name="Salons", join=sys.argv[1] if len(sys.argv) > 1 else None)
statuts = {}
MESURES = {"membres": "Membres", "en-ligne": "En ligne", "bots": "Bots", "vocal": "En vocal"}


# ---------- compteurs ----------
async def mesurer(serveur, quoi):
    s = bot.servers[serveur]
    bots = {b["userId"] for b in s["bots"]}
    gens = [m["userId"] for m in s["members"] if m["userId"] not in bots]
    if quoi == "membres":
        return len(gens)
    if quoi == "bots":
        return len(bots)
    if quoi == "vocal":
        salons = {c["id"] for c in s["channels"]}
        return sum(e["userId"] in gens for c, l in (await bot.call("getVoiceStates")).items() if c in salons for e in l)
    for u in gens:
        if u not in statuts:
            try:
                statuts[u] = (await bot.call("getUser", userId=u))["status"]
            except DeclinedError:
                pass  # ses clés ne sont pas encore arrivées
    return sum(statuts.get(u) in ("online", "idle", "dnd") for u in gens)


@bot.command("compteur", "Un salon dont le nom affiche un nombre", permissions=["MANAGE_CHANNELS"], dm=False, options=[{"type": "string", "name": "quoi", "description": "Ce qui est compté", "required": True, "choices": [{"name": v, "value": k} for k, v in MESURES.items()]}])
async def c_compteur(i):
    quoi = i.options["quoi"]
    n = await mesurer(i.server_id, quoi)
    c = await bot.call("createChannel", serverId=i.server_id, name=f"{MESURES[quoi]} : {n}", kind="voice", categoryId=None, private=False)
    # Visible, mais personne n'y entre.
    await bot.call("updateChannel", channelId=c["id"], overwrites=[{"targetId": i.server_id, "targetKind": "role", "allow": [], "deny": ["CONNECT"]}])
    await bot.store.set(f"compteur:{c['id']}", {"serveur": i.server_id, "quoi": quoi, "n": n})
    await i.reply("Compteur créé.", ephemeral=True)


@bot.every("compteurs", 10)
async def compteurs(_=None):
    """Un salon n'est renommé que si son nombre a changé."""
    for cle in await bot.store.keys():
        if cle.startswith("compteur:"):
            c = await bot.store.get(cle)
            n = await mesurer(c["serveur"], c["quoi"])
            if n != c["n"]:
                try:
                    await bot.call("updateChannel", channelId=cle[9:], name=f"{MESURES[c['quoi']]} : {n}")
                    await bot.store.set(cle, {**c, "n": n})
                except DeclinedError:
                    await bot.store.delete(cle)  # salon supprimé à la main


@bot.on("userUpdate")
async def statut(e):
    statuts[e["userId"]] = e["status"]


# ---------- vocaux à la demande ----------
@bot.command("créateur", "Un salon vocal qui en crée un pour chaque personne qui y entre", permissions=["MANAGE_CHANNELS"], dm=False)
async def c_createur(i):
    c = await bot.call("createChannel", serverId=i.server_id, name="➕ Créer un salon", kind="voice", categoryId=None, private=False)
    await bot.store.set(f"createur:{c['id']}", i.server_id)
    await i.reply("Salon créé.", ephemeral=True)


def panneau(salon):
    return [row(button(f"v:nom:{salon}", "Renommer"), button(f"v:places:{salon}", "Places"), button(f"v:fermer:{salon}", "Fermer / ouvrir"))]


@bot.on("voiceJoin")
async def entre(e):
    serveur, qui = await bot.store.get(f"createur:{e['channelId']}"), e["userId"]
    if not serveur:
        return
    depart = next(c for c in bot.servers[serveur]["channels"] if c["id"] == e["channelId"])
    nom = (await bot.call("getUser", userId=qui))["displayName"]
    c = await bot.call("createChannel", serverId=serveur, name=f"Salon de {nom}"[:100], kind="voice", categoryId=depart["categoryId"], private=False)
    await bot.store.set(f"temporaire:{c['id']}", {"serveur": serveur, "qui": qui})
    try:
        await bot.call("moveMember", channelId=e["channelId"], userId=qui, toChannelId=c["id"])
    except DeclinedError as x:
        print("Non déplacé :", x)
        return await bot.call("deleteChannel", channelId=c["id"])
    await bot.direct(qui, embeds=[embed("Ton salon vocal", f"<#{c['id']}> disparaîtra quand il sera vide.")], components=panneau(c["id"]))


@bot.on("voiceLeave")
async def sort(e):
    if await bot.store.get(f"temporaire:{e['channelId']}") and not (await bot.call("getVoiceStates")).get(e["channelId"]):
        await bot.store.delete(f"temporaire:{e['channelId']}")
        await bot.call("deleteChannel", channelId=e["channelId"])


@bot.on("ready")
async def menage(_):
    """Les salons vidés pendant que le bot était arrêté."""
    etats = await bot.call("getVoiceStates")
    for cle in await bot.store.keys():
        if cle.startswith("temporaire:") and not etats.get(cle[11:]):
            await bot.store.delete(cle)
            try:
                await bot.call("deleteChannel", channelId=cle[11:])
            except DeclinedError:
                pass  # déjà supprimé


async def a_moi(i, salon):
    t = await bot.store.get(f"temporaire:{salon}")
    if not t or t["qui"] != i.user_id:
        await i.fail("Ce salon n'existe plus, ou n'est pas à toi.")
    return t if t and t["qui"] == i.user_id else None


@bot.component(re.compile("^v:"))
async def regler(i):
    _, quoi, salon = i.component_id.split(":")
    t = await a_moi(i, salon)
    if not t:
        return
    if quoi != "fermer":
        return await i.form(f"v:{quoi}:{salon}", "Ton salon", [field("Nouveau nom" if quoi == "nom" else "Places (0 : sans limite)", input("valeur", max=100 if quoi == "nom" else 2))])
    c = next(c for c in bot.servers[t["serveur"]]["channels"] if c["id"] == salon)
    ferme = any("CONNECT" in o["deny"] for o in c["overwrites"])
    dedans = {i.user_id, *(e["userId"] for e in (await bot.call("getVoiceStates")).get(salon, []))}
    # Ceux qui sont déjà dedans gardent leur place.
    await bot.call("updateChannel", channelId=salon, overwrites=[] if ferme else [{"targetId": t["serveur"], "targetKind": "role", "allow": [], "deny": ["CONNECT"]}, *({"targetId": u, "targetKind": "member", "allow": ["CONNECT"], "deny": []} for u in dedans)])
    await i.reply("Ouvert à tous." if ferme else "Fermé : plus personne n'entre.", ephemeral=True)


@bot.form(re.compile("^v:"))
async def regle(i):
    _, quoi, salon = i.form_id.split(":")
    if not await a_moi(i, salon):
        return
    v = i.values["valeur"].strip()
    if quoi == "places" and not v.isdigit():
        return await i.fail("Écris un nombre.")
    await bot.call("updateChannel", channelId=salon, **({"name": v} if quoi == "nom" else {"userLimit": int(v)}))
    await i.reply("C'est réglé.", ephemeral=True)


bot.run()
