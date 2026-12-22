// Essais de la suppression de bruit : l'appli et une page d'essai, compilées et servies avec la CSP de Tauri.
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
    build: { outDir: at("../../node_modules/.cache/declined-denoise-tests"), emptyOutDir: true, rollupOptions: { input: { app: at("../../index.html"), page: at("./page.html") } } },
    preview: { port: 5186, strictPort: true, host: "127.0.0.1", headers: { "Content-Security-Policy": csp } },
  }),
);
