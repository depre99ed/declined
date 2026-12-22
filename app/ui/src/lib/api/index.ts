// Choix de l'implémentation au démarrage : Tauri si l'appli tourne dans la fenêtre native,
// sinon données de démonstration (développement dans un navigateur).
import type { Backend } from "./backend";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export const isTauri = typeof window !== "undefined" && !!window.__TAURI_INTERNALS__;

export async function createBackend(): Promise<Backend> {
  if (isTauri) {
    const { TauriBackend } = await import("./tauri");
    return new TauriBackend();
  }
  // Écarté de la version livrée : aucune fausse donnée n'y est embarquée.
  if (import.meta.env.MODE === "production") throw new Error("Cette interface ne marche que dans l'appli.");
  const { MockBackend } = await import("./mock");
  return new MockBackend();
}
