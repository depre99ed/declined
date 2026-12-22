"""Vrai appel entre DEUX vraies applis Declined sur ce PC : vrai cœur, vrai chiffrement, vraie passerelle Tauri.

Depuis app/ui, toujours par doux.py (voir tests/call/appli.sh pour la compilation) :
    python ../../outils/doux.py python tests/call/appli.py <declined.exe> <declined-relay.exe>

Données dans des dossiers temporaires, jamais celles de l'utilisateur. Micro et caméra factices : si le
navigateur en propose un vrai, l'essai s'arrête avant d'ouvrir quoi que ce soit. Aucun son n'est joué.
"""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright
from loopback import speech

EXE = Path(sys.argv[1]).resolve()
RELAY = Path(sys.argv[2]).resolve()
failures = []


def check(name, ok, detail=""):
    print(("  ok    " if ok else "  ÉCHEC ") + name + (f"  ({detail})" if detail != "" else ""), flush=True)
    if not ok:
        failures.append(name)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Relay:
    """Vrai relais Declined, sur ce PC seulement."""

    def __init__(self, root):
        port = free_port()
        cfg = root / "relais.toml"
        data = root / "relais"
        data.mkdir()
        cfg.write_text(f'domain = "localhost"\npublic_port = {port}\nhttps_bind = "127.0.0.1:{port}"\nquic_discovery = false\ndata_dir = "{data.as_posix()}"\ntls = "insecure-local-http"\n', encoding="utf-8")
        self.proc = subprocess.Popen([str(RELAY), "-c", str(cfg)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(100):
            if socket.socket().connect_ex(("127.0.0.1", port)) == 0:
                break
            time.sleep(0.1)
        out = subprocess.run([str(RELAY), "-c", str(cfg), "pair"], capture_output=True, text=True, encoding="utf-8").stdout
        self.ticket = out.strip().splitlines()[-1].strip()


class Pc:
    def __init__(self, p, name, root, wav):
        port = free_port()  # port libre : jamais l'appli de quelqu'un d'autre
        flags = f"--remote-debugging-port={port} --use-fake-device-for-media-stream=fps=30 --use-fake-ui-for-media-stream --use-file-for-fake-audio-capture={wav} --mute-audio"
        env = {**os.environ, "DECLINED_DATA": str(root / name), "WEBVIEW2_USER_DATA_FOLDER": str(root / f"{name}-web"), "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": flags, "DECLINED_UPDATE_URL": "http://127.0.0.1:9/"}
        self.name = name
        self.proc = subprocess.Popen([str(EXE)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(60):
            try:
                self.br = p.chromium.connect_over_cdp(f"http://127.0.0.1:{port}")
                break
            except Exception:
                time.sleep(0.5)
        else:
            sys.exit(f"{name} : l'appli ne répond pas")
        self.pg = self.br.contexts[0].pages[0]
        self.pg.on("console", lambda m: print(f"  [{name}] {m.text[:300]}", flush=True) if m.type in ("error", "warning") else None)
        if not self.until("() => !!window.__declinedCall && !!window.__TAURI_INTERNALS__", "interface chargée"):
            self.proc.kill()
            sys.exit("Ce n'est pas la version d'essai : on n'y touche pas.")
        labels = self.pg.evaluate("async () => { const s = await navigator.mediaDevices.enumerateDevices(); return s.filter(d => d.kind !== 'audiooutput').map(d => d.label) }")
        if not labels or not all("fake" in x.lower() for x in labels):
            sys.exit(f"{name} : appareils non factices, essai arrêté : {len(labels)}")

    def core(self, method, **args):
        return self.pg.evaluate("([method, args]) => window.__TAURI_INTERNALS__.invoke('core', { method, args })", [method, args])

    def until(self, js, what, s=40, arg=None):
        t = time.time()
        while time.time() - t < s:
            try:
                if self.pg.evaluate(js, arg):
                    return True
            except Exception:
                pass
            time.sleep(0.05)
        check(f"{self.name} : {what}", False, "délai dépassé")
        return False


WATCH = """(origin) => {
  const e = window.__declinedCall.engine, old = e.receive.bind(e);
  window.__in = { 0: [], 1: [], 2: [] };
  window.__voice = {};
  e.receive = (b) => {
    const v = new DataView(b.buffer, b.byteOffset), t = b[32];
    if (t === 0) window.__voice[b.length] = (window.__voice[b.length] ?? 0) + 1;
    if (window.__in[t]) window.__in[t].push(performance.timeOrigin + performance.now() - origin - Number(v.getBigUint64(34)) / 1000);
    old(b);
  };
  const f = window.fetch;
  window.__out = [];
  window.fetch = async (...a) => {
    const t = performance.now(), size = a[1]?.body?.byteLength ?? 0, r = await f(...a);
    if (String(a[0]).includes('media_send')) window.__out.push([size, performance.now() - t]);
    return r;
  };
}"""


# Retard pris par le compteur audio sur l'horloge : il ne grandit que si le PC sature.
LAG = "() => { const c = window.__declinedCall.engine.audio.ctx; return Math.round(performance.now() - c.currentTime * 1000) }"


# Paquets de voix donnés au cœur, qui les envoie à taille égale (essai Rust silence_looks_like_speech_from_outside).
COUNT = "() => { const m = window.__declinedCall.engine.audio.micSender, f = m.emit; window.__mic = []; m.emit = (...a) => (window.__mic.push(a[2].length), f(...a)); }"


def voice_out(x, seconds):
    """(octets, paquets) de voix par seconde, tailles vues."""
    x.pg.evaluate("() => { window.__mic.length = 0 }")
    time.sleep(seconds)
    l = x.pg.evaluate("() => window.__mic")
    return round(sum(l) / seconds), round(len(l) / seconds, 1), sorted(set(l))


def spread(l):
    l = sorted(l)
    return f"médiane {l[len(l) // 2]:.1f}, p95 {l[int(len(l) * 0.95)]:.1f}, max {l[-1]:.1f} ms ({len(l)})" if l else "rien"


def by_relay(root, a, b, dm):
    """Appel par un relais : l'adresse IP d'Alice reste cachée, et rien ne montre quand elle parle."""
    import psutil

    print("Appel par un relais local", flush=True)
    relay = Relay(root)
    for x in (a, b):
        x.pg.evaluate("() => window.__declinedCall.hangUp()")
    a.core("addRelay", ticket=relay.ticket, label="Essai")
    a.pg.evaluate("() => window.__declinedCore.setSettings({ relayCalls: true })")
    ids = [x.pg.evaluate("() => window.__declinedCore.me.userId") for x in (a, b)]
    online = "async (id) => (await window.__TAURI_INTERNALS__.invoke('core', { method: 'getUser', args: { userId: id } }))?.status !== 'offline'"
    time.sleep(2)
    a.until(online, "ami en ligne", arg=ids[1])
    b.until(online, "ami en ligne", arg=ids[0])
    t = time.time()
    a.pg.evaluate("(dm) => window.__declinedCall.startDm(dm, false)", dm)
    b.until("() => !!window.__declinedCall.incoming", "ça sonne")
    b.pg.evaluate("() => window.__declinedCall.accept(false)")
    for x in (a, b):
        x.until("() => window.__declinedCall.ready && window.__declinedCall.link?.ping != null", "liaison par relais mesurée")
    print(f"  établi en {time.time() - t:.1f} s", flush=True)
    for x in (a, b):
        p = x.pg.evaluate("() => window.__declinedCall.link.peers[0]")
        check(f"{x.name} : passe par le relais", p["relay"] and p["direct"], {k: p[k] for k in ("relay", "tor", "direct", "rtt")})
    udp = [c for c in psutil.Process(a.proc.pid).net_connections("udp")]
    check("alice : aucune prise UDP, donc aucun chemin direct possible", not udp, len(udp))
    a.pg.evaluate("() => { window.__out = [] }")
    for x in (a, b):
        x.pg.evaluate("() => { for (const k in window.__in) window.__in[k] = []; window.__voice = {}; }")
    origin = [x.pg.evaluate("() => performance.timeOrigin") for x in (a, b)]
    b.pg.evaluate(WATCH, origin[0])
    a.pg.evaluate(COUNT)
    time.sleep(10)  # le débit monte pendant les premières secondes, qu'on parle ou non
    talk = voice_out(a, 8)
    s = list(b.pg.evaluate("() => window.__declinedCall.engine.stats().audio.receivers").values())[0]
    print("  voix : capture → arrivée :", spread(b.pg.evaluate("() => window.__in[0]")), "| file de lecture", json.dumps(s))
    check("la voix arrive par le relais", s["received"] > 200 and s["concealed"] < 12, s["received"])
    a.pg.evaluate("() => window.__declinedCall.toggleMute()")
    b.until("(id) => window.__declinedCall.participants.find(s => s.userId === id)?.selfMute", "micro coupé affiché", arg=ids[0])
    time.sleep(1)
    b.pg.evaluate("() => { window.__in[0] = [] }")
    quiet = voice_out(a, 8)
    check("micro coupé : aucune trame de voix chez l'autre", b.pg.evaluate("() => window.__in[0].length") == 0)
    check("même débit et même taille en parlant et micro coupé", talk[1] > 48 and abs(quiet[0] / talk[0] - 1) < 0.03 and quiet[2] == talk[2] and len(talk[2]) == 1, f"parler {talk}, micro coupé {quiet}")
    a.pg.evaluate("() => window.__declinedCore.setSettings({ constantCallRate: false })")
    time.sleep(1.5)
    off = voice_out(a, 5)
    check("option éteinte : le débit tombe micro coupé", off[0] == 0, f"{off[0]} o/s")
    a.pg.evaluate("() => window.__declinedCore.setSettings({ constantCallRate: true, voiceChange: 'neutral' })")
    a.pg.evaluate("() => window.__declinedCall.toggleMute()")
    time.sleep(1)
    n0 = list(b.pg.evaluate("() => window.__declinedCall.engine.stats().audio.receivers").values())[0]["received"]
    time.sleep(4)
    n1 = list(b.pg.evaluate("() => window.__declinedCall.engine.stats().audio.receivers").values())[0]["received"]
    check("voix modifiée dans l'appli : branchée, la voix arrive", a.pg.evaluate("() => !!window.__declinedCall.engine.audio.voice && !window.__declinedCall.micError") and n1 - n0 > 100, n1 - n0)
    a.pg.evaluate("(id) => window.__declinedCall.watch(id)", ids[1])
    a.pg.evaluate("() => window.__declinedCall.toggleCamera()")
    b.until("() => Object.values(window.__declinedCall.engine.stats().video)[0]?.rendered > 5", "caméra vue par le relais")
    k0 = list(b.pg.evaluate("() => window.__declinedCall.engine.stats().video").values())[0]["rendered"]
    time.sleep(6)
    v = list(b.pg.evaluate("() => window.__declinedCall.engine.stats().video").values())[0]
    check("caméra fluide par le relais", (v["rendered"] - k0) / 6 > 22, f"{(v['rendered'] - k0) / 6:.1f} images/s en {v['height']}p")
    a.pg.evaluate("() => window.__declinedCall.startScreen('1080p30', false)")
    b.until("(id) => window.__declinedCall.participants.some(s => s.userId === id && s.streaming)", "partage annoncé", arg=ids[0])
    b.pg.evaluate("(id) => window.__declinedCall.watch(id)", ids[0])
    a.until("() => window.__declinedCall.viewers.length === 1", "spectateur affiché par le relais")
    return relay


def main():
    root = Path(tempfile.mkdtemp(prefix="declined-essai-"))
    pcs = []
    relay = None
    wav = root / "parole.wav"
    speech(str(wav))  # de la parole : la suppression de bruit de l'appli effacerait une tonalité
    try:
        with sync_playwright() as p:
            a = Pc(p, "alice", root, wav)
            pcs.append(a)
            b = Pc(p, "bob", root, wav)
            pcs.append(b)
            ids = [x.core("createIdentity", username=x.name, displayName=x.name.title(), password="un mot de passe d'essai")["userId"] for x in pcs]
            for x in pcs:  # après la création du compte, qui vide ce que la fenêtre avait gardé
                x.pg.evaluate("() => localStorage.setItem('declined.callIpNotice', '1')")
            code = a.core("createFriendInvite", maxUses=1, expiresInSeconds=600)["code"]
            b.core("previewInvite", code=code)
            b.core("sendFriendRequest", code=code, wordsConfirmed=True)
            rel = "async ([id, r]) => (await window.__TAURI_INTERNALS__.invoke('core', { method: 'getUser', args: { userId: id } }))?.relationship === r"
            a.until(rel, "demande reçue", arg=[ids[1], "pending_in"])
            a.core("acceptFriendRequest", userId=ids[1], wordsConfirmed=True)
            b.until(rel, "amis", arg=[ids[0], "friend"])
            dm = a.core("openDm", userId=ids[1])["id"]

            t = time.time()
            a.pg.evaluate("(dm) => window.__declinedCall.startDm(dm, false)", dm)
            b.until("() => !!window.__declinedCall.incoming", "ça sonne")
            b.pg.evaluate("() => window.__declinedCall.accept(false)")
            for x in pcs:
                x.until("() => window.__declinedCall.ready && window.__declinedCall.link?.ping != null", "liaison directe mesurée")
            print(f"Appel établi en {time.time() - t:.1f} s", flush=True)
            origin = [x.pg.evaluate("() => performance.timeOrigin") for x in pcs]
            a.pg.evaluate(WATCH, origin[1])
            b.pg.evaluate(WATCH, origin[0])
            lag = a.pg.evaluate(LAG)
            time.sleep(8)
            s = b.pg.evaluate("() => window.__declinedCall.engine.stats().audio")
            r = list(s["receivers"].values())[0]
            sizes = b.pg.evaluate("() => window.__voice")
            check("taille des paquets de voix indépendante de la parole", len(sizes) == 1, sizes)
            print("Voix seule : capture → arrivée chez l'autre :", spread(b.pg.evaluate("() => window.__in[0]")))
            print("  file de lecture :", json.dumps(r), "sortie", s["outputLatencyMs"], "ms")
            print("  passage à Rust :", spread([x[1] for x in a.pg.evaluate("() => window.__out")]))
            noise = a.pg.evaluate("() => { const u = window.__declinedCall.engine.audio; return { mode: u.noise, actif: !!u.denoiser, retard: u.denoiser?.latencyMs, leger: u.denoiser?.light } }")
            check("suppression de bruit active dans l'appli", noise["mode"] == "off" or noise["actif"], noise)
            check("la voix arrive", r["received"] > 100 and r["concealed"] < 10, r)

            a.pg.evaluate("() => window.__declinedCall.toggleCamera()")
            b.until("() => Object.values(window.__declinedCall.engine.stats().video)[0]?.rendered > 5", "caméra vue")
            a.pg.evaluate("""() => { navigator.mediaDevices.getDisplayMedia = async () => {
              const c = Object.assign(document.createElement('canvas'), { width: 1920, height: 1080 }), g = c.getContext('2d');
              setInterval(() => { g.fillStyle = '#23262b'; g.fillRect(0, 0, 1920, 1080); for (let i = 0; i < 40; i++) { g.fillStyle = `hsl(${i * 9} 40% 50%)`; g.fillRect((performance.now() / 4 + i * 97) % 1900, i * 27, 180, 20); } }, 33);
              return c.captureStream(30); } }""")
            a.pg.evaluate("() => window.__declinedCall.startScreen('1080p30', false)")
            b.until("(id) => window.__declinedCall.participants.some(s => s.userId === id && s.streaming)", "partage annoncé", arg=ids[0])
            time.sleep(4)
            check("0 spectateur : pas d'œil", a.pg.evaluate("() => window.__declinedCall.viewers.length === 0 && !document.querySelector('button.eye')"))
            t = time.time()
            b.pg.evaluate("(id) => window.__declinedCall.watch(id)", ids[0])
            a.until("(id) => window.__declinedCall.viewers[0] === id && !!document.querySelector('button.eye')", "spectateur affiché", arg=ids[1])
            print(f"  spectateur visible après {(time.time() - t) * 1000:.0f} ms")
            b.until("(id) => window.__declinedCall.engine.stats().video['screen:' + id]?.rendered > 5", "partage vu", arg=ids[0])
            for x in pcs:
                x.pg.evaluate("() => { for (const k in window.__in) window.__in[k] = []; window.__out = []; }")
            n0 = b.pg.evaluate("() => window.__declinedCall.engine.stats()")
            time.sleep(10)
            n1 = b.pg.evaluate("() => window.__declinedCall.engine.stats()")
            got = b.pg.evaluate("() => window.__in")
            out = a.pg.evaluate("() => window.__out")
            print("Voix + caméra + partage 1080p")
            print(f"  retard pris par le compteur audio d'Alice (PC saturé) : {a.pg.evaluate(LAG) - lag} ms")
            mid = sorted(got["0"])[len(got["0"]) // 2]
            check("la voix reste à l'heure avec la vidéo", mid < 110, f"{mid:.0f} ms")
            for k, name in (("0", "voix"), ("1", "caméra"), ("2", "écran")):
                print(f"  {name} : capture → arrivée :", spread(got[k]))
            print("  passage à Rust : voix", spread([x[1] for x in out if x[0] < 1000]), "| images", spread([x[1] for x in out if x[0] >= 1000]))
            for k, v in n1["video"].items():
                fps = (v["rendered"] - n0["video"][k]["rendered"]) / 10
                print(f"  {k.split(':')[0]} : {fps:.1f} images/s, {v['width']}x{v['height']} {v['codec']}")
                check(f"{k.split(':')[0]} fluide", fps > 22, f"{fps:.1f} images/s")
            print("  envoi :", json.dumps(a.pg.evaluate("() => window.__declinedCall.engine.stats().sending")))
            for x in pcs:
                ping = x.pg.evaluate("() => window.__declinedCall.link.ping")
                check(f"{x.name} mesure vraiment sa liaison", ping < 60, f"{ping} ms sur le même PC")
            print("  liaison :", json.dumps({k: v for k, v in a.pg.evaluate("() => window.__declinedCall.link").items() if k != "peers"}))
            try:
                import psutil

                def used(x):
                    l = [psutil.Process(x.proc.pid)]
                    l += l[0].children(recursive=True)
                    return sum(sum(q.cpu_times()[:2]) for q in l), sum(q.memory_info().private for q in l) >> 20

                c0 = [used(x)[0] for x in pcs]
                time.sleep(5)
                for x, c in zip(pcs, c0):
                    cpu, ram = used(x)
                    print(f"  {x.name} : {(cpu - c) / 5 * 100:.0f} % d'un cœur, {ram} Mo privés (version de développement)")
            except ImportError:
                pass

            b.pg.evaluate("(id) => window.__declinedCall.unwatch(id)", ids[0])
            a.until("() => window.__declinedCall.viewers.length === 0 && !document.querySelector('button.eye')", "départ : l'œil disparaît", 5)
            b.pg.evaluate("(id) => window.__declinedCall.watch(id)", ids[0])
            a.until("() => window.__declinedCall.viewers.length === 1", "de retour", 5)
            # Une réponse illisible, une seule fois : Tauri passe pour de bon à son mode de secours.
            a.pg.evaluate("() => { const f = window.fetch; window.fetch = (...x) => (window.fetch = f, Promise.reject(new Error('panne simulée'))); }")
            time.sleep(1)
            n0 = b.pg.evaluate("() => window.__declinedCall.engine.stats()")
            time.sleep(4)
            n1 = b.pg.evaluate("() => window.__declinedCall.engine.stats()")
            heard = [list(n["audio"]["receivers"].values())[0]["received"] for n in (n0, n1)]
            fps = {k.split(":")[0]: round((v["rendered"] - n0["video"][k]["rendered"]) / 4, 1) for k, v in n1["video"].items()}
            check("passerelle de secours : la voix continue", heard[1] - heard[0] > 120, f"{heard[1] - heard[0]} trames en 4 s")
            check("passerelle de secours : les images continuent", len(fps) == 2 and min(fps.values()) > 20, fps)
            relay = by_relay(root, a, b, dm)
            b.proc.kill()  # coupure brutale, sans au revoir
            t = time.time()
            if a.until("() => window.__declinedCall.viewers.length === 0", "coupure brutale : l'œil disparaît", 12):
                gone = time.time() - t
                check("spectateur retiré vite", gone < 4, f"{gone:.1f} s après la coupure")
            check("mon appel continue", a.pg.evaluate("() => window.__declinedCall.ready"))
            a.pg.evaluate("() => window.__declinedCall.hangUp()")
            time.sleep(0.5)
    finally:
        for x in pcs:
            x.proc.kill()
            x.proc.wait()
        if relay:
            relay.proc.kill()
            relay.proc.wait()
        time.sleep(1)
        shutil.rmtree(root, ignore_errors=True)
    print("\nRÉSULTAT :", "tout passe" if not failures else f"{len(failures)} échec(s) : " + ", ".join(failures))
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main()
