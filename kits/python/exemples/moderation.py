"""Modération : filtre des messages, avertissements avec paliers, sanctions à durée, quarantaine, historique.

    python exemples/moderation.py [ligne d'ajout]

Droits à cocher : supprimer les messages des autres, exclure temporairement, expulser, bannir, donner des rôles, créer et
modifier des salons. Salons à ouvrir : ceux à filtrer. Le rôle du bot doit être au-dessus de ceux qu'il gère.
"""
import asyncio
import re
import sys
import time
import unicodedata
from collections import defaultdict, deque
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, embed  # noqa: E402

INTERDITS = ["arnaque-gratuite", "motinterdit"]  # à compléter
SITES_PERMIS = ["wikipedia.org", "youtube.com"]
PALIERS = {3: ("exclure", 600), 5: ("exclure", 86400), 7: ("expulser", 0)}  # avertissements actifs → sanction
ACTIFS = 30 * 86400  # un avertissement compte pendant 30 jours
bot = Bot(dir="bot-moderation", name="Modération", join=sys.argv[1] if len(sys.argv) > 1 else None)
recents = defaultdict(lambda: deque(maxlen=12))  # derniers messages de chacun : (heure, texte)
STAFF = ["MODERATE_MEMBERS"]
verrou = asyncio.Lock()  # deux fautes au même instant comptent pour deux
QUI = {"type": "user", "name": "personne", "description": "Qui", "required": True}
POURQUOI = {"type": "string", "name": "raison", "description": "Pourquoi", "maxLength": 300}
DUREE = {"type": "string", "name": "durée", "description": "10m, 2h, 7j"}


MAL_ECRIT = "Écris une durée comme 10m, 2h ou 7j."


def secondes(t):
    """Rend 0 si ce n'est pas une durée."""
    m = re.fullmatch(r"(\d{1,4})\s*([smhj])", (t or "").strip().lower())
    return m and int(m[1]) * {"s": 1, "m": 60, "h": 3600, "j": 86400}[m[2]] or 0


# ---------- fiche de chaque personne ----------
async def fiche(serveur, qui):
    return await bot.store.get(f"fiche:{serveur}:{qui}", [])


async def noter(serveur, qui, genre, raison, par):
    async with verrou:
        f = await fiche(serveur, qui)
        f.append({"n": max((x["n"] for x in f), default=0) + 1, "genre": genre, "raison": raison, "par": par, "le": int(time.time())})
        await bot.store.set(f"fiche:{serveur}:{qui}", f[-200:])
    return f


async def avertir(serveur, qui, raison, par):
    """Note l'avertissement, prévient la personne, et applique le palier atteint."""
    f = await noter(serveur, qui, "avertissement", raison, par)
    n = sum(x["genre"] == "avertissement" and time.time() - x["le"] < ACTIFS for x in f)
    genre, duree = PALIERS.get(n, (None, 0))
    try:
        await bot.direct(qui, embeds=[embed("Avertissement", raison, color="#d9822b", footer=f"{n} avertissement(s) actif(s)")])
    except DeclinedError:
        pass  # elle n'est plus joignable
    if genre == "exclure":
        await bot.call("timeoutMember", serverId=serveur, userId=qui, seconds=duree)
    elif genre == "expulser":
        await bot.call("kickMember", serverId=serveur, userId=qui, reason=raison)
    if genre:
        await noter(serveur, qui, genre, f"palier : {n} avertissements", bot.me["userId"])
    return n, genre


# ---------- filtre ----------
def faute(qui, texte):
    """Ce qui ne va pas dans ce message, ou None."""
    maintenant, plat = time.time(), unicodedata.normalize("NFKD", texte.lower())
    recents[qui].append((maintenant, plat))
    vifs = [t for h, t in recents[qui] if maintenant - h < 8]
    lettres = [c for c in texte if c.isalpha()]
    sites = re.findall(r"https?://(?:www\.)?([^/\s>]+)", texte.lower())
    regles = [
        ("mot interdit", any(m in plat for m in INTERDITS)),
        ("invitation", "dcl1" in plat),
        ("lien non autorisé", any(not any(s == p or s.endswith("." + p) for p in SITES_PERMIS) for s in sites)),
        ("messages trop rapides", len(vifs) >= 6),
        ("message répété", len(plat) > 3 and vifs.count(plat) >= 3),
        ("trop de majuscules", len(lettres) > 15 and sum(c.isupper() for c in lettres) > 0.8 * len(lettres)),
        ("trop de mentions", len(set(re.findall(r"<@[0-9a-f]{64}>", texte))) > 5 or "@everyone" in texte),
        ("trop de lignes", texte.count("\n") > 25),
        ("texte illisible", sum(unicodedata.combining(c) > 0 for c in plat) > max(12, len(plat) // 2)),
    ]
    return next((nom for nom, oui in regles if oui), None)


def exempte(serveur, qui):
    """Le propriétaire, et qui peut déjà modérer."""
    s = bot.servers[serveur]
    roles = next((m["roleIds"] for m in s["members"] if m["userId"] == qui), [])
    return qui == s["ownerId"] or any(r["id"] in roles and {"ADMINISTRATOR", "MODERATE_MEMBERS"} & set(r["permissions"]) for r in s["roles"])


def serveur_de(salon):
    return next((s["id"] for s in bot.servers.values() if any(c["id"] == salon for c in s["channels"])), None)


@bot.on("message")
@bot.on("messageUpdate")
async def filtre(m):
    serveur = serveur_de(m["channelId"])
    if not serveur or m.get("webhook") or exempte(serveur, m["authorId"]):
        return
    raison = faute(m["authorId"], m["content"])
    if raison:
        await bot.remove(m["channelId"], m["id"])
        await avertir(serveur, m["authorId"], f"Filtre : {raison}", bot.me["userId"])


# ---------- commandes ----------
@bot.command("avertir", "Avertit une personne", options=[QUI, {**POURQUOI, "required": True}], permissions=STAFF, dm=False)
async def c_avertir(i):
    n, genre = await avertir(i.server_id, i.options["personne"], i.options["raison"], i.user_id)
    await i.reply(f"<@{i.options['personne']}> : {n} avertissement(s)." + (f" Palier atteint : {genre}." if genre else ""), silent=True)


@bot.command("fiche", "Historique d'une personne", options=[QUI], permissions=STAFF, dm=False)
async def c_fiche(i):
    f = await fiche(i.server_id, i.options["personne"])
    lignes = [f"`{x['n']}` {time.strftime('%d/%m/%Y', time.localtime(x['le']))} **{x['genre']}** · {x['raison'] or 'sans raison'}" for x in f[-20:]]
    await i.reply(embeds=[embed("Historique", "\n".join(lignes) or "Rien à signaler.")], ephemeral=True)


@bot.command("retirer", "Retire une ligne de la fiche", options=[QUI, {"type": "integer", "name": "numéro", "description": "Son numéro dans /fiche", "required": True}], permissions=STAFF, dm=False)
async def c_retirer(i):
    f, n = await fiche(i.server_id, i.options["personne"]), i.options["numéro"]
    await bot.store.set(f"fiche:{i.server_id}:{i.options['personne']}", [x for x in f if x["n"] != n])
    await i.reply("Retiré." if any(x["n"] == n for x in f) else "Ce numéro n'existe pas.", ephemeral=True)


@bot.command("note", "Note privée pour l'équipe", options=[QUI, {**POURQUOI, "name": "texte", "description": "La note", "required": True}], permissions=STAFF, dm=False)
async def c_note(i):
    await noter(i.server_id, i.options["personne"], "note", i.options["texte"], i.user_id)
    await i.reply("Noté.", ephemeral=True)


@bot.command("exclure", "Exclut pour un temps (rien : lève l'exclusion)", options=[QUI, DUREE, POURQUOI], permissions=STAFF, dm=False)
async def c_exclure(i):
    qui, duree = i.options["personne"], i.options.get("durée")
    s = secondes(duree) if duree else None
    if duree and not s:
        return await i.fail(MAL_ECRIT)
    await bot.call("timeoutMember", serverId=i.server_id, userId=qui, seconds=s)
    await noter(i.server_id, qui, "exclusion" if s else "exclusion levée", i.options.get("raison", ""), i.user_id)
    await i.reply(f"<@{qui}> : exclusion {duree or 'levée'}.", silent=True)


@bot.command("expulser", "Expulse du serveur", options=[QUI, POURQUOI], permissions=["KICK_MEMBERS"], dm=False)
async def c_expulser(i):
    await bot.call("kickMember", serverId=i.server_id, userId=i.options["personne"], reason=i.options.get("raison"))
    await noter(i.server_id, i.options["personne"], "expulsion", i.options.get("raison", ""), i.user_id)
    await i.reply("C'est fait.", ephemeral=True)


@bot.command("bannir", "Bannit, pour toujours ou pour un temps", options=[QUI, DUREE, POURQUOI], permissions=["BAN_MEMBERS"], dm=False)
async def c_bannir(i):
    qui, duree = i.options["personne"], i.options.get("durée")
    s = secondes(duree) if duree else 0
    if duree and not s:
        return await i.fail(MAL_ECRIT)
    await bot.call("banMember", serverId=i.server_id, userId=qui, reason=i.options.get("raison"))
    await noter(i.server_id, qui, "bannissement", f"{duree or 'définitif'} · {i.options.get('raison', '')}", i.user_id)
    if s:  # gardé après un redémarrage
        await bot.later(f"debannir:{i.id}", seconds=s, data={"serveur": i.server_id, "qui": qui})
    await i.reply("C'est fait.", ephemeral=True)


@bot.timer("debannir")
async def debannir(d):
    await bot.call("unbanMember", serverId=d["serveur"], userId=d["qui"])


async def bannis(i):
    l = await bot.call("listBans", serverId=i.server_id)
    noms = [((await bot.call("getUser", userId=b["userId"]))["displayName"], b["userId"]) for b in l[:25]]
    await i.suggest([{"name": n, "value": u} for n, u in noms if i.options.get("personne", "").lower() in n.lower()])


@bot.command("débannir", "Lève un bannissement", options=[{"type": "string", "name": "personne", "description": "Qui", "required": True, "autocomplete": True}], permissions=["BAN_MEMBERS"], dm=False, suggest=bannis)
async def c_debannir(i):
    await debannir({"serveur": i.server_id, "qui": i.options["personne"]})
    await i.reply("C'est fait.", ephemeral=True)


@bot.command("quarantaine", "Met de côté les rôles d'une personne, et la fait taire", options=[QUI, {**DUREE, "required": True}, POURQUOI], permissions=["MANAGE_ROLES", "MODERATE_MEMBERS"], dm=False)
async def c_quarantaine(i):
    qui, s = i.options["personne"], secondes(i.options["durée"])
    if not s:
        return await i.fail(MAL_ECRIT)
    roles = next(m["roleIds"] for m in bot.servers[i.server_id]["members"] if m["userId"] == qui)
    await bot.call("setMemberRoles", serverId=i.server_id, userId=qui, roleIds=[])
    await bot.call("timeoutMember", serverId=i.server_id, userId=qui, seconds=s)
    await noter(i.server_id, qui, "quarantaine", i.options.get("raison", ""), i.user_id)
    await bot.later(f"rendre:{i.id}", seconds=s, data={"serveur": i.server_id, "qui": qui, "roles": roles})
    await i.reply(f"<@{qui}> est en quarantaine pour {i.options['durée']}.", silent=True)


@bot.timer("rendre")
async def rendre(d):  # l'exclusion, de même durée, finit toute seule
    connus = {r["id"] for r in bot.servers[d["serveur"]]["roles"]}
    await bot.call("setMemberRoles", serverId=d["serveur"], userId=d["qui"], roleIds=[r for r in d["roles"] if r in connus])


@bot.command("nettoyer", "Efface les derniers messages du salon", options=[{"type": "integer", "name": "nombre", "description": "Combien", "required": True, "min": 1, "max": 100}, {**QUI, "required": False}], permissions=["MANAGE_MESSAGES"], dm=False)
async def c_nettoyer(i):
    page = await bot.call("listMessages", channelId=i.channel_id, limit=200)  # ceux que le bot a reçus
    ids = [m["id"] for m in page["messages"] if i.options.get("personne") in (None, m["authorId"])][-i.options["nombre"]:]
    if ids:
        await bot.remove_many(i.channel_id, ids)
    await i.reply(f"{len(ids)} message(s) effacé(s).", ephemeral=True)


async def fermer(serveur, salon, oui):
    """Retire ou rend à tout le monde le droit d'écrire, sans toucher aux autres exceptions."""
    c = next(c for c in bot.servers[serveur]["channels"] if c["id"] == salon)
    tous = next((o for o in c["overwrites"] if o["targetId"] == serveur), {"targetId": serveur, "targetKind": "role", "allow": [], "deny": []})
    refus = [d for d in tous["deny"] if d != "SEND_MESSAGES"] + (["SEND_MESSAGES"] if oui else [])
    moi = {"targetId": bot.me["userId"], "targetKind": "member", "allow": ["SEND_MESSAGES"], "deny": []}
    autres = [o for o in c["overwrites"] if o["targetId"] not in (serveur, bot.me["userId"])]
    await bot.call("updateChannel", channelId=salon, overwrites=[*autres, {**tous, "deny": refus}, moi])


@bot.command("verrou", "Ferme ou rouvre l'écriture", permissions=["MANAGE_CHANNELS"], dm=False, options=[
    {"type": "string", "name": "action", "description": "Quoi", "required": True, "choices": [{"name": "Fermer", "value": "fermer"}, {"name": "Rouvrir", "value": "rouvrir"}]},
    {"type": "boolean", "name": "partout", "description": "Tous les salons textuels"}])
async def c_verrou(i):
    await i.wait()
    salons = [c["id"] for c in bot.servers[i.server_id]["channels"] if c["kind"] == "text"] if i.options.get("partout") else [i.channel_id]
    for c in salons:
        await fermer(i.server_id, c, i.options["action"] == "fermer")
    await i.reply(f"{len(salons)} salon(s) : c'est fait.", silent=True)


@bot.command("lent", "Mode lent de ce salon", options=[{"type": "integer", "name": "secondes", "description": "0 : éteint", "required": True, "min": 0, "max": 21600}], permissions=["MANAGE_CHANNELS"], dm=False)
async def c_lent(i):
    await bot.call("updateChannel", channelId=i.channel_id, slowmodeSeconds=i.options["secondes"])
    await i.reply("C'est réglé.", ephemeral=True)


bot.run()
