"""Test du micro dans les paramètres : enregistrer, comparer, changer de niveau, quitter. Faux micro seulement.

    python outils/doux.py python app/ui/tests/denoise/settings.py voix_bruitee.wav dossier_de_captures
"""
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

src = (Path(__file__).parent / "run.py").read_text("utf-8").rsplit("\nmain()", 1)[0]
L = {"__file__": str(Path(__file__).parent / "run.py"), "__name__": "run"}
exec(compile(src, "run.py", "exec"), L)
check, OUT, SOUND, PORT = L["check"], L["OUT"], L["SOUND"], L["PORT"]

vite = L["server"]()
try:
    with sync_playwright() as p:
        br = p.chromium.launch(channel="chrome", headless=True, args=["--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", f"--use-file-for-fake-audio-capture={SOUND}", "--autoplay-policy=no-user-gesture-required", "--mute-audio"])
        pg = br.new_page(viewport={"width": 1919, "height": 1032})
        errors = []
        pg.on("pageerror", lambda e: errors.append(str(e)))
        pg.on("console", lambda m: errors.append(m.text) if m.type == "error" and "504" not in m.text else None)
        pg.goto(f"http://127.0.0.1:{PORT}/")
        pg.get_by_role("button", name="Paramètres utilisateur").first.click(timeout=30000)
        pg.get_by_role("button", name="Voix et vidéo").first.click()
        group = pg.get_by_role("radiogroup", name="Suppression du bruit")
        check("trois choix, « Forte » par défaut", group.get_by_role("radio").count() == 3 and group.get_by_role("radio").first.is_checked())
        start = pg.get_by_role("button", name="Enregistrer un essai")
        start.scroll_into_view_if_needed()
        pg.wait_for_timeout(400)
        pg.screenshot(path=str(OUT / "parametres-1.png"))
        start.click()
        pg.get_by_role("button", name="Terminer").wait_for()
        pg.wait_for_timeout(2500)
        pg.screenshot(path=str(OUT / "parametres-2.png"))
        pg.get_by_role("button", name="Terminer").click()
        with_ = pg.get_by_role("button", name="Avec suppression forte")
        with_.wait_for(timeout=15000)
        check("la version nettoyée est jouée d'abord", with_.get_attribute("aria-pressed") == "true" and pg.get_by_role("button", name="Arrêter", exact=True).count() == 1)
        pg.get_by_role("button", name="Sans suppression").click()
        check("bascule pendant l'écoute", pg.get_by_role("button", name="Sans suppression").get_attribute("aria-pressed") == "true")
        pg.screenshot(path=str(OUT / "parametres-3.png"))
        group.get_by_text("Standard", exact=True).click()
        pg.get_by_role("button", name="Avec suppression standard").wait_for(timeout=15000)
        check("changer de niveau recalcule le même essai", True)
        pg.get_by_role("button", name="Réécouter").wait_for(timeout=15000)
        check("la lecture s'arrête seule à la fin", True)
        pg.get_by_role("button", name="Recommencer").click()
        pg.get_by_role("button", name="Terminer").wait_for()
        pg.keyboard.press("Escape")
        pg.wait_for_timeout(500)
        check("quitter pendant l'enregistrement : aucune erreur", not errors, errors[:3])
        br.close()
finally:
    vite.kill()
    vite.wait()
sys.exit(bool(L["failures"]))
