//! Fichiers de taille illimitée : chiffrement par blocs (construction STREAM).
//!
//! * une clé aléatoire par fichier ([`FileKey`]), transmise dans le message
//!   chiffré qui annonce le fichier ;
//! * blocs de [`CHUNK_SIZE`] octets, chacun scellé par XChaCha20-Poly1305 avec
//!   un nonce = (indice du bloc, drapeau « dernier ») : chaque bloc se
//!   déchiffre seul (reprise de transfert), un bloc déplacé, dupliqué ou une
//!   fin tronquée sont détectés ;
//! * empreinte BLAKE3 de chaque bloc chiffré ([`chunk_hash`]) pour vérifier un
//!   bloc reçu d'un pair avant même de le déchiffrer.

use crate::error::{CryptoError, Result};
use crate::prim::{DOMAIN, Secret, TAG_LEN, kdf32, xopen, xseal};
use serde::{Deserialize, Serialize};

/// Taille d'un bloc de fichier en clair (1 Mio).
pub const CHUNK_SIZE: usize = 1 << 20;
/// Taille d'un bloc scellé complet.
pub const SEALED_CHUNK_SIZE: usize = CHUNK_SIZE + TAG_LEN;

/// Clé d'un fichier. Une clé = un fichier, jamais réutilisée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileKey(Secret<32>);

impl FileKey {
    /// Nouvelle clé aléatoire.
    pub fn generate() -> Self {
        FileKey(Secret::random())
    }
    /// Octets de la clé (pour l'inclure dans un message chiffré).
    pub fn expose(&self) -> &[u8; 32] {
        self.0.expose()
    }
    /// Reconstruit la clé reçue dans un message.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        Ok(FileKey(Secret::from_slice(b)?))
    }
}

/// Nombre de blocs d'un fichier de `len` octets (au moins 1, même vide).
pub fn chunk_count(len: u64) -> u64 {
    len.div_ceil(CHUNK_SIZE as u64).max(1)
}

/// Empreinte BLAKE3 d'un bloc chiffré.
pub fn chunk_hash(sealed_chunk: &[u8]) -> [u8; 32] {
    *blake3::hash(sealed_chunk).as_bytes()
}

/// Empreinte globale : BLAKE3 (mode dérivation, contexte `Declined/v1/file/root`)
/// de `taille ‖ nombre de blocs ‖ empreintes des blocs`.
pub fn file_root(total_len: u64, chunk_hashes: &[[u8; 32]]) -> [u8; 32] {
    let ctx = [DOMAIN, "file/root"].concat();
    let mut h = blake3::Hasher::new_derive_key(&ctx);
    h.update(&total_len.to_le_bytes());
    h.update(&(chunk_hashes.len() as u64).to_le_bytes());
    for c in chunk_hashes {
        h.update(c);
    }
    *h.finalize().as_bytes()
}

fn nonce(index: u64, is_last: bool) -> [u8; 24] {
    let mut n = [0u8; 24];
    n[..8].copy_from_slice(b"DeclFile");
    n[8..16].copy_from_slice(&index.to_be_bytes());
    n[16] = is_last as u8;
    n
}

fn aad(file_id: &[u8; 16], index: u64, is_last: bool) -> [u8; 25] {
    let mut a = [0u8; 25];
    a[..16].copy_from_slice(file_id);
    a[16..24].copy_from_slice(&index.to_be_bytes());
    a[24] = is_last as u8;
    a
}

fn check_len(index: u64, len: usize, is_last: bool) -> Result<()> {
    if !is_last && len != CHUNK_SIZE {
        return Err(CryptoError::InvalidChunk("un bloc non final doit être complet"));
    }
    if len > CHUNK_SIZE {
        return Err(CryptoError::InvalidChunk("bloc trop grand"));
    }
    if is_last && len == 0 && index != 0 {
        return Err(CryptoError::InvalidChunk("bloc final vide"));
    }
    Ok(())
}

/// Chiffre les blocs d'un fichier.
pub struct FileEncryptor {
    key: Secret<32>,
    file_id: [u8; 16],
}

impl FileEncryptor {
    /// `file_id` : identifiant aléatoire du fichier ([`crate::random_id`]).
    pub fn new(key: &FileKey, file_id: [u8; 16]) -> Self {
        FileEncryptor { key: kdf32("file/key", key.expose(), &[&file_id]), file_id }
    }

    /// Scelle le bloc numéro `index` (à partir de 0). Tous les blocs sauf le
    /// dernier font exactement [`CHUNK_SIZE`] octets ; `is_last` marque la fin.
    /// Sortie : `data.len() + 16` octets. Déterministe (reprise sans risque).
    pub fn seal_chunk(&self, index: u64, data: &[u8], is_last: bool) -> Result<Vec<u8>> {
        check_len(index, data.len(), is_last)?;
        Ok(xseal(self.key.expose(), &nonce(index, is_last), &aad(&self.file_id, index, is_last), data))
    }
}

/// Déchiffre les blocs d'un fichier, dans n'importe quel ordre.
pub struct FileDecryptor {
    key: Secret<32>,
    file_id: [u8; 16],
}

impl FileDecryptor {
    /// Miroir de [`FileEncryptor::new`].
    pub fn new(key: &FileKey, file_id: [u8; 16]) -> Self {
        FileDecryptor { key: kdf32("file/key", key.expose(), &[&file_id]), file_id }
    }

    /// Ouvre le bloc `index`. `is_last` doit être vrai pour le dernier bloc
    /// attendu et seulement pour lui : un fichier tronqué (dernier bloc
    /// manquant) ou rallongé ne s'ouvre pas.
    pub fn open_chunk(&self, index: u64, sealed: &[u8], is_last: bool) -> Result<Vec<u8>> {
        if sealed.len() < TAG_LEN {
            return Err(CryptoError::InvalidChunk("bloc trop court"));
        }
        check_len(index, sealed.len() - TAG_LEN, is_last)?;
        xopen(self.key.expose(), &nonce(index, is_last), &aad(&self.file_id, index, is_last), sealed)
    }
}
