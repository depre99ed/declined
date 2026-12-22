//! Dérivation et MAC génériques pour le reste du projet (HKDF-SHA-512).
//!
//! Toujours passer une étiquette propre à l'usage : deux usages différents
//! d'un même secret donnent ainsi des clés sans rapport.

use crate::prim;

/// Dérive 32 octets de `ikm` pour l'usage `label`.
///
/// `ikm` doit déjà être un secret à forte entropie (clé, jeton aléatoire) :
/// ce n'est PAS une fonction pour mots de passe (voir [`crate::vault`]).
pub fn derive(label: &str, ikm: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    prim::kdf(&format!("ext/derive/{label}"), &[], &[ikm], &mut out);
    out
}

/// MAC de 256 bits de `msg` sous `key`, pour l'usage `label` (preuve
/// d'invitation, preuve d'accès à un fichier…). Comparer avec [`crate::ct_eq`].
pub fn mac(key: &[u8; 32], label: &str, msg: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    prim::kdf(&format!("ext/mac/{label}"), key, &[msg], &mut out);
    out
}
