"""Pont discord.py → Declined : un bot écrit pour Discord tourne sur Declined sans être réécrit.

    import pont_discord
    pont_discord.installer(dir="mon-bot", name="Mon bot", join=LIGNE_OU_None)   # avant de lancer le bot
    bot.run("declined")                                                          # le « jeton » est ignoré

discord.py (2.7) reste intact : seul son réseau est remplacé. Ses requêtes vont au programme `declined-bot`, et ce qui
arrive de Declined lui est présenté comme s'il venait de Discord. Rien n'est jamais envoyé à Discord.

Ce que Declined ne sait pas faire lève l'erreur habituelle de discord.py (`Forbidden`, `NotFound`, `HTTPException`), avec
un message en français. Ce qui marche, et ce qui marche autrement : docs/PONT-DISCORD.md
"""
from __future__ import annotations

import asyncio
import base64
import datetime as dt
import hashlib
import io
import ipaddress
import json
import logging
import os
import re
import shutil
import socket
import struct
import tempfile
import time
import wave
import zlib
from collections import OrderedDict, deque
from pathlib import Path
from urllib.parse import unquote, urlsplit

import aiohttp
import discord
from discord import http as d_http
from discord.webhook import async_ as d_webhook

from declined import Bot, DeclinedError

log = logging.getLogger("pont")

EPOQUE = 1420070400000  # début des « snowflakes » de Discord
LOCAL = "https://declined.invalid"  # adresses servies par le pont ; « .invalid » n'existe sur aucun réseau
LIMITE_FICHIER = 512 << 20

# (droit Declined, bits Discord). Le premier bit est l'équivalent ; les autres l'accompagnent dans un rôle.
DROITS = {
    "ADMINISTRATOR": (3,), "VIEW_CHANNEL": (10,), "MANAGE_CHANNELS": (4,), "MANAGE_ROLES": (28,), "MANAGE_EXPRESSIONS": (30, 43),
    "MANAGE_SERVER": (5,), "CREATE_INVITE": (0,), "CHANGE_NICKNAME": (26,), "MANAGE_NICKNAMES": (27,), "KICK_MEMBERS": (1,),
    "BAN_MEMBERS": (2,), "SEND_MESSAGES": (11, 14, 31, 46, 49), "SEND_IN_THREADS": (38,), "CREATE_THREADS": (35,), "ATTACH_FILES": (15,),
    "ADD_REACTIONS": (6,), "USE_EXTERNAL_EMOJIS": (18, 37), "MENTION_EVERYONE": (17,), "MANAGE_MESSAGES": (13,), "PIN_MESSAGES": (51,),
    "MANAGE_THREADS": (34,), "READ_HISTORY": (16,), "CONNECT": (20, 25), "SPEAK": (21,), "VIDEO": (9,), "MUTE_MEMBERS": (22,),
    "DEAFEN_MEMBERS": (23,), "MOVE_MEMBERS": (24,), "PRIORITY_SPEAKER": (8,), "MODERATE_MEMBERS": (40,), "VIEW_AUDIT_LOG": (7,),
}
DROIT_DU_BIT = {bits[0]: nom for nom, bits in DROITS.items()}
NOMS_DROITS = {"VIEW_CHANNEL": "Voir les salons", "MANAGE_CHANNELS": "Gérer les salons", "MANAGE_ROLES": "Gérer les rôles", "SEND_MESSAGES": "Envoyer des messages"}


def vers_bits(droits, exact=False):
    """Droits Declined → entier Discord. exact : sans les droits d'accompagnement (exceptions d'un salon)."""
    return sum(1 << b for d in droits for b in (DROITS.get(d, ())[:1] if exact else DROITS.get(d, ())))


def vers_droits(bits):
    return [n for b, n in DROIT_DU_BIT.items() if int(bits) >> b & 1]


# ---------------------------------------------------------------- erreurs


class _Reponse:
    """Ce que les exceptions de discord.py lisent d'une réponse HTTP."""

    def __init__(self, status, reason):
        self.status, self.reason, self.headers = status, reason, {}


def refus(message, status=403, code=50013):
    cls = {403: discord.Forbidden, 404: discord.NotFound}.get(status, discord.HTTPException)
    return cls(_Reponse(status, {403: "Forbidden", 404: "Not Found"}.get(status, "Bad Request")), {"code": code, "message": message})


def absent(quoi):
    return refus(f"Declined ne sait pas faire cela : {quoi}", 403, 50001)


def _traduire(e):
    """Refus du cœur de Declined → l'erreur que discord.py aurait levée."""
    m = str(e)
    if re.search(r"droit|permission|n'as pas accès|plus haut|hiérarchie|au-dessus|réservé|cinq personnes|pas permis|exclu", m, re.I):
        return refus(m)
    if re.search(r"introuvable|inconnu|supprimé|n'est pas membre|plus accessible|pas ici", m, re.I):
        return refus(m, 404, 10008 if "message" in m.lower() else 10003)
    return refus(m, 400, 50035)


_dits = set()


def _dire_une_fois(m):
    """Une chose ignorée se dit dans le journal, une seule fois."""
    if m not in _dits:
        _dits.add(m)
        log.warning("%s", m)


# ---------------------------------------------------------------- identifiants

HEX = r"[0-9a-f]"
RE_ID = re.compile(rf"^(?:{HEX}{{64}}|[a-z]{HEX}{{32}}|{HEX}{{32}})$")


class Table:
    """Identifiants Declined (textes) ↔ Discord (entiers datés). Gardée dans la mémoire chiffrée du bot.

    Un entier se calcule à partir du texte et de sa date : perdre la table ne change pas les identifiants des messages.
    L'âge d'un compte n'existe pas sur Declined : il reçoit une date fixe, tirée de sa clé, entre 2020 et 2021.
    """

    BLOC, MESSAGES = 500, 60_000

    def __init__(self):
        self.entites, self.messages = {}, {}  # texte → entier
        self._e, self._m = {}, {}  # entier → texte
        self._blocs = {"e": [], "m": []}
        self._debut, self._sales, self._store = 0, set(), None

    async def charger(self, store):
        self._store = store
        cles = [k for k in await store.keys() if k.startswith("pont:ids:")]
        for genre in "em":
            nums = sorted(int(k.rsplit(":", 1)[1]) for k in cles if k.startswith(f"pont:ids:{genre}:"))
            self._debut = nums[0] if genre == "m" and nums else self._debut
            for n in nums:
                bloc = await store.get(f"pont:ids:{genre}:{n}", [])
                self._blocs[genre].append(bloc)
                for t, i in bloc:
                    self._poser(genre, t, i)

    def _poser(self, genre, texte, entier):
        a, b = (self.entites, self._e) if genre == "e" else (self.messages, self._m)
        a[texte] = entier
        b[entier] = texte

    def entier(self, texte, quand=None, valeur=None):
        """`quand` : date de création en millisecondes. `valeur` : entier imposé (un fil a celui de son message)."""
        genre = "m" if texte[0] == "m" and len(texte) == 33 else "e"
        d, inverse = (self.messages, self._m) if genre == "m" else (self.entites, self._e)
        if texte in d:
            return d[texte]
        h = int.from_bytes(hashlib.blake2b(texte.encode(), digest_size=16).digest(), "big")
        if quand is None:
            quand = 1577836800000 + (h >> 40) % (365 * 86_400_000)
        n = valeur or ((max(int(quand), EPOQUE + 1) - EPOQUE) << 22) | (h & 0x3FFFFF)
        while n in inverse:
            n += 1
        self._poser(genre, texte, n)
        blocs = self._blocs[genre]
        if not blocs or len(blocs[-1]) >= self.BLOC:
            blocs.append([])
        blocs[-1].append([texte, n])
        self._sales.add((genre, len(blocs) - 1 + (self._debut if genre == "m" else 0)))
        return n

    def texte(self, entier, genre="e"):
        try:
            return (self._e if genre == "e" else self._m).get(int(entier))
        except (TypeError, ValueError):
            return None

    async def garder(self):
        """Écrit ce qui a changé, et oublie les plus vieux messages."""
        sales, self._sales = self._sales, set()
        for genre, n in sales:
            i = n - (self._debut if genre == "m" else 0)
            if 0 <= i < len(self._blocs[genre]):
                await self._store.set(f"pont:ids:{genre}:{n}", self._blocs[genre][i])
        while len(self._blocs["m"]) * self.BLOC > self.MESSAGES:
            for t, i in self._blocs["m"].pop(0):
                if self._m.get(i) == t:
                    self._m.pop(i)
                self.messages.pop(t, None)
            await self._store.delete(f"pont:ids:m:{self._debut}")
            self._debut += 1


# ---------------------------------------------------------------- le lien avec declined-bot


class _Lien(Bot):
    """Le kit, sauf que chaque évènement va dans une file, dans l'ordre."""

    def __init__(self, **k):
        super().__init__(**k)
        self.file = asyncio.Queue()

    async def _event(self, event, d):
        self.file.put_nowait((event, d))


class Demande:
    """Une requête de discord.py."""

    def __init__(self, methode, corps, params, fichiers, raison):
        self.methode, self.corps, self.params, self.fichiers, self.raison = methode, corps, params or {}, fichiers or [], raison


class Echange:
    """Une interaction en cours, et ce qui lui a déjà été répondu."""

    def __init__(self, d, entier):
        self.id, self.entier, self.genre = d["id"], entier, d["type"]
        self.user, self.chan, self.serveur = d["userId"], d["channelId"], d.get("serverId")
        self.source = None  # (salon, message, privé) pour un bouton
        self.repondu, self.attente = False, None  # attente : None, "public", "prive", "source"
        self.origine = None  # (salon, message, privé)
        self.quand = time.monotonic()


ROUTES = []


def route(methode, chemin):
    motif = re.sub(r"\{(\w+)\}", lambda m: r"(\d+)" if m[1].endswith("_id") or m[1] == "target" else r"([^/]+)", chemin)

    def poser(f):
        ROUTES.append((methode, re.compile(f"^{motif}$"), f))
        return f
    return poser


def iso(ms):
    return dt.datetime.fromtimestamp(ms / 1000, dt.timezone.utc).isoformat()


def millis(texte):
    return int(dt.datetime.fromisoformat(texte.replace("Z", "+00:00")).timestamp() * 1000)


def maintenant():
    return int(time.time() * 1000)


INVISIBLES = re.compile("[\u200b-\u200c\u200e\u200f\u202a-\u202e\u2060-\u206f\ufeff\u00ad\u061c\u180e\u3164\U000e0000-\U000e007f\x00-\x08\x0b-\x1f\x7f-\x9f]")


def net(s):
    """Declined refuse les caractères invisibles dans un encart ou un composant."""
    return INVISIBLES.sub("", str(s).replace("\r\n", "\n"))


def mime_image(b):
    for debut, ext in ((b"\x89PNG", "png"), (b"\xff\xd8\xff", "jpg"), (b"GIF8", "gif")):
        if b.startswith(debut):
            return ext
    return "webp" if b[:4] == b"RIFF" and b[8:12] == b"WEBP" else None


def png_uni(graine):
    """Image d'une couleur : l'avatar de quelqu'un qui n'en a pas."""
    c = hashlib.blake2b(str(graine).encode(), digest_size=3).digest()
    c = bytes(80 + x // 3 for x in c)
    bloc = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + bloc(b"IHDR", struct.pack(">IIBBBBB", 128, 128, 8, 2, 0, 0, 0)) + bloc(b"IDAT", zlib.compress((b"\0" + c * 128) * 128)) + bloc(b"IEND", b"")


GENRES_ACTION = {
    "server_update": 1, "owner_transfer": 1, "channel_create": 10, "channel_update": 11, "channel_delete": 12, "category_create": 10,
    "category_update": 11, "category_delete": 12, "member_kick": 20, "member_ban": 22, "member_unban": 23, "member_nickname": 24,
    "member_timeout": 24, "member_timeout_end": 24, "member_roles": 25, "role_create": 30, "role_update": 31, "role_delete": 32,
    "webhook_create": 50, "webhook_update": 51, "webhook_delete": 52, "emoji_create": 60, "emoji_update": 61, "emoji_delete": 62,
    "message_delete": 72, "sticker_create": 90, "sticker_update": 91, "sticker_delete": 92, "sound_create": 130, "sound_delete": 132,
}
STYLES = {1: "primary", 2: "secondary", 3: "success", 4: "danger"}
MENUS = {3: "select", 5: "userSelect", 6: "roleSelect", 7: "mentionableSelect", 8: "channelSelect"}
OPTIONS = {1: "subcommand", 2: "group", 3: "string", 4: "integer", 5: "boolean", 6: "user", 7: "channel", 8: "role", 9: "mentionable", 10: "number", 11: "attachment"}
GENRES_SALON = {0: "text", 5: "text", 2: "voice", 13: "voice", 4: "category", 15: "forum", 16: "forum"}


class Pont:
    def __init__(self, reglages):
        self.r = reglages
        self.ids = Table()
        self.gens, self.mp = {}, {}  # uid → personne ; conversation privée → uid
        self.echanges, self.prives = OrderedDict(), OrderedDict()  # jeton → Echange ; réponse privée → brouillon
        self.formulaires, self.fils, self.commandes, self.pieces = {}, {}, [], OrderedDict()
        self.categories = {}  # exceptions des catégories, que Declined n'a pas
        self.verrous, self.journal, self.diffs = {}, {}, {}
        self.groupes, self.attente_forum, self.vocal = set(), {}, {}
        self.images, self.bans = OrderedDict(), {}
        self.client = self.lien = self.moi = self.tmp = self._marche = self._ping = None
        self.fini, self.taches = asyncio.Event(), set()
        self.sorties = asyncio.Queue()
        self.latence, self._audit_prevu = 0.05, set()

    # ------------------------------------------------------------ marche

    async def demarrer(self):
        """Lance declined-bot et attend son premier évènement."""
        self.lien = _Lien(dir=self.r["dir"], name=self.r["name"], program=self.r.get("program"), join=self.r.pop("join", None), relay=self.r.get("relay"))
        self.tmp = self.tmp or tempfile.mkdtemp(prefix="pont-")
        self._marche = asyncio.create_task(self.lien.start())
        premier = asyncio.create_task(self.lien.file.get())
        await asyncio.wait({self._marche, premier}, return_when=asyncio.FIRST_COMPLETED)
        if not premier.done():
            premier.cancel()
            await self._marche
            raise DeclinedError("declined-bot s'est arrêté aussitôt.")
        _, d = premier.result()
        self.moi = d["me"]
        self.mon_id = d["me"]["userId"]
        await self.ids.charger(self.lien.store)
        self.categories = await self.lien.store.get("pont:categories", {})
        self.commandes = await self.lien.store.get("pont:commandes", [])
        self.mp = await self.lien.store.get("pont:mp", {})
        self.gens[self.mon_id] = {**self.moi, "bot": True}
        self.ids.entier(self.mon_id)

    async def arreter(self):
        self.fini.set()
        for t in list(self.taches):
            t.cancel()
        if self._marche and not self._marche.done():
            try:
                await asyncio.wait_for(self.ids.garder(), 5)
            except Exception:  # noqa: BLE001 : on s'arrête de toute façon
                pass
            try:
                self.lien.stop()
                await asyncio.wait_for(asyncio.shield(self._marche), 15)
            except Exception:  # noqa: BLE001
                if self.lien._process and self.lien._process.returncode is None:
                    self.lien._process.kill()
        if self.tmp:
            shutil.rmtree(self.tmp, ignore_errors=True)
            self.tmp = None

    def lancer(self, coro):
        t = asyncio.create_task(coro)
        self.taches.add(t)
        t.add_done_callback(self.taches.discard)
        return t

    async def appel(self, methode, **p):
        try:
            return await self.lien.call(methode, **p)
        except DeclinedError as e:
            raise _traduire(e) from e

    @property
    def etat(self):
        return self.client._connection

    async def tourner(self, client):
        """Remplace la passerelle de Discord : annonce les serveurs, puis traduit ce qui arrive."""
        self.client = client
        attente = 1
        while not self.fini.is_set():
            app = self._application()
            serveurs = list(self.lien.servers.values())
            self.etat.parse_ready({"user": self.personne(self.mon_id), "guilds": [{"id": str(self.ids.entier(s["id"])), "unavailable": True} for s in serveurs], "application": app, "session_id": "declined", "v": 10})
            voix = await self.lien.call("getVoiceStates")
            for s in serveurs:
                self.etat.parse_guild_create({**await self.serveur(s, voix), "unavailable": False})
                await self._journal(s["id"], premier=True)
            await self.ids.garder()
            fond = [self.lancer(self._entretien()), self.lancer(self._propres())]
            await self._boucle()
            for t in fond:
                t.cancel()
            if self.fini.is_set():
                return
            client.dispatch("disconnect")
            log.warning("declined-bot s'est arrêté : relance dans %s s.", attente)
            await asyncio.sleep(attente)
            attente = min(attente * 2, 60)
            await self.demarrer()

    async def _boucle(self):
        while True:
            suivant = asyncio.create_task(self.lien.file.get())
            fin = asyncio.create_task(self.fini.wait())
            await asyncio.wait({suivant, fin, self._marche}, return_when=asyncio.FIRST_COMPLETED)
            fin.cancel()
            if not suivant.done():
                suivant.cancel()
                return
            nom, d = suivant.result()
            try:
                f = getattr(self, "ev_" + nom, None)
                if f:
                    await f(d)
            except Exception:  # noqa: BLE001 : un évènement mal traduit n'arrête pas le bot
                log.exception("Évènement « %s » non transmis", nom)

    async def _propres(self):
        """Ce que le bot vient de faire lui-même : Discord le lui renvoie, Declined non."""
        while True:
            nom, d = await self.sorties.get()
            try:
                getattr(self.etat, "parse_" + nom)(d)
            except Exception:  # noqa: BLE001
                log.exception("Écho « %s » non transmis", nom)

    def echo(self, nom, d):
        self.sorties.put_nowait((nom, d))

    async def _entretien(self):
        n = 0
        while True:
            await asyncio.sleep(2)
            n += 1
            try:
                if self.ids._sales:
                    await self.ids.garder()
                if n % 5 == 0:
                    t = time.perf_counter()
                    await self.lien.call("listTimers")
                    self.latence = time.perf_counter() - t
                    for sid in list(self.lien.servers):
                        await self._journal(sid)
                for j, e in list(self.echanges.items()):
                    if time.monotonic() - e.quand > 900:
                        del self.echanges[j]
            except DeclinedError as e:
                log.debug("entretien : %s", e)

    # ------------------------------------------------------------ Declined → Discord : objets

    def _application(self):
        proprio = next((b["ownerId"] for s in self.lien.servers.values() for b in s["bots"] if b["userId"] == self.mon_id), self.mon_id)
        i = str(self.ids.entier(self.mon_id))
        return {"id": i, "name": self.moi["displayName"], "description": self.moi.get("bio") or "", "icon": None, "summary": "", "bot_public": False, "bot_require_code_grant": False, "verify_key": "", "flags": (1 << 13) | (1 << 15) | (1 << 19), "owner": self.personne(proprio), "team": None, "rpc_origins": []}

    async def connaitre(self, uid, frais=False):
        """Lit une personne, une fois. Rend None si ses clés ne sont pas encore arrivées."""
        if uid and (frais or uid not in self.gens) and uid != self.mon_id:
            try:
                self.gens[uid] = await self.lien.call("getUser", userId=uid)
            except DeclinedError:
                return None
        return self.gens.get(uid)

    def est_bot(self, uid):
        return uid == self.mon_id or any(b["userId"] == uid for s in self.lien.servers.values() for b in s["bots"])

    def nom(self, uid, sid=None):
        m = self.membre_brut(sid, uid) if sid else None
        return (m or {}).get("nickname") or (self.gens.get(uid) or {}).get("displayName") or "Quelqu'un"

    def personne(self, uid):
        g = self.gens.get(uid) or {}
        nom = g.get("displayName") or "Quelqu'un"
        return {"id": str(self.ids.entier(uid)), "username": g.get("username") or nom, "discriminator": "0", "global_name": nom, "avatar": (g.get("avatar") or {}).get("id"), "bot": self.est_bot(uid), "public_flags": 0}

    def membre_brut(self, sid, uid):
        return next((m for m in (self.lien.servers.get(sid) or {}).get("members", []) if m["userId"] == uid), None)

    def membre(self, sid, uid, m=None, avec_user=True):
        m = m or self.membre_brut(sid, uid) or {"roleIds": [], "joinedAt": maintenant()}
        fin = m.get("timeoutUntil")
        muet = next((v[uid] for v in self.vocal.values() if uid in v), {})
        r = {"roles": [str(self.ids.entier(x)) for x in m["roleIds"]], "nick": m.get("nickname"), "joined_at": iso(m["joinedAt"]), "deaf": bool(muet.get("serverDeaf")), "mute": bool(muet.get("serverMute")), "flags": 0, "avatar": None, "premium_since": None, "pending": False, "communication_disabled_until": iso(fin) if fin else None}
        return {**r, "user": self.personne(uid)} if avec_user else r

    def role(self, sid, r):
        c = lambda x: int(x[1:7], 16) if x else 0
        s = self.lien.servers.get(sid) or {}
        moi = self.membre_brut(sid, self.mon_id)
        mien = bool(moi) and r["id"] in moi["roleIds"] and r["name"] == self.moi["displayName"] and r["id"] != s.get("id")
        d = {"id": str(self.ids.entier(r["id"])), "name": r["name"], "color": c(r.get("color")), "colors": {"primary_color": c(r.get("color")), "secondary_color": c(r.get("color2")) or None, "tertiary_color": None}, "hoist": r["hoist"], "position": r["position"], "permissions": str(vers_bits(r["permissions"])), "managed": mien, "mentionable": r["mentionable"], "flags": 0, "icon": None, "unicode_emoji": None}
        return {**d, "tags": {"bot_id": str(self.ids.entier(self.mon_id))}} if mien else d

    def exceptions(self, l):
        r = []
        for o in l:
            r.append({"id": str(self.ids.entier(o["targetId"])), "type": 0 if o["targetKind"] == "role" else 1, "allow": str(vers_bits(o["allow"], True)), "deny": str(vers_bits(o["deny"], True))})
        return r

    def salon(self, c):
        genre = 2 if c["kind"] == "voice" else 15 if c.get("forum") else 0
        d = {"id": str(self.ids.entier(c["id"])), "type": genre, "guild_id": str(self.ids.entier(c["serverId"])), "name": c["name"], "position": c["position"], "permission_overwrites": self.exceptions(c["overwrites"]), "parent_id": str(self.ids.entier(c["categoryId"])) if c.get("categoryId") else None, "nsfw": False, "topic": c.get("topic") or None, "rate_limit_per_user": c.get("slowmodeSeconds") or 0, "last_message_id": None, "flags": 0}
        if genre == 2:
            d.update(bitrate=64000, user_limit=c.get("userLimit") or 0, rtc_region=None, video_quality_mode=1)
        if genre == 15:
            d.update(available_tags=[{"id": str(self._etiquette(c["id"], t["id"])), "name": t["name"], "moderated": False, "emoji_id": None, "emoji_name": None} for t in c["forumTags"]], default_reaction_emoji=None, default_sort_order=None, default_forum_layout=0, default_auto_archive_duration=1440, default_thread_rate_limit_per_user=0)
        return d

    def _etiquette(self, chan, n):
        return self.ids.entier(f"{chan}/{n}")

    def categorie(self, sid, c):
        return {"id": str(self.ids.entier(c["id"])), "type": 4, "guild_id": str(self.ids.entier(sid)), "name": c["name"], "position": c["position"], "permission_overwrites": self.exceptions(self.categories.get(c["id"], [])), "parent_id": None, "nsfw": False, "flags": 0}

    def fil(self, t):
        """Un fil a l'identifiant du message dont il part, comme sur Discord."""
        racine = t.get("rootMessageId")
        i = self.ids.entier(t["id"], t["createdAt"], self.ids.messages.get(racine) or (self.ids.entier(racine, t["createdAt"]) if racine else None))
        sid = self.serveur_de(t["parentChannelId"])
        self.fils[t["id"]] = t
        return {"id": str(i), "type": 11, "guild_id": str(self.ids.entier(sid)) if sid else None, "parent_id": str(self.ids.entier(t["parentChannelId"])), "owner_id": str(self.ids.entier(t["ownerId"])), "name": t["name"], "last_message_id": None, "message_count": t["messageCount"], "total_message_sent": t["messageCount"], "member_count": max(1, len(t["memberIds"])), "rate_limit_per_user": 0, "flags": 0, "applied_tags": [], "thread_metadata": {"archived": t["archived"], "auto_archive_duration": 10080, "archive_timestamp": iso(t.get("lastMessageAt") or t["createdAt"]), "locked": False, "create_timestamp": iso(t["createdAt"])},
                "member": {"id": str(i), "user_id": str(self.ids.entier(self.mon_id)), "join_timestamp": iso(t["createdAt"]), "flags": 0}}

    def serveur_de(self, chan):
        """Serveur d'un salon, d'une catégorie ou d'un fil. None : conversation privée."""
        if chan in self.fils:
            chan = self.fils[chan]["parentChannelId"]
        return next((s["id"] for s in self.lien.servers.values() if any(c["id"] == chan for c in s["channels"]) or any(c["id"] == chan for c in s["categories"])), None)

    def salon_brut(self, chan):
        return next((c for s in self.lien.servers.values() for c in s["channels"] if c["id"] == chan), None)

    def categorie_brute(self, cat):
        return next((c for s in self.lien.servers.values() for c in s["categories"] if c["id"] == cat), None)

    def emoji_serveur(self, e):
        return {"id": str(self.ids.entier(e["id"])), "name": e["name"], "roles": [], "require_colons": True, "managed": False, "animated": e.get("animated", False), "available": True, "user": self.personne(e["createdBy"])}

    def autocollant(self, s):
        return {"id": str(self.ids.entier(s["id"])), "name": s["name"], "description": None, "tags": s["name"], "type": 2, "format_type": 1, "available": True, "guild_id": str(self.ids.entier(s["serverId"]))}

    def presence(self, uid, sid):
        g = self.gens.get(uid) or {}
        st = {"online": "online", "idle": "idle", "dnd": "dnd"}.get(g.get("status"), "offline")
        c = g.get("customStatus") or {}
        act = [{"type": 4, "name": "Custom Status", "state": c["text"], "id": "custom", "created_at": 0}] if c.get("text") else []
        return {"user": {"id": str(self.ids.entier(uid))}, "guild_id": str(self.ids.entier(sid)), "status": st, "activities": act, "client_status": {"desktop": st} if st != "offline" else {}}

    async def serveur(self, s, voix=None):
        """L'état complet d'un serveur, tel que Discord l'envoie."""
        sid = s["id"]
        await asyncio.gather(*(self.connaitre(m["userId"]) for m in s["members"]))
        fils = []
        for c in s["channels"]:
            if c["kind"] == "text":
                fils += [self.fil(t) for t in await self.lien.call("listThreads", channelId=c["id"]) if not t["archived"]]
        etats = []
        for chan, l in (voix or {}).items():
            if any(c["id"] == chan for c in s["channels"]):
                self.vocal[chan] = {e["userId"]: e for e in l}
                etats += [self.etat_vocal(chan, e) for e in l]
        base = self._guilde(s)
        return {**base, "channels": [self.categorie(sid, c) for c in s["categories"]] + [self.salon(c) for c in s["channels"]], "threads": fils, "members": [self.membre(sid, m["userId"], m) for m in s["members"]], "member_count": len(s["members"]), "large": False, "joined_at": iso((self.membre_brut(sid, self.mon_id) or {"joinedAt": maintenant()})["joinedAt"]),
                "presences": [self.presence(m["userId"], sid) for m in s["members"]] if self.client._connection._intents.presences else [], "voice_states": etats, "stage_instances": [], "guild_scheduled_events": [self.rendez_vous(sid, e) for e in s.get("events", [])], "soundboard_sounds": []}

    def _guilde(self, s):
        return {"id": str(self.ids.entier(s["id"])), "name": s["name"], "icon": (s.get("icon") or {}).get("id"), "banner": (s.get("banner") or {}).get("id"), "splash": None, "discovery_splash": None, "description": s.get("description") or None, "owner_id": str(self.ids.entier(s["ownerId"])), "region": "", "afk_channel_id": None, "afk_timeout": 0, "system_channel_id": None, "rules_channel_id": None, "public_updates_channel_id": None, "roles": [self.role(s["id"], r) for r in s["roles"]], "emojis": [self.emoji_serveur(e) for e in s["emojis"]], "stickers": [self.autocollant(e) for e in s["stickers"]], "features": [], "verification_level": 0, "default_message_notifications": 1, "explicit_content_filter": 0, "mfa_level": 0, "application_id": None, "system_channel_flags": 0, "premium_tier": 0, "premium_subscription_count": 0, "preferred_locale": "fr", "nsfw_level": 0, "vanity_url_code": None, "max_members": 50, "premium_progress_bar_enabled": False}

    def rendez_vous(self, sid, e, etat=None):
        """Évènement programmé. Declined n'en garde pas l'état : il se déduit de l'heure."""
        fin, vocal = e.get("endsAt"), e.get("channelId")
        etat = etat or (1 if e["startsAt"] > maintenant() else 3 if fin and fin < maintenant() else 2)
        return {"id": str(self.ids.entier(e["id"])), "guild_id": str(self.ids.entier(sid)), "name": e["name"], "description": e.get("text") or None, "channel_id": str(self.ids.entier(vocal)) if vocal else None, "creator_id": str(self.ids.entier(e["byUserId"])), "creator": self.personne(e["byUserId"]), "scheduled_start_time": iso(e["startsAt"]), "scheduled_end_time": iso(fin) if fin else None, "privacy_level": 2, "status": etat, "entity_type": 2 if vocal else 3, "entity_id": None, "entity_metadata": None if vocal else {"location": e.get("place") or ""}, "user_count": len(e.get("goingIds", [])), "image": None}

    def etat_vocal(self, chan, e, sorti=False):
        sid = self.serveur_de(chan)
        return {"guild_id": str(self.ids.entier(sid)) if sid else None, "channel_id": None if sorti else str(self.ids.entier(chan)), "user_id": str(self.ids.entier(e["userId"])), "session_id": "declined", "deaf": bool(e.get("serverDeaf")), "mute": bool(e.get("serverMute")), "self_deaf": bool(e.get("selfDeaf")), "self_mute": bool(e.get("selfMute")), "self_video": bool(e.get("video")), "self_stream": bool(e.get("streaming")), "suppress": False, "request_to_speak_timestamp": None, "member": self.membre(sid, e["userId"])}

    # ------------------------------------------------------------ textes

    def lire_texte(self, s):
        """Texte de Declined → Discord."""
        s = re.sub(rf"<@!?({HEX}{{64}})>", lambda m: f"<@{self.ids.entier(m[1])}>", s or "")
        s = re.sub(rf"<(@&|#)([a-z]{HEX}{{32}})>", lambda m: f"<{m[1]}{self.ids.entier(m[2])}>", s)
        return re.sub(rf"<(a?):(\w+):(e{HEX}{{32}})>", lambda m: f"<{m[1]}:{m[2]}:{self.ids.entier(m[3])}>", s)

    def ecrire_texte(self, s, mentions=None, noms=False):
        """Texte de Discord → Declined. mentions : fonction (genre, entier) → faut-il prévenir ? noms : sans identifiants (plus court)."""
        def cite(m):
            genre, i = m[1], int(m[2])
            t = self.ids.texte(i)
            if genre == "#":
                if not t:
                    return "#salon-inconnu"
                c = self.salon_brut(t) or self.fils.get(t)
                return f"#{c['name']}" if noms and c else f"<#{t}>"
            if genre == "@&":
                r = next((r for s in self.lien.servers.values() for r in s["roles"] if r["id"] == t), None)
                return f"<@&{t}>" if r and not noms else f"@{r['name']}" if r else "@rôle-inconnu"
            if not t:
                return "@inconnu"
            return f"<@{t}>" if not noms and (mentions is None or mentions("users", i)) else f"@{self.nom(t)}"

        def lien(m):
            t = self.ids.texte(m["c"])
            return f"<#{t}>" if t else "ce salon"
        s = re.sub(r"<(@&|@|#)!?(\d{15,20})>", cite, str(s))
        s = re.sub(r"<(a?):(\w+):(\d{15,20})>", lambda m: f"<{m[1]}:{m[2]}:{self.ids.texte(m[3])}>" if self.ids.texte(m[3]) else f":{m[2]}:", s)
        s = re.sub(r"</([^:>]+):\d+>", r"`/\1`", s)
        # Un lien vers un message de Discord ne mène nulle part ici : il devient le salon.
        s = re.sub(r"\[([^\]]*)\]\(<?https://(?:\w+\.)?discord(?:app)?\.com/channels/[\d@me]+/(?P<c>\d+)(?:/\d+)?>?\)", lambda m: f"{m[1]} ({lien(m)})", s)
        return re.sub(r"<?https://(?:\w+\.)?discord(?:app)?\.com/channels/[\d@me]+/(?P<c>\d+)(?:/\d+)?>?", lien, s)

    def borne(self, s, n, vide=None):
        """Texte d'un encart ou d'un composant, dans la limite. Les identifiants de Declined sont longs : au besoin, des noms."""
        t = net(self.ecrire_texte(s))
        if len(t) > n:
            t = net(self.ecrire_texte(s, noms=True))
        if len(t) > n:
            t = t[:n - 1] + "…"
        return t if t.strip() else vide

    # ------------------------------------------------------------ messages : Declined → Discord

    def piece(self, a, chan, quand):
        """Une pièce jointe. Son adresse n'existe que pour le pont, qui lit le fichier sur le disque du bot."""
        i = ((quand - EPOQUE) << 22) | (int(a["id"][:5], 16) & 0x3FFFFF)
        self.pieces[str(i)] = a["id"]
        while len(self.pieces) > 5000:
            self.pieces.popitem(last=False)
        nom = a["name"]
        url = f"{LOCAL}/fichiers/{a['id']}/{nom}"
        d = {"id": str(i), "filename": nom, "size": a["size"], "content_type": a["mime"], "url": url, "proxy_url": url, "flags": 0}
        if a.get("width"):
            d.update(width=a["width"], height=a.get("height"))
        if a.get("voice"):
            d.update(duration_secs=a["voice"]["durationMs"] / 1000, waveform=base64.b64encode(bytes(a["voice"]["peaks"])).decode())
        return d

    def _adresse(self, m, media):
        nom = (media or "").removeprefix("attachment://")
        return next((f"{LOCAL}/fichiers/{a['id']}/{a['name']}" for a in m.get("attachments", []) if a["name"] == nom), f"{LOCAL}/fichiers/0/{nom}")

    def encart_lu(self, e, m):
        d = {"type": "rich"}
        for k in ("title", "url"):
            if e.get(k):
                d[k] = self.lire_texte(e[k])
        if e.get("description"):
            d["description"] = self.lire_texte(e["description"])
        if e.get("color"):
            d["color"] = int(e["color"][1:7], 16)
        if e.get("author"):
            d["author"] = {k: v for k, v in e["author"].items() if v}
        if e.get("footer"):
            d["footer"] = {"text": e["footer"]}
        if e.get("fields"):
            d["fields"] = [{**f, "name": self.lire_texte(f["name"]), "value": self.lire_texte(f["value"])} for f in e["fields"]]
        for k in ("image", "thumbnail"):
            if e.get(k):
                u = self._adresse(m, e[k])
                d[k] = {"url": u, "proxy_url": u, "width": 0, "height": 0}
        if e.get("timestamp"):
            d["timestamp"] = iso(e["timestamp"])
        return d

    def composant_lu(self, p, m):
        lus = lambda l: [self.composant_lu(x, m) for x in l]
        t = p["type"]
        def emoji(e):
            m = re.fullmatch(r"<a?:(\w+):(\w+)>", e or "")
            return {"id": str(self.ids.entier(m[2])), "name": m[1]} if m else {"id": None, "name": e} if e else None
        if t == "row":
            return {"type": 1, "components": lus(p["components"])}
        if t == "button":
            d = {"type": 2, "style": 5 if p["style"] == "link" else next(k for k, v in STYLES.items() if v == p["style"]), "disabled": p.get("disabled", False)}
            for a, b in (("label", "label"), ("id", "custom_id"), ("url", "url")):
                if p.get(a):
                    d[b] = p[a]
            return {**d, "emoji": emoji(p["emoji"])} if p.get("emoji") else d
        if t in MENUS.values():
            n = next(k for k, v in MENUS.items() if v == t)
            d = {"type": n, "custom_id": p["id"], "min_values": p.get("min", 1), "max_values": p.get("max", 1), "disabled": p.get("disabled", False), "placeholder": p.get("placeholder")}
            if n == 3:
                d["options"] = [{"label": o["label"], "value": o["value"], "default": o.get("default", False), **({"description": o["description"]} if o.get("description") else {}), **({"emoji": emoji(o["emoji"])} if o.get("emoji") else {})} for o in p["options"]]
            else:
                d["default_values"] = [{"id": str(self.ids.entier(v)), "type": {5: "user", 6: "role", 8: "channel"}.get(n) or ("user" if len(v) == 64 else "role")} for v in p.get("values", [])]
            return d
        if t == "text":
            return {"type": 10, "content": self.lire_texte(p["content"])}
        media = lambda x: {"url": self._adresse(m, x)}
        if t == "section":
            return {"type": 9, "components": [{"type": 10, "content": self.lire_texte(x)} for x in p["texts"]], "accessory": self.composant_lu(p["accessory"], m)}
        if t == "thumbnail":
            return {"type": 11, "media": media(p["media"]), "description": p.get("description"), "spoiler": p.get("spoiler", False)}
        if t == "gallery":
            return {"type": 12, "items": [{"media": media(x["media"]), "description": x.get("description"), "spoiler": x.get("spoiler", False)} for x in p["items"]]}
        if t == "file":
            return {"type": 13, "file": media(p["media"]), "spoiler": p.get("spoiler", False)}
        if t == "separator":
            return {"type": 14, "divider": p.get("line", True), "spacing": 2 if p.get("large") else 1}
        return {"type": 17, "components": lus(p.get("components", [])), "accent_color": int(p["color"][1:7], 16) if p.get("color") else None, "spoiler": p.get("spoiler", False)}

    def message(self, m, chan=None, prive=False, suite=True):
        """Un message complet. chan : salon à annoncer, si ce n'est pas le sien (premier message d'un sujet)."""
        quand = m["createdAt"]
        chan = chan or m["channelId"]
        sid = self.serveur_de(chan)
        riche = m.get("rich") or {}
        texte = "" if riche.get("fallback") else m.get("content") or ""
        cites = list(dict.fromkeys(re.findall(rf"<@!?({HEX}{{64}})>", texte)))
        utilises = {e.get(k, "").removeprefix("attachment://") for e in riche.get("embeds", []) for k in ("image", "thumbnail")}
        comps = [self.composant_lu(c, m) for c in riche.get("components", [])]
        genre = {"system": 7, "pin": 6, "thread_created": 18}.get(m.get("kind"), 0)
        rep = m.get("replyTo")
        vocal = any(a.get("voice") for a in m.get("attachments", []))
        d = {"id": str(self.ids.entier(m["id"], quand)), "channel_id": str(self.ids.entier(chan)), "author": self.personne(m["authorId"]), "content": self.lire_texte(texte), "timestamp": iso(quand), "edited_timestamp": iso(m["editedAt"]) if m.get("editedAt") else None, "tts": False, "mention_everyone": m.get("mentionEveryone", False),
             "mentions": [{**self.personne(u), **({"member": self.membre(sid, u, avec_user=False)} if sid and self.membre_brut(sid, u) else {})} for u in cites], "mention_roles": [str(self.ids.entier(r)) for r in dict.fromkeys(re.findall(rf"<@&(r{HEX}{{32}})>", texte))],
             "attachments": [self.piece(a, chan, quand) for a in m.get("attachments", []) if a["name"] not in utilises], "embeds": [self.encart_lu(e, m) for e in riche.get("embeds", [])], "components": comps, "pinned": m.get("pinned", False), "type": 19 if rep and not genre else genre,
             "flags": (64 if prive else 0) | (4096 if m.get("silent") else 0) | (8192 if vocal else 0) | (32768 if any(c["type"] > 8 for c in comps) else 0),
             "reactions": [{"emoji": self.emoji_lu(r["emoji"]), "count": r["count"], "me": r["me"], "me_burst": False, "burst_colors": [], "count_details": {"burst": 0, "normal": r["count"]}} for r in m.get("reactions", [])]}
        if sid:
            d["guild_id"] = str(self.ids.entier(sid))
            if self.membre_brut(sid, m["authorId"]):
                d["member"] = self.membre(sid, m["authorId"], avec_user=False)
        if m.get("webhook"):
            w = m["webhook"]
            d["webhook_id"] = str(self.ids.entier(w["id"]))
            d["author"] = {"id": d["webhook_id"], "username": w["name"], "discriminator": "0000", "global_name": None, "avatar": (w.get("avatar") or {}).get("id"), "bot": True}
            d.pop("member", None)
        if rep and suite:
            i = str(self.ids.entier(rep["messageId"], quand - 1000))
            d["message_reference"] = {"type": 0, "message_id": i, "channel_id": d["channel_id"], **({"guild_id": d["guild_id"]} if sid else {})}
            d["referenced_message"] = None if rep.get("deleted") else self.message({"id": rep["messageId"], "channelId": chan, "authorId": rep["authorId"], "content": rep["excerpt"], "createdAt": quand - 1000}, suite=False)
        if m.get("poll"):
            p = m["poll"]
            d["poll"] = {"question": {"text": p["question"]}, "answers": [{"answer_id": n + 1, "poll_media": {"text": o["text"]}} for n, o in enumerate(p["options"])], "expiry": iso(p.get("endsAt") or quand + 14 * 86_400_000), "allow_multiselect": p["multi"], "layout_type": 1, "results": {"is_finalized": p["closed"], "answer_counts": [{"id": n + 1, "count": o["votes"], "me_voted": n in p.get("mine", [])} for n, o in enumerate(p["options"])]}}
        if m.get("sticker"):
            a = next(iter(m.get("attachments", [])), None)
            d["sticker_items"] = [{"id": str(self.ids.entier("a" + (a or {"id": "0" * 32})["id"])), "name": m["sticker"]["name"], "format_type": 1}]
            d["attachments"] = []
        return d

    def emoji_lu(self, e):
        return {"id": str(self.ids.entier(e["customId"])), "name": e["name"]} if e.get("customId") else {"id": None, "name": e.get("unicode") or e["name"]}

    def emoji_ecrit(self, s):
        """« 👍 » ou « nom:identifiant », comme dans les adresses de l'API."""
        s = unquote(s)
        m = re.fullmatch(r"(?:a:)?(\w+):(\d+)", s)
        if not m:
            return {"name": s, "unicode": s}
        t = self.ids.texte(m[2])
        if not t:
            raise refus("Cet emoji n'existe pas ici.", 400, 10014)
        return {"name": m[1], "customId": t}

    # ------------------------------------------------------------ messages : Discord → Declined

    async def octets(self, url):
        """Le contenu d'une adresse : du pont, ou d'Internet (images seulement)."""
        if url in self.images:
            return self.images[url]
        u = urlsplit(url)
        if u.hostname == "declined.invalid":
            b = await self._octets_locaux(u)
        elif u.hostname and re.search(r"(^|\.)discord(app)?\.(com|net|gg)$", u.hostname):
            raise refus("Le pont ne contacte jamais Discord.", 404, 10015)
        else:
            b = await telecharger(url)
        if len(b) <= 4 << 20:
            self.images[url] = b
            while len(self.images) > 64:
                self.images.popitem(last=False)
        return b

    async def _octets_locaux(self, u):
        p = [unquote(x) for x in u.path.strip("/").split("/")]
        if p[0] == "fichiers":
            f = Path(self.tmp, f"lu-{time.monotonic_ns()}")
            try:
                await self.appel("saveAttachment", attachmentId=p[1], path=str(f))
                return await asyncio.to_thread(f.read_bytes)
            finally:
                f.unlink(missing_ok=True)
        if p[0] == "embed" or not p[-1]:
            return png_uni(u.path)
        quoi = p[-1].rsplit(".", 1)[0]
        if p[0] in ("emojis", "stickers"):
            t = self.ids.texte(quoi)
            quoi = next((e["image"]["id"] for s in self.lien.servers.values() for e in s["emojis"] + s["stickers"] if e["id"] == t), "")
        if not re.fullmatch(rf"{HEX}{{64}}", quoi):
            raise refus("Image inconnue.", 404, 10015)
        f = Path(self.tmp, f"img-{time.monotonic_ns()}")
        try:
            await self.appel("saveImage", id=quoi, path=str(f))
            return await asyncio.to_thread(f.read_bytes)
        except discord.HTTPException:
            return png_uni(quoi)
        finally:
            f.unlink(missing_ok=True)

    async def image(self, url, joints):
        """Une image d'encart → « attachment://… ». Declined refuse les adresses : l'image est jointe au message."""
        if not url:
            return None
        if url.startswith("attachment://"):
            return "attachment://" + nom_propre(url[13:])
        try:
            u = urlsplit(url)
            if u.hostname == "declined.invalid" and u.path.startswith("/fichiers/"):
                nom = nom_propre(unquote(u.path.rsplit("/", 1)[1]))
                if nom in joints["deja"]:
                    return f"attachment://{nom}"
            b = await self.octets(url)
            ext = mime_image(b)
            if not ext:
                raise ValueError("ce n'est pas une image")
        except (discord.HTTPException, aiohttp.ClientError, OSError, ValueError, asyncio.TimeoutError) as e:
            _dire_une_fois(f"Image d'encart laissée de côté ({urlsplit(url).hostname}) : {e or type(e).__name__}")
            return None
        nom = f"image-{hashlib.blake2b(b, digest_size=6).hexdigest()}.{ext}"
        if nom not in joints["deja"] and nom not in joints["autos"]:
            if len(joints["autos"]) + joints["donnes"] >= 10:
                return None
            joints["autos"][nom] = b
        return f"attachment://{nom}"

    async def encart(self, e, joints):
        d = {}
        for k, n in (("title", 256), ("description", 4096)):
            if e.get(k):
                d[k] = self.borne(e[k], n)
        if re.match(r"https?://\S+$", e.get("url") or "") and "discord.com/channels" not in e["url"] and len(e["url"]) <= 512:
            d["url"] = e["url"]
        if e.get("color"):
            d["color"] = f"#{int(e['color']) & 0xFFFFFF:06x}"
        a = e.get("author") or {}
        if a.get("name") and (n := self.borne(a["name"], 256)):
            d["author"] = {"name": n, **({"url": a["url"]} if re.match(r"https?://\S+$", a.get("url") or "") and len(a["url"]) <= 512 else {})}
        if (e.get("footer") or {}).get("text"):
            d["footer"] = self.borne(e["footer"]["text"], 2048)
        champs = []
        for f in e.get("fields") or []:
            nom, val = self.borne(f.get("name", ""), 256), self.borne(f.get("value", ""), 1024)
            if nom or val:  # un champ vide ne servait qu'à aligner
                champs.append({"name": nom or "·", "value": val or "·", "inline": bool(f.get("inline"))})
        if champs:
            d["fields"] = champs[:25]
        for k in ("image", "thumbnail"):
            if (i := await self.image((e.get(k) or {}).get("url"), joints)):
                d[k] = i
        if e.get("timestamp"):
            d["timestamp"] = millis(e["timestamp"])
        d = {k: v for k, v in d.items() if v is not None}
        return d if any(k in d for k in ("title", "description", "fields", "image", "thumbnail", "footer", "author")) else None

    async def composant(self, c, joints):
        """Rend une liste : un composant sans équivalent disparaît."""
        async def tous(l):
            return [x for y in l for x in await self.composant(y, joints)]
        t = c["type"]

        def emoji(e):
            if not e or not e.get("id"):
                return (e or {}).get("name")
            x = self.ids.texte(e["id"])
            return f"<:{e['name']}:{x}>" if x and any(y["id"] == x for s in self.lien.servers.values() for y in s["emojis"]) else None
        if t == 1:
            l = await tous(c["components"])
            return [{"type": "row", "components": l}] if l else []
        if t == 2:
            lab, em = self.borne(c.get("label") or "", 80), emoji(c.get("emoji"))
            if not lab and not em:
                lab = (c.get("emoji") or {}).get("name") or "·"
            d = {"type": "button", "disabled": bool(c.get("disabled")), **({"label": lab} if lab else {}), **({"emoji": em} if em else {})}
            if c["style"] == 5:
                if not re.match(r"https?://", c.get("url") or "") or re.match(r"https://(\w+\.)?discord(app)?\.com/", c["url"]):
                    _dire_une_fois("Bouton vers Discord laissé de côté : il ne mènerait nulle part.")
                    return []
                return [{**d, "style": "link", "url": c["url"]}]
            return [{**d, "style": STYLES[c["style"]], "id": c["custom_id"]}] if c["style"] in STYLES else []
        if t in MENUS:
            d = {"type": MENUS[t], "id": c["custom_id"], "min": c.get("min_values", 1), "max": c.get("max_values", 1), "disabled": bool(c.get("disabled"))}
            if c.get("placeholder"):
                d["placeholder"] = self.borne(c["placeholder"], 150, "Choisir")
            if t == 3:
                d["options"] = [{"label": self.borne(o["label"], 100, "·"), "value": o["value"], "default": bool(o.get("default")), **({"description": self.borne(o["description"], 100)} if self.borne(o.get("description") or "", 100) else {}), **({"emoji": emoji(o["emoji"])} if emoji(o.get("emoji")) else {})} for o in c["options"]]
            else:
                d["values"] = [x for v in c.get("default_values") or [] if (x := self.ids.texte(v["id"]))]
            return [d]
        media = lambda u: self.image((u or {}).get("url"), joints)
        if t == 10:
            return [{"type": "text", "content": x}] if (x := self.borne(c["content"], 4000)) else []
        if t == 9:
            textes = [x for y in c["components"] if (x := self.borne(y["content"], 4000))]
            acc = await self.composant(c["accessory"], joints)
            return [{"type": "section", "texts": textes, "accessory": acc[0]}] if acc and textes else [{"type": "text", "content": x} for x in textes]
        if t == 11:
            u = await media(c["media"])
            return [{"type": "thumbnail", "media": u, "spoiler": bool(c.get("spoiler")), **({"description": c["description"]} if c.get("description") else {})}] if u else []
        if t == 12:
            l = [{"media": u, "spoiler": bool(x.get("spoiler")), **({"description": x["description"]} if x.get("description") else {})} for x in c["items"] if (u := await media(x["media"]))]
            return [{"type": "gallery", "items": l}] if l else []
        if t == 13:
            u = c["file"]["url"]
            return [{"type": "file", "media": "attachment://" + nom_propre(u[13:]), "spoiler": bool(c.get("spoiler"))}] if u.startswith("attachment://") else []
        if t == 14:
            return [{"type": "separator", "line": c.get("divider", True), "large": c.get("spacing") == 2}]
        if t == 17:
            l = await tous(c["components"])
            return [{"type": "container", "components": l, "spoiler": bool(c.get("spoiler")), **({"color": f"#{c['accent_color']:06x}"} if c.get("accent_color") else {})}] if l else []
        raise refus(f"Ce composant (type {t}) n'existe pas dans un message Declined.", 400, 50035)

    async def brouillon(self, d, fichiers, chan, deja=()):
        """Corps d'un message : (paramètres pour declined-bot, dossier provisoire à effacer après l'envoi)."""
        joints = {"deja": set(deja), "autos": {}, "donnes": len(fichiers)}
        r = {}
        permis = d.get("allowed_mentions")

        def previent(genre, i):
            if permis is None:
                return True
            return genre in (permis.get("parse") or []) or str(i) in map(str, permis.get(genre) or [])
        if d.get("content") is not None:
            r["content"] = self.ecrire_texte(d["content"], previent)
            if len(r["content"]) > 4000:
                r["content"] = self.ecrire_texte(d["content"], noms=True)[:4000]
            if re.search(r"@(everyone|here)", r["content"]):
                if permis is None or "everyone" in (permis.get("parse") or []):
                    r["mentionEveryone"] = True
                else:
                    r["content"] = re.sub(r"@(everyone|here)", "@\u200b\\1", r["content"])
        if d.get("embeds") is not None:
            r["embeds"] = [x for e in d["embeds"] if (x := await self.encart(e, joints))]
        if d.get("components") is not None:
            r["components"] = [x for c in d["components"] for x in await self.composant(c, joints)]
        if int(d.get("flags") or 0) & 4096:
            r["silent"] = True
        dossier = None
        if fichiers or joints["autos"]:
            dossier = tempfile.mkdtemp(dir=self.tmp)
            chemins = []
            for n, f in enumerate(fichiers):
                f.reset(seek=True)
                sous = Path(dossier, str(n))
                sous.mkdir()
                p = sous / nom_propre(f.filename)
                await asyncio.to_thread(ecrire_flux, f.fp, p)
                chemins.append(str(p))
            for nom, b in joints["autos"].items():
                Path(dossier, nom).write_bytes(b)
                chemins.append(str(Path(dossier, nom)))
            r["filePaths"] = chemins
        return r, dossier

    async def trouver(self, chan, mid):
        """Un message que le bot a reçu ou écrit. NotFound sinon."""
        try:
            return await self.lien.call("getMessage", channelId=chan, messageId=mid)
        except DeclinedError as e:
            raise refus("Message introuvable, ou jamais reçu par ce bot.", 404, 10008) from e

    def chan(self, i):
        t = self.ids.texte(i)
        if not t:
            raise refus("Salon inconnu.", 404, 10003)
        return t

    async def ref(self, chan, i):
        """(salon, message) à partir des entiers. Le premier message d'un sujet est rangé dans le forum."""
        c, m = self.chan(chan), self.ids.texte(i, "m")
        if not m:  # table perdue : l'entier se recalcule
            page = await self.appel("listMessages", channelId=c, limit=200)
            m = next((x["id"] for x in page["messages"] if self.ids.entier(x["id"], x["createdAt"]) == int(i)), None)
        if not m:
            raise refus("Message inconnu.", 404, 10008)
        f = self.fils.get(c)
        return (f["parentChannelId"] if f and f.get("rootMessageId") == m else c), m

    async def envoyer(self, chan, d, fichiers, act=None):
        """Écrit un message public. Rend le message de Declined."""
        ref = d.get("message_reference") or {}
        extra = {"interactionId": act} if act else {}
        if ref.get("type", 0) == 1:
            raise absent("transférer un message.")
        if ref.get("message_id"):
            t = self.ids.texte(ref["message_id"], "m")
            if t:
                extra["replyTo"] = t
            elif ref.get("fail_if_not_exists", True):
                raise refus("Le message auquel répondre est inconnu.", 400, 50035)
        if d.get("sticker_ids"):
            return await self._autocollant(chan, d)
        if d.get("poll"):
            return await self._sondage(chan, d, fichiers, act)
        r, dossier = await self.brouillon(d, fichiers, chan)
        try:
            if not (r.get("content") or r.get("embeds") or r.get("components") or r.get("filePaths")):
                raise refus("Un message ne peut pas être vide.", 400, 50006)
            try:
                m = await self.appel("sendMessage", channelId=chan, **r, **extra)
            except discord.HTTPException as e:
                if not extra.get("replyTo") or ref.get("fail_if_not_exists", True) or "essage" not in str(e):
                    raise
                extra.pop("replyTo")
                m = await self.appel("sendMessage", channelId=chan, **r, **extra)
        finally:
            if dossier:
                shutil.rmtree(dossier, ignore_errors=True)
        self.echo("message_create", self.message(m))
        return m

    async def _autocollant(self, chan, d):
        t = self.ids.texte(d["sticker_ids"][0])
        s = next((x for s in self.lien.servers.values() for x in s["stickers"] if x["id"] == t), None)
        if not s:
            raise refus("Cet autocollant n'existe pas ici.", 400, 10060)
        r = await self.appel("sendSticker", channelId=chan, stickerId=t, fromServerId=s["serverId"])
        m = r if isinstance(r, dict) and r.get("createdAt") else (await self.appel("listMessages", channelId=chan, limit=1))["messages"][-1]
        self.echo("message_create", self.message(m))
        return m

    async def _sondage(self, chan, d, fichiers, act):
        p = d["poll"]
        if d.get("content") or d.get("embeds"):  # le sondage de Declined n'a pas de texte autour
            await self.envoyer(chan, {k: v for k, v in d.items() if k != "poll"}, fichiers)
        rep = [" ".join(x for x in ((a["poll_media"].get("emoji") or {}).get("name"), a["poll_media"].get("text")) if x)[:55] for a in p["answers"]]
        m = await self.appel("sendPoll", channelId=chan, question=p["question"]["text"], options=rep, multi=bool(p.get("allow_multiselect")), durationHours=max(1, min(336, int(p.get("duration") or 24))))
        if act:
            await self.appel("respond", interactionId=act, answer={"type": "done", "messageId": m["id"]})
        self.echo("message_create", self.message(m))
        return m

    async def modifier(self, chan, mid, d, fichiers):
        """Discord ne change que ce qui est donné ; Declined remplace tout : le reste est repris."""
        avant = await self.trouver(chan, mid)
        if avant["authorId"] != self.mon_id:
            raise refus("Un bot ne modifie que ses messages.", 403, 50005)
        riche, vieux = avant.get("rich") or {}, avant.get("attachments", [])
        # `attachments` : les pièces gardées. Absent, toutes le sont.
        voulus = None if d.get("attachments") is None else {self.pieces.get(str(a["id"])) for a in d["attachments"]}
        r, dossier = await self.brouillon(d, fichiers, chan, deja=[a["name"] for a in vieux])
        corps = {"content": "" if riche.get("fallback") else avant.get("content") or "", "embeds": riche.get("embeds", []), "components": riche.get("components", []), **r}
        neufs = corps.pop("filePaths", [])
        montres = set(re.findall(r"attachment://([^\"]+)", json.dumps([corps["embeds"], corps["components"]], ensure_ascii=False))) - {Path(x).name for x in neufs}

        def garde(a):
            """Montrée par un encart : oui. Image jointe par le pont, qui ne sert plus : non. Sinon, au choix du bot."""
            if a["name"] in montres:
                return True
            return not re.fullmatch(r"image-[0-9a-f]{12}\.\w+", a["name"]) and (voulus is None or a["id"] in voulus)
        gardes = [a for a in vieux if garde(a)]
        try:
            if neufs or len(gardes) < len(vieux):
                # Declined remplace tous les fichiers à la fois : ceux qui restent sont relus, puis rejoints.
                dossier = dossier or tempfile.mkdtemp(dir=self.tmp)
                tous = []
                for n, a in enumerate(gardes):
                    f = Path(dossier, f"garde-{n}", nom_propre(a["name"]))
                    f.parent.mkdir()
                    await self.appel("saveAttachment", attachmentId=a["id"], path=str(f))
                    tous.append(str(f))
                corps["filePaths"] = tous + neufs
            m = await self.appel("editMessage", channelId=chan, messageId=mid, **{k: v for k, v in corps.items() if k not in ("silent", "mentionEveryone")})
        finally:
            if dossier:
                shutil.rmtree(dossier, ignore_errors=True)
        self.echo("message_update", self.message(m))
        return m

    # ------------------------------------------------------------ évènements

    async def ev_message(self, m):
        await self.connaitre(m["authorId"])
        for u in set(re.findall(rf"<@!?({HEX}{{64}})>", m.get("content") or "")):
            await self.connaitre(u)
        chan = m["channelId"]
        if chan[0] == "d":
            await self._prive(chan, m["authorId"])
        c = self.salon_brut(chan)
        if c and c.get("forum"):  # premier message d'un sujet : il attend son fil
            f = next((t for t in await self.lien.call("listThreads", channelId=chan) if t["rootMessageId"] == m["id"]), None)
            if not f:
                self.attente_forum[m["id"]] = m
                return
            if f["id"] not in self.fils:
                await self.ev_threadUpdate(f)
            chan = f["id"]
        self.etat.parse_message_create(self.message(m, chan))

    async def _prive(self, chan, uid):
        """Conversation privée, connue de discord.py avant son premier message."""
        if self.mp.get(chan) != uid and uid != self.mon_id:
            self.mp[chan] = uid
            await self.lien.store.set("pont:mp", self.mp)
        if self.mp.get(chan) and not self.etat._get_private_channel(self.ids.entier(chan)):
            await self.connaitre(self.mp[chan])
            self.etat.add_dm_channel(self.salon_prive(chan))

    def salon_prive(self, chan):
        return {"id": str(self.ids.entier(chan)), "type": 1, "last_message_id": None, "flags": 0, "recipients": [self.personne(self.mp[chan])] if chan in self.mp else []}

    async def ev_messageUpdate(self, m):
        await self.connaitre(m["authorId"])
        self.etat.parse_message_update(self.message(m))

    async def ev_messageDelete(self, d):
        mid, chan = d["messageId"], d["channelId"]
        if mid in self.groupes:
            return self.groupes.discard(mid)
        i = self.ids.messages.get(mid)
        if i is None:
            return
        sid = self.serveur_de(chan)
        self.etat.parse_message_delete({"id": str(i), "channel_id": str(self.ids.entier(chan)), **({"guild_id": str(self.ids.entier(sid))} if sid else {})})
        if sid:
            self._bientot(sid)

    def _reaction(self, d, uid=None):
        uid = uid or d["userId"]
        sid = self.serveur_de(d["channelId"])
        r = {"user_id": str(self.ids.entier(uid)), "channel_id": str(self.ids.entier(d["channelId"])), "message_id": str(self.ids.entier(d["messageId"], maintenant())), "emoji": self.emoji_lu(d["emoji"]), "burst": False, "type": 0, "burst_colors": []}
        if sid:
            r["guild_id"] = str(self.ids.entier(sid))
            if self.membre_brut(sid, uid):
                r["member"] = self.membre(sid, uid)
        return r

    async def ev_reactionAdd(self, d):
        await self.connaitre(d["userId"])
        self.etat.parse_message_reaction_add(self._reaction(d))

    async def ev_reactionRemove(self, d):
        self.etat.parse_message_reaction_remove(self._reaction(d))

    def _vote(self, d):
        sid = self.serveur_de(d["channelId"])
        return {"user_id": str(self.ids.entier(d["userId"])), "channel_id": str(self.ids.entier(d["channelId"])), "message_id": str(self.ids.entier(d["messageId"], maintenant())), "answer_id": d["choice"] + 1, **({"guild_id": str(self.ids.entier(sid))} if sid else {})}

    async def ev_pollVoteAdd(self, d):
        await self.connaitre(d["userId"])
        self.etat.parse_message_poll_vote_add(self._vote(d))

    async def ev_pollVoteRemove(self, d):
        self.etat.parse_message_poll_vote_remove(self._vote(d))

    async def ev_memberJoin(self, d):
        # Ses clés, donc son nom, arrivent un peu après lui : le reste n'attend pas.
        self.lancer(self._arrivee(d["serverId"], d["member"]))
        self._bientot(d["serverId"])

    async def _arrivee(self, sid, m):
        for _ in range(40):
            if await self.connaitre(m["userId"]):
                break
            await asyncio.sleep(0.25)
        if self.membre_brut(sid, m["userId"]):
            self.etat.parse_guild_member_add({**self.membre(sid, m["userId"]), "guild_id": str(self.ids.entier(sid))})

    async def ev_memberLeave(self, d):
        sid, uid = d["serverId"], d["userId"]
        await self._journal(sid)  # un bannissement s'annonce avant le départ
        for chan, v in self.vocal.items():
            if uid in v and self.serveur_de(chan) == sid:
                self.etat.parse_voice_state_update(self.etat_vocal(chan, v.pop(uid), sorti=True))
                break
        self.etat.parse_guild_member_remove({"guild_id": str(self.ids.entier(sid)), "user": self.personne(uid)})

    async def ev_memberUpdate(self, d):
        sid, m = d["serverId"], d["member"]
        self._diff(m["userId"], d.get("before"), m)
        self.etat.parse_guild_member_update({**self.membre(sid, m["userId"], m), "guild_id": str(self.ids.entier(sid))})
        self._bientot(sid)

    async def ev_userUpdate(self, d):
        uid = d["userId"]
        avant = self.gens.get(uid)
        g = await self.connaitre(uid, frais=True)
        if not g:
            return
        change = not avant or any(avant.get(k) != g.get(k) for k in ("displayName", "username", "avatar"))
        for s in self.lien.servers.values():
            if self.membre_brut(s["id"], uid):
                guilde = self.etat._get_guild(self.ids.entier(s["id"]))
                if change and guilde and guilde.get_member(self.ids.entier(uid)):
                    self.etat.parse_guild_member_update({**self.membre(s["id"], uid), "guild_id": str(guilde.id)})
                if self.etat._intents.presences:
                    self.etat.parse_presence_update(self.presence(uid, s["id"]))

    def _diff(self, cible, avant, apres):
        """Gardé pour le journal des actions, qui dit quoi mais pas en détail."""
        self.diffs.setdefault(cible, deque(maxlen=20)).append((avant, apres))

    async def ev_channelCreate(self, d):
        self.ids.entier(d["channel"]["id"], maintenant())
        self.etat.parse_channel_create(self.salon(d["channel"]))
        self._bientot(d["serverId"])

    async def ev_channelUpdate(self, d):
        self._diff(d["channel"]["id"], d.get("before"), d["channel"])
        self.etat.parse_channel_update(self.salon(d["channel"]))
        self._bientot(d["serverId"])

    async def ev_channelDelete(self, d):
        self._diff(d["channel"]["id"], d["channel"], None)
        self.etat.parse_channel_delete(self.salon(d["channel"]))
        self._bientot(d["serverId"])

    async def ev_roleCreate(self, d):
        self.ids.entier(d["role"]["id"], maintenant())
        self.etat.parse_guild_role_create({"guild_id": str(self.ids.entier(d["serverId"])), "role": self.role(d["serverId"], d["role"])})
        self._bientot(d["serverId"])

    async def ev_roleUpdate(self, d):
        self._diff(d["role"]["id"], d.get("before"), d["role"])
        self.etat.parse_guild_role_update({"guild_id": str(self.ids.entier(d["serverId"])), "role": self.role(d["serverId"], d["role"])})
        self._bientot(d["serverId"])

    async def ev_roleDelete(self, d):
        self._diff(d["role"]["id"], d["role"], None)
        self.etat.parse_guild_role_delete({"guild_id": str(self.ids.entier(d["serverId"])), "role_id": str(self.ids.entier(d["role"]["id"]))})
        self._bientot(d["serverId"])

    async def ev_serverJoin(self, s):
        self.etat.parse_guild_create(await self.serveur(s, await self.lien.call("getVoiceStates")))
        await self._journal(s["id"], premier=True)

    async def ev_serverLeave(self, d):
        self.etat.parse_guild_delete({"id": str(self.ids.entier(d["serverId"]))})

    async def ev_serverUpdate(self, s):
        i = self.ids.entier(s["id"])
        g = self.etat._get_guild(i)
        if not g:
            return
        neuf = self._guilde(s)
        if (g.name, g.description, g.owner_id, g._icon, g._banner) != (neuf["name"], neuf["description"], int(neuf["owner_id"]), neuf["icon"], neuf["banner"]):
            self.etat.parse_guild_update(neuf)
        if {(e.id, e.name) for e in g.emojis} != {(int(e["id"]), e["name"]) for e in neuf["emojis"]}:
            self.etat.parse_guild_emojis_update({"guild_id": str(i), "emojis": neuf["emojis"]})
        if {(e.id, e.name) for e in g.stickers} != {(int(e["id"]), e["name"]) for e in neuf["stickers"]}:
            self.etat.parse_guild_stickers_update({"guild_id": str(i), "stickers": neuf["stickers"]})
        cats = {self.ids.entier(c["id"], maintenant()): c for c in s["categories"]}
        connues = {c.id: c for c in g.categories}
        for n, c in cats.items():
            if n not in connues:
                self.etat.parse_channel_create(self.categorie(s["id"], c))
            elif (connues[n].name, connues[n].position) != (c["name"], c["position"]):
                self.etat.parse_channel_update(self.categorie(s["id"], c))
        for n, c in connues.items():
            if n not in cats:
                self.etat.parse_channel_delete({"id": str(n), "type": 4, "guild_id": str(i), "name": c.name, "position": c.position, "permission_overwrites": []})
        self._bientot(s["id"])

    async def ev_eventCreate(self, d):
        await self.connaitre(d["event"]["byUserId"])
        self.etat.parse_guild_scheduled_event_create(self.rendez_vous(d["serverId"], d["event"]))

    async def ev_eventUpdate(self, d):
        self.etat.parse_guild_scheduled_event_update(self.rendez_vous(d["serverId"], d["event"]))

    async def ev_eventDelete(self, d):
        self.etat.parse_guild_scheduled_event_delete(self.rendez_vous(d["serverId"], d["event"], 4))

    def _present(self, d):
        return {"guild_id": str(self.ids.entier(d["serverId"])), "guild_scheduled_event_id": str(self.ids.entier(d["eventId"])), "user_id": str(self.ids.entier(d["userId"]))}

    async def ev_eventJoin(self, d):
        await self.connaitre(d["userId"])
        self.etat.parse_guild_scheduled_event_user_add(self._present(d))

    async def ev_eventQuit(self, d):
        self.etat.parse_guild_scheduled_event_user_remove(self._present(d))

    async def ev_threadUpdate(self, t):
        avant = self.fils.get(t["id"])
        d = self.fil(t)
        sid = self.serveur_de(t["parentChannelId"])
        if not sid:
            return
        g = self.etat._get_guild(self.ids.entier(sid))
        if not avant or g and not g.get_thread(int(d["id"])) and not t["archived"]:
            await self.connaitre(t["ownerId"])
            self.etat.parse_thread_create({**d, "newly_created": maintenant() - t["createdAt"] < 60_000 and not avant})
        elif (avant["name"], avant["archived"]) != (t["name"], t["archived"]):
            self.etat.parse_thread_update(d)
        if (m := self.attente_forum.pop(t.get("rootMessageId"), None)):
            self.etat.parse_message_create(self.message(m, t["id"]))

    async def ev_threadDelete(self, d):
        t = self.fils.get(d["threadId"])
        sid = self.serveur_de(d["channelId"])
        if t and sid:
            self.etat.parse_thread_delete({"id": self.fil(t)["id"], "guild_id": str(self.ids.entier(sid)), "parent_id": str(self.ids.entier(d["channelId"])), "type": 11})
        self.fils.pop(d["threadId"], None)

    async def ev_typing(self, d):
        sid = self.serveur_de(d["channelId"])
        r = {"channel_id": str(self.ids.entier(d["channelId"])), "user_id": str(self.ids.entier(d["userId"])), "timestamp": int(time.time())}
        self.etat.parse_typing_start({**r, "guild_id": str(self.ids.entier(sid)), "member": self.membre(sid, d["userId"])} if sid else r)

    async def ev_voiceJoin(self, d):
        uid, chan = d["userId"], d["channelId"]
        for autre, v in self.vocal.items():
            if autre != chan and self.serveur_de(autre) == self.serveur_de(chan):
                v.pop(uid, None)
        self.vocal.setdefault(chan, {})[uid] = d["state"]
        await self.connaitre(uid)
        if self.serveur_de(chan):
            self.etat.parse_voice_state_update(self.etat_vocal(chan, d["state"]))

    ev_voiceUpdate = ev_voiceJoin

    async def ev_voiceLeave(self, d):
        e = self.vocal.get(d["channelId"], {}).pop(d["userId"], None)
        if e and self.serveur_de(d["channelId"]):  # absent : déjà passé dans un autre salon
            self.etat.parse_voice_state_update(self.etat_vocal(d["channelId"], e, sorti=True))

    async def ev_audioEnd(self, d):
        for v in list(self.etat.voice_clients):
            if isinstance(v, Vocal) and v.texte == d["channelId"]:
                v._fin_de(d["id"], d["finished"])

    async def ev_error(self, d):
        log.warning("declined-bot : %s", d["message"])

    # ------------------------------------------------------------ journal des actions

    def _bientot(self, sid):
        """Le journal est relu juste après un changement : l'entrée suit l'évènement, comme sur Discord."""
        if sid not in self._audit_prevu:
            self._audit_prevu.add(sid)

            async def lire():
                await asyncio.sleep(0.15)
                self._audit_prevu.discard(sid)
                await self._journal(sid)
            self.lancer(lire())

    async def _journal(self, sid, premier=False):
        s = self.lien.servers.get(sid)
        if not s or "VIEW_AUDIT_LOG" not in s["myPermissions"]:
            return
        v = self.verrous.setdefault("journal:" + sid, asyncio.Lock())
        async with v:
            try:
                page = (await self.lien.call("listAuditLog", serverId=sid, limit=100 if premier else 50))["entries"]
            except DeclinedError:
                return
            vus = self.journal.setdefault(sid, OrderedDict())
            neufs = [e for e in reversed(page) if e["id"] not in vus]
            for e in neufs:
                vus[e["id"]] = None
            while len(vus) > 1000:
                vus.popitem(last=False)
            if premier:
                return
            for e in neufs:
                await self.connaitre(e["userId"])
                if e["action"] in ("member_ban", "member_unban"):
                    await self.connaitre(e["targetId"])
                    getattr(self.etat, "parse_guild_ban_add" if e["action"] == "member_ban" else "parse_guild_ban_remove")({"guild_id": str(self.ids.entier(sid)), "user": self.personne(e["targetId"])})
                if (x := self.action(sid, e)):
                    self.etat.parse_guild_audit_log_entry_create({**x, "guild_id": str(self.ids.entier(sid))})

    def action(self, sid, e):
        """Une ligne du journal. None : Discord n'en a pas l'équivalent."""
        genre = GENRES_ACTION.get(e["action"]) or (28 if e["action"] == "member_add" and self.est_bot(e.get("targetId")) else None)
        if not genre:
            return None
        cible = e.get("targetId")
        details = dict(x.split(" : ", 1) for x in e.get("details", []) if " : " in x)
        changes, options = [], None
        file = self.diffs.get(cible)
        avant, apres = file.popleft() if file and e["action"].split("_")[-1] in ("update", "delete", "roles", "nickname", "timeout", "end") else (None, None)
        a, b = avant or {}, apres or {}

        def dit(cle, x, y):
            if x != y:
                changes.append({"key": cle, **({"old_value": x} if x is not None else {}), **({"new_value": y} if y is not None else {})})
        noms = {r["id"]: r["name"] for r in (self.lien.servers.get(sid) or {}).get("roles", [])}
        if genre == 25:
            for cle, l in (("$add", set(b.get("roleIds", [])) - set(a.get("roleIds", []))), ("$remove", set(a.get("roleIds", [])) - set(b.get("roleIds", [])))):
                if l:
                    changes.append({"key": cle, "new_value": [{"id": str(self.ids.entier(r)), "name": noms.get(r, "rôle")} for r in l]})
        elif genre == 24:
            dit("nick", a.get("nickname"), b.get("nickname"))
            f = lambda m: iso(m["timeoutUntil"]) if m.get("timeoutUntil") else None
            dit("communication_disabled_until", f(a), f(b))
        elif genre in (30, 31, 32):
            p = lambda r: str(vers_bits(r["permissions"])) if r else None
            if genre == 30:
                dit("name", None, e.get("targetName"))
            for cle, k in (("name", "name"), ("hoist", "hoist"), ("mentionable", "mentionable")):
                dit(cle, a.get(k), b.get(k)) if avant else None
            if avant:
                dit("permissions", p(avant), p(apres))
        elif genre in (10, 11, 12):
            if avant:
                for cle, k in (("name", "name"), ("topic", "topic"), ("rate_limit_per_user", "slowmodeSeconds"), ("user_limit", "userLimit")):
                    dit(cle, a.get(k), b.get(k))
            else:
                dit("name", e.get("targetName") if genre == 12 else None, e.get("targetName") if genre == 10 else None)
        elif e["action"] == "owner_transfer":
            changes, cible = [{"key": "owner_id", "old_value": str(self.ids.entier(e["userId"])), "new_value": str(self.ids.entier(cible))}], sid
        elif genre == 72:
            c = next((c for c in (self.lien.servers.get(sid) or {}).get("channels", []) if c["name"] == details.get("Salon", "").lstrip("#")), None)
            n = next((m[1] for x in e.get("details", []) if (m := re.match(r"(\d+) messages", x))), "1")
            options = {"channel_id": str(self.ids.entier(c["id"])) if c else str(self.ids.entier(sid)), "count": n}
        elif genre in (60, 61, 90):
            dit("name", None, e.get("targetName"))
        d = {"id": str(self.ids.entier(e["id"], e["at"])), "action_type": genre, "user_id": str(self.ids.entier(e["userId"])), "target_id": str(self.ids.entier(cible)) if cible else str(self.ids.entier(sid)), "changes": changes, "reason": details.get("Raison")}
        return {**d, "options": options} if options else d

    # ------------------------------------------------------------ interactions

    async def ev_interaction(self, d):
        uid, chan, sid = d["userId"], d["channelId"], d.get("serverId")
        await self.connaitre(uid)
        if not sid:
            await self._prive(chan, uid)
        e = Echange(d, self.ids.entier("i" + d["id"], maintenant()))
        jeton = f"pont.{d['id']}"
        self.echanges[jeton] = e
        INTERACTIONS[jeton] = self
        brut = self.salon_brut(chan)
        salon = self.salon(brut) if brut else self.fil(self.fils[chan]) if chan in self.fils else self.salon_prive(chan)
        x = {"id": str(e.entier), "application_id": str(self.ids.entier(self.mon_id)), "token": jeton, "version": 1, "channel": salon, "channel_id": salon["id"], "locale": "fr", "entitlements": [], "authorizing_integration_owners": {}, "context": 0 if sid else 1, "attachment_size_limit": LIMITE_FICHIER, "app_permissions": str(vers_bits((brut or self.lien.servers.get(sid) or {"myPermissions": ["SEND_MESSAGES", "ATTACH_FILES", "ADD_REACTIONS", "READ_HISTORY", "VIEW_CHANNEL"]})["myPermissions"] if chan not in self.fils else self.lien.servers[sid]["myPermissions"]))}
        if sid:
            x.update(guild_id=str(self.ids.entier(sid)), guild_locale="fr", member={**self.membre(sid, uid), "permissions": str(vers_bits(d["permissions"]))})
        else:
            x["user"] = self.personne(uid)
        vus = {"users": {}, "members": {}, "roles": {}, "channels": {}, "attachments": {}, "messages": {}}
        genre = d["type"]
        if genre in ("command", "autocomplete"):
            x["type"] = 2 if genre == "command" else 4
            await self._commande(d, x, vus)
        elif genre == "component":
            x["type"] = 3
            e.source = (chan, d["messageId"], d.get("ephemeral", False))
            m = self.prives.get(d["messageId"]) or await self.trouver(chan, d["messageId"])
            x["message"] = self.message(m, prive=e.source[2])
            t = _type_de(x["message"]["components"], d["componentId"]) or 2
            x["data"] = {"custom_id": d["componentId"], "component_type": t}
            if t != 2:
                x["data"].update({"values": d["values"]} if t == 3 else {"values": [await self._choix(v, sid, vus) for v in d["values"]], "resolved": vus})
        else:
            x["type"] = 5
            form = self.formulaires.pop((d["formId"], uid), {"components": [], "source": None})
            e.source = form["source"]
            if e.source:
                try:
                    x["message"] = self.message(self.prives.get(e.source[1]) or await self.trouver(e.source[0], e.source[1]), prive=e.source[2])
                except discord.NotFound:
                    pass
            for a in d.get("attachments", []):
                vus["attachments"][self.piece(a, chan, maintenant())["id"]] = self.piece(a, chan, maintenant())
            x["data"] = {"custom_id": d["formId"], "components": [await self._champ_lu(c, d["values"], sid, vus, d) for c in form["components"]], "resolved": vus}
        self.lancer(self._delai(jeton, e))
        self.etat.parse_interaction_create(x)

    async def _delai(self, jeton, e):
        """Sans réponse, la personne attendrait pour rien."""
        await asyncio.sleep(13)
        if not e.repondu:
            e.repondu = True
            try:
                await self.lien.call("respond", interactionId=e.id, answer={"type": "choices", "choices": []} if e.genre == "autocomplete" else {"type": "error", "message": "Le bot n'a pas répondu."})
            except DeclinedError:
                pass

    async def _choix(self, v, sid, vus):
        """Une personne, un rôle ou un salon choisi : son entier, et son détail à côté."""
        i = str(self.ids.entier(v))
        if len(v) == 64:
            await self.connaitre(v)
            vus["users"][i] = self.personne(v)
            if sid and self.membre_brut(sid, v):
                vus["members"][i] = {**self.membre(sid, v, avec_user=False), "permissions": str(self._droits_de(sid, v))}
        elif (s := self.lien.servers.get(sid)):
            r = next((r for r in s["roles"] if r["id"] == v), None)
            c = self.salon_brut(v)
            k = self.categorie_brute(v)
            if r:
                vus["roles"][i] = self.role(sid, r)
            elif c or k:
                vus["channels"][i] = {**(self.salon(c) if c else self.categorie(sid, k)), "permissions": str(vers_bits((c or s)["myPermissions"]))}
            elif v in self.fils:
                vus["channels"][i] = {**self.fil(self.fils[v]), "permissions": str(vers_bits(s["myPermissions"]))}
        return i

    def _droits_de(self, sid, uid):
        s, m = self.lien.servers[sid], self.membre_brut(sid, uid)
        if uid == s["ownerId"]:
            return discord.Permissions.all().value
        return vers_bits({p for r in s["roles"] if r["id"] in m["roleIds"] or r["id"] == sid for p in r["permissions"]})

    async def _commande(self, d, x, vus):
        genre = 1
        if d.get("targetId"):
            genre = 2
        elif d.get("target"):
            genre = 3
        cmd = next((c for c in self.commandes if c.get("type", 1) == genre and c["name"] == d["command"]), {"id": "0", "options": []})
        data = x["data"] = {"id": cmd["id"], "name": d["command"], "type": genre, "resolved": vus}
        sid, chan = d.get("serverId"), d["channelId"]
        if genre == 2:
            data["target_id"] = await self._choix(d["targetId"], sid, vus)
            return
        if genre == 3:
            t = d["target"]
            await self.connaitre(t["authorId"])
            try:
                m = await self.trouver(chan, t["id"])
            except discord.NotFound:  # jamais reçu : ce que la personne en a dit
                m = {"id": t["id"], "channelId": chan, "authorId": t["authorId"], "content": t["content"], "createdAt": maintenant()}
            m = self.message(m)
            vus["messages"][m["id"]] = m
            data["target_id"] = m["id"]
            return
        opts, liste = cmd.get("options") or [], data
        for etape in d.get("path") or []:
            o = next((o for o in opts if o["name"] == etape), {"type": 1, "options": []})
            liste["options"] = [{"type": o["type"], "name": etape}]
            liste, opts = liste["options"][0], o.get("options") or []
        liste["options"] = []
        for nom, v in (d.get("options") or {}).items():
            t = next((o["type"] for o in opts if o["name"] == nom), 3)
            if t in (6, 7, 8, 9):
                v = await self._choix(v, sid, vus)
            elif t == 11:
                a = next((a for a in d.get("attachments", []) if a["id"] == v), None)
                if a:
                    p = self.piece(a, chan, maintenant())
                    vus["attachments"][p["id"]] = p
                    v = p["id"]
            elif t == 3 and isinstance(v, str):
                # Un identifiant copié dans Declined devient celui que le bot connaît.
                v = str(self.ids.entier(v)) if RE_ID.match(v) and len(v) != 32 and (v in self.ids.entites or v in self.ids.messages) else self.lire_texte(v)
            liste["options"].append({"name": nom, "type": t, "value": v, **({"focused": True} if d.get("focused") == nom else {})})

    async def _champ_lu(self, c, valeurs, sid, vus, d):
        """Un champ de formulaire rempli, dans la même forme que celle où le bot l'a dessiné."""
        t = c["type"]
        if t == 1:
            return {"type": 1, "components": [await self._champ_lu(x, valeurs, sid, vus, d) for x in c["components"]]}
        if t == 18:
            return {"type": 18, "id": c.get("id", 0), "component": await self._champ_lu(c["component"], valeurs, sid, vus, d)}
        if t == 10:
            return {"type": 10, "id": c.get("id", 0)}
        v = valeurs.get(c["custom_id"])
        r = {"type": t, "id": c.get("id", 0), "custom_id": c["custom_id"]}
        if t in (4, 21, 23):
            return {**r, "value": self.lire_texte(v) if isinstance(v, str) and t == 4 else v if t != 4 else v or ""}
        if t == 19:
            ids = {a["id"]: self.piece(a, d["channelId"], maintenant())["id"] for a in d.get("attachments", [])}
            return {**r, "values": [ids[x] for x in v or [] if x in ids]}
        return {**r, "values": [await self._choix(x, sid, vus) if t in (5, 6, 7, 8) else x for x in v or []]}

    def champ(self, c):
        """Composant d'un formulaire Discord → Declined."""
        t = c["type"]
        if t == 1:  # ancienne forme : une rangée, un champ qui porte son libellé
            i = c["components"][0]
            return {"type": "label", "label": self.borne(i.get("label") or "", 45, "·"), "component": self.champ(i)}
        if t == 10:
            return {"type": "text", "content": self.borne(c["content"], 4000, "·")}
        if t == 18:
            return {"type": "label", "label": self.borne(c["label"], 45, "·"), "component": self.champ(c["component"]), **({"description": self.borne(c["description"], 100)} if c.get("description") else {})}
        r = {"id": c["custom_id"]}
        ou = lambda k, sinon: sinon if c.get(k) is None else c[k]  # noqa: E731 : discord.py écrit parfois null
        choix = lambda: [{"label": self.borne(o["label"], 100, "·"), "value": o["value"], "default": bool(o.get("default")), **({"description": self.borne(o["description"], 100)} if o.get("description") else {})} for o in c["options"]]
        if t == 4:
            return {"type": "input", **r, "multiline": c.get("style") == 2, "min": c.get("min_length") or 0, "max": min(c.get("max_length") or 4000, 4000), "required": ou("required", True), **({"value": self.lire_brut(c["value"])} if c.get("value") else {}), **({"placeholder": self.borne(c["placeholder"], 100)} if self.borne(c.get("placeholder") or "", 100) else {})}
        if t in MENUS:
            d = {"type": MENUS[t], **r, "min": (ou("min_values", 1) if ou("required", True) else 0), "max": ou("max_values", 1), **({"placeholder": self.borne(c["placeholder"], 150)} if c.get("placeholder") else {})}
            return {**d, "options": choix()} if t == 3 else {**d, "values": [x for v in c.get("default_values") or [] if (x := self.ids.texte(v["id"]))]}
        if t == 19:
            return {"type": "upload", **r, "max": min(ou("max_values", 1), 10), "required": ou("required", True)}
        if t == 21:
            return {"type": "radio", **r, "options": choix(), "required": ou("required", True)}
        if t == 22:
            return {"type": "checkboxes", **r, "options": choix(), "min": ou("min_values", 0 if not ou("required", True) else 1), "max": ou("max_values", len(c["options"]))}
        if t == 23:
            return {"type": "checkbox", **r, "checked": bool(c.get("default"))}
        raise refus(f"Ce champ (type {t}) n'existe pas dans un formulaire Declined.", 400, 50035)

    def lire_brut(self, s):
        return net(self.ecrire_texte(s))

    async def webhook(self, methode, chemin, corps, fichiers):
        """Réponses et suivis d'interactions, que discord.py envoie comme des webhooks."""
        m = re.match(r"^/(?:interactions/\d+|webhooks/\d+)/([^/]+)(?:/(callback|messages/(@original|\d+)))?$", chemin)
        e = m and self.echanges.get(unquote(m[1]))
        if not e:
            raise refus("Cette interaction a expiré (15 minutes).", 404, 10062)
        if m[2] == "callback":
            return await self._repondre(e, corps, fichiers)
        if not m[2]:  # suite
            prive = bool(int(corps.get("flags") or 0) & 64)
            if e.attente in ("public", "prive"):  # la première suite prend la place de « réfléchit… »
                prive, e.attente = e.attente == "prive", None
                msg, e.origine = await self._ecrire(e, corps, fichiers, prive)
                return msg
            return (await self._ecrire(e, corps, fichiers, prive))[0]
        cible = e.origine or e.source if m[3] == "@original" else self._cible(e, int(m[3]))
        if m[3] == "@original" and e.attente in ("public", "prive"):
            if methode == "DELETE":
                e.attente = None
                return await self.appel("respond", interactionId=e.id, answer={"type": "done"})
            if methode == "GET":
                raise refus("Le bot n'a encore rien répondu.", 404, 10008)
            prive, e.attente = e.attente == "prive", None
            msg, e.origine = await self._ecrire(e, corps, fichiers, prive)
            return msg
        if not cible:
            raise refus("Aucune réponse à modifier.", 404, 10008)
        chan, mid, prive = cible
        if methode == "GET":
            return self.message(self.prives[mid] if prive else await self.trouver(chan, mid), prive=prive)
        if methode == "DELETE":
            if prive:
                self.prives.pop(mid, None)
                return await self.appel("respond", interactionId=e.id, answer={"type": "delete", "id": mid})
            return await self.appel("deleteMessage", channelId=chan, messageId=mid)
        if prive:
            return (await self._ecrire(e, corps, fichiers, True, mid))[0]
        return self.message(await self.modifier(chan, mid, corps, fichiers))

    def _cible(self, e, i):
        t = self.ids.texte(i, "m")
        return (e.chan, t, t in self.prives) if t else None

    async def _ecrire(self, e, d, fichiers, prive, mid=None):
        """Rend (message pour discord.py, (salon, message, privé))."""
        e.repondu = True
        if not prive:
            m = await self.envoyer(e.chan, d, fichiers, act=e.id)
            return self.message(m), (e.chan, m["id"], False)
        avant = self.prives.get(mid) if mid else None
        riche = (avant or {}).get("rich") or {}
        noms = [a["name"] for a in (avant or {}).get("attachments", [])]
        r, dossier = await self.brouillon(d, fichiers, e.chan, deja=noms)
        corps = {"content": (avant or {}).get("content", ""), "embeds": riche.get("embeds", []), "components": riche.get("components", []), **{k: v for k, v in r.items() if k not in ("silent", "mentionEveryone")}}
        chemins = corps.pop("filePaths", None)
        try:
            if not (corps["content"].strip() or corps["embeds"] or corps["components"] or chemins or noms):
                raise refus("Un message ne peut pas être vide.", 400, 50006)
            if noms and not chemins and not (corps["content"].strip() or corps["embeds"] or corps["components"]):
                corps["content"] = "\u2063"
            nid = await self.appel("respond", interactionId=e.id, answer={"type": "message", **corps, **({"id": mid} if mid else {})}, **({"filePaths": chemins} if chemins else {}))
        finally:
            if dossier:
                shutil.rmtree(dossier, ignore_errors=True)
        joints = [{"id": hashlib.blake2b(p.encode(), digest_size=16).hexdigest(), "name": Path(p).name, "size": 0, "mime": "application/octet-stream"} for p in chemins or []] or (avant or {}).get("attachments", [])
        m = {"id": nid, "channelId": e.chan, "authorId": self.mon_id, "content": corps["content"], "createdAt": (avant or {}).get("createdAt") or maintenant(), "editedAt": maintenant() if mid else None, "attachments": joints, "rich": {"embeds": corps["embeds"], "components": corps["components"]}}
        self.prives[nid] = m
        while len(self.prives) > 1000:
            self.prives.popitem(last=False)
        return self.message(m, prive=True), (e.chan, nid, True)

    async def _repondre(self, e, corps, fichiers):
        if e.repondu:
            raise refus("Cette interaction a déjà reçu sa réponse.", 400, 40060)
        genre, d = corps["type"], corps.get("data") or {}
        e.repondu = True
        rep = {"interaction": {"id": str(e.entier), "type": 2}, "resource": {"type": genre}}
        dire = lambda **a: self.appel("respond", interactionId=e.id, answer=a)
        try:
            if genre == 4:
                msg, e.origine = await self._ecrire(e, d, fichiers, bool(int(d.get("flags") or 0) & 64))
                rep["resource"]["message"] = msg
            elif genre == 5:
                e.attente = "prive" if int(d.get("flags") or 0) & 64 else "public"
                await dire(type="wait")
                rep["interaction"].update(response_message_loading=True, response_message_ephemeral=e.attente == "prive")
            elif genre == 6:
                await dire(type="done")
            elif genre == 7:
                if not e.source:
                    raise refus("Aucun message à changer.", 400, 50035)
                chan, mid, prive = e.source
                if prive:
                    msg, _ = await self._ecrire(e, d, fichiers, True, mid)
                else:
                    msg = self.message(await self.modifier(chan, mid, d, fichiers))
                    await dire(type="done")
                rep["resource"]["message"] = msg
            elif genre == 8:
                await dire(type="choices", choices=[{"name": net(c["name"])[:100] or "·", "value": c["value"]} for c in d.get("choices", [])[:25]])
            elif genre == 9:
                f = {"id": d["custom_id"], "title": self.borne(d["title"], 45, "Formulaire"), "components": [self.champ(c) for c in d["components"]]}
                self.formulaires[(d["custom_id"], e.user)] = {"components": d["components"], "source": e.source}
                while len(self.formulaires) > 500:
                    self.formulaires.pop(next(iter(self.formulaires)))
                await dire(type="form", form=f)
            else:
                raise refus(f"Cette réponse (type {genre}) n'existe pas sur Declined.", 400, 50035)
        except Exception:  # la personne apprendra que le bot n'a pas répondu
            e.repondu = False
            raise
        if e.origine:
            rep["interaction"].update(response_message_id=str(self.ids.entier(e.origine[1])), response_message_ephemeral=e.origine[2])
        return rep

    # ------------------------------------------------------------ requêtes

    async def frais(self, sid):
        """L'état du serveur maintenant, et non celui du dernier évènement."""
        for s in await self.appel("listServers"):
            if s["id"] == sid:
                return s
        raise refus("Serveur inconnu.", 404, 10004)

    def verrou(self, cle):
        return self.verrous.setdefault(cle, asyncio.Lock())


INTERACTIONS = {}
_reglages = None


def nom_propre(n):
    n = re.sub(r'[\x00-\x1f<>:"/\\|?*]', "_", net(n)).strip(". ") or "fichier"
    return n if len(n) <= 150 else n[:100] + n[-50:]


def ecrire_flux(src, chemin):
    with open(chemin, "wb") as f:
        shutil.copyfileobj(src, f)


def _type_de(comps, custom_id):
    for c in comps:
        if c.get("custom_id") == custom_id:
            return c["type"]
        r = _type_de(c.get("components") or [], custom_id) or _type_de([c["accessory"]] if c.get("accessory") else [], custom_id)
        if r:
            return r
    return None


async def telecharger(url, limite=8 << 20):
    """Une image d'Internet, pour la joindre à un encart. Jamais une adresse du réseau local : le texte peut venir de n'importe qui."""
    for _ in range(4):
        u = urlsplit(url)
        if u.scheme not in ("http", "https") or not u.hostname:
            raise ValueError("adresse refusée")
        port = u.port or (443 if u.scheme == "https" else 80)
        infos = await asyncio.get_running_loop().getaddrinfo(u.hostname, port, type=socket.SOCK_STREAM)
        ips = [i[4][0] for i in infos]
        if not ips or not all(ipaddress.ip_address(i.split("%")[0]).is_global for i in ips):
            raise ValueError("adresse locale refusée")

        class Fige(aiohttp.abc.AbstractResolver):
            async def resolve(self, host, port=0, family=socket.AF_INET):
                return [{"hostname": host, "host": i, "port": port, "family": socket.AF_INET6 if ":" in i else socket.AF_INET, "proto": 0, "flags": 0} for i in ips]

            async def close(self):
                pass
        async with aiohttp.ClientSession(connector=aiohttp.TCPConnector(resolver=Fige()), timeout=aiohttp.ClientTimeout(total=10)) as s:
            async with s.get(url, allow_redirects=False) as r:
                if r.status in (301, 302, 303, 307, 308) and r.headers.get("Location"):
                    url = str(r.url.join(aiohttp.client.URL(r.headers["Location"])))
                    continue
                if r.status != 200:
                    raise ValueError(f"réponse {r.status}")
                b = bytearray()
                async for bloc in r.content.iter_chunked(1 << 16):
                    b += bloc
                    if len(b) > limite:
                        raise ValueError("image trop lourde")
                return bytes(b)
    raise ValueError("trop de redirections")


# ---------------------------------------------------------------- requêtes : personnes, messages


@route("GET", "/users/@me")
async def _(p, d):
    return p.personne(p.mon_id)


@route("PATCH", "/users/@me")
async def _(p, d):
    r = {}
    if d.corps.get("username"):
        r["displayName"] = d.corps["username"]
    f = None
    if d.corps.get("avatar"):
        f = _image_donnee(p, d.corps["avatar"])
        r["avatarPath"] = str(f)
    try:
        await p.appel("setProfile", **r)
    finally:
        if f:
            f.unlink(missing_ok=True)
    p.moi = await p.appel("getMe")
    p.gens[p.mon_id] = {**p.moi, "bot": True}
    return p.personne(p.mon_id)


def _image_donnee(p, data):
    """« data:image/png;base64,… » → un fichier provisoire."""
    b = base64.b64decode(data.split(",", 1)[1])
    f = Path(p.tmp, f"envoi-{time.monotonic_ns()}.{mime_image(b) or 'bin'}")
    f.write_bytes(b)
    return f


@route("GET", "/users/@me/guilds")
async def _(p, d):
    return [{**p._guilde(s), "owner": False, "permissions": str(vers_bits(s["myPermissions"]))} for s in p.lien.servers.values()]


@route("DELETE", "/users/@me/guilds/{guild_id}")
async def _(p, d, g):
    await p.appel("leaveServer", serverId=p.chan(g))


@route("POST", "/users/@me/channels")
async def _(p, d):
    u = p.ids.texte(d.corps["recipient_id"])
    if not u:
        raise refus("Cette personne est inconnue du bot.", 404, 10013)
    try:
        c = await p.appel("openDm", userId=u)
    except discord.HTTPException as e:
        raise refus(e.text, 403, 50007) from e
    await p._prive(c["id"], u)
    return p.salon_prive(c["id"])


@route("GET", "/users/{user_id}")
async def _(p, d, u):
    t = p.ids.texte(u)
    if not t or t[1:].isdigit() or not await p.connaitre(t):
        raise refus("Personne inconnue du bot.", 404, 10013)
    return p.personne(t)


@route("GET", "/oauth2/applications/@me")
@route("GET", "/applications/@me")
async def _(p, d):
    return p._application()


@route("POST", "/channels/{channel_id}/messages")
async def _(p, d, c):
    chan = p.chan(c)
    if (s := p.salon_brut(chan)) and s.get("forum"):
        raise refus("On n'écrit pas dans un forum : crée un sujet.", 400, 50008)
    return p.message(await p.envoyer(chan, d.corps, d.fichiers))


@route("GET", "/channels/{channel_id}/messages")
async def _(p, d, c):
    """Seulement ce que le bot a reçu. Du plus récent au plus ancien."""
    chan, limite = p.chan(c), min(int(d.params.get("limit") or 50), 100)
    f = p.fils.get(chan)
    racine = f and f.get("rootMessageId")
    borne = next(((k, int(d.params[k])) for k in ("before", "after", "around") if d.params.get(k)), None)
    q = {"limit": 200 if borne else limite}
    if borne and borne[0] == "before" and (t := p.ids.texte(borne[1], "m")):
        q.update(before=t, limit=limite)
    if borne and borne[0] == "after" and (t := p.ids.texte(borne[1], "m")):
        q.update(after=t, limit=limite)
    try:
        page = await p.appel("listMessages", channelId=chan, **q)
    except discord.NotFound:  # le repère vient d'être supprimé
        q = {"limit": 200}
        page = await p.appel("listMessages", channelId=chan, **q)
    l = page["messages"]
    if borne and q["limit"] == 200:  # une date plutôt qu'un message : on cherche page par page
        while page["hasMoreBefore"] and l and p.ids.entier(l[0]["id"], l[0]["createdAt"]) > borne[1] and len(l) < 5000:
            page = await p.appel("listMessages", channelId=chan, before=l[0]["id"], limit=200)
            l = page["messages"] + l
        i = lambda m: p.ids.entier(m["id"], m["createdAt"])
        if borne[0] == "before":
            l = [m for m in l if i(m) < borne[1]][-limite:]
        elif borne[0] == "after":
            l = [m for m in l if i(m) > borne[1]][:limite]
        else:
            n = next((n for n, m in enumerate(l) if i(m) >= borne[1]), len(l))
            l = l[max(0, n - limite // 2):n + limite // 2 + 1]
    for m in l:
        await p.connaitre(m["authorId"])
    r = [p.message(m) for m in reversed(l)]
    if racine and len(l) < limite and (not borne or borne[0] != "after"):  # le message dont part le fil
        try:
            r.append(p.message(await p.trouver(f["parentChannelId"], racine), chan))
        except discord.NotFound:
            pass
    return r


@route("GET", "/channels/{channel_id}/messages/pins")
async def _(p, d, c):
    chan = p.chan(c)
    l = await p.appel("listPins", channelId=chan)
    for m in l:
        await p.connaitre(m["authorId"])
    return {"items": [{"pinned_at": iso(m["createdAt"]), "message": p.message(m)} for m in l], "has_more": False}


@route("PUT", "/channels/{channel_id}/messages/pins/{message_id}")
@route("DELETE", "/channels/{channel_id}/messages/pins/{message_id}")
async def _(p, d, c, m):
    chan, mid = await p.ref(c, m)
    await p.appel("pinMessage" if d.methode == "PUT" else "unpinMessage", channelId=chan, messageId=mid)
    sid = p.serveur_de(chan)
    p.echo("channel_pins_update", {"channel_id": c, "last_pin_timestamp": iso(maintenant()), **({"guild_id": str(p.ids.entier(sid))} if sid else {})})


@route("POST", "/channels/{channel_id}/messages/bulk-delete")
async def _(p, d, c):
    chan = p.chan(c)
    refs = [((await p.ref(c, i))[1], i) for i in d.corps["messages"]]
    p.groupes |= {t for t, _ in refs}
    try:
        await p.appel("deleteMessages", channelId=chan, messageIds=[t for t, _ in refs])
    except discord.HTTPException:
        p.groupes -= {t for t, _ in refs}
        raise
    sid = p.serveur_de(chan)
    p.echo("message_delete_bulk", {"ids": [str(i) for _, i in refs], "channel_id": c, **({"guild_id": str(p.ids.entier(sid))} if sid else {})})


@route("GET", "/channels/{channel_id}/messages/{message_id}")
async def _(p, d, c, m):
    chan, mid = await p.ref(c, m)
    x = await p.trouver(chan, mid)
    await p.connaitre(x["authorId"])
    return p.message(x, p.chan(c))


@route("PATCH", "/channels/{channel_id}/messages/{message_id}")
async def _(p, d, c, m):
    chan, mid = await p.ref(c, m)
    return p.message(await p.modifier(chan, mid, d.corps or {}, d.fichiers), p.chan(c))


@route("DELETE", "/channels/{channel_id}/messages/{message_id}")
async def _(p, d, c, m):
    chan, mid = await p.ref(c, m)
    await p.appel("deleteMessage", channelId=chan, messageId=mid)


@route("POST", "/channels/{channel_id}/typing")
async def _(p, d, c):
    await p.appel("typing", channelId=p.chan(c))


@route("PUT", "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me")
@route("DELETE", "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me")
async def _(p, d, c, m, emoji):
    chan, mid = await p.ref(c, m)
    e = p.emoji_ecrit(emoji)
    mettre = d.methode == "PUT"
    await p.appel("addReaction" if mettre else "removeReaction", channelId=chan, messageId=mid, emoji=e)
    p.echo("message_reaction_add" if mettre else "message_reaction_remove", p._reaction({"channelId": chan, "messageId": mid, "emoji": e}, p.mon_id))


@route("GET", "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}")
async def _(p, d, c, m, emoji):
    x = await p.trouver(*await p.ref(c, m))
    e = p.emoji_ecrit(emoji)
    l = next((r["userIds"] for r in x["reactions"] if (r["emoji"].get("customId") or r["emoji"].get("unicode") or r["emoji"]["name"]) == (e.get("customId") or e["unicode"])), [])
    for u in l:
        await p.connaitre(u)
    l = sorted((p.personne(u) for u in l), key=lambda u: int(u["id"]))
    return [u for u in l if int(u["id"]) > int(d.params.get("after") or 0)][:int(d.params.get("limit") or 25)]


@route("DELETE", "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/{user_id}")
async def _(p, d, c, m, emoji, u):
    chan, mid = await p.ref(c, m)
    await p.appel("removeReaction", channelId=chan, messageId=mid, emoji=p.emoji_ecrit(emoji), userId=p.ids.texte(u) or "?")


@route("DELETE", "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}")
async def _(p, d, c, m, emoji):
    chan, mid = await p.ref(c, m)
    await p.appel("clearReactions", channelId=chan, messageId=mid, emoji=p.emoji_ecrit(emoji))


@route("DELETE", "/channels/{channel_id}/messages/{message_id}/reactions")
async def _(p, d, c, m):
    chan, mid = await p.ref(c, m)
    await p.appel("clearReactions", channelId=chan, messageId=mid)


@route("GET", "/channels/{channel_id}/polls/{message_id}/answers/{answer_id}")
async def _(p, d, c, m, n):
    x = await p.trouver(*await p.ref(c, m))
    o = (x.get("poll") or {"options": []})["options"]
    l = o[int(n) - 1]["voterIds"] if 0 < int(n) <= len(o) else []
    for u in l:
        await p.connaitre(u)
    return {"users": [p.personne(u) for u in l]}


@route("POST", "/channels/{channel_id}/polls/{message_id}/expire")
async def _(p, d, c, m):
    chan, mid = await p.ref(c, m)
    await p.appel("closePoll", channelId=chan, messageId=mid)
    x = p.message(await p.trouver(chan, mid))
    p.echo("message_update", x)
    return x


# ---------------------------------------------------------------- requêtes : salons et fils


@route("GET", "/channels/{channel_id}")
async def _(p, d, c):
    t = p.chan(c)
    if t[0] == "d":
        return p.salon_prive(t)
    if t in p.fils:
        return p.fil(p.fils[t])
    if (k := p.categorie_brute(t)):
        return p.categorie(k["serverId"], k)
    if not (b := p.salon_brut(t)):
        raise refus("Salon inconnu.", 404, 10003)
    return p.salon(b)


@route("GET", "/guilds/{guild_id}/channels")
async def _(p, d, g):
    s = await p.frais(p.chan(g))
    return [p.categorie(s["id"], c) for c in s["categories"]] + [p.salon(c) for c in s["channels"]]


def _exceptions(p, s, l, strict=True):
    """Exceptions Discord → Declined. Un bot n'accorde et ne refuse que des droits qu'il a lui-même."""
    mes, r = set(s["myPermissions"]), []
    connus = {x["id"] for x in s["roles"]} | {m["userId"] for m in s["members"]}
    for o in l or []:
        t = p.ids.texte(o["id"])
        if t not in connus:
            continue
        a, n = vers_droits(o.get("allow") or 0), vers_droits(o.get("deny") or 0)
        if strict and (manque := [x for x in n if x not in mes]):
            raise refus(f"Pour retirer ce droit à quelqu'un, le bot doit l'avoir : {', '.join(manque)}.")
        if (trop := [x for x in a if x not in mes]):
            _dire_une_fois(f"Droits non accordés dans un salon, car le bot ne les a pas : {', '.join(trop)}.")
        a = [x for x in a if x in mes]
        if a or n:
            r.append({"targetId": t, "targetKind": "role" if o["type"] in (0, "role") else "member", "allow": a, "deny": n})
    # Un bot Declined n'est jamais administrateur : un salon fermé à tous le serait aussi pour lui.
    moi = next((m for m in s["members"] if m["userId"] == p.mon_id), {"roleIds": []})
    ferme = any(o["targetId"] == s["id"] and "VIEW_CHANNEL" in o["deny"] for o in r)
    ouvert = any("VIEW_CHANNEL" in o["allow"] and o["targetId"] in (p.mon_id, *moi["roleIds"]) for o in r)
    if ferme and not ouvert:
        r = [o for o in r if o["targetId"] != p.mon_id] + [{"targetId": p.mon_id, "targetKind": "member", "deny": [], "allow": [x for x in ("VIEW_CHANNEL", "SEND_MESSAGES", "READ_HISTORY", "ATTACH_FILES", "MANAGE_MESSAGES", "MANAGE_CHANNELS", "CONNECT") if x in mes]}]
    return r


@route("POST", "/guilds/{guild_id}/channels")
async def _(p, d, g):
    sid, k = p.chan(g), d.corps
    s = await p.frais(sid)
    genre = GENRES_SALON.get(k.get("type", 0))
    if not genre or k.get("type") == 13:
        raise absent("créer ce genre de salon.")
    if genre == "category":
        c = await p.appel("createCategory", serverId=sid, name=k["name"])
        p.ids.entier(c["id"], maintenant())
        if k.get("permission_overwrites"):
            p.categories[c["id"]] = _exceptions(p, s, k["permission_overwrites"])
            await p.lien.store.set("pont:categories", p.categories)
        if k.get("position") is not None:
            await p.appel("moveCategory", categoryId=c["id"], position=k["position"])
        return p.categorie(sid, c)
    cat = p.ids.texte(k["parent_id"]) if k.get("parent_id") else None
    exc = _exceptions(p, s, k["permission_overwrites"]) if k.get("permission_overwrites") else p.categories.get(cat, [])
    prive = any(o["targetId"] == sid and "VIEW_CHANNEL" in o["deny"] for o in exc)
    c = await p.appel("createChannel", serverId=sid, name=k["name"], kind="voice" if genre == "voice" else "text", categoryId=cat, private=prive, **({"forum": True, "tags": [{"name": t["name"][:20]} for t in k.get("available_tags") or []]} if genre == "forum" else {}))
    p.ids.entier(c["id"], maintenant())
    r = {a: k[b] for a, b in (("topic", "topic"), ("slowmodeSeconds", "rate_limit_per_user"), ("userLimit", "user_limit")) if k.get(b)}
    if exc:
        r["overwrites"] = exc
    try:
        if r:
            c = await p.appel("updateChannel", channelId=c["id"], **r)
        if k.get("position") is not None:
            await p.appel("moveChannel", channelId=c["id"], categoryId=cat, position=k["position"])
    except discord.HTTPException:
        await p.lien.call("deleteChannel", channelId=c["id"])  # pas de salon à moitié réglé, encore moins mal fermé
        raise
    return p.salon(c)


@route("PATCH", "/channels/{channel_id}")
async def _(p, d, c):
    t, k = p.chan(c), d.corps
    if t in p.fils:
        return await _modifier_fil(p, t, k)
    if (cat := p.categorie_brute(t)):
        if k.get("name"):
            await p.appel("updateCategory", categoryId=t, name=k["name"])
        if k.get("position") is not None:
            await p.appel("moveCategory", categoryId=t, position=k["position"])
        if k.get("permission_overwrites") is not None:
            await _exceptions_categorie(p, t, _exceptions(p, await p.frais(cat["serverId"]), k["permission_overwrites"]))
        return p.categorie(cat["serverId"], {**cat, "name": k.get("name") or cat["name"]})
    b = p.salon_brut(t)
    if not b:
        raise refus("Salon inconnu.", 404, 10003)
    r = {a: k[x] for a, x in (("name", "name"), ("slowmodeSeconds", "rate_limit_per_user"), ("userLimit", "user_limit")) if k.get(x) is not None}
    if "topic" in k:
        r["topic"] = k["topic"] or ""
    if k.get("permission_overwrites") is not None:
        r["overwrites"] = _exceptions(p, await p.frais(b["serverId"]), k["permission_overwrites"])
    if k.get("available_tags") is not None and b.get("forum"):
        r["tags"] = [{"name": x["name"][:20]} for x in k["available_tags"]]
    if not r and "position" not in k and "parent_id" not in k:
        raise absent(f"changer {', '.join(k) or 'rien'} d'un salon.")
    n = await p.appel("updateChannel", channelId=t, **r) if r else b
    if "position" in k or "parent_id" in k:
        cible = (p.ids.texte(k["parent_id"]) if k["parent_id"] else None) if "parent_id" in k else b.get("categoryId")
        await p.appel("moveChannel", channelId=t, categoryId=cible, position=k["position"] if k.get("position") is not None else 9999)
        n = {**n, "categoryId": cible}
    return p.salon(n)


@route("DELETE", "/channels/{channel_id}")
async def _(p, d, c):
    t = p.chan(c)
    if t[0] == "d":
        return p.salon_prive(t)
    if t in p.fils:
        x = p.fil(p.fils[t])
        await p.appel("deleteThread", threadId=t)
        return x
    k = p.categorie_brute(t)
    x = p.categorie(k["serverId"], k) if k else p.salon(p.salon_brut(t)) if p.salon_brut(t) else None
    await p.appel("deleteCategory" if k else "deleteChannel", **{"categoryId" if k else "channelId": t})
    return x


@route("PATCH", "/guilds/{guild_id}/channels")
async def _(p, d, g):
    for x in sorted(d.corps, key=lambda x: x.get("position") or 0):
        t = p.chan(x["id"])
        if p.categorie_brute(t):
            await p.appel("moveCategory", categoryId=t, position=x.get("position") or 0)
        elif (b := p.salon_brut(t)):
            await p.appel("moveChannel", channelId=t, categoryId=(p.ids.texte(x["parent_id"]) if x["parent_id"] else None) if "parent_id" in x else b.get("categoryId"), position=x.get("position") or 0)


async def _exceptions_categorie(p, cat, neuf):
    """Declined n'a pas d'exceptions de catégorie : le pont les garde, et les pose sur les salons qui les suivaient."""
    cle = lambda l: sorted(json.dumps(o, sort_keys=True) for o in l)
    avant = cle(p.categories.get(cat, []))
    p.categories[cat] = neuf
    await p.lien.store.set("pont:categories", p.categories)
    for c in [c for s in p.lien.servers.values() for c in s["channels"] if c.get("categoryId") == cat and cle(c["overwrites"]) == avant]:
        await p.appel("updateChannel", channelId=c["id"], overwrites=neuf)


@route("PUT", "/channels/{channel_id}/permissions/{target}")
@route("DELETE", "/channels/{channel_id}/permissions/{target}")
async def _(p, d, c, cible):
    t, qui = p.chan(c), p.chan(cible)
    sid = p.serveur_de(t)
    async with p.verrou("salon:" + t):
        s = await p.frais(sid)
        cat = p.categorie_brute(t)
        l = p.categories.get(t, []) if cat else next((x["overwrites"] for x in s["channels"] if x["id"] == t), [])
        l = [o for o in l if o["targetId"] != qui]
        # L'exception du bot lui-même peut venir d'ici : elle est reprise telle quelle.
        neuf = _exceptions(p, s, [{"id": cible, **d.corps}]) if d.methode == "PUT" else []
        neuf = [o for o in neuf if o["targetId"] == qui or not any(x["targetId"] in (p.mon_id, *(p.membre_brut(sid, p.mon_id) or {"roleIds": []})["roleIds"]) and "VIEW_CHANNEL" in x["allow"] for x in l)]
        if cat:
            await _exceptions_categorie(p, t, l + neuf)
            p.echo("channel_update", p.categorie(sid, cat))
        else:
            await p.appel("updateChannel", channelId=t, overwrites=l + neuf)


async def _modifier_fil(p, t, k):
    r = {a: k[a] for a in ("name", "archived") if k.get(a) is not None}
    if k.get("locked") and not k.get("archived"):
        raise absent("verrouiller un fil sans l'archiver.")
    if not r:
        raise absent(f"changer {', '.join(k) or 'rien'} d'un fil.")
    return p.fil(await p.appel("updateThread", threadId=t, name=r.get("name"), archived=r.get("archived")))


async def _nouveau_fil(p, t):
    p.fils.pop(t["id"], None)
    x = p.fil(t)
    p.echo("thread_create", {**x, "newly_created": True})
    return x


@route("POST", "/channels/{channel_id}/messages/{message_id}/threads")
async def _(p, d, c, m):
    chan, mid = await p.ref(c, m)
    return await _nouveau_fil(p, await p.appel("createThread", channelId=chan, messageId=mid, name=d.corps["name"]))


@route("POST", "/channels/{channel_id}/threads")
async def _(p, d, c):
    chan, k = p.chan(c), d.corps
    b = p.salon_brut(chan)
    if not (b and b.get("forum")):
        if k.get("type") == 12:
            raise absent("créer un fil privé : tout le salon le verrait.")
        return await _nouveau_fil(p, await p.appel("createThread", channelId=chan, messageId=None, name=k["name"]))
    msg = k.get("message") or {}
    r, dossier = await p.brouillon({"content": msg.get("content") or ""}, d.fichiers, chan)
    riche = msg.get("embeds") or msg.get("components")
    etiquettes = {str(p._etiquette(chan, t["id"])): t["id"] for t in b["forumTags"]}
    try:
        tid = await p.appel("createForumPost", channelId=chan, title=k["name"], content=r["content"] or ("…" if riche else ""), filePaths=r.get("filePaths", []), tags=[etiquettes[str(t)] for t in k.get("applied_tags") or [] if str(t) in etiquettes])
    finally:
        if dossier:
            shutil.rmtree(dossier, ignore_errors=True)
    t = next(t for t in await p.appel("listThreads", channelId=chan) if t["id"] == tid)
    if riche:  # le premier message d'un sujet n'a pas d'encart à sa création : il est complété aussitôt
        await p.modifier(chan, t["rootMessageId"], {"content": msg.get("content") or "", "embeds": msg.get("embeds") or [], "components": msg.get("components") or []}, [])
    x = await _nouveau_fil(p, t)
    return {**x, "message": p.message(await p.trouver(chan, t["rootMessageId"]), tid)}


@route("PUT", "/channels/{channel_id}/thread-members/@me")
@route("DELETE", "/channels/{channel_id}/thread-members/@me")
@route("PUT", "/channels/{channel_id}/thread-members/{user_id}")
async def _(p, d, c, u=None):
    """Tout le salon suit déjà ses fils : rien à faire."""


@route("GET", "/channels/{channel_id}/thread-members")
async def _(p, d, c):
    t = p.fils.get(p.chan(c)) or {"memberIds": [], "createdAt": maintenant()}
    return [{"id": c, "user_id": str(p.ids.entier(u)), "join_timestamp": iso(t["createdAt"]), "flags": 0} for u in t["memberIds"]]


@route("GET", "/guilds/{guild_id}/threads/active")
async def _(p, d, g):
    s = p.lien.servers[p.chan(g)]
    l = [t for c in s["channels"] if c["kind"] == "text" for t in await p.appel("listThreads", channelId=c["id"]) if not t["archived"]]
    return {"threads": [p.fil(t) for t in l], "members": [], "has_more": False}


@route("GET", "/channels/{channel_id}/threads/archived/public")
async def _(p, d, c):
    return {"threads": [p.fil(t) for t in await p.appel("listThreads", channelId=p.chan(c)) if t["archived"]], "members": [], "has_more": False}


# ---------------------------------------------------------------- requêtes : membres, rôles, serveur


def _membre(p, g, u):
    sid, uid = p.chan(g), p.ids.texte(u)
    if not uid or not p.membre_brut(sid, uid):
        raise refus("Cette personne n'est pas membre de ce serveur.", 404, 10007)
    return sid, uid


@route("GET", "/guilds/{guild_id}/members")
async def _(p, d, g):
    s = p.lien.servers[p.chan(g)]
    l = sorted((p.membre(s["id"], m["userId"], m) for m in s["members"]), key=lambda m: int(m["user"]["id"]))
    return [m for m in l if int(m["user"]["id"]) > int(d.params.get("after") or 0)][:int(d.params.get("limit") or 1)]


@route("GET", "/guilds/{guild_id}/members/{member_id}")
async def _(p, d, g, u):
    sid, uid = _membre(p, g, u)
    await p.connaitre(uid)
    return p.membre(sid, uid)


async def _roles_de(p, sid, uid, changer):
    async with p.verrou(f"roles:{sid}:{uid}"):
        m = next((m for m in (await p.frais(sid))["members"] if m["userId"] == uid), None)
        if not m:
            raise refus("Cette personne n'est pas membre de ce serveur.", 404, 10007)
        l = [r for r in changer(m["roleIds"]) if r != sid]
        if set(l) != set(m["roleIds"]):
            await p.appel("setMemberRoles", serverId=sid, userId=uid, roleIds=l)
        return {**m, "roleIds": l}


@route("PATCH", "/guilds/{guild_id}/members/@me")
async def _(p, d, g):
    if "nick" in d.corps:
        await p.appel("setNickname", serverId=p.chan(g), userId=p.mon_id, nickname=d.corps["nick"] or None)
    if set(d.corps) - {"nick"}:
        raise absent("un avatar, une bannière ou une bio propres à un serveur, pour un bot.")
    return {**p.membre(p.chan(g), p.mon_id), "nick": d.corps.get("nick")}


@route("PATCH", "/guilds/{guild_id}/members/{user_id}")
async def _(p, d, g, u):
    sid, uid = _membre(p, g, u)
    k, m = d.corps, dict(p.membre_brut(sid, uid))
    if "nick" in k:
        await p.appel("setNickname", serverId=sid, userId=uid, nickname=k["nick"] or None)
        m["nickname"] = k["nick"] or None
    if k.get("roles") is not None:
        m = await _roles_de(p, sid, uid, lambda _: [p.chan(r) for r in k["roles"]])
    if "communication_disabled_until" in k:
        fin = k["communication_disabled_until"]
        await p.appel("timeoutMember", serverId=sid, userId=uid, seconds=max(1, min(28 * 86400, round(millis(fin) / 1000 - time.time()))) if fin else None)
        m["timeoutUntil"] = millis(fin) if fin else None
    ou = next((c for c, v in p.vocal.items() if uid in v and p.serveur_de(c) == sid), None)
    if ("mute" in k or "deaf" in k or "channel_id" in k) and not ou:
        raise refus("Cette personne n'est pas dans un salon vocal, ou le vocal n'est pas permis au bot.", 400, 40032)
    if "mute" in k:
        await p.appel("muteMember", channelId=ou, userId=uid, muted=bool(k["mute"]))
    if k.get("deaf"):
        raise absent("rendre quelqu'un sourd en vocal.")
    if "channel_id" in k:
        if k["channel_id"]:
            await p.appel("moveMember", channelId=ou, userId=uid, toChannelId=p.chan(k["channel_id"]))
        else:
            await p.appel("disconnectMember", channelId=ou, userId=uid)
    return p.membre(sid, uid, m)


@route("PUT", "/guilds/{guild_id}/members/{user_id}/roles/{role_id}")
@route("DELETE", "/guilds/{guild_id}/members/{user_id}/roles/{role_id}")
async def _(p, d, g, u, r):
    sid, uid = _membre(p, g, u)
    role = p.ids.texte(r)
    if not any(x["id"] == role for x in (p.lien.servers[sid]["roles"])) and not any(x["id"] == role for x in (await p.frais(sid))["roles"]):
        raise refus("Rôle inconnu.", 404, 10011)
    await _roles_de(p, sid, uid, lambda l: [*l, role] if d.methode == "PUT" and role not in l else l if d.methode == "PUT" else [x for x in l if x != role])


@route("DELETE", "/guilds/{guild_id}/members/{user_id}")
async def _(p, d, g, u):
    sid, uid = _membre(p, g, u)
    await p.appel("kickMember", serverId=sid, userId=uid, reason=d.raison)


async def _bannir(p, sid, uid, secondes, raison):
    await p.appel("banMember", serverId=sid, userId=uid, reason=raison, deleteMessagesSeconds=int(secondes or 0))


@route("PUT", "/guilds/{guild_id}/bans/{user_id}")
async def _(p, d, g, u):
    uid = p.ids.texte(u)
    if not uid or len(uid) != 64:
        raise refus("Personne inconnue du bot : on ne bannit que quelqu'un qu'il a déjà croisé.", 404, 10013)
    k = d.corps or d.params
    await _bannir(p, p.chan(g), uid, k.get("delete_message_seconds"), d.raison)


@route("POST", "/guilds/{guild_id}/bulk-ban")
async def _(p, d, g):
    """Un par un : Declined s'arrête à cinq en dix minutes, le reste est rendu comme non banni."""
    faits, rates = [], []
    for u in d.corps["user_ids"]:
        uid = p.ids.texte(u)
        try:
            await _bannir(p, p.chan(g), uid or "", d.corps.get("delete_message_seconds"), d.raison)
            faits.append(str(u))
        except discord.HTTPException as e:
            dernier = e
            rates.append(str(u))
    if not faits and rates:
        raise dernier
    return {"banned_users": faits, "failed_users": rates}


@route("DELETE", "/guilds/{guild_id}/bans/{user_id}")
async def _(p, d, g, u):
    await p.appel("unbanMember", serverId=p.chan(g), userId=p.ids.texte(u) or "")


async def _bans(p, g):
    l = await p.appel("listBans", serverId=p.chan(g))
    for b in l:
        await p.connaitre(b["userId"])
    return [{"reason": b["reason"] or None, "user": p.personne(b["userId"])} for b in l]


@route("GET", "/guilds/{guild_id}/bans")
async def _(p, d, g):
    l = sorted(await _bans(p, g), key=lambda b: int(b["user"]["id"]))
    if d.params.get("before"):
        l = [b for b in l if int(b["user"]["id"]) < int(d.params["before"])]
    return [b for b in l if int(b["user"]["id"]) > int(d.params.get("after") or 0)][:int(d.params.get("limit") or 1000)]


@route("GET", "/guilds/{guild_id}/bans/{user_id}")
async def _(p, d, g, u):
    b = next((b for b in await _bans(p, g) if b["user"]["id"] == u), None)
    if not b:
        raise refus("Cette personne n'est pas bannie.", 404, 10026)
    return b


@route("GET", "/guilds/{guild_id}/roles")
async def _(p, d, g):
    s = await p.frais(p.chan(g))
    return [p.role(s["id"], r) for r in s["roles"]]


@route("GET", "/guilds/{guild_id}/roles/member-counts")
async def _(p, d, g):
    s = p.lien.servers[p.chan(g)]
    return {str(p.ids.entier(r["id"])): sum(r["id"] in m["roleIds"] for m in s["members"]) for r in s["roles"] if r["id"] != s["id"]}


def _reglages_role(k):
    r = {a: k[a] for a in ("name", "hoist", "mentionable") if k.get(a) is not None}
    c = (k.get("colors") or {}).get("primary_color") if k.get("colors") else k.get("color")
    if c is not None:
        r["color"] = f"#{int(c):06x}" if c else None
    if k.get("permissions") is not None:
        r["permissions"] = vers_droits(k["permissions"])
    return r


@route("POST", "/guilds/{guild_id}/roles")
async def _(p, d, g):
    sid = p.chan(g)
    r = await p.appel("createRole", serverId=sid, name=d.corps.get("name") or "nouveau rôle")
    p.ids.entier(r["id"], maintenant())
    try:
        return p.role(sid, await p.appel("updateRole", serverId=sid, roleId=r["id"], **{"permissions": [], **_reglages_role(d.corps)}))
    except discord.HTTPException:
        await p.lien.call("deleteRole", serverId=sid, roleId=r["id"])
        raise


@route("PATCH", "/guilds/{guild_id}/roles/{role_id}")
async def _(p, d, g, r):
    sid = p.chan(g)
    k = _reglages_role(d.corps)
    if not k:
        raise absent(f"changer {', '.join(d.corps) or 'rien'} d'un rôle.")
    return p.role(sid, await p.appel("updateRole", serverId=sid, roleId=p.chan(r), **k))


@route("DELETE", "/guilds/{guild_id}/roles/{role_id}")
async def _(p, d, g, r):
    await p.appel("deleteRole", serverId=p.chan(g), roleId=p.chan(r))


@route("PATCH", "/guilds/{guild_id}/roles")
async def _(p, d, g):
    s = await p.frais(p.chan(g))
    pos = {p.chan(x["id"]): x["position"] for x in d.corps}
    l = sorted((r for r in s["roles"] if r["id"] != s["id"]), key=lambda r: (-pos.get(r["id"], r["position"]), r["id"] not in pos, -r["position"]))
    await p.appel("reorderRoles", serverId=s["id"], roleIds=[r["id"] for r in l])
    s = await p.frais(s["id"])
    return [p.role(s["id"], r) for r in s["roles"]]


@route("GET", "/guilds/{guild_id}")
async def _(p, d, g):
    s = p.lien.servers.get(p.ids.texte(g))
    if not s:
        raise refus("Serveur inconnu.", 404, 10004)
    return {**p._guilde(s), "approximate_member_count": len(s["members"]), "approximate_presence_count": sum((p.gens.get(m["userId"]) or {}).get("status") in ("online", "idle", "dnd") for m in s["members"])}


@route("PATCH", "/guilds/{guild_id}")
async def _(p, d, g):
    raise refus("Un bot Declined ne change pas les réglages du serveur lui-même.")


@route("GET", "/guilds/{guild_id}/invites")
@route("GET", "/channels/{channel_id}/invites")
@route("POST", "/channels/{channel_id}/invites")
async def _(p, d, g):
    raise refus("Un bot Declined ne voit ni ne crée d'invitations.")


@route("GET", "/invites/{code}")
async def _(p, d, code):
    raise refus("Invitation inconnue.", 404, 10006)


@route("POST", "/channels/{channel_id}/webhooks")
@route("GET", "/channels/{channel_id}/webhooks")
@route("GET", "/guilds/{guild_id}/webhooks")
async def _(p, d, g):
    raise refus("Un bot Declined ne gère pas les webhooks.")


@route("GET", "/guilds/{guild_id}/audit-logs")
async def _(p, d, g):
    sid, q = p.chan(g), d.params
    r = {"limit": min(int(q.get("limit") or 50), 100)}
    genre = int(q["action_type"]) if q.get("action_type") else None
    if q.get("user_id"):
        r["userId"] = p.ids.texte(q["user_id"]) or "?"
    l = (await p.appel("listAuditLog", serverId=sid, **{**r, "limit": 100}))["entries"]
    gens, sortie = set(), []
    for e in l:
        i = p.ids.entier(e["id"], e["at"])
        if q.get("before") and i >= int(q["before"]) or q.get("after") and i <= int(q["after"]):
            continue
        garde, p.diffs = p.diffs, {}  # une lecture ne consomme pas les détails des évènements
        x = p.action(sid, e)
        p.diffs = garde
        if x and (genre is None or x["action_type"] == genre):
            sortie.append(x)
            gens |= {e["userId"]} | ({e["targetId"]} if len(e.get("targetId") or "") == 64 else set())
    for u in gens:
        await p.connaitre(u)
    return {"audit_log_entries": sortie[:r["limit"]], "users": [p.personne(u) for u in gens], "webhooks": [], "integrations": [], "threads": [], "application_commands": [], "auto_moderation_rules": [], "guild_scheduled_events": []}


# ---------------------------------------------------------------- requêtes : évènements programmés


async def _rendez_vous(p, g, i):
    sid, t = p.chan(g), p.ids.texte(i)
    e = next((e for e in (await p.frais(sid)).get("events", []) if e["id"] == t), None)
    if not e:
        raise refus("Évènement inconnu.", 404, 10070)
    return sid, e


def _reglages_evenement(p, k, e=None):
    """Declined reçoit l'évènement entier : ce qui n'est pas donné est repris de l'ancien."""
    if k.get("image"):
        _dire_une_fois("Image d'évènement laissée de côté : Declined n'en a pas.")
    e = e or {}
    r = {"name": k.get("name") or e.get("name"), "text": (k["description"] or "") if "description" in k else e.get("text") or "", "startsAt": millis(k["scheduled_start_time"]) if k.get("scheduled_start_time") else e.get("startsAt"), "endsAt": (millis(k["scheduled_end_time"]) if k["scheduled_end_time"] else None) if "scheduled_end_time" in k else e.get("endsAt"), "channelId": (p.chan(k["channel_id"]) if k["channel_id"] else None) if "channel_id" in k else e.get("channelId"), "place": (k["entity_metadata"] or {}).get("location") or "" if "entity_metadata" in k else e.get("place") or ""}
    return r


@route("GET", "/guilds/{guild_id}/scheduled-events")
async def _(p, d, g):
    sid = p.chan(g)
    return [p.rendez_vous(sid, e) for e in (await p.frais(sid)).get("events", [])]


@route("POST", "/guilds/{guild_id}/scheduled-events")
async def _(p, d, g):
    sid = p.chan(g)
    return p.rendez_vous(sid, await p.appel("createEvent", serverId=sid, **_reglages_evenement(p, d.corps)))


@route("GET", "/guilds/{guild_id}/scheduled-events/{event_id}")
async def _(p, d, g, i):
    return p.rendez_vous(*await _rendez_vous(p, g, i))


@route("PATCH", "/guilds/{guild_id}/scheduled-events/{event_id}")
async def _(p, d, g, i):
    sid, e = await _rendez_vous(p, g, i)
    if (etat := d.corps.get("status")) == 4:  # annulé
        await p.appel("deleteEvent", serverId=sid, eventId=e["id"])
        return p.rendez_vous(sid, e, 4)
    if etat and set(d.corps) == {"status"}:
        raise absent("démarrer ou finir un évènement à la main : son heure en décide.")
    return p.rendez_vous(sid, await p.appel("updateEvent", serverId=sid, eventId=e["id"], **_reglages_evenement(p, d.corps, e)))


@route("DELETE", "/guilds/{guild_id}/scheduled-events/{event_id}")
async def _(p, d, g, i):
    sid, e = await _rendez_vous(p, g, i)
    await p.appel("deleteEvent", serverId=sid, eventId=e["id"])


@route("GET", "/guilds/{guild_id}/scheduled-events/{event_id}/users")
async def _(p, d, g, i):
    sid, e = await _rendez_vous(p, g, i)
    l = sorted(({"guild_scheduled_event_id": i, "user": p.personne(u), **({"member": p.membre(sid, u)} if p.membre_brut(sid, u) else {})} for u in e["goingIds"]), key=lambda x: int(x["user"]["id"]))
    q = d.params
    l = [x for x in l if int(x["user"]["id"]) > int(q.get("after") or 0) and (not q.get("before") or int(x["user"]["id"]) < int(q["before"]))]
    return l[:int(q.get("limit") or 100)]


# ---------------------------------------------------------------- requêtes : emojis, autocollants, sons


@route("GET", "/guilds/{guild_id}/emojis")
async def _(p, d, g):
    return [p.emoji_serveur(e) for e in p.lien.servers[p.chan(g)]["emojis"]]


@route("GET", "/guilds/{guild_id}/emojis/{emoji_id}")
async def _(p, d, g, e):
    x = next((x for x in p.lien.servers[p.chan(g)]["emojis"] if x["id"] == p.ids.texte(e)), None)
    if not x:
        raise refus("Emoji inconnu.", 404, 10014)
    return p.emoji_serveur(x)


@route("POST", "/guilds/{guild_id}/emojis")
async def _(p, d, g):
    f = _image_donnee(p, d.corps["image"])
    try:
        return p.emoji_serveur(await p.appel("addEmoji", serverId=p.chan(g), name=d.corps["name"], path=str(f)))
    finally:
        f.unlink(missing_ok=True)


@route("PATCH", "/guilds/{guild_id}/emojis/{emoji_id}")
async def _(p, d, g, e):
    sid, t = p.chan(g), p.chan(e)
    if d.corps.get("name"):
        await p.appel("renameEmoji", serverId=sid, emojiId=t, name=d.corps["name"])
    x = next(x for x in (await p.frais(sid))["emojis"] if x["id"] == t)
    return p.emoji_serveur(x)


@route("DELETE", "/guilds/{guild_id}/emojis/{emoji_id}")
@route("DELETE", "/guilds/{guild_id}/stickers/{emoji_id}")
async def _(p, d, g, e):
    await p.appel("deleteEmoji", serverId=p.chan(g), emojiId=p.chan(e))


@route("GET", "/guilds/{guild_id}/stickers")
async def _(p, d, g):
    return [p.autocollant(e) for e in p.lien.servers[p.chan(g)]["stickers"]]


@route("POST", "/guilds/{guild_id}/stickers")
async def _(p, d, g):
    f = d.fichiers[0]
    f.reset(seek=True)
    b = f.fp.read()
    c = Path(p.tmp, f"envoi-{time.monotonic_ns()}.{mime_image(b) or 'bin'}")
    c.write_bytes(b)
    try:
        x = await p.appel("addSticker", serverId=p.chan(g), name=d.corps["name"], path=str(c))
    finally:
        c.unlink(missing_ok=True)
    if not isinstance(x, dict):
        x = (await p.frais(p.chan(g)))["stickers"][-1]
    return p.autocollant(x)


@route("GET", "/guilds/{guild_id}/soundboard-sounds")
async def _(p, d, g):
    return {"items": [{"sound_id": str(p.ids.entier(s["id"])), "name": s["name"], "volume": s["volume"] / 100, "emoji_id": None, "emoji_name": s.get("emoji"), "guild_id": g, "available": True, "user": p.personne(s["createdBy"])} for s in p.lien.servers[p.chan(g)]["sounds"]]}


# ---------------------------------------------------------------- requêtes : commandes


def _option(o):
    r = {"type": OPTIONS[o["type"]], "name": o["name"], "description": net(o.get("description") or o["name"])[:100] or o["name"]}
    if o["type"] in (1, 2):
        return {**r, "options": [_option(x) for x in o.get("options") or []]}
    r["required"] = bool(o.get("required"))
    if o.get("choices"):
        r["choices"] = [{"name": net(c["name"])[:100], "value": c["value"]} for c in o["choices"]]
    for a, b in (("min", "min_value"), ("max", "max_value"), ("minLength", "min_length"), ("maxLength", "max_length")):
        if o.get(b) is not None:
            r[a] = o[b]
    if o.get("autocomplete"):
        r["autocomplete"] = True
    if o["type"] == 7 and o.get("channel_types"):
        g = list(dict.fromkeys(GENRES_SALON[t] for t in o["channel_types"] if t in GENRES_SALON))
        if g:
            r["channelKinds"] = g
    return r


def _commande(c):
    droits = []
    if c.get("default_member_permissions") is not None:
        bits = int(c["default_member_permissions"])
        connus = vers_droits(bits)
        # « 0 » : administrateurs seulement. Un droit que Declined n'a pas demande de gérer le serveur, jamais rien.
        droits = connus + (["MANAGE_SERVER"] if bits & ~vers_bits(connus, True) else []) if bits else ["ADMINISTRATOR"]
    ou = c.get("contexts")
    r = {"kind": {1: "slash", 2: "user", 3: "message"}[c.get("type", 1)], "name": c["name"], "permissions": list(dict.fromkeys(droits)), "dm": 1 in ou if ou is not None else c.get("dm_permission", True) is not False}
    return {**r, "description": net(c.get("description") or c["name"])[:100], "options": [_option(o) for o in c.get("options") or []]} if r["kind"] == "slash" else r


async def _annoncer(p):
    """Les commandes d'un serveur et les commandes globales ne font qu'une liste sur Declined ; à nom égal, celle du serveur gagne."""
    vues = {}
    for c in sorted(p.commandes, key=lambda c: c.get("guild_id") is not None):
        vues[(c.get("type", 1), c["name"])] = c
    await p.appel("setCommands", commands=[_commande(c) for c in vues.values()])
    await p.lien.store.set("pont:commandes", p.commandes)


def _enregistree(p, c, g=None):
    i = p.ids.entier(f"commande:{c.get('type', 1)}:{c['name']}")
    return {**c, "id": str(i), "application_id": str(p.ids.entier(p.mon_id)), "version": str(i), "type": c.get("type", 1), "description": c.get("description") or "", "default_member_permissions": c.get("default_member_permissions"), **({"guild_id": str(g)} if g else {})}


async def _remplacer(p, d, g=None):
    avant = p.commandes
    p.commandes = [c for c in avant if c.get("guild_id") != g] + [_enregistree(p, c, g) for c in d.corps]
    try:
        await _annoncer(p)
    except discord.HTTPException:
        p.commandes = avant
        raise
    return [c for c in p.commandes if c.get("guild_id") == g]


@route("PUT", "/applications/{application_id}/commands")
async def _(p, d, a):
    return await _remplacer(p, d)


@route("PUT", "/applications/{application_id}/guilds/{guild_id}/commands")
async def _(p, d, a, g):
    return await _remplacer(p, d, g)


@route("GET", "/applications/{application_id}/commands")
async def _(p, d, a):
    return [c for c in p.commandes if not c.get("guild_id")]


@route("GET", "/applications/{application_id}/guilds/{guild_id}/commands")
async def _(p, d, a, g):
    return [c for c in p.commandes if c.get("guild_id") == g]


async def _une_commande(p, d, i, g=None):
    c = next((c for c in p.commandes if c["id"] == i and c.get("guild_id") == g), None)
    if not c:
        raise refus("Commande inconnue.", 404, 10063)
    if d.methode == "GET":
        return c
    p.commandes.remove(c)
    n = None
    if d.methode == "PATCH":
        n = _enregistree(p, {**c, **d.corps}, g)
        p.commandes.append(n)
    await _annoncer(p)
    return n


for _m in ("GET", "PATCH", "DELETE"):
    route(_m, "/applications/{application_id}/commands/{command_id}")(lambda p, d, a, i: _une_commande(p, d, i))
    route(_m, "/applications/{application_id}/guilds/{guild_id}/commands/{command_id}")(lambda p, d, a, g, i: _une_commande(p, d, i, g))


@route("GET", "/applications/{application_id}/guilds/{guild_id}/commands/permissions")
async def _(p, d, a, g):
    return []


# ---------------------------------------------------------------- vocal : jouer, jamais écouter


class Vocal(discord.VoiceProtocol):
    """Un salon vocal où le bot joue. La source est préparée en entier (WAV), puis confiée à declined-bot."""

    LIMITE = 3600  # secondes

    def __init__(self, client, channel):
        super().__init__(client, channel)
        self.pont, self.texte = client.http._pont, client.http._pont.ids.texte(channel.id)
        self.source, self._apres, self._joue, self._pause, self._lu = None, None, False, False, None

    @property
    def guild(self):
        return self.channel.guild

    async def on_voice_state_update(self, data):
        pass

    async def on_voice_server_update(self, data):
        pass

    async def connect(self, *, timeout=60, reconnect=True, self_deaf=False, self_mute=False):
        await self.pont.appel("joinVoice", channelId=self.texte)

    async def disconnect(self, *, force=False):
        self._fini(False)
        try:
            await self.pont.appel("leaveVoice")
        finally:
            self.cleanup()

    async def move_to(self, channel, *, timeout=30):
        await self.pont.appel("leaveVoice")
        self.channel, self.texte = channel, self.pont.ids.texte(channel.id)
        await self.pont.appel("joinVoice", channelId=self.texte)

    def is_connected(self):
        return self.guild.voice_client is self

    def is_playing(self):
        return self._joue and not self._pause

    def is_paused(self):
        return self._joue and self._pause

    @property
    def latency(self):
        return self.pont.latence

    average_latency = latency

    def play(self, source, *, after=None, **_):
        if self._joue:
            raise discord.ClientException("Un son est déjà en cours.")
        if source.is_opus():
            raise discord.ClientException("Avec le pont, donne une source PCM (FFmpegPCMAudio), pas Opus.")
        self.source, self._apres, self._joue, self._pause = source, after, True, False
        self._id, self._fins = None, {}  # morceau en cours, et fins arrivées avant de connaître son numéro
        self.pont.lancer(self._jouer())

    async def _jouer(self):
        f = Path(self.pont.tmp, f"son-{time.monotonic_ns()}.wav")
        try:
            await asyncio.to_thread(self._preparer, f)
            if self._joue:
                self._id = (await self.pont.appel("play", channelId=self.texte, path=str(f)))["id"]
                if self._id in self._fins:
                    self._fini(self._fins[self._id])
        except Exception as e:  # noqa: BLE001 : rendue à `after`, comme discord.py
            self._fini(False, e)
        finally:
            f.unlink(missing_ok=True)

    def _preparer(self, f):
        with wave.open(str(f), "wb") as w:
            w.setnchannels(2)
            w.setsampwidth(2)
            w.setframerate(48000)
            for _ in range(self.LIMITE * 50):
                if not self._joue or not (b := self.source.read()):
                    break
                w.writeframes(b)

    def _fin_de(self, id, entier):
        """La fin d'un morceau remplacé n'est pas celle du suivant."""
        if self._joue and self._id == id:
            self._fini(entier)
        elif self._joue:
            self._fins[id] = entier

    def _fini(self, entier, erreur=None):
        if not self._joue:
            return
        self._joue, source, apres = False, self.source, self._apres
        self.source = self._apres = None
        source.cleanup()
        if apres:
            try:
                apres(erreur)
            except Exception:  # noqa: BLE001
                log.exception("Erreur dans « after »")

    def _action(self, a):
        self.pont.lancer(self.pont.lien.call("audio", action=a))

    def pause(self):
        self._pause = True
        self._action("pause")

    def resume(self):
        self._pause = False
        self._action("resume")

    def stop(self):
        if self._joue:
            self._action("stop")
            self._fini(False)


# ---------------------------------------------------------------- à la place de la passerelle


class FauxSocket:
    """Ce que discord.py attend de sa connexion permanente."""

    sequence = shard_id = gateway = None
    session_id = "declined"

    def __init__(self, pont):
        self.pont = pont
        self._keep_alive = None

    @property
    def open(self):
        return not self.pont.fini.is_set()

    @property
    def latency(self):
        return self.pont.latence

    def is_ratelimited(self):
        return False

    async def close(self, code=1000):
        self.pont.fini.set()

    async def change_presence(self, *, activity=None, status=None, since=0.0):
        st = {"dnd": "dnd", "idle": "idle", "invisible": "invisible"}.get(status, "online")
        t = (activity or {}).get("state") or (activity or {}).get("name")
        try:
            await self.pont.lien.call("setStatus", status=st)
            await self.pont.lien.call("setActivity", customStatus={"text": t[:128], "emoji": None, "expiresAt": None} if t else None)
        except DeclinedError as e:
            log.warning("Statut non changé : %s", e)

    async def request_chunks(self, guild_id, query=None, *, limit, user_ids=None, presences=False, nonce=None):
        p = self.pont
        s = p.lien.servers.get(p.ids.texte(guild_id))
        l = s["members"] if s else []
        if user_ids:
            l = [m for m in l if p.ids.entier(m["userId"]) in {int(u) for u in user_ids}]
        elif query:
            l = [m for m in l if (m.get("nickname") or "").lower().startswith(query.lower()) or p.nom(m["userId"]).lower().startswith(query.lower())]
        l = l[:limit] if limit else l
        d = {"guild_id": str(guild_id), "members": [p.membre(s["id"], m["userId"], m) for m in l], "chunk_index": 0, "chunk_count": 1, "nonce": nonce, "not_found": []}
        asyncio.get_running_loop().call_soon(p.etat.parse_guild_members_chunk, d)

    async def voice_state(self, guild_id, channel_id, self_mute=False, self_deaf=False):
        p = self.pont
        if channel_id:
            await p.appel("joinVoice", channelId=p.chan(channel_id))
        else:
            await p.appel("leaveVoice")


# ---------------------------------------------------------------- installation


async def _connexion(self, token):
    """HTTPClient.static_login : ouvre le compte Declined au lieu de présenter un jeton."""
    self.token = token
    self._HTTPClient__session = aiohttp.ClientSession(cookie_jar=aiohttp.DummyCookieJar())
    self._global_over = asyncio.Event()
    self._global_over.set()
    self._pont = p = Pont(_reglages)
    try:
        await p.demarrer()
    except DeclinedError as e:
        await self._HTTPClient__session.close()
        raise discord.LoginFailure(f"Declined : {e}") from e
    return p.personne(p.mon_id)


async def _requete(self, route, *, files=None, form=None, **k):
    if form:
        champs = {f["name"]: f["value"] for f in form if "filename" not in f}
        corps = json.loads(champs["payload_json"]) if "payload_json" in champs else champs
    else:
        corps = k.get("json")
        corps = json.loads(discord.utils._to_json(corps)) if corps is not None else None
    chemin = route.url.removeprefix(d_http.Route.BASE)
    return await _servir(self._pont, route.method, chemin, corps, k.get("params"), files, k.get("reason"))


async def _servir(pont, methode, chemin, corps, params, fichiers, raison):
    d = Demande(methode, corps, params, fichiers, raison)
    for m, motif, f in ROUTES:
        if m == methode and (r := motif.match(chemin)):
            try:
                return await f(pont, d, *r.groups())
            except DeclinedError as e:
                raise _traduire(e) from e
    raise absent(f"{methode} {re.sub(r'[0-9]{15,}', '…', chemin)}")


async def _requete_webhook(self, route, session, *, payload=None, multipart=None, files=None, reason=None, auth_token=None, params=None, **_):
    if multipart:
        payload = json.loads(next(p["value"] for p in multipart if p["name"] == "payload_json"))
    elif payload is not None:
        payload = json.loads(discord.utils._to_json(payload))
    pont = INTERACTIONS.get(unquote(route.webhook_token or ""))
    if not pont:
        raise refus("Les webhooks de Discord n'existent pas ici.", 404, 10015)
    return await pont.webhook(route.method, route.url.removeprefix(d_http.Route.BASE), payload or {}, files or [])


async def _depuis_cdn(self, url):
    try:
        return await self._pont.octets(url)
    except (aiohttp.ClientError, OSError, ValueError, asyncio.TimeoutError) as e:
        raise refus(f"Fichier illisible : {e or type(e).__name__}", 404, 10015) from e


async def _fermer(self):
    if getattr(self, "_pont", None):
        await self._pont.arreter()
        for j in [j for j, p in INTERACTIONS.items() if p is self._pont]:
            del INTERACTIONS[j]
    if self._HTTPClient__session:
        await self._HTTPClient__session.close()


async def _tourner(self, *, reconnect=True):
    if isinstance(self, discord.AutoShardedClient):
        raise discord.ClientException("Le pont ne connaît pas les fragments (shards) : utilise Client ou Bot.")
    p = self.http._pont
    p.client = self
    self.ws = FauxSocket(p)
    self._connection._update_references(self.ws)
    await p.tourner(self)


async def _entrer_vocal(self, *, timeout=30.0, reconnect=True, cls=None, self_deaf=False, self_mute=False):
    etat = self._state
    if etat._get_voice_client(self.guild.id):
        raise discord.ClientException("Le bot est déjà en vocal ici.")
    v = Vocal(etat._get_client(), self)
    etat._add_voice_client(self.guild.id, v)
    try:
        await v.connect()
    except Exception:
        v.cleanup()
        raise
    return v


def installer(dir="bot", name="Bot", join=None, program=None, relay=None):
    """À appeler une fois, avant de lancer le bot. dir : dossier du compte ; join : la ligne « Ajouter un bot », la première fois."""
    global _reglages
    if discord.version_info[:2] != (2, 7):
        log.warning("Pont essayé avec discord.py 2.7, pas avec %s.", discord.__version__)
    _reglages = {"dir": str(Path(dir).resolve()), "name": name, "join": join, "program": program, "relay": relay}
    H = d_http.HTTPClient
    H.static_login, H.request, H.get_from_cdn, H.close = _connexion, _requete, _depuis_cdn, _fermer
    d_webhook.AsyncWebhookAdapter.request = _requete_webhook
    discord.Client.connect = _tourner
    discord.AutoShardedClient.connect = _tourner
    discord.abc.Connectable.connect = _entrer_vocal
    discord.VoiceChannel.connect = _entrer_vocal
    discord.asset.Asset.BASE = LOCAL
