//! Mots de vérification : 10 mots français à comparer de vive voix.
//!
//! Calculés à partir des DEUX identités et de leurs appareils, dans un ordre
//! indépendant de qui calcule. Avec l'appareil dedans, quelqu'un qui a volé une
//! identité et l'utilise depuis son propre PC ne donne pas les mêmes mots. Dérivation volontairement lente et gourmande en mémoire
//! (Argon2id, 32 Mio) : un attaquant placé au milieu devrait essayer des
//! millions de milliards d'identités pour obtenir les mêmes mots, et chaque
//! essai lui coûte cette dérivation.

use crate::identity::IdentityPublic;
use crate::prim::{Secret, hash256};
use crate::wordlist::FRENCH;
use argon2::{Algorithm, Argon2, Params, Version};

/// Nombre de mots (10 × 11 bits = 110 bits).
pub const WORD_COUNT: usize = 10;
const M_KIB: u32 = 32 * 1024;
const T: u32 = 2;

/// Mots de vérification pour deux personnes (identité, appareil).
/// `verification_words(a, b)` et `verification_words(b, a)` donnent la même liste.
pub fn verification_words(a: (&IdentityPublic, &[u8; 32]), b: (&IdentityPublic, &[u8; 32])) -> Vec<&'static str> {
    let (x, y) = ((a.0.fingerprint(), a.1), (b.0.fingerprint(), b.1));
    let (lo, hi) = if (x.0.0, x.1) <= (y.0.0, y.1) { (x, y) } else { (y, x) };
    let input = Secret(hash256("words/input", &[&lo.0.0, lo.1, &hi.0.0, hi.1]));
    let salt = hash256("words/salt", &[]);
    let mut out = [0u8; 16];
    let params = Params::new(M_KIB, T, 1, Some(out.len())).expect("paramètres Argon2 constants valides");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(input.expose(), &salt, &mut out)
        .expect("Argon2 avec paramètres constants");
    words_from_bits(&out)
}

/// Découpe les 110 premiers bits (gros-boutiste) en 10 indices de 11 bits.
fn words_from_bits(bytes: &[u8; 16]) -> Vec<&'static str> {
    let v = u128::from_be_bytes(*bytes);
    (0..WORD_COUNT)
        .map(|i| FRENCH[((v >> (128 - 11 * (i + 1))) & 0x7FF) as usize])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_slicing() {
        let mut b = [0u8; 16];
        assert_eq!(words_from_bits(&b), vec!["abaisser"; 10]);
        b = [0xFF; 16];
        assert_eq!(words_from_bits(&b), vec!["zoologie"; 10]);
        // premier mot = indice 1, deuxième = indice 2047
        let v: u128 = (1u128 << 117) | (2047u128 << 106);
        let w = words_from_bits(&v.to_be_bytes());
        assert_eq!(w[0], "abandon");
        assert_eq!(w[1], "zoologie");
        assert_eq!(w[2], "abaisser");
    }

    #[test]
    fn wordlist_is_the_official_one() {
        assert_eq!(FRENCH.len(), 2048);
        assert_eq!(FRENCH[0], "abaisser");
        assert_eq!(FRENCH[2047], "zoologie");
        let mut seen = std::collections::HashSet::new();
        assert!(FRENCH.iter().all(|w| seen.insert(*w)), "mots en double");
        // Empreinte du fichier d'origine (mots séparés par des sauts de ligne).
        let mut text = String::new();
        for w in FRENCH {
            text.push_str(w);
            text.push('\n');
        }
        use sha2::Digest;
        let h = sha2::Sha256::digest(text.as_bytes());
        let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "ebc3959ab7801a1df6bac4fa7d970652f1df76b683cd2f4003c941c63d517e59");
    }
}
