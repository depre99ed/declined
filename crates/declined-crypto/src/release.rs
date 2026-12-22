//! Signature des versions officielles (signature hybride d'une empreinte de build).
//!
//! La clé publique officielle est embarquée dans `release-key.pub` (fichier
//! vide tant que la clé n'a pas été créée : voir `examples/release_tool.rs`).
//! La clé secrète ne doit JAMAIS être dans le dépôt ni sur un PC connecté.
//!
//! Limite honnête : ceci prouve qu'un fichier vient de l'éditeur (mises à
//! jour, téléchargements). Un pair distant qui « montre » une signature
//! officielle peut mentir sur le programme qu'il exécute réellement.

use crate::error::{CryptoError, Result};
use crate::prim::{DOMAIN, Secret};
use crate::sig::{HybridSignature, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

/// Les versions de développement n'en ont pas : elles acceptent tout le monde entre elles, et les versions
/// officielles les signalent.
static EMBEDDED_KEY: &[u8] = if cfg!(debug_assertions) { &[] } else { include_bytes!("../release-key.pub") };

/// Clé secrète de publication.
#[derive(Clone, Serialize, Deserialize)]
pub struct ReleaseSecretKey(SigningKey);

/// Clé publique de publication (2624 octets).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ReleasePublicKey(VerifyingKey);

impl ReleaseSecretKey {
    /// Graines secrètes (64 octets) à conserver hors ligne.
    pub fn to_secret_bytes(&self) -> Secret<64> {
        self.0.to_secret_bytes()
    }
    /// Relit une clé secrète.
    pub fn from_secret_bytes(b: &[u8]) -> Result<Self> {
        Ok(ReleaseSecretKey(SigningKey::from_secret_bytes(b)?))
    }
    /// Clé publique correspondante.
    pub fn public(&self) -> ReleasePublicKey {
        ReleasePublicKey(self.0.public().clone())
    }
}

impl ReleasePublicKey {
    /// Encodage (2624 octets) : contenu du fichier `release-key.pub`.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.to_bytes()
    }
    /// Relit une clé publique.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        Ok(ReleasePublicKey(VerifyingKey::from_bytes(b)?))
    }
    /// Empreinte (à publier sur plusieurs canaux).
    pub fn fingerprint(&self) -> [u8; 32] {
        self.0.fingerprint()
    }
}

/// Crée la paire de clés de publication.
pub fn generate_keypair() -> (ReleaseSecretKey, ReleasePublicKey) {
    let sk = ReleaseSecretKey(SigningKey::generate());
    let pk = sk.public();
    (sk, pk)
}

/// Empreinte d'un binaire : BLAKE3 en mode dérivation (`Declined/v1/release/build`).
pub fn hash_build(binary: &[u8]) -> [u8; 32] {
    let mut h = BuildHasher::new();
    h.update(binary);
    h.finalize()
}

/// Empreinte incrémentale (gros fichiers).
pub struct BuildHasher(blake3::Hasher);

impl Default for BuildHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl BuildHasher {
    /// Nouveau calcul.
    pub fn new() -> Self {
        BuildHasher(blake3::Hasher::new_derive_key(&[DOMAIN, "release/build"].concat()))
    }
    /// Ajoute des octets.
    pub fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }
    /// Termine.
    pub fn finalize(&self) -> [u8; 32] {
        *self.0.finalize().as_bytes()
    }
}

/// Signe l'empreinte d'un build.
pub fn sign(key: &ReleaseSecretKey, build_hash: &[u8; 32]) -> HybridSignature {
    key.0.sign("release", build_hash)
}

/// Vérifie la signature d'un build avec une clé donnée.
pub fn verify(key: &ReleasePublicKey, build_hash: &[u8; 32], sig: &HybridSignature) -> Result<()> {
    key.0.verify("release", build_hash, sig)
}

/// Ce que l'éditeur signe pour une mise à jour : tout ce que l'appli va croire ou afficher.
pub fn update_digest(version: &str, url: &str, size: u64, installer_hash: &[u8; 32], notes: &str) -> [u8; 32] {
    crate::prim::hash256("release/update", &[version.as_bytes(), url.as_bytes(), &size.to_be_bytes(), installer_hash, notes.as_bytes()])
}

/// Signe une annonce de mise à jour (contexte distinct de celui d'un build).
pub fn sign_update(key: &ReleaseSecretKey, digest: &[u8; 32]) -> HybridSignature {
    key.0.sign("release-update", digest)
}

/// Vérifie une annonce de mise à jour.
pub fn verify_update(key: &ReleasePublicKey, digest: &[u8; 32], sig: &HybridSignature) -> Result<()> {
    key.0.verify("release-update", digest, sig)
}

/// Clé publique officielle embarquée à la compilation, s'il y en a une.
pub fn embedded_public_key() -> Option<ReleasePublicKey> {
    if EMBEDDED_KEY.is_empty() { None } else { ReleasePublicKey::from_bytes(EMBEDDED_KEY).ok() }
}

/// Vérifie un build avec la clé officielle embarquée.
pub fn verify_official(build_hash: &[u8; 32], sig: &HybridSignature) -> Result<()> {
    verify(&embedded_public_key().ok_or(CryptoError::NoReleaseKey)?, build_hash, sig)
}
