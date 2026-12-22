"""Essai en boucle dans un vrai Chromium (Chrome installé) : perte, désordre et gigue simulés.

Lancer depuis app/ui :  python tests/call/loopback.py
Demande : Python + playwright (paquet pip, sans téléchargement de navigateur) et ffmpeg pour le faux micro.
"""
import array, json, os, subprocess, sys, tempfile, time, urllib.request, wave
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
PORT = 5182


def server():
    vite = ["node", str(ROOT / "node_modules/vite/bin/vite.js")]
    config = ["--config", str(ROOT / "tests/call/vite.config.ts")]
    b = subprocess.run([*vite, "build", *config, "--logLevel", "error"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if b.returncode:
        sys.exit("La construction échoue :\n" + b.stderr[:2000])
    p = subprocess.Popen([*vite, "preview", *config], cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{PORT}/tests/call/loopback.html", timeout=1)
            return p
        except OSError:
            time.sleep(0.2)
    p.kill()
    sys.exit("Le serveur d'essai ne démarre pas")


def cpu(cdp):
    return sum(x["cpuTime"] for x in cdp.send("SystemInfo.getProcessInfo")["processInfo"])


def speech(path):
    """Parole de synthèse (voix de Windows, écrite dans un fichier, jamais jouée), pauses retirées. Rend son plus long creux en ms."""
    raw = path.replace(".wav", "-brut.wav")
    text = "The river runs along the old stone wall and every morning we walk under the yellow trees with a warm loaf of bread. " * 4
    ps = f"Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile('{raw}'); $s.Speak('{text}'); $s.Dispose()"
    subprocess.run(["powershell", "-NoProfile", "-Command", ps], check=True)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", raw, "-af", "silenceremove=stop_periods=-1:stop_duration=0.04:stop_threshold=-36dB", "-c:a", "pcm_s16le", "-ar", "48000", "-ac", "1", path], check=True)
    with wave.open(path) as w:
        x = array.array("h", w.readframes(w.getnframes()))
    worst = run = 0
    for i in range(0, len(x) - 960, 960):
        rms = (sum(v * v for v in x[i:i + 960]) / 960) ** 0.5 / 32768
        run = 0 if rms > 0.01 else run + 1
        worst = max(worst, run)
    return worst * 20


def main():
    wav = os.path.join(tempfile.mkdtemp(prefix="declined-"), "voix.wav")
    # Voix de synthèse très simple : fondamentale 180 Hz + harmoniques, volume modulé, jamais muette.
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "aevalsrc='(0.16*sin(2*PI*180*t)+0.1*sin(2*PI*360*t)+0.06*sin(2*PI*900*t))*(0.75+0.25*sin(2*PI*3*t))':s=48000:d=20", wav], check=True)
    pauses = wav.replace("voix", "pauses")  # 0,8 s de voix, 0,7 s de silence : l'émetteur se tait vraiment
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-af", "volume='if(lt(mod(t,1.5),0.8),1,0)':eval=frame", "-c:a", "pcm_s16le", "-ar", "48000", pauses], check=True)
    vite = server()
    failures = []

    def check(name, ok, detail=""):
        print(("  ok    " if ok else "  ÉCHEC ") + name + (f"  ({detail})" if detail != "" else ""))
        if not ok:
            failures.append(name)

    try:
        with sync_playwright() as p:
            launch = lambda sound: p.chromium.launch(channel="chrome", headless=True, args=["--use-fake-device-for-media-stream=fps=30", "--use-fake-ui-for-media-stream", "--auto-select-tab-capture-source-by-title=Source essai", f"--use-file-for-fake-audio-capture={sound}", "--autoplay-policy=no-user-gesture-required"])
            br = launch(pauses)
            page = br.new_page()
            page.goto(f"http://127.0.0.1:{PORT}/tests/call/loopback.html")
            page.wait_for_function("document.title === 'prêt'")
            r = page.evaluate("([n, s]) => window.__run(n, s)", [{"loss": 0.05, "base": 20, "jitter": 60, "videoLoss": 0}, 9])
            print("Voix avec pauses\n" + json.dumps({k: r[k] for k in ("audible", "clicks", "audio", "audioLatencyMs")}, ensure_ascii=False, indent=1))
            check("chaque prise de parole arrive entière", 0.48 < r["audible"] < 0.66, f"{r['audible']*100:.1f} % audible, 53 % émis")
            r2 = page.evaluate("() => window.__outside()")
            print("\nVu de l'extérieur : " + json.dumps(r2, ensure_ascii=False))
            on = [v for k, v in r2.items() if k != "log" and not k.startswith("option")]
            check("parler, se taire, couper son micro : même cadence", all(48.5 < v["parSeconde"] < 51.5 for v in on), [v["parSeconde"] for v in on])
            check("parler, se taire, couper son micro : même taille", len({s for v in on for s in v["tailles"]}) == 1)
            check("option éteinte : rien ne part", r2["option éteinte, sans micro"]["parSeconde"] == 0)
            check("le retard ne s'accumule pas", r["audioLatencyMs"] < 260, f"{r['audioLatencyMs']} ms")
            check("les silences ne comptent pas comme des pertes", r["audio"]["lost"] < 12, r["audio"]["lost"])
            br.close()

            voice = wav.replace("voix", "parole")
            gap = speech(voice)
            br = launch(voice)
            page = br.new_page()
            page.goto(f"http://127.0.0.1:{PORT}/tests/call/loopback.html")
            page.wait_for_function("document.title === 'prêt'")
            r = page.evaluate("() => window.__changes(true)")
            print(f"\nSuppression de bruit changée en parlant (plus long creux de la parole d'origine : {gap} ms)")
            for k, v in r.items():
                print(f"  {k} : {json.dumps(v, ensure_ascii=False)}")
                if isinstance(v, dict):
                    check(f"{k} : parole sans trou", v["silence"] <= gap + 80, f"{v['silence']} ms")
            with wave.open(voice) as w:
                pcm = list(array.array("h", w.readframes(48000 * 3)))
            seen = page.evaluate("(x) => window.__sizes(x)", pcm)
            print("\nTaille des paquets de voix (parole, silence, bruit, musique, aigu, débuts de phrase)")
            for k, v in seen.items():
                check(f"{k} : une seule taille", len(v) == 1, v)
            check("débruiteur jamais arrêté", not r["log"], "; ".join(r["log"]))
            br.close()

            br = launch(wav)
            cdp = br.new_browser_cdp_session()
            page = br.new_page()
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
            for title, net in [
                ("Réseau parfait", {"loss": 0, "base": 5, "jitter": 2, "videoLoss": 0}),
                ("5 % de pertes, désordre, 80 ms de gigue", {"loss": 0.05, "base": 20, "jitter": 80, "videoLoss": 0.01}),
            ]:
                page.goto(f"http://127.0.0.1:{PORT}/tests/call/loopback.html")
                page.wait_for_function("document.title === 'prêt'")
                c0, t0 = cpu(cdp), time.time()
                r = page.evaluate("([n, s]) => window.__run(n, s)", [net, 10])
                used = (cpu(cdp) - c0) / (time.time() - t0) * 100
                print(f"\n{title}")
                print(json.dumps({k: v for k, v in r.items() if k not in ("net",)}, ensure_ascii=False, indent=1))
                print(f"  CPU Chromium, tous processus, 2 moteurs : {used:.0f} % d'un cœur")
                check("le son sort", r["audible"] > 0.97, f"{r['audible']*100:.1f} % des fenêtres de 20 ms")
                check("pas de claquement", r["clicks"] == 0, r["clicks"])
                check("trames audio < 1000 octets", r["hub"]["maxAudio"] < 1000, r["hub"]["maxAudio"])
                check("vidéo affichée", r["shownFps"] > (24 if net["loss"] == 0 else 18), f"{r['shownFps']:.1f} images/s")
                check("image réelle", r["colors"] > 5, f"{r['colors']} couleurs")
                check("retard audio", r["audioLatencyMs"] < (120 if net["loss"] == 0 else 260), f"{r['audioLatencyMs']} ms")
                check("B voit A parler", any(k == "bob voit alice" for k in r["speaking"]))
                check("aucune erreur", not r["log"], "; ".join(r["log"]))
                check("arrêt propre", r["teardown"] == {"ctxA": None, "ctxB": None, "framesAfterStop": 0, "track": "ended"}, r["teardown"])
            page.goto(f"http://127.0.0.1:{PORT}/tests/call/loopback.html")
            page.wait_for_function("document.title === 'prêt'")
            c0, t0 = cpu(cdp), time.time()
            r = page.evaluate("() => window.__crowd(19, 8)")
            used = (cpu(cdp) - c0) / (time.time() - t0) * 100
            print(f"\n19 personnes parlent en même temps\n  {r}\n  CPU Chromium, tous processus : {used:.0f} % d'un cœur")
            check("19 voix décodées et mélangées", r["sources"] == 19 and r["received"] > 300 and r["maxDelay"] < 220)

            page.goto(f"http://127.0.0.1:{PORT}/tests/call/loopback.html")
            page.wait_for_function("document.title === 'prêt'")
            r = page.evaluate("() => window.__changes()")
            print("\nChangements en cours d'appel")
            for k, v in r.items():
                print(f"  {k} : {json.dumps(v, ensure_ascii=False)}")
            steps = {k: v for k, v in r.items() if isinstance(v, dict) and "silence" in v}
            for k, v in steps.items():
                check(f"{k} : voix sans trou", v["silence"] <= 60, f"{v['silence']} ms")
            check("nouvelle caméra : image reprise", r["autre caméra"]["gel"] < 300, f"{r['autre caméra']['gel']} ms")
            check("1 Mbit/s : même définition, sans image clé", r["at1000"]["height"] == 720 and r["at1000"]["newKeys"] == 0, r["at1000"])
            check("200 kbit/s : définition réduite", r["at200"]["height"] <= 360)
            check("plus de place : rien n'est encodé", r["encodedWithoutRoom"] == 0)
            check("débit revenu : 720p", r["atEnd"]["height"] == 720)
            check("coupure signalée puis reprise", r["stalledSeen"] and 0 <= r["back"]["voice"] < 500 and r["back"]["image"] < 1200, r["back"])
            check("personne ne regarde : rien n'est encodé", r["encodedUnwatched"] == 0)
            check("aucun claquement", r["clicks"] == 0, r["clicks"])
            check("aucun message d'erreur", not r["log"], "; ".join(r["log"]))
            page.goto(f"http://127.0.0.1:{PORT}/tests/call/loopback.html")
            page.wait_for_function("document.title === 'prêt'")
            r = page.evaluate("() => window.__slip()")
            check("PC saturé en pleine phrase : l'heure de la voix se recale", r["during"] > r["before"] + 150 and r["after"] < r["before"] + 25 and r["silence"] <= 60, r)
            r = page.evaluate("() => window.__steps()")
            check("débit fixe : un nouveau débit n'attend pas une pause, sans claquement", 44 <= r["fixe"]["change"] <= 52 and r["fixe"]["trames"] >= 99 and len(r["fixe"]["tailles"]) == 2 and r["libre"]["change"] == -1 and r["clicks"] == 0 and r["silence"] <= 60, r)
            for net in ({"loss": 0, "base": 20, "jitter": 5, "videoLoss": 0}, {"loss": 0.05, "base": 20, "jitter": 80, "videoLoss": 0}):
                page.goto(f"http://127.0.0.1:{PORT}/tests/call/loopback.html")
                page.wait_for_function("document.title === 'prêt'")
                r = page.evaluate("(n) => window.__sync(n)", net)
                check(f"son et image calés (gigue {net['jitter']} ms)", abs(r["median"]) < 45 and r["max"] < 125 and r["min"] > -80, r)

            # Partage : un onglet témoin, immobile, qui joue un son continu.
            src = br.new_page()
            src.goto(f"http://127.0.0.1:{PORT}/favicon.svg")
            src.evaluate("() => { document.title = 'Source essai'; const c = new AudioContext(); const o = new OscillatorNode(c, { frequency: 330 }); const g = new GainNode(c, { gain: 0.2 }); o.connect(g).connect(c.destination); o.start(); }")
            for q in ("1080p30", "text"):
                page.bring_to_front()
                page.goto(f"http://127.0.0.1:{PORT}/tests/call/loopback.html")
                page.wait_for_function("document.title === 'prêt'")
                r = page.evaluate("(q) => window.__screen(q)", q)
                print(f"\nPartage d'écran « {q} »")
                print(json.dumps(r, ensure_ascii=False, indent=1))
                check("partage démarré", r["started"], "; ".join(r["log"]))
                check("rien n'est décodé avant « Regarder », sauf la vignette", r["before"] == 0 and r["thumb"])
                check("spectateurs : personne, Bob, coupure, Bob, parti", r["eye"] == [[], ["bob"], [], ["bob"], []], r["eye"])
                check("image reçue", r["video"]["rendered"] > 0, f"{r['size']} en {r['firstImageMs']} ms")
                check("son du partage reçu", bool(r["audio"]) and r["audio"]["received"] > 100)
            check("console sans erreur (CSP comprise)", not errors, "; ".join(errors)[:600])
            br.close()
    finally:
        vite.kill()
    print("\nRÉSULTAT :", "tout passe" if not failures else f"{len(failures)} échec(s) : " + ", ".join(failures))
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
