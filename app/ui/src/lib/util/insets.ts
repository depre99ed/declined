// Android dessine l'appli sous la barre d'état, l'encoche et la barre de gestes. La coque donne leur taille ;
// `styles/mobile.css` prend la plus grande de cette valeur et de `env(safe-area-inset-*)`.
import { invoke } from "@tauri-apps/api/core";
import { isPhone } from "./platform";

export type Insets = Record<"top" | "right" | "bottom" | "left", number>;

function apply(i: Insets) {
  for (const [k, v] of Object.entries(i)) document.documentElement.style.setProperty(`--native-${k}`, `${v}px`);
}

export function setupInsets() {
  if (!isPhone) return;
  Object.assign(globalThis, { __declinedInsets: apply }); // rappelé par MainActivity à chaque changement
  void invoke<Insets>("phone_insets").then(apply, () => {});
}
