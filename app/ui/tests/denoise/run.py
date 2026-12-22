"""Essai de la suppression de bruit dans un vrai Chromium, avec un faux micro qui lit un fichier.

    python outils/doux.py python app/ui/tests/denoise/run.py voix_bruitee.wav dossier_de_sortie

Le vrai micro n'est jamais ouvert. Demande playwright (Chrome installé) et numpy.
"""
import base64, json, subprocess, sys, time, urllib.request, wave
from pathlib import Path
import numpy as np
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
PORT = 5186
SOUND, OUT = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
failures = []


def check(name, ok, detail=""):
    print(("  ok    " if ok else "  ÉCHEC ") + name + (f"  ({detail})" if detail != "" else ""), flush=True)
    if not ok:
        failures.append(name)


def server():
    vite = ["node", str(ROOT / "node_modules/vite/bin/vite.js")]
    config = ["--config", str(ROOT / "tests/denoise/vite.config.ts")]
    b = subprocess.run([*vite, "build", *config, "--logLevel", "error"], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if b.returncode:
        sys.exit("La construction échoue :\n" + b.stderr[-2000:])
    p = subprocess.Popen([*vite, "preview", *config], cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{PORT}/tests/denoise/page.html", timeout=1)
            return p
        except OSError:
            time.sleep(0.2)
    p.kill()
    sys.exit("Le serveur d'essai ne démarre pas")


def read(f):
    with wave.open(str(f)) as w:
        assert w.getframerate() == 48000 and w.getnchannels() == 1 and w.getsampwidth() == 2, "WAV mono 48 kHz 16 bits attendu"
        return np.frombuffer(w.readframes(w.getnframes()), "<i2").astype(np.float32) / 32768


def write(f, x):
    with wave.open(str(f), "wb") as w:
        w.setnchannels(1), w.setsampwidth(2), w.setframerate(48000)
        w.writeframes((np.clip(x, -1, 1) * 32767).astype("<i2").tobytes())


dec = lambda s: np.frombuffer(base64.b64decode(s), "<f4")
enc = lambda x: base64.b64encode(x.astype("<f4").tobytes()).decode()
db = lambda x: 10 * np.log10(np.mean(np.square(x)) + 1e-12)


def lag(a, b):
    n = 1 << 21
    r = np.fft.irfft(np.fft.rfft(a, n) * np.conj(np.fft.rfft(b, n)), n)
    return int(np.argmax(r[:9600]))


def main():
    x = read(SOUND)
    vite = server()
    try:
        with sync_playwright() as p:
            br = p.chromium.launch(channel="chrome", headless=True, args=["--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream", f"--use-file-for-fake-audio-capture={SOUND}", "--autoplay-policy=no-user-gesture-required", "--mute-audio"])
            page = br.new_page()
            errors, urls = [], []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
            page.on("request", lambda r: urls.append(r.url))
            page.goto(f"http://127.0.0.1:{PORT}/tests/denoise/page.html")
            page.wait_for_function("document.title === 'prêt'")
            check("rien n'est chargé avant d'en avoir besoin", not any("assets-" in u and u.endswith(".js") for u in urls))

            print("Temps réel, faux micro")
            r = page.evaluate("() => __denoise.mic('strong', 12)")
            raw, y = dec(r["raw"]), dec(r["out"])
            check("aucune erreur", not r["failures"] and not r["light"], r["failures"])
            check("prêt vite", r["loadMs"] < 3000, f"{r['loadMs']:.0f} ms au premier chargement")
            f = lambda v: 10 * np.log10(np.mean(np.square(v[: len(v) // 480 * 480].reshape(-1, 480)), 1) + 1e-12)
            fr, fy = f(raw[96000:]), f(y[96000:])
            check("le fond baisse nettement", np.percentile(fr, 10) - np.percentile(fy, 10) > 20, f"fond {np.percentile(fr, 10):.0f} → {np.percentile(fy, 10):.0f} dBFS")
            check("la voix reste au même niveau", abs(np.percentile(fr, 95) - np.percentile(fy, 95)) < 3, f"voix {np.percentile(fr, 95):.0f} → {np.percentile(fy, 95):.0f} dBFS")
            write(OUT / "faux-micro-avant.wav", raw)
            write(OUT / "faux-micro-apres.wav", y)

            print("Hors temps réel")
            for m in ("strong", "standard"):
                r = page.evaluate("([d, m]) => __denoise.offline(d, m)", [enc(x), m])
                y = dec(r["out"])
                k = lag(y, x)
                check(f"{m} : retard conforme", abs(k - 1888) <= 2, f"{k} échantillons, {k / 48:.1f} ms")
                check(f"{m} : charge", r["ms"] / r["seconds"] / 10 < 5, f"{r['ms'] / r['seconds'] / 10:.2f} % du temps réel, {r['seconds']:.0f} s de son")
                write(OUT / f"chromium-{m}.wav", np.concatenate([y[k:], np.zeros(k, np.float32)]))

            print("Changements de mode")
            r = page.evaluate("() => __denoise.clicks()")
            check("aucun claquement", r["jump"] < 20 * r["pure"], f"plus grand saut {r['jump']:.5f}, son pur {r['pure']:.5f}")

            print("Machine trop lente (charge simulée)")
            r = page.evaluate("() => __denoise.overload(0.45)")
            check("passe seul au mode léger", r["light"] and not r["failure"], r)
            r = page.evaluate("() => __denoise.overload(0.9)")
            check("abandon propre, le son brut passe", bool(r["failure"]) and r["rms"] > 0.6, r)
            check("aucune erreur dans la page", not errors, errors[:3])
            br.close()
    finally:
        vite.kill()
        vite.wait()
    print("\nTout est bon" if not failures else f"\n{len(failures)} échec(s) : {failures}")
    sys.exit(bool(failures))


main()
