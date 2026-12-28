// Types du kit JavaScript. Documentation : docs/BOTS.md
import { EventEmitter } from "node:events";

export type Id = string;
export type Permission =
  | "MANAGE_SERVER" | "MANAGE_CHANNELS" | "MANAGE_ROLES" | "MANAGE_MESSAGES" | "MANAGE_NICKNAMES" | "MANAGE_EXPRESSIONS" | "MANAGE_THREADS"
  | "KICK_MEMBERS" | "BAN_MEMBERS" | "MODERATE_MEMBERS" | "MUTE_MEMBERS" | "MOVE_MEMBERS" | "MENTION_EVERYONE" | "VIEW_AUDIT_LOG"
  | "SEND_MESSAGES" | "ATTACH_FILES" | "ADD_REACTIONS" | "CREATE_THREADS" | "PIN_MESSAGES" | "CONNECT" | "SPEAK" | (string & {});

export interface Choice { name: string; value: string | number }
export interface Option {
  type: "subcommand" | "group" | "string" | "integer" | "number" | "boolean" | "user" | "channel" | "role" | "mentionable" | "attachment";
  name: string;
  description: string;
  required?: boolean;
  choices?: Choice[];
  autocomplete?: boolean;
  min?: number;
  max?: number;
  minLength?: number;
  maxLength?: number;
  channelKinds?: ("text" | "voice" | "forum" | "category")[];
  /** « image », « video », « audio », ou une extension comme « .pdf ». */
  fileTypes?: string[];
  options?: Option[];
}
export interface Command {
  name: string;
  description: string;
  options?: Option[];
  permissions?: Permission[];
  /** Utilisable aussi en privé (vrai par défaut). */
  dm?: boolean;
  /** Secondes entre deux usages par une même personne. */
  cooldown?: number;
}
export interface Embed {
  title?: string;
  url?: string;
  description?: string;
  color?: string;
  author?: { name: string; url?: string };
  fields?: { name: string; value: string; inline?: boolean }[];
  footer?: string;
  /** « attachment://nom », avec le fichier dans `files`. */
  image?: string;
  thumbnail?: string;
  timestamp?: number;
}
/** Voir le tableau des composants dans docs/BOTS.md. */
export interface Component { type: string; [champ: string]: unknown }
export interface MessageBody {
  content?: string;
  embeds?: Embed[];
  components?: Component[];
  /** Chemins sur ce disque, dix au plus. */
  files?: string[];
  mentionEveryone?: boolean;
  silent?: boolean;
}
export type Body = string | MessageBody;
export interface Attachment { id: Id; name: string; size: number; mime: string }
export interface Emoji { name: string; unicode?: string }
export interface Message { id: Id; channelId: Id; authorId: Id; content: string; attachments: Attachment[]; createdAt: number; [champ: string]: unknown }
export interface Member { userId: Id; nickname?: string | null; roleIds: Id[]; [champ: string]: unknown }
export interface Role { id: Id; name: string; color: string | null; position: number; permissions: Permission[] }
export interface Channel { id: Id; name: string; kind: "text" | "voice"; categoryId: Id | null; topic: string; [champ: string]: unknown }
export interface Server { id: Id; name: string; ownerId: Id; channels: Channel[]; categories: { id: Id; name: string }[]; members: Member[]; roles: Role[]; events: ServerEvent[]; [champ: string]: unknown }
export interface ServerEvent { id: Id; name: string; text: string; channelId: Id | null; place: string; startsAt: number; endsAt: number | null; byUserId: Id; goingIds: Id[] }
export interface VoiceState { userId: Id; selfMute: boolean; selfDeaf: boolean; video: boolean; streaming: boolean; [champ: string]: unknown }
export interface Timer { id: string; at: number; everyMs: number | null; data: any }

export interface Events {
  ready: { me: { userId: Id; [champ: string]: unknown }; servers: Server[] };
  message: Message;
  messageUpdate: Message;
  messageDelete: { channelId: Id; messageId: Id };
  reactionAdd: { channelId: Id; messageId: Id; userId: Id; emoji: Emoji };
  reactionRemove: { channelId: Id; messageId: Id; userId: Id; emoji: Emoji };
  pollVoteAdd: { channelId: Id; messageId: Id; userId: Id; choice: number; label: string };
  pollVoteRemove: { channelId: Id; messageId: Id; userId: Id; choice: number; label: string };
  memberJoin: { serverId: Id; member: Member };
  memberLeave: { serverId: Id; userId: Id };
  memberUpdate: { serverId: Id; member: Member; before: Member };
  userUpdate: { userId: Id; displayName: string; status: string; avatar?: string };
  channelCreate: { serverId: Id; channel: Channel };
  channelUpdate: { serverId: Id; channel: Channel; before: Channel };
  channelDelete: { serverId: Id; channel: Channel };
  roleCreate: { serverId: Id; role: Role };
  roleUpdate: { serverId: Id; role: Role; before: Role };
  roleDelete: { serverId: Id; role: Role };
  eventCreate: { serverId: Id; event: ServerEvent };
  eventUpdate: { serverId: Id; event: ServerEvent; before: ServerEvent };
  eventDelete: { serverId: Id; event: ServerEvent };
  eventJoin: { serverId: Id; eventId: Id; userId: Id };
  eventQuit: { serverId: Id; eventId: Id; userId: Id };
  serverJoin: Server;
  serverUpdate: Server;
  serverLeave: { serverId: Id };
  threadDelete: { threadId: Id; channelId: Id };
  messagePin: { channelId: Id; messageId: Id };
  messageUnpin: { channelId: Id; messageId: Id };
  threadUpdate: { id: Id; name: string; [champ: string]: unknown };
  voiceJoin: { channelId: Id; userId: Id; state: VoiceState };
  voiceUpdate: { channelId: Id; userId: Id; state: VoiceState; before: VoiceState };
  voiceLeave: { channelId: Id; userId: Id };
  /** `id` : celui que `play` a rendu. */
  audioEnd: { id: Id; channelId: Id; finished: boolean };
  timer: { id: string; data: any; at: number };
  typing: { channelId: Id; userId: Id; until: number };
  attachment: { attachmentId: Id };
  connection: { state: string };
  interaction: Interaction;
  error: Error;
  stop: number | null;
}

export interface Playing { id: Id; channelId: Id; positionMs: number; durationMs: number; paused: boolean }

export class DeclinedError extends Error {}

export class Interaction {
  readonly bot: Bot;
  readonly id: Id;
  readonly type: "command" | "autocomplete" | "component" | "form";
  readonly userId: Id;
  readonly channelId: Id;
  readonly serverId: Id | null;
  readonly permissions: Permission[];
  readonly command?: string;
  readonly path?: string[];
  readonly options: Record<string, any>;
  /** Menu : la liste des choix. Formulaire : `{ idDuChamp: valeur }`. */
  readonly values: any;
  readonly attachments?: Attachment[];
  readonly focused?: string;
  readonly targetId?: Id;
  readonly target?: { id: Id; authorId: Id; content: string; trusted?: boolean };
  readonly messageId?: Id;
  readonly componentId?: string;
  readonly formId?: string;
  readonly ephemeral?: boolean;
  answered: boolean;
  reply(m: Body | (MessageBody & { ephemeral?: boolean })): Promise<Message | { id: Id; ephemeral: true }>;
  wait(): Promise<unknown>;
  done(): Promise<unknown>;
  update(m: Body): Promise<unknown>;
  remove(id?: Id): Promise<unknown>;
  form(form: { id: string; title: string; components: Component[] }): Promise<unknown>;
  suggest(list: (string | number | Choice)[]): Promise<unknown>;
  /** Attend le clic suivant de cette personne sur ce message ; `null` si le temps passe. */
  next(messageId: Id, options?: { id?: string; time?: number }): Promise<Interaction | null>;
  fail(message: string): Promise<unknown>;
}

type Handler = (i: Interaction) => unknown;
type Key = string | RegExp;

export class Bot extends EventEmitter {
  constructor(options?: { dir?: string; name?: string; program?: string; join?: string; relay?: string });
  me: { userId: Id; [champ: string]: unknown } | null;
  servers: Map<Id, Server>;
  store: { get(key: string): Promise<any>; set(key: string, value: unknown): Promise<unknown>; delete(key: string): Promise<unknown>; keys(): Promise<string[]> };
  on<E extends keyof Events>(event: E, f: (e: Events[E]) => unknown): this;
  command(name: string, description: string, handler: Handler, suggest?: Handler): this;
  command(command: Command, handler: Handler, suggest?: Handler): this;
  userCommand(name: string, handler: Handler, more?: { permissions?: Permission[]; dm?: boolean; cooldown?: number }): this;
  messageCommand(name: string, handler: Handler, more?: { permissions?: Permission[]; dm?: boolean; cooldown?: number }): this;
  component(id: Key, handler: Handler): this;
  form(id: Key, handler: Handler): this;
  start(): Promise<unknown>;
  stop(): void;
  call(method: string, params?: object): Promise<any>;
  send(channelId: Id, m: Body): Promise<Message>;
  edit(channelId: Id, messageId: Id, m: Body): Promise<Message>;
  remove(channelId: Id, messageId: Id): Promise<unknown>;
  removeMany(channelId: Id, messageIds: Id[]): Promise<number>;
  react(channelId: Id, messageId: Id, emoji: string): Promise<unknown>;
  unreact(channelId: Id, messageId: Id, emoji: string, userId?: Id): Promise<unknown>;
  event(serverId: Id, event: { name: string; text?: string; channelId?: Id | null; place?: string; startsAt: number | Date; endsAt?: number | Date | null }): Promise<ServerEvent>;
  closePoll(channelId: Id, messageId: Id): Promise<unknown>;
  poll(channelId: Id, poll: { question: string; options: string[]; multi?: boolean; durationHours?: number | null }): Promise<Message>;
  direct(userId: Id, m: Body): Promise<Message>;
  addRole(serverId: Id, userId: Id, roleId: Id): Promise<void>;
  removeRole(serverId: Id, userId: Id, roleId: Id): Promise<void>;
  waitFor<E extends keyof Events>(event: E, test?: (e: Events[E]) => boolean, options?: { time?: number }): Promise<Events[E] | null>;
  waitComponent(messageId: Id, options?: { userId?: Id; id?: string; time?: number }): Promise<Interaction | null>;
  waitForm(formId: string, options?: { userId?: Id; time?: number }): Promise<Interaction | null>;
  every(id: string, ms: number, f: (data: any) => unknown, data?: unknown): this;
  timer(id: string, f: (data: any, timer: { id: string; at: number }) => unknown): this;
  later(id: string, when: number | Date, data?: unknown): Promise<Timer>;
  cancelTimer(id: string): Promise<boolean>;
  play(channelId: Id, file: string, options?: { volume?: number }): Promise<Playing>;
  playVideo(channelId: Id, file: string, options?: { volume?: number; height?: number }): Promise<Playing>;
  playToEnd(channelId: Id, file: string, options?: { volume?: number }): Promise<boolean>;
  /** Ce qui joue, ou `null`. */
  playing(): Promise<Playing | null>;
  pause(): Promise<unknown>;
  resume(): Promise<unknown>;
  stopAudio(): Promise<unknown>;
  leaveVoice(): Promise<unknown>;
}

export function embed(title?: string, description?: string, more?: Embed): Embed;
export function date(when: number | Date, style?: "t" | "T" | "d" | "D" | "f" | "F" | "R"): string;
export function row(...components: Component[]): Component;
export function button(id: string, label: string, style?: "primary" | "secondary" | "success" | "danger", more?: object): Component;
export function link(label: string, url: string): Component;
export function select(id: string, options: (string | object)[], more?: object): Component;
export function text(content: string): Component;
export function container(components: Component[], more?: object): Component;
export function field(label: string, component: Component, description?: string): Component;
export function input(id: string, more?: object): Component;
export function version(program?: string): string;
