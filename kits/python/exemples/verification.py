"""Vérification des nouveaux : règlement, captcha en image, choix de rôles, puis accès au serveur.

    python exemples/verification.py [ligne d'ajout]

Droits à cocher : joindre des fichiers, donner des rôles, créer et modifier des salons, exclure temporairement, expulser.
Le captcha arrête un robot ordinaire, pas un programme écrit exprès contre lui.
« /installer » crée le rôle Vérifié et le salon #verification, puis cache les autres salons aux non-vérifiés.
"""
import random
import struct
import sys
import tempfile
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from declined import Bot, DeclinedError, button, embed, field, input, row, select  # noqa: E402

DELAI = float(sys.argv[2]) if len(sys.argv) > 2 else 1800  # secondes avant l'expulsion d'un non-vérifié
ESSAIS = 3
bot = Bot(dir="bot-verification", name="Vérification", join=sys.argv[1] if len(sys.argv) > 1 and sys.argv[1] != "-" else None)

# Lettres de 5 × 7 points, sans celles qui se confondent.
LETTRES = {"A": "0E11111F111111", "E": "1F10101E10101F", "F": "1F10101E101010", "H": "1111111F111111", "K": "11121418141211", "L": "1010101010101F", "M": "111B1515111111", "P": "1E11111E101010", "R": "1E11111E141211", "T": "1F040404040404", "U": "1111111111110E", "X": "11110A040A1111", "Y": "11110A04040404", "3": "1F02040201110E", "4": "02060A121F0202", "7": "1F010204080808"}


def image(code):
    """Le code, tordu et brouillé, en PNG. Aucune bibliothèque."""
    l, h, e = 60 * len(code) + 40, 120, 7
    fond, encre = 24, 225
    pts = [bytearray([fond]) * l for _ in range(h)]

    def point(x, y, c=encre):
        if 0 <= x < l and 0 <= y < h:
            pts[y][x] = c
    for n, lettre in enumerate(code):
        x0, y0, penche, tourne = 25 + 60 * n + random.randint(-6, 6), 34 + random.randint(-16, 16), random.uniform(-0.3, 0.3), random.uniform(-0.12, 0.12)
        lignes = bytes.fromhex(LETTRES[lettre])
        for y in range(7 * e):
            for x in range(5 * e):
                if lignes[y // e] >> (4 - x // e) & 1:
                    point(int(x0 + x + penche * y), int(y0 + y + tourne * x))
    for _ in range(6):  # traits, de la couleur des lettres
        x, y, dx, dy = 0.0, random.uniform(10, h - 10), 1, random.uniform(-0.4, 0.4)
        while x < l:
            for k in range(2):
                point(int(x), int(y) + k)
            x, y, dy = x + dx, y + dy, max(-0.6, min(0.6, dy + random.uniform(-0.06, 0.06)))
    for _ in range(l * h // 12):
        point(random.randrange(l), random.randrange(h), random.randint(fond, 170))
    bloc = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + bloc(b"IHDR", struct.pack(">IIBBBBB", l, h, 8, 0, 0, 0, 0)) + bloc(b"IDAT", zlib.compress(b"".join(b"\0" + p for p in pts))) + bloc(b"IEND", b"")


async def reglages(serveur):
    return await bot.store.get(f"reglages:{serveur}")


@bot.command("installer", "Prépare la vérification", permissions=["MANAGE_SERVER"], dm=False, options=[
    {"type": "string", "name": "règlement", "description": "Ce qu'il faut accepter", "required": True, "maxLength": 3000},
    {"type": "role", "name": "choix1", "description": "Rôle proposé au nouveau"}, {"type": "role", "name": "choix2", "description": "Rôle proposé"}, {"type": "role", "name": "choix3", "description": "Rôle proposé"}])
async def installer(i):
    await i.wait()
    s, moi = i.server_id, bot.me["userId"]
    if await reglages(s):
        return await i.reply("Déjà installé.", ephemeral=True)
    role = (await bot.call("createRole", serverId=s, name="Vérifié"))["id"]
    c = (await bot.call("createChannel", serverId=s, name="verification", kind="text", categoryId=None, private=False))["id"]
    lui = {"targetId": moi, "targetKind": "member", "allow": ["VIEW_CHANNEL", "SEND_MESSAGES"], "deny": []}
    await bot.call("updateChannel", channelId=c, overwrites=[lui, {"targetId": s, "targetKind": "role", "allow": [], "deny": ["SEND_MESSAGES"]}, {"targetId": role, "targetKind": "role", "allow": [], "deny": ["VIEW_CHANNEL"]}])
    for salon in bot.servers[s]["channels"]:
        tous = next((o for o in salon["overwrites"] if o["targetId"] == s), None)
        if salon["id"] == c or tous and "VIEW_CHANNEL" in tous["deny"]:
            continue  # déjà privé : on n'y touche pas
        tous = tous or {"targetId": s, "targetKind": "role", "allow": [], "deny": []}
        autres = [o for o in salon["overwrites"] if o["targetId"] not in (s, moi, role)]
        await bot.call("updateChannel", channelId=salon["id"], overwrites=[*autres, lui, {**tous, "deny": [*tous["deny"], "VIEW_CHANNEL"]}, {"targetId": role, "targetKind": "role", "allow": ["VIEW_CHANNEL"], "deny": []}])
    await bot.store.set(f"reglages:{s}", {"role": role, "salon": c, "choix": [i.options[k] for k in ("choix1", "choix2", "choix3") if i.options.get(k)]})
    await bot.send(c, embeds=[embed("Bienvenue", i.options["règlement"], color="#3b6ef5", footer="Lis, puis vérifie-toi pour voir les autres salons.")], components=[row(button("verif", "J'accepte et je me vérifie", "primary"))])
    # Ceux qui étaient là avant gardent leur accès.
    for m in bot.servers[s]["members"]:
        if m["userId"] not in (moi, bot.servers[s]["ownerId"]):
            try:
                await bot.add_role(s, m["userId"], role)
            except DeclinedError as e:
                print("Rôle non donné :", e)
    await i.reply("C'est prêt.", ephemeral=True)


@bot.on("memberJoin")
async def arrive(e):
    if await reglages(e["serverId"]) and not any(b["userId"] == e["member"]["userId"] for b in bot.servers[e["serverId"]]["bots"]):
        await bot.later("dehors:" + e["member"]["userId"], seconds=DELAI, data={"serveur": e["serverId"], "qui": e["member"]["userId"]})


@bot.timer("dehors")
async def dehors(d):
    r = await reglages(d["serveur"])
    m = next((m for m in bot.servers[d["serveur"]]["members"] if m["userId"] == d["qui"]), None)
    if m and r["role"] not in m["roleIds"]:
        await bot.call("kickMember", serverId=d["serveur"], userId=d["qui"], reason="Non vérifié à temps")


async def defi(i, repondre):
    code = "".join(random.sample(list(LETTRES), 5))
    await bot.store.set(f"code:{i.user_id}", code)
    with tempfile.TemporaryDirectory() as t:
        f = Path(t, "code.png")
        f.write_bytes(image(code))
        await repondre(embeds=[embed("Recopie ces 5 caractères", image="attachment://code.png")], components=[row(button("verif-saisir", "Écrire le code", "primary"), button("verif", "Une autre image"))], files=[f])


@bot.component("verif")
async def commencer(i):
    if (await bot.store.get(f"rates:{i.user_id}", 0)) >= ESSAIS:
        return await i.fail("Trop d'erreurs. Demande à l'équipe.")
    await defi(i, lambda **m: i.reply(ephemeral=True, **m))


@bot.component("verif-saisir")
async def saisir(i):
    await i.form("verif-code", "Vérification", [field("Les 5 caractères de l'image", input("code", min=5, max=5))])


@bot.form("verif-code")
async def verifier(i):
    bon, donne = await bot.store.get(f"code:{i.user_id}"), i.values["code"].strip().upper()
    await bot.store.delete(f"code:{i.user_id}")  # un code ne sert qu'une fois
    if not bon or donne != bon:
        n = await bot.store.get(f"rates:{i.user_id}", 0) + 1
        await bot.store.set(f"rates:{i.user_id}", n)
        if n >= ESSAIS:
            await bot.call("timeoutMember", serverId=i.server_id, userId=i.user_id, seconds=600)
        return await i.fail(f"Ce n'est pas ça ({n}/{ESSAIS}). Demande une autre image.")
    await bot.store.delete(f"rates:{i.user_id}")
    choix = (await reglages(i.server_id))["choix"]
    noms = {r["id"]: r["name"] for r in bot.servers[i.server_id]["roles"]}
    options = [{"label": noms[c], "value": c} for c in choix if c in noms]
    if not options:
        return await accueillir(i, [])
    await bot.store.set(f"passe:{i.user_id}", True)
    await i.reply("Dernière étape : choisis au moins un rôle.", components=[row(select("verif-roles", options, min=1, max=len(options), placeholder="Tes rôles"))], ephemeral=True)


@bot.component("verif-roles")
async def roles(i):
    if not await bot.store.get(f"passe:{i.user_id}"):
        return await i.fail("Recommence la vérification.")
    await bot.store.delete(f"passe:{i.user_id}")
    permis = (await reglages(i.server_id))["choix"]
    await accueillir(i, [v for v in i.values if v in permis])


async def accueillir(i, roles):
    r = await reglages(i.server_id)
    actuels = next(m["roleIds"] for m in bot.servers[i.server_id]["members"] if m["userId"] == i.user_id)
    await bot.call("setMemberRoles", serverId=i.server_id, userId=i.user_id, roleIds=list({*actuels, *roles, r["role"]}))
    await bot.cancel_timer("dehors:" + i.user_id)
    await (i.update if i.type == "component" else i.reply)("Bienvenue ! Les salons te sont ouverts.", **({} if i.type == "component" else {"ephemeral": True}))


@bot.command("vérifier", "Vérifie quelqu'un à la main", options=[{"type": "user", "name": "personne", "description": "Qui", "required": True}], permissions=["MANAGE_ROLES"], dm=False)
async def a_la_main(i):
    await bot.add_role(i.server_id, i.options["personne"], (await reglages(i.server_id))["role"])
    await bot.cancel_timer("dehors:" + i.options["personne"])
    await i.reply("C'est fait.", ephemeral=True)


bot.run()
