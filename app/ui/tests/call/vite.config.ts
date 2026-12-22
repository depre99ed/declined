// Construction des essais d'appel : l'appli + la page en boucle, servies compilées avec la CSP de Tauri.
// Compilé (et non « npm run dev ») : les essais voient ce qui sera livré, et un fichier modifié pendant
// un essai ne le perturbe pas.
import { fileURLToPath } from "node:url";
import { defineConfig, mergeConfig } from "vite";
import tauri from "../../../src-tauri/tauri.conf.json" with { type: "json" };
import base from "../../vite.config";

const at = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const csp = Object.entries(tauri.app.security.csp).map(([k, v]) => `${k} ${v}`).join("; ");

export default mergeConfig(
  base,
  defineConfig({
    mode: "essai", // les données de démonstration sont écartées de la version livrée
    build: { outDir: at("../../node_modules/.cache/declined-call-tests"), emptyOutDir: true, rollupOptions: { input: { app: at("../../index.html"), loopback: at("./loopback.html") } } },
    preview: { port: 5182, strictPort: true, host: "127.0.0.1", headers: { "Content-Security-Policy": csp } },
  }),
);
