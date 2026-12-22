//! Chaîne complète : découpage, mise à niveau de ce que voit le réseau, nettoyage, recomposition.
use crate::dfn3::{Dfn3, BINS, LOOKAHEAD};
use crate::fft::{RealFft, C};
use crate::light::Light;
use core::f64::consts::PI;

pub const HOP: usize = 480;
const N: usize = 2 * HOP;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// Réseau, avec un fond toujours un peu présent.
    Standard,
    /// Réseau, au maximum.
    Strong,
    /// Secours : filtre classique, presque gratuit.
    Light,
}

/// Part du son d'origine toujours gardée (amplitude) : la voix reste naturelle et le fond ne fait pas de « trous ».
fn keep(m: Mode) -> f32 {
    match m {
        Mode::Standard => 0.16, // -16 dB
        Mode::Strong => 0.01,   // -40 dB
        Mode::Light => 0.0,     // le filtre a déjà son plancher
    }
}

/// Trames calculées avant de faire entendre le réseau à nouveau : sa mémoire doit d'abord se remplir.
const WARM: u32 = 40;
/// Une demi-seconde de voix claire suffit pour connaître le niveau de la personne.
const VOICED: u32 = 50;

pub struct Engine {
    net: Dfn3,
    fft: RealFft,
    window: [f32; N],
    past: [f32; HOP],
    tail: [f32; HOP],
    buf: [f32; N],
    x: [C; BINS],
    y: [C; BINS],
    light: Light,
    /// Gains du filtre classique, retardés comme le réseau.
    gains: [[f32; BINS]; LOOKAHEAD + 1],
    mode: Mode,
    keep: f32,
    /// Part du réseau dans le son nettoyé (0 : filtre classique seul).
    share: f32,
    warm: u32,
    level: f32,
    /// Trames où la voix dominait nettement.
    voiced: u32,
    gain_db: f32,
    // Réglages (voir `tune`)
    aim: f32,
    max_gain: f32,
    min_gain: f32,
    release: f32,
    search: f32,
}

impl Engine {
    pub fn new(weights: &[u8]) -> Option<Self> {
        let mut e = Engine {
            net: Dfn3::new(weights)?,
            fft: RealFft::new(N),
            window: core::array::from_fn(|i| {
                let s = (PI * (i as f64 + 0.5) / N as f64).sin();
                (PI / 2.0 * s * s).sin() as f32
            }),
            past: [0.0; HOP],
            tail: [0.0; HOP],
            buf: [0.0; N],
            x: [C::default(); BINS],
            y: [C::default(); BINS],
            light: Light::new(),
            gains: [[1.0; BINS]; LOOKAHEAD + 1],
            mode: Mode::Strong,
            keep: 0.0,
            share: 1.0,
            warm: 0,
            level: 0.0,
            voiced: 0,
            gain_db: 0.0,
            aim: -18.0,
            max_gain: 30.0,
            min_gain: -12.0,
            release: 0.005,
            search: 0.03,
        };
        e.reset();
        Some(e)
    }

    pub fn reset(&mut self) {
        self.net.reset();
        self.past = [0.0; HOP];
        self.tail = [0.0; HOP];
        self.level = self.aim;
        self.gain_db = 0.0;
        self.voiced = 0;
        self.light.reset();
        self.gains = [[1.0; BINS]; LOOKAHEAD + 1];
        self.settle();
    }

    /// Applique le mode choisi sans transition.
    fn settle(&mut self) {
        self.keep = keep(self.mode);
        self.share = if self.mode == Mode::Light { 0.0 } else { 1.0 };
        self.warm = WARM;
    }

    pub fn set_mode(&mut self, mode: Mode, now: bool) {
        self.mode = mode;
        if now {
            self.settle();
        }
    }

    pub fn tune(&mut self, k: i32, v: f32) {
        match k {
            0 => self.aim = v,
            1 => self.max_gain = v,
            2 => self.min_gain = v,
            3 => self.release = v,
            4 => self.search = v,
            _ => {}
        }
        self.level = self.aim;
    }

    /// Suit le niveau des passages forts : monte tout de suite, redescend de 3 dB/s tant qu'aucune voix n'a été
    /// trouvée, puis de 0,5 dB/s, pour ne pas aller chercher la télé du salon pendant un long silence.
    /// Le réseau efface les voix très faibles ; on lui montre donc un son au niveau qu'il connaît,
    /// sans jamais changer le volume de ce qui sort.
    fn follow_level(&mut self, x: &[f32]) -> f32 {
        let e = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
        let db = 10.0 * (e + 1e-10).log10();
        self.level = if db > self.level { self.level + (db - self.level) * 0.5 } else { self.level - if self.voiced < VOICED { self.search } else { self.release } };
        self.level = self.level.max(self.aim - self.max_gain);
        let g = (self.aim - self.level).clamp(self.min_gain, self.max_gain);
        if (g - self.gain_db).abs() > 1e-6 {
            self.net.rescale(10f32.powf((g - self.gain_db) / 20.0));
            self.gain_db = g;
        }
        10f32.powf(g / 20.0)
    }

    pub fn process(&mut self, input: &[f32; HOP], out: &mut [f32; HOP]) {
        for i in 0..HOP {
            // Un micro défaillant ne doit pas empoisonner la mémoire du réseau.
            let v = if input[i].is_finite() { input[i].clamp(-4.0, 4.0) } else { 0.0 };
            self.buf[i] = self.past[i] * self.window[i];
            self.buf[HOP + i] = v * self.window[HOP + i];
            self.past[i] = v;
        }
        let past = self.past;
        let gain = self.follow_level(&past);
        self.fft.forward(&self.buf, &mut self.x);

        self.net.push(&self.x);
        self.gains.rotate_left(1);
        self.gains[LOOKAHEAD] = *self.light.step(&self.x);

        let slide = |now: &mut f32, to: f32, by: f32| *now += (to - *now).clamp(-by, by);
        let light = self.mode == Mode::Light;
        if light && self.share <= 0.0 {
            self.warm = 0;
        } else {
            self.net.step(&self.x, gain, &mut self.y);
            self.warm = (self.warm + 1).min(WARM);
            if self.net.lsnr > 10.0 {
                self.voiced = (self.voiced + 1).min(VOICED);
            }
        }
        if light || self.warm >= WARM {
            slide(&mut self.share, if light { 0.0 } else { 1.0 }, 0.25);
        }
        slide(&mut self.keep, keep(self.mode), 0.01);

        let (k, n) = (self.keep, self.share);
        for ((y, x), g) in self.y.iter_mut().zip(self.net.delayed()).zip(&self.gains[0]) {
            *y = x.scale(k + (1.0 - n) * (1.0 - k) * g).add(y.scale(n * (1.0 - k)));
        }
        self.fft.inverse(&self.y, &mut self.buf);
        for i in 0..HOP {
            out[i] = self.tail[i] + self.buf[i] * self.window[i];
            self.tail[i] = self.buf[HOP + i] * self.window[HOP + i];
        }
    }
}
