// Échanges avec les bots : commandes, boutons, formulaires. Une réponse privée ne vit qu'ici, en mémoire : ni le salon
// ni le disque ne la connaissent.
import { SvelteMap } from "svelte/reactivity";
import type * as T from "../api/types";
import { core, errorText } from "./core.svelte";
import { ui } from "./ui.svelte";
import BotFormModal from "../components/bots/BotFormModal.svelte";

export interface PrivateReply {
  id: string;
  botId: T.Id;
  content: string;
  rich?: T.Rich;
  attachments?: T.Attachment[];
  createdAt: number;
  /** « … réfléchit » : pas encore de réponse. */
  waiting?: boolean;
  error?: boolean;
  /** Commande d'origine. */
  label?: string;
}
export interface Offer {
  bot: T.ServerBot;
  command: T.BotCommand;
  /** Sous-commande : « accueil activer ». */
  path: string[];
  label: string;
  description: string;
  options: T.BotOption[];
}

interface Pending {
  channelId: T.Id;
  botId: T.Id;
  label?: string;
  quiet: boolean;
  timer: ReturnType<typeof setTimeout>;
  settle: (a: T.BotAnswer) => void;
}

/** Sans aucune nouvelle du bot après ce délai, on le dit. */
const SILENCE_MS = 15_000;
/** Après « wait », le bot a un quart d'heure. */
const LIFE_MS = 15 * 60_000;
const KEPT = 20;

class BotState {
  /** Salon → réponses que moi seul vois. */
  private: SvelteMap<T.Id, PrivateReply[]> = new SvelteMap();
  /** Boutons et menus qui attendent leur bot : « message/composant ». */
  busy: SvelteMap<string, true> = new SvelteMap();
  #pending = new Map<T.Id, Pending>();
  /** Réponse arrivée avant que `askBot` n'ait rendu son identifiant. */
  #early = new Map<T.Id, T.BotAnswer>();

  all(serverId: T.Id | null, dm?: T.DmChannel): T.ServerBot[] {
    if (serverId) return core.server(serverId)?.bots ?? [];
    if (!dm) return [];
    const seen = new Map(core.servers.flatMap((s) => s.bots).map((b) => [b.userId, b]));
    return dm.memberIds.flatMap((id) => seen.get(id) ?? []);
  }
  isBot(userId: T.Id): boolean {
    return core.servers.some((s) => s.bots.some((b) => b.userId === userId));
  }

  /** Commandes que j'ai le droit d'utiliser ici. */
  offers(kind: T.BotCommand["kind"], serverId: T.Id | null, dm: T.DmChannel | undefined, can: (p: T.Permission) => boolean, channelId?: T.Id): Offer[] {
    const mine = serverId ? (core.member(serverId, core.me!.userId)?.roleIds ?? []) : [];
    // Mêmes règles que le cœur (`ServerState::may_use`), pour ne pas proposer ce qui sera refusé.
    const allowed = (bot: T.ServerBot, name: string) =>
      can("MANAGE_SERVER") ||
      bot.rules.filter((r) => !r.command || r.command === name).every((r) => !r.off && (!r.roleIds.length || r.roleIds.some((id) => mine.includes(id))) && (!r.channelIds.length || !channelId || r.channelIds.includes(channelId)));
    return this.all(serverId, dm).flatMap((bot) =>
      bot.commands
        .filter((c) => c.kind === kind && (serverId ? (c.permissions ?? []).every(can) && allowed(bot, c.name) : c.dm))
        .flatMap((command) => leaves(command.options ?? []).map(({ path, options, description }) => ({ bot, command, path, options, label: [command.name, ...path].join(" "), description: description ?? command.description }))),
    );
  }

  async ask(channelId: T.Id, botId: T.Id, data: object, { label, files, quiet = false }: { label?: string; files?: string[]; quiet?: boolean } = {}): Promise<T.BotAnswer> {
    let id: T.Id;
    try {
      id = await core.backend.askBot({ channelId, botId, data, filePaths: files ?? [] });
    } catch (e) {
      const answer: T.BotAnswer = { type: "error", message: errorText(e) };
      if (!quiet) this.#show(crypto.randomUUID(), { channelId, botId, label }, answer);
      return answer;
    }
    return new Promise((ok) => {
      const timer = setTimeout(() => this.#settle(id, { type: "error", message: "Le bot n'a pas répondu." }), SILENCE_MS);
      this.#pending.set(id, { channelId, botId, label, quiet, timer, settle: ok });
      const early = this.#early.get(id);
      if (early) this.answer({ interactionId: id, answer: early });
    });
  }

  answer(e: { interactionId: T.Id; answer: T.BotAnswer }) {
    if (!this.#pending.has(e.interactionId)) {
      this.#early.set(e.interactionId, e.answer);
      if (this.#early.size > KEPT) this.#early.delete(this.#early.keys().next().value!);
      return;
    }
    this.#early.delete(e.interactionId);
    this.#settle(e.interactionId, e.answer);
  }

  #settle(id: T.Id, a: T.BotAnswer) {
    const p = this.#pending.get(id);
    if (!p) return;
    clearTimeout(p.timer);
    // Un bot peut répondre plusieurs fois : attente, puis message, puis d'autres.
    if (a.type === "error" || a.type === "choices") this.#pending.delete(id);
    else p.timer = setTimeout(() => (this.#pending.delete(id), this.#drop(p.channelId, "wait:" + id)), LIFE_MS);
    if (!p.quiet) this.#show(id, p, a);
    p.settle(a);
  }

  #show(id: T.Id, p: Pick<Pending, "channelId" | "botId" | "label">, a: T.BotAnswer) {
    const wait = "wait:" + id;
    if (a.type === "wait") return this.#put(p.channelId, { id: wait, botId: p.botId, content: "", createdAt: Date.now(), waiting: true, label: p.label });
    this.#drop(p.channelId, wait);
    if (a.type === "message") this.#put(p.channelId, { id: a.id, botId: p.botId, content: a.content, rich: { embeds: a.embeds, components: a.components }, attachments: a.attachments, createdAt: Date.now(), label: p.label });
    else if (a.type === "error") this.#put(p.channelId, { id: "error:" + id, botId: p.botId, content: a.message, createdAt: Date.now(), error: true, label: p.label });
    else if (a.type === "delete") this.#drop(p.channelId, a.id);
    else if (a.type === "form") ui.openModal(BotFormModal, { channelId: p.channelId, botId: p.botId, formId: a.id, form: a.form });
  }
  #put(channelId: T.Id, r: PrivateReply) {
    const l = this.private.get(channelId) ?? [];
    const old = l.find((x) => x.id === r.id);
    this.private.set(channelId, old ? l.map((x) => (x === old ? { ...r, createdAt: old.createdAt, label: old.label } : x)) : [...l, r].slice(-KEPT));
  }
  #drop(channelId: T.Id, id: string) {
    const l = this.private.get(channelId);
    if (l?.some((x) => x.id === id)) this.private.set(channelId, l.filter((x) => x.id !== id));
  }
  dismiss(channelId: T.Id, id: string) {
    this.#drop(channelId, id);
  }

  /** Bouton ou menu d'un message. */
  async press(channelId: T.Id, botId: T.Id, messageId: T.Id, componentId: string, values: string[] = []) {
    const key = `${messageId}/${componentId}`;
    if (this.busy.has(key)) return;
    this.busy.set(key, true);
    await this.ask(channelId, botId, { kind: "component", messageId, componentId, values });
    this.busy.delete(key);
  }

  clear() {
    this.private.clear();
    for (const p of this.#pending.values()) clearTimeout(p.timer);
    this.#pending.clear();
    this.#early.clear();
    this.busy.clear();
  }
}

/** Une commande sans sous-commande, ou chacune de ses sous-commandes. */
function leaves(options: T.BotOption[], path: string[] = [], description?: string): { path: string[]; options: T.BotOption[]; description?: string }[] {
  const sub = options.filter((o) => o.type === "subcommand" || o.type === "group");
  return sub.length ? sub.flatMap((o) => leaves(o.options ?? [], [...path, o.name], o.description)) : [{ path, options, description }];
}

export const bots = new BotState();
