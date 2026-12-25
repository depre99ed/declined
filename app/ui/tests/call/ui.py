"""Parcours de l'interface d'appel dans Chrome, avec le cœur simulé (participants encodés par le vrai moteur).

Lancer depuis app/ui :  python tests/call/ui.py [dossier de captures]
"""
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

sys.path.insert(0, str(Path(__file__).parent))
import loopback as L

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else None
ARGS = ["--use-fake-device-for-media-stream=fps=30", "--use-fake-ui-for-media-stream", "--autoplay-policy=no-user-gesture-required"]
failures = []


def check(name, ok, detail=""):
    print(("  ok    " if ok else "  ÉCHEC ") + name + (f"  ({detail})" if detail != "" else ""))
    if not ok:
        failures.append(name)


def until(pg, js, what, s=8):
    for _ in range(int(s * 20)):
        if pg.evaluate(js):
            return True
        pg.wait_for_timeout(50)
    check(what, False, "délai dépassé")
    return False


def shot(pg, name):
    if OUT:
        OUT.mkdir(parents=True, exist_ok=True)
        pg.screenshot(path=str(OUT / f"{name}.png"))


CALL = "window.__declinedCall"
BAR = "Commandes de l'appel"


def open_app(br, errors, notice=True, **ctx):
    c = br.new_context(viewport={"width": 1919, "height": 1032}, **ctx)
    pg = c.new_page()
    pg.on("pageerror", lambda e: errors.append(str(e)))
    pg.on("console", lambda m: errors.append(m.text) if m.type == "error" and "504" not in m.text else None)
    if notice:
        pg.add_init_script("localStorage.setItem('declined.callIpNotice','1')")
    pg.goto(f"http://127.0.0.1:{L.PORT}/")
    pg.get_by_role("button", name="Les Copains").first.click(timeout=30000)
    pg.get_by_role("button", name="Général (salon vocal)").click()
    return pg


def main():
    vite = L.server()
    errors = []
    try:
        with sync_playwright() as p:
            br = p.chromium.launch(channel="chrome", headless=True, args=ARGS)

            print("Salon vocal")
            pg = open_app(br, errors, notice=False)
            pg.wait_for_timeout(300)
            shot(pg, "1-apercu")
            pg.get_by_role("button", name="Rejoindre le salon vocal").click()
            check("avertissement adresse IP au premier appel", pg.get_by_role("dialog").get_by_text("adresse IP").count() == 1)
            pg.get_by_role("button", name="J'ai compris").click()
            until(pg, f"() => {CALL}.ready", "moteur prêt")
            until(pg, "() => [...document.querySelectorAll('[data-tile] video')].filter(v => v.videoWidth).length === 2", "deux caméras reçues")
            check("deux caméras décodées et affichées", True)
            check("le partage n'est pas décodé avant « Regarder »", pg.evaluate(f"() => !('screen:u_zephyr' in {CALL}.engine.stats().video)"))
            r = pg.evaluate("() => [...document.querySelectorAll('[data-tile]')].slice(0, 3).map(e => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height].map(Math.round) })")
            # Mesures de la capture 5 : [636,97,506,285], [1154,97,506,285], [636,390,506,284]
            ref = [[636, 97, 506, 285], [1154, 97, 506, 285], [636, 390, 506, 285]]
            check("vignettes aux mesures de la capture 5 (± 1 px)", all(abs(a - b) <= 1 for x, y in zip(r, ref) for a, b in zip(x, y)), r)
            pg.wait_for_timeout(600)
            shot(pg, "2-grille")

            pg.get_by_role("button", name="Regarder le stream de").click()
            until(pg, "() => document.querySelector('[data-tile=\"screen:u_zephyr\"] video')?.videoWidth === 1280", "partage affiché")
            check("partage regardé en 1280 de large", True)
            pg.wait_for_timeout(400)
            shot(pg, "3-stream")
            pg.get_by_role("button", name="Revenir à la grille").click()

            pg.locator('[data-tile="camera:u_sirocco"]').click(button="right")
            s = pg.get_by_role("slider", name="Volume de la personne")
            s.fill("0.5")
            check("volume par personne", pg.evaluate(f"() => {CALL}.volumeOf('u_sirocco')") == 0.5)
            shot(pg, "4-menu")
            pg.wait_for_timeout(700)
            check("volume rangé dans les réglages chiffrés, pas en clair", pg.evaluate("() => window.__declinedCore.settings.callVolumes.voice.u_sirocco") == 0.5 and pg.evaluate("() => localStorage.getItem('declined.callVolumes')") is None)
            pg.get_by_role("menuitemcheckbox", name="Couper le micro pour tous").click()
            until(pg, f"() => {CALL}.participants.find(s => s.userId === 'u_sirocco').serverMute", "muet par modérateur")
            pg.locator('[data-tile="camera:u_pixel"]').click(button="right")
            pg.get_by_role("menuitem", name="Déconnecter du salon").click()
            until(pg, "() => !document.querySelector('[data-tile=\"camera:u_pixel\"]')", "déconnexion par modérateur")
            check("modération : muet puis déconnexion", True)

            print("Micro, casque, caméra")
            bar = pg.get_by_role("toolbar", name=BAR)
            bar.get_by_role("button", name="Couper le micro").click()
            until(pg, f"() => {CALL}.mine.selfMute", "muet")
            pg.wait_for_timeout(200)
            sent = pg.evaluate(f"() => {CALL}.engine.stats().bytesOut")
            pg.wait_for_timeout(1500)
            more = pg.evaluate(f"() => {CALL}.engine.stats().bytesOut") - sent
            check("micro coupé, débit constant : ça continue de partir", more > 9000, f"{more} octets en 1,5 s")
            pg.evaluate("() => window.__declinedCore.setSettings({ constantCallRate: false })")
            pg.wait_for_timeout(300)
            sent = pg.evaluate(f"() => {CALL}.engine.stats().bytesOut")
            pg.wait_for_timeout(1500)
            check("micro coupé, option éteinte : plus une trame envoyée", pg.evaluate(f"() => {CALL}.engine.stats().bytesOut") == sent)
            zone = pg.get_by_role("region", name="Zone utilisateur")
            zone.get_by_role("button", name="Mettre en sourdine").click()
            until(pg, f"() => {CALL}.mine.selfDeaf", "sourd")
            zone.get_by_role("button", name="Réactiver le micro").click()
            until(pg, f"() => !{CALL}.mine.selfDeaf && !{CALL}.mine.selfMute", "réactivation")
            check("réactiver le micro réactive aussi le son", True)
            bar.get_by_role("button", name="Activer la caméra").click()
            until(pg, f"() => {CALL}.engine.stats().sending.camera?.encoded > 10", "caméra encodée")
            pg.evaluate(f"() => (window.__t = {CALL}.camera.getVideoTracks()[0], 0)")
            check("ma caméra part", True, pg.evaluate(f"() => {{ const c = {CALL}.engine.stats().sending.camera; return `${{c.codec}} ${{c.width}}x${{c.height}} matériel=${{c.hardware}}` }}"))
            bar.get_by_role("button", name="Couper la caméra").click()
            until(pg, "() => window.__t.readyState === 'ended'", "voyant de la caméra éteint")
            check("caméra coupée : piste arrêtée", True)

            print("Qui regarde mon partage")
            # Jamais le vrai écran : une image dessinée le remplace.
            pg.evaluate("""() => { navigator.mediaDevices.getDisplayMedia = async () => {
              const c = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 });
              const g = c.getContext('2d'); setInterval(() => { g.fillStyle = '#23262b'; g.fillRect(0, 0, 1280, 720); g.fillStyle = '#8b93a0'; g.fillRect(80 + (performance.now() / 20) % 900, 340, 160, 24); }, 60);
              return c.captureStream(15);
            }; window.__declinedMock.viewers([]) }""")
            pg.evaluate(f"() => {CALL}.startScreen('1080p30', false)")
            until(pg, "() => !!document.querySelector('[data-tile^=\"screen:\"] video')", "mon partage affiché")
            pg.wait_for_timeout(900)
            eye = pg.locator("button.eye")
            check("aucun spectateur : pas d'œil", eye.count() == 0)
            shot(pg, "11-partage-sans-spectateur")
            pg.evaluate("() => window.__declinedMock.viewers(['u_sirocco', 'u_zephyr'])")
            until(pg, "() => document.querySelectorAll('button.eye').length === 1", "l'œil apparaît")
            who = [pg.evaluate(f"id => window.__declinedCall.participants.some(s => s.userId === id)", i) for i in ("u_sirocco", "u_zephyr")]
            check("nombre de spectateurs", eye.inner_text().strip() == str(sum(who)), eye.inner_text())
            pop = pg.get_by_role("dialog", name="regarde")
            eye.hover()
            pg.wait_for_timeout(250)
            check("survol : la liste s'ouvre", pop.count() == 1 and pop.locator("li").count() == sum(who))
            shot(pg, "12-spectateurs")
            pop.hover()
            pg.wait_for_timeout(300)
            check("la souris peut aller dans la liste", pop.count() == 1)
            pg.mouse.move(700, 950)
            pg.wait_for_timeout(300)
            check("souris partie : fermée", pop.count() == 0)
            eye.focus()
            pg.keyboard.press("Enter")
            check("clavier : Entrée ouvre", pop.count() == 1)
            pg.keyboard.press("Escape")
            check("Échap ferme et rend le focus", pop.count() == 0 and pg.evaluate("() => document.activeElement.classList.contains('eye')"))
            eye.click()
            pg.mouse.move(700, 950)
            pg.wait_for_timeout(300)
            check("clic : reste ouverte sans survol", pop.count() == 1)
            pg.evaluate("() => window.__declinedMock.viewers([])")
            until(pg, "() => !document.querySelector('button.eye')", "l'œil disparaît")
            check("dernier spectateur parti : ni œil ni liste", eye.count() == 0 and pop.count() == 0)
            pg.evaluate("() => window.__declinedMock.viewers(null)")
            until(pg, "() => !!document.querySelector('button.eye')", "arrivée automatique de la démonstration")
            pg.evaluate(f"() => {CALL}.stopScreen()")
            pg.wait_for_timeout(600)
            check("partage arrêté : plus de spectateur", eye.count() == 0 and pg.evaluate(f"() => {CALL}.viewers.length") == 0)

            print("Appuyer pour parler")
            pg.evaluate("() => window.__declinedCall.engine.audio.setPushToTalk(true)")
            pg.wait_for_timeout(400)
            a = pg.evaluate(f"() => {CALL}.engine.stats().bytesOut")
            pg.wait_for_timeout(1500)
            check("touche relâchée : rien ne part", pg.evaluate(f"() => {CALL}.engine.stats().bytesOut") == a)
            pg.evaluate("() => window.__declinedCall.engine.audio.setTalkKey(true)")
            pg.wait_for_timeout(1500)  # le faux micro ne bipe qu'une fois par seconde
            check("touche enfoncée : le micro part", pg.evaluate(f"() => {CALL}.engine.stats().bytesOut") > a)
            pg.evaluate("() => { window.__declinedCall.engine.audio.setTalkKey(false); window.__declinedCall.engine.audio.setPushToTalk(false) }")

            pg.get_by_role("button", name="Détails de la liaison").click()
            pg.wait_for_timeout(2500)
            shot(pg, "5-liaison")
            check("liaison directe annoncée", pg.get_by_text("Liaison directe entre les participants, chiffrée").count() == 1)
            for bits, words, name in ((16, "Liaison par un relais, adresses IP cachées", "13-relais"), (48, "Liaison par un relais et par Tor", "14-tor")):
                pg.evaluate("(b) => window.__declinedMock.path(b)", bits)
                pg.wait_for_timeout(2500)
                check(f"chemin affiché : {words}", pg.get_by_text(words).count() == 1)
                shot(pg, name)
            check("Tor : on prévient que la voix aura du retard", pg.get_by_text("traverse Tor").count() + pg.get_by_text("traversent Tor").count() == 1)
            pg.evaluate("() => window.__declinedMock.path(0)")
            pg.keyboard.press("Escape")
            bar.get_by_role("button", name="Options du micro").click()
            pg.get_by_role("menuitem", name="Modifier ma voix").hover()
            pg.wait_for_timeout(400)
            shot(pg, "15-menu-voix")
            pg.get_by_role("menuitemradio", name="Reportage").click()
            until(pg, f"() => !!{CALL}.engine.audio.voice", "voix modifiée branchée")
            check("voix modifiée depuis le menu du micro", pg.evaluate("() => window.__declinedCore.settings.voiceChange") == "report")
            pg.keyboard.press("Escape")
            bar.get_by_role("button", name="Partager l'écran").click()
            pg.wait_for_timeout(300)
            shot(pg, "6-partage")
            pg.get_by_role("button", name="Annuler").click()

            bar.get_by_role("button", name="Options du micro").click()
            pg.get_by_role("menuitem").last.click()
            pg.get_by_role("heading", name="Confidentialité des appels").scroll_into_view_if_needed()
            check("réglages de confidentialité des appels", all(pg.get_by_text(x, exact=True).count() for x in ("Même débit pendant tout l'appel", "Appeler par ton relais", "Modifier ma voix")))
            pg.wait_for_timeout(400)
            shot(pg, "16-reglages")
            pg.keyboard.press("Escape")
            pg.wait_for_timeout(300)

            pg.evaluate(f"() => (window.__e = {CALL}.engine, window.__c = {CALL}.engine.audio.ctx, 0)")
            bar.get_by_role("button", name="Se déconnecter").click()
            until(pg, "() => window.__c.state === 'closed'", "contexte audio fermé")
            check("raccrocher : tout est libéré", pg.evaluate(f"() => {CALL}.engine === null && {CALL}.channelId === null"))
            check("aperçu de nouveau affiché", pg.get_by_role("button", name="Rejoindre le salon vocal").count() == 1)

            print("Appels privés")
            pg.evaluate("() => window.__declinedMock.incomingCall('dm_brindille')")
            card = pg.get_by_role("alertdialog")
            card.wait_for()
            pg.wait_for_timeout(300)
            shot(pg, "7-entrant")
            pg.keyboard.press("Escape")
            pg.wait_for_timeout(200)
            check("Échap refuse l'appel", card.count() == 0)
            pg.evaluate("() => window.__declinedMock.incomingCall('dm_brindille')")
            card.get_by_role("button", name="Répondre", exact=True).click()
            until(pg, f"() => {CALL}.ready && {CALL}.participants.length === 2", "appel accepté")
            pg.wait_for_timeout(400)
            shot(pg, "8-mp")
            bar.get_by_role("button", name="Se déconnecter").click()
            pg.wait_for_timeout(300)
            pg.get_by_role("button", name="Démarrer un appel vidéo").click()
            until(pg, f"() => !!{CALL}.camera", "appel vidéo : caméra ouverte")
            until(pg, "() => [...document.querySelectorAll('[data-tile] video')].filter(v => v.videoWidth).length === 2", "les deux images")
            check("appel vidéo : ma caméra et la sienne", True)
            pg.wait_for_timeout(400)
            shot(pg, "9-mp-video")
            check("console sans erreur", not errors, "; ".join(errors)[:600])
            pg.context.close()

            print("Micro refusé")
            errors.clear()
            pg = open_app(br, errors)
            pg.evaluate("() => { navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('x', 'NotAllowedError')) }")
            pg.get_by_role("button", name="Rejoindre le salon vocal").click()
            until(pg, f"() => {CALL}.ready", "appel sans micro")
            check("on reste dans l'appel, avec l'explication", "Paramètres Windows" in (pg.evaluate(f"() => {CALL}.micError") or ""))
            pg.wait_for_timeout(300)
            shot(pg, "10-micro-refuse")
            check("aucune erreur non gérée", not errors, "; ".join(errors)[:400])
            br.close()
    finally:
        vite.kill()
    print("\nRÉSULTAT :", "tout passe" if not failures else f"{len(failures)} échec(s) : " + ", ".join(failures))
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
