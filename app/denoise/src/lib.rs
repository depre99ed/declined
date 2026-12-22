//! Suppression de bruit de Declined : 480 échantillons (10 ms à 48 kHz) entrent, 480 ressortent 30 ms plus tard.
//!
//! Le worklet copie une trame dans `input()`, appelle `process()`, relit `output()`.
//! Aucune allocation après `init`.
pub mod dfn3;
pub mod engine;
pub mod fft;
pub mod light;
pub mod nn;
pub mod simd;

pub use engine::{Engine, Mode, HOP};

#[cfg(target_arch = "wasm32")]
mod ffi {
    use super::{Engine, Mode, HOP};

    // Un seul fil, un seul moteur par module : l'état global est sûr ici.
    static mut ENGINE: Option<Engine> = None;
    static mut INPUT: [f32; HOP] = [0.0; HOP];
    static mut OUTPUT: [f32; HOP] = [0.0; HOP];

    /// Réserve `n` octets pour y déposer les poids.
    #[no_mangle]
    pub extern "C" fn alloc(n: usize) -> *mut u8 {
        Box::leak(vec![0u8; n].into_boxed_slice()).as_mut_ptr()
    }
    /// Lit les poids (puis libère leur copie). 1 : prêt ; 0 : fichier invalide.
    /// # Safety
    /// `p` et `n` viennent de `alloc`.
    #[no_mangle]
    pub unsafe extern "C" fn init(p: *mut u8, n: usize) -> i32 {
        let bytes = Box::from_raw(core::ptr::slice_from_raw_parts_mut(p, n));
        ENGINE = Engine::new(&bytes);
        (*&raw const ENGINE).is_some() as i32
    }
    #[no_mangle]
    pub extern "C" fn input() -> *mut f32 {
        &raw mut INPUT as *mut f32
    }
    #[no_mangle]
    pub extern "C" fn output() -> *const f32 {
        &raw const OUTPUT as *const f32
    }
    /// 1 : standard ; 2 : fort ; 3 : secours. `now` : sans transition (à l'ouverture).
    #[no_mangle]
    pub extern "C" fn set_mode(mode: i32, now: i32) {
        if let Some(e) = unsafe { (*&raw mut ENGINE).as_mut() } {
            e.set_mode([Mode::Standard, Mode::Strong, Mode::Light][(mode - 1).clamp(0, 2) as usize], now != 0);
        }
    }
    #[no_mangle]
    pub extern "C" fn reset() {
        if let Some(e) = unsafe { (*&raw mut ENGINE).as_mut() } {
            e.reset();
        }
    }
    /// Réglage fin, pour les essais seulement.
    #[no_mangle]
    pub extern "C" fn tune(k: i32, v: f32) {
        if let Some(e) = unsafe { (*&raw mut ENGINE).as_mut() } {
            e.tune(k, v);
        }
    }
    #[no_mangle]
    pub extern "C" fn process() {
        unsafe {
            if let Some(e) = (*&raw mut ENGINE).as_mut() {
                e.process(&*&raw const INPUT, &mut *&raw mut OUTPUT);
            }
        }
    }
}
