"""Niveaux, classements et statistiques : messages et temps vocal, rôles de récompense, tableau tenu à jour.

    python exemples/niveaux.py [ligne d'ajout]

Droits à cocher : donner des rôles, jouer du son en vocal (pour savoir qui est en vocal ; ce bot n'y entre jamais).
Salons à ouvrir : ceux dont les messages comptent. Le bot garde des nombres, jamais les textes.
"""
import random
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, embed  # noqa: E402

GAIN, PAUSE, VOCAL = (15, 25), 60, 5  # XP par message, secondes entre deux gains, XP par minute de vocal
bot = Bot(dir="bot-niveaux", name="Niveaux", join=sys.argv[1] if len(sys.argv) > 1 else None)
fiches, sales, dernier, entrees = {}, set(), {}, {}  # mémoire vive, écrite toutes les 10 secondes


def niveau(xp):
    n = 0
    while xp >= (cout := 5 * n * n + 50 * n + 100):
        xp, n = xp - cout, n + 1
    return n, xp, cout


def jour(decalage=0):
    return time.strftime("%Y-%m-%d", time.localtime(time.time() - decalage * 86400))


async def fiche(serveur, qui):
    cle = f"n:{serveur}:{qui}"
    if cle not in fiches:
        lue = await bot.store.get(cle) or {"xp": 0, "jours": {}}  # jours : date → [messages, secondes de vocal]
        fiches.setdefault(cle, lue)
    return fiches[cle]


async def gagner(serveur, qui, xp=0, messages=0, vocal=0):
    f = await fiche(serveur, qui)
    avant = niveau(f["xp"])[0]
    f["xp"] = max(0, f["xp"] + xp)
    j = f["jours"].setdefault(jour(), [0, 0])
    j[0] += messages
    j[1] += vocal
    for vieux in sorted(f["jours"])[:-60]:
        del f["jours"][vieux]
    sales.add(f"n:{serveur}:{qui}")
    apres = niveau(f["xp"])[0]
    return apres if apres > avant else None


@bot.every("ecrire", 10)
async def ecrire(_):
    for serveur, qui in list(entrees):
        await crediter(serveur, qui)
    for cle in list(sales):
        sales.discard(cle)  # avant d'écrire : ce qui change pendant l'écriture repart au tour suivant
        try:
            await bot.store.set(cle, fiches[cle])
        except BaseException:
            sales.add(cle)  # pas enregistrée : on réessaiera
            raise
    await tableau()


async def recompenser(serveur, qui, n, salon=None):
    for palier, role in (await bot.store.get(f"recompenses:{serveur}", {})).items():
        if n >= int(palier):
            try:
                await bot.add_role(serveur, qui, role)
            except DeclinedError as e:
                print("Récompense non donnée :", e)
    if salon:
        await bot.send(salon, f"<@{qui}> passe au niveau **{n}** !", silent=True)


def serveur_de(salon):
    return next((s["id"] for s in bot.servers.values() if any(c["id"] == salon for c in s["channels"])), None)


def est_bot(serveur, qui):
    return any(b["userId"] == qui for b in bot.servers[serveur]["bots"])


@bot.on("message")
async def message(m):
    serveur, qui = m["serverId"], m["authorId"]
    if not serveur or m.get("webhook") or m["authorIsBot"]:
        return
    xp = 0
    if time.time() - dernier.get((serveur, qui), 0) >= PAUSE:
        dernier[(serveur, qui)], xp = time.time(), random.randint(*GAIN)
    if n := await gagner(serveur, qui, xp, messages=1):
        await recompenser(serveur, qui, n, m["channelId"])


# ---------- temps vocal, à la seconde ----------
async def crediter(serveur, qui, fini=False):
    debut = entrees.pop((serveur, qui), None)
    if debut is None:
        return
    s = int(time.time() - debut)
    if not fini:
        entrees[(serveur, qui)] = debut + s
    if n := await gagner(serveur, qui, xp=0, vocal=s):
        await recompenser(serveur, qui, n)
    f = await fiche(serveur, qui)
    f["reste"] = f.get("reste", 0) + s
    if f["reste"] >= 60:
        minutes, f["reste"] = divmod(f["reste"], 60)
        if n := await gagner(serveur, qui, xp=minutes * VOCAL):
            await recompenser(serveur, qui, n)


@bot.on("ready")
async def pret(_):
    for salon, etats in (await bot.call("getVoiceStates")).items():
        for e in etats:
            if (s := serveur_de(salon)) and not est_bot(s, e["userId"]):
                entrees.setdefault((s, e["userId"]), time.time())


@bot.on("voiceJoin")
async def entre(e):
    if (s := serveur_de(e["channelId"])) and not est_bot(s, e["userId"]):
        entrees.setdefault((s, e["userId"]), time.time())


@bot.on("voiceLeave")
async def sort(e):
    s = serveur_de(e["channelId"])
    ailleurs = any(x["userId"] == e["userId"] for l in (await bot.call("getVoiceStates")).values() for x in l)
    if s and not ailleurs:
        await crediter(s, e["userId"], fini=True)


# ---------- montrer ----------
def duree(s):
    return f"{s // 3600} h {s % 3600 // 60:02} min" if s >= 3600 else f"{s // 60} min {s % 60:02} s"


async def classement(serveur, jours, quoi):
    """[(personne, valeur)], du plus grand au plus petit. quoi : 0 messages, 1 vocal, « xp »."""
    depuis = jour(jours - 1) if jours else ""
    l = []
    for m in bot.servers[serveur]["members"]:
        if not est_bot(serveur, m["userId"]):
            f = await fiche(serveur, m["userId"])
            l.append((m["userId"], f["xp"] if quoi == "xp" else sum(v[quoi] for d, v in f["jours"].items() if d >= depuis)))
    return sorted((x for x in l if x[1]), key=lambda x: -x[1])


async def dessin(serveur, jours):
    lignes = lambda l, dire: "\n".join(f"**{n}.** <@{u}> · {dire(v)}" for n, (u, v) in enumerate(l[:10], 1)) or "Personne encore."  # noqa: E731
    return embed("Classement " + {1: "du jour", 7: "de la semaine", 30: "du mois"}[jours], fields=[
        {"name": "Messages", "value": lignes(await classement(serveur, jours, 0), str), "inline": True},
        {"name": "Vocal", "value": lignes(await classement(serveur, jours, 1), duree), "inline": True},
        {"name": "Niveaux", "value": lignes(await classement(serveur, 0, "xp"), lambda x: f"niveau {niveau(x)[0]}")}], color="#3b6ef5", timestamp=int(time.time() * 1000))


async def tableau():
    """Le message de /tableau, modifié sur place quand quelque chose a changé."""
    for s in bot.servers:
        t = await bot.store.get(f"tableau:{s}")
        if t:
            e = await dessin(s, 7)
            vu = str({**e, "timestamp": 0})
            if vu != t.get("vu"):
                try:
                    await bot.edit(t["salon"], t["message"], embeds=[e])
                    await bot.store.set(f"tableau:{s}", {**t, "vu": vu})
                except DeclinedError:
                    await bot.store.delete(f"tableau:{s}")  # message ou salon supprimé


QUI = {"type": "user", "name": "personne", "description": "Qui (toi, si vide)"}


@bot.command("rang", "Niveau, messages et vocal d'une personne", options=[QUI], dm=False)
async def rang(i):
    qui = i.options.get("personne", i.user_id)
    f = await fiche(i.server_id, qui)
    n, reste, cout = niveau(f["xp"])
    place = next((k for k, (u, _) in enumerate(await classement(i.server_id, 0, "xp"), 1) if u == qui), "–")
    semaine = [f["jours"].get(jour(k), [0, 0]) for k in range(7)]
    barre = "█" * (12 * reste // cout) + "░" * (12 - 12 * reste // cout)
    await i.reply(embeds=[embed(f"Niveau {n}", f"<@{qui}>, place {place}\n`{barre}` {reste} / {cout} XP", fields=[
        {"name": "Cette semaine", "value": f"{sum(j[0] for j in semaine)} messages\n{duree(sum(j[1] for j in semaine))} en vocal", "inline": True},
        {"name": "Jour par jour", "value": "`" + " ".join(f"{j[0]}" for j in reversed(semaine)) + "`", "inline": True}])])


@bot.command("classement", "Les plus actifs", dm=False, options=[{"type": "integer", "name": "période", "description": "Sur combien de temps", "choices": [{"name": "Jour", "value": 1}, {"name": "Semaine", "value": 7}, {"name": "Mois", "value": 30}]}])
async def c_classement(i):
    await i.reply(embeds=[await dessin(i.server_id, i.options.get("période", 7))])


@bot.command("tableau", "Pose ici un classement tenu à jour", permissions=["MANAGE_SERVER"], dm=False)
async def c_tableau(i):
    m = await bot.send(i.channel_id, embeds=[await dessin(i.server_id, 7)])
    await bot.store.set(f"tableau:{i.server_id}", {"salon": i.channel_id, "message": m["id"]})
    await i.reply("Posé.", ephemeral=True)


@bot.command("récompense", "Rôle donné à partir d'un niveau", permissions=["MANAGE_ROLES"], dm=False, options=[{"type": "integer", "name": "niveau", "description": "Le niveau", "required": True, "min": 1, "max": 200}, {"type": "role", "name": "rôle", "description": "Le rôle", "required": True}])
async def c_recompense(i):
    r = await bot.store.get(f"recompenses:{i.server_id}", {})
    await bot.store.set(f"recompenses:{i.server_id}", {**r, str(i.options["niveau"]): i.options["rôle"]})
    await i.reply("C'est réglé.", ephemeral=True)


@bot.command("xp", "Ajoute ou retire de l'XP", permissions=["MANAGE_SERVER"], dm=False, options=[{**QUI, "required": True}, {"type": "integer", "name": "combien", "description": "Négatif pour retirer", "required": True, "min": -1000000, "max": 1000000}])
async def c_xp(i):
    qui = i.options["personne"]
    if n := await gagner(i.server_id, qui, i.options["combien"]):
        await recompenser(i.server_id, qui, n, i.channel_id)
    await i.reply(f"<@{qui}> : niveau {niveau((await fiche(i.server_id, qui))['xp'])[0]}.", ephemeral=True)


bot.run()
