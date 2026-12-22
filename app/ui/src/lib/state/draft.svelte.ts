// Modifications en attente d'une page de paramètres (barre « modifications non enregistrées »).
import { getContext, setContext } from "svelte";

/** Copie modifiable d'une valeur ; suit la source tant que rien n'a été changé. */
export class Draft<V extends object> {
  value = $state() as V;
  saving = $state(false);
  private source: () => V;
  private base: string;
  dirty = $derived.by(() => JSON.stringify(this.value) !== JSON.stringify(this.source()));

  constructor(source: () => V) {
    this.source = source;
    this.base = JSON.stringify(source());
    this.value = JSON.parse(this.base);
    $effect(() => {
      const now = JSON.stringify(this.source());
      if (now === this.base) return;
      if (JSON.stringify($state.snapshot(this.value)) === this.base) this.value = JSON.parse(now);
      this.base = now;
    });
  }
  reset() {
    this.value = JSON.parse(JSON.stringify(this.source()));
  }
}

export interface Pending {
  readonly dirty: boolean;
  readonly saving: boolean;
  readonly blocked?: string | null;
  reset: () => void;
  save: () => void;
}

/** Empêche de quitter une page avec des modifications en attente ; la barre se signale alors. */
export class Guard {
  pending = $state.raw<Pending | null>(null);
  nudge = $state(0);
  canLeave = (): boolean => {
    if (!this.pending?.dirty) return true;
    this.nudge++;
    return false;
  };
  /** À appeler dans l'initialisation d'une page. */
  use(draft: Draft<any>, save: () => void, blocked?: () => string | null) {
    const p: Pending = {
      get dirty() {
        return draft.dirty;
      },
      get saving() {
        return draft.saving;
      },
      get blocked() {
        return blocked?.() ?? null;
      },
      reset: () => draft.reset(),
      save,
    };
    $effect(() => {
      this.pending = p;
      return () => {
        if (this.pending === p) this.pending = null;
      };
    });
  }
}

const KEY = Symbol("guard");
export const setGuard = (g: Guard) => setContext(KEY, g);
export const getGuard = () => getContext<Guard>(KEY);
