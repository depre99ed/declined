//! Preuve de travail : ce qu'un inconnu paie pour obtenir une place sur un relais ouvert à tous.
//!
//! Le relais donne un défi lié à lui-même, à l'appareil qui demande et à l'heure, calculé avec un secret qui ne
//! sort pas : personne ne peut préparer une réponse d'avance, ni la revendre à un autre appareil. La réponse
//! demande en moyenne `2^bits` calculs Argon2id de 16 Mio à celui qui cherche, un seul à celui qui vérifie.
//!
//! Un **sceau** SHA3 par-dessus la réponse se vérifie en une microseconde et coûte `2^16` essais : le relais
//! écarte presque gratuitement une fausse réponse, sans jamais lancer Argon2id pour elle.

use crate::{kdf, prim::hash256};
use argon2::{Algorithm, Argon2, Block, Params, Version};
use std::sync::atomic::{AtomicBool, Ordering};

const M_KIB: u32 = 16 * 1024;
const SEAL_BITS: u32 = 16;

/// Difficulté de base : une à deux secondes sur un PC courant.
pub const BASE_BITS: u8 = 7;
/// Au-delà, une appli refuse de chercher : un relais malveillant ne peut pas l'occuper sans fin.
pub const MAX_BITS: u8 = 12;

/// Réponse à un défi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Proof {
    /// Trouvé par Argon2id.
    pub nonce: u64,
    /// Trouvé ensuite, par-dessus `nonce`.
    pub seal: u64,
}

/// Défi pour cet appareil, sur ce relais, à cette heure et à cette difficulté. `secret` reste au relais.
pub fn challenge(secret: &[u8; 32], relay: &[u8; 32], device: &[u8; 32], issued: u64, bits: u8) -> [u8; 32] {
    let mut m = Vec::with_capacity(73);
    m.extend_from_slice(relay);
    m.extend_from_slice(device);
    m.extend_from_slice(&issued.to_le_bytes());
    m.push(bits);
    kdf::mac(secret, "public-work", &m)
}

fn zeros(b: &[u8; 32]) -> u32 {
    u64::from_be_bytes(b[..8].try_into().expect("8 octets")).leading_zeros()
}

fn slow(challenge: &[u8; 32], nonce: u64, memory: &mut [Block]) -> u32 {
    let params = Params::new(M_KIB, 1, 1, Some(32)).expect("paramètres Argon2 constants valides");
    let mut out = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(&nonce.to_le_bytes(), challenge, &mut out, memory)
        .expect("Argon2 avec paramètres constants");
    zeros(&out)
}

fn memory() -> Vec<Block> {
    vec![Block::default(); M_KIB as usize]
}

/// Le sceau est-il bon ? Presque gratuit : à regarder avant [`verify`].
pub fn sealed(challenge: &[u8; 32], p: &Proof) -> bool {
    zeros(&hash256("work/seal", &[challenge, &p.nonce.to_le_bytes(), &p.seal.to_le_bytes()])) >= SEAL_BITS
}

/// Vérifie une réponse (quelques millisecondes et 16 Mio, seulement si le sceau est bon).
pub fn verify(challenge: &[u8; 32], bits: u8, p: &Proof) -> bool {
    sealed(challenge, p) && slow(challenge, p.nonce, &mut memory()) >= u32::from(bits)
}

/// Cherche une réponse. Occupe un cœur ; `None` si `stop` passe à vrai, ou si la difficulté dépasse [`MAX_BITS`].
pub fn solve(challenge: &[u8; 32], bits: u8, stop: &AtomicBool) -> Option<Proof> {
    if bits > MAX_BITS {
        return None;
    }
    let mut m = memory();
    let go = || !stop.load(Ordering::Relaxed);
    let nonce = (0..u64::MAX).take_while(|_| go()).find(|n| slow(challenge, *n, &mut m) >= u32::from(bits))?;
    (0..u64::MAX).map(|seal| Proof { nonce, seal }).take_while(|_| go()).find(|p| sealed(challenge, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proof_is_good_for_one_device_one_hour_one_relay() {
        let c = challenge(&[1; 32], &[2; 32], &[3; 32], 1_000, 3);
        let stop = AtomicBool::new(false);
        let p = solve(&c, 3, &stop).unwrap();
        assert!(sealed(&c, &p) && verify(&c, 3, &p));
        for other in [
            challenge(&[9; 32], &[2; 32], &[3; 32], 1_000, 3),
            challenge(&[1; 32], &[9; 32], &[3; 32], 1_000, 3),
            challenge(&[1; 32], &[2; 32], &[9; 32], 1_000, 3),
            challenge(&[1; 32], &[2; 32], &[3; 32], 1_001, 3),
            challenge(&[1; 32], &[2; 32], &[3; 32], 1_000, 2),
        ] {
            assert_ne!(other, c);
            assert!(!sealed(&other, &p), "le sceau ne vaut que pour son défi");
        }
        // Un sceau bien fait autour d'un travail non fait est refusé quand même.
        let lazy = (1..64).map(|i| p.nonce + i).find(|n| slow(&c, *n, &mut memory()) < 3).unwrap();
        let fake = (0..u64::MAX).map(|seal| Proof { nonce: lazy, seal }).find(|p| sealed(&c, p)).unwrap();
        assert!(!verify(&c, 3, &fake));
        assert!(!sealed(&c, &Proof { nonce: p.nonce, seal: p.seal + 1 }));
    }

    #[test]
    fn searching_can_be_stopped_and_is_bounded() {
        assert_eq!(solve(&[0; 32], 3, &AtomicBool::new(true)), None);
        assert_eq!(solve(&[0; 32], MAX_BITS + 1, &AtomicBool::new(false)), None);
    }

    /// `cargo test -p declined-crypto --release -- --ignored --nocapture work_cost`
    #[test]
    #[ignore = "mesure"]
    fn work_cost() {
        let (mut m, t) = (memory(), std::time::Instant::now());
        for n in 0..50 {
            slow(&[7; 32], n, &mut m);
        }
        let one = t.elapsed().as_secs_f64() / 50.0;
        println!("un essai {:.1} ms, recherche moyenne {:.1} s", one * 1000.0, one * f64::from(1u32 << BASE_BITS));
        let (t, p) = (std::time::Instant::now(), Proof { nonce: 1, seal: 2 });
        for _ in 0..10_000 {
            assert!(!sealed(&[7; 32], &p));
        }
        println!("un sceau {:.2} µs", t.elapsed().as_secs_f64() * 100.0);
    }
}
