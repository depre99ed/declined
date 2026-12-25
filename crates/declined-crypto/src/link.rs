//! Ajout d'un appareil : du QR code au canal chiffré entre l'appareil principal et le nouveau.
//!
//! Rien de neuf ici, seulement un assemblage : l'appareil principal se fabrique une identité et un
//! appareil **jetables**, dont l'empreinte est dans le QR code ; le nouvel appareil ouvre vers eux une
//! [`Session`] ordinaire (X25519 + ML-KEM-1024, signatures hybrides). Le secret du QR code entre dans
//! les données associées de chaque message : sans lui, rien ne s'ouvre, dans aucun sens.
//!
//! Ce que ça prouve :
//! * au nouvel appareil, qu'il parle bien à l'écran qu'il a lu (l'empreinte est celle du QR code) ;
//! * à l'appareil principal, que l'autre a vu le QR code, et **rien de plus** : une photo suffit. D'où
//!   les trois mots, que la personne compare avant que quoi que ce soit parte.

use crate::error::{CryptoError, Result};
use crate::identity::{DeviceKeyPair, Fingerprint, IdentityKeyPair, PrekeyBundle};
use crate::invite::{MAX_RELAYS, base32_decode, base32_encode};
use crate::prim::{Reader, Secret, Writer, ct_eq, hash256, kdf32};
use crate::session::Session;
use crate::words::link_words;

const VERSION: u8 = 1;
const PREFIX: &str = "dcla";
const CHECKSUM_LEN: usize = 4;

/// Contenu du QR code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkCode {
    /// Empreinte de l'identité jetable (elle signe la clé KEM éphémère).
    pub fingerprint: Fingerprint,
    /// Appareil réseau éphémère à joindre.
    pub node_id: [u8; 32],
    /// Où le joindre : relais, et adresses du réseau de la maison (`direct:…`).
    pub addresses: Vec<String>,
    /// Échéance (secondes Unix, horloge de l'appareil principal : lui seul en juge).
    pub expires_at: u64,
    secret: Secret<32>,
}

impl LinkCode {
    fn payload(&self) -> Result<Vec<u8>> {
        if self.addresses.len() > MAX_RELAYS || self.addresses.iter().any(|r| r.len() > 255) {
            return Err(CryptoError::InvalidParams("adresses trop nombreuses ou trop longues"));
        }
        let mut w = Writer::new();
        w.u8(VERSION).raw(&self.fingerprint.0).raw(&self.node_id).raw(self.secret.expose()).u64(self.expires_at).u8(self.addresses.len() as u8);
        for r in &self.addresses {
            w.u8(r.len() as u8).raw(r.as_bytes());
        }
        Ok(w.done())
    }

    /// Texte du QR code, en majuscules : le mode alphanumérique le rend moins dense.
    pub fn encode(&self) -> Result<String> {
        let mut data = self.payload()?;
        let sum = hash256("link/checksum", &[&data]);
        data.extend_from_slice(&sum[..CHECKSUM_LEN]);
        Ok(format!("{PREFIX}{}", base32_encode(&data)).to_ascii_uppercase())
    }

    /// Relit un QR code, ou le même texte collé à la main (espaces, tirets et casse ignorés).
    pub fn decode(code: &str) -> Result<Self> {
        // Le plus long code possible fait moins de 2 Kio.
        if code.len() > 4096 {
            return Err(CryptoError::InvalidInvite);
        }
        let clean: String = code.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| c.to_ascii_lowercase()).collect();
        let data = clean.strip_prefix(PREFIX).and_then(base32_decode).ok_or(CryptoError::InvalidInvite)?;
        let (payload, sum) = data.split_at_checked(data.len().saturating_sub(CHECKSUM_LEN)).ok_or(CryptoError::InvalidInvite)?;
        if !ct_eq(&hash256("link/checksum", &[payload])[..CHECKSUM_LEN], sum) {
            return Err(CryptoError::InvalidInvite);
        }
        let mut r = Reader::new(payload);
        let v = r.u8()?;
        if v != VERSION {
            return Err(CryptoError::UnsupportedVersion(v));
        }
        let (fingerprint, node_id, secret, expires_at, n) = (Fingerprint(r.array()?), r.array()?, Secret::from_slice(r.take(32)?)?, r.u64()?, r.u8()? as usize);
        if n > MAX_RELAYS {
            return Err(CryptoError::InvalidInvite);
        }
        let mut addresses = Vec::with_capacity(n);
        for _ in 0..n {
            let len = r.u8()? as usize;
            addresses.push(core::str::from_utf8(r.take(len)?).map_err(|_| CryptoError::InvalidInvite)?.to_owned());
        }
        r.finish()?;
        Ok(LinkCode { fingerprint, node_id, addresses, expires_at, secret })
    }

    /// Données associées de tous les messages : le secret, et tout ce que dit le code.
    fn ad(&self) -> Result<[u8; 32]> {
        Ok(*kdf32("link/ad", self.secret.expose(), &[&self.payload()?]).expose())
    }

    fn words(&self, guest: &Fingerprint, s: &Session) -> [&'static str; 3] {
        link_words(&[self.secret.expose(), &self.fingerprint.0, &guest.0, &s.handshake_id()])
    }

    /// Côté nouvel appareil : ouvre le canal vers l'appareil dont on a reçu `bundle`, et rend le
    /// premier message (`hello` chiffré).
    pub fn connect(&self, bundle: &PrekeyBundle, hello: &[u8]) -> Result<(Link, Vec<u8>)> {
        bundle.verify()?;
        if bundle.identity.fingerprint() != self.fingerprint || bundle.cert.node_id != self.node_id {
            return Err(CryptoError::FingerprintMismatch);
        }
        let me = IdentityKeyPair::generate();
        let (dev, _) = DeviceKeyPair::generate(&me, Secret::<32>::random().expose());
        let mut session = Session::initiate(&me, &dev, bundle)?;
        let ad = self.ad()?;
        let first = session.encrypt(hello, &ad)?;
        let words = self.words(&me.fingerprint(), &session);
        Ok((Link { session, ad, words }, first))
    }
}

/// Côté appareil principal : ce qu'il faut pour répondre à UN nouvel appareil.
pub struct LinkHost {
    identity: IdentityKeyPair,
    device: DeviceKeyPair,
    code: LinkCode,
    used: bool,
}

impl LinkHost {
    /// Prépare un QR code. `node_secret` : clé réseau éphémère, propre à cet ajout.
    pub fn new(node_secret: &[u8; 32], addresses: Vec<String>, expires_at: u64) -> Result<Self> {
        let identity = IdentityKeyPair::generate();
        let (device, cert) = DeviceKeyPair::generate(&identity, node_secret);
        let code = LinkCode { fingerprint: identity.fingerprint(), node_id: cert.node_id, addresses, expires_at, secret: Secret::random() };
        code.encode()?;
        Ok(LinkHost { identity, device, code, used: false })
    }

    /// Le QR code à montrer.
    pub fn code(&self) -> &LinkCode {
        &self.code
    }

    /// Clés publiques jetables : le QR code n'en contient que l'empreinte.
    pub fn bundle(&self) -> PrekeyBundle {
        self.device.prekey_bundle(&self.identity)
    }

    /// Premier message d'un appareil qui a lu le QR code. Un seul est accepté, avant l'échéance ; un
    /// message fait sans le secret ne consomme rien.
    pub fn accept(&mut self, first: &[u8], now: u64) -> Result<(Link, Vec<u8>)> {
        if now >= self.code.expires_at {
            return Err(CryptoError::Expired);
        }
        if self.used {
            return Err(CryptoError::Replay);
        }
        let ad = self.code.ad()?;
        let (session, hello) = Session::respond_with_ad(&self.identity, &self.device, first, &ad)?;
        self.used = true;
        let words = self.code.words(&session.peer_identity().fingerprint(), &session);
        Ok((Link { session, ad, words }, hello))
    }
}

/// Canal ouvert entre les deux appareils, le temps de l'ajout.
pub struct Link {
    session: Session,
    ad: [u8; 32],
    words: [&'static str; 3],
}

impl Link {
    /// Les trois mots, les mêmes des deux côtés si personne ne s'est glissé entre les deux.
    pub fn words(&self) -> [&'static str; 3] {
        self.words
    }
    /// Chiffre un message pour l'autre.
    pub fn seal(&mut self, body: &[u8]) -> Result<Vec<u8>> {
        self.session.encrypt(body, &self.ad)
    }
    /// Déchiffre un message de l'autre.
    pub fn open(&mut self, message: &[u8]) -> Result<Vec<u8>> {
        self.session.decrypt(message, &self.ad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> LinkHost {
        LinkHost::new(&[9u8; 32], vec!["https://relais.exemple/#00ff".into(), "direct:192.168.1.20:4000".into()], 1_000).unwrap()
    }

    #[test]
    fn both_screens_show_the_same_words() {
        let mut pc = host();
        let code = LinkCode::decode(&pc.code().encode().unwrap()).unwrap();
        assert_eq!(&code, pc.code());
        let (mut phone, first) = code.connect(&pc.bundle(), b"Pixel").unwrap();
        let (mut link, hello) = pc.accept(&first, 999).unwrap();
        assert_eq!(hello, b"Pixel");
        assert_eq!(link.words(), phone.words());
        let m = link.seal(b"cle").unwrap();
        assert_eq!(phone.open(&m).unwrap(), b"cle");
        assert!(phone.open(&m).is_err(), "rejeu");
        let m = phone.seal(b"merci").unwrap();
        assert_eq!(link.open(&m).unwrap(), b"merci");
    }

    #[test]
    fn once_in_time_and_only_with_the_secret() {
        let mut pc = host();
        let code = pc.code().clone();
        // Sans le secret (code recopié avec un autre secret) : refusé, et le code sert encore.
        let guess = LinkCode { secret: Secret::random(), ..code.clone() };
        let (_, bad) = guess.connect(&pc.bundle(), b"x").unwrap();
        assert!(pc.accept(&bad, 1).is_err());
        // Un seul octet du code changé (une adresse) : refusé aussi.
        let moved = LinkCode { addresses: vec!["direct:10.0.0.1:1".into()], ..code.clone() };
        let (_, bad) = moved.connect(&pc.bundle(), b"x").unwrap();
        assert!(pc.accept(&bad, 1).is_err());
        let (_, late) = code.connect(&pc.bundle(), b"x").unwrap();
        assert_eq!(pc.accept(&late, 1_000).err(), Some(CryptoError::Expired));
        let (a, first) = code.connect(&pc.bundle(), b"x").unwrap();
        let (pc_side, _) = pc.accept(&first, 1).unwrap();
        // Le même message rejoué, ou un second appareil avec le même QR code photographié.
        assert_eq!(pc.accept(&first, 1).err(), Some(CryptoError::Replay));
        let (b, second) = code.connect(&pc.bundle(), b"x").unwrap();
        assert_eq!(pc.accept(&second, 1).err(), Some(CryptoError::Replay));
        assert_eq!(a.words(), pc_side.words());
        assert_ne!(b.words(), pc_side.words(), "le second appareil ne montre pas les mots du premier");
    }

    /// Quelqu'un qui a photographié le QR code répond à la place du PC : ses clés ne sont pas celles du code.
    #[test]
    fn nobody_answers_in_place_of_the_screen() {
        let pc = host();
        let fake = LinkHost::new(&[9u8; 32], pc.code().addresses.clone(), 1_000).unwrap();
        assert_eq!(pc.code().connect(&fake.bundle(), b"x").err(), Some(CryptoError::FingerprintMismatch));
    }

    #[test]
    fn a_mistyped_or_hostile_code_is_refused() {
        let text = host().code().encode().unwrap();
        for i in (0..text.len()).step_by(7) {
            let mut b = text.clone().into_bytes();
            b[i] = if b[i] == b'A' { b'B' } else { b'A' };
            assert!(LinkCode::decode(&String::from_utf8(b).unwrap()).is_err(), "{i}");
        }
        for s in ["", "dcla", "DCLA7", "dcl1abc", &"a".repeat(5000), "DCLAé"] {
            assert!(LinkCode::decode(s).is_err());
        }
        let spaced: String = text.to_lowercase().chars().flat_map(|c| [c, ' ']).collect();
        assert_eq!(LinkCode::decode(&spaced).unwrap(), host_code(&text));
    }

    fn host_code(text: &str) -> LinkCode {
        LinkCode::decode(text).unwrap()
    }
}
