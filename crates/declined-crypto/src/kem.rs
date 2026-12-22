//! KEM hybride : X25519 **et** ML-KEM-1024 (FIPS 203), combinés façon X-Wing.
//!
//! ```text
//! ss = SHA3-256( "Declined/v1/kem" ‖ ss_mlkem ‖ ss_x25519 ‖ ct_x25519 ‖ ct_mlkem
//!                ‖ pk_x25519 ‖ pk_mlkem ‖ contexte )
//! ```
//! Le secret final reste imprévisible tant que l'UN des deux échanges tient.
//! Contrairement à X-Wing (qui s'appuie sur une propriété propre à ML-KEM pour
//! omettre `ct_mlkem` et `pk_mlkem`), on hache tout : c'est le combinateur
//! générique prudent (Giacon-Heuer-Poettering), au prix de ~3 Ko de hachage.

use crate::error::{CryptoError, Result};
use crate::prim::{Reader, Secret, hash256, random_array};
use ml_kem::kem::{Decapsulate, KeyExport};
use ml_kem::{DecapsulationKey, EncapsulationKey, MlKem1024};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

/// Taille d'une clé publique X25519.
pub const X25519_LEN: usize = 32;
/// Taille d'une clé d'encapsulation ML-KEM-1024.
pub const MLKEM1024_PK_LEN: usize = 1568;
/// Taille d'un chiffré ML-KEM-1024.
pub const MLKEM1024_CT_LEN: usize = 1568;
/// Taille d'une clé publique KEM hybride encodée.
pub const KEM_PK_LEN: usize = X25519_LEN + MLKEM1024_PK_LEN;
/// Taille d'un chiffré KEM hybride.
pub const KEM_CT_LEN: usize = X25519_LEN + MLKEM1024_CT_LEN;

/// Clé publique KEM hybride : `X25519 (32) ‖ ML-KEM-1024 (1568)`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KemPublic {
    pub(crate) x: [u8; 32],
    pub(crate) mlkem: Vec<u8>,
}

impl core::fmt::Debug for KemPublic {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "KemPublic(x25519+mlkem1024)")
    }
}

/// Clé secrète KEM hybride (graine X25519 de 32 octets + graine ML-KEM de 64).
#[derive(Clone, Serialize, Deserialize)]
pub struct KemSecret {
    x: Secret<32>,
    mlkem_seed: Secret<64>,
    public: KemPublic,
}

impl core::fmt::Debug for KemSecret {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "KemSecret(…)")
    }
}

fn mlkem_dk(seed: &Secret<64>) -> DecapsulationKey<MlKem1024> {
    DecapsulationKey::<MlKem1024>::from_seed((*seed.expose()).into())
}

impl KemSecret {
    /// Nouvelle paire de clés.
    pub fn generate() -> Self {
        Self::from_seeds(Secret::random(), Secret::random())
    }

    pub(crate) fn from_seeds(x: Secret<32>, mlkem_seed: Secret<64>) -> Self {
        let xs = x25519_dalek::StaticSecret::from(*x.expose());
        let xp = x25519_dalek::PublicKey::from(&xs);
        let dk = mlkem_dk(&mlkem_seed);
        let public = KemPublic {
            x: xp.to_bytes(),
            mlkem: dk.encapsulation_key().to_bytes().to_vec(),
        };
        KemSecret { x, mlkem_seed, public }
    }

    /// Clé publique correspondante.
    pub fn public(&self) -> &KemPublic {
        &self.public
    }

    /// Décapsule ; `context` doit être identique à celui de l'émetteur.
    pub(crate) fn decapsulate(&self, ct: &[u8], context: &[u8]) -> Result<Secret<32>> {
        if ct.len() != KEM_CT_LEN {
            return Err(CryptoError::Malformed("taille du chiffré KEM"));
        }
        let (ct_x, ct_m) = ct.split_at(X25519_LEN);
        let xs = x25519_dalek::StaticSecret::from(*self.x.expose());
        let peer = x25519_dalek::PublicKey::from(<[u8; 32]>::try_from(ct_x).expect("32"));
        let ss_x = xs.diffie_hellman(&peer);
        if !ss_x.was_contributory() {
            return Err(CryptoError::Decrypt);
        }
        // ML-KEM : rejet implicite (un chiffré faux donne un secret pseudo-aléatoire).
        let mut ss_m = mlkem_dk(&self.mlkem_seed)
            .decapsulate_slice(ct_m)
            .map_err(|_| CryptoError::Malformed("taille du chiffré ML-KEM"))?;
        let out = combine(ss_m.as_slice(), ss_x.as_bytes(), ct_x, ct_m, &self.public, context);
        ss_m.zeroize();
        Ok(out)
    }
}

fn combine(ss_m: &[u8], ss_x: &[u8], ct_x: &[u8], ct_m: &[u8], pk: &KemPublic, context: &[u8]) -> Secret<32> {
    Secret(hash256("kem", &[ss_m, ss_x, ct_x, ct_m, &pk.x, &pk.mlkem, context]))
}

impl KemPublic {
    /// Encapsule vers cette clé : renvoie `(chiffré de 1600 octets, secret)`.
    pub(crate) fn encapsulate(&self, context: &[u8]) -> Result<(Vec<u8>, Secret<32>)> {
        let eph = Secret::<32>(random_array());
        let m = Secret::<32>(random_array());
        self.encapsulate_with(&eph, &m, context)
    }

    /// Variante à aléa fourni (tests à vecteurs connus). Ne jamais réutiliser l'aléa.
    pub(crate) fn encapsulate_with(
        &self,
        eph: &Secret<32>,
        m: &Secret<32>,
        context: &[u8],
    ) -> Result<(Vec<u8>, Secret<32>)> {
        let ek = self.mlkem_key()?;
        let xs = x25519_dalek::StaticSecret::from(*eph.expose());
        let ct_x = x25519_dalek::PublicKey::from(&xs).to_bytes();
        let ss_x = xs.diffie_hellman(&x25519_dalek::PublicKey::from(self.x));
        if !ss_x.was_contributory() {
            return Err(CryptoError::InvalidKey);
        }
        let (ct_m, mut ss_m) = ek.encapsulate_deterministic(m.expose().into());
        let out = combine(ss_m.as_slice(), ss_x.as_bytes(), &ct_x, ct_m.as_slice(), self, context);
        ss_m.zeroize();
        let mut ct = Vec::with_capacity(KEM_CT_LEN);
        ct.extend_from_slice(&ct_x);
        ct.extend_from_slice(ct_m.as_slice());
        Ok((ct, out))
    }

    fn mlkem_key(&self) -> Result<EncapsulationKey<MlKem1024>> {
        let arr = ml_kem::array::Array::try_from(self.mlkem.as_slice()).map_err(|_| CryptoError::InvalidKey)?;
        // `new` applique le contrôle de module de FIPS 203 §7.2.
        EncapsulationKey::<MlKem1024>::new(&arr).map_err(|_| CryptoError::InvalidKey)
    }

    /// `X25519 (32) ‖ ML-KEM-1024 (1568)` = 1600 octets.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(KEM_PK_LEN);
        v.extend_from_slice(&self.x);
        v.extend_from_slice(&self.mlkem);
        v
    }

    /// Relit et valide une clé publique.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        if b.len() != KEM_PK_LEN {
            return Err(CryptoError::InvalidKey);
        }
        let pk = KemPublic { x: b[..32].try_into().expect("32"), mlkem: b[32..].to_vec() };
        pk.mlkem_key()?;
        Ok(pk)
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self> {
        Self::from_bytes(r.take(KEM_PK_LEN)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_sizes() {
        let sk = KemSecret::generate();
        let pk = sk.public().clone();
        assert_eq!(pk.to_bytes().len(), KEM_PK_LEN);
        let (ct, ss) = pk.encapsulate(b"ctx").unwrap();
        assert_eq!(ct.len(), KEM_CT_LEN);
        assert_eq!(sk.decapsulate(&ct, b"ctx").unwrap(), ss);
        // contexte différent => secret différent
        assert_ne!(sk.decapsulate(&ct, b"autre").unwrap(), ss);
        // mauvaise clé => secret différent (rejet implicite)
        assert_ne!(KemSecret::generate().decapsulate(&ct, b"ctx").unwrap(), ss);
        assert_eq!(KemPublic::from_bytes(&pk.to_bytes()).unwrap(), pk);
    }

    /// Chaque moitié compte : modifier la partie X25519 OU la partie ML-KEM
    /// du chiffré change le secret obtenu.
    #[test]
    fn both_halves_contribute() {
        let sk = KemSecret::generate();
        let (ct, ss) = sk.public().encapsulate(b"").unwrap();
        let mut a = ct.clone();
        a[5] ^= 1; // moitié X25519
        assert!(sk.decapsulate(&a, b"").map(|s| s != ss).unwrap_or(true));
        let mut b = ct.clone();
        b[X25519_LEN + 700] ^= 1; // moitié ML-KEM
        assert_ne!(sk.decapsulate(&b, b"").unwrap(), ss);
    }

    #[test]
    fn rejects_bad_public_keys() {
        let pk = KemSecret::generate().public().clone();
        // point X25519 d'ordre faible (zéro) : refusé à l'encapsulation
        let low = KemPublic { x: [0u8; 32], mlkem: pk.mlkem.clone() };
        assert!(low.encapsulate(b"").is_err());
        // clé ML-KEM hors module (coefficients à 0xFFF) : refusée
        let mut bytes = pk.to_bytes();
        for b in &mut bytes[32..64] {
            *b = 0xFF;
        }
        assert!(KemPublic::from_bytes(&bytes).is_err());
        assert!(KemPublic::from_bytes(&bytes[..100]).is_err());
    }

    /// Déterminisme : même graine, même aléa => mêmes clés, même chiffré, même
    /// secret (sert de garde-fou contre un changement silencieux du format).
    #[test]
    fn deterministic_with_fixed_randomness() {
        let sk1 = KemSecret::from_seeds(Secret([1; 32]), Secret([2; 64]));
        let sk2 = KemSecret::from_seeds(Secret([1; 32]), Secret([2; 64]));
        assert_eq!(sk1.public(), sk2.public());
        let (c1, s1) = sk1.public().encapsulate_with(&Secret([3; 32]), &Secret([4; 32]), b"x").unwrap();
        let (c2, s2) = sk2.public().encapsulate_with(&Secret([3; 32]), &Secret([4; 32]), b"x").unwrap();
        assert_eq!(c1, c2);
        assert_eq!(s1, s2);
        assert_eq!(sk1.decapsulate(&c1, b"x").unwrap(), s1);
    }

    /// Vecteur RFC 7748 §6.1 pour la moitié X25519.
    #[test]
    fn x25519_rfc7748() {
        let a: [u8; 32] = hex::decode("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a")
            .unwrap()
            .try_into()
            .unwrap();
        let b_pub: [u8; 32] = hex::decode("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f")
            .unwrap()
            .try_into()
            .unwrap();
        let ss = x25519_dalek::StaticSecret::from(a).diffie_hellman(&x25519_dalek::PublicKey::from(b_pub));
        assert_eq!(
            hex::encode(ss.as_bytes()),
            "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"
        );
    }
}
