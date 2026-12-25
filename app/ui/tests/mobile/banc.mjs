// Banc d'essai de l'interface : la démonstration (mock.ts) dans un Chrome sans fenêtre et muet, sur 127.0.0.1.
// Heure figée, hasard semé : deux passages donnent la même image, au pixel près.
import { readFile } from "node:fs/promises";
import { build } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { chromium } from "playwright-core";
import http from "node:http";
import path from "node:path";
import os from "node:os";
import { existsSync } from "node:fs";
import { pathToFileURL } from "node:url";

const NOW = new Date("2026-03-14T15:00:00").getTime();

/** Donne aux essais les modules de l'appli (navigation, fenêtres…) : seulement dans cette compilation-là. */
const expose = {
  name: "banc",
  enforce: "pre",
  transform(code, id) {
    if (!/src[\\/]main\.ts$/.test(id)) return;
    return `import { nav } from "./lib/state/nav.svelte"; import { ui } from "./lib/state/ui.svelte"; import { core } from "./lib/state/core.svelte"; import * as open from "./lib/open"; import { onboarding } from "./lib/state/onboarding.svelte"; import { call } from "./lib/call/call.svelte";\n${code}\nwindow.__banc = { nav, ui, core, open, call, onboarding };`;
  },
};

const TYPES = { html: "text/html", js: "text/javascript", css: "text/css", svg: "image/svg+xml", wasm: "application/wasm", webp: "image/webp", png: "image/png", woff2: "font/woff2" };

/** Même traitement des styles que vite.config.ts, si cette version de l'appli en a un. */
async function postcss(root) {
  const file = path.join(root, "hover.mjs");
  if (!existsSync(file)) return undefined;
  const { hoverOnly } = await import(pathToFileURL(file).href);
  return { postcss: { plugins: [hoverOnly()] } };
}

/** `real` : vrai petit serveur sur 127.0.0.1 (les modules audio ne passent pas par `route`). Sinon, aucun port ouvert. */
export async function serve(root, port, { real = false } = {}) {
  const outDir = path.join(os.tmpdir(), `declined-banc-${port}`);
  await build({ root, mode: "development", configFile: false, plugins: [expose, svelte()], css: (await postcss(root)), logLevel: "error", build: { outDir, emptyOutDir: true, minify: false, target: "es2022", cssCodeSplit: false } });
  // Aucun serveur, aucun port : Chrome reçoit les fichiers directement (voir `open`).
  const cache = new Map();
  const read = async (url) => {
    const name = decodeURIComponent(new URL(url).pathname).replace(/\/$/, "/index.html");
    if (!cache.has(name)) cache.set(name, await readFile(path.join(outDir, name)).catch(() => null));
    const body = cache.get(name);
    return body ? { status: 200, contentType: TYPES[path.extname(name).slice(1)] ?? "application/octet-stream", body } : { status: 404, body: "" };
  };
  const url = `http://127.0.0.1:${port}/`;
  if (!real) return { url, read, close: () => {} };
  const server = http.createServer(async (req, res) => {
    const f = await read(url + req.url.slice(1));
    res.writeHead(f.status, { "content-type": f.contentType ?? "text/plain" }).end(f.body);
  });
  await new Promise((r) => server.listen(port, "127.0.0.1", r));
  return { url, real, read, close: () => server.close() };
}

export const chrome = (more = []) =>
  chromium.launch({
    channel: "chrome",
    headless: true,
    args: ["--mute-audio", "--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", "--disable-background-networking", "--hide-scrollbars", ...more],
  });

export const PHONE = { viewport: { width: 411, height: 914 }, deviceScaleFactor: 2.625, isMobile: true, hasTouch: true };

/** `insets` : encoches du téléphone, telles que l'appli Android les annonce. */
export async function open(browser, srv, { context = {}, query = "", insets = null, frozen = true, still = true } = {}) {
  const ctx = await browser.newContext({ locale: "fr-FR", timezoneId: "Europe/Paris", colorScheme: "dark", reducedMotion: still ? "reduce" : "no-preference", ...context });
  if (!srv.real) await ctx.route("**/*", async (r) => (r.request().url().startsWith(srv.url) ? r.fulfill(await srv.read(r.request().url())) : r.abort()));
  const page = await ctx.newPage();
  page.errors = [];
  page.on("pageerror", (e) => page.errors.push(String(e)));
  page.on("console", (m) => m.type() === "error" && page.errors.push(m.text()));
  if (frozen) await page.clock.install({ time: NOW });
  await page.addInitScript(() => {
    localStorage.setItem("declined.callIpNotice2", "1"); // l'avertissement a son propre écran
    let s = 42;
    Math.random = () => (s = (s * 48271) % 2147483647) / 2147483647;
  });
  if (insets)
    await page.addInitScript((i) => {
      const put = () => {
        const r = document.documentElement?.style;
        if (!r) return requestAnimationFrame(put);
        r.setProperty("--native-top", i.top + "px");
        r.setProperty("--native-bottom", i.bottom + "px");
      };
      put();
    }, insets);
  await page.goto(srv.url + query);
  page.pass = async (ms = 700) => {
    if (frozen) await page.clock.runFor(ms);
    await page.waitForTimeout(frozen ? 60 : ms);
  };
  /** Agit sur l'appli par ses propres modules : `page.app(({ nav }) => nav.openDm("…"))`. */
  page.app = (fn, arg) => page.evaluate(([src, a]) => (0, eval)(`(${src})`)(window.__banc, a), [fn.toString(), arg]);
  await page.waitForLoadState("networkidle").catch(() => {});
  await page.evaluate(() => document.fonts.ready);
  await page.pass(1500);
  return page;
}
