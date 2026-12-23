#!/usr/bin/env python3
"""Six sons livrés avec la table de sons, composés par synthèse dans la famille « verre » de sons.py.

    python outils/sons_table.py [DOSSIER]     (par défaut : app/ui/src/assets/soundboard)

Aucun échantillon : seulement des modes de verre dont la hauteur bouge. ffmpeg (libopus) les encode.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

from sons_base import GLASS_MODES, SEED, SR, TAU, Note, NoiseBank, Room, finish_edges, normalize, samples, smooth_attack, smooth_release, synth_note, write_wav

D4, FS4, A4, D5, FS5, A5, D6 = 62, 66, 69, 74, 78, 81, 86


def hz(midi):
    return 440.0 * 2.0 ** ((midi - 69.0) / 12.0)


def glass(freq, life, bright=1.0, attack=0.004):
    """Verre dont la hauteur suit `freq` (Hz, un point par échantillon). `life` : extinction en secondes."""
    t = np.arange(len(freq)) / SR
    phase = TAU * np.cumsum(freq) / SR
    out = np.zeros(len(freq))
    for ratio, amp, decay, _, _ in GLASS_MODES:
        f = freq * ratio
        level = amp * (bright if ratio > 1.1 else 1.0) / np.sqrt(1.0 + (f / 2600.0) ** 4)
        out += level * np.sin(ratio * phase) * np.exp(-t / (life * decay))
    return out * smooth_attack(t, attack) * smooth_release(len(freq), 0.3)


def put(track, start_ms, part, gain=1.0):
    i = samples(start_ms)
    track[i:i + len(part)] += gain * part


def drop(rng, bank):
    """Goutte : la bulle se referme, la hauteur monte d'un coup."""
    y = np.zeros(samples(620))
    for start, low, high, gain in ((10, 390, 1350, 1.0), (170, 520, 1720, 0.45), (290, 610, 1960, 0.2)):
        t = np.arange(samples(230)) / SR
        put(y, start, glass(low + (high - low) * (1 - np.exp(-t / 0.045)) ** 2, 0.085, 0.35), gain)
    return y, -21.0


def spring(rng, bank):
    """Ressort : une corde de verre qui se détend en ralentissant."""
    t = np.arange(samples(1150)) / SR
    wobble = np.sin(TAU * (15.0 * t - 4.2 * t * t))
    return glass(235.0 * 2.0 ** ((9.0 * wobble * np.exp(-t / 0.42) + 5.0 * np.exp(-t / 0.05)) / 12.0), 0.62, 1.5), -23.0


def victory(rng, bank):
    """Victoire : l'accord grimpe, puis brille."""
    y = np.zeros(samples(1700))
    notes = [Note(i * 92, p, 380, 0.85, 0, 0.7) for i, p in enumerate((D4, FS4, A4, D5))]
    notes += [Note(430, p, 1180, g, 0, 0.75) for p, g in ((D4, 0.5), (A4, 0.6), (D5, 1.0), (FS5, 0.75), (A5, 0.5))]
    notes += [Note(640 + 95 * i, p, 330, 0.24, 0, 0.8) for i, p in enumerate((D6, A5, D6, 90, D6))]
    for n in notes:
        put(y, n.start, synth_note(n, "verre", bank, rng)[0])
    return y, -22.5


def fail(rng, bank):
    """Raté : quatre marches vers le bas, la dernière s'affaisse."""
    y = np.zeros(samples(2250))
    for start, pitch, ms in ((10, 58, 330), (350, 57, 330), (690, 56, 330), (1030, 55, 1180)):
        t = np.arange(samples(ms)) / SR
        last = ms > 1000
        bend = 0.9 * np.exp(-t / 0.035) + (0.55 * np.sin(TAU * 5.6 * t) * np.minimum(1, t / 0.25) - 2.6 * (t / t[-1]) ** 2 if last else -0.35 * (t / t[-1]) ** 2)
        put(y, start, glass(hz(pitch + 12 + bend), 0.75 if last else 0.3, 1.7, 0.018))
    return y, -23.0


def suspense(rng, bank):
    """Suspense : un roulement qui se resserre, un silence, un coup."""
    y = np.zeros(samples(2500))
    at, i = 10.0, 0
    while at < 1560:
        k = at / 1560
        put(y, at, synth_note(Note(0, 45 + (i % 2) * 5, 170, 1, 0, 0.45), "verre", bank, rng)[0], 0.22 + 0.7 * k * k)
        at += 96 - 50 * k + rng.uniform(-3, 3)
        i += 1
    for p, g in ((38, 1.0), (50, 1.0), (57, 0.7), (62, 0.55), (74, 0.3)):
        put(y, 1810, synth_note(Note(0, p, 670, 1, 0, 0.95), "verre", bank, rng)[0], 1.5 * g)
    return y, -21.0


def crickets(rng, bank):
    """Grillons : le silence gêné après une mauvaise blague."""
    y = np.zeros(samples(2300))
    for start, gain, f in ((30, 1.0, 2950.0), (560, 0.45, 3180.0), (800, 1.0, 2950.0), (1330, 0.4, 3180.0), (1590, 0.9, 2950.0)):
        for i in range(5):
            t = np.arange(samples(34)) / SR
            put(y, start + 47 * i, np.sin(TAU * f * (1 + 0.012 * np.sin(TAU * 31 * t)) * t) * np.sin(np.pi * t / t[-1]) ** 2, gain * (0.55 + 0.11 * i))
    return y, -25.0


SOUNDS = {"goutte": drop, "ressort": spring, "victoire": victory, "rate": fail, "suspense": suspense, "grillons": crickets}


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "app/ui/src/assets/soundboard"
    out.mkdir(parents=True, exist_ok=True)
    bank = NoiseBank(np.random.default_rng(SEED))
    room = Room("verre", np.random.default_rng(SEED + 1))
    with tempfile.TemporaryDirectory() as tmp:
        for i, (name, make) in enumerate(SOUNDS.items()):
            rng = np.random.default_rng([SEED, i])
            mid, level = make(rng, bank)
            audio = room.render(mid, 0.12 * np.roll(mid, 37), False)
            finish_edges(audio, False)
            wav = Path(tmp) / f"{name}.wav"
            write_wav(wav, normalize(audio, level), rng)
            ogg = out / f"{name}.ogg"
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libopus", "-b:a", "72k", "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact", ogg], check=True)
            print(f"{name:9} {audio.shape[1] / SR:4.2f} s  {ogg.stat().st_size / 1024:5.1f} Kio  crête {20 * np.log10(np.abs(audio).max()):5.1f} dB")


if __name__ == "__main__":
    main()
