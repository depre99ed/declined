// Défilement d'une longue conversation, processeur ralenti 4 fois :  node tests/mobile/fluide.mjs
import path from "node:path";
import { serve, chrome, open, PHONE } from "./banc.mjs";
const srv = await serve(path.resolve(import.meta.dirname, "../.."), 5316);
const browser = await chrome();
const page = await open(browser, srv, { context: PHONE, insets: { top: 52, bottom: 24 }, frozen: false, still: false });
// Une vraie longue conversation : 400 messages de deux lignes, envoyés comme par la zone de saisie.
await page.app(async ({ nav, core }) => {
  nav.openChannel("s_copains", "c_medias");
  await new Promise((r) => setTimeout(r, 600));
  await Promise.all(Array.from({ length: 400 }, (_, i) => core.send("c_medias", `Message **${i}** avec un peu de texte, pour faire deux lignes sur un téléphone de cette largeur.`)));
});
const c = await page.context().newCDPSession(page);
await c.send("Performance.enable");
const busy = async () => (await c.send("Performance.getMetrics")).metrics.find((m) => m.name === "ScriptDuration").value;
// Les accusés d'envoi des 400 messages occupent la page un moment : on mesure le défilement, pas eux.
for (let i = 0, last = await busy(); i < 120; i++) {
  await page.waitForTimeout(1000);
  const now = await busy();
  if (now - last < 0.05) break;
  last = now;
  if (i === 119) throw new Error("la page ne se calme pas");
}
await c.send("Emulation.setCPUThrottlingRate", { rate: 4 });
const run = page.evaluate(() => new Promise((done) => {
  const t = [];
  let last = performance.now();
  const end = last + 3000;
  const f = (n) => { t.push(n - last); last = n; n < end ? requestAnimationFrame(f) : done(t.slice(1).sort((a, b) => a - b)); };
  requestAnimationFrame(f);
}));
for (let i = 0; i < 5; i++) await c.send("Input.synthesizeScrollGesture", { x: 200, y: 400, yDistance: i % 2 ? -1500 : 1500, speed: 3000, gestureSourceType: "touch" });
const t = await run;
const n = await page.locator(".msg").count();
if (n < 300) throw new Error(`seulement ${n} messages : la mesure ne vaut rien`);
console.log(`${n} messages affichés, ${t.length} images : médiane ${t[t.length >> 1].toFixed(1)} ms, 95e centile ${t[Math.floor(t.length * 0.95)].toFixed(1)} ms, pire ${t.at(-1).toFixed(0)} ms`);
await browser.close();
process.exit(0);
