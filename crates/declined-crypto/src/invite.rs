//! Codes d'invitation : `dcl1…` (base32 minuscule + somme de contrôle).
//!
//! Le code ne contient pas les clés (trop grosses : ~4 Ko) mais l'**empreinte**
//! de l'identité, l'adresse réseau, un secret à usage limité et l'échéance. Le
//! paquet de clés récupéré ensuite est vérifié contre l'empreinte
//! ([`Invite::verify_bundle`]), et la demande est authentifiée par le secret
//! ([`Invite::request_proof`]).

use crate::error::{CryptoError, Result};
use crate::identity::{Fingerprint, IdentityPublic, PrekeyBundle};
use crate::prim::{Reader, Writer, ct_eq, hash256, kdf, random_array};
use serde::{Deserialize, Serialize};

const VERSION: u8 = 1;
const PREFIX: &str = "dcl1";
const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
const CHECKSUM_LEN: usize = 4;
/// Nombre maximal de relais dans un code.
pub const MAX_RELAYS: usize = 4;

/// À quoi donne accès l'invitation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InviteTarget {
    /// Demande d'ami.
    Friend,
    /// Rejoindre un serveur (identifiant du serveur).
    Server([u8; 16]),
}

/// Invitation décodée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    /// Empreinte de l'identité qui invite.
    pub fingerprint: Fingerprint,
    /// Identifiant réseau iroh de son appareil.
    pub node_id: [u8; 32],
    /// Adresses de relais (URL), au plus [`MAX_RELAYS`], 255 octets chacune.
    pub relays: Vec<String>,
    /// Secret aléatoire de l'invitation.
    pub secret: [u8; 16],
    /// Échéance en secondes Unix (0 = sans échéance).
    pub expires_at: u64,
    /// Nombre d'utilisations permises (0 = illimité).
    pub max_uses: u16,
    /// Cible.
    pub target: InviteTarget,
}

impl Invite {
    /// Crée une invitation avec un secret neuf.
    pub fn new(
        inviter: &IdentityPublic,
        node_id: [u8; 32],
        relays: Vec<String>,
        expires_at: u64,
        max_uses: u16,
        target: InviteTarget,
    ) -> Self {
        Invite {
            fingerprint: inviter.fingerprint(),
            node_id,
            relays,
            secret: random_array(),
            expires_at,
            max_uses,
            target,
        }
    }

    fn payload(&self) -> Result<Vec<u8>> {
        if self.relays.len() > MAX_RELAYS || self.relays.iter().any(|r| r.len() > 255) {
            return Err(CryptoError::InvalidParams("relais trop nombreux ou trop longs"));
        }
        let mut w = Writer::new();
        w.u8(VERSION);
        match &self.target {
            InviteTarget::Friend => w.u8(0),
            InviteTarget::Server(_) => w.u8(1),
        };
        w.raw(&self.fingerprint.0).raw(&self.node_id).raw(&self.secret).u64(self.expires_at).u16(self.max_uses);
        if let InviteTarget::Server(id) = &self.target {
            w.raw(id);
        }
        w.u8(self.relays.len() as u8);
        for r in &self.relays {
            w.u8(r.len() as u8).raw(r.as_bytes());
        }
        Ok(w.done())
    }

    /// Encode en texte à copier-coller (`dcl1…`, insensible à la casse).
    ///
    /// Panique si les relais dépassent les limites ([`MAX_RELAYS`], 255 octets) :
    /// utiliser [`try_encode`](Self::try_encode) pour des relais saisis à la main.
    pub fn encode(&self) -> String {
        self.try_encode().expect("invitation invalide (relais trop nombreux ou trop longs)")
    }

    /// Comme [`encode`](Self::encode) sans paniquer si les relais dépassent les limites.
    pub fn try_encode(&self) -> Result<String> {
        let mut data = self.payload()?;
        let sum = hash256("invite/checksum", &[&data]);
        data.extend_from_slice(&sum[..CHECKSUM_LEN]);
        Ok(format!("{PREFIX}{}", base32_encode(&data)))
    }

    /// Décode un code collé (espaces, retours à la ligne et tirets ignorés).
    /// Une faute de frappe est détectée par la somme de contrôle.
    pub fn decode(code: &str) -> Result<Self> {
        let clean: String = code
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let body = clean.strip_prefix(PREFIX).ok_or(CryptoError::InvalidInvite)?;
        let data = base32_decode(body).ok_or(CryptoError::InvalidInvite)?;
        if data.len() < CHECKSUM_LEN + 2 {
            return Err(CryptoError::InvalidInvite);
        }
        let (payload, sum) = data.split_at(data.len() - CHECKSUM_LEN);
        if !ct_eq(&hash256("invite/checksum", &[payload])[..CHECKSUM_LEN], sum) {
            return Err(CryptoError::InvalidInvite);
        }
        Self::parse(payload).map_err(|e| match e {
            CryptoError::UnsupportedVersion(v) => CryptoError::UnsupportedVersion(v),
            _ => CryptoError::InvalidInvite,
        })
    }

    fn parse(payload: &[u8]) -> Result<Self> {
        let mut r = Reader::new(payload);
        let v = r.u8()?;
        if v != VERSION {
            return Err(CryptoError::UnsupportedVersion(v));
        }
        let kind = r.u8()?;
        let fingerprint = Fingerprint(r.array()?);
        let node_id = r.array()?;
        let secret = r.array()?;
        let expires_at = r.u64()?;
        let max_uses = r.u16()?;
        let target = match kind {
            0 => InviteTarget::Friend,
            1 => InviteTarget::Server(r.array()?),
            _ => return Err(CryptoError::InvalidInvite),
        };
        let n = r.u8()? as usize;
        if n > MAX_RELAYS {
            return Err(CryptoError::InvalidInvite);
        }
        let mut relays = Vec::with_capacity(n);
        for _ in 0..n {
            let len = r.u8()? as usize;
            let s = core::str::from_utf8(r.take(len)?).map_err(|_| CryptoError::InvalidInvite)?;
            relays.push(s.to_owned());
        }
        r.finish()?;
        Ok(Invite { fingerprint, node_id, relays, secret, expires_at, max_uses, target })
    }

    /// Vrai si l'invitation est échue à l'instant `now`.
    pub fn is_expired(&self, now: u64) -> bool {
        self.expires_at != 0 && now >= self.expires_at
    }

    /// Vérifie que le paquet de clés récupéré appartient bien à l'identité et
    /// à l'appareil annoncés par le code.
    pub fn verify_bundle(&self, bundle: &PrekeyBundle) -> Result<()> {
        bundle.verify()?;
        if bundle.identity.fingerprint() != self.fingerprint || bundle.cert.node_id != self.node_id {
            return Err(CryptoError::FingerprintMismatch);
        }
        Ok(())
    }

    /// Identifiant public de l'invitation (pour compter les utilisations ou la
    /// révoquer sans manipuler le secret).
    pub fn id(&self) -> [u8; 16] {
        hash256("invite/id", &[&self.secret, &self.fingerprint.0])[..16].try_into().expect("16")
    }

    /// Preuve à joindre à la demande : montre que `requester` possède le code,
    /// sans pouvoir être recopiée par une autre identité.
    pub fn request_proof(&self, requester: &IdentityPublic) -> [u8; 32] {
        let mut out = [0u8; 32];
        kdf(
            "invite/proof",
            &self.secret,
            &[&self.fingerprint.0, &requester.fingerprint().0, &self.payload_digest()],
            &mut out,
        );
        out
    }

    /// Côté invitant : vérifie la preuve reçue de `requester`.
    pub fn verify_request(&self, requester: &IdentityPublic, proof: &[u8]) -> Result<()> {
        if ct_eq(&self.request_proof(requester), proof) { Ok(()) } else { Err(CryptoError::InvalidInvite) }
    }

    fn payload_digest(&self) -> [u8; 32] {
        hash256("invite/payload", &[&self.payload().unwrap_or_default()])
    }
}

pub(crate) fn base32_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(5) * 8);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &b in data {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub(crate) fn base32_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 5 / 8);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = ALPHABET.iter().position(|&a| a == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
        acc &= (1 << bits) - 1;
    }
    // Les bits de remplissage doivent être nuls et tenir sur moins d'un symbole.
    if bits >= 5 || acc != 0 {
        return None;
    }
    Some(out)
}
