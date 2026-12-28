"""Protection : vague d'arrivées, bots non prévus, et administrateur qui détruit le serveur.

    python exemples/protection.py [ligne d'ajout]

Droits à cocher : lire le journal des actions, exclure temporairement, expulser, donner des rôles, créer et modifier des salons.
Le rôle du bot doit être tout en haut : il ne peut rien contre quelqu'un placé au-dessus de lui, ni contre le propriétaire.
Un bot expulse cinq personnes au plus en dix minutes. Pendant une vague, les arrivants sont donc exclus (sans limite), et
l'équipe décide ensuite.
"""
import asyncio
import re
import sys
import time
from collections import defaultdict, deque
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, button, embed, row  # noqa: E402

VAGUE = (3, 30)  # arrivées, en secondes
LIMITES = {"channel_delete": 2, "role_delete": 2, "member_ban": 3, "member_kick": 3, "channel_create": 6, "role_create": 6, "emoji_delete": 5}
FENETRE = 60_000  # ms
DANGEREUX = {"ADMINISTRATOR", "MANAGE_SERVER", "MANAGE_ROLES", "BAN_MEMBERS", "KICK_MEMBERS"}
NOMS_SUSPECTS = re.compile(r"nitro gratuit|free nitro|crypto.?airdrop", re.I)
bot = Bot(dir="bot-protection", name="Protection", join=sys.argv[1] if len(sys.argv) > 1 else None)
arrivees = defaultdict(deque)
punis = {}  # (serveur, personne) → heure
verrou = asyncio.Lock()  # les suppressions se traitent une par une


async def alerte(serveur, titre, texte, boutons=()):
    """Dans le salon choisi avec /alertes, sinon en privé au propriétaire."""
    message = {"embeds": [embed(titre, texte, color="#d64545")], "components": [row(*boutons)] if boutons else []}
    salon = await bot.store.get(f"alertes:{serveur}")
    try:
        await (bot.send(salon, **message) if salon else bot.direct(bot.servers[serveur]["ownerId"], **message))
    except DeclinedError as e:
        print("Alerte non envoyée :", e)


@bot.command("alertes", "Écrit les alertes dans ce salon", permissions=["MANAGE_SERVER"], dm=False)
async def c_alertes(i):
    await bot.store.set(f"alertes:{i.server_id}", i.channel_id)
    await i.reply("Les alertes arriveront ici.", ephemeral=True)


# ---------- arrivées ----------
@bot.on("memberJoin")
async def arrive(e):
    serveur, qui = e["serverId"], e["member"]["userId"]
    s = bot.servers[serveur]
    if any(b["userId"] == qui for b in s["bots"]):
        # Son rôle arrive un peu après lui : `role_de_bot` le met de côté.
        await bot.store.set(f"bot:{serveur}:{qui}", e["member"]["roleIds"])
        await role_de_bot(e)
        return await alerte(serveur, "Nouveau bot", f"<@{qui}> reste sans rôle tant que personne ne l'accepte.", [button(f"bot-ok:{qui}", "Je l'ai ajouté", "success"), button(f"dehors:{qui}", "Expulser", "danger")])
    l = arrivees[serveur]
    l.append((time.time(), qui))
    while l and time.time() - l[0][0] > VAGUE[1]:
        l.popleft()
    if len(l) >= VAGUE[0]:
        for _, u in l:
            await exclure(serveur, u, 3600)
        if len(l) == VAGUE[0]:
            await alerte(serveur, "Vague d'arrivées", f"{len(l)} arrivées en {VAGUE[1]} s : les nouveaux sont exclus une heure.", [button("vague-ok", "Tout va bien, les libérer", "success")])
    elif NOMS_SUSPECTS.search((await personne(qui))["displayName"]):
        await exclure(serveur, qui, 86400)
        await alerte(serveur, "Nom suspect", f"<@{qui}> est exclu un jour.", [button(f"dehors:{qui}", "Expulser", "danger")])


@bot.on("memberUpdate")
async def role_de_bot(e):
    serveur, m = e["serverId"], e["member"]
    async with verrou:
        gardes = await bot.store.get(f"bot:{serveur}:{m['userId']}")
        if gardes is not None and m["roleIds"]:
            await bot.store.set(f"bot:{serveur}:{m['userId']}", list({*gardes, *m["roleIds"]}))
            await bot.call("setMemberRoles", serverId=serveur, userId=m["userId"], roleIds=[])


async def personne(qui):
    """Ses clés, donc son nom, arrivent un peu après la personne : openDm les attend."""
    await bot.call("openDm", userId=qui)
    return await bot.call("getUser", userId=qui)


async def exclure(serveur, qui, secondes):
    try:
        await bot.call("timeoutMember", serverId=serveur, userId=qui, seconds=secondes)
    except DeclinedError as e:
        print("Non exclu :", e)


@bot.component("vague-ok")
async def liberer(i):
    if "MODERATE_MEMBERS" not in i.permissions:
        return await i.fail("Réservé à l'équipe.")
    for _, u in arrivees.pop(i.server_id, []):
        await exclure(i.server_id, u, None)
    await i.update("Les nouveaux sont libérés.")


@bot.component(re.compile("^(bot-ok|dehors):"))
async def decision(i):
    if "MANAGE_SERVER" not in i.permissions:
        return await i.fail("Réservé à qui gère le serveur.")
    quoi, qui = i.component_id.split(":")
    if quoi == "bot-ok":
        roles = await bot.store.get(f"bot:{i.server_id}:{qui}", [])
        await bot.store.delete(f"bot:{i.server_id}:{qui}")
        await bot.call("setMemberRoles", serverId=i.server_id, userId=qui, roleIds=roles)
        return await i.update(f"<@{qui}> est accepté.")
    await bot.call("kickMember", serverId=i.server_id, userId=qui, reason="Refusé par l'équipe")
    await i.update("Expulsé.")


# ---------- destruction du serveur : le journal dit qui a fait quoi ----------
async def surveiller(serveur, action):
    """Compte les actions récentes de l'auteur ; au-delà de la limite, il perd ses rôles. Rend l'auteur."""
    page = await bot.call("listAuditLog", serverId=serveur, action=action, limit=30)
    if not page["entries"]:
        return None
    qui = page["entries"][0]["userId"]
    n = sum(x["userId"] == qui and time.time() * 1000 - x["at"] < FENETRE for x in page["entries"])
    if qui in (bot.me["userId"], bot.servers[serveur]["ownerId"]):
        return None
    if n >= LIMITES[action]:
        await neutraliser(serveur, qui, f"{n} × {action} en une minute")
    return qui


async def neutraliser(serveur, qui, raison):
    if time.time() - punis.get((serveur, qui), 0) < 60:
        return
    punis[(serveur, qui)] = time.time()
    try:
        await bot.call("setMemberRoles", serverId=serveur, userId=qui, roleIds=[])
        await exclure(serveur, qui, 28 * 86400)
        await alerte(serveur, "Destruction arrêtée", f"<@{qui}> a perdu ses rôles : {raison}.", [button(f"dehors:{qui}", "Expulser", "danger")])
    except DeclinedError as e:
        await alerte(serveur, "Destruction en cours", f"<@{qui}> : {raison}. Je n'ai rien pu faire : {e}")


@bot.on("channelDelete")
async def salon_supprime(e):
    async with verrou:
        await suppression(e)


async def suppression(e):
    c, serveur = e["channel"], e["serverId"]
    qui = await surveiller(serveur, "channel_delete")
    if (serveur, qui) not in punis and qui:  # une suppression isolée est normale ; on la garde en tête
        return await bot.store.set(f"perdus:{serveur}", [*await bot.store.get(f"perdus:{serveur}", []), [int(time.time()), qui, c]][-20:])
    perdus = [x[2] for x in await bot.store.get(f"perdus:{serveur}", []) if x[1] == qui and time.time() - x[0] < FENETRE / 1000]
    await bot.store.delete(f"perdus:{serveur}")
    for x in [*perdus, c] if qui else []:
        await recreer(serveur, x)


async def recreer(serveur, c):
    """Le même salon, avec ses réglages et ses exceptions. Ses messages, eux, sont perdus."""
    connus = {r["id"] for r in bot.servers[serveur]["roles"]} | {m["userId"] for m in bot.servers[serveur]["members"]}
    categorie = c["categoryId"] if any(k["id"] == c["categoryId"] for k in bot.servers[serveur]["categories"]) else None
    n = await bot.call("createChannel", serverId=serveur, name=c["name"], kind=c["kind"], categoryId=categorie, private=c["private"], forum=c["forum"], tags=[{"name": t["name"]} for t in c["forumTags"]])
    exceptions = [o for o in c["overwrites"] if o["targetId"] in connus]
    if c["private"]:
        exceptions = [o for o in exceptions if o["targetId"] != bot.me["userId"]] + [{"targetId": bot.me["userId"], "targetKind": "member", "allow": ["VIEW_CHANNEL"], "deny": []}]
    await bot.call("updateChannel", channelId=n["id"], topic=c["topic"], slowmodeSeconds=c["slowmodeSeconds"], userLimit=c["userLimit"], overwrites=exceptions)


@bot.on("roleUpdate")
async def role_change(e):
    """Un rôle reçoit un droit dangereux d'une autre main que celle du propriétaire : il lui est retiré."""
    gagnes = (set(e["role"]["permissions"]) - set(e["before"]["permissions"])) & DANGEREUX
    if not gagnes:
        return
    page = await bot.call("listAuditLog", serverId=e["serverId"], action="role_update", limit=5)
    qui = next((x["userId"] for x in page["entries"] if x.get("targetId") == e["role"]["id"]), None)
    if qui in (None, bot.me["userId"], bot.servers[e["serverId"]]["ownerId"]):
        return
    await bot.call("updateRole", serverId=e["serverId"], roleId=e["role"]["id"], permissions=e["before"]["permissions"])
    await neutraliser(e["serverId"], qui, f"droits dangereux donnés à « {e['role']['name']} »")


@bot.on("memberLeave")
async def depart(e):
    for action in ("member_ban", "member_kick"):
        await surveiller(e["serverId"], action)


@bot.on("roleDelete")
async def role_supprime(e):
    await surveiller(e["serverId"], "role_delete")


@bot.on("channelCreate")
async def salon_cree(e):
    await surveiller(e["serverId"], "channel_create")


@bot.on("roleCreate")
async def role_cree(e):
    await surveiller(e["serverId"], "role_create")


bot.run()
