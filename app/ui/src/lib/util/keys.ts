// Raccourcis clavier : lecture d'un événement et affichage en français.
const NAMES: Record<string, string> = {
  Space: "Space", Enter: "Enter", Tab: "Tab", Backspace: "Backspace", Delete: "Delete", Insert: "Insert", Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown",
  ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right", CapsLock: "CapsLock", Backquote: "Backquote", Minus: "Minus", Equal: "Equal", IntlBackslash: "IntlBackslash",
};
const FR: Record<string, string> = {
  Ctrl: "Ctrl", Alt: "Alt", Shift: "Maj", Super: "Windows", Space: "Espace", Enter: "Entrée", Backspace: "Retour arrière", Delete: "Suppr", Insert: "Inser", Home: "Début", End: "Fin",
  PageUp: "Page préc.", PageDown: "Page suiv.", Up: "Haut", Down: "Bas", Left: "Gauche", Right: "Droite", CapsLock: "Verr. maj", Backquote: "²",
};

export function keyCombo(e: KeyboardEvent): { text: string; modifiers: number } | null {
  if (["Control", "Alt", "Shift", "Meta", "AltGraph"].includes(e.key)) return null;
  // Lettres d'après la touche affichée (clavier AZERTY), le reste d'après sa position.
  let k = "";
  if (/^Key[A-Z]$/.test(e.code)) k = /^[a-z]$/i.test(e.key) ? e.key.toUpperCase() : e.code.slice(3);
  else if (/^Digit\d$/.test(e.code)) k = e.code.slice(5);
  else if (/^Numpad/.test(e.code) || /^F\d{1,2}$/.test(e.code)) k = e.code;
  else k = NAMES[e.code] ?? "";
  if (!k) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean) as string[];
  return { text: [...mods, k].join("+"), modifiers: mods.length };
}

export function comboLabel(combo: string): string {
  return combo
    .split("+")
    .filter(Boolean)
    .map((p) => FR[p] ?? p.replace(/^Numpad/, "Pavé "))
    .join(" + ");
}
