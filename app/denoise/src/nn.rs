//! Briques du réseau : lecture des poids, produit matrice-vecteur, cellule GRU en poids 8 bits.
use crate::simd::{self, add, load, mul, splat, store};

/// Lecteur séquentiel du fichier de poids (ordre fixé par tools/convert_dfn3.py).
pub struct Weights<'a> {
    b: &'a [u8],
    at: usize,
    pub ok: bool,
}

impl<'a> Weights<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Weights { b, at: 0, ok: true }
    }
    fn take(&mut self, n: usize) -> &'a [u8] {
        let end = self.at + n;
        if end > self.b.len() {
            self.ok = false;
            return &[];
        }
        let s = &self.b[self.at..end];
        self.at = end;
        s
    }
    /// n flottants 16 bits.
    pub fn half(&mut self, n: usize) -> Vec<f32> {
        let mut v: Vec<f32> = self.take(2 * n).chunks_exact(2).map(|c| from_half(u16::from_le_bytes([c[0], c[1]]))).collect();
        v.resize(n, 0.0);
        v
    }
    pub fn full(&mut self, n: usize) -> Vec<f32> {
        let mut v: Vec<f32> = self.take(4 * n).chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        v.resize(n, 0.0);
        v
    }
    pub fn bytes(&mut self, n: usize) -> Vec<i8> {
        let mut v: Vec<i8> = self.take(n).iter().map(|x| *x as i8).collect();
        v.resize(n, 0);
        v
    }
    /// Vrai si tout le fichier a été lu, ni plus ni moins.
    pub fn done(&self) -> bool {
        self.ok && self.at == self.b.len()
    }
}

fn from_half(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (e, m) = ((h >> 10) & 31, (h & 1023) as f32);
    match e {
        0 => sign * m * 2f32.powi(-24),
        31 => f32::NAN,
        _ => sign * (1.0 + m / 1024.0) * 2f32.powi(e as i32 - 15),
    }
}

/// y = biais + x·W, avec W rangé [entrée][sortie] ; nombre de sorties multiple de 4.
#[inline(always)]
pub fn vecmat(x: &[f32], w: &[f32], bias: Option<&[f32]>, y: &mut [f32]) {
    let (ni, no) = (x.len(), y.len());
    assert!(w.len() == ni * no && no % 4 == 0 && bias.is_none_or(|b| b.len() == no));
    let b = |o: usize| match bias {
        Some(b) => unsafe { load(b.as_ptr().add(o)) },
        None => splat(0.0),
    };
    // SAFETY : toutes les positions restent sous ni·no et no, vérifié ci-dessus.
    unsafe {
        let mut o = 0;
        while o + 16 <= no {
            let mut a = [b(o), b(o + 4), b(o + 8), b(o + 12)];
            for (i, v) in x.iter().enumerate() {
                let (v, c) = (splat(*v), w.as_ptr().add(i * no + o));
                a[0] = add(a[0], mul(v, load(c)));
                a[1] = add(a[1], mul(v, load(c.add(4))));
                a[2] = add(a[2], mul(v, load(c.add(8))));
                a[3] = add(a[3], mul(v, load(c.add(12))));
            }
            for (k, v) in a.into_iter().enumerate() {
                store(y.as_mut_ptr().add(o + 4 * k), v);
            }
            o += 16;
        }
        while o < no {
            let mut a = b(o);
            for (i, v) in x.iter().enumerate() {
                a = add(a, mul(splat(*v), load(w.as_ptr().add(i * no + o))));
            }
            store(y.as_mut_ptr().add(o), a);
            o += 4;
        }
    }
}

/// Convolution 1×1 sur toutes les positions.
pub struct Pointwise {
    pub w: Vec<f32>,
    pub b: Vec<f32>,
    ni: usize,
    no: usize,
}
impl Pointwise {
    pub fn read(r: &mut Weights, ni: usize, no: usize) -> Self {
        Pointwise { w: r.half(ni * no), b: r.half(no), ni, no }
    }
    pub fn run(&self, x: &[f32], y: &mut [f32]) {
        for (x, y) in x.chunks_exact(self.ni).zip(y.chunks_exact_mut(self.no)) {
            vecmat(x, &self.w, Some(&self.b), y);
        }
    }
}

/// Couche linéaire par groupes : chaque groupe a sa petite matrice.
pub struct Grouped {
    w: Vec<f32>,
    ni: usize,
    no: usize,
}
impl Grouped {
    pub fn read(r: &mut Weights, groups: usize, ni: usize, no: usize) -> Self {
        Grouped { w: r.half(groups * ni * no), ni, no }
    }
    pub fn run(&self, x: &[f32], y: &mut [f32]) {
        for ((x, y), w) in x.chunks_exact(self.ni).zip(y.chunks_exact_mut(self.no)).zip(self.w.chunks_exact(self.ni * self.no)) {
            vecmat(x, w, None, y);
        }
    }
}

/// Matrice en poids 8 bits, une échelle par ligne.
struct Quant {
    w: Vec<i8>,
    scale: Vec<f32>,
    cols: usize,
}
impl Quant {
    fn read(r: &mut Weights, rows: usize, cols: usize) -> Self {
        assert!(cols % 8 == 0 && rows % 4 == 0);
        Quant { scale: r.full(rows), w: r.bytes(rows * cols), cols }
    }
    fn mul(&self, x: &[f32], q: &mut [i16], y: &mut [f32]) {
        let n = self.cols;
        assert!(x.len() == n && q.len() >= n && y.len() == self.scale.len());
        let top = x.iter().fold(1e-9f32, |m, v| m.max(v.abs()));
        // 8191 × 127 × 256 colonnes tient largement dans 32 bits signés.
        let k = 8191.0 / top;
        for (q, x) in q.iter_mut().zip(x) {
            *q = (x * k + if *x < 0.0 { -0.5 } else { 0.5 }) as i16;
        }
        let k = 1.0 / k;
        for r in (0..y.len()).step_by(4) {
            // SAFETY : w contient lignes × colonnes octets et q au moins n valeurs.
            let s = unsafe { simd::dot4(self.w.as_ptr().add(r * n), n, q.as_ptr(), n) };
            for (j, s) in s.into_iter().enumerate() {
                y[r + j] = s as f32 * self.scale[r + j] * k;
            }
        }
    }
}

/// Cellule GRU (variante « linear before reset », comme PyTorch).
pub struct Gru {
    w: Quant,
    r: Quant,
    bw: Vec<f32>,
    br: Vec<f32>,
    pub h: Vec<f32>,
    q: Vec<i16>,
    a: Vec<f32>,
    b: Vec<f32>,
}
impl Gru {
    pub fn read(r: &mut Weights, ni: usize, nh: usize) -> Self {
        Gru { w: Quant::read(r, 3 * nh, ni), r: Quant::read(r, 3 * nh, nh), bw: r.full(3 * nh), br: r.full(3 * nh), h: vec![0.0; nh], q: vec![0; ni.max(nh)], a: vec![0.0; 3 * nh], b: vec![0.0; 3 * nh] }
    }
    /// Avance d'un pas ; le résultat est `self.h`.
    pub fn step(&mut self, x: &[f32]) {
        let n = self.h.len();
        self.w.mul(x, &mut self.q, &mut self.a);
        self.r.mul(&self.h, &mut self.q, &mut self.b);
        for i in 0..3 * n {
            self.a[i] += self.bw[i];
            self.b[i] += self.br[i];
        }
        let (gates, cand) = self.a.split_at_mut(2 * n);
        for (g, b) in gates.iter_mut().zip(&self.b) {
            *g += b;
        }
        simd::sigmoid(gates);
        let (z, r) = gates.split_at(n);
        for i in 0..n {
            cand[i] += r[i] * self.b[2 * n + i];
        }
        simd::tanh(cand);
        for i in 0..n {
            self.h[i] = (1.0 - z[i]) * cand[i] + z[i] * self.h[i];
        }
    }
    pub fn reset(&mut self) {
        self.h.fill(0.0);
    }
}
