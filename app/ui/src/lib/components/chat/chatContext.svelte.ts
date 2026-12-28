// Contexte partagé par une conversation affichée (colonne principale ou panneau de fil).
import { getContext, setContext } from "svelte";
import type * as T from "../../api/types";
import type { LocalFile } from "../../util/files";
import { core } from "../../state/core.svelte";

export class ChatCtx {
  channelId: string;
  serverId: string | null;
  dm?: T.DmChannel;
  channel?: T.Channel;
  thread?: T.Thread;
  inPanel: boolean;
  /** Premier message d'un sujet, montré au-dessus de son fil : ni réponse directe ni carte du fil. */
  starter: boolean;
  replyTo = $state<T.Message | null>(null);
  replyMention = $state(true);
  editing = $state<string | null>(null);
  /** Dernier message atteint au clavier. */
  focused = $state<string | null>(null);
  /** Message dont la barre d'actions reste visible (menu ou sélecteur ouvert). */
  pinnedHover = $state<string | null>(null);
  /** Sélecteur de réaction ouvert pour un message. */
  reactPicker = $state<{ messageId: string; anchor: HTMLElement; burst?: boolean } | null>(null);
  composer: { insert: (text: string) => void; focus: () => void; addFiles: (files: LocalFile[]) => void } | null = null;

  constructor(init: { channelId: string; serverId: string | null; dm?: T.DmChannel; channel?: T.Channel; thread?: T.Thread; inPanel?: boolean; starter?: boolean }) {
    this.channelId = init.channelId;
    this.serverId = init.serverId;
    this.dm = init.dm;
    this.channel = init.channel;
    this.thread = init.thread;
    this.inPanel = init.inPanel ?? false;
    this.starter = init.starter ?? false;
  }

  /** Ai-je ce droit ici ? (toujours en privé ; dans un serveur, exceptions du salon comprises) */
  can(perm: T.Permission): boolean {
    return !this.serverId || core.canIn(this.channelId, perm);
  }
}

const KEY = Symbol("chat");
export const setChat = (c: ChatCtx) => setContext(KEY, c);
export const getChat = () => getContext<ChatCtx>(KEY);
