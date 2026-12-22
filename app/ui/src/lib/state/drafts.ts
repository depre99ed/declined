// Brouillons par conversation : texte, mentions choisies, fichiers, réponse. En mémoire seulement, oubliés
// au verrouillage.
import type { Message } from "../api/types";
import type { LocalFile } from "../util/files";

export interface Draft {
  text: string;
  /** Ce qui est écrit (« @Élodie ») → ce qui part (« <@…> ») : sans lui, une mention ne prévient personne. */
  tokens: [string, string][];
  files: LocalFile[];
  replyTo: Message | null;
  once: boolean;
}

const kept = new Map<string, Draft>();
const open = new Map<string, (refused: Draft) => void>();

/** Le message refusé revient devant ce qui a été écrit depuis. */
export function merge(refused: Draft, now: Draft | undefined): Draft {
  if (!now) return refused;
  return {
    text: [refused.text, now.text].filter(Boolean).join("\n"),
    tokens: [...refused.tokens, ...now.tokens],
    files: [...refused.files, ...now.files],
    replyTo: now.replyTo ?? refused.replyTo,
    once: refused.once || now.once,
  };
}

export const drafts = {
  get: (channelId: string) => kept.get(channelId),
  keep(channelId: string, d: Draft) {
    if (d.text || d.files.length || d.replyTo) kept.set(channelId, d);
    else kept.delete(channelId);
  },
  /** Zone de saisie affichée pour cette conversation. */
  attach(channelId: string, take: (refused: Draft) => void): () => void {
    open.set(channelId, take);
    return () => {
      if (open.get(channelId) === take) open.delete(channelId);
    };
  },
  /** Envoi refusé : rien n'est perdu, même si on a changé de conversation entre-temps. */
  giveBack(channelId: string, refused: Draft) {
    const take = open.get(channelId);
    if (take) take(refused);
    else kept.set(channelId, merge(refused, kept.get(channelId)));
  },
  prune(visible: (channelId: string) => boolean) {
    for (const id of [...kept.keys()]) if (!visible(id)) kept.delete(id);
  },
  clear: () => kept.clear(),
};
