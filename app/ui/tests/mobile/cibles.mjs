// Zones touchables : liste ce qui répond à moins de 40 px de haut ou de large (dessin plus petit permis, pas la zone).
//   node tests/mobile/cibles.mjs
import path from "node:path";
import { serve, chrome, open, PHONE } from "./banc.mjs";
const srv = await serve(path.resolve(import.meta.dirname, "../.."), 5315);
const browser = await chrome();
const GO = {
  accueil: () => {},
  serveur: ({ nav }) => nav.openServer("s_copains"),
  salon: ({ nav }) => nav.openChannel("s_copains", "c_general"),
  message: ({ nav }) => nav.openDm("dm_brindille"),
  amis: ({ nav }) => ((nav.friendsTab = "all"), nav.go({ view: "friends" })),
  ajouter: ({ nav }) => ((nav.friendsTab = "add"), nav.go({ view: "friends" })),
  demandes: ({ nav }) => nav.go({ view: "requests" }),
  boutique: ({ nav }) => nav.go({ view: "shop" }),
  parametres: ({ open }) => void open.openUserSettings(),
  voix: ({ open }) => void open.openUserSettings("voice"),
  securite: ({ open }) => void open.openUserSettings("security"),
  apparence: ({ open }) => void open.openUserSettings("appearance"),
  profil: ({ open }) => void open.openProfileEditor(),
  membres: ({ open }) => void open.openServerSettings("s_copains", "members"),
  roles: ({ open }) => void open.openServerSettings("s_copains", "roles"),
  permissions: ({ open }) => void open.openChannelSettings("c_general"),
  personne: ({ ui }) => ui.openProfile("u_brindille", document.body, "right", "s_copains"),
  appel: ({ call }) => void call.joinChannel("v_general"),
};
for (const [name, go] of Object.entries(GO)) {
  const page = await open(browser, srv, { context: PHONE, insets: { top: 52, bottom: 24 } });
  await page.app(go);
  await page.pass(2500);
  await page.waitForTimeout(300);
  const small = await page.evaluate(() => {
    const out = [];
    for (const el of document.querySelectorAll("button, a[href], input:not([type=file]), [role=switch], label:has(input)")) {
      const r = el.getBoundingClientRect();
      const [cx, cy] = [r.x + r.width / 2, r.y + r.height / 2];
      if (!r.width || cx < 0 || cx > innerWidth || cy < 30 || cy > innerHeight - 30 || el.disabled) continue;
      const hit = (x, y) => { const t = document.elementFromPoint(x, y); return !!t && (el.contains(t) || t.closest("label") === el.closest("label") && !!el.closest("label")); };
      if (!hit(cx, cy)) continue;
      const reach = (dx, dy) => { let n = 0; while (n < 30 && hit(cx + dx * (n + 1), cy + dy * (n + 1))) n++; return n; };
      const h = reach(0, -1) + reach(0, 1) + 1;
      const w = reach(-1, 0) + reach(1, 0) + 1;
      if (h < 40 || w < 40) out.push(`${(el.getAttribute("aria-label") ?? el.textContent.trim()).slice(0, 34) || el.className} ${w}×${h}`);
    }
    return [...new Set(out)].slice(0, 14);
  });
  console.log(name.padEnd(12), small.length ? small.join(" | ") : "tout à 40 px au moins");
  await page.context().close();
}
await browser.close();
process.exit(0);
