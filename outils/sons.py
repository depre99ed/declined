"""Tous les sons de Declined : une seule famille, composée ici, sans aucun enregistrement.

    python outils/sons.py [dossier]          écrit les .ogg de l'appli

Le « bloup » : un corps presque pur dont la hauteur glisse au tout début, des harmoniques qui s'éteignent avant lui, un
filtre qui se referme, un souffle d'attaque de quelques millisecondes, et une petite pièce chaleureuse autour.
"""
import subprocess, sys, tempfile, wave
from pathlib import Path
import numpy as np
from scipy.signal import butter, fftconvolve, sosfilt, sosfiltfilt

SR = 48_000
TAU = 2 * np.pi

# Gamme : ré majeur pentatonique, registre médium (220 à 900 Hz).
N = {n: 440 * 2 ** (k / 12) for n, k in {"G2": -26, "A2": -24, "B2": -22, "D3": -19, "F#3": -15, "A3": -12, "B3": -10, "D4": -7, "E4": -5, "F#4": -3, "A4": 0, "B4": 2, "D5": 5, "E5": 7, "F#5": 9, "A5": 12}.items()}

# Bois : (harmonique, niveau, vitesse d'extinction par rapport au corps), glissé, brillance, souffle du maillet, saturation.
WOOD = dict(partials=((1, 1.0, 1.0), (2, 0.10, 2.2), (3.93, 0.24, 4.5), (9.2, 0.10, 10.0)), bend=0.07, bend_ms=9, bright=6500, tick=0.24, drive=1.15, sub=0.10)


def lp(x, f, order=2):
    return sosfilt(butter(order, min(f, SR * 0.45), fs=SR, output="sos"), x)


def note(m, f, ms, vel=1.0, rng=None):
    """Une note : `ms` est le temps que met le corps à perdre 60 dB."""
    n = int(SR * (ms * 1.15 + 30) / 1000)
    t = np.arange(n) / SR
    y = np.zeros(n)
    for cents, share in ((-2.5, 0.5), (2.5, 0.5)):  # deux voix à peine désaccordées
        ff = f * 2 ** (cents / 1200) * (1 + m["bend"] * np.exp(-t / (m["bend_ms"] / 1000)))
        ph = TAU * np.cumsum(ff) / SR
        for k, a, d in m["partials"]:
            if f * k < 9000:
                # Double pente : un départ net, puis une queue douce.
                e = 0.7 * np.exp(-6.9 * d * t / (ms / 1000)) + 0.3 * np.exp(-14 * d * t / (ms / 1000))
                y += share * a * vel ** (0.4 * (k - 1)) * np.sin(k * ph) * e
    y += m["sub"] * np.sin(TAU * f / 2 * t) * np.exp(-10 * t / (ms / 1000))
    # Filtre qui se referme : fondu entre une version claire et une version feutrée.
    close = np.exp(-t / 0.045)
    y = lp(y, m["bright"] * (0.7 + 0.5 * vel)) * close + lp(y, m["bright"] * 0.5) * (1 - close)
    # Souffle du maillet : 4 ms, sans aigu agressif.
    k = int(SR * 0.012)
    noise = sosfilt(butter(2, (700, 2800), "band", fs=SR, output="sos"), rng.standard_normal(k)) * np.exp(-np.arange(k) / (SR * 0.0022))
    y[:k] += m["tick"] * vel * noise
    a = int(SR * 0.0035)
    y[:a] *= np.sin(np.linspace(0, np.pi / 2, a)) ** 2
    y[-a:] *= np.linspace(1, 0, a)
    return vel * np.tanh(m["drive"] * y) / np.tanh(m["drive"])


# (départ ms, note, extinction ms, force)
MSG = [(0, "D5", 170, 0.75), (72, "A4", 330, 1.0)]
CUES = {
    "message": (0.45, MSG),
    "mention": (0.60, [(0, "D5", 160, 0.8), (72, "A4", 180, 0.9), (150, "E5", 400, 1.0)]),
    "friend": (0.90, [(0, "D4", 300, 0.8), (105, "F#4", 300, 0.85), (210, "A4", 330, 0.9), (330, "D5", 520, 1.0), (330, "F#4", 480, 0.45)]),
    "join": (0.60, [(0, "A4", 210, 0.85), (95, "D5", 460, 1.0), (95, "D4", 340, 0.35)]),
    "leave": (0.60, [(0, "D5", 210, 0.85), (95, "A4", 460, 1.0), (95, "A3", 340, 0.35)]),
    "hangup": (0.60, [(0, "A4", 170, 0.9), (85, "F#4", 190, 0.9), (180, "D4", 400, 1.0)]),
    "mute": (0.26, [(0, "E4", 60, 0.75), (55, "B3", 150, 1.0)]),
    "unmute": (0.26, [(0, "B3", 60, 0.75), (55, "E4", 150, 1.0)]),
    "deafen": (0.40, [(0, "D5", 100, 0.75), (62, "A4", 110, 0.85), (128, "D4", 260, 1.0)]),
    "undeafen": (0.40, [(0, "D4", 100, 0.75), (62, "A4", 110, 0.85), (128, "D5", 260, 1.0)]),
    "stream_start": (0.80, [(0, "D4", 230, 0.75), (85, "A4", 230, 0.85), (170, "B4", 240, 0.85), (275, "E5", 520, 1.0), (275, "A4", 440, 0.4)]),
    "stream_stop": (0.70, [(0, "E5", 200, 0.8), (85, "B4", 200, 0.85), (170, "A4", 220, 0.9), (265, "D4", 430, 1.0)]),
    "launch": (1.60, [(0, "D3", 1100, 0.55), (0, "D4", 420, 0.8), (150, "A4", 420, 0.85), (300, "F#4", 420, 0.8), (480, "D5", 1050, 1.0), (480, "A4", 950, 0.45), (500, "F#4", 900, 0.35)]),
    "lock": (0.40, [(0, "A4", 80, 0.7), (70, "A3", 270, 1.0)]),
    "unlock": (0.50, [(0, "A3", 90, 0.7), (70, "A4", 150, 0.85), (150, "D5", 330, 0.95)]),
}


def ring_opening():
    """Le motif de l'ouverture, qui change d'accord, avec une réponse de deux notes et une basse.
    (feutré, départ s, note, extinction s, force, position de -1 à gauche à 1 à droite)"""
    out, bar = [], 1.8
    tunes = ((("D4", "A4", "F#4", "D5"), ("B4", "A4")), (("B3", "F#4", "D4", "B4"), ("A4", "F#4")), (("D4", "B4", "A4", "D5"), ("E5", "D5")), (("E4", "A4", "B4", "E5"), ("D5", "A4")))
    for b, (call, answer) in enumerate(tunes):
        out += [(False, b * bar + at, n, 0.75, v, -0.12) for at, n, v in zip((0, 0.15, 0.3, 0.48), call, (0.8, 0.85, 0.8, 1.0))]
        out += [(False, b * bar + at, n, 0.7, v, 0.3) for at, n, v in zip((0.96, 1.2), answer, (0.62, 0.7))]
    out += [(False, b * bar + 0.48, n, 0.8, 0.4, 0.2) for b, n in enumerate(("A4", "F#4", "B4", "A4"))]
    for b, n in enumerate(("D3", "B2", "G2", "A2")):
        out += [(True, b * bar, n, 1.5, 0.75, 0), (True, b * bar + 1.35, n, 0.6, 0.4125, 0)]
    return out


def ring_calling():
    """Cousin de l'appel entrant, en plus doux : l'écho comble tout, aucun silence pendant qu'on attend."""
    out = []
    for bar, tune in ((0, ("D4", "A4", "B4", "F#4")), (1800, ("B3", "F#4", "A4", "E4"))):
        out += [(bar, tune[0] + "-", 1300, 0.5)]
        for echo, g in ((0, 1.0), (900, 0.5)):
            out += [(bar + echo + 225 * i, n, 620, g * v) for i, (n, v) in enumerate(zip(tune, (0.85, 0.8, 1.0, 0.85)))]
    return out


LOOPS = {
    "ring_in": (7.2, ring_opening()),
    "ring_out": (3.6, ring_calling()),
}
# Niveau visé (LUFS approché) : tous égaux, sauf les gestes répétés, plus discrets.
LEVEL = {"mute": -22.5, "unmute": -22.5, "deafen": -22, "undeafen": -22, "ring_in": -19, "ring_out": -23, "lock": -22, "unlock": -22}


def room(y, rng_seed, loop):
    """Petite pièce : quelques réflexions serrées et 140 ms de queue assourdie, différentes à gauche et à droite."""
    out = []
    for side in range(2):
        rng = np.random.default_rng([rng_seed, side])
        n = int(SR * 0.22)
        t = np.arange(n) / SR
        ir = lp(rng.standard_normal(n), 2600) * np.exp(-6.9 * t / 0.14)
        ir[: int(SR * 0.006)] = 0
        ir *= 0.17 / np.sqrt(np.sum(ir**2))
        wet = fftconvolve(y, ir)
        if loop:  # la queue de la fin revient au début : raccord exact
            w = wet[: len(y)].copy()
            w[: len(wet) - len(y)] += wet[len(y):]
            wet = w
        else:
            wet = wet[: len(y)]
        out.append(y + wet)
    return np.array(out)


def ensemble(dur, notes, level):
    """Plusieurs voix placées dans l'espace, avec écho et pièce ; la basse reste au sec. Boucle à raccord exact."""
    n = round(SR * dur)
    x, send = np.zeros((2, n)), np.zeros((2, n))
    human = np.random.default_rng(2)
    for soft, at, nn, s, v, pan in notes:
        m = 69 + round(12 * np.log2(N[nn] / 440))
        v *= 1 + human.uniform(-0.05, 0.05)
        y = note({**WOOD, "tick": 0.08, "bright": 1800} if soft else WOOD, N[nn], s * 1000, v, rng=np.random.default_rng([8 if soft else 7, m]))
        idx = (int(SR * (at + human.uniform(0, 0.006))) + np.arange(len(y))) % n
        for c, turn in enumerate((np.cos, np.sin)):
            z = 1.41 * turn((pan + 1) * np.pi / 4) * y
            np.add.at(x[c], idx, z)
            if not soft:
                np.add.at(send[c], idx, z)
    for i in range(1, 5):  # écho, d'un côté puis de l'autre
        x += 0.22**i * np.roll(send[:: -1 if i % 2 else 1], int(SR * 0.45 * i), axis=1)
    k = int(SR * 0.7 * 1.3)
    for c in (0, 1):
        ir = sosfilt(butter(2, (180, 4200), "band", fs=SR, output="sos"), np.random.default_rng([9, c]).standard_normal(k)) * np.exp(-6.9 * np.arange(k) / SR / 0.7)
        ir[: int(SR * 0.012)] = 0
        x[c] += fftconvolve(np.tile(send[c], 3), ir * 0.24 / np.sqrt((ir**2).sum()))[2 * n : 3 * n]
    x = sosfiltfilt(butter(2, 45, "high", fs=SR, output="sos"), np.tile(x, 3), axis=1)[:, n : 2 * n]
    top = 10 ** (-2 / 20)
    for _ in range(3):
        x *= 10 ** ((level - loudness(x)) / 20)
        if np.abs(x).max() > top:
            x = top * np.tanh(x / top)
    return x


def loudness(x):
    """Niveau ressenti : pondéré comme l'oreille (K), sur les 200 ms les plus fortes."""
    sos = butter(2, 90, "high", fs=SR, output="sos")
    y = sosfilt(sos, x, axis=1)
    y = y + 0.58 * sosfilt(butter(1, 1600, "high", fs=SR, output="sos"), y, axis=1)
    n = int(SR * 0.2)
    p = np.convolve(np.sum(y**2, axis=0) / 2, np.ones(n) / n, "same")
    return 10 * np.log10(p.max() + 1e-12)


def render(name):
    loop = name in LOOPS
    dur, notes = (LOOPS if loop else CUES)[name]
    if name == "ring_in":
        return ensemble(dur, notes, LEVEL[name])
    n = round(SR * dur)
    y = np.zeros(n)
    for i, (at, nn, ms, v) in enumerate(notes):
        rng = np.random.default_rng([7, i])
        s = note(WOOD, N[nn[:-1]] / 2 if nn.endswith("-") else N[nn], ms, v, rng=rng)  # « - » : une octave dessous
        a = int(SR * at / 1000)
        if loop:
            idx = (a + np.arange(len(s))) % n
            np.add.at(y, idx, s)
        else:
            y[a : a + len(s)] += s[: n - a]
    if loop:  # filtre sans phase, sur trois tours, on garde celui du milieu
        y = sosfiltfilt(butter(2, 60, "high", fs=SR, output="sos"), np.tile(y, 3))[n : 2 * n]
    else:
        y = sosfilt(butter(2, 60, "high", fs=SR, output="sos"), y)
    x = room(y, 11, loop)
    if not loop:
        f = int(SR * 0.07)
        x[:, -f:] *= np.cos(np.linspace(0, np.pi / 2, f)) ** 2
    x *= 10 ** ((LEVEL.get(name, -20) - loudness(x)) / 20)
    top = 10 ** (-3 / 20)
    if np.abs(x).max() > top:  # arrondit les crêtes au lieu de les couper
        x = top * np.tanh(x / top)
    return x


def write_wav(path, x):
    d = np.random.default_rng(3).random(x.shape) - np.random.default_rng(4).random(x.shape)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR)
        w.writeframes(np.clip(np.round(x * 32767 + d * 0.5), -32768, 32767).astype("<i2").T.tobytes())


def measure(name, x):
    y = x.mean(0)
    s = np.abs(np.fft.rfft(y)) ** 2
    f = np.fft.rfftfreq(len(y), 1 / SR)
    seam = f" raccord {abs(x[:, 0] - x[:, -1]).max():.4f}" if name in LOOPS else ""
    print(f"{name:13} {x.shape[1] / SR:4.2f} s  crête {20 * np.log10(np.abs(x).max()):6.1f}  niveau {loudness(x):6.1f}  centre {np.sum(f * s) / s.sum():5.0f} Hz  >2,5k {100 * s[f > 2500].sum() / s.sum():4.1f} %  >5k {100 * s[f > 5000].sum() / s.sum():5.2f} %{seam}")


if __name__ == "__main__":
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "app/ui/src/assets/sounds"
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        for c in [*CUES, *LOOPS]:
            x = render(c)
            wav = Path(tmp) / f"{c}.wav"
            write_wav(wav, x)
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libopus", "-b:a", "96k", "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact", out / f"{c}.ogg"], check=True)
            measure(c, x)
