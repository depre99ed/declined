// La version PC ne doit pas bouger d'un pixel :  node tests/mobile/pc.mjs <dossier de référence (app/ui d'avant)> <dossier des images>
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { serve, chrome, open } from "./banc.mjs";

const [ref, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });

export const SCREENS = {
  amis: async () => {},
  "amis-tous": async (p) => p.app(({ nav }) => void (nav.friendsTab = "all")),
  demandes: async (p) => p.app(({ nav }) => nav.go({ view: "requests" })),
  "message-prive": async (p) => p.app(({ nav }) => nav.openDm("dm_brindille")),
  "groupe-emojis": async (p) => {
    await p.app(({ nav, core }) => nav.openDm(core.dms.find((d) => d.kind === "group_dm").id));
    await p.pass();
    await p.click('[aria-label="Sélectionner un emoji"]');
  },
  salon: async (p) => p.app(({ nav }) => nav.openChannel("s_copains", "c_general")),
  "menu-du-serveur": async (p) => {
    await p.app(({ nav }) => nav.openChannel("s_homelab", "c_machine"));
    await p.pass();
    await p.click(".sidebar .header .name");
  },
  "clic-droit-message": async (p) => {
    await p.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
    await p.pass();
    await p.locator('[id^="m"], .msg').last().click({ button: "right" });
  },
  recherche: async (p) => {
    await p.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
    await p.pass();
    await p.fill(".hdr .search input", "de");
    await p.press(".hdr .search input", "Enter");
  },
  epingles: async (p) => {
    await p.app(({ nav }) => nav.openChannel("s_copains", "c_general"));
    await p.pass();
    await p.click('[aria-label="Messages épinglés"]');
  },
  forum: async (p) => p.app(({ nav, core }) => { const s = core.servers.find((x) => x.channels.some((c) => c.forum)); if (s) nav.openChannel(s.id, s.channels.find((c) => c.forum).id); }),
  vocal: async (p) => p.app(({ nav }) => nav.openChannel("s_copains", "v_general")),
  appel: async (p) => { await p.app(({ call }) => void call.joinChannel("v_general")); await p.pass(2500); await p.app(({ nav }) => nav.openChannel("s_copains", "v_general")); },
  profil: async (p) => { await p.app(({ nav }) => nav.openChannel("s_copains", "c_general")); await p.pass(); await p.app(({ ui }) => ui.openProfile("u_brindille", document.querySelector(".main"), "right", "s_copains")); },
  "mon-menu": async (p) => p.click(".bar .me"),
  parametres: async (p) => p.app(({ open }) => void open.openUserSettings()),
  apparence: async (p) => p.app(({ open }) => void open.openUserSettings("appearance")),
  confidentialite: async (p) => p.app(({ open }) => void open.openUserSettings("privacy")),
  voix: async (p) => p.app(({ open }) => void open.openUserSettings("voice")),
  "profil-editeur": async (p) => p.app(({ open }) => void open.openProfileEditor()),
  "reglages-serveur": async (p) => p.app(({ open }) => void open.openServerSettings("s_copains")),
  roles: async (p) => p.app(({ open }) => void open.openServerSettings("s_copains", "roles")),
  "reglages-salon": async (p) => p.app(({ open }) => void open.openChannelSettings("c_general")),
  "creer-salon": async (p) => p.app(({ open }) => void open.openCreateChannel("s_copains")),
  "ajouter-serveur": async (p) => p.app(({ open }) => void open.openAddServer()),
  "recherche-rapide": async (p) => p.click(".sidebar .search"),
  boutique: async (p) => { await p.app(({ nav }) => nav.go({ view: "shop" })); await p.waitForTimeout(1500); },
};
const PHASES = { verrou: "?phase=locked", accueil: "?phase=no_vault" };
const SIZES = [[1280, 800], [760, 700]];

const roots = { avant: ref, apres: path.resolve(import.meta.dirname, "../..") };
const only = process.argv[4]?.split(",");
const browser = await chrome();
const srv = { avant: await serve(roots.avant, 5311), apres: await serve(roots.apres, 5312) };

async function shoot(when, name, go, [w, h]) {
  const page = await open(browser, srv[when], { context: { viewport: { width: w, height: h } }, query: typeof go === "string" ? go : "" });
  if (typeof go !== "string") await go(page).catch((e) => console.log(`${when} ${name} : ${e.message.split("\n")[0]}`));
  await page.pass(1500);
  const png = await page.screenshot({ animations: "disabled", caret: "hide" });
  writeFileSync(path.join(out, `${name}-${w}-${when}.png`), png);
  await page.context().close();
  return png.toString("base64");
}
const judge = await browser.newPage();
const differ = (a, b) =>
  judge.evaluate(
    async ([a, b]) => {
      const px = async (s) => {
        const i = await createImageBitmap(await (await fetch("data:image/png;base64," + s)).blob());
        const c = new OffscreenCanvas(i.width, i.height).getContext("2d");
        c.drawImage(i, 0, 0);
        return c.getImageData(0, 0, i.width, i.height).data;
      };
      const [x, y] = [await px(a), await px(b)];
      if (x.length !== y.length) return 1e9;
      // Compte à part le bruit de rendu des décorations animées (3 niveaux sur 255 au plus, invisible).
      let far = 0;
      let near = 0;
      for (let i = 0; i < x.length; i += 4) {
        const m = Math.max(Math.abs(x[i] - y[i]), Math.abs(x[i + 1] - y[i + 1]), Math.abs(x[i + 2] - y[i + 2]));
        if (m > 3) far++;
        else if (m) near++;
      }
      return far * 1e6 + near;
    },
    [a, b],
  );

// Quelques images d'un même écran diffèrent d'un passage à l'autre (chronomètre, rendu des décorations), avant même
// tout changement : un écran est déclaré identique dès qu'une image « avant » et une image « après » sont les mêmes.
const TRIES = 5;
const work = SIZES.flatMap((size) => [...Object.entries(SCREENS), ...Object.entries(PHASES)].filter(([n]) => !only || only.includes(n)).map(([name, go]) => ({ name, go, size })));
let bad = 0;
let noisy = 0;
let done = 0;
const worker = async () => {
  for (let j = work.shift(); j; j = work.shift()) {
    const seen = { avant: [], apres: [] };
    let best = Infinity;
    for (let t = 0; t < TRIES && best !== 0; t++) {
      for (const when of ["avant", "apres"]) seen[when].push(await shoot(when, j.name, j.go, j.size));
      for (const a of seen.avant) for (const b of seen.apres) if (a === seen.avant.at(-1) || b === seen.apres.at(-1)) best = Math.min(best, await differ(a, b));
    }
    done++;
    const far = Math.floor(best / 1e6);
    if (far) bad++;
    else if (best) noisy++;
    console.log(far ? "DIFFÉRENT" : best ? "bruit    " : "identique", `${j.name}-${j.size[0]}`, far ? `${far} px` : best ? `${best} px à 3/255 au plus` : "");
  }
};
await Promise.all([worker(), worker(), worker()]);
console.log(bad ? `${bad} écran(s) différent(s) sur ${done}` : `${done - noisy} écrans identiques au pixel près, ${noisy} au bruit de rendu près`);
await browser.close();
process.exit(bad ? 1 : 0);
