// Copie de texte. Avec « Protéger ce que tu copies », c'est la coque qui écrit dans le presse-papiers :
// elle seule peut demander à Windows de ne pas garder ce texte dans son historique.
import { core, errorText } from "../state/core.svelte";
import { ui } from "../state/ui.svelte";

/** `false` : rien n'a été copié, et la personne vient d'en être prévenue. */

export async function copyText(text: string): Promise<boolean> {
  try {
    await core.backend.copyText({ text, guard: core.settings?.clipboardGuard ?? true });
    return true;
  } catch (e) {
    ui.toast("error", errorText(e));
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
    const [from, to] = [field?.selectionStart, field?.selectionEnd];
    void copyText(text).then((ok) => {
      // Couper n'efface qu'une fois la copie faite, et seulement si la sélection n'a pas bougé entre-temps.
      const same = document.activeElement === el && (!field || (field.selectionStart === from && field.selectionEnd === to));
      if (ok && e.type === "cut" && same) document.execCommand("delete");
    });
  };
  document.addEventListener("copy", onCopy);
  document.addEventListener("cut", onCopy);
  return () => {
    document.removeEventListener("copy", onCopy);
    document.removeEventListener("cut", onCopy);
  };
}
