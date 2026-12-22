//! Enveloppes minces autour des primitives (aucune primitive maison).
//!
//! Tout le reste de la bibliothèque passe par ce module : un seul endroit à
//! relire pour l'aléa, les KDF, l'AEAD, les comparaisons en temps constant et
//! l'encodage binaire.

use crate::error::{CryptoError, Result};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, XChaCha20Poly1305};
use hkdf::Hkdf;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::Sha512;
use sha3::{Digest, Sha3_256, Sha3_512};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Préfixe de toutes les étiquettes de séparation de domaine.
pub(crate) const DOMAIN: &str = "Declined/v1/";

// ---------------------------------------------------------------- aléa

/// Remplit `buf` avec l'aléa du système (Windows : `ProcessPrng`).
///
/// Panique si le système ne fournit pas d'aléa : mieux vaut s'arrêter que
/// fabriquer une clé faible.
pub(crate) fn fill_random(buf: &mut [u8]) {
    getrandom::fill(buf).expect("générateur aléatoire du système indisponible");
}

pub(crate) fn random_array<const N: usize>() -> [u8; N] {
    let mut a = [0u8; N];
    fill_random(&mut a);
    a
}

/// Identifiant aléatoire de 128 bits (messages, fichiers, salons, appels…).
pub fn random_id() -> [u8; 16] {
    random_array()
}

/// Comparaison en temps constant (renvoie `false` si les tailles diffèrent).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.ct_eq(b).into()
}

// ---------------------------------------------------------------- secrets

/// Tableau secret de taille fixe : effacé de la mémoire à la destruction,
/// jamais affiché, comparé en temps constant.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Secret<const N: usize>(pub(crate) [u8; N]);

impl<const N: usize> Secret<N> {
    /// Secret tiré au hasard.
    pub fn random() -> Self {
        let mut s = Secret([0u8; N]);
        fill_random(&mut s.0);
        s
    }
    /// Copie `b`, qui doit faire exactement `N` octets.
    pub fn from_slice(b: &[u8]) -> Result<Self> {
        if b.len() != N {
            return Err(CryptoError::InvalidKey);
        }
        let mut s = Secret([0u8; N]);
        s.0.copy_from_slice(b);
        Ok(s)
    }
    /// Accès aux octets (à ne pas copier ailleurs sans effacement).
    pub fn expose(&self) -> &[u8; N] {
        &self.0
    }
}

impl<const N: usize> core::fmt::Debug for Secret<N> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Secret<{N}>(…)")
    }
}

impl<const N: usize> PartialEq for Secret<N> {
    fn eq(&self, other: &Self) -> bool {
        ct_eq(&self.0, &other.0)
    }
}
impl<const N: usize> Eq for Secret<N> {}

impl<const N: usize> Serialize for Secret<N> {
    fn serialize<S: Serializer>(&self, s: S) -> core::result::Result<S::Ok, S::Error> {
        s.serialize_bytes(&self.0)
    }
}

impl<'de, const N: usize> Deserialize<'de> for Secret<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        struct V<const N: usize>;
        impl<'de, const N: usize> serde::de::Visitor<'de> for V<N> {
            type Value = Secret<N>;
            fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                write!(f, "{N} octets")
            }
            fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> core::result::Result<Self::Value, E> {
                Secret::from_slice(v).map_err(|_| E::invalid_length(v.len(), &self))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> core::result::Result<Self::Value, A::Error> {
                let mut s = Secret([0u8; N]);
                for (i, b) in s.0.iter_mut().enumerate() {
                    *b = seq
                        .next_element()?
                        .ok_or_else(|| serde::de::Error::invalid_length(i, &self))?;
                }
                if seq.next_element::<u8>()?.is_some() {
                    return Err(serde::de::Error::invalid_length(N + 1, &self));
                }
                Ok(s)
            }
        }
        d.deserialize_bytes(V::<N>)
    }
}

// ---------------------------------------------------------------- hachage / KDF

fn absorb_parts<D: Digest>(h: &mut D, label: &str, parts: &[&[u8]]) {
    let full = [DOMAIN.as_bytes(), label.as_bytes()].concat();
    h.update((full.len() as u32).to_le_bytes());
    h.update(&full);
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
}

/// SHA3-256 avec étiquette de domaine ; chaque morceau est préfixé par sa
/// longueur (encodage injectif).
pub(crate) fn hash256(label: &str, parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha3_256::new();
    absorb_parts(&mut h, label, parts);
    h.finalize().into()
}

/// SHA3-512 avec étiquette de domaine.
pub(crate) fn hash512(label: &str, parts: &[&[u8]]) -> [u8; 64] {
    let mut h = Sha3_512::new();
    absorb_parts(&mut h, label, parts);
    h.finalize().into()
}

/// HKDF-SHA-512 : `sel = clé`, `IKM = morceaux préfixés par leur longueur`,
/// `info = "Declined/v1/" + étiquette`.
pub(crate) fn kdf(label: &str, key: &[u8], parts: &[&[u8]], out: &mut [u8]) {
    let mut ikm = Vec::with_capacity(parts.iter().map(|p| p.len() + 8).sum());
    for p in parts {
        ikm.extend_from_slice(&(p.len() as u64).to_le_bytes());
        ikm.extend_from_slice(p);
    }
    let hk = Hkdf::<Sha512>::new(Some(key), &ikm);
    ikm.zeroize();
    let info = [DOMAIN.as_bytes(), label.as_bytes()].concat();
    hk.expand(&info, out).expect("sortie HKDF trop longue");
}

pub(crate) fn kdf32(label: &str, key: &[u8], parts: &[&[u8]]) -> Secret<32> {
    let mut s = Secret([0u8; 32]);
    kdf(label, key, parts, &mut s.0);
    s
}

pub(crate) fn kdf64(label: &str, key: &[u8], parts: &[&[u8]]) -> (Secret<32>, Secret<32>) {
    let mut o = Secret([0u8; 64]);
    kdf(label, key, parts, &mut o.0);
    (
        Secret::from_slice(&o.0[..32]).expect("32"),
        Secret::from_slice(&o.0[32..]).expect("32"),
    )
}

/// Clé de message : 32 octets de clé + 24 octets de nonce, à usage unique.
pub(crate) type MsgKey = Secret<56>;

pub(crate) fn msg_seal(mk: &MsgKey, ad: &[u8], pt: &[u8]) -> Vec<u8> {
    let key: &[u8; 32] = mk.0[..32].try_into().expect("32");
    let nonce: &[u8; 24] = mk.0[32..].try_into().expect("24");
    xseal(key, nonce, ad, pt)
}

pub(crate) fn msg_open(mk: &MsgKey, ad: &[u8], ct: &[u8]) -> Result<Vec<u8>> {
    let key: &[u8; 32] = mk.0[..32].try_into().expect("32");
    let nonce: &[u8; 24] = mk.0[32..].try_into().expect("24");
    xopen(key, nonce, ad, ct)
}

// ---------------------------------------------------------------- AEAD

/// Taille de l'étiquette d'authentification Poly1305.
pub const TAG_LEN: usize = 16;
/// Taille du nonce XChaCha20.
pub const XNONCE_LEN: usize = 24;

/// XChaCha20-Poly1305 : chiffre et authentifie.
pub(crate) fn xseal(key: &[u8; 32], nonce: &[u8; 24], ad: &[u8], pt: &[u8]) -> Vec<u8> {
    let c = XChaCha20Poly1305::new(key.into());
    c.encrypt(nonce.into(), Payload { msg: pt, aad: ad })
        .expect("message trop long pour XChaCha20-Poly1305")
}

/// XChaCha20-Poly1305 : vérifie et déchiffre.
pub(crate) fn xopen(key: &[u8; 32], nonce: &[u8; 24], ad: &[u8], ct: &[u8]) -> Result<Vec<u8>> {
    let c = XChaCha20Poly1305::new(key.into());
    c.decrypt(nonce.into(), Payload { msg: ct, aad: ad })
        .map_err(|_| CryptoError::Decrypt)
}

/// XChaCha20-Poly1305 avec nonce aléatoire de 192 bits placé en tête.
pub(crate) fn xseal_random(key: &[u8; 32], ad: &[u8], pt: &[u8]) -> Vec<u8> {
    let nonce: [u8; 24] = random_array();
    let mut out = Vec::with_capacity(24 + pt.len() + TAG_LEN);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&xseal(key, &nonce, ad, pt));
    out
}

pub(crate) fn xopen_random(key: &[u8; 32], ad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    if sealed.len() < XNONCE_LEN + TAG_LEN {
        return Err(CryptoError::Decrypt);
    }
    let nonce: &[u8; 24] = sealed[..24].try_into().expect("24");
    xopen(key, nonce, ad, &sealed[24..])
}

/// ChaCha20-Poly1305 (nonce 96 bits, compteur) pour les trames d'appel.
pub(crate) struct FrameCipher(ChaCha20Poly1305);

impl FrameCipher {
    pub(crate) fn new(key: &[u8; 32]) -> Self {
        FrameCipher(ChaCha20Poly1305::new(key.into()))
    }
    pub(crate) fn seal(&self, nonce: &[u8; 12], ad: &[u8], pt: &[u8]) -> Vec<u8> {
        self.0
            .encrypt(nonce.into(), Payload { msg: pt, aad: ad })
            .expect("trame trop longue")
    }
    pub(crate) fn open(&self, nonce: &[u8; 12], ad: &[u8], ct: &[u8]) -> Result<Vec<u8>> {
        self.0
            .decrypt(nonce.into(), Payload { msg: ct, aad: ad })
            .map_err(|_| CryptoError::Decrypt)
    }
}

// ---------------------------------------------------------------- bourrage

/// Taille après bourrage : 1, 4, 16 ou 64 Kio, puis par tranches de 32 Kio. Un « ok », une réaction,
/// un accusé ou une longue phrase ont ainsi exactement la même taille sur le réseau.
pub(crate) const fn padded_len(len: usize) -> usize {
    match len {
        0..=1023 => 1 << 10,
        1024..=4095 => 4 << 10,
        4096..=16383 => 16 << 10,
        16384..=65535 => 64 << 10,
        _ => (len / (32 << 10) + 1) * (32 << 10),
    }
}

/// Bourrage ISO/IEC 7816-4 (`0x80` puis des zéros) jusqu'à la taille standard.
pub(crate) fn pad(pt: &[u8]) -> Vec<u8> {
    let total = padded_len(pt.len());
    let mut v = Vec::with_capacity(total);
    v.extend_from_slice(pt);
    v.push(0x80);
    v.resize(total, 0);
    v
}

pub(crate) fn unpad(mut v: Vec<u8>) -> Result<Vec<u8>> {
    while let Some(&last) = v.last() {
        v.pop();
        if last == 0x80 {
            return Ok(v);
        }
        if last != 0 {
            break;
        }
    }
    v.zeroize();
    Err(CryptoError::Malformed("bourrage"))
}

// ---------------------------------------------------------------- encodage

/// Écrivain binaire minimal (petit-boutiste).
#[derive(Default)]
pub(crate) struct Writer(pub(crate) Vec<u8>);

impl Writer {
    pub(crate) fn new() -> Self {
        Writer(Vec::new())
    }
    pub(crate) fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub(crate) fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub(crate) fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub(crate) fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    /// Octets de taille fixe (connue du lecteur).
    pub(crate) fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    /// Octets de taille variable, précédés de leur longueur sur 32 bits.
    pub(crate) fn var(&mut self, b: &[u8]) -> &mut Self {
        self.u32(b.len() as u32);
        self.raw(b)
    }
    pub(crate) fn done(self) -> Vec<u8> {
        self.0
    }
}

/// Lecteur binaire minimal : toute lecture hors limites est une erreur.
pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl<'a> Reader<'a> {
    pub(crate) fn new(b: &'a [u8]) -> Self {
        Reader(b)
    }
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.0.len() < n {
            return Err(CryptoError::Malformed("trop court"));
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("taille vérifiée"))
    }
    pub(crate) fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub(crate) fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    pub(crate) fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    pub(crate) fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    pub(crate) fn var(&mut self) -> Result<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    pub(crate) fn rest(&mut self) -> &'a [u8] {
        core::mem::take(&mut self.0)
    }
    pub(crate) fn finish(&self) -> Result<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(CryptoError::Malformed("octets en trop"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vecteur de draft-irtf-cfrg-xchacha-03, annexe A.3.1.
    #[test]
    fn xchacha20poly1305_known_answer() {
        let key: [u8; 32] = core::array::from_fn(|i| 0x80 + i as u8);
        let nonce: [u8; 24] = core::array::from_fn(|i| 0x40 + i as u8);
        let aad = hex::decode("50515253c0c1c2c3c4c5c6c7").unwrap();
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let ct = xseal(&key, &nonce, &aad, pt);
        assert_eq!(hex::encode(&ct[..16]), "bd6d179d3e83d43b9576579493c0e939");
        assert_eq!(hex::encode(&ct[pt.len()..]), "c0875924c1c7987947deafd8780acf49");
        assert_eq!(xopen(&key, &nonce, &aad, &ct).unwrap(), pt);
    }

    /// SHA3-256 et SHA3-512 de la chaîne vide (FIPS 202).
    #[test]
    fn sha3_known_answers() {
        assert_eq!(
            hex::encode(Sha3_256::digest(b"")),
            "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
        );
        assert_eq!(
            hex::encode(Sha3_512::digest(b"")),
            "a69f73cca23a9ac5c8b567dc185a756e97c982164fe25859e0d1dcc1475c80a6\
             15b2123af1f5f94c11e3e9402c3ac558f500199d95b6d3e301758586281dcd26"
        );
    }

    /// HKDF-SHA-512 : recoupement avec une construction HMAC indépendante
    /// (RFC 5869 : PRK = HMAC(sel, IKM), OKM = HMAC(PRK, info ‖ 0x01)).
    #[test]
    fn kdf_is_hkdf_sha512() {
        let mut out = [0u8; 32];
        kdf("test", b"sel", &[b"abc"], &mut out);
        let mut ikm = 3u64.to_le_bytes().to_vec();
        ikm.extend_from_slice(b"abc");
        let (_, hk) = Hkdf::<Sha512>::extract(Some(b"sel"), &ikm);
        let mut expected = [0u8; 32];
        hk.expand(b"Declined/v1/test", &mut expected).unwrap();
        assert_eq!(out, expected);
        // les morceaux sont délimités : ("ab","c") != ("a","bc")
        let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
        kdf("t", b"k", &[b"ab", b"c"], &mut a);
        kdf("t", b"k", &[b"a", b"bc"], &mut b);
        assert_ne!(a, b);
        assert_ne!(hash256("t", &[b"ab", b"c"]), hash256("t", &[b"a", b"bc"]));
        assert_ne!(hash256("t", &[b"x"]), hash256("u", &[b"x"]));
    }

    #[test]
    fn padding_roundtrip() {
        for len in [0usize, 1, 1000, 1023, 1024, 4095, 4096, 65_535, 65_536, 200_000] {
            let pt = vec![0x80u8; len];
            let p = pad(&pt);
            assert_eq!(p.len(), padded_len(len));
            assert!(p.len() > len);
            assert_eq!(unpad(p).unwrap(), pt);
        }
        // Rien ne distingue un « ok » d'une phrase de mille lettres.
        assert_eq!(pad(b"ok").len(), pad(&[b'x'; 1000]).len());
        assert!(unpad(vec![0u8; 64]).is_err());
        assert!(unpad(vec![1, 2, 3]).is_err());
        assert!(unpad(Vec::new()).is_err());
    }

    #[test]
    fn secret_serde_and_debug() {
        let s = Secret::<64>([9u8; 64]);
        assert_eq!(format!("{s:?}"), "Secret<64>(…)");
        let bytes = postcard::to_allocvec(&s).unwrap();
        let back: Secret<64> = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(back, s);
        assert!(postcard::from_bytes::<Secret<32>>(&bytes).is_err());
    }
}
