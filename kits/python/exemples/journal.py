"""Journal du serveur : messages effacés ou modifiés, membres, vocal, salons et rôles (avec l'auteur), et bilan de la semaine.

    python exemples/journal.py [ligne d'ajout]

Droits à cocher : lire le journal des actions, jouer du son en vocal (pour savoir qui y est ; ce bot n'y entre jamais).
Salons à ouvrir : ceux dont tu veux suivre les messages. Le bot garde leur texte en mémoire vive, jamais sur le disque.
"""
import asyncio
import sys
import time
from collections import OrderedDict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, embed  # noqa: E402

GARDES = 3000  # messages en mémoire
bot = Bot(dir="bot-journal", name="Journal", join=sys.argv[1] if len(sys.argv) > 1 else None)
textes, attente = OrderedDict(), {}
verrou = asyncio.Lock()


@bot.command("journal", "Écrit le journal dans ce salon", permissions=["MANAGE_SERVER"], dm=False)
async def c_journal(i):
    await bot.store.set(f"journal:{i.server_id}", i.channel_id)
    await i.reply("Le journal s'écrira ici.", ephemeral=True)


def serveur_de(salon):
    return next((s["id"] for s in bot.servers.values() if any(c["id"] == salon for c in s["channels"])), None)


async def ecrire(serveur, titre, texte, genre):
    """Regroupe ce qui arrive en deux secondes : dix encarts par message, au lieu de dix messages."""
    async with verrou:
        s = await bot.store.get(f"semaine:{serveur}", {})
        await bot.store.set(f"semaine:{serveur}", {**s, genre: s.get(genre, 0) + 1})
    file = attente.setdefault(serveur, [])
    file.append(embed(titre, texte[:1500], timestamp=int(time.time() * 1000)))
    if len(file) > 1:
        return  # quelqu'un va l'envoyer
    await asyncio.sleep(2)
    salon, l = await bot.store.get(f"journal:{serveur}"), attente.pop(serveur)
    for n in range(0, len(l) if salon else 0, 4):  # 6000 caractères au plus par message
        try:
            await bot.send(salon, embeds=l[n:n + 4], silent=True)
        except DeclinedError as e:
            print("Journal non écrit :", e)


async def auteur(serveur, action, cible=None):
    """« par Untel », d'après le journal des actions."""
    try:
        page = await bot.call("listAuditLog", serverId=serveur, action=action, limit=5)
    except DeclinedError:
        return ""
    e = next((e for e in page["entries"] if cible in (None, e.get("targetId")) and time.time() * 1000 - e["at"] < 15_000), None)
    details = "\n".join(e.get("details", [])) if e else ""
    return f"\nPar <@{e['userId']}>" + (f"\n{details}" if details else "") if e else ""


# ---------- messages ----------
@bot.on("message")
async def recu(m):
    if (s := serveur_de(m["channelId"])) and m["channelId"] != await bot.store.get(f"journal:{s}"):
        textes[m["id"]] = (m["authorId"], m["content"], [a["name"] for a in m["attachments"]])
        while len(textes) > GARDES:
            textes.popitem(last=False)


@bot.on("messageUpdate")
async def modifie(m):
    vieux = textes.get(m["id"])
    if vieux and vieux[1] != m["content"]:
        await recu(m)
        await ecrire(serveur_de(m["channelId"]), "Message modifié", f"<@{m['authorId']}> dans <#{m['channelId']}>\n**Avant** : {vieux[1][:600]}\n**Après** : {m['content'][:600]}", "messages modifiés")


@bot.on("messageDelete")
async def efface(e):
    m, s = textes.pop(e["messageId"], None), serveur_de(e["channelId"])
    if m and s:
        par = await auteur(s, "message_delete", m[0])
        await ecrire(s, "Message effacé", f"<@{m[0]}> dans <#{e['channelId']}>\n{m[1][:1000]}{' [' + ', '.join(m[2]) + ']' if m[2] else ''}{par}", "messages effacés")


# ---------- membres ----------
@bot.on("memberJoin")
async def arrive(e):
    await ecrire(e["serverId"], "Arrivée", f"<@{e['member']['userId']}>", "arrivées")


@bot.on("memberLeave")
async def part(e):
    s, u = e["serverId"], e["userId"]
    ban, kick = await auteur(s, "member_ban", u), await auteur(s, "member_kick", u)
    await ecrire(s, "Bannissement" if ban else "Expulsion" if kick else "Départ", f"<@{u}>{ban or kick}", "sanctions" if ban or kick else "départs")


@bot.on("memberUpdate")
async def change(e):
    s, m, a = e["serverId"], e["member"], e["before"]
    if m.get("timeoutUntil") != a.get("timeoutUntil"):
        fini = not m.get("timeoutUntil")
        await ecrire(s, "Exclusion levée" if fini else "Exclusion", f"<@{m['userId']}>" + await auteur(s, "member_timeout_end" if fini else "member_timeout", m["userId"]), "sanctions")
    if m["roleIds"] != a["roleIds"]:
        await ecrire(s, "Rôles changés", f"<@{m['userId']}>" + await auteur(s, "member_roles", m["userId"]), "changements")
    if m.get("nickname") != a.get("nickname"):
        await ecrire(s, "Pseudo changé", f"<@{m['userId']}> : {a.get('nickname') or 'aucun'} → {m.get('nickname') or 'aucun'}", "changements")


# ---------- vocal ----------
@bot.on("voiceJoin")
async def entre(e):
    if s := serveur_de(e["channelId"]):
        await ecrire(s, "Vocal", f"<@{e['userId']}> entre dans <#{e['channelId']}>", "entrées en vocal")


@bot.on("voiceLeave")
async def sort(e):
    if s := serveur_de(e["channelId"]):
        await ecrire(s, "Vocal", f"<@{e['userId']}> quitte <#{e['channelId']}>", "sorties du vocal")


# ---------- salons et rôles ----------
def suivre(evenement, titre, action, quoi):
    @bot.on(evenement)
    async def _(e):
        par = await auteur(e["serverId"], action, e[quoi]["id"])
        if par:  # sans auteur : une simple place décalée
            await ecrire(e["serverId"], titre, e[quoi]["name"] + par, "changements")


for _quoi, _nom in (("channel", "Salon"), ("role", "Rôle")):
    for _fin, _dit, _action in (("Create", "créé", "create"), ("Update", "modifié", "update"), ("Delete", "supprimé", "delete")):
        suivre(_quoi + _fin, f"{_nom} {_dit}", f"{_quoi}_{_action}", _quoi)


# ---------- bilan ----------
async def bilan(serveur):
    s = await bot.store.get(f"semaine:{serveur}", {})
    return embed("Bilan de la semaine", "\n".join(f"**{n}** {quoi}" for quoi, n in sorted(s.items(), key=lambda x: -x[1])) or "Une semaine calme.")


@bot.command("bilan", "Ce qui s'est passé depuis le dernier bilan", permissions=["MANAGE_SERVER"], dm=False)
async def c_bilan(i):
    await i.reply(embeds=[await bilan(i.server_id)], ephemeral=True)


@bot.every("bilan", 7 * 86400)
async def chaque_semaine(_):
    for s in bot.servers:
        if salon := await bot.store.get(f"journal:{s}"):
            await bot.send(salon, embeds=[await bilan(s)])
            await bot.store.delete(f"semaine:{s}")


bot.run()
