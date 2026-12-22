//! Ordre d'effacement scellé vers la clé DURABLE d'un appareil.
//!
//! Les ordres du mot de passe de contrainte sont préparés d'avance et peuvent attendre des mois. Une
//! session passe par une pré-clé, effacée au bout de quelques semaines : l'ordre serait devenu illisible.
//! Le contenu n'a rien de secret (un ordre signé) ; il est quand même chiffré (KEM hybride).

use crate::error::{CryptoError, Result};
use crate::identity::{DeviceCert, DeviceKeyPair};
use crate::kem::KEM_CT_LEN;
use crate::prim::{pad, unpad, xopen_random, xseal_random};

const VERSION: u8 = 1;
/// Après 1 (poignée de main) et 2 (message) des sessions.
const T_ORDER: u8 = 3;
const AD: &[u8] = b"ordre";

/// Scelle `body` pour l'appareil que décrit `cert` (déjà vérifié).
pub fn seal(cert: &DeviceCert, body: &[u8]) -> Result<Vec<u8>> {
    let (ct, ss) = cert.kem.encapsulate(b"order")?;
    let mut out = vec![VERSION, T_ORDER];
    out.extend_from_slice(&ct);
    out.extend_from_slice(&xseal_random(ss.expose(), AD, &pad(body)));
    Ok(out)
}

/// Est-ce un ordre scellé (et non un message de session) ?
pub fn is_order(message: &[u8]) -> bool {
    message.starts_with(&[VERSION, T_ORDER])
}

/// Ne dit PAS qui l'a scellé : vérifier la signature de l'ordre lui-même.
pub fn open(device: &DeviceKeyPair, message: &[u8]) -> Result<Vec<u8>> {
    if !is_order(message) || message.len() < 2 + KEM_CT_LEN {
        return Err(CryptoError::Malformed("ordre"));
    }
    let (ct, sealed) = message[2..].split_at(KEM_CT_LEN);
    unpad(xopen_random(device.kem().decapsulate(ct, b"order")?.expose(), AD, sealed)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::IdentityKeyPair;

    #[test]
    fn readable_after_many_prekey_rotations_and_only_by_its_device() {
        let id = IdentityKeyPair::generate();
        let (mut dev, cert) = DeviceKeyPair::generate(&id, &[7u8; 32]);
        let (other, _) = DeviceKeyPair::generate(&id, &[8u8; 32]);
        let m = seal(&cert, b"efface").unwrap();
        for _ in 0..50 {
            dev.rotate_prekey();
        }
        assert_eq!(open(&dev, &m).unwrap(), b"efface");
        assert!(open(&other, &m).is_err());
        let mut bad = m.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(&dev, &bad).is_err());
        assert!(open(&dev, &m[..100]).is_err());
    }
}
