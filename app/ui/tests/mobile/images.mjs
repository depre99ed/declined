// Images et vidéos dans la conversation : jamais coupées, jamais étirées, quel que soit l'écran.
//   node tests/mobile/images.mjs <dossier des captures> [racine de l'interface]
import { mkdirSync } from "node:fs";
import path from "node:path";
import { serve, chrome, open, PHONE } from "./banc.mjs";

const [out, root = ".", port = 5321] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const FORMATS = { "16-9": [1920, 1080], "9-16": [1080, 1920], "4-3": [4000, 3000], carre: [1000, 1000], panorama: [6000, 1200], petite: [120, 90], "haute-etroite": [400, 3000] };
const SCREENS = { "tel-411": { ...PHONE }, "tel-360": { ...PHONE, viewport: { width: 360, height: 780 } }, "pc-1280": { viewport: { width: 1280, height: 900 } } };

const srv = await serve(path.resolve(root), Number(port));
const browser = await chrome();
let bad = 0;
const CASES = [
  ...[["connue", true], ["inconnue", false], ["video", true, "video/mp4"]].flatMap(([kind, known, mime]) => Object.entries(FORMATS).map(([name, [w, h]]) => ({ name: `${kind} ${name}`, pics: [[w, h, known, mime]] }))),
  ...[2, 3, 4, 5, 7].map((n) => ({ name: `grille de ${n}`, pics: Array.from({ length: n }, (_, i) => [...(i % 2 ? [1080, 1920] : [1920, 1080]), true]) })),
];
const check = async ([screen, context]) => {
  const page = await open(browser, srv, { context });
  await page.app(({ core, nav }, cases) => {
    const pic = (w, h) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="100%" height="100%" fill="#3b6ea5"/><rect x="2%" y="2%" width="96%" height="96%" fill="none" stroke="#fff" stroke-width="${Math.min(w, h) / 25}"/><circle cx="50%" cy="50%" r="${Math.min(w, h) / 4}" fill="#f2c14e"/></svg>`);
    const all = core.backend.messages;
    const model = Object.values(all).flat().find((m) => m.kind === "default" && !m.poll && !m.attachments.length);
    all.c_general = cases.map((c, i) => ({ ...structuredClone(model), id: `essai${i}`, channelId: "c_general", content: c.name, reactions: [], replyTo: undefined, createdAt: Date.now() - 6e5 + i, attachments: c.pics.map(([w, h, known, mime = "image/png"], j) => ({ id: `a${i}_${j}`, name: "photo.png", size: 5e5, mime, ...(known ? { width: w, height: h } : {}), state: "available", progress: 1, preview: { id: `b${i}_${j}`, url: pic(w, h), mime: "image/png" } })) }));
    nav.openChannel("s_copains", "c_general");
  }, CASES);
  await page.pass(1500);
  for (const [i, c] of CASES.entries()) {
    const row = page.locator(".msg", { hasText: new RegExp(`${c.name}(?!\\w)`) }).first();
    const [w, h] = c.pics[0];
    let boxes = [];
    try {
      await row.scrollIntoViewIfNeeded({ timeout: 3000 });
      await page.pass(400);
      boxes = await row.evaluate((m) => [...m.querySelectorAll(".img, .video")].map((b) => {
        const r = b.getBoundingClientRect();
        let right = innerWidth;
        for (let p = b.parentElement; p; p = p.parentElement) if (getComputedStyle(p).overflowX !== "visible") right = Math.min(right, p.getBoundingClientRect().right);
        return { w: r.width, h: r.height, cut: Math.round(r.right - right) };
      }));
      if (/16-9|9-16|panorama|grille/.test(c.name)) await row.screenshot({ path: path.join(out, `${screen}-${c.name.replaceAll(" ", "-")}.png`) });
    } catch {}
    const whole = (b) => b.cut <= 1 && (c.pics.length > 1 ? b.w > 40 && b.h > 40 : Math.abs(b.w / (w / h) - b.h) <= 1.5);
    const ok = boxes.length === c.pics.length && boxes.every(whole);
    if (!ok) bad++;
    console.log(ok ? "ok   " : "ÉCHEC", screen, c.name, boxes.map((b) => `${Math.round(b.w)}x${Math.round(b.h)}${b.cut > 1 ? ` (coupée de ${b.cut})` : ""}`).join(" ") || "absente");
  }
  if (page.errors.length) console.log("erreurs", screen, page.errors.slice(0, 2));
};
await Promise.all(Object.entries(SCREENS).map(check));
await browser.close();
srv.close();
console.log(bad ? `${bad} défaut(s)` : "tout est entier");
process.exit(bad ? 1 : 0);
