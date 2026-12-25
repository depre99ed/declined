"""Mesures de la « voix modifiée », hors ligne, sans jouer de son ni ouvrir de micro.

    powershell -File outils/voix-mesures/parole.ps1 <dossier>
    python outils/doux.py python -u outils/voix-mesures/mesurer.py <dossier> [<dossier des extraits>]

Il faut ffmpeg, node, numpy, scipy et faster-whisper (modèles « small » et « base » déjà présents).
La « reconnaissance » est un mélange de gaussiennes sur des MFCC : un substitut, pas un logiciel
d'identification. STOI est calculé ici (pas de bibliothèque) ; il baisse de lui-même quand le timbre bouge.
"""
import glob, os, re, subprocess, sys, wave
import numpy as np
from scipy.linalg import solve_toeplitz
from scipy.signal import resample_poly, stft

D = sys.argv[1]
EXTRACTS = sys.argv[2] if len(sys.argv) > 2 else None
MODES = ["very_low", "low", "high", "very_high", "report"]
NAMES = {"original": "original", "very_low": "très grave", "low": "grave", "high": "aiguë", "very_high": "très aiguë", "report": "reportage"}
os.makedirs(f"{D}/w48", exist_ok=True)
for f in glob.glob(f"{D}/wav/*.wav"):
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", f, "-ar", "48000", "-ac", "1", "-f", "f32le", f"{D}/w48/{os.path.basename(f)[:-4]}.f32"], check=True)
subprocess.run(["node", os.path.join(os.path.dirname(os.path.abspath(__file__)), "traiter.mjs"), D], check=True)
V = sorted({os.path.basename(f).split("_")[0] for f in glob.glob(f"{D}/w48/*.f32")})
LANG = open(f"{D}/langue.txt", encoding="utf-8").read().strip()
TRUTH = open(f"{D}/phrases.txt", encoding="utf-8").read().splitlines()
load = lambda p: np.fromfile(p, np.float32).astype(np.float64)
ORIG = {(v, i): load(f"{D}/w48/{v}_{i}.f32") for v in V for i in range(6)}
out = lambda m, v, c, i: ORIG[v, i] if m == "original" else load(f"{D}/out/{m}_{v}_{c}_{i}.f32")
r16 = lambda x: resample_poly(x, 1, 3)

if EXTRACTS:
    os.makedirs(EXTRACTS, exist_ok=True)
    for v in V:
        for i in (2, 5):
            for n, m in enumerate(["original"] + MODES):
                pcm = (np.clip(out(m, v, 0, i), -1, 1) * 32767).astype("<i2")
                with wave.open(f"{EXTRACTS}/{v} ({'français' if LANG == 'fr' else 'anglais'}) - phrase {i + 1} - {n} {NAMES[m]}.wav", "wb") as w:
                    w.setnchannels(1), w.setsampwidth(2), w.setframerate(48000), w.writeframes(pcm.tobytes())


def f0track(x):
    x = r16(x)
    win = np.fft.irfft(abs(np.fft.rfft(np.ones(1024), 4096)) ** 2)[:420]
    track = []
    for s in range(0, len(x) - 1024, 160):
        f = x[s:s + 1024]
        if np.sqrt(np.mean(f * f)) < 0.01:
            track.append(0)
            continue
        f = f - f.mean()
        r = np.fft.irfft(abs(np.fft.rfft(f, 4096)) ** 2)[:420]
        r = r / win * win[0] / r[0]
        top = r[40:400].max()
        peaks = [l for l in range(40, 400) if r[l] > 0.85 * top and r[l] >= r[l - 1] and r[l] >= r[l + 1]]
        track.append(16000 / peaks[0] if top >= 0.45 and peaks else 0)
    return np.array(track)


def formants(x, voiced):
    x = r16(x)
    x = np.append(x[0], x[1:] - 0.9 * x[:-1])
    found = []
    for k, s in enumerate(range(0, len(x) - 640, 160)):
        if k >= len(voiced) or not voiced[k]:
            continue
        f = x[s:s + 640] * np.hamming(640)
        r = np.correlate(f, f, "full")[639:658]
        if r[0] <= 0:
            continue
        r[0] *= 1.0001
        roots = np.roots(np.r_[1, -solve_toeplitz(r[:18], r[1:19])])
        roots = roots[np.imag(roots) > 0]
        fr, bw = np.angle(roots) * 16000 / (2 * np.pi), -np.log(abs(roots)) * 16000 / np.pi
        g = np.sort(fr[(fr > 200) & (fr < 5000) & (bw < 500)])
        if len(g) >= 3:
            found.append(g[:3])
    return np.median(np.array(found), axis=0)


mel = lambda f: 2595 * np.log10(1 + f / 700)
imel = lambda m: 700 * (10 ** (m / 2595) - 1)
FREQ = np.arange(257) * 16000 / 512
DCT = np.cos(np.pi / 26 * (np.arange(26) + 0.5)[:, None] * np.arange(1, 20)[None, :])
WARPS = [0.72, 0.78, 0.84, 0.9, 0.95, 1.0, 1.06, 1.12, 1.18, 1.25, 1.34]


def feats(x, warp=1.0):
    _, _, Z = stft(r16(x), 16000, nperseg=400, noverlap=240, nfft=512, boundary=None, padded=False)
    P = abs(Z) ** 2
    edges = imel(np.linspace(mel(100), mel(7000), 28)) * warp
    bank = np.array([np.clip(np.minimum((FREQ - a) / (c - a), (d - FREQ) / (d - c)), 0, None) for a, c, d in zip(edges, edges[1:], edges[2:])])
    C = np.log(bank @ P + 1e-10).T @ DCT
    en = 10 * np.log10(P.sum(0) + 1e-12)
    return np.hstack([C, np.gradient(C, axis=0)])[en > en.max() - 30]


def ll(X, g, reduce=True):
    w, mu, var = g
    L = np.log(w) - 0.5 * (np.log(2 * np.pi * var).sum(1) + ((X[:, None, :] - mu) ** 2 / var).sum(2))
    if not reduce:
        return L
    m = L.max(1, keepdims=True)
    return (m[:, 0] + np.log(np.exp(L - m).sum(1))).mean()


def gmm(X, K=16, steps=20):
    rng = np.random.default_rng(0)
    mu = X[rng.choice(len(X), K, replace=False)]
    var, w = np.tile(X.var(0), (K, 1)), np.ones(K) / K
    for _ in range(steps):
        L = ll(X, (w, mu, var), False)
        L -= L.max(1, keepdims=True)
        R = np.exp(L)
        R /= R.sum(1, keepdims=True)
        n = R.sum(0) + 1e-6
        w, mu = n / n.sum(), (R.T @ X) / n[:, None]
        var = np.maximum((R.T @ (X ** 2)) / n[:, None] - mu ** 2, 0.05 * X.var(0))
    return (w, mu, var)


def attack(m, informed):
    """Appris sur 5 phrases, essayé sur la 6e d'un autre appel.
    informed : connaît la méthode et apprend sur des voix connues passées dans le même mode (6 appels).
    Sinon : apprend sur les vraies voix et essaie toutes les déformations inverses."""
    good = 0
    for i in range(6):
        if informed:
            train = {v: np.vstack([feats(out(m, v, c, k))[::2] for c in range(1, 7) for k in range(6) if k != i]) for v in V}
        else:
            train = {v: np.vstack([feats(ORIG[v, k]) for k in range(6) if k != i]) for v in V}
        models = {v: gmm(train[v]) for v in V}
        for v in V:
            x = out(m, v, 0, i)
            tries = [feats(x)] if informed else [feats(x, a) for a in WARPS]
            score = {u: max(ll(t, models[u]) for t in tries) for u in V}
            good += max(score, key=score.get) == v
    return f"{good}/{6 * len(V)}"


def stoi(x, y):
    x, y = resample_poly(x, 5, 24), resample_poly(y, 5, 24)
    n = min(len(x), len(y))
    frames = lambda z: np.array([z[i:i + 256] * np.hanning(256) for i in range(0, n - 256, 128)])
    X, Y = frames(x), frames(y)
    e = 20 * np.log10(np.linalg.norm(X, axis=1) + 1e-12)
    X, Y = abs(np.fft.rfft(X[e > e.max() - 40], 512)).T, abs(np.fft.rfft(Y[e > e.max() - 40], 512)).T
    fr = np.arange(257) * 10000 / 512
    B = np.array([(fr >= 150 * 2 ** ((j - 0.5) / 3)) & (fr < 150 * 2 ** ((j + 0.5) / 3)) for j in range(15)], float)
    X, Y = np.sqrt(B @ X ** 2), np.sqrt(B @ Y ** 2)
    scores = []
    for m in range(30, X.shape[1] + 1):
        a, b = X[:, m - 30:m], Y[:, m - 30:m]
        b = b * (np.linalg.norm(a, axis=1, keepdims=True) / (np.linalg.norm(b, axis=1, keepdims=True) + 1e-12))
        b = np.minimum(b, a * (1 + 10 ** (15 / 20)))
        a, b = a - a.mean(1, keepdims=True), b - b.mean(1, keepdims=True)
        scores.append(np.mean((a * b).sum(1) / (np.linalg.norm(a, axis=1) * np.linalg.norm(b, axis=1) + 1e-12)))
    return np.mean(scores)


from faster_whisper import WhisperModel

WHISPER = {n: WhisperModel(n, device="cpu", compute_type="int8", cpu_threads=8, local_files_only=True) for n in ("small", "base")}


def words(s):
    s = s.lower().replace("7:30", "seven thirty").replace("7.30", "seven thirty").replace("730", "seven thirty")
    return [{"4": "four"}.get(w, w) for w in re.findall(r"[\w']+", s)]


def wrong(model, m):
    errors = total = 0
    for v in V:
        for i in range(6):
            seg, _ = WHISPER[model].transcribe(r16(out(m, v, 0, i)).astype(np.float32), language=LANG, beam_size=5, condition_on_previous_text=False)
            a, b = words(TRUTH[i]), words(" ".join(s.text for s in seg))
            d = np.arange(len(b) + 1)
            for k, x in enumerate(a, 1):
                p = d.copy()
                d[0] = k
                for j, y in enumerate(b, 1):
                    d[j] = min(p[j] + 1, d[j - 1] + 1, p[j - 1] + (x != y))
            errors += d[-1]
            total += len(a)
    return 100 * errors / total


print(f"Langue : {LANG} ; voix : {', '.join(V)}", flush=True)
TRACK = {(v, i): f0track(ORIG[v, i]) for v in V for i in range(6)}
for m in ["original"] + MODES:
    print(f"\n== {NAMES[m]} : mots faux small {wrong('small', m):.1f} %, base {wrong('base', m):.1f} %")
    for v in V:
        t, o = np.concatenate([f0track(out(m, v, 0, i)) for i in range(6)]), np.concatenate([TRACK[v, i] for i in range(6)])
        k = min(len(t), len(o))
        both = (t[:k] > 0) & (o[:k] > 0)
        melody = np.corrcoef(np.log(t[:k][both]), np.log(o[:k][both]))[0, 1]
        f = np.mean([formants(out(m, v, 0, i), TRACK[v, i] > 0) for i in range(6)], axis=0)
        extra = "" if m == "original" else f", STOI {np.mean([stoi(ORIG[v, i], out(m, v, 0, i)) for i in range(6)]):.2f}"
        print(f"  {v:6} hauteur {np.median(t[t > 0]):4.0f} Hz, mélodie suivie {melody:+.2f}, F1/F2/F3 {f[0]:.0f}/{f[1]:.0f}/{f[2]:.0f}{extra}")
    line = f"  reconnu (hasard 6/{6 * len(V)}) : par déformation inverse {attack(m, False)}"
    print(line + ("" if m == "original" else f", par qui connaît la méthode {attack(m, True)}"), flush=True)
