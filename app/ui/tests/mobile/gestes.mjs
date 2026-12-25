// Gestes et parcours du téléphone, pour de vrai (doigts simulés, temps réel) :  node tests/mobile/gestes.mjs
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import encodeQR from "qr";
import { serve, chrome, open, PHONE } from "./banc.mjs";

// Fausse caméra : un QR code, en YUV brut (Y4M).
const CODE = "dcl1ami" + "abcdefghijkmnpqrstuvwxyz23456789".repeat(3);
function camera() {
  const m = encodeQR(CODE, "raw", { border: 4 });
  const [W, H] = [640, 480];
  const k = Math.floor((H - 40) / m.length);
  const [x0, y0] = [(W - m.length * k) >> 1, (H - m.length * k) >> 1];
  const y = Buffer.alloc(W * H, 200);
  for (let r = 0; r < m.length * k; r++) for (let c = 0; c < m.length * k; c++) y[(y0 + r) * W + x0 + c] = m[(r / k) | 0][(c / k) | 0] ? 20 : 235;
  const frame = Buffer.concat([Buffer.from("FRAME\n"), y, Buffer.alloc((W * H) / 2, 128)]);
  const file = path.join(mkdtempSync(path.join(os.tmpdir(), "declined-qr-")), "qr.y4m");
  writeFileSync(file, Buffer.concat([Buffer.from(`YUV4MPEG2 W${W} H${H} F10:1 Ip A1:1 C420jpeg\n`), frame, frame, frame]));
  return file;
}

const srv = await serve(path.resolve(import.meta.dirname, "../.."), 5314, { real: true });
const browser = await chrome([`--use-file-for-fake-video-capture=${camera()}`]);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let failed = 0;

const only = process.argv[2];
async function essai(name, run) {
  if (only && !name.includes(only)) return;
  const page = await open(browser, srv, { context: { ...PHONE, permissions: ["camera", "microphone"] }, insets: { top: 52, bottom: 24 }, frozen: false, still: false });
  const c = await page.context().newCDPSession(page);
  const touch = (type, x, y) => c.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y }] });
  const h = {
    page,
    drag: async (x0, y0, x1, y1, n = 8) => {
      await touch("touchStart", x0, y0);
      for (let i = 1; i <= n; i++) {
        await touch("touchMove", x0 + ((x1 - x0) * i) / n, y0 + ((y1 - y0) * i) / n);
        await wait(16);
      }
      await touch("touchEnd");
      await wait(450);
    },
    hold: async (sel, last) => {
      const el = last ? page.locator(sel).last() : page.locator(sel).first();
      const b = await el.boundingBox();
      await touch("touchStart", b.x + Math.min(100, b.width / 2), b.y + b.height / 2);
      await wait(620);
      await touch("touchEnd");
      await wait(400);
    },
    back: async () => {
      const r = await page.evaluate(() => window.__declinedBack());
      await wait(400);
      return r;
    },
    nav: () => page.app(({ nav }) => ({ opened: nav.opened, route: { ...nav.route }, call: nav.callOpen })),
    seen: (sel) => page.locator(sel).first().isVisible(),
    tap: async (sel) => {
      await page.locator(sel).first().tap();
      await wait(400);
    },
  };
  try {
    await run(h);
    assert.deepEqual(page.errors, []);
    console.log("ok      ", name);
  } catch (e) {
    failed++;
    console.log("ÉCHEC   ", name, "\n   ", String(e.message).split("\n").slice(0, 6).join("\n    "), /gestes\.mjs:\d+/.exec(e.stack)?.[0]);
    await page.screenshot({ path: path.join(os.tmpdir(), "declined-echec.png") });
  }
  await page.context().close();
}

await essai("retour à la racine : rien à fermer", async ({ back }) => assert.equal(await back(), false));

await essai("ouvrir une conversation, revenir, la rouvrir au doigt", async ({ page, nav, drag, back }) => {
  await page.locator(".panel ul .row").first().tap();
  await wait(500);
  assert.equal((await nav()).opened, true);
  assert.equal(Math.round((await page.locator("main.main").boundingBox()).x), 0);
  assert.equal(await back(), true);
  assert.equal(await page.locator("main.main").count(), 0);
  await drag(330, 600, 60, 610); // de la liste vers la gauche
  assert.equal((await nav()).opened, true);
  await drag(60, 300, 340, 310); // et retour
  assert.equal((await nav()).opened, false);
  await drag(330, 600, 60, 610);
  await drag(60, 300, 110, 300, 20); // trop court et lent : elle reste
  assert.equal((await nav()).opened, true);
});

await essai("un défilement vertical ne ferme pas la conversation", async ({ page, nav, drag }) => {
  await page.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
  await wait(700);
  const before = await page.evaluate(() => document.querySelector(".scroller").scrollTop);
  await drag(200, 300, 210, 700, 12);
  assert.ok((await page.evaluate(() => document.querySelector(".scroller").scrollTop)) < before);
  assert.equal((await nav()).opened, true);
});

await essai("appui long : menu du message, sans sélection ; la feuille se ferme en la tirant", async ({ page, hold, drag, seen }) => {
  await page.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
  await wait(700);
  await hold(".msg", true);
  assert.ok(await seen(".sheet"));
  assert.ok(await page.getByText("Copier le texte").isVisible());
  assert.equal(await page.evaluate(() => String(getSelection())), "");
  const b = await page.locator(".sheet").boundingBox();
  await drag(200, b.y + 12, 200, b.y + 260);
  assert.equal(await page.locator(".sheet").count(), 0);
});

await essai("sous-menu : le retour remonte d'un cran", async ({ page, hold, back }) => {
  await page.app(({ nav }) => nav.openServer("s_copains"));
  await wait(300);
  await hold(".panel .item .link");
  await page.getByRole("menuitem", { name: "Rendre le salon muet" }).tap();
  await wait(200);
  assert.ok(await page.getByText("Pendant 1 heure").isVisible());
  assert.equal(await back(), true);
  assert.ok(await page.getByText("Rendre le salon muet").isVisible());
  assert.equal(await back(), true);
  assert.equal(await page.locator(".sheet").count(), 0);
  assert.equal(await back(), false);
});

await essai("glisser un message vers la gauche : répondre", async ({ page, drag }) => {
  await page.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
  await wait(700);
  const b = await page.locator(".msg").last().boundingBox();
  await drag(300, b.y + b.height / 2, 200, b.y + b.height / 2);
  assert.ok(await page.getByText("Réponse à").isVisible());
});

await essai("panneaux de saisie : +, émojis, autocollants, retour", async ({ page, tap, back, nav, seen }) => {
  await page.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
  await wait(700);
  await tap(".composer .plus");
  const plus = (await page.locator('[aria-label="Photos et actions"][role=dialog]').boundingBox()).height;
  await tap('[aria-label="Émojis et autocollants"]');
  const emoji = (await page.locator('[aria-label="Émojis et autocollants"][role=dialog]').boundingBox()).height;
  assert.equal(plus, emoji);
  await tap(".panel .cell");
  assert.equal(await page.evaluate(() => document.activeElement?.tagName !== "TEXTAREA"), true, "le clavier ne doit pas s'ouvrir");
  assert.notEqual(await page.locator(".composer textarea").inputValue(), "");
  assert.equal(await back(), true);
  assert.equal(await seen("[role=dialog]"), false);
  assert.equal((await nav()).opened, true);
  await tap('[aria-label="Envoyer"]');
  assert.equal(await page.locator(".composer textarea").inputValue(), "");
});

await essai("clavier : la zone de saisie reste au-dessus, le panneau prend sa hauteur", async ({ page, tap }) => {
  await page.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
  await wait(700);
  await tap(".composer textarea");
  await page.setViewportSize({ width: 411, height: 914 - 300 });
  await wait(300);
  const box = await page.locator(".composer .box").boundingBox();
  assert.ok(box.y + box.height <= 614 && box.y + box.height > 595, JSON.stringify(box));
  assert.equal(await page.evaluate(() => document.documentElement.hasAttribute("data-keyboard")), true);
  await page.locator(".composer .plus").tap();
  await page.setViewportSize({ width: 411, height: 914 });
  await wait(400);
  assert.equal(Math.round((await page.locator('[aria-label="Photos et actions"][role=dialog]').boundingBox()).height), 300);
});

await essai("un fil : le retour ramène à son salon", async ({ page, back, nav }) => {
  await page.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
  await wait(700);
  await page.app(({ nav, core }) => nav.showThread(Object.values(core.threads).find((t) => t.parentChannelId === "c_general").id));
  await wait(500);
  assert.notEqual((await nav()).route.channelId, "c_general");
  assert.equal(await back(), true);
  assert.equal((await nav()).route.channelId, "c_general");
  assert.equal((await nav()).opened, true);
});

await essai("réglages : page, retour, retour ; modifications non enregistrées", async ({ page, back }) => {
  await page.app(({ open }) => void open.openChannelSettings("c_general"));
  await wait(500);
  await page.locator(".field input").first().fill("nouveau");
  assert.equal(await back(), true);
  assert.ok(await page.getByText("modifications non enregistrées").isVisible());
  await page.getByRole("button", { name: "Réinitialiser" }).tap();
  await wait(200);
  assert.equal(await back(), true);
  assert.equal(await page.locator("[aria-modal]").count(), 0);
});

await essai("appel : avant d'entrer, plein écran, réduit, déplacé, raccroché", async ({ page, tap, back, nav, drag }) => {
  await page.app(({ nav }) => nav.openChannel("s_copains", "v_general"));
  await wait(500);
  await page.getByRole("button", { name: "Rejoindre le salon vocal" }).tap();
  await wait(2500);
  assert.equal((await nav()).call, true);
  assert.equal(await page.locator(".toast.error").count(), 0, "le son doit démarrer");
  await back();
  const a = await page.locator(".float").boundingBox();
  assert.equal(Math.round(a.width), 122);
  await drag(a.x + 60, a.y + 60, 80, 500);
  const b = await page.locator(".float").boundingBox();
  assert.ok(b.x < 40 && b.y > 350, JSON.stringify(b));
  assert.equal((await nav()).call, false, "la déplacer ne l'ouvre pas");
  await wait(1200); // Chrome avale un contact qui suit de trop près un geste lancé
  await tap(".float .hit");
  assert.equal((await nav()).call, true);
  await wait(5600); // les commandes s'effacent, le premier contact les ramène
  assert.ok(await page.locator(".call.quiet").count());
  await page.touchscreen.tap(200, 850);
  await wait(300);
  assert.equal(await page.locator(".call.quiet").count(), 0);
  await tap('[aria-label="Se déconnecter"]');
  await wait(600);
  assert.equal(await page.locator(".float").count(), 0);
  assert.equal((await nav()).call, false);
});

for (const native of [true, false])
  await essai(`QR code lu par la caméra (${native ? "tel quel" : "décodeur embarqué"})`, async ({ page, tap }) => {
    if (!native) await page.evaluate(() => delete window.BarcodeDetector);
    await page.app(({ nav }) => ((nav.friendsTab = "add"), nav.go({ view: "friends" })));
    await wait(500);
    await page.getByRole("button", { name: "Scanner un code" }).tap();
    await page.waitForFunction((c) => [...document.querySelectorAll("input")].some((i) => i.value === c), CODE, { timeout: 8000 });
    await wait(500);
    assert.equal(await page.locator("video").count(), 0, "caméra rendue");
  });

await essai("animations réduites : tout est immédiat", async ({ page, back }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
  await wait(120);
  assert.equal(Math.round((await page.locator("main.main").boundingBox()).x), 0);
  await back();
});

await browser.close();
srv.close();
console.log(failed ? `${failed} échec(s)` : "tout passe");
process.exit(failed ? 1 : 0);
