// Lisibilité calculée : thèmes de l'appli, pseudos, cartes de profil.  node --test tests/look/unit.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { contrastOf, over, PRESET_THEMES, safeAlpha, TEXTS, themeVars } from "../../src/lib/util/appTheme.ts";
import { contrast, lookCss, readable } from "../../src/lib/decor/looks.ts";
import { themeStyle, UNDER_TEXT } from "../../src/lib/components/profile/theme.ts";

const EXTREMES = ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#00ffff", "#ff00ff", "#808080", "#010101"];
let seed = 7;
const random = () => "#" + Array.from({ length: 3 }, () => ((seed = (seed * 48271) % 2147483647) % 256).toString(16).padStart(2, "0")).join("");
const COLORS = [...EXTREMES, ...Array.from({ length: 300 }, random)];

test("un thème garde les textes à 4,5 au moins, quelles que soient les couleurs", () => {
  for (const c of COLORS) {
    const a = safeAlpha(c, 1);
    for (const base of ["#000000", "#0a0a0c", "#121214"]) {
      for (const t of Object.values(TEXTS).filter((t) => t !== TEXTS["--text-placeholder"])) assert.ok(contrastOf(t, over(c, base, a)) >= 4.5, `${c} ${t}`);
    }
  }
});

test("les thèmes proposés sont utilisables et visibles", () => {
  for (const { label, theme } of PRESET_THEMES) {
    const v = themeVars(theme)!;
    assert.ok(v["--wash"].startsWith("linear-gradient("), label);
    assert.ok(safeAlpha(theme.from, 1) > 0.1, `${label} : presque invisible`);
  }
  for (const bad of [null, {}, { from: "url(x)", to: "#000000", angle: 0, strength: 1 }]) assert.equal(themeVars(bad), null);
});

test("un nom trop sombre est éclairci, et rien d'autre que des couleurs ne passe", () => {
  for (const c of COLORS) assert.ok(contrast(readable(c), "#2b2d31") >= 3, c);
  assert.equal(lookCss({ font: 0, effect: 0, colors: ["red;background:url(x)"] }), null);
  assert.equal(lookCss({ font: 99, effect: 0, colors: ["#ffffff"] }), null);
  assert.equal(lookCss({ font: 0, effect: 6, colors: ["#ffffff"] }), null);
  assert.ok(lookCss({ font: 12, effect: 6, colors: Array(5).fill("#ffffff") })!.clip);
});

test("le texte d'une carte à thème reste lisible", () => {
  for (const c of COLORS) {
    const back = over(c, "#111214", UNDER_TEXT);
    for (const t of ["#dcdcdf", "#b9bbc2", "#c4c6cc", "#9dbcff"]) assert.ok(contrastOf(t, back) >= 4.5, `${c} ${t} ${contrastOf(t, back)}`);
  }
  assert.equal(themeStyle(["url(x)", "#000000"]), "");
});
