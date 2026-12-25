import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { hoverOnly } from "./hover.mjs";

// Tauri attend un port fixe et ne doit pas masquer les erreurs Rust.
export default defineConfig({
  plugins: [svelte()],
  css: { postcss: { plugins: [hoverOnly()] } },
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: {
    target: "es2022",
    cssCodeSplit: false,
    sourcemap: false,
    chunkSizeWarningLimit: 900,
  },
});
