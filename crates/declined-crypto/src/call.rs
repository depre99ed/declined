//! Appels : chiffrement de chaque trame audio/vidéo (façon SFrame).
//!
//! ```text
//! trame = id de clé (1) ‖ émetteur (4, LE) ‖ compteur (6, LE) ‖ ChaCha20-Poly1305(trame claire)
//! ```
//! Surcoût : 27 octets par trame. Clé par émetteur dérivée de la clé d'appel,
//! nonce = émetteur ‖ compteur (jamais réutilisé), fenêtre anti-rejeu de 1024
//! trames par émetteur.
//!
//! **Règles pour l'appelant** : un `sender_index` unique par participant ;
//! nouvelle [`CallKey`] à chaque arrivée ([`CallKey::advance`]) et à chaque
//! départ ([`CallKey::generate`], distribuée aux restants par les sessions) ;
//! un seul [`FrameCrypter`] par (clé, émetteur) — un participant qui relance
//! l'appli « repart » et « revient », donc reçoit une nouvelle clé.

use crate::error::{CryptoError, Result};
use crate::prim::{FrameCipher, Secret, kdf32, random_array};
use serde::{Deserialize, Serialize};

/// Taille de l'en-tête d'une trame.
pub const FRAME_HEADER_LEN: usize = 11;
/// Surcoût total par trame (en-tête + étiquette).
pub const FRAME_OVERHEAD: usize = FRAME_HEADER_LEN + 16;
const WINDOW_BITS: u64 = 1024;
const MAX_COUNTER: u64 = (1 << 48) - 1;
const MAX_SENDERS: usize = 64;

/// Secret d'un appel pour une « génération » (composition donnée des participants).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallKey {
    generation: u32,
    secret: Secret<32>,
}

impl CallKey {
    /// Clé aléatoire (début d'appel, ou après le DÉPART d'un participant :
    /// celui qui part ne doit pas pouvoir la calculer).
    pub fn generate(generation: u32) -> Self {
        CallKey { generation, secret: Secret::random() }
    }

    /// Dérive la clé d'appel d'un secret déjà partagé (p. ex. un secret tiré
    /// au hasard et envoyé dans le salon ou la conversation) et de
    /// l'identifiant de l'appel.
    pub fn derive(shared_secret: &[u8], call_id: &[u8; 16], generation: u32) -> Self {
        CallKey {
            generation,
            secret: kdf32("call/key", shared_secret, &[call_id, &generation.to_le_bytes()]),
        }
    }

    /// Clé suivante après l'ARRIVÉE d'un participant : sens unique, le nouveau
    /// venu (qui reçoit la clé suivante) ne peut pas lire les trames d'avant.
    pub fn advance(&self) -> Self {
        let generation = self.generation.wrapping_add(1);
        CallKey {
            generation,
            secret: kdf32("call/advance", self.secret.expose(), &[&generation.to_le_bytes()]),
        }
    }

    /// Numéro de génération.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Identifiant de clé placé dans chaque trame (génération modulo 256).
    pub fn key_id(&self) -> u8 {
        self.generation as u8
    }
}

struct RecvState {
    sender: u32,
    cipher: FrameCipher,
    highest: u64,
    window: [u64; (WINDOW_BITS / 64) as usize],
}

impl RecvState {
    /// Vrai si `counter` est acceptable (ni trop vieux, ni déjà vu).
    fn check(&self, counter: u64) -> bool {
        if counter > self.highest {
            return true;
        }
        let back = self.highest - counter;
        back < WINDOW_BITS && self.window[(back / 64) as usize] & (1 << (back % 64)) == 0
    }

    fn mark(&mut self, counter: u64) {
        if counter > self.highest {
            let shift = counter - self.highest;
            if shift >= WINDOW_BITS {
                self.window = [0; (WINDOW_BITS / 64) as usize];
            } else {
                let words = (shift / 64) as usize;
                let bits = (shift % 64) as u32;
                let len = self.window.len();
                for i in (0..len).rev() {
                    let mut v = if i >= words { self.window[i - words] << bits } else { 0 };
                    if bits > 0 && i > words {
                        v |= self.window[i - words - 1] >> (64 - bits);
                    }
                    self.window[i] = v;
                }
            }
            self.highest = counter;
            self.window[0] |= 1;
        } else {
            let back = self.highest - counter;
            self.window[(back / 64) as usize] |= 1 << (back % 64);
        }
    }
}

/// Chiffre mes trames et déchiffre celles des autres pour UNE clé d'appel.
pub struct FrameCrypter {
    key_id: u8,
    generation: u32,
    secret: Secret<32>,
    sender_index: u32,
    cipher: FrameCipher,
    counter: u64,
    recv: Vec<RecvState>,
}

fn sender_cipher(secret: &Secret<32>, generation: u32, sender: u32) -> FrameCipher {
    let k = kdf32("call/sender", secret.expose(), &[&generation.to_le_bytes(), &sender.to_le_bytes()]);
    FrameCipher::new(k.expose())
}

fn nonce(sender: u32, counter: u64) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[..4].copy_from_slice(&sender.to_le_bytes());
    n[4..].copy_from_slice(&counter.to_le_bytes());
    n
}

impl FrameCrypter {
    /// `sender_index` : mon numéro dans l'appel, unique parmi les participants.
    pub fn new(key: &CallKey, sender_index: u32) -> Self {
        // Départ du compteur aléatoire (40 bits) : filet de sécurité si deux
        // instances étaient créées par erreur pour la même clé et le même numéro.
        let r: [u8; 8] = random_array();
        let counter = u64::from_le_bytes(r) & ((1 << 40) - 1);
        FrameCrypter {
            key_id: key.key_id(),
            generation: key.generation,
            secret: key.secret.clone(),
            sender_index,
            cipher: sender_cipher(&key.secret, key.generation, sender_index),
            counter,
            recv: Vec::new(),
        }
    }

    /// Identifiant de clé de ce chiffreur (premier octet des trames).
    pub fn key_id(&self) -> u8 {
        self.key_id
    }

    /// Chiffre une trame.
    pub fn encrypt_frame(&mut self, frame: &[u8]) -> Result<Vec<u8>> {
        if self.counter >= MAX_COUNTER {
            return Err(CryptoError::CounterExhausted);
        }
        let c = self.counter;
        self.counter += 1;
        let mut out = Vec::with_capacity(frame.len() + FRAME_OVERHEAD);
        out.push(self.key_id);
        out.extend_from_slice(&self.sender_index.to_le_bytes());
        out.extend_from_slice(&c.to_le_bytes()[..6]);
        let ct = self.cipher.seal(&nonce(self.sender_index, c), &out, frame);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    /// Déchiffre une trame : renvoie `(numéro de l'émetteur, trame claire)`.
    /// Refuse les rejeux, les trames trop anciennes et mes propres trames.
    pub fn decrypt_frame(&mut self, data: &[u8]) -> Result<(u32, Vec<u8>)> {
        if data.len() < FRAME_OVERHEAD {
            return Err(CryptoError::Malformed("trame trop courte"));
        }
        let (header, ct) = data.split_at(FRAME_HEADER_LEN);
        if header[0] != self.key_id {
            return Err(CryptoError::WrongEpoch);
        }
        let sender = u32::from_le_bytes(header[1..5].try_into().expect("4"));
        let mut cb = [0u8; 8];
        cb[..6].copy_from_slice(&header[5..11]);
        let counter = u64::from_le_bytes(cb);
        if sender == self.sender_index {
            return Err(CryptoError::Replay);
        }
        let n = nonce(sender, counter);
        if let Some(st) = self.recv.iter_mut().find(|s| s.sender == sender) {
            if !st.check(counter) {
                return Err(CryptoError::Replay);
            }
            let pt = st.cipher.open(&n, header, ct)?;
            st.mark(counter);
            return Ok((sender, pt));
        }
        // Émetteur encore inconnu : on ne garde son état qu'après une trame valide.
        let cipher = sender_cipher(&self.secret, self.generation, sender);
        let pt = cipher.open(&n, header, ct)?;
        if self.recv.len() >= MAX_SENDERS {
            return Err(CryptoError::InvalidParams("trop d'émetteurs dans l'appel"));
        }
        let mut st = RecvState { sender, cipher, highest: counter, window: [0; (WINDOW_BITS / 64) as usize] };
        st.window[0] = 1;
        self.recv.push(st);
        Ok((sender, pt))
    }
}
