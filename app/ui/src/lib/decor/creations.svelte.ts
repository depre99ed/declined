// Mes décorations importées : chargées une fois, partagées entre la Boutique et l'éditeur de profil.
import type * as T from "../api/types";
import { core, errorText } from "../state/core.svelte";

class Creations {
  list = $state<T.CustomDecoration[]>([]);
  state = $state<"idle" | "loading" | "ready" | "error">("idle");
  error = $state("");
  private owner: T.Id | null = null;

  async load(force = false) {
    const me = core.me?.userId ?? null;
    if (this.owner !== me) {
      this.list = [];
      this.state = "idle";
      this.owner = me;
    }
    if (!force && (this.state === "loading" || this.state === "ready")) return;
    this.state = "loading";
    try {
      this.list = await core.backend.listDecorations();
      this.state = "ready";
    } catch (e) {
      this.error = errorText(e);
      this.state = "error";
    }
  }

  async import(kind: T.DecorationKind, name: string, path: string): Promise<T.CustomDecoration> {
    const d = await core.backend.importDecoration({ kind, name, path });
    this.list = [d, ...this.list.filter((x) => x.id !== d.id)];
    return d;
  }

  async remove(id: T.Id) {
    await core.backend.deleteDecoration({ id });
    this.list = this.list.filter((x) => x.id !== id);
  }

  find(id: T.Id): T.BlobRef | undefined {
    return this.list.find((d) => d.id === id)?.image;
  }
}
export const creations = new Creations();
