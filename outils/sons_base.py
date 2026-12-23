#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
Declined — identité sonore
Usage : python sons.py DOSSIER

Trois interprétations d'une même cellule mélodique :
Ré — Sol — La, une quarte juste suivie d'un ton.

Le premier intervalle est la signature miniature.
La troisième note prolonge le geste pour les événements importants.
Le mouvement inverse accompagne les départs et les coupures.
"""

import argparse
import wave
from pathlib import Path
from typing import NamedTuple

import numpy as np


SR = 48_000
TAU = 2.0 * np.pi
SEED = 0xDEC11ED
PEAK_LIMIT = 10.0 ** (-3.05 / 20.0)

FAMILIES = ("bois", "verre", "souffle")

D3, G3, A3 = 50, 55, 57
D4, E4, G4, A4 = 62, 64, 67, 69
D5, G5, A5 = 74, 79, 81


class Note(NamedTuple):
    start: float
    pitch: float
    duration: float
    gain: float = 1.0
    pan: float = 0.0
    touch: float = 0.55


class Sound(NamedTuple):
    duration: float
    level: float
    notes: list
    loop: bool = False


def samples(ms):
    return int(round(ms * SR / 1000.0))


def frequency(midi):
    return 440.0 * 2.0 ** ((midi - 69.0) / 12.0)


def db(value):
    return 10.0 ** (value / 20.0)


def cell(root, starts, lengths, gains, touch=0.55,
         down=False, width=0.10):
    """Cellule de deux ou trois notes. Les temps sont en millisecondes."""
    count = len(starts)
    assert count in (2, 3)
    assert count == len(lengths) == len(gains)

    intervals = (0, 5, 7)[:count]
    if down:
        intervals = intervals[::-1]

    positions = np.linspace(-width, width, count)
    if down:
        positions = positions[::-1]

    return [
        Note(start, root + interval, length, gain, float(pan), touch)
        for start, interval, length, gain, pan in zip(
            starts, intervals, lengths, gains, positions
        )
    ]


def score():
    """
    Les niveaux sont des cibles RMS pondérées sur les passages actifs.
    Les gains individuels règlent le phrasé à l'intérieur de chaque son.
    """
    return {
        # Signature complète, avec une ombre aiguë très éloignée.
        "launch": Sound(
            1620, -22.5,
            cell(D4, (18, 224, 354), (665, 730, 1080),
                 (0.78, 0.91, 1.00), 0.57, width=0.15)
            + [
                Note(26, D3, 840, 0.31, -0.035, 0.24),
                Note(366, A3, 890, 0.24, 0.045, 0.22),
            ]
            + cell(D5, (832, 1038, 1168), (322, 310, 397),
                   (0.095, 0.115, 0.105), 0.18, width=0.19)
        ),

        # La miniature la plus fréquente reste particulièrement ronde.
        "message": Sound(
            425, -25.0,
            cell(D4, (6, 91), (193, 305),
                 (0.73, 1.00), 0.43, width=0.065)
        ),

        "mention": Sound(
            580, -22.5,
            cell(D4, (7, 116, 188), (258, 297, 361),
                 (0.76, 0.88, 1.00), 0.64)
            + [Note(194, D5, 244, 0.145, -0.08, 0.29)]
        ),

        "send": Sound(
            144, -34.5,
            cell(D4, (4, 41), (62, 89),
                 (0.74, 1.00), 0.20, down=True, width=0.025)
        ),

        "friend": Sound(
            785, -23.0,
            cell(D4, (9, 149, 240), (330, 365, 502),
                 (0.71, 0.85, 1.00), 0.55, width=0.13)
            + [
                Note(246, A3, 435, 0.23, -0.04, 0.23),
                Note(412, D5, 323, 0.19, 0.12, 0.30),
            ]
        ),

        "join": Sound(
            458, -24.0,
            cell(A3, (7, 116), (243, 310),
                 (0.73, 1.00), 0.47, width=0.11)
            + [Note(120, A4, 202, 0.115, -0.08, 0.23)]
        ),

        "leave": Sound(
            462, -24.5,
            cell(A3, (7, 116), (232, 315),
                 (0.86, 0.91), 0.42, down=True, width=0.11)
        ),

        "hangup": Sound(
            488, -24.0,
            cell(A3, (6, 93, 166), (165, 189, 294),
                 (0.74, 0.84, 1.00), 0.38, down=True, width=0.075)
            + [Note(170, D3, 252, 0.21, 0.0, 0.17)]
        ),

        # Microphone : deux notes rapprochées dans le médium.
        "mute": Sound(
            201, -26.0,
            cell(D4, (4, 65), (85, 119),
                 (0.82, 1.00), 0.48, down=True, width=0.045)
        ),

        "unmute": Sound(
            214, -25.5,
            cell(D4, (4, 65), (91, 131),
                 (0.72, 1.00), 0.53, width=0.045)
        ),

        # Écoute : trois notes plus graves et une articulation plus sèche.
        "deafen": Sound(
            218, -25.5,
            cell(A3, (4, 48, 105), (67, 75, 98),
                 (0.82, 0.68, 1.00), 0.65, down=True, width=0.07)
            + [Note(106, D3, 93, 0.24, 0.0, 0.29)]
        ),

        "undeafen": Sound(
            218, -25.0,
            cell(A3, (4, 58, 103), (77, 75, 99),
                 (0.73, 0.78, 1.00), 0.68, width=0.07)
            + [Note(5, D3, 91, 0.21, 0.0, 0.27)]
        ),

        "stream_start": Sound(
            584, -23.5,
            cell(G4, (8, 127, 207), (268, 305, 343),
                 (0.76, 0.88, 0.94), 0.48, width=0.16)
            + [
                Note(9, G3, 405, 0.34, -0.055, 0.25),
                Note(212, D4, 333, 0.23, 0.055, 0.22),
            ]
        ),

        "stream_stop": Sound(
            575, -24.0,
            cell(G4, (8, 94, 210), (227, 273, 333),
                 (0.80, 0.86, 1.00), 0.42, down=True, width=0.16)
            + [Note(214, G3, 317, 0.34, 0.0, 0.24)]
        ),

        "lock": Sound(
            343, -26.0,
            cell(G3, (5, 111), (118, 203),
                 (0.69, 1.00), 0.72, down=True, width=0.035)
            + [Note(114, G4, 81, 0.13, 0.0, 0.55)]
        ),

        "unlock": Sound(
            377, -25.5,
            cell(G3, (5, 91), (141, 256),
                 (0.73, 1.00), 0.58, width=0.055)
            + [Note(95, 72, 151, 0.12, 0.05, 0.39)]
        ),

        # Une appoggiature assombrie donne une hésitation sans alarme.
        "error": Sound(
            394, -23.5,
            cell(D4, (6, 80, 184), (138, 155, 184),
                 (0.78, 0.69, 1.00), 0.60, down=True, width=0.045)
            + [
                Note(83, 66, 94, 0.19, -0.025, 0.30),
                Note(187, D3, 167, 0.29, 0.0, 0.24),
            ]
        ),

        # Huit temps à 100 BPM. Deux phrases, puis une levée grave.
        "ring_in": Sound(
            4800, -23.0,
            cell(D4, (120, 345, 495), (620, 670, 990),
                 (0.78, 0.90, 1.00), 0.48, width=0.14)
            + [
                Note(126, D3, 1110, 0.28, -0.055, 0.20),
                Note(500, A3, 991, 0.21, 0.055, 0.19),
                Note(1245, G4, 460, 0.24, 0.13, 0.22),
                Note(1395, A4, 610, 0.27, -0.11, 0.20),
            ]
            + cell(A3, (2520, 2745, 2895), (605, 665, 880),
                   (0.70, 0.83, 0.92), 0.43, width=0.13)
            + [
                Note(2524, D3, 975, 0.24, 0.04, 0.18),
                Note(3350, G4, 515, 0.39, -0.10, 0.28),
                Note(3500, A4, 700, 0.45, 0.10, 0.28),
                Note(4320, G3, 468, 0.17, -0.035, 0.16),
            ],
            loop=True
        ),

        # Une respiration longue entre les appels, presque confidentielle.
        "ring_out": Sound(
            3600, -31.5,
            cell(D4, (95, 345), (605, 890),
                 (0.75, 1.00), 0.23, width=0.055)
            + [
                Note(103, D3, 945, 0.23, 0.0, 0.14),
                Note(352, D4, 750, 0.15, -0.035, 0.16),
                Note(3190, G3, 399, 0.105, 0.025, 0.12),
            ],
            loop=True
        ),
    }


# Chaque mode est défini par son rapport de fréquence, son amplitude,
# sa durée de décroissance relative, son désaccord et sa position.
#
# La fondamentale est accompagnée d'un mode sympathique légèrement
# désaccordé. Les modes supérieurs s'éteignent indépendamment.

WOOD_MODES = (
    (1.0000, 1.000, 1.000,  0.0,  0.00),
    (1.0042, 0.115, 0.770,  0.8, -0.11),
    (1.9960, 0.210, 0.620, -1.6,  0.07),
    (2.7620, 0.185, 0.310,  3.1, -0.13),
    (3.9720, 0.315, 0.400, -2.0,  0.12),
    (5.1830, 0.113, 0.220,  4.3, -0.08),
    (6.7200, 0.077, 0.165, -3.4,  0.15),
    (9.1300, 0.044, 0.115,  1.5, -0.14),
)

GLASS_MODES = (
    (1.0000, 1.000, 1.000,  0.0,  0.00),
    (1.0048, 0.235, 0.925,  0.5,  0.14),
    (1.9970, 0.092, 0.660, -1.2, -0.07),
    (2.3160, 0.265, 0.615,  2.1, -0.14),
    (2.3250, 0.106, 0.515, -1.4,  0.16),
    (3.7460, 0.147, 0.400,  1.8,  0.09),
    (4.9100, 0.073, 0.315, -2.2, -0.13),
    (5.7820, 0.057, 0.220,  3.0,  0.11),
    (7.4600, 0.032, 0.160, -1.4, -0.09),
)

AIR_MODES = (
    (1.0000, 1.000, 1.000,  0.0,  0.00),
    (0.9962, 0.175, 0.920, -0.7, -0.15),
    (1.0053, 0.115, 0.830,  0.3,  0.16),
    (2.0010, 0.306, 0.750, -1.0,  0.05),
    (2.9960, 0.168, 0.610,  1.7, -0.10),
    (4.0080, 0.082, 0.470, -2.0,  0.11),
    (4.9930, 0.051, 0.340,  1.4, -0.12),
    (6.0120, 0.024, 0.240, -1.2,  0.08),
)

MODES = {
    "bois": WOOD_MODES,
    "verre": GLASS_MODES,
    "souffle": AIR_MODES,
}


def smooth_attack(t, duration):
    x = np.minimum(t / duration, 1.0)
    return 0.5 - 0.5 * np.cos(np.pi * x)


def smooth_release(size, fraction):
    """Extinction à pente nulle, indépendante de la phase de l'oscillateur."""
    result = np.ones(size, dtype=np.float64)
    length = max(2, min(size, int(round(size * fraction))))
    x = np.linspace(0.0, np.pi, length)
    result[-length:] = 0.5 + 0.5 * np.cos(x)
    return result


def normalized_noise(rng, spectrum, size):
    white = rng.standard_normal(size)
    shaped = np.fft.irfft(np.fft.rfft(white) * spectrum, n=size)
    shaped -= np.mean(shaped)
    return shaped / max(np.sqrt(np.mean(shaped * shaped)), 1e-12)


class NoiseBank:
    """Réservoirs de bruit coloré. Chaque frappe prélève un segment différent."""

    def __init__(self, rng):
        self.size = 1 << 17
        f = np.fft.rfftfreq(self.size, 1.0 / SR)

        def band(center, width):
            return np.exp(-0.5 * ((f - center) / width) ** 2)

        highpass = f * f / (f * f + 145.0 ** 2)

        self.wood = normalized_noise(
            rng,
            highpass * (
                0.84 * band(740.0, 345.0)
                + 0.60 * band(1500.0, 540.0)
                + 0.17 * band(2750.0, 660.0)
            ),
            self.size
        )

        self.glass = normalized_noise(
            rng,
            highpass * (
                0.48 * band(1050.0, 430.0)
                + 0.84 * band(2010.0, 570.0)
                + 0.20 * band(3400.0, 630.0)
            ),
            self.size
        )

        self.air = normalized_noise(
            rng,
            highpass * (
                0.58 * band(510.0, 225.0)
                + 0.83 * band(1040.0, 390.0)
                + 0.40 * band(1920.0, 570.0)
                + 0.11 * band(3240.0, 710.0)
            ),
            self.size
        )

        self.breath = normalized_noise(
            rng,
            np.exp(-0.5 * (f / 31.0) ** 2),
            self.size
        )

        self.flutter = normalized_noise(
            rng,
            np.exp(-0.5 * (f / 5.5) ** 2),
            self.size
        )

    def take(self, source, size, rng):
        if size > self.size:
            raise ValueError("Note trop longue pour le réservoir de bruit.")
        offset = int(rng.integers(0, self.size - size + 1))
        return source[offset:offset + size]


def synth_note(note, family, bank, rng):
    """Renvoie le signal central et sa composante latérale."""
    size = samples(note.duration)
    t = np.arange(size, dtype=np.float64) / SR
    duration = size / SR
    touch = float(np.clip(note.touch, 0.0, 1.0))

    f0 = frequency(note.pitch)
    f0 *= 2.0 ** (rng.uniform(-1.35, 1.35) / 1200.0)

    if family == "bois":
        attack_time = 0.0061 - 0.0030 * touch
        life = 0.265
        bend = 0.0040 + 0.0035 * touch
        bend_time = 0.013
        release_fraction = 0.32
        brightness = 1850.0 + 760.0 * touch

    elif family == "verre":
        attack_time = 0.0071 - 0.0031 * touch
        life = 0.315
        bend = 0.0019 + 0.0016 * touch
        bend_time = 0.022
        release_fraction = 0.39
        brightness = 1970.0 + 750.0 * touch

    else:
        attack_time = 0.0080 - 0.0019 * touch
        life = 0.355
        bend = -0.0105 - 0.0035 * touch
        bend_time = 0.034
        release_fraction = 0.44
        brightness = 1520.0 + 660.0 * touch

    attack_time = float(np.clip(attack_time, 0.002, 0.008))
    attack = smooth_attack(t, attack_time)
    release = smooth_release(size, release_fraction)

    pitch_life = np.clip((330.0 / f0) ** 0.13, 0.82, 1.14)
    tau = max(0.015, duration * life * pitch_life)

    # Intégrale d'une petite inflexion de hauteur au moment de la frappe.
    phase_time = t - bend * bend_time * np.expm1(-t / bend_time)

    if family == "souffle":
        vibrato_rate = rng.uniform(4.0, 5.15)
        vibrato_phase = rng.uniform(0.0, TAU)
        omega = TAU * vibrato_rate
        phase_time += (
            0.0015
            * (np.cos(vibrato_phase) - np.cos(omega * t + vibrato_phase))
            / omega
        )
        flutter = bank.take(bank.flutter, size, rng)
        phase_time += 0.0000035 * (flutter - flutter[0])

    mid = np.zeros(size, dtype=np.float64)
    side = np.zeros(size, dtype=np.float64)

    base_phase = rng.uniform(-0.14, 0.14)

    for index, (ratio, amplitude, decay, cents, spread) in enumerate(
        MODES[family]
    ):
        detune = cents + rng.uniform(-0.65, 0.65)
        freq = f0 * ratio * 2.0 ** (detune / 1200.0)

        if freq >= 6500.0:
            continue

        if index == 0:
            phase = base_phase
        elif ratio < 1.1:
            phase = base_phase + rng.uniform(-0.95, 0.95)
        else:
            phase = rng.uniform(-1.35, 1.35)
            amplitude *= 0.66 + 0.64 * touch

        # Les lames aiguës perdent leur éclat avant de devenir perçantes.
        amplitude /= np.sqrt(1.0 + (freq / brightness) ** 4)
        amplitude *= rng.uniform(0.965, 1.035)

        partial_tau = max(0.0038, tau * decay)
        partial = np.sin(TAU * freq * phase_time + phase)
        partial *= np.exp(-t / partial_tau)
        partial *= amplitude

        mid += partial
        side += partial * spread

    if family == "bois":
        # Deux résonances de caisse communes aux différentes lames.
        # Leur hauteur presque fixe suggère un petit instrument physique.
        for center, amplitude, decay, position in (
            (476.0, 0.135, 0.026, -0.085),
            (873.0, 0.092, 0.018, 0.105),
            (1340.0, 0.042, 0.012, -0.065),
        ):
            freq = center * rng.uniform(0.986, 1.014)
            body = np.sin(TAU * freq * t + rng.uniform(-1.0, 1.0))
            body *= np.exp(-t / decay)
            body *= amplitude * (0.62 + 0.69 * touch)
            mid += body
            side += position * body

        mid *= attack
        side *= attack

        # Maillet de feutre, avec une seconde zone de contact plus sourde.
        contact = bank.take(bank.wood, size, rng)
        pressure = bank.take(bank.air, size, rng)
        contact_env = smooth_attack(t, 0.0023)
        contact_env *= np.exp(-t / (0.0105 + 0.0045 * (1.0 - touch)))

        mallet = contact * contact_env * (0.078 + 0.106 * touch)
        mallet += (
            pressure * smooth_attack(t, 0.0038)
            * np.exp(-t / 0.023) * 0.031
        )

        mid += mallet
        side += mallet * rng.uniform(-0.085, 0.085)

    elif family == "verre":
        # Une faible modulation de pression laisse vivre les modes dédoublés.
        shimmer = 1.0 + 0.013 * np.sin(
            TAU * rng.uniform(2.6, 4.1) * t + rng.uniform(0.0, TAU)
        )
        mid *= attack * shimmer
        side *= attack * shimmer

        contact = bank.take(bank.glass, size, rng)
        env = smooth_attack(t, 0.0032) * np.exp(-t / 0.018)
        felt = contact * env * (0.037 + 0.051 * touch)

        mid += felt
        side -= 0.075 * felt

        # La mise en vibration du bord s'éteint très vite.
        rim_freq = 1175.0 * rng.uniform(0.982, 1.018)
        rim = np.sin(TAU * rim_freq * t + 0.31)
        rim *= attack * np.exp(-t / 0.029) * (0.032 + 0.022 * touch)
        mid += rim
        side += 0.10 * rim

    else:
        # Voix couverte, souffle de proximité et turbulences quasi accordées.
        pressure = bank.take(bank.breath, size, rng)
        drift = bank.take(bank.flutter, size, rng)

        vocal_gain = 1.0 + 0.030 * pressure + 0.045 * drift
        vocal_gain *= 1.0 - 0.115 * np.exp(-t / 0.028)

        mid *= attack * vocal_gain
        side *= attack * vocal_gain

        breath_mid = bank.take(bank.air, size, rng)
        breath_side = bank.take(bank.air, size, rng)

        air_env = smooth_attack(t, 0.0058)
        air_env *= np.exp(-t / max(0.018, tau * 0.87))
        air_env *= 0.070 + 0.033 * touch

        # Un bruit modulé autour de la fondamentale forme la partie voilée.
        modulator = bank.take(bank.breath, size, rng)
        narrow = modulator * np.sin(TAU * f0 * phase_time + 0.48)

        mid += air_env * (0.76 * breath_mid + 0.86 * narrow)
        side += air_env * (0.26 * breath_side - 0.055 * narrow)

        onset = bank.take(bank.wood, size, rng)
        onset_env = smooth_attack(t, 0.0034) * np.exp(-t / 0.025)
        mid += onset * onset_env * (0.030 + 0.027 * touch)

    # La composante latérale disparaît à la sommation mono.
    side += note.pan * mid
    scale = release * note.gain
    mid *= scale
    side *= scale

    mid[0] = mid[-1] = 0.0
    side[0] = side[-1] = 0.0

    return mid, side


class Room:
    """Petite pièce amortie, synthétisée une seule fois par famille."""

    def __init__(self, family, rng):
        settings = {
            "bois": (225.0, 0.145, 2450.0, 0.155),
            "verre": (275.0, 0.170, 2650.0, 0.202),
            "souffle": (335.0, 0.225, 2100.0, 0.248),
        }
        length_ms, self.wet, self.cutoff, rt60 = settings[family]
        self.size = samples(length_ms)
        self.ir = np.zeros((2, self.size), dtype=np.float64)
        self.cache = {}

        t = np.arange(self.size, dtype=np.float64) / SR
        late_start = 0.011

        diffuse_env = np.maximum(t - late_start, 0.0)
        diffuse_env = (
            (1.0 - np.exp(-diffuse_env / 0.007))
            * np.exp(-6.907755 * diffuse_env / rt60)
        )
        diffuse_env *= smooth_release(self.size, 0.18)

        common = rng.standard_normal(self.size)

        early_times = (5.9, 8.6, 12.4, 16.8, 23.1, 29.7, 37.2, 46.5)
        early_gains = (0.45, 0.38, 0.32, 0.25, 0.21, 0.17, 0.13, 0.10)

        for channel in range(2):
            independent = rng.standard_normal(self.size)
            diffuse = (0.42 * common + 0.9075 * independent) * diffuse_env
            diffuse /= max(np.sqrt(np.sum(diffuse * diffuse)), 1e-12)

            early = np.zeros(self.size, dtype=np.float64)
            for i, (delay, gain) in enumerate(zip(early_times, early_gains)):
                lateral = (-1.0 if channel == 0 else 1.0)
                lateral *= 0.19 if i % 2 == 0 else -0.23
                offset = rng.uniform(-0.27, 0.27) + lateral

                index = samples(delay + offset)
                polarity = 1.0 if i in (0, 1, 3, 6) else -1.0
                early[index] += polarity * gain * rng.uniform(0.89, 1.10)

            early /= max(np.sqrt(np.sum(early * early)), 1e-12)
            self.ir[channel] = 0.69 * early + 0.72 * diffuse

    def kernels(self, size):
        if size not in self.cache:
            f = np.fft.rfftfreq(size, 1.0 / SR)

            # Passe-haut doux autour de 120 Hz et passe-bas à pente
            # progressive, afin de conserver la matière sans sifflement.
            highpass = 1.0 / np.sqrt(
                1.0 + (120.0 / np.maximum(f, 1.0)) ** 8
            )
            highpass[0] = 0.0

            lowpass = 1.0 / np.sqrt(1.0 + (f / 4050.0) ** 12)
            softness = 1.0 / np.sqrt(1.0 + (f / 3150.0) ** 2)
            master = highpass * lowpass * softness

            absorption = 1.0 / np.sqrt(1.0 + (f / self.cutoff) ** 4)
            room_hp = f * f / (f * f + 165.0 ** 2)

            response = np.fft.rfft(self.ir, n=size, axis=1)
            response *= absorption * room_hp
            response *= self.wet

            self.cache[size] = (master, response)

        return self.cache[size]

    def render(self, mid, side, loop):
        length = len(mid)

        if loop:
            # Deux périodes permettent de conserver toute la convolution.
            # La seconde contient également la partie négative du filtre
            # symétrique, ce qui assure son raccord circulaire exact.
            fft_size = 2 * length
            if self.size >= length:
                raise ValueError("La pièce dépasse la durée de la boucle.")
        else:
            fft_size = 1 << (length + self.size - 2).bit_length()

        master, response = self.kernels(fft_size)
        center = np.fft.rfft(mid, n=fft_size)
        lateral = np.fft.rfft(side, n=fft_size)

        spectrum = np.empty((2, center.size), dtype=np.complex128)
        spectrum[0] = (center * (1.0 + response[0]) + lateral) * master
        spectrum[1] = (center * (1.0 + response[1]) - lateral) * master

        result = np.fft.irfft(spectrum, n=fft_size, axis=1)

        if loop:
            # Repli réel de la queue de pièce sur le début de la période.
            audio = result[:, :length] + result[:, length:2 * length]
        else:
            audio = result[:, :length].copy()

        return audio


def finish_edges(audio, loop):
    """Raccord à zéro, à pente nulle, après la convolution."""
    length = audio.shape[1]

    if loop:
        # Le raccord est placé dans la respiration du motif.
        # Seule la réverbération résiduelle occupe ces quelques millisecondes.
        edge = min(samples(4.5), length // 4)
        curve = 0.5 - 0.5 * np.cos(np.linspace(0.0, np.pi, edge))
        audio[:, :edge] *= curve
        audio[:, -edge:] *= curve[::-1]
    else:
        start = min(samples(2.4), length // 4)
        end = min(samples(61.0), int(length * 0.16))

        fade_in = 0.5 - 0.5 * np.cos(np.linspace(0.0, np.pi, start))
        fade_out = 0.5 + 0.5 * np.cos(np.linspace(0.0, np.pi, end))

        audio[:, :start] *= fade_in
        audio[:, -end:] *= fade_out

    audio[:, 0] = 0.0
    audio[:, -1] = 0.0


def active_weighted_rms(audio):
    """
    Estimation perceptive courte adaptée aux sons d'interface.

    Une pondération fréquentielle réduit le poids du bas médium et
    souligne légèrement la zone de présence. Une porte relative sur
    des fenêtres de 20 ms écarte les silences et les queues lointaines.
    """
    length = audio.shape[1]
    fft_size = 1 << (length - 1).bit_length()
    f = np.fft.rfftfreq(fft_size, 1.0 / SR)

    weighting = f / np.sqrt(f * f + 300.0 ** 2)
    weighting *= np.sqrt(
        1.0 + 0.65 * f * f / (f * f + 1450.0 ** 2)
    )

    # La pondération du signal central évite de surévaluer la largeur.
    mono = 0.5 * (audio[0] + audio[1])
    weighted = np.fft.irfft(
        np.fft.rfft(mono, n=fft_size) * weighting,
        n=fft_size
    )[:length]

    spatial = 0.5 * (audio[0] - audio[1])
    energy = weighted * weighted + 0.35 * spatial * spatial

    frame = min(samples(20.0), length)
    hop = max(1, frame // 2)

    cumulative = np.empty(length + 1, dtype=np.float64)
    cumulative[0] = 0.0
    np.cumsum(energy, out=cumulative[1:])

    starts = np.arange(0, length - frame + 1, hop, dtype=np.int64)
    if starts.size == 0 or starts[-1] != length - frame:
        starts = np.append(starts, length - frame)

    powers = (cumulative[starts + frame] - cumulative[starts]) / frame
    strongest = float(np.max(powers))

    if strongest <= 1e-20:
        return 0.0

    active = powers[powers >= strongest * 10.0 ** (-21.0 / 10.0)]
    return float(np.sqrt(np.mean(active)))


def normalize(audio, target_db):
    rms = active_weighted_rms(audio)
    peak = float(np.max(np.abs(audio)))

    if rms <= 1e-12 or peak <= 1e-12:
        raise ValueError("La synthèse a produit un signal silencieux.")

    gain = min(db(target_db) / rms, PEAK_LIMIT / peak)
    audio *= gain

    if not np.all(np.isfinite(audio)):
        raise ValueError("Valeur non finie dans le signal audio.")

    return audio


def write_wav(path, audio, rng):
    """PCM stéréo 16 bits avec dithering triangulaire sous le signal."""
    pcm = audio.T.copy() * 32767.0

    # L'extinction progressive du dithering préserve le silence numérique
    # et les deux échantillons de raccord.
    envelope = np.max(np.abs(pcm), axis=1)
    dither_gain = np.minimum(1.0, envelope / 3.0)
    dither = rng.random(pcm.shape) - rng.random(pcm.shape)
    pcm += dither * dither_gain[:, None]

    ceiling = int(np.floor(32767.0 * PEAK_LIMIT))
    pcm = np.clip(np.rint(pcm), -ceiling, ceiling).astype("<i2")
    pcm[0, :] = 0
    pcm[-1, :] = 0

    with wave.open(str(path), "wb") as output:
        output.setnchannels(2)
        output.setsampwidth(2)
        output.setframerate(SR)
        output.writeframes(pcm.tobytes(order="C"))


def render_sound(sound, family, bank, room, rng):
    length = samples(sound.duration)
    mid = np.zeros(length, dtype=np.float64)
    side = np.zeros(length, dtype=np.float64)

    for note in sound.notes:
        offset = samples(note.start)
        note_mid, note_side = synth_note(note, family, bank, rng)
        end = offset + len(note_mid)

        if offset < 0 or end > length:
            raise ValueError(
                f"Note hors de la partition : {note.start} ms, "
                f"durée {note.duration} ms."
            )

        mid[offset:end] += note_mid
        side[offset:end] += note_side

    audio = room.render(mid, side, sound.loop)
    finish_edges(audio, sound.loop)
    return normalize(audio, sound.level)


def validate_score(sounds):
    limits = {
        "launch": (1200, 1800),
        "message": (0, 450),
        "mention": (0, 600),
        "send": (0, 150),
        "friend": (0, 800),
        "join": (0, 500),
        "leave": (0, 500),
        "hangup": (0, 500),
        "mute": (0, 220),
        "unmute": (0, 220),
        "deafen": (0, 220),
        "undeafen": (0, 220),
        "stream_start": (0, 600),
        "stream_stop": (0, 600),
        "lock": (0, 400),
        "unlock": (0, 400),
        "error": (0, 400),
        "ring_in": (4000, 6000),
        "ring_out": (3000, 4000),
    }

    if set(sounds) != set(limits):
        raise ValueError("La liste des sons est incomplète.")

    for name, sound in sounds.items():
        minimum, maximum = limits[name]

        if not minimum <= sound.duration <= maximum:
            raise ValueError(f"Durée incorrecte pour {name}.")

        if sound.loop != (name in ("ring_in", "ring_out")):
            raise ValueError(f"Mode de lecture incorrect pour {name}.")

        for note in sound.notes:
            if note.start < 0 or note.duration <= 0:
                raise ValueError(f"Note incorrecte pour {name}.")
            if samples(note.start) + samples(note.duration) > samples(
                sound.duration
            ):
                raise ValueError(f"Une note dépasse la durée de {name}.")


def main():
    parser = argparse.ArgumentParser(
        description="Génère les 57 sons d'interface de Declined."
    )
    parser.add_argument(
        "dossier",
        type=Path,
        help="Dossier de destination des familles bois, verre et souffle."
    )
    args = parser.parse_args()

    destination = args.dossier.expanduser()
    sounds = score()
    validate_score(sounds)

    destination.mkdir(parents=True, exist_ok=True)

    bank = NoiseBank(np.random.default_rng(SEED))
    written = 0

    for family_index, family in enumerate(FAMILIES):
        directory = destination / family
        directory.mkdir(parents=True, exist_ok=True)

        room_rng = np.random.default_rng(
            np.random.SeedSequence([SEED, family_index, 1000])
        )
        room = Room(family, room_rng)

        for sound_index, (name, sound) in enumerate(sounds.items()):
            # Des graines indépendantes rendent chaque fichier reproductible.
            synth_rng = np.random.default_rng(
                np.random.SeedSequence(
                    [SEED, family_index, sound_index, 1]
                )
            )
            dither_rng = np.random.default_rng(
                np.random.SeedSequence(
                    [SEED, family_index, sound_index, 2]
                )
            )

            audio = render_sound(sound, family, bank, room, synth_rng)
            path = directory / f"{name}.wav"
            write_wav(path, audio, dither_rng)
            written += 1

            peak_db = 20.0 * np.log10(np.max(np.abs(audio)))
            print(
                f"{family:8s}  {name:14s}  "
                f"{sound.duration:4.0f} ms  "
                f"crête {peak_db:5.1f} dBFS"
            )

    print(f"\n{written} fichiers WAV créés dans {destination.resolve()}")


if __name__ == "__main__":
    main()