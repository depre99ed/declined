//! DeepFilterNet 3 (H. Schröter et al., MIT / Apache-2.0), réécrit pas à pas pour le temps réel.
//!
//! Une trame = 10 ms. Le réseau regarde 20 ms en avant : la trame rendue a deux trames de retard.
//! Tableaux rangés [fréquence][canal]. Aucune allocation après `new`.
use crate::fft::C;
use crate::nn::{vecmat, Grouped, Gru, Pointwise, Weights};
use crate::simd::{mul_add, relu, sigmoid, tanh};

pub const BINS: usize = 481;
const NB: usize = 32; // bandes
const ND: usize = 96; // premières raies, corrigées une par une (jusqu'à 4,8 kHz)
const CH: usize = 64;
const TAPS: usize = 5;
pub const LOOKAHEAD: usize = 2;
const ALPHA: f32 = 0.99;

/// Convolution canal par canal, noyau 3 en fréquence.
struct Depthwise {
    w: Vec<f32>, // [3][CH]
}
impl Depthwise {
    fn read(r: &mut Weights) -> Self {
        Depthwise { w: r.half(3 * CH) }
    }
    /// Pas de 1 ou 2.
    fn down(&self, x: &[f32], y: &mut [f32], stride: usize) {
        let n = x.len() / CH;
        for (o, y) in y.chunks_exact_mut(CH).enumerate() {
            y.fill(0.0);
            for k in 0..3 {
                let i = o * stride + k;
                if (1..=n).contains(&i) {
                    mul_add(y, &x[(i - 1) * CH..i * CH], &self.w[k * CH..(k + 1) * CH]);
                }
            }
        }
    }
    /// Transposée : double le nombre de positions.
    fn up(&self, x: &[f32], y: &mut [f32]) {
        let n = y.len() / CH;
        y.fill(0.0);
        for (i, x) in x.chunks_exact(CH).enumerate() {
            for k in 0..3 {
                let o = 2 * i + k;
                if (1..=n).contains(&o) {
                    mul_add(&mut y[(o - 1) * CH..o * CH], x, &self.w[k * CH..(k + 1) * CH]);
                }
            }
        }
    }
}

/// Raccourci encodeur → décodeur : un gain et un biais par canal, puis partie positive.
struct Skip {
    w: Vec<f32>,
    b: Vec<f32>,
}
impl Skip {
    fn read(r: &mut Weights) -> Self {
        Skip { w: r.half(CH), b: r.half(CH) }
    }
    fn add_to(&self, x: &[f32], y: &mut [f32], t: &mut [f32]) {
        for (x, y) in x.chunks_exact(CH).zip(y.chunks_exact_mut(CH)) {
            let t = &mut t[..CH];
            t.copy_from_slice(&self.b);
            mul_add(t, x, &self.w);
            relu(t);
            for (y, t) in y.iter_mut().zip(t) {
                *y += *t;
            }
        }
    }
}

struct Net {
    erb0_w: Vec<f32>,
    erb0_b: Vec<f32>,
    erb: [(Depthwise, Pointwise); 3],
    df0: [Vec<f32>; 2],
    df0_pw: Pointwise,
    df1: (Depthwise, Pointwise),
    df_emb: Grouped,
    enc_in: Grouped,
    enc_gru: Gru,
    enc_out: Grouped,
    lsnr_w: Vec<f32>,
    lsnr_b: f32,
    // Gains par bande
    dec_in: Grouped,
    dec_gru: [Gru; 2],
    dec_out: Grouped,
    skip: [Skip; 4],
    up: [(Depthwise, Pointwise); 3],
    out_w: Vec<f32>,
    out_b: f32,
    // Filtre raie par raie
    dfd_in: Grouped,
    dfd_gru: [Gru; 2],
    dfd_skip: Grouped,
    dfd_out: Grouped,
    convp: [Vec<f32>; 2], // [32 entrées][5 instants × 5 sorties, complété à 28]
    convp_w: Vec<f32>,
    convp_b: Vec<f32>,
}

pub struct Dfn3 {
    net: Net,
    band: [u8; BINS],
    width: [f32; NB],
    erb_state: [f32; NB],
    df_state: [f32; ND],
    erb_hist: [[f32; NB + 2]; 3],
    df_hist: [[[f32; ND + 2]; 2]; 3],
    acc: Vec<f32>, // [5 instants][ND][10]
    acc_at: usize,
    hist: Vec<C>, // [TAPS][BINS], spectres d'entrée
    at: usize,
    e: [Vec<f32>; 4],
    c0: Vec<f32>,
    c1: Vec<f32>,
    emb: Vec<f32>,
    t0: Vec<f32>,
    t1: Vec<f32>,
    t2: Vec<f32>,
    gains: [f32; NB],
    coefs: Vec<f32>,
    /// Rapport voix/bruit local estimé par le réseau (dB, de -15 à 35).
    pub lsnr: f32,
}

/// Largeur des bandes, comme dans libDF (échelle ERB, au moins 2 raies).
fn erb_widths() -> [usize; NB] {
    let step = 9.265 * (1.0 + 24000.0f64 / (24.7 * 9.265)).ln() / NB as f64;
    let (mut w, mut prev, mut over) = ([0; NB], 0i32, 0i32);
    for (i, w) in w.iter_mut().enumerate() {
        let f = 24.7 * 9.265 * (((i + 1) as f64 * step / 9.265).exp() - 1.0);
        let edge = (f / 50.0).round() as i32;
        let n = edge - prev - over;
        over = (2 - n).max(0);
        *w = n.max(2) as usize;
        prev = edge;
    }
    w[NB - 1] += 1;
    let sum: usize = w.iter().sum();
    w[NB - 1] -= sum.saturating_sub(BINS);
    w
}

impl Dfn3 {
    pub fn new(bytes: &[u8]) -> Option<Self> {
        let r = &mut Weights::new(bytes);
        fn dwpw(r: &mut Weights) -> (Depthwise, Pointwise) {
            (Depthwise::read(r), Pointwise::read(r, CH, CH))
        }
        let net = Net {
            erb0_w: r.half(9 * CH),
            erb0_b: r.half(CH),
            erb: [dwpw(r), dwpw(r), dwpw(r)],
            df0: [r.half(9 * 32), r.half(9 * 32)],
            df0_pw: Pointwise::read(r, CH, CH),
            df1: dwpw(r),
            df_emb: Grouped::read(r, 32, 96, 16),
            enc_in: Grouped::read(r, 16, 32, 16),
            enc_gru: Gru::read(r, 256, 256),
            enc_out: Grouped::read(r, 16, 16, 32),
            lsnr_w: r.half(512),
            lsnr_b: r.half(1)[0],
            dec_in: Grouped::read(r, 16, 32, 16),
            dec_gru: [Gru::read(r, 256, 256), Gru::read(r, 256, 256)],
            dec_out: Grouped::read(r, 16, 16, 32),
            skip: [Skip::read(r), Skip::read(r), Skip::read(r), Skip::read(r)],
            up: [dwpw(r), dwpw(r), dwpw(r)],
            out_w: r.half(3 * CH),
            out_b: r.half(1)[0],
            dfd_in: Grouped::read(r, 8, 64, 32),
            dfd_gru: [Gru::read(r, 256, 256), Gru::read(r, 256, 256)],
            dfd_skip: Grouped::read(r, 16, 32, 16),
            dfd_out: Grouped::read(r, 16, 16, 60),
            convp: [r.half(32 * 28), r.half(32 * 28)],
            convp_w: r.half(100),
            convp_b: r.half(10),
        };
        if !r.done() {
            return None;
        }
        let widths = erb_widths();
        let mut band = [0; BINS];
        let mut k = 0;
        for (b, w) in widths.iter().enumerate() {
            band[k..k + w].fill(b as u8);
            k += w;
        }
        let mut d = Dfn3 {
            net,
            band,
            width: widths.map(|w| w as f32),
            erb_state: [0.0; NB],
            df_state: [0.0; ND],
            erb_hist: [[0.0; NB + 2]; 3],
            df_hist: [[[0.0; ND + 2]; 2]; 3],
            acc: vec![0.0; TAPS * ND * 10],
            acc_at: 0,
            hist: vec![C::default(); TAPS * BINS],
            at: 0,
            e: [NB, 16, 8, 8].map(|n| vec![0.0; n * CH]),
            c0: vec![0.0; ND * CH],
            c1: vec![0.0; ND / 2 * CH],
            emb: vec![0.0; 512],
            t0: vec![0.0; ND * CH],
            t1: vec![0.0; ND * CH],
            t2: vec![0.0; ND * CH],
            gains: [0.0; NB],
            coefs: vec![0.0; ND * 10],
            lsnr: 0.0,
        };
        d.reset();
        Some(d)
    }

    pub fn reset(&mut self) {
        let ramp = |a: f32, b: f32, i: usize, n: usize| a + (b - a) * i as f32 / (n - 1) as f32;
        self.erb_state = core::array::from_fn(|i| ramp(-60.0, -90.0, i, NB));
        self.df_state = core::array::from_fn(|i| ramp(0.001, 0.0001, i, ND));
        self.erb_hist = [[0.0; NB + 2]; 3];
        self.df_hist = [[[0.0; ND + 2]; 2]; 3];
        self.acc.fill(0.0);
        self.hist.fill(C::default());
        let n = &mut self.net;
        n.enc_gru.reset();
        n.dec_gru.iter_mut().chain(&mut n.dfd_gru).for_each(Gru::reset);
    }

    /// Le niveau d'entrée vu par le réseau change de `k` (amplitude) : ses moyennes suivent aussitôt,
    /// sinon il prendrait ce saut pour un événement sonore.
    pub fn rescale(&mut self, k: f32) {
        let db = 20.0 * k.log10();
        self.erb_state.iter_mut().for_each(|s| *s += db);
        self.df_state.iter_mut().for_each(|s| *s *= k);
    }

    fn features(&mut self, x: &[C], gain: f32) {
        // Même échelle que libDF (spectre divisé par 960).
        let k = gain / 960.0;
        self.erb_hist.rotate_left(1);
        self.df_hist.rotate_left(1);
        let mut e = [0.0f32; NB];
        for (x, b) in x.iter().zip(&self.band) {
            e[*b as usize] += x.norm2();
        }
        for (b, e) in e.iter().enumerate() {
            let db = 10.0 * (e / self.width[b] * k * k + 1e-10).log10();
            let s = &mut self.erb_state[b];
            *s = db * (1.0 - ALPHA) + *s * ALPHA;
            self.erb_hist[2][b + 1] = (db - *s) / 40.0;
        }
        let [re, im] = &mut self.df_hist[2];
        for (i, x) in x[..ND].iter().enumerate() {
            let s = &mut self.df_state[i];
            *s = x.norm2().sqrt() * k * (1.0 - ALPHA) + *s * ALPHA;
            let g = k / s.max(1e-12).sqrt();
            re[i + 1] = x.re * g;
            im[i + 1] = x.im * g;
        }
    }

    fn encode(&mut self) {
        let n = &mut self.net;
        let window = |h: &dyn Fn(usize) -> *const f32, f: usize| -> [f32; 9] {
            // SAFETY : chaque ligne a une case de marge de chaque côté, f + 2 reste dedans.
            core::array::from_fn(|i| unsafe { *h(i / 3).add(f + i % 3) })
        };
        let hist = &self.erb_hist;
        for (f, y) in self.e[0].chunks_exact_mut(CH).enumerate() {
            vecmat(&window(&|t| hist[t].as_ptr(), f), &n.erb0_w, Some(&n.erb0_b), y);
        }
        relu(&mut self.e[0]);
        for (i, stride) in [2, 2, 1].into_iter().enumerate() {
            let (a, b) = self.e.split_at_mut(i + 1);
            let t = &mut self.t0[..b[0].len()];
            n.erb[i].0.down(&a[i], t, stride);
            n.erb[i].1.run(t, &mut b[0]);
            relu(&mut b[0]);
        }
        let hist = &self.df_hist;
        for (f, y) in self.t0.chunks_exact_mut(CH).enumerate() {
            let (a, b) = y.split_at_mut(32);
            vecmat(&window(&|t| hist[t][0].as_ptr(), f), &n.df0[0], None, a);
            vecmat(&window(&|t| hist[t][1].as_ptr(), f), &n.df0[1], None, b);
        }
        n.df0_pw.run(&self.t0, &mut self.c0);
        relu(&mut self.c0);
        let t = &mut self.t0[..ND / 2 * CH];
        n.df1.0.down(&self.c0, t, 2);
        n.df1.1.run(t, &mut self.c1);
        relu(&mut self.c1);
        let emb = &mut self.t0[..512];
        n.df_emb.run(&self.c1, emb);
        relu(emb);
        for (a, b) in emb.iter_mut().zip(&self.e[3]) {
            *a += b;
        }
        let x = &mut self.t1[..256];
        n.enc_in.run(emb, x);
        relu(x);
        n.enc_gru.step(x);
        n.enc_out.run(&n.enc_gru.h, &mut self.emb);
        relu(&mut self.emb);
        let mut s = [n.lsnr_b];
        s[0] += self.emb.iter().zip(&n.lsnr_w).map(|(a, b)| a * b).sum::<f32>();
        sigmoid(&mut s);
        self.lsnr = s[0] * 50.0 - 15.0;
    }

    fn decode_gains(&mut self) {
        let n = &mut self.net;
        let x = &mut self.t0[..256];
        n.dec_in.run(&self.emb, x);
        relu(x);
        n.dec_gru[0].step(x);
        let [a, b] = &mut n.dec_gru;
        b.step(&a.h);
        let (cur, next, tmp) = (&mut self.t0, &mut self.t1, &mut self.t2);
        n.dec_out.run(&b.h, &mut cur[..512]);
        relu(&mut cur[..512]);
        let mut len = 512;
        for i in 0..3 {
            n.skip[i].add_to(&self.e[3 - i], &mut cur[..len], tmp);
            let up = if i == 0 { len } else { 2 * len };
            if i == 0 {
                n.up[i].0.down(&cur[..len], &mut next[..up], 1);
            } else {
                n.up[i].0.up(&cur[..len], &mut next[..up]);
            }
            n.up[i].1.run(&next[..up], &mut cur[..up]);
            relu(&mut cur[..up]);
            len = up;
        }
        n.skip[3].add_to(&self.e[0], &mut cur[..len], tmp);
        for f in 0..NB {
            let mut s = n.out_b;
            for k in 0..3 {
                if (1..=NB).contains(&(f + k)) {
                    let i = f + k - 1;
                    s += cur[i * CH..(i + 1) * CH].iter().zip(&n.out_w[k * CH..]).map(|(a, b)| a * b).sum::<f32>();
                }
            }
            self.gains[f] = s;
        }
        sigmoid(&mut self.gains);
    }

    fn decode_filter(&mut self) {
        let n = &mut self.net;
        // Convolution sur 5 instants : chaque trame ajoute sa part aux cinq résultats à venir.
        let size = ND * 10;
        for f in 0..ND {
            for g in 0..2 {
                let mut y = [0.0f32; 28];
                vecmat(&self.c0[f * CH + g * 32..f * CH + g * 32 + 32], &n.convp[g], None, &mut y);
                for t in 0..TAPS {
                    // Prise t = 0 : la plus ancienne, donc utile dans quatre trames.
                    let slot = (self.acc_at + TAPS - 1 - t) % TAPS;
                    for c in 0..5 {
                        self.acc[slot * size + f * 10 + g * 5 + c] += y[t * 5 + c];
                    }
                }
            }
        }
        let ready = &mut self.acc[self.acc_at * size..(self.acc_at + 1) * size];
        let side = &mut self.t2[..size];
        for (x, y) in ready.chunks_exact(10).zip(side.chunks_exact_mut(10)) {
            y.copy_from_slice(&n.convp_b);
            for (i, x) in x.iter().enumerate() {
                for (y, w) in y.iter_mut().zip(&n.convp_w[i * 10..]) {
                    *y += x * w;
                }
            }
        }
        relu(side);
        ready.fill(0.0);
        self.acc_at = (self.acc_at + 1) % TAPS;

        let x = &mut self.t0[..256];
        n.dfd_in.run(&self.emb, x);
        relu(x);
        n.dfd_gru[0].step(x);
        let [a, b] = &mut n.dfd_gru;
        b.step(&a.h);
        n.dfd_skip.run(&self.emb, x);
        for (x, h) in x.iter_mut().zip(&b.h) {
            *x += h;
        }
        n.dfd_out.run(x, &mut self.coefs);
        tanh(&mut self.coefs);
        for (c, s) in self.coefs.iter_mut().zip(side) {
            *c += *s;
        }
    }

    /// Range le spectre de la trame qui vient d'arriver.
    pub fn push(&mut self, x: &[C]) {
        self.at = (self.at + 1) % TAPS;
        self.hist[self.at * BINS..(self.at + 1) * BINS].copy_from_slice(x);
    }

    /// Après `push(x)` : y = spectre nettoyé de la trame d'il y a `LOOKAHEAD`. `gain` ne touche que ce que voit le réseau.
    pub fn step(&mut self, x: &[C], gain: f32, y: &mut [C]) {
        self.features(x, gain);
        self.encode();
        self.decode_gains();
        self.decode_filter();
        let past = self.past();
        for (i, y) in y.iter_mut().enumerate().skip(ND) {
            *y = self.hist[past * BINS + i].scale(self.gains[self.band[i] as usize]);
        }
        for (i, y) in y[..ND].iter_mut().enumerate() {
            let mut s = C::default();
            for t in 0..TAPS {
                let h = self.hist[((self.at + 1 + t) % TAPS) * BINS + i];
                let c = &self.coefs[i * 10 + 2 * t..];
                s = s.add(h.mul(C::new(c[0], c[1])));
            }
            *y = s;
        }
    }

    fn past(&self) -> usize {
        (self.at + TAPS - LOOKAHEAD) % TAPS
    }

    /// Spectre d'origine de la trame rendue par `step`.
    pub fn delayed(&self) -> &[C] {
        &self.hist[self.past() * BINS..(self.past() + 1) * BINS]
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bandes() {
        let w = super::erb_widths();
        assert_eq!(w.iter().sum::<usize>(), super::BINS);
        assert!(w.iter().all(|w| *w >= 2));
    }
}
