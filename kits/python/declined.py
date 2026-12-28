"""Kit Python pour les bots Declined. Aucune dépendance : Python 3.9 ou plus, et le programme `declined-bot`.
Documentation : docs/BOTS.md
"""
from __future__ import annotations

import asyncio
import json
import os
import re
import shutil
import sys
import traceback
from pathlib import Path

EXE = "declined-bot.exe" if sys.platform == "win32" else "declined-bot"
MAX_LINE = 64 << 20  # l'état complet d'un gros serveur tient sur une ligne


class DeclinedError(Exception):
    pass


def _find(given):
    """À côté du kit, dans le dossier courant, sinon dans le PATH."""
    for p in (given, os.environ.get("DECLINED_BOT"), Path(__file__).with_name(EXE), Path(EXE).resolve()):
        if p and Path(p).exists():
            return str(p)
    found = shutil.which(EXE)
    if not found:
        raise DeclinedError("Le programme declined-bot est introuvable : mets-le à côté de declined.py. Voir docs/BOTS.md.")
    return found


def _body(m, more):
    """Contenu d'un message : un texte, ou content=, embeds=, components=, files=, mentionEveryone=."""
    out = {**({"content": m} if m is not None else {}), **more}
    files = out.pop("files", None)
    if files:
        out["filePaths"] = [str(Path(f).resolve()) for f in files]
    return out


class Interaction:
    """Ce qu'une personne vient de faire : commande, clic, menu, formulaire."""

    def __init__(self, bot, data):
        self.bot, self.data, self.answered = bot, data, False
        self.waiting = False  # « réfléchit… » affiché, et rien de plus pour l'instant
        self.id, self.type = data["id"], data["type"]
        self.user_id, self.channel_id, self.server_id = data["userId"], data["channelId"], data.get("serverId")
        self.command, self.path = data.get("command"), data.get("path") or []
        self.options, self.values = data.get("options") or {}, data.get("values") or []
        self.attachments, self.permissions = data.get("attachments") or [], data.get("permissions") or []
        self.focused, self.target_id, self.target = data.get("focused"), data.get("targetId"), data.get("target")
        self.message_id, self.component_id = data.get("messageId"), data.get("componentId")
        self.form_id, self.ephemeral = data.get("formId"), data.get("ephemeral", False)

    async def _answer(self, **answer):
        files = answer.pop("filePaths", None)
        return await self._sent("respond", answer["type"] == "wait", answer=answer, **({"filePaths": files} if files else {}))

    async def _sent(self, method, waiting=False, **params):
        """Une réponse refusée (trop longue, mal écrite) n'en est pas une : la personne doit en recevoir une autre."""
        before = (self.answered, self.waiting)
        self.answered, self.waiting = True, waiting
        try:
            return await self.bot.call(method, interactionId=self.id, **params)
        except BaseException:
            self.answered, self.waiting = before
            raise

    async def reply(self, content=None, ephemeral=False, **more):
        """Répond dans le salon. ephemeral=True : visible de cette personne seule. Rend le message."""
        body = _body(content, more)
        if ephemeral:
            return {"id": await self._answer(type="message", **body), "ephemeral": True}
        return await self._sent("sendMessage", channelId=self.channel_id, **body)

    async def wait(self):
        """« … réfléchit » : si la réponse demande plus de quelques secondes."""
        await self._answer(type="wait")

    async def done(self):
        await self._answer(type="done")

    async def update(self, content=None, **more):
        """Change le message dont on vient d'utiliser un bouton ou un menu."""
        if not self.message_id:
            raise DeclinedError("Seuls un bouton ou un menu ont un message à changer.")
        body = _body(content, more)
        if self.ephemeral:
            return await self._answer(type="message", id=self.message_id, **body)
        r = await self.bot.call("editMessage", channelId=self.channel_id, messageId=self.message_id, **{"content": "", **body})
        await self.done()
        return r

    async def remove(self, id=None):
        """Efface une réponse privée."""
        await self._answer(type="delete", id=id or self.message_id)

    async def form(self, id, title, components):
        """Ouvre un formulaire. La suite arrive à @bot.form(id)."""
        await self._answer(type="form", form={"id": id, "title": title, "components": components})

    async def suggest(self, choices):
        """Suggestions pendant la frappe : ["a", "b"] ou [{"name": …, "value": …}]."""
        await self._answer(type="choices", choices=[c if isinstance(c, dict) else {"name": str(c), "value": c} for c in choices])

    async def next(self, message_id, id=None, time=900):
        """Attend le clic suivant de cette personne sur un message. Voir bot.wait_component."""
        return await self.bot.wait_component(message_id, user_id=self.user_id, id=id, time=time)

    async def fail(self, message):
        """Refus, montré à cette personne seule."""
        await self._answer(type="error", message=message)


class Store:
    """Petite mémoire chiffrée, dans le coffre du bot : 10 000 clés, 256 Kio par valeur."""

    def __init__(self, bot):
        self._bot = bot

    async def get(self, key, default=None):
        v = await self._bot.call("store", key=key)
        return default if v is None else v

    async def set(self, key, value):
        await self._bot.call("store", key=key, value=value)

    async def delete(self, key):
        await self._bot.call("store", key=key, value=None)

    async def keys(self):
        return await self._bot.call("store", key="")


class Bot:
    def __init__(self, dir="bot", name="Bot", program=None, join=None, relay=None):
        self.dir, self.name, self.program, self.join, self.relay = dir, name, program, join, relay
        self.me, self.servers = None, {}
        self._commands, self._on = [], {}
        self._command, self._suggest, self._component, self._form = {}, {}, [], []
        self._waiting, self._next, self._process, self._tasks = {}, 1, None, set()
        self._hooks, self._timers, self.store = [], {}, Store(self)
        self._ends = {}  # morceaux finis il y a peu : id → allé au bout

    # ---------- déclarer ----------
    def command(self, name, description="", options=None, permissions=None, dm=True, suggest=None, cooldown=0):
        """@bot.command("ping", "Répond pong")"""
        def add(f):
            self._commands.append({"kind": "slash", "name": name, "description": description, "options": options or [], "permissions": permissions or [], "dm": dm, "cooldown": cooldown})
            self._command[name] = f
            if suggest:
                self._suggest[name] = suggest
            return f
        return add

    def user_command(self, name, permissions=None):
        """Clic droit sur une personne, puis « Applications ». i.target_id : la personne."""
        return self._menu("user", name, permissions)

    def message_command(self, name, permissions=None):
        """Clic droit sur un message, puis « Applications ». i.target : id, authorId, content."""
        return self._menu("message", name, permissions)

    def _menu(self, kind, name, permissions):
        def add(f):
            self._commands.append({"kind": kind, "name": name, "permissions": permissions or []})
            self._command[name] = f
            return f
        return add

    def component(self, id):
        """Bouton ou menu : son id, ou une expression régulière compilée. i.values : ce qui a été choisi."""
        return lambda f: (self._component.append((id, f)), f)[1]

    def form(self, id):
        """Formulaire envoyé. i.values["id du champ"]."""
        return lambda f: (self._form.append((id, f)), f)[1]

    def on(self, event):
        """@bot.on("message") : voir la liste dans docs/BOTS.md."""
        return lambda f: (self._on.setdefault(event, []).append(f), f)[1]

    def every(self, id, seconds, data=None):
        """@bot.every("nettoyage", 3600) : 10 secondes au moins ; gardée après un redémarrage."""
        return lambda f: (self._timers.__setitem__(id, (f, {"everyMs": int(seconds * 1000), "data": data})), f)[1]

    def timer(self, id):
        """@bot.timer("rappel") : ce que fait une minuterie posée avec bot.later("rappel" ou "rappel:42", …)."""
        return lambda f: (self._timers.__setitem__(id, (f, None)), f)[1]

    # ---------- marcher ----------
    def run(self):
        try:
            asyncio.run(self.start())
        except KeyboardInterrupt:
            pass

    async def start(self):
        args = ["run", "--dossier", str(Path(self.dir).resolve()), "--nom", self.name]
        if self.join:
            args += ["--rejoindre", self.join]
        if self.relay:
            args += ["--relais", self.relay]
        p = self._process = await asyncio.create_subprocess_exec(_find(self.program), *args, stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE, limit=MAX_LINE)
        try:
            while line := await p.stdout.readline():
                try:
                    v = json.loads(line)
                except ValueError:
                    continue
                if "event" in v:
                    self._keep(v["event"], v["data"])
                    t = asyncio.create_task(self._event(v["event"], v["data"]))
                    self._tasks.add(t)
                    t.add_done_callback(self._tasks.discard)
                elif w := self._waiting.pop(v.get("id"), None):
                    if w.done():
                        continue
                    w.set_exception(DeclinedError(v["error"])) if "error" in v else w.set_result(v.get("result"))
        finally:
            for w in self._waiting.values():
                if not w.done():
                    w.set_exception(DeclinedError("declined-bot s'est arrêté."))
            self._waiting.clear()
            if p.returncode is None:
                p.stdin.close()
            code = await p.wait()
        if code:
            raise DeclinedError(f"declined-bot s'est arrêté (code {code}).")

    def stop(self):
        if self._process:
            self._process.stdin.close()

    async def call(self, method, **params):
        """Demande directe au programme (voir la liste dans docs/BOTS.md)."""
        if not self._process or self._process.returncode is not None:
            raise DeclinedError("Le bot n'est pas lancé.")
        id, self._next = self._next, self._next + 1
        w = self._waiting[id] = asyncio.get_running_loop().create_future()
        self._process.stdin.write(json.dumps({"id": id, "method": method, "params": params}).encode() + b"\n")
        await self._process.stdin.drain()
        return await w

    async def send(self, channel_id, content=None, **more):
        return await self.call("sendMessage", channelId=channel_id, **_body(content, more))

    async def edit(self, channel_id, message_id, content=None, **more):
        return await self.call("editMessage", channelId=channel_id, messageId=message_id, **{"content": "", **_body(content, more)})

    async def remove(self, channel_id, message_id):
        await self.call("deleteMessage", channelId=channel_id, messageId=message_id)

    async def react(self, channel_id, message_id, emoji):
        await self.call("addReaction", channelId=channel_id, messageId=message_id, emoji={"name": emoji, "unicode": emoji})

    async def remove_many(self, channel_id, message_ids):
        """Efface jusqu'à 100 messages d'un coup."""
        return await self.call("deleteMessages", channelId=channel_id, messageIds=list(message_ids))

    async def poll(self, channel_id, question, options, multi=False, duration_hours=None):
        """Sondage natif. Les votes arrivent à pollVoteAdd."""
        return await self.call("sendPoll", channelId=channel_id, question=question, options=options, multi=multi, durationHours=duration_hours)

    async def unreact(self, channel_id, message_id, emoji, user_id=None):
        """Retire la réaction d'une autre personne (droit : supprimer les messages des autres)."""
        await self.call("removeReaction", channelId=channel_id, messageId=message_id, emoji={"name": emoji, "unicode": emoji}, **({"userId": user_id} if user_id else {}))

    async def event(self, server_id, name, starts_at, ends_at=None, text="", channel_id=None, place=""):
        """Rendez-vous du serveur. Dates : datetime."""
        ms = lambda d: None if d is None else int(d.timestamp() * 1000)  # noqa: E731
        return await self.call("createEvent", serverId=server_id, name=name, text=text, channelId=channel_id, place=place, startsAt=ms(starts_at), endsAt=ms(ends_at))

    async def close_poll(self, channel_id, message_id):
        """Clôt un sondage du bot (ou d'un autre, avec le droit de supprimer les messages)."""
        await self.call("closePoll", channelId=channel_id, messageId=message_id)

    # ---------- attendre ----------
    async def wait_for(self, event, test=lambda d: True, time=900):
        """Attend un événement qui passe `test`. None au bout de `time` secondes."""
        h = (event, test, asyncio.get_running_loop().create_future())
        self._hooks.append(h)
        try:
            return await asyncio.wait_for(h[2], time)
        except asyncio.TimeoutError:
            return None
        finally:
            if h in self._hooks:
                self._hooks.remove(h)

    async def wait_component(self, message_id, user_id=None, id=None, time=900):
        """Attend un clic ou un choix sur ce message : l'Interaction, à laquelle répondre, ou None."""
        return await self.wait_for("interaction", lambda i: i.type == "component" and i.message_id == message_id and user_id in (None, i.user_id) and id in (None, i.component_id), time)

    async def wait_form(self, form_id, user_id=None, time=900):
        """Attend l'envoi d'un formulaire : l'Interaction, ou None."""
        return await self.wait_for("interaction", lambda i: i.type == "form" and i.form_id == form_id and user_id in (None, i.user_id), time)

    def _caught(self, event, d):
        for h in self._hooks:
            if h[0] == event and not h[2].done() and h[1](d):
                self._hooks.remove(h)
                h[2].set_result(d)
                return True
        return False

    # ---------- minuteries ----------
    async def later(self, id, seconds=None, at=None, data=None):
        """Une fois, dans `seconds`, ou à `at` (datetime). Gardée après un redémarrage."""
        return await self.call("setTimer", id=id, data=data, **({"at": int(at.timestamp() * 1000)} if at else {"inMs": int((seconds or 0) * 1000)}))

    async def cancel_timer(self, id):
        return await self.call("deleteTimer", id=id)

    # ---------- vocal : le bot joue du son, il n'entend jamais personne ----------
    async def play(self, channel_id, file, volume=1.0):
        """Entre au besoin, et joue un fichier de ce PC. Rend sa durée. La fin arrive à audioEnd."""
        return await self.call("play", channelId=channel_id, path=str(Path(file).resolve()), volume=volume)

    async def play_video(self, channel_id, file, volume=1.0, height=720):
        """Diffuse une vidéo comme un partage d'écran, vers les seules personnes qui la regardent."""
        return await self.call("playVideo", channelId=channel_id, path=str(Path(file).resolve()), volume=volume, height=height)

    async def play_to_end(self, channel_id, file, volume=1.0):
        """Joue jusqu'au bout. False si le morceau a été arrêté."""
        me = (await self.play(channel_id, file, volume))["id"]
        # Un son très court peut déjà être fini.
        if me not in self._ends:
            await self.wait_for("audioEnd", lambda d: d["id"] == me, 4 * 3600)
        return self._ends.pop(me, False)

    async def playing(self):
        """Ce qui joue : id, channelId, positionMs, durationMs, paused. None si rien ne joue."""
        return await self.call("audio", action="state")

    async def pause(self):
        return await self.call("audio", action="pause")

    async def resume(self):
        return await self.call("audio", action="resume")

    async def stop_audio(self):
        return await self.call("audio", action="stop")

    async def leave_voice(self):
        await self.call("leaveVoice")

    async def direct(self, user_id, content=None, **more):
        """Message privé à un membre."""
        return await self.send((await self.call("openDm", userId=user_id))["id"], content, **more)

    def _roles(self, server_id, user_id):
        for m in self.servers.get(server_id, {}).get("members", []):
            if m["userId"] == user_id:
                return m["roleIds"]
        raise DeclinedError("Cette personne n'est pas membre de ce serveur.")

    async def add_role(self, server_id, user_id, role_id):
        roles = self._roles(server_id, user_id)
        if role_id not in roles:
            await self.call("setMemberRoles", serverId=server_id, userId=user_id, roleIds=[*roles, role_id])

    async def remove_role(self, server_id, user_id, role_id):
        roles = self._roles(server_id, user_id)
        if role_id in roles:
            await self.call("setMemberRoles", serverId=server_id, userId=user_id, roleIds=[r for r in roles if r != role_id])

    # ---------- recevoir ----------
    def _keep(self, event, d):
        if event == "ready":
            self.me, self.servers = d["me"], {s["id"]: s for s in d["servers"]}
        elif event in ("serverJoin", "serverUpdate"):
            self.servers[d["id"]] = d
        elif event == "serverLeave":
            self.servers.pop(d["serverId"], None)
        elif event == "audioEnd":
            self._ends[d["id"]] = d["finished"]
            for old in list(self._ends)[:-50]:
                del self._ends[old]
        elif event in ("memberJoin", "memberUpdate", "memberLeave") and (s := self.servers.get(d["serverId"])):
            who = d["userId"] if event == "memberLeave" else d["member"]["userId"]
            s["members"] = [m for m in s["members"] if m["userId"] != who] + ([] if event == "memberLeave" else [d["member"]])

    async def _event(self, event, d):
        try:
            if event == "ready":
                await self.call("setCommands", commands=self._commands)
                now = {t["id"]: t.get("everyMs") for t in await self.call("listTimers")} if self._timers else {}
                for id, (_, make) in self._timers.items():
                    # Déjà posée au même rythme : elle garde sa prochaine échéance.
                    if make and now.get(id) != make["everyMs"]:
                        await self.call("setTimer", id=id, **make)
            if event == "interaction":
                i = Interaction(self, d)
                return None if self._caught(event, i) else await self._interaction(i)
        except DeclinedError as e:
            return await self._trouble(e)
        if event == "error":
            return await self._trouble(DeclinedError(d["message"]))
        self._caught(event, d)
        timer = self._timers.get(d["id"]) or self._timers.get(d["id"].split(":")[0]) if event == "timer" else None
        if timer:
            try:
                await timer[0](d["data"])
            except Exception as e:  # noqa: BLE001
                await self._trouble(e)
        for f in self._on.get(event, []):
            try:
                await f(d)
            except Exception as e:  # noqa: BLE001 : une erreur ne fait pas tomber le bot
                await self._trouble(e)

    async def _interaction(self, i):
        def pick(l, id):
            return next((f for k, f in l if (k.search(id) if isinstance(k, re.Pattern) else k == id)), None)

        f = {"command": lambda: self._command.get(i.command), "autocomplete": lambda: self._suggest.get(i.command), "component": lambda: pick(self._component, i.component_id), "form": lambda: pick(self._form, i.form_id)}[i.type]()
        try:
            if f:
                await f(i)
            if not i.answered:
                await (i.suggest([]) if i.type == "autocomplete" else i.done() if f else i.fail("Ce bot ne sait plus répondre à ça."))
        except Exception as e:  # noqa: BLE001
            await self._trouble(e)
            if not i.answered or i.waiting:
                try:
                    await i.fail("Le bot a rencontré une erreur.")
                except DeclinedError:
                    pass

    async def _trouble(self, e):
        """Va à @bot.on("error"), ou dans la console."""
        if not self._on.get("error"):
            return traceback.print_exception(type(e), e, e.__traceback__)
        for f in self._on["error"]:
            await f(e)


# ---------- Petits raccourcis pour dessiner ----------
def embed(title=None, description=None, **more):
    return {k: v for k, v in {"title": title, "description": description, **more}.items() if v is not None}


def date(when, style="f"):
    """Une date, écrite à l'heure de chaque lecteur. `when` : datetime ou secondes. Styles : t T d D f F, R (« dans 3 heures »)."""
    return f"<t:{int(when.timestamp() if hasattr(when, 'timestamp') else when)}:{style}>"


def row(*components):
    return {"type": "row", "components": list(components)}


def button(id, label, style="secondary", **more):
    return {"type": "button", "id": id, "label": label, "style": style, **more}


def link(label, url):
    return {"type": "button", "style": "link", "label": label, "url": url}


def select(id, options, **more):
    return {"type": "select", "id": id, "options": [o if isinstance(o, dict) else {"label": o, "value": o} for o in options], **more}


def text(content):
    return {"type": "text", "content": content}


def container(*components, **more):
    return {"type": "container", "components": list(components), **more}


def field(label, component, description=None):
    return {"type": "label", "label": label, "component": component, **({"description": description} if description else {})}


def input(id, **more):  # noqa: A001 : même nom que dans le kit JavaScript
    return {"type": "input", "id": id, **more}
