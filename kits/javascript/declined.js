// Kit JavaScript pour les bots Declined. Aucune dépendance : Node 18 ou plus, et le programme `declined-bot`.
// Documentation : docs/BOTS.md
"use strict";
const { spawn, execFileSync } = require("node:child_process");
const { EventEmitter } = require("node:events");
const readline = require("node:readline");
const path = require("node:path");
const fs = require("node:fs");

const EXE = process.platform === "win32" ? "declined-bot.exe" : "declined-bot";

/** À côté du kit, dans le dossier courant, sinon dans le PATH. */
function find(given) {
  const near = [given, process.env.DECLINED_BOT, path.join(__dirname, EXE), path.resolve(EXE)].find((p) => p && fs.existsSync(p));
  return near ?? EXE;
}

class DeclinedError extends Error {}

/** Contenu d'un message : un texte, ou { content, embeds, components, files, mentionEveryone }. */
const body = (m) => {
  const { files, ...rest } = typeof m === "string" ? { content: m } : m ?? {};
  return { ...rest, ...(files ? { filePaths: files.map((f) => path.resolve(f)) } : {}) };
};

/** Ce qu'une personne vient de faire : commande, clic, menu, formulaire. */
class Interaction {
  constructor(bot, data) {
    this.bot = bot;
    Object.assign(this, data);
    this.options ??= {};
    this.values ??= [];
    this.answered = false;
    /** « réfléchit… » affiché, et rien de plus pour l'instant. */
    this.waiting = false;
  }
  #answer({ filePaths, ...answer }) {
    return this.#sent("respond", { answer, ...(filePaths ? { filePaths } : {}) }, answer.type === "wait");
  }
  /** Une réponse refusée (trop longue, mal écrite) n'en est pas une : la personne doit en recevoir une autre. */
  async #sent(method, params, waiting = false) {
    const before = [this.answered, this.waiting];
    [this.answered, this.waiting] = [true, waiting];
    try {
      return await this.bot.call(method, { interactionId: this.id, ...params });
    } catch (e) {
      [this.answered, this.waiting] = before;
      throw e;
    }
  }
  /** Répond dans le salon. `{ ephemeral: true }` : visible de cette personne seule. Rend le message. */
  async reply(m) {
    const { ephemeral, ...rest } = body(m);
    if (ephemeral) return { id: await this.#answer({ type: "message", ...rest }), ephemeral: true };
    return this.#sent("sendMessage", { channelId: this.channelId, ...rest });
  }
  /** « … réfléchit » : à appeler si la réponse demande plus de quelques secondes. */
  wait() {
    return this.#answer({ type: "wait" });
  }
  /** Rien à montrer de plus. */
  done() {
    return this.#answer({ type: "done" });
  }
  /** Change le message dont on vient d'utiliser un bouton ou un menu. */
  async update(m) {
    if (!this.messageId) throw new DeclinedError("Seuls un bouton ou un menu ont un message à changer.");
    if (this.ephemeral) return this.#answer({ type: "message", id: this.messageId, ...body(m) });
    const r = await this.bot.call("editMessage", { channelId: this.channelId, messageId: this.messageId, content: "", ...body(m) });
    await this.done();
    return r;
  }
  /** Efface une réponse privée. */
  remove(id = this.messageId) {
    return this.#answer({ type: "delete", id });
  }
  /** Ouvre un formulaire : { id, title, components }. La suite arrive à `bot.form(id, …)`. */
  form(form) {
    return this.#answer({ type: "form", form });
  }
  /** Suggestions pendant la frappe : ["a", "b"] ou [{ name, value }]. */
  suggest(list) {
    return this.#answer({ type: "choices", choices: list.map((c) => (typeof c === "object" ? c : { name: String(c), value: c })) });
  }
  /** Attend le clic suivant de cette personne sur un message. Voir `bot.waitComponent`. */
  next(messageId, options = {}) {
    return this.bot.waitComponent(messageId, { userId: this.userId, ...options });
  }
  /** Refus, montré à cette personne seule. */
  fail(message) {
    return this.#answer({ type: "error", message });
  }
}

class Bot extends EventEmitter {
  #commands = [];
  #handlers = { command: new Map(), autocomplete: new Map(), component: [], form: [] };
  #waiting = new Map();
  #hooks = new Set();
  /** Morceaux finis il y a peu : id → allé au bout. */
  #ends = new Map();
  #timers = new Map();
  #next = 1;
  #child = null;

  /** { dir, name, program, join, relay } */
  constructor(options = {}) {
    super();
    this.options = { dir: "bot", name: "Bot", ...options };
    this.me = null;
    this.servers = new Map();
    /** Petite mémoire chiffrée, dans le coffre du bot : 10 000 clés, 256 Kio par valeur. */
    this.store = {
      get: (key) => this.call("store", { key }),
      set: (key, value) => this.call("store", { key, value: value ?? null }),
      delete: (key) => this.call("store", { key, value: null }),
      keys: () => this.call("store", { key: "" }),
    };
  }

  /**
   * Commande écrite avec « / ». `command` : son nom, ou l'objet complet { name, description, options, permissions, dm }.
   * Pour une sous-commande, `handler` lit `i.path`.
   */
  command(command, description, handler, suggest) {
    const c = typeof command === "string" ? { name: command, description } : command;
    if (typeof command !== "string") [handler, suggest] = [description, handler];
    this.#add({ kind: "slash", ...c }, handler);
    if (suggest) this.#handlers.autocomplete.set(c.name, suggest);
    return this;
  }
  /** Clic droit sur une personne, puis « Applications ». `i.targetId` : la personne. */
  userCommand(name, handler, more = {}) {
    return this.#add({ ...more, kind: "user", name }, handler);
  }
  /** Clic droit sur un message, puis « Applications ». `i.target` : { id, authorId, content }. */
  messageCommand(name, handler, more = {}) {
    return this.#add({ ...more, kind: "message", name }, handler);
  }
  #add(command, handler) {
    this.#commands.push(command);
    this.#handlers.command.set(command.name, handler);
    return this;
  }
  /** Bouton ou menu : son `id`, ou une expression régulière. `i.values` : ce qui a été choisi. */
  component(id, handler) {
    this.#handlers.component.push([id, handler]);
    return this;
  }
  /** Formulaire envoyé. `i.values.<id du champ>`. */
  form(id, handler) {
    this.#handlers.form.push([id, handler]);
    return this;
  }

  /** Lance le bot. Rend une promesse tenue quand il est prêt. */
  start() {
    const { dir, name, program, join, relay } = this.options;
    const args = ["run", "--dossier", path.resolve(dir), "--nom", name];
    if (join) args.push("--rejoindre", join);
    if (relay) args.push("--relais", relay);
    const child = (this.#child = spawn(find(program), args, { stdio: ["pipe", "pipe", "inherit"], windowsHide: true }));
    readline.createInterface({ input: child.stdout }).on("line", (l) => this.#line(l));
    child.stdin.on("error", () => {});
    return new Promise((ok, ko) => {
      this.once("ready", ok);
      child.once("error", (e) => ko(new DeclinedError(e.code === "ENOENT" ? "Le programme declined-bot est introuvable : mets-le à côté de declined.js. Voir docs/BOTS.md." : e.message)));
      child.once("exit", (code) => {
        const e = new DeclinedError(`declined-bot s'est arrêté (code ${code}).`);
        for (const { ko } of this.#waiting.values()) ko(e);
        this.#waiting.clear();
        ko(e);
        this.emit("stop", code);
      });
    });
  }
  stop() {
    this.#child?.stdin.end();
  }

  /** Demande directe au programme (voir la liste dans docs/BOTS.md). */
  call(method, params = {}) {
    if (!this.#child || this.#child.exitCode !== null) return Promise.reject(new DeclinedError("Le bot n'est pas lancé."));
    const id = this.#next++;
    return new Promise((ok, ko) => {
      this.#waiting.set(id, { ok, ko });
      this.#child.stdin.write(JSON.stringify({ id, method, params }) + "\n");
    });
  }

  send(channelId, m) {
    return this.call("sendMessage", { channelId, ...body(m) });
  }
  edit(channelId, messageId, m) {
    return this.call("editMessage", { channelId, messageId, content: "", ...body(m) });
  }
  remove(channelId, messageId) {
    return this.call("deleteMessage", { channelId, messageId });
  }
  react(channelId, messageId, emoji) {
    return this.call("addReaction", { channelId, messageId, emoji: { name: emoji, unicode: emoji } });
  }
  /** Efface jusqu'à 100 messages d'un coup. */
  removeMany(channelId, messageIds) {
    return this.call("deleteMessages", { channelId, messageIds });
  }
  /** Sondage natif : { question, options, multi, durationHours }. Les votes arrivent à `pollVoteAdd`. */
  poll(channelId, { question, options, multi = false, durationHours = null }) {
    return this.call("sendPoll", { channelId, question, options, multi, durationHours });
  }

  /** Retire la réaction d'une autre personne (droit : supprimer les messages des autres). */
  unreact(channelId, messageId, emoji, userId) {
    return this.call("removeReaction", { channelId, messageId, emoji: { name: emoji, unicode: emoji }, ...(userId ? { userId } : {}) });
  }
  /** Rendez-vous du serveur : { name, text, channelId | place, startsAt, endsAt }, dates en Date ou en ms. */
  event(serverId, { name, text = "", channelId = null, place = "", startsAt, endsAt = null }) {
    return this.call("createEvent", { serverId, name, text, channelId, place, startsAt: Number(startsAt), endsAt: endsAt === null ? null : Number(endsAt) });
  }

  /** Clôt un sondage du bot (ou d'un autre, avec le droit de supprimer les messages). */
  closePoll(channelId, messageId) {
    return this.call("closePoll", { channelId, messageId });
  }

  // ---------- attendre ----------
  /** Attend un événement qui passe `test`. Rend `null` après `time` ms (un quart d'heure au départ). */
  waitFor(event, test = () => true, { time = 15 * 60_000 } = {}) {
    return this.#wait({ event, test }, time);
  }
  /** Attend un clic ou un choix sur ce message : l'`Interaction`, à laquelle répondre, ou `null`. */
  waitComponent(messageId, { userId, id, time = 15 * 60_000 } = {}) {
    return this.#wait({ event: "interaction", test: (i) => i.type === "component" && i.messageId === messageId && (!userId || i.userId === userId) && (!id || i.componentId === id) }, time);
  }
  /** Attend l'envoi d'un formulaire : l'`Interaction`, ou `null`. */
  waitForm(formId, { userId, time = 15 * 60_000 } = {}) {
    return this.#wait({ event: "interaction", test: (i) => i.type === "form" && i.formId === formId && (!userId || i.userId === userId) }, time);
  }
  #wait(hook, time) {
    return new Promise((ok) => {
      const end = (v) => (clearTimeout(timer), this.#hooks.delete(hook), ok(v));
      const timer = setTimeout(end, time, null);
      hook.end = end;
      this.#hooks.add(hook);
    });
  }
  /** Quelqu'un attendait cet événement : le lui donner. */
  #caught(event, data) {
    const h = [...this.#hooks].find((h) => h.event === event && h.test(data));
    h?.end(data);
    return !!h;
  }

  // ---------- minuteries (gardées après un redémarrage) ----------
  /** `f(data)` toutes les `ms` (10 s au moins). À déclarer avant `start`. */
  every(id, ms, f, data) {
    this.#timers.set(id, { f, make: { everyMs: ms, data } });
    return this;
  }
  /** Ce que fait une minuterie posée avec `later`. À déclarer avant `start`. */
  timer(id, f) {
    this.#timers.set(id, { f });
    return this;
  }
  /** Une fois : `when` est une Date, ou un nombre de ms. `id` peut finir par « :quelque chose » pour en poser plusieurs. */
  later(id, when, data) {
    return this.call("setTimer", { id, ...(when instanceof Date ? { at: when.getTime() } : { inMs: when }), data });
  }
  cancelTimer(id) {
    return this.call("deleteTimer", { id });
  }

  // ---------- vocal : le bot joue du son, il n'entend jamais personne ----------
  /** Entre au besoin, et joue un fichier de ce PC. Rend sa durée. La fin arrive à `audioEnd`. */
  play(channelId, file, { volume = 1 } = {}) {
    return this.call("play", { channelId, path: path.resolve(file), volume });
  }
  /** Diffuse une vidéo comme un partage d'écran. Elle ne part que vers les personnes qui la regardent. `height` : 1080 au plus. */
  playVideo(channelId, file, { volume = 1, height = 720 } = {}) {
    return this.call("playVideo", { channelId, path: path.resolve(file), volume, height });
  }
  /** Joue jusqu'au bout. Rend `false` si le morceau a été arrêté. */
  async playToEnd(channelId, file, options) {
    const { id } = await this.play(channelId, file, options);
    // Un son très court peut déjà être fini.
    if (!this.#ends.has(id)) await this.waitFor("audioEnd", (e) => e.id === id, { time: 4 * 3600_000 });
    const done = this.#ends.get(id) ?? false;
    this.#ends.delete(id);
    return done;
  }
  /** Ce qui joue : { id, channelId, positionMs, durationMs, paused }. `null` si rien ne joue. */
  playing() {
    return this.call("audio", { action: "state" });
  }
  pause() {
    return this.call("audio", { action: "pause" });
  }
  resume() {
    return this.call("audio", { action: "resume" });
  }
  stopAudio() {
    return this.call("audio", { action: "stop" });
  }
  leaveVoice() {
    return this.call("leaveVoice");
  }

  /** Message privé à un membre. */
  async direct(userId, m) {
    const dm = await this.call("openDm", { userId });
    return this.send(dm.id, m);
  }
  #member(serverId, userId) {
    const m = this.servers.get(serverId)?.members.find((x) => x.userId === userId);
    if (!m) throw new DeclinedError("Cette personne n'est pas membre de ce serveur.");
    return m;
  }
  async addRole(serverId, userId, roleId) {
    const { roleIds } = this.#member(serverId, userId);
    if (!roleIds.includes(roleId)) await this.call("setMemberRoles", { serverId, userId, roleIds: [...roleIds, roleId] });
  }
  async removeRole(serverId, userId, roleId) {
    const { roleIds } = this.#member(serverId, userId);
    if (roleIds.includes(roleId)) await this.call("setMemberRoles", { serverId, userId, roleIds: roleIds.filter((r) => r !== roleId) });
  }

  #line(line) {
    let v;
    try {
      v = JSON.parse(line);
    } catch {
      return;
    }
    if (v.event) return void this.#event(v.event, v.data);
    const w = this.#waiting.get(v.id);
    this.#waiting.delete(v.id);
    if (!w) return;
    if (v.error !== undefined) w.ko(new DeclinedError(v.error));
    else w.ok(v.result);
  }

  async #event(event, data) {
    if (event === "ready") {
      this.me = data.me;
      data.servers.forEach((s) => this.servers.set(s.id, s));
      try {
        await this.call("setCommands", { commands: this.#commands });
        for (const [id, t] of this.#timers) if (t.make) await this.#keepTimer(id, t.make);
      } catch (e) {
        return this.#trouble(e);
      }
    }
    if (event === "serverJoin" || event === "serverUpdate") this.servers.set(data.id, data);
    if (event === "serverLeave") this.servers.delete(data.serverId);
    if (event === "audioEnd") {
      this.#ends.set(data.id, data.finished);
      if (this.#ends.size > 50) this.#ends.delete(this.#ends.keys().next().value);
    }
    const s = this.servers.get(data?.serverId);
    if (s && (event === "memberJoin" || event === "memberUpdate")) s.members = [...s.members.filter((m) => m.userId !== data.member.userId), data.member];
    if (s && event === "memberLeave") s.members = s.members.filter((m) => m.userId !== data.userId);
    if (event === "interaction") {
      const i = new Interaction(this, data);
      return this.#caught("interaction", i) ? undefined : this.#interaction(i);
    }
    this.#caught(event, data);
    if (event === "timer") {
      const t = this.#timers.get(data.id) ?? this.#timers.get(data.id.split(":")[0]);
      try {
        await t?.f(data.data, data);
      } catch (e) {
        this.#trouble(e);
      }
    }
    if (event === "error") return this.#trouble(new DeclinedError(data.message));
    for (const f of this.listeners(event)) {
      try {
        await f(data);
      } catch (e) {
        this.#trouble(e);
      }
    }
  }

  /** Déjà posée au même rythme : elle garde sa prochaine échéance. */
  async #keepTimer(id, make) {
    const old = (await this.call("listTimers")).find((t) => t.id === id);
    if (old?.everyMs !== make.everyMs) await this.call("setTimer", { id, ...make });
  }

  async #interaction(i) {
    const pick = (l, id) => l.find(([k]) => (k instanceof RegExp ? k.test(id) : k === id))?.[1];
    const h = this.#handlers;
    const f = { command: () => h.command.get(i.command), autocomplete: () => h.autocomplete.get(i.command), component: () => pick(h.component, i.componentId), form: () => pick(h.form, i.formId) }[i.type]?.();
    try {
      if (f) await f(i);
      this.emit("interaction", i);
      // Rien répondu : la personne ne reste pas devant une attente sans fin.
      if (!i.answered) await (i.type === "autocomplete" ? i.suggest([]) : f ? i.done() : i.fail("Ce bot ne sait plus répondre à ça."));
    } catch (e) {
      this.#trouble(e);
      if (!i.answered || i.waiting) await i.fail("Le bot a rencontré une erreur.").catch(() => {});
    }
  }

  /** Une erreur ne fait pas tomber le bot : elle va à `bot.on("error", …)`, ou dans la console. */
  #trouble(e) {
    if (this.listenerCount("error")) this.emit("error", e);
    else console.error(e);
  }
}

// ---------- Petits raccourcis pour dessiner ----------
/** Une date, écrite à l'heure de chaque lecteur. Styles : t T d D f F, et R pour « dans 3 heures ». */
const date = (when, style = "f") => `<t:${Math.floor(Number(when) / 1000)}:${style}>`;
const row = (...components) => ({ type: "row", components });
const button = (id, label, style = "secondary", more = {}) => ({ type: "button", id, label, style, ...more });
const link = (label, url) => ({ type: "button", style: "link", label, url });
const select = (id, options, more = {}) => ({ type: "select", id, options: options.map((o) => (typeof o === "string" ? { label: o, value: o } : o)), ...more });
const text = (content) => ({ type: "text", content });
const container = (components, more = {}) => ({ type: "container", components, ...more });
const field = (label, component, description) => ({ type: "label", label, component, ...(description ? { description } : {}) });
const input = (id, more = {}) => ({ type: "input", id, ...more });

/** Titre, texte et image d'un message riche. */
const embed = (title, description, more = {}) => ({ title, description, ...more });

module.exports = { Bot, Interaction, DeclinedError, embed, date, row, button, link, select, text, container, field, input, version: (program) => execFileSync(find(program), ["--version"]).toString().trim() };
