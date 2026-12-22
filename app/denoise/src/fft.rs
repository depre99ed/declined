//! Transformée de Fourier réelle (N pair, N/2 = 2^a·3^b·5^c), sans allocation après la création.
use core::f64::consts::PI;

#[derive(Clone, Copy, Default)]
pub struct C {
    pub re: f32,
    pub im: f32,
}

#[allow(clippy::should_implement_trait)]
impl C {
    #[inline(always)]
    pub fn new(re: f32, im: f32) -> C {
        C { re, im }
    }
    #[inline(always)]
    pub fn mul(self, o: C) -> C {
        C::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
    #[inline(always)]
    pub fn add(self, o: C) -> C {
        C::new(self.re + o.re, self.im + o.im)
    }
    #[inline(always)]
    pub fn sub(self, o: C) -> C {
        C::new(self.re - o.re, self.im - o.im)
    }
    #[inline(always)]
    pub fn scale(self, k: f32) -> C {
        C::new(self.re * k, self.im * k)
    }
    #[inline(always)]
    pub fn norm2(self) -> f32 {
        self.re * self.re + self.im * self.im
    }
}

struct Stage {
    radix: usize,
    m: usize,
    s: usize,
    tw: Vec<C>,
}

pub struct RealFft {
    n: usize,
    stages: Vec<Stage>,
    split: Vec<C>,
    /// Racines de l'unité pour les étages 3 et 5.
    roots: [[C; 5]; 2],
    a: Vec<C>,
    b: Vec<C>,
}

fn cis(x: f64) -> C {
    C::new(x.cos() as f32, x.sin() as f32)
}

impl RealFft {
    pub fn new(n: usize) -> Self {
        let h = n / 2;
        let (mut left, mut s, mut stages) = (h, 1, vec![]);
        while left > 1 {
            let radix = [4, 2, 3, 5].into_iter().find(|r| left % r == 0).expect("taille non prise en charge");
            let m = left / radix;
            let mut tw = Vec::with_capacity(m * (radix - 1));
            for p in 0..m {
                for k in 1..radix {
                    tw.push(cis(-2.0 * PI * (p * k) as f64 / left as f64));
                }
            }
            stages.push(Stage { radix, m, s, tw });
            left = m;
            s *= radix;
        }
        let split = (0..=h).map(|k| cis(-2.0 * PI * k as f64 / n as f64)).collect();
        let roots = [3, 5].map(|r| core::array::from_fn(|k| cis(-2.0 * PI * k as f64 / r as f64)));
        RealFft { n, stages, split, roots, a: vec![C::default(); h], b: vec![C::default(); h] }
    }

    /// Transformée complexe directe de `self.a`, sur place (algorithme de Stockham).
    fn run(&mut self) {
        for st in &self.stages {
            let (r, m, s) = (st.radix, st.m, st.s);
            let (x, y) = (&self.a[..], &mut self.b[..]);
            for p in 0..m {
                let w = &st.tw[p * (r - 1)..(p + 1) * (r - 1)];
                let part = |j: usize| &x[s * (p + j * m)..s * (p + j * m) + s];
                let out = &mut y[s * r * p..s * r * (p + 1)];
                match r {
                    2 => {
                        let (x0, x1) = (part(0), part(1));
                        let (y0, y1) = out.split_at_mut(s);
                        for q in 0..s {
                            y0[q] = x0[q].add(x1[q]);
                            y1[q] = x0[q].sub(x1[q]).mul(w[0]);
                        }
                    }
                    4 => {
                        let (x0, x1, x2, x3) = (part(0), part(1), part(2), part(3));
                        let (y0, rest) = out.split_at_mut(s);
                        let (y1, rest) = rest.split_at_mut(s);
                        let (y2, y3) = rest.split_at_mut(s);
                        for q in 0..s {
                            let (ac, amc) = (x0[q].add(x2[q]), x0[q].sub(x2[q]));
                            let (bd, bmd) = (x1[q].add(x3[q]), x1[q].sub(x3[q]));
                            let j = C::new(bmd.im, -bmd.re); // -i·(b-d)
                            y0[q] = ac.add(bd);
                            y1[q] = amc.add(j).mul(w[0]);
                            y2[q] = ac.sub(bd).mul(w[1]);
                            y3[q] = amc.sub(j).mul(w[2]);
                        }
                    }
                    _ => {
                        let root = &self.roots[r / 5];
                        for q in 0..s {
                            for k in 0..r {
                                let mut t = x[s * p + q];
                                for j in 1..r {
                                    t = t.add(x[s * (p + j * m) + q].mul(root[(j * k) % r]));
                                }
                                out[s * k + q] = if k == 0 { t } else { t.mul(w[k - 1]) };
                            }
                        }
                    }
                }
            }
            core::mem::swap(&mut self.a, &mut self.b);
        }
    }

    pub fn forward(&mut self, x: &[f32], out: &mut [C]) {
        let h = self.n / 2;
        for i in 0..h {
            self.a[i] = C::new(x[2 * i], x[2 * i + 1]);
        }
        self.run();
        for k in 0..=h {
            let (z, y) = (self.a[k % h], self.a[(h - k) % h]);
            let e = C::new(z.re + y.re, z.im - y.im).scale(0.5);
            let o = C::new(z.im + y.im, y.re - z.re).scale(0.5);
            out[k] = e.add(o.mul(self.split[k]));
        }
    }

    /// Inverse exact de `forward` (division par N comprise).
    pub fn inverse(&mut self, x: &[C], out: &mut [f32]) {
        let h = self.n / 2;
        for k in 0..h {
            let (a, b) = (x[k], C::new(x[h - k].re, -x[h - k].im));
            let (e, d) = (a.add(b), a.sub(b));
            let o = d.mul(C::new(self.split[k].re, -self.split[k].im));
            // e + i·o, puis conjugué : on réutilise la transformée directe.
            self.a[k] = C::new(e.re - o.im, -(e.im + o.re));
        }
        self.run();
        let k = 1.0 / self.n as f32;
        for i in 0..h {
            out[2 * i] = self.a[i].re * k;
            out[2 * i + 1] = -self.a[i].im * k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_et_formule_directe() {
        for n in [960usize, 1024, 320] {
            let mut f = RealFft::new(n);
            let x: Vec<f32> = (0..n).map(|i| ((i * 7919 % 1009) as f32 / 1009.0) - 0.5).collect();
            let mut s = vec![C::default(); n / 2 + 1];
            f.forward(&x, &mut s);
            for k in [0usize, 1, 7, n / 4, n / 2] {
                let (mut re, mut im) = (0f64, 0f64);
                for (i, v) in x.iter().enumerate() {
                    let a = -2.0 * PI * ((k * i) % n) as f64 / n as f64;
                    re += *v as f64 * a.cos();
                    im += *v as f64 * a.sin();
                }
                assert!((re - s[k].re as f64).abs() < 1e-3 && (im - s[k].im as f64).abs() < 1e-3, "n={n} k={k}");
            }
            let mut y = vec![0.0; n];
            f.inverse(&s, &mut y);
            assert!(x.iter().zip(&y).all(|(a, b)| (a - b).abs() < 1e-5), "n={n}");
        }
    }
}
