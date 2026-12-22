// Copie de texte. Avec « Protéger ce que tu copies », c'est la coque qui écrit dans le presse-papiers :
// elle seule peut demander à Windows de ne pas garder ce texte dans son historique.
import { core } from "../state/core.svelte";

export async function copyText(text: string): Promise<boolean> {
  try {
    await core.backend.copyText({ text, guard: core.settings?.clipboardGuard ?? true });
    return true;
  } catch {
    return false;
  }
}

/** Ctrl+C et Ctrl+X dans la fenêtre suivent le même chemin. */
export function guardClipboard(): () => void {
  const onCopy = (e: ClipboardEvent) => {
    if (e.defaultPrevented || !core.settings?.clipboardGuard) return;
    const el = document.activeElement;
    const field = el instanceof HTMLTextAreaElement || el instanceof HTMLInputElement ? el : null;
    const text = field ? field.value.slice(field.selectionStart ?? 0, field.selectionEnd ?? 0) : (document.getSelection()?.toString() ?? "");
    if (!text) return;
    e.preventDefault();
    void copyText(text);
    if (e.type === "cut") document.execCommand("delete");
  };
  document.addEventListener("copy", onCopy);
  document.addEventListener("cut", onCopy);
  return () => {
    document.removeEventListener("copy", onCopy);
    document.removeEventListener("cut", onCopy);
  };
}
