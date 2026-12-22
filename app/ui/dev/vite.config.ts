// Serveur de la planche contact : port et cache à part pour ne gêner aucun autre serveur.
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
export default defineConfig({ root: ".", plugins: [svelte()], cacheDir: "node_modules/.vite-decor", clearScreen: false, server: { port: 5183, strictPort: true } });
