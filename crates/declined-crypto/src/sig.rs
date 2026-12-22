//! Signature hybride : Ed25519 **et** ML-DSA-87 (FIPS 204).
//!
//! Une signature n'est acceptée que si les deux moitiés sont valides : pour
//! fabriquer un faux il faut casser les deux algorithmes.
//!
//! Message réellement signé par chaque moitié :
//! `M* = SHA3-512("Declined/v1/sig" ‖ contexte ‖ empreinte de la clé hybride ‖ message)`.
//! L'empreinte lie chaque moitié à la paire complète (une moitié ne peut pas
//! être réutilisée sous une autre clé hybride), le contexte sépare les usages
//! (certificat d'appareil, pré-clé, bail, ordre d'effacement, publication…).

use crate::error::{CryptoError, Result};
use crate::prim::{Reader, Secret, hash256, hash512, random_array};
use ed25519_dalek::Signer as _;
use ml_dsa::{EncodedVerifyingKey, Keypair as _, MlDsa87};
use serde::{Deserialize, Serialize};

/// Taille d'une clé publique Ed25519.
pub const ED25519_PK_LEN: usize = 32;
/// Taille d'une signature Ed25519.
pub const ED25519_SIG_LEN: usize = 64;
/// Taille d'une clé publique ML-DSA-87.
pub const MLDSA87_PK_LEN: usize = 2592;
/// Taille d'une signature ML-DSA-87.
pub const MLDSA87_SIG_LEN: usize = 4627;
/// Taille d'une clé publique hybride encodée.
pub const HYBRID_PK_LEN: usize = ED25519_PK_LEN + MLDSA87_PK_LEN;
/// Taille d'une signature hybride encodée.
pub const HYBRID_SIG_LEN: usize = ED25519_SIG_LEN + MLDSA87_SIG_LEN;

/// Chaîne de contexte FIPS 204 passée à ML-DSA.
const MLDSA_CTX: &[u8] = b"Declined/v1";

/// Clé de signature hybride (on ne garde que les deux graines de 32 octets).
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct SigningKey {
    ed_seed: Secret<32>,
    mldsa_seed: Secret<32>,
    public: VerifyingKey,
}

/// Clé de vérification hybride.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct VerifyingKey {
    pub(crate) ed: [u8; 32],
    pub(crate) mldsa: Vec<u8>,
}

/// Signature hybride : `Ed25519 (64) ‖ ML-DSA-87 (4627)` = 4691 octets.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HybridSignature(Vec<u8>);

impl core::fmt::Debug for VerifyingKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let fp = self.fingerprint();
        write!(f, "VerifyingKey({:02x}{:02x}{:02x}{:02x}…)", fp[0], fp[1], fp[2], fp[3])
    }
}

impl core::fmt::Debug for HybridSignature {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "HybridSignature({} octets)", self.0.len())
    }
}

impl HybridSignature {
    /// Octets de la signature (4691).
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    /// Relit une signature ; seule la taille est vérifiée ici.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        if b.len() != HYBRID_SIG_LEN {
            return Err(CryptoError::Malformed("taille de signature"));
        }
        Ok(HybridSignature(b.to_vec()))
    }
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self> {
        Self::from_bytes(r.take(HYBRID_SIG_LEN)?)
    }
}

fn mldsa_from_seed(seed: &Secret<32>) -> ml_dsa::SigningKey<MlDsa87> {
    ml_dsa::SigningKey::<MlDsa87>::from_seed(seed.expose().into())
}

impl SigningKey {
    pub(crate) fn generate() -> Self {
        let ed_seed = Secret::<32>::random();
        let mldsa_seed = Secret::<32>::random();
        Self::from_seeds(ed_seed, mldsa_seed)
    }

    pub(crate) fn from_seeds(ed_seed: Secret<32>, mldsa_seed: Secret<32>) -> Self {
        let ed = ed25519_dalek::SigningKey::from_bytes(ed_seed.expose());
        let ml = mldsa_from_seed(&mldsa_seed);
        let public = VerifyingKey {
            ed: ed.verifying_key().to_bytes(),
            mldsa: ml.verifying_key().encode().to_vec(),
        };
        SigningKey { ed_seed, mldsa_seed, public }
    }

    pub(crate) fn public(&self) -> &VerifyingKey {
        &self.public
    }

    /// Graines secrètes `Ed25519 (32) ‖ ML-DSA (32)`.
    pub(crate) fn to_secret_bytes(&self) -> Secret<64> {
        let mut s = Secret([0u8; 64]);
        s.0[..32].copy_from_slice(self.ed_seed.expose());
        s.0[32..].copy_from_slice(self.mldsa_seed.expose());
        s
    }

    pub(crate) fn from_secret_bytes(b: &[u8]) -> Result<Self> {
        if b.len() != 64 {
            return Err(CryptoError::InvalidKey);
        }
        Ok(Self::from_seeds(Secret::from_slice(&b[..32])?, Secret::from_slice(&b[32..])?))
    }

    /// Signe `msg` dans le contexte `ctx` (étiquette d'usage).
    pub(crate) fn sign(&self, ctx: &str, msg: &[u8]) -> HybridSignature {
        let m = self.public.prehash(ctx, msg);
        let ed = ed25519_dalek::SigningKey::from_bytes(self.ed_seed.expose());
        let ed_sig = ed.sign(&m).to_bytes();
        // ML-DSA « hedged » (FIPS 204, algorithme 2) : aléa frais à chaque
        // signature, M' = 0 ‖ |ctx| ‖ ctx ‖ M.
        let ml = mldsa_from_seed(&self.mldsa_seed);
        let rnd: [u8; 32] = random_array();
        let ml_sig = ml
            .expanded_key()
            .sign_internal(&[&[0u8, MLDSA_CTX.len() as u8], MLDSA_CTX, &m], (&rnd).into());
        let mut out = Vec::with_capacity(HYBRID_SIG_LEN);
        out.extend_from_slice(&ed_sig);
        out.extend_from_slice(ml_sig.encode().as_slice());
        debug_assert_eq!(out.len(), HYBRID_SIG_LEN);
        HybridSignature(out)
    }
}

impl VerifyingKey {
    fn prehash(&self, ctx: &str, msg: &[u8]) -> [u8; 64] {
        hash512("sig", &[ctx.as_bytes(), &self.fingerprint(), msg])
    }

    /// Empreinte SHA3-256 des deux clés publiques.
    pub(crate) fn fingerprint(&self) -> [u8; 32] {
        hash256("fingerprint", &[&self.ed, &self.mldsa])
    }

    /// Vérifie les DEUX moitiés ; l'ordre et le résultat intermédiaire ne
    /// sont pas révélés à l'appelant.
    pub(crate) fn verify(&self, ctx: &str, msg: &[u8], sig: &HybridSignature) -> Result<()> {
        if sig.0.len() != HYBRID_SIG_LEN || self.mldsa.len() != MLDSA87_PK_LEN {
            return Err(CryptoError::InvalidSignature);
        }
        let m = self.prehash(ctx, msg);
        let (ed_sig, ml_sig) = sig.0.split_at(ED25519_SIG_LEN);

        let ed_ok = (|| {
            let vk = ed25519_dalek::VerifyingKey::from_bytes(&self.ed).ok()?;
            let s = ed25519_dalek::Signature::from_bytes(ed_sig.try_into().ok()?);
            // verify_strict : refuse les clés faibles et les encodages non canoniques.
            vk.verify_strict(&m, &s).ok()
        })()
        .is_some();

        let ml_ok = (|| {
            let enc = EncodedVerifyingKey::<MlDsa87>::try_from(self.mldsa.as_slice()).ok()?;
            let vk = ml_dsa::VerifyingKey::<MlDsa87>::decode(&enc);
            let s = ml_dsa::Signature::<MlDsa87>::try_from(ml_sig).ok()?;
            vk.verify_with_context(&m, MLDSA_CTX, &s).then_some(())
        })()
        .is_some();

        if ed_ok & ml_ok { Ok(()) } else { Err(CryptoError::InvalidSignature) }
    }

    /// `Ed25519 (32) ‖ ML-DSA-87 (2592)`.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(HYBRID_PK_LEN);
        v.extend_from_slice(&self.ed);
        v.extend_from_slice(&self.mldsa);
        v
    }

    pub(crate) fn from_bytes(b: &[u8]) -> Result<Self> {
        if b.len() != HYBRID_PK_LEN {
            return Err(CryptoError::InvalidKey);
        }
        let ed: [u8; 32] = b[..32].try_into().expect("32");
        ed25519_dalek::VerifyingKey::from_bytes(&ed).map_err(|_| CryptoError::InvalidKey)?;
        Ok(VerifyingKey { ed, mldsa: b[32..].to_vec() })
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self> {
        Self::from_bytes(r.take(HYBRID_PK_LEN)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_verify_and_sizes() {
        let sk = SigningKey::generate();
        let pk = sk.public().clone();
        assert_eq!(pk.to_bytes().len(), HYBRID_PK_LEN);
        let sig = sk.sign("test", b"bonjour");
        assert_eq!(sig.as_bytes().len(), HYBRID_SIG_LEN);
        pk.verify("test", b"bonjour", &sig).unwrap();
        // mauvais contexte, mauvais message, mauvaise clé
        assert!(pk.verify("autre", b"bonjour", &sig).is_err());
        assert!(pk.verify("test", b"bonsoir", &sig).is_err());
        assert!(SigningKey::generate().public().verify("test", b"bonjour", &sig).is_err());
        assert_eq!(VerifyingKey::from_bytes(&pk.to_bytes()).unwrap(), pk);
    }

    /// Les deux moitiés sont obligatoires : abîmer l'une OU l'autre suffit à
    /// faire refuser la signature (pas de repli sur une seule moitié).
    #[test]
    fn each_half_is_mandatory() {
        let sk = SigningKey::generate();
        let sig = sk.sign("test", b"m");
        let mut bad_ed = sig.clone();
        bad_ed.0[3] ^= 1;
        assert!(sk.public().verify("test", b"m", &bad_ed).is_err());
        let mut bad_ml = sig.clone();
        bad_ml.0[ED25519_SIG_LEN + 100] ^= 1;
        assert!(sk.public().verify("test", b"m", &bad_ml).is_err());
        // moitié Ed25519 valide d'une autre clé hybride qui partage... rien : refus
        let other = SigningKey::generate();
        let sig2 = other.sign("test", b"m");
        let mut mixed = sig.clone();
        mixed.0[..ED25519_SIG_LEN].copy_from_slice(&sig2.0[..ED25519_SIG_LEN]);
        assert!(sk.public().verify("test", b"m", &mixed).is_err());
    }

    /// Une moitié ne peut pas être détachée : une clé hybride qui réutilise
    /// la même clé Ed25519 avec une autre clé ML-DSA n'accepte pas l'ancienne
    /// moitié Ed25519 (l'empreinte de la paire est dans le message signé).
    #[test]
    fn halves_are_bound_to_the_pair() {
        let a = SigningKey::generate();
        let b = SigningKey::from_seeds(a.ed_seed.clone(), Secret::random());
        assert_eq!(a.public().ed, b.public().ed);
        let sa = a.sign("test", b"m");
        let sb = b.sign("test", b"m");
        let mut mixed = sb.clone();
        mixed.0[..ED25519_SIG_LEN].copy_from_slice(&sa.0[..ED25519_SIG_LEN]);
        assert!(b.public().verify("test", b"m", &mixed).is_err());
    }

    /// Recoupement avec FIPS 204 : notre appel `sign_internal` (M' construit à
    /// la main) doit donner, avec un aléa nul, exactement la signature
    /// « déterministe » de la bibliothèque.
    #[test]
    fn mldsa_formatting_matches_fips204_deterministic() {
        let seed = Secret::<32>([7u8; 32]);
        let ml = mldsa_from_seed(&seed);
        let m = [0x42u8; 64];
        let ours = ml
            .expanded_key()
            .sign_internal(&[&[0u8, MLDSA_CTX.len() as u8], MLDSA_CTX, &m], (&[0u8; 32]).into());
        let reference = ml.expanded_key().sign_deterministic(&m, MLDSA_CTX).unwrap();
        assert_eq!(ours.encode(), reference.encode());
    }

    /// Vecteur RFC 8032 §7.1 (TEST 1) : la moitié Ed25519 est bien de l'Ed25519 standard.
    #[test]
    fn ed25519_rfc8032_test1() {
        let seed = hex::decode("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60").unwrap();
        let sk = ed25519_dalek::SigningKey::from_bytes(seed.as_slice().try_into().unwrap());
        assert_eq!(
            hex::encode(sk.verifying_key().to_bytes()),
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        );
        assert_eq!(
            hex::encode(sk.sign(b"").to_bytes()),
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
             5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
        );
    }
}
