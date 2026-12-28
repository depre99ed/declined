// Éclats des super réactions. Seulement pour une qui arrive pendant qu'on regarde : ni à l'ouverture d'une
// conversation, ni en rafale, ni animations coupées.
import type * as T from "../api/types";
import { motion } from "../decor/motion.svelte";

const LIFE = 900;
const GAP = 700;
export const reactionKey = (r: T.Reaction) => r.emoji.customId ?? r.emoji.unicode ?? "";

class Bursts {
  list = $state.raw<{ id: number; message: T.Id; key: string }[]>([]);
  private n = 0;
  private last = 0;

  /** Un message change : y a-t-il une super réaction de plus ? */
  changed(before: T.Message | undefined, after: T.Message) {
    if (!before || !motion.allowed) return;
    const had = new Map(before.reactions.map((r) => [reactionKey(r), r.superIds.length]));
    const more = after.reactions.find((r) => r.superIds.length > (had.get(reactionKey(r)) ?? 0));
    if (!more || performance.now() - this.last < GAP) return;
    this.last = performance.now();
    const id = ++this.n;
    this.list = [...this.list.slice(-2), { id, message: after.id, key: reactionKey(more) }];
    setTimeout(() => (this.list = this.list.filter((b) => b.id !== id)), LIFE);
  }
}
export const bursts = new Bursts();
