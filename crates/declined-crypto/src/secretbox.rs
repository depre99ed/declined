//! Boîte scellée symétrique générique (XChaCha20-Poly1305, nonce aléatoire).
//!
//! Sert par exemple à envelopper ce qui est déposé dans la boîte aux lettres
//! avec une clé dérivée du jeton de dépôt d'un contact : le relais, qui ne
//! connaît que l'empreinte du jeton, ne lit ni le contenu ni l'expéditeur.

use crate::error::Result;
use crate::prim::{kdf32, xopen_random, xseal_random};

/// Surcoût d'une boîte : nonce (24) + étiquette (16).
pub const OVERHEAD: usize = 40;

/// Scelle `plaintext`. La clé réellement utilisée est dérivée de `key` et de
/// `label` ; `ad` est authentifié sans être chiffré ni transmis.
/// Sortie : `nonce (24) ‖ chiffré ‖ étiquette (16)`.
pub fn seal(key: &[u8; 32], label: &str, ad: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let k = kdf32(&format!("ext/secretbox/{label}"), key, &[]);
    xseal_random(k.expose(), ad, plaintext)
}

/// Ouvre une boîte scellée par [`seal`] (mêmes `key`, `label` et `ad`).
pub fn open(key: &[u8; 32], label: &str, ad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    let k = kdf32(&format!("ext/secretbox/{label}"), key, &[]);
    xopen_random(k.expose(), ad, sealed)
}
