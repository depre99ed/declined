//! Mode de secours : filtre classique, vingt fois moins coûteux que le réseau, pour une machine à bout de souffle.
//! Il retire les bruits stables (ventilateur, souffle), pas un clavier ni un chien.
//! Bruit estimé par probabilité de présence de voix (Gerkmann et Hendriks, 2012), gain de Wiener.
use crate::dfn3::BINS;
use crate::fft::C;
use crate::simd;

const FLOOR: f32 = 0.2; // -14 dB
const XI: f32 = 31.6; // rapport voix/bruit supposé quand la voix est là : 15 dB

pub struct Light {
    noise: [f32; BINS],
    presence: [f32; BINS],
    clean: [f32; BINS],
    gain: [f32; BINS],
    tmp: [f32; BINS],
    seen: u32,
}

impl Light {
    pub fn new() -> Self {
        Light { noise: [0.0; BINS], presence: [0.0; BINS], clean: [0.0; BINS], gain: [1.0; BINS], tmp: [0.0; BINS], seen: 0 }
    }
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Écoute une trame et rend le gain de chaque raie.
    pub fn step(&mut self, x: &[C]) -> &[f32; BINS] {
        const START: u32 = 8;
        if self.seen < START {
            // Départ : moyenne des premières trames.
            self.seen += 1;
            for (n, x) in self.noise.iter_mut().zip(x) {
                *n += (x.norm2() + 1e-9 - *n) / self.seen as f32;
            }
        }
        for ((t, x), n) in self.tmp.iter_mut().zip(x).zip(&self.noise) {
            *t = (x.norm2() / n * (XI / (1.0 + XI))).min(60.0) - (1.0 + XI).ln();
        }
        simd::sigmoid(&mut self.tmp);
        for i in 0..BINS {
            let e = x[i].norm2();
            let mut p = self.tmp[i];
            self.presence[i] = 0.9 * self.presence[i] + 0.1 * p;
            if self.presence[i] > 0.99 {
                p = p.min(0.99); // évite de rester bloqué quand le bruit monte d'un coup
            }
            let n = (0.8 * self.noise[i] + 0.2 * (p * self.noise[i] + (1.0 - p) * e)).max(1e-9);
            self.noise[i] = n;
            let post = e / n;
            let prior = 0.97 * self.clean[i] / n + 0.03 * (post - 1.0).max(0.0);
            let g = (prior / (1.0 + prior)).max(FLOOR);
            self.clean[i] = g * g * e;
            self.gain[i] = g;
        }
        &self.gain
    }
}

impl Default for Light {
    fn default() -> Self {
        Self::new()
    }
}
