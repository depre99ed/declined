//! Quatre flottants à la fois. En WebAssembly : instructions SIMD ; ailleurs (tests) : tableaux simples.

#[cfg(target_arch = "wasm32")]
mod imp {
    use core::arch::wasm32::*;
    pub type V = v128;
    #[inline(always)]
    pub fn splat(x: f32) -> V {
        f32x4_splat(x)
    }
    /// # Safety
    /// `p` doit pointer vers quatre flottants lisibles.
    #[inline(always)]
    pub unsafe fn load(p: *const f32) -> V {
        v128_load(p as *const v128)
    }
    /// # Safety
    /// `p` doit pointer vers quatre flottants modifiables.
    #[inline(always)]
    pub unsafe fn store(p: *mut f32, v: V) {
        v128_store(p as *mut v128, v)
    }
    #[inline(always)]
    pub fn add(a: V, b: V) -> V {
        f32x4_add(a, b)
    }
    #[inline(always)]
    pub fn sub(a: V, b: V) -> V {
        f32x4_sub(a, b)
    }
    #[inline(always)]
    pub fn mul(a: V, b: V) -> V {
        f32x4_mul(a, b)
    }
    #[inline(always)]
    pub fn div(a: V, b: V) -> V {
        f32x4_div(a, b)
    }
    #[inline(always)]
    pub fn max(a: V, b: V) -> V {
        f32x4_pmax(a, b)
    }
    #[inline(always)]
    pub fn min(a: V, b: V) -> V {
        f32x4_pmin(a, b)
    }
    /// 2^n pour n déjà arrondi, entre -126 et 127.
    #[inline(always)]
    pub fn pow2i(n: V) -> V {
        i32x4_shl(i32x4_add(i32x4_trunc_sat_f32x4(n), i32x4_splat(127)), 23)
    }
    #[inline(always)]
    pub fn round(a: V) -> V {
        f32x4_nearest(a)
    }
    /// Quatre lignes de poids 8 bits multipliées par un vecteur 16 bits (`n` multiple de 8).
    /// # Safety
    /// `w` couvre 3·stride + n octets, `x` couvre n valeurs.
    #[inline(always)]
    pub unsafe fn dot4(w: *const i8, stride: usize, x: *const i16, n: usize) -> [i32; 4] {
        let mut s = [i32x4_splat(0); 4];
        let mut i = 0;
        while i < n {
            let v = v128_load(x.add(i) as *const v128);
            for (r, a) in s.iter_mut().enumerate() {
                let q = i16x8_load_extend_i8x8(w.add(r * stride + i));
                *a = i32x4_add(*a, i32x4_dot_i16x8(q, v));
            }
            i += 8;
        }
        let ab = i32x4_add(i32x4_shuffle::<0, 4, 2, 6>(s[0], s[1]), i32x4_shuffle::<1, 5, 3, 7>(s[0], s[1]));
        let cd = i32x4_add(i32x4_shuffle::<0, 4, 2, 6>(s[2], s[3]), i32x4_shuffle::<1, 5, 3, 7>(s[2], s[3]));
        let t = i32x4_add(i32x4_shuffle::<0, 1, 4, 5>(ab, cd), i32x4_shuffle::<2, 3, 6, 7>(ab, cd));
        [i32x4_extract_lane::<0>(t), i32x4_extract_lane::<1>(t), i32x4_extract_lane::<2>(t), i32x4_extract_lane::<3>(t)]
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    #[derive(Clone, Copy)]
    pub struct V([f32; 4]);
    #[inline(always)]
    fn zip(a: V, b: V, f: impl Fn(f32, f32) -> f32) -> V {
        V([f(a.0[0], b.0[0]), f(a.0[1], b.0[1]), f(a.0[2], b.0[2]), f(a.0[3], b.0[3])])
    }
    #[inline(always)]
    pub fn splat(x: f32) -> V {
        V([x; 4])
    }
    /// # Safety
    /// `p` doit pointer vers quatre flottants lisibles.
    #[inline(always)]
    pub unsafe fn load(p: *const f32) -> V {
        V(core::ptr::read_unaligned(p as *const [f32; 4]))
    }
    /// # Safety
    /// `p` doit pointer vers quatre flottants modifiables.
    #[inline(always)]
    pub unsafe fn store(p: *mut f32, v: V) {
        core::ptr::write_unaligned(p as *mut [f32; 4], v.0)
    }
    #[inline(always)]
    pub fn add(a: V, b: V) -> V {
        zip(a, b, |x, y| x + y)
    }
    #[inline(always)]
    pub fn sub(a: V, b: V) -> V {
        zip(a, b, |x, y| x - y)
    }
    #[inline(always)]
    pub fn mul(a: V, b: V) -> V {
        zip(a, b, |x, y| x * y)
    }
    #[inline(always)]
    pub fn div(a: V, b: V) -> V {
        zip(a, b, |x, y| x / y)
    }
    #[inline(always)]
    pub fn max(a: V, b: V) -> V {
        zip(a, b, f32::max)
    }
    #[inline(always)]
    pub fn min(a: V, b: V) -> V {
        zip(a, b, f32::min)
    }
    #[inline(always)]
    pub fn pow2i(n: V) -> V {
        V(n.0.map(|x| f32::from_bits(((x as i32 + 127) << 23) as u32)))
    }
    #[inline(always)]
    pub fn round(a: V) -> V {
        V(a.0.map(|x| x.round_ties_even()))
    }
    /// # Safety
    /// `w` couvre 3·stride + n octets, `x` couvre n valeurs.
    #[inline(always)]
    pub unsafe fn dot4(w: *const i8, stride: usize, x: *const i16, n: usize) -> [i32; 4] {
        core::array::from_fn(|r| (0..n).map(|i| *w.add(r * stride + i) as i32 * *x.add(i) as i32).sum())
    }
}
pub use imp::*;

/// Exponentielle (erreur relative < 1e-6), entrée bornée à ±87.
#[inline(always)]
pub fn exp(x: V) -> V {
    let x = min(max(x, splat(-87.0)), splat(87.0));
    let n = round(mul(x, splat(core::f32::consts::LOG2_E)));
    let r = sub(sub(x, mul(n, splat(0.693_359_4))), mul(n, splat(-2.121_944_4e-4)));
    let mut p = splat(1.0 / 720.0);
    for c in [1.0 / 120.0, 1.0 / 24.0, 1.0 / 6.0, 0.5, 1.0, 1.0] {
        p = add(mul(p, r), splat(c));
    }
    mul(p, pow2i(n))
}

#[inline(always)]
fn map(x: &mut [f32], f: impl Fn(V) -> V) {
    let mut it = x.chunks_exact_mut(4);
    for c in &mut it {
        unsafe { store(c.as_mut_ptr(), f(load(c.as_ptr()))) };
    }
    let rest = it.into_remainder();
    if !rest.is_empty() {
        let mut t = [0.0f32; 4];
        t[..rest.len()].copy_from_slice(rest);
        unsafe { store(t.as_mut_ptr(), f(load(t.as_ptr()))) };
        rest.copy_from_slice(&t[..rest.len()]);
    }
}

pub fn sigmoid(x: &mut [f32]) {
    map(x, |v| div(splat(1.0), add(splat(1.0), exp(sub(splat(0.0), v)))));
}

pub fn tanh(x: &mut [f32]) {
    map(x, |v| sub(splat(1.0), div(splat(2.0), add(splat(1.0), exp(add(v, v))))));
}

pub fn relu(x: &mut [f32]) {
    map(x, |v| max(v, splat(0.0)));
}

/// y += x ⊙ w (termes à termes)
#[inline(always)]
pub fn mul_add(y: &mut [f32], x: &[f32], w: &[f32]) {
    let n = y.len();
    assert!(x.len() >= n && w.len() >= n && n % 4 == 0);
    for i in (0..n).step_by(4) {
        unsafe { store(y.as_mut_ptr().add(i), add(load(y.as_ptr().add(i)), mul(load(x.as_ptr().add(i)), load(w.as_ptr().add(i))))) };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fonctions_douces() {
        let x: Vec<f32> = (-400..=400).map(|i| i as f32 / 20.0).collect();
        let (mut s, mut t) = (x.clone(), x.clone());
        super::sigmoid(&mut s);
        super::tanh(&mut t);
        for i in 0..x.len() {
            assert!((s[i] - 1.0 / (1.0 + (-x[i]).exp())).abs() < 1e-5);
            assert!((t[i] - x[i].tanh()).abs() < 1e-5);
        }
    }
}
