// Captures de l'interface de téléphone :  node tests/mobile/telephone.mjs <dossier des images> [écran,écran…] [LxH] [--police=1.3] [--sombre]
import { mkdirSync } from "node:fs";
import path from "node:path";
import { serve, chrome, open, PHONE } from "./banc.mjs";

const args = process.argv.slice(2);
const opt = (n) => args.find((a) => a.startsWith("--" + n))?.split("=")[1] ?? (args.includes("--" + n) ? "1" : null);
const [out, names, size] = args.filter((a) => !a.startsWith("--"));
mkdirSync(out, { recursive: true });

const general = (p) => p.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
const dm = (p) => p.app(({ nav }) => nav.openDm("dm_brindille"));
const tap = (sel) => async (p) => p.locator(sel).first().tap();
const then = (...steps) => async (p) => {
  for (const s of steps) {
    await s(p);
    await p.pass(900);
  }
};
const long = (sel, last) => async (p) => {
  const el = last ? p.locator(sel).last() : p.locator(sel).first();
  const b = await el.boundingBox();
  const c = await p.context().newCDPSession(p);
  const at = [{ x: b.x + Math.min(b.width / 2, 120), y: b.y + b.height / 2 }];
  await c.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at });
  await p.pass(600);
  await c.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
};
const modal = (name, ...a) => (p) => p.app(({ open }, [n, a]) => void open[n](...a), [name, a]);
const list = (id) => (p) => p.app(({ nav }, id) => nav.openServer(id), id);

export const SCREENS = {
  accueil: async () => {},
  serveur: list("s_copains"),
  homelab: list("s_homelab"),
  serveurs: tap('[aria-label="Ajouter un serveur"]'),
  "feuille-serveur": then(list("s_copains"), tap(".panel .name")),
  "appui-long-salon": then(list("s_copains"), long(".panel .item .link")),
  "appui-long-serveur": long('.rail [aria-label^="HomeLab"]'),
  salon: general,
  "salon-vide": (p) => p.app(({ nav }) => nav.openChannel("s_homelab", "c_reseau")),
  message: dm,
  "appui-long-message": then(general, long(".msg", true)),
  plus: then(general, tap(".composer .plus")),
  emojis: then(general, tap('[aria-label="Émojis et autocollants"]')),
  autocollants: then(general, tap('[aria-label="Émojis et autocollants"]'), tap('.seg button:nth-child(2)')),
  details: then(general, tap(".who")),
  multimedia: then(general, tap(".who"), tap('[data-tab="media"]')),
  epingles: then(general, tap(".who"), tap('[data-tab="pins"]')),
  fils: then(general, tap(".who"), tap('[data-tab="threads"]')),
  fichiers: then(general, tap(".who"), tap('[data-tab="files"]')),
  "details-mp": then(dm, tap("header .who")),
  muet: then(general, tap(".who"), tap('[aria-label="Rendre le salon muet"]')),
  recherche: then(list("s_copains"), tap(".tools .wide")),
  "recherche-mot": then(list("s_copains"), tap(".tools .wide"), (p) => p.fill(".field input", "de"), async (p) => p.pass(900)),
  "recherche-accueil": tap('[aria-label="Rechercher"]'),
  "nouveau-message": tap('[aria-label="Nouveau message"]'),
  "mon-profil": tap('[aria-label="Mon profil"]'),
  statut: then(tap('[aria-label="Mon profil"]'), tap(".body > .name")),
  notifications: tap('.bell'),
  profil: then(general, (p) => p.app(({ ui }) => ui.openProfile("u_brindille", document.body, "right", "s_copains"))),
  demandes: (p) => p.app(({ nav }) => nav.go({ view: "requests" })),
  "ajouter-amis": (p) => p.app(({ nav }) => ((nav.friendsTab = "add"), nav.go({ view: "friends" }))),
  amis: (p) => p.app(({ nav }) => ((nav.friendsTab = "all"), nav.go({ view: "friends" }))),
  forum: async (p) => { await p.app(async ({ core, nav }) => { const c = await core.backend.createChannel({ serverId: "s_copains", name: "idées", kind: "text", categoryId: "k_textes", private: false, forum: true }); setTimeout(() => nav.openChannel("s_copains", c.id), 300); }); await p.pass(800); },
  vocal: (p) => p.app(({ nav }) => nav.openChannel("s_copains", "v_general")),
  appel: async (p) => { await p.app(({ call }) => void call.joinChannel("v_general")); await p.pass(3000); },
  "appel-mp": async (p) => { await dm(p); await p.app(({ call }) => void call.startDm("dm_brindille", false)); await p.pass(3000); },
  bandeau: async (p) => { await p.app(({ call }) => void call.joinChannel("v_general")); await p.pass(3000); await p.evaluate(() => window.__declinedBack()); },
  "appel-options": async (p) => { await p.app(({ call }) => void call.joinChannel("v_general")); await p.pass(3000); await p.locator(".handle").last().tap(); },
  "table-de-sons": async (p) => { await p.app(({ call }) => void call.joinChannel("v_general")); await p.pass(3000); await p.locator('[aria-label="Table de sons"]').tap(); },
  "vocal-vide": (p) => p.app(({ nav }) => nav.openChannel("s_copains", "v_afk")),
  "appel-seul": async (p) => { await p.app(({ call }) => void call.joinChannel("v_afk")); await p.pass(3000); },
  "appel-entrant": (p) => p.evaluate(() => window.__declinedMock.incomingCall("dm_brindille", false)),
  parametres: modal("openUserSettings"),
  compte: modal("openUserSettings", "account"),
  confidentialite: modal("openUserSettings", "privacy"),
  securite: modal("openUserSettings", "security"),
  reseau: modal("openUserSettings", "network"),
  voix: modal("openUserSettings", "voice"),
  apparence: modal("openUserSettings", "appearance"),
  "reglage-notifications": modal("openUserSettings", "notifications"),
  avance: modal("openUserSettings", "advanced"),
  autres: modal("openUserSettings", "about"),
  "profil-editeur": modal("openProfileEditor"),
  "reglages-serveur": modal("openServerSettings", "s_copains"),
  "reglages-serveur-bas": then(modal("openServerSettings", "s_copains"), (p) => p.evaluate(() => document.querySelector(".m-list").scrollTo(0, 9999))),
  "serveur-general": modal("openServerSettings", "s_copains", "profile"),
  "serveur-emojis": modal("openServerSettings", "s_copains", "emojis"),
  "serveur-membres": modal("openServerSettings", "s_copains", "members"),
  "serveur-roles": modal("openServerSettings", "s_copains", "roles"),
  "serveur-invitations": modal("openServerSettings", "s_copains", "invites"),
  "serveur-journal": modal("openServerSettings", "s_copains", "audit"),
  "serveur-sons": modal("openServerSettings", "s_copains", "sounds"),
  "reglages-salon": modal("openChannelSettings", "c_general"),
  "creer-salon": modal("openCreateChannel", "s_copains"),
  "ajouter-serveur": modal("openAddServer"),
  inviter: then(list("s_copains"), tap('[aria-label="Inviter des amis"]')),
  boutique: async (p) => { await p.app(({ nav }) => nav.go({ view: "shop" })); await p.waitForTimeout(1200); },
};
const review = (p) => p.app(({ onboarding }) => void (onboarding.review = true));
const press = (name) => async (p) => p.getByRole("button", { name }).first().tap();
const next = async (p) => { for (let i = 0; i < 12; i++) { const b = p.getByRole("button", { name: "Suivant" }); if (!(await b.count())) return; await b.tap(); await p.pass(400); } };
const create = then(
  press("Créer mon identité"),
  async (p) => {
    if (await p.getByRole("button", { name: "Plus tard" }).count()) await p.getByRole("button", { name: "Plus tard" }).tap(), await p.pass(400);
    await p.locator("input").nth(0).fill("Alice");
    await p.locator("input").nth(1).fill("alice");
    await p.locator("input").nth(2).fill("un mot de passe assez long");
    await p.locator("input").nth(3).fill("un mot de passe assez long");
  },
);
const fresh = (...steps) => ({ query: "?phase=no_vault", steps: then(...steps) });
const FIRST = {
  "pl-creer": fresh(press("Créer mon identité")),
  "pl-secours": fresh(create, press("Créer mon identité")),
  "pl-preset": fresh(create, press("Créer mon identité"), press("Plus tard")),
  "pl-detail": fresh(create, press("Créer mon identité"), press("Plus tard"), press("Régler en détail")),
  "pl-fin": fresh(create, press("Créer mon identité"), press("Plus tard"), press("Régler en détail"), next),
  "pl-relais": fresh(create, press("Créer mon identité"), press("Plus tard"), press("Terminer")),
  "pl-restaurer": fresh(press("Restaurer un fichier de secours")),
  "pl-rejoindre": fresh(press("J'utilise déjà Declined sur un autre appareil")),
  preset: review,
  "preset-detail": then(review, press("Régler en détail")),
  appareils: modal("openUserSettings", "devices"),
};
const PHASES = { verrou: "?phase=locked", "premier-lancement": "?phase=no_vault" };

const run = async () => {
  const srv = await serve(path.resolve(import.meta.dirname, "../.."), 5313);
  const browser = await chrome();
  const [w, h] = (size ?? "411x914").split("x").map(Number);
  const flat = w > h;
  const all = { ...SCREENS, ...FIRST, ...PHASES };
  const want = names && names !== "tout" ? names.split(",") : Object.keys(all);
  let bad = 0;
  const work = async () => {
    for (let name = want.shift(); name; name = want.shift()) {
      const fr = all[name]?.steps ? all[name] : null;
      const go = fr ? fr.steps : all[name];
      const page = await open(browser, srv, { context: { ...PHONE, viewport: { width: w, height: h } }, query: fr ? fr.query : typeof go === "string" ? go : "", insets: flat ? { top: 0, bottom: 21 } : { top: 52, bottom: 24 } });
      try {
        if (opt("police")) await page.app(({ core }, v) => core.setSettings({ fontScale: Number(v) }), opt("police")).catch(() => {});
        if (opt("sombre")) await page.app(({ core }) => core.setSettings({ theme: "dark" })).catch(() => {});
        await page.pass(400);
        if (typeof go !== "string") await go(page);
        await page.pass(1500);
        await page.app(({ ui }) => (ui.toasts = [])).catch(() => {}); // le module audio ne se charge pas sans serveur (voir gestes.mjs)
      } catch (e) {
        bad++;
        console.log("ÉCHEC", name, e.message.split("\n")[0]);
      }
      // Rien ne doit dépasser de l'écran sur le côté.
      const wide = await page.evaluate(() => {
        const W = innerWidth;
        const out = [];
        for (const el of document.querySelectorAll("body *")) {
          const r = el.getBoundingClientRect();
          if (!r.width || !r.height || r.right <= W + 1 || r.left >= W || r.bottom < 0 || r.top > innerHeight) continue;
          let p = el.parentElement, cut = false;
          for (; p && !cut; p = p.parentElement) cut = /auto|scroll|hidden|clip/.test(getComputedStyle(p).overflowX) && p !== document.body && p.id !== "app" && p.getBoundingClientRect().right <= W + 1 && /auto|scroll/.test(getComputedStyle(p).overflowX);
          if (!cut && getComputedStyle(el).position !== "absolute") out.push(`${el.tagName.toLowerCase()}.${String(el.className).slice(0, 40)} (${Math.round(r.right)})`);
        }
        return out.slice(0, 3);
      });
      if (wide.length) console.log("déborde", name, wide.join(" | "));
      if (page.errors.length) console.log("erreurs", name, page.errors.slice(0, 3));
      await page.screenshot({ path: path.join(out, name + ".png"), animations: "disabled", caret: "hide" });
      await page.context().close();
    }
  };
  await Promise.all(Array.from({ length: 4 }, work));
  await browser.close();
  srv.close();
  process.exit(bad ? 1 : 0);
};
await run();
