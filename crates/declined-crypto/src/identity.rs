//! Identité, appareils, pré-clés.
//!
//! * **Identité** : paire de signature hybride long terme (Ed25519 + ML-DSA-87).
//! * **Appareil** : identifiant réseau iroh (`node_id`, clé publique Ed25519 de
//!   32 octets) + clé KEM hybride d'appareil + pré-clés KEM signées. L'identité
//!   certifie l'appareil ([`DeviceCert`]).
//! * **Racine** ([`RootKeyPair`]) : seconde paire de signature, gardée par
//!   l'appareil principal. Elle ne signe que la liste des appareils
//!   ([`DeviceList`]) : posséder la clé d'identité ne suffit pas pour en ajouter un.

use crate::error::{CryptoError, Result};
use crate::kem::{KEM_PK_LEN, KemPublic, KemSecret};
use crate::prim::{Reader, Secret, Writer, hash256};
use crate::sig::{HYBRID_PK_LEN, HYBRID_SIG_LEN, HybridSignature, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

const VERSION: u8 = 1;
/// Nombre d'anciennes pré-clés gardées après une rotation.
pub const OLD_PREKEYS_KEPT: usize = 2;

/// Empreinte d'identité : SHA3-256 des deux clés publiques (32 octets).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Fingerprint(pub [u8; 32]);

impl Fingerprint {
    /// Les 32 octets.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
    /// Empreinte complète en hexadécimal (64 caractères).
    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Affichage court : 8 premiers octets, `xxxx-xxxx-xxxx-xxxx`. Pratique pour
/// l'interface, **insuffisant pour une vérification** (utiliser les mots).
impl core::fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for (i, pair) in self.0[..8].chunks(2).enumerate() {
            if i > 0 {
                write!(f, "-")?;
            }
            write!(f, "{:02x}{:02x}", pair[0], pair[1])?;
        }
        Ok(())
    }
}

impl core::fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Fingerprint({self})")
    }
}

/// Clé publique d'identité (Ed25519 + ML-DSA-87, 2624 octets encodée).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct IdentityPublic(pub(crate) VerifyingKey);

/// Paire de clés d'identité. À ne générer qu'UNE fois par personne.
#[derive(Clone, Serialize, Deserialize)]
pub struct IdentityKeyPair(SigningKey);

impl core::fmt::Debug for IdentityKeyPair {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "IdentityKeyPair({})", self.public().fingerprint())
    }
}

impl IdentityKeyPair {
    /// Génère une nouvelle identité.
    pub fn generate() -> Self {
        IdentityKeyPair(SigningKey::generate())
    }

    /// Clé publique.
    pub fn public(&self) -> IdentityPublic {
        IdentityPublic(self.0.public().clone())
    }

    /// Empreinte de cette identité.
    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint(self.0.public().fingerprint())
    }

    /// Signe des données applicatives (profil, message d'administration…).
    ///
    /// Le contexte interne `app` empêche qu'une telle signature soit prise pour
    /// un certificat, un bail ou un ordre d'effacement.
    pub fn sign(&self, msg: &[u8]) -> HybridSignature {
        self.0.sign("app", msg)
    }

    /// Comme [`sign`](Self::sign), avec une étiquette d'usage propre à l'appelant
    /// (recommandé : une étiquette par type d'objet signé).
    pub fn sign_with_context(&self, context: &str, msg: &[u8]) -> HybridSignature {
        self.0.sign(&app_ctx(context), msg)
    }

    pub(crate) fn sign_ctx(&self, ctx: &str, msg: &[u8]) -> HybridSignature {
        self.0.sign(ctx, msg)
    }

    /// Graines secrètes (64 octets) pour le fichier de secours.
    pub fn to_secret_bytes(&self) -> Secret<64> {
        self.0.to_secret_bytes()
    }

    /// Reconstruit l'identité à partir de ses graines.
    pub fn from_secret_bytes(b: &[u8]) -> Result<Self> {
        Ok(IdentityKeyPair(SigningKey::from_secret_bytes(b)?))
    }
}

fn app_ctx(context: &str) -> String {
    format!("app/{context}")
}

impl IdentityPublic {
    /// Vérifie une signature produite par [`IdentityKeyPair::sign`].
    pub fn verify(&self, msg: &[u8], sig: &HybridSignature) -> Result<()> {
        self.0.verify("app", msg, sig)
    }

    /// Vérifie une signature produite par [`IdentityKeyPair::sign_with_context`].
    pub fn verify_with_context(&self, context: &str, msg: &[u8], sig: &HybridSignature) -> Result<()> {
        self.0.verify(&app_ctx(context), msg, sig)
    }

    pub(crate) fn verify_ctx(&self, ctx: &str, msg: &[u8], sig: &HybridSignature) -> Result<()> {
        self.0.verify(ctx, msg, sig)
    }

    /// Empreinte (32 octets).
    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint(self.0.fingerprint())
    }

    /// Encodage : `Ed25519 (32) ‖ ML-DSA-87 (2592)`.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.to_bytes()
    }

    /// Relit une clé publique d'identité.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        Ok(IdentityPublic(VerifyingKey::from_bytes(b)?))
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self> {
        Ok(IdentityPublic(VerifyingKey::read(r)?))
    }
}

// ---------------------------------------------------------------- appareil

/// Certificat d'appareil : l'identité atteste « ce `node_id` iroh et cette clé
/// KEM sont à moi ».
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DeviceCert {
    /// Empreinte de l'identité qui certifie.
    pub identity: Fingerprint,
    /// Identifiant réseau iroh de l'appareil (clé publique Ed25519).
    pub node_id: [u8; 32],
    /// Clé KEM hybride long terme de l'appareil.
    pub kem: KemPublic,
    /// Signature hybride de l'identité.
    pub sig: HybridSignature,
    /// Accord de l'appareil : signature Ed25519 par la clé réseau `node_id` elle-même (deux
    /// moitiés de 32 octets). Sans elle, n'importe qui pourrait certifier l'appareil d'un autre
    /// comme étant le sien et recevoir ce qui lui est destiné.
    pub node_sig: ([u8; 32], [u8; 32]),
}

/// Taille d'un [`DeviceCert`] encodé.
pub const DEVICE_CERT_LEN: usize = 1 + 32 + 32 + KEM_PK_LEN + HYBRID_SIG_LEN + 64;

impl DeviceCert {
    fn signed_part(identity: &Fingerprint, node_id: &[u8; 32], kem: &KemPublic) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION).raw(&identity.0).raw(node_id).raw(&kem.to_bytes());
        w.done()
    }

    fn node_part(identity: &Fingerprint, node_id: &[u8; 32], kem: &KemPublic) -> [u8; 32] {
        crate::prim::hash256("device-cert/node", &[&Self::signed_part(identity, node_id, kem)])
    }

    /// Vérifie que ce certificat a été signé par `identity` ET accepté par l'appareil.
    pub fn verify(&self, identity: &IdentityPublic) -> Result<()> {
        if identity.fingerprint() != self.identity {
            return Err(CryptoError::FingerprintMismatch);
        }
        identity.verify_ctx(
            "device-cert",
            &Self::signed_part(&self.identity, &self.node_id, &self.kem),
            &self.sig,
        )?;
        let mut sig = [0u8; 64];
        sig[..32].copy_from_slice(&self.node_sig.0);
        sig[32..].copy_from_slice(&self.node_sig.1);
        ed25519_dalek::VerifyingKey::from_bytes(&self.node_id)
            .and_then(|k| k.verify_strict(&Self::node_part(&self.identity, &self.node_id, &self.kem), &ed25519_dalek::Signature::from_bytes(&sig)))
            .map_err(|_| CryptoError::InvalidSignature)
    }

    /// Encodage binaire (6420 octets).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = Self::signed_part(&self.identity, &self.node_id, &self.kem);
        v.extend_from_slice(self.sig.as_bytes());
        v.extend_from_slice(&self.node_sig.0);
        v.extend_from_slice(&self.node_sig.1);
        v
    }

    /// Décodage (ne vérifie pas la signature : appeler [`verify`](Self::verify)).
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        let mut r = Reader::new(b);
        let c = Self::read(&mut r)?;
        r.finish()?;
        Ok(c)
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self> {
        let v = r.u8()?;
        if v != VERSION {
            return Err(CryptoError::UnsupportedVersion(v));
        }
        Ok(DeviceCert {
            identity: Fingerprint(r.array()?),
            node_id: r.array()?,
            kem: KemPublic::read(r)?,
            sig: HybridSignature::read(r)?,
            node_sig: (r.array()?, r.array()?),
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Prekey {
    id: u32,
    kem: KemSecret,
}

/// Clés secrètes d'un appareil : clé KEM long terme + pré-clés signées.
#[derive(Clone, Serialize, Deserialize)]
pub struct DeviceKeyPair {
    node_id: [u8; 32],
    kem: KemSecret,
    prekeys: Vec<Prekey>,
    cert: DeviceCert,
}

impl core::fmt::Debug for DeviceKeyPair {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "DeviceKeyPair(node {:02x}{:02x}…)", self.node_id[0], self.node_id[1])
    }
}

impl DeviceKeyPair {
    /// Crée les clés d'un appareil et son certificat signé par l'identité.
    ///
    /// `node_secret` est la clé secrète iroh de l'appareil ; le certificat lie sa clé publique,
    /// `node_id`, à l'identité, avec l'accord des deux. Il lie ce
    /// point réseau à l'identité. (Le réseau doit vérifier de son côté que la
    /// connexion QUIC vient bien de ce `node_id`.)
    pub fn generate(identity: &IdentityKeyPair, node_secret: &[u8; 32]) -> (DeviceKeyPair, DeviceCert) {
        use ed25519_dalek::Signer;
        let node = ed25519_dalek::SigningKey::from_bytes(node_secret);
        let node_id = node.verifying_key().to_bytes();
        let kem = KemSecret::generate();
        let fp = identity.fingerprint();
        let sig = identity.sign_ctx("device-cert", &DeviceCert::signed_part(&fp, &node_id, kem.public()));
        let ns = node.sign(&DeviceCert::node_part(&fp, &node_id, kem.public())).to_bytes();
        let node_sig = (ns[..32].try_into().expect("32"), ns[32..].try_into().expect("32"));
        let cert = DeviceCert { identity: fp, node_id, kem: kem.public().clone(), sig, node_sig };
        let dev = DeviceKeyPair {
            node_id,
            kem,
            prekeys: vec![Prekey { id: 1, kem: KemSecret::generate() }],
            cert: cert.clone(),
        };
        (dev, cert)
    }

    /// Côté nouvel appareil : ses clés, et la demande de certificat à envoyer à l'appareil
    /// principal. Les clés secrètes ne sortent pas d'ici.
    pub fn request(account: &Fingerprint, node_secret: &[u8; 32]) -> (PendingDevice, CertRequest) {
        use ed25519_dalek::Signer;
        let node = ed25519_dalek::SigningKey::from_bytes(node_secret);
        let node_id = node.verifying_key().to_bytes();
        let kem = KemSecret::generate();
        let ns = node.sign(&DeviceCert::node_part(account, &node_id, kem.public())).to_bytes();
        let node_sig = (ns[..32].try_into().expect("32"), ns[32..].try_into().expect("32"));
        let req = CertRequest { node_id, kem: kem.public().clone(), node_sig };
        (PendingDevice { node_id, kem }, req)
    }

    /// Identifiant réseau de cet appareil.
    pub fn node_id(&self) -> &[u8; 32] {
        &self.node_id
    }

    /// Certificat de cet appareil.
    pub fn cert(&self) -> &DeviceCert {
        &self.cert
    }

    /// Paquet de pré-clés à publier (invitation, boîte aux lettres, pair à pair).
    pub fn prekey_bundle(&self, identity: &IdentityKeyPair) -> PrekeyBundle {
        let cur = self.prekeys.last().expect("toujours au moins une pré-clé");
        let identity_pub = identity.public();
        let fp = identity_pub.fingerprint();
        let sig = identity.sign_ctx(
            "prekey",
            &PrekeyBundle::signed_part(&fp, &self.node_id, cur.id, cur.kem.public()),
        );
        PrekeyBundle {
            identity: identity_pub,
            cert: self.cert.clone(),
            prekey_id: cur.id,
            prekey: cur.kem.public().clone(),
            sig,
        }
    }

    /// Remplace la pré-clé courante (à faire régulièrement, p. ex. chaque
    /// semaine). Les [`OLD_PREKEYS_KEPT`] précédentes restent utilisables pour
    /// les premiers messages encore en route, les plus anciennes sont effacées.
    pub fn rotate_prekey(&mut self) {
        let next = self.prekeys.last().map(|p| p.id.wrapping_add(1)).unwrap_or(1);
        self.prekeys.push(Prekey { id: next, kem: KemSecret::generate() });
        let excess = self.prekeys.len().saturating_sub(OLD_PREKEYS_KEPT + 1);
        self.prekeys.drain(..excess);
    }

    /// Identifiant de la pré-clé courante.
    pub fn current_prekey_id(&self) -> u32 {
        self.prekeys.last().map(|p| p.id).unwrap_or(0)
    }

    pub(crate) fn kem(&self) -> &KemSecret {
        &self.kem
    }

    pub(crate) fn prekey(&self, id: u32) -> Option<&KemSecret> {
        self.prekeys.iter().find(|p| p.id == id).map(|p| &p.kem)
    }
}

/// Clés d'un nouvel appareil en attente de leur certificat.
pub struct PendingDevice {
    node_id: [u8; 32],
    kem: KemSecret,
}

impl PendingDevice {
    /// Termine avec le certificat reçu, s'il porte bien sur ces clés-ci et sur cette identité.
    pub fn finish(self, cert: DeviceCert, identity: &IdentityPublic) -> Result<DeviceKeyPair> {
        cert.verify(identity)?;
        if cert.node_id != self.node_id || cert.kem != *self.kem.public() {
            return Err(CryptoError::State("certificat d'un autre appareil"));
        }
        let prekeys = vec![Prekey { id: 1, kem: KemSecret::generate() }];
        Ok(DeviceKeyPair { node_id: self.node_id, kem: self.kem, prekeys, cert })
    }
}

/// Demande de certificat d'un nouvel appareil : ses clés publiques et l'accord de sa clé réseau.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CertRequest {
    /// Identifiant réseau iroh de l'appareil.
    pub node_id: [u8; 32],
    /// Sa clé KEM hybride.
    pub kem: KemPublic,
    /// Voir [`DeviceCert::node_sig`].
    pub node_sig: ([u8; 32], [u8; 32]),
}

impl IdentityKeyPair {
    /// Certifie un nouvel appareil de cette identité, après avoir vérifié l'accord de sa clé réseau.
    pub fn certify(&self, req: &CertRequest) -> Result<DeviceCert> {
        let fp = self.fingerprint();
        let sig = self.sign_ctx("device-cert", &DeviceCert::signed_part(&fp, &req.node_id, &req.kem));
        let cert = DeviceCert { identity: fp, node_id: req.node_id, kem: req.kem.clone(), sig, node_sig: req.node_sig };
        cert.verify(&self.public())?;
        Ok(cert)
    }
}

/// Paquet de pré-clés : tout ce qu'il faut pour écrire à un appareil hors ligne.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PrekeyBundle {
    /// Identité du destinataire.
    pub identity: IdentityPublic,
    /// Certificat de l'appareil visé.
    pub cert: DeviceCert,
    /// Numéro de la pré-clé.
    pub prekey_id: u32,
    /// Pré-clé KEM hybride signée.
    pub prekey: KemPublic,
    /// Signature hybride de l'identité sur la pré-clé.
    pub sig: HybridSignature,
}

/// Taille d'un [`PrekeyBundle`] encodé.
pub const PREKEY_BUNDLE_LEN: usize = 1 + HYBRID_PK_LEN + DEVICE_CERT_LEN + 4 + KEM_PK_LEN + HYBRID_SIG_LEN;

impl PrekeyBundle {
    fn signed_part(fp: &Fingerprint, node_id: &[u8; 32], id: u32, prekey: &KemPublic) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION).raw(&fp.0).raw(node_id).u32(id).raw(&prekey.to_bytes());
        w.done()
    }

    /// Vérifie le certificat d'appareil et la signature de la pré-clé.
    ///
    /// Ne dit PAS que `identity` est la bonne personne : comparer
    /// `identity.fingerprint()` à l'empreinte attendue (invitation, contact).
    pub fn verify(&self) -> Result<()> {
        self.cert.verify(&self.identity)?;
        self.identity.verify_ctx(
            "prekey",
            &Self::signed_part(&self.cert.identity, &self.cert.node_id, self.prekey_id, &self.prekey),
            &self.sig,
        )
    }

    /// Encodage binaire (15340 octets).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION)
            .raw(&self.identity.to_bytes())
            .raw(&self.cert.to_bytes())
            .u32(self.prekey_id)
            .raw(&self.prekey.to_bytes())
            .raw(self.sig.as_bytes());
        w.done()
    }

    /// Décodage (appeler ensuite [`verify`](Self::verify)).
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        let mut r = Reader::new(b);
        let v = r.u8()?;
        if v != VERSION {
            return Err(CryptoError::UnsupportedVersion(v));
        }
        let out = PrekeyBundle {
            identity: IdentityPublic::read(&mut r)?,
            cert: DeviceCert::read(&mut r)?,
            prekey_id: r.u32()?,
            prekey: KemPublic::read(&mut r)?,
            sig: HybridSignature::read(&mut r)?,
        };
        r.finish()?;
        Ok(out)
    }
}

/// Appareils d'un compte, au plus (le principal compris).
pub const MAX_DEVICES: usize = 5;

/// Clé racine d'un compte : elle ne sort jamais de l'appareil principal, sauf dans le fichier de
/// secours, et ne signe que la liste des appareils.
#[derive(Clone, Serialize, Deserialize)]
pub struct RootKeyPair(SigningKey);

/// Clé publique racine, épinglée par les correspondants (2624 octets encodée).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RootPublic(VerifyingKey);

impl core::fmt::Debug for RootKeyPair {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "RootKeyPair(…)")
    }
}

impl RootKeyPair {
    /// Génère la racine d'un compte.
    pub fn generate() -> Self {
        RootKeyPair(SigningKey::generate())
    }
    /// Clé publique.
    pub fn public(&self) -> RootPublic {
        RootPublic(self.0.public().clone())
    }
    /// Graines secrètes (64 octets) pour le fichier de secours.
    pub fn to_secret_bytes(&self) -> Secret<64> {
        self.0.to_secret_bytes()
    }
    /// Reconstruit la racine à partir de ses graines.
    pub fn from_secret_bytes(b: &[u8]) -> Result<Self> {
        Ok(RootKeyPair(SigningKey::from_secret_bytes(b)?))
    }
}

impl RootPublic {
    /// Encodage : `Ed25519 (32) ‖ ML-DSA-87 (2592)`.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.to_bytes()
    }
    /// Relit une clé publique racine.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        Ok(RootPublic(VerifyingKey::from_bytes(b)?))
    }
}

/// Liste des appareils d'un compte, signée par sa clé racine. Le premier est l'appareil principal.
///
/// `version` doit croître strictement : refuser toute liste de version
/// inférieure ou égale à la dernière acceptée (anti-retour en arrière).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DeviceList {
    /// Identité propriétaire.
    pub identity: Fingerprint,
    /// Numéro de version, strictement croissant.
    pub version: u64,
    /// Certificats des appareils actifs, le principal d'abord.
    pub devices: Vec<DeviceCert>,
    /// Signature hybride de la racine.
    pub sig: HybridSignature,
}

impl DeviceList {
    fn signed_part(fp: &Fingerprint, version: u64, devices: &[DeviceCert]) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION).raw(&fp.0).u64(version).u32(devices.len() as u32);
        for d in devices {
            w.raw(&hash256("device-list/entry", &[&d.to_bytes()]));
        }
        w.done()
    }

    /// Émet une liste d'appareils.
    pub fn issue(root: &RootKeyPair, identity: &Fingerprint, version: u64, devices: Vec<DeviceCert>) -> Self {
        let sig = root.0.sign("device-list", &Self::signed_part(identity, version, &devices));
        DeviceList { identity: *identity, version, devices, sig }
    }

    /// Vérifie la signature de la racine, puis chacun des certificats (identité et clé réseau).
    /// Refuse une liste vide, trop longue, ou qui nomme deux fois le même appareil.
    pub fn verify(&self, root: &RootPublic, identity: &IdentityPublic) -> Result<()> {
        if identity.fingerprint() != self.identity {
            return Err(CryptoError::FingerprintMismatch);
        }
        if self.devices.is_empty() || self.devices.len() > MAX_DEVICES {
            return Err(CryptoError::Malformed("nombre d'appareils"));
        }
        if self.devices.iter().enumerate().any(|(i, d)| self.devices[..i].iter().any(|e| e.node_id == d.node_id)) {
            return Err(CryptoError::Malformed("appareil en double"));
        }
        root.0.verify("device-list", &Self::signed_part(&self.identity, self.version, &self.devices), &self.sig)?;
        self.devices.iter().try_for_each(|d| d.verify(identity))
    }

    /// Vrai si `node_id` figure dans la liste.
    pub fn contains(&self, node_id: &[u8; 32]) -> bool {
        self.devices.iter().any(|d| &d.node_id == node_id)
    }

    /// Encodage : `version(1) ‖ empreinte(32) ‖ numéro(8) ‖ nombre(1) ‖ certificats ‖ signature`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION).raw(&self.identity.0).u64(self.version).u8(self.devices.len() as u8);
        for d in &self.devices {
            w.raw(&d.to_bytes());
        }
        w.raw(self.sig.as_bytes());
        w.done()
    }

    /// Décodage borné (appeler ensuite [`verify`](Self::verify)).
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        let mut r = Reader::new(b);
        let v = r.u8()?;
        if v != VERSION {
            return Err(CryptoError::UnsupportedVersion(v));
        }
        let (identity, version, n) = (Fingerprint(r.array()?), r.u64()?, r.u8()? as usize);
        if n == 0 || n > MAX_DEVICES {
            return Err(CryptoError::Malformed("nombre d'appareils"));
        }
        let devices = (0..n).map(|_| DeviceCert::read(&mut r)).collect::<Result<Vec<_>>>()?;
        let sig = HybridSignature::read(&mut r)?;
        r.finish()?;
        Ok(DeviceList { identity, version, devices, sig })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_sign_verify() {
        let id = IdentityKeyPair::generate();
        let pk = id.public();
        let sig = id.sign(b"profil");
        pk.verify(b"profil", &sig).unwrap();
        assert!(pk.verify(b"profil2", &sig).is_err());
        // séparation des contextes
        assert!(pk.verify_with_context("profil", b"profil", &sig).is_err());
        let sig2 = id.sign_with_context("profil", b"x");
        pk.verify_with_context("profil", b"x", &sig2).unwrap();
        assert!(pk.verify(b"x", &sig2).is_err());
        // sauvegarde / restauration
        let again = IdentityKeyPair::from_secret_bytes(id.to_secret_bytes().expose()).unwrap();
        assert_eq!(again.public(), pk);
        assert_eq!(IdentityPublic::from_bytes(&pk.to_bytes()).unwrap(), pk);
        assert_eq!(format!("{}", pk.fingerprint()).len(), 19);
        assert_eq!(pk.fingerprint().to_hex().len(), 64);
    }

    #[test]
    fn device_cert_and_bundle() {
        let id = IdentityKeyPair::generate();
        let (dev, cert) = DeviceKeyPair::generate(&id, &[9u8; 32]);
        cert.verify(&id.public()).unwrap();
        assert_eq!(cert.to_bytes().len(), DEVICE_CERT_LEN);
        assert_eq!(DeviceCert::from_bytes(&cert.to_bytes()).unwrap(), cert);

        // une autre identité ne peut pas s'approprier le certificat
        let other = IdentityKeyPair::generate();
        assert_eq!(cert.verify(&other.public()), Err(CryptoError::FingerprintMismatch));
        // node_id modifié => signature invalide
        let mut moved = cert.clone();
        moved.node_id[0] ^= 1;
        assert_eq!(moved.verify(&id.public()), Err(CryptoError::InvalidSignature));

        let bundle = dev.prekey_bundle(&id);
        bundle.verify().unwrap();
        let bytes = bundle.to_bytes();
        assert_eq!(bytes.len(), PREKEY_BUNDLE_LEN);
        assert_eq!(PrekeyBundle::from_bytes(&bytes).unwrap(), bundle);

        // pré-clé remplacée par celle d'un attaquant => refus
        let mut evil = bundle.clone();
        evil.prekey = KemSecret::generate().public().clone();
        assert!(evil.verify().is_err());
        // identité remplacée => refus
        let mut evil = bundle.clone();
        evil.identity = other.public();
        assert!(evil.verify().is_err());
        // un seul bit du paquet encodé modifié, n'importe où => refus
        for pos in [1usize, 40, 3000, 9000, 9100, 12000, bytes.len() - 1] {
            let mut b = bytes.clone();
            b[pos] ^= 0x04;
            assert!(PrekeyBundle::from_bytes(&b).and_then(|x| x.verify()).is_err(), "pos {pos}");
        }
    }

    #[test]
    fn prekey_rotation_keeps_recent_only() {
        let id = IdentityKeyPair::generate();
        let (mut dev, _) = DeviceKeyPair::generate(&id, &[1u8; 32]);
        assert_eq!(dev.current_prekey_id(), 1);
        for _ in 0..4 {
            dev.rotate_prekey();
        }
        assert_eq!(dev.current_prekey_id(), 5);
        assert!(dev.prekey(5).is_some() && dev.prekey(4).is_some() && dev.prekey(3).is_some());
        assert!(dev.prekey(2).is_none() && dev.prekey(1).is_none());
        dev.prekey_bundle(&id).verify().unwrap();
    }

    #[test]
    fn device_list_is_signed_by_the_root_only() {
        let (id, root) = (IdentityKeyPair::generate(), RootKeyPair::generate());
        let (pk, fp) = (id.public(), id.fingerprint());
        let (_, c1) = DeviceKeyPair::generate(&id, &[1u8; 32]);
        let (_, c2) = DeviceKeyPair::generate(&id, &[2u8; 32]);
        let n2 = c2.node_id;
        let list = DeviceList::issue(&root, &fp, 3, vec![c1.clone(), c2.clone()]);
        list.verify(&root.public(), &pk).unwrap();
        assert!(list.contains(&n2) && !list.contains(&[3u8; 32]));
        assert_eq!(DeviceList::from_bytes(&list.to_bytes()).unwrap(), list);
        assert_eq!(RootPublic::from_bytes(&root.public().to_bytes()).unwrap(), root.public());
        assert_eq!(RootKeyPair::from_secret_bytes(root.to_secret_bytes().expose()).unwrap().public(), root.public());

        // Qui a volé la clé d'identité (mais pas la racine) ne peut ni ajouter un appareil…
        let thief = RootKeyPair::generate();
        let (_, c3) = DeviceKeyPair::generate(&id, &[3u8; 32]);
        assert_eq!(DeviceList::issue(&thief, &fp, 9, vec![c1.clone(), c3.clone()]).verify(&root.public(), &pk), Err(CryptoError::InvalidSignature));
        let as_root = RootKeyPair::from_secret_bytes(id.to_secret_bytes().expose()).unwrap();
        assert!(DeviceList::issue(&as_root, &fp, 9, vec![c1.clone(), c3.clone()]).verify(&root.public(), &pk).is_err());
        // … ni toucher à une liste : retrait, ajout, ordre (donc principal), numéro.
        let edits: [fn(&mut DeviceList, &DeviceCert); 4] = [|l, _| drop(l.devices.pop()), |l, c| l.devices.push(c.clone()), |l, _| l.devices.swap(0, 1), |l, _| l.version = 9];
        for f in edits {
            let mut bad = list.clone();
            f(&mut bad, &c3);
            assert_eq!(bad.verify(&root.public(), &pk), Err(CryptoError::InvalidSignature));
        }
        // Même signée par la racine : vide, trop longue, en double, ou l'appareil de quelqu'un d'autre.
        let other = IdentityKeyPair::generate();
        let (_, foreign) = DeviceKeyPair::generate(&other, &[7u8; 32]);
        for d in [vec![], vec![c1.clone(); 6], vec![c1.clone(), c1.clone()], vec![c1.clone(), foreign]] {
            assert!(DeviceList::issue(&root, &fp, 4, d).verify(&root.public(), &pk).is_err());
        }
        assert_eq!(list.verify(&root.public(), &other.public()), Err(CryptoError::FingerprintMismatch));
        // Décodage hostile : jamais de panique, jamais d'octets en trop.
        let b = list.to_bytes();
        for cut in [0, 1, 40, 41, 42, 7000, b.len() - 1] {
            assert!(DeviceList::from_bytes(&b[..cut]).is_err());
        }
        assert!(DeviceList::from_bytes(&[&b[..], &[0]].concat()).is_err());
        let mut many = b.clone();
        many[41] = 255;
        assert!(DeviceList::from_bytes(&many).is_err());
    }

    #[test]
    fn a_new_device_is_certified_without_showing_its_secrets() {
        let id = IdentityKeyPair::generate();
        let (pending, req) = DeviceKeyPair::request(&id.fingerprint(), &[5u8; 32]);
        let cert = id.certify(&req).unwrap();
        let dev = pending.finish(cert.clone(), &id.public()).unwrap();
        dev.prekey_bundle(&id).verify().unwrap();
        assert_eq!(dev.node_id(), &cert.node_id);
        // Demande faite pour une autre identité, ou au nom d'un appareil qui n'a rien accepté.
        let other = IdentityKeyPair::generate();
        assert_eq!(other.certify(&req), Err(CryptoError::InvalidSignature));
        let mut stolen = req.clone();
        stolen.kem = KemSecret::generate().public().clone();
        assert_eq!(id.certify(&stolen), Err(CryptoError::InvalidSignature));
        // Certificat d'un autre appareil du même compte.
        let (p2, _) = DeviceKeyPair::request(&id.fingerprint(), &[6u8; 32]);
        assert!(p2.finish(cert, &id.public()).is_err());
    }

    /// Mallory certifie l'appareil d'Alice comme étant le sien : refusé sans la clé de l'appareil.
    #[test]
    fn a_device_cannot_be_claimed_by_someone_else() {
        let (alice, mallory) = (IdentityKeyPair::generate(), IdentityKeyPair::generate());
        let (_, theirs) = DeviceKeyPair::generate(&alice, &[7u8; 32]);
        let (_, mut forged) = DeviceKeyPair::generate(&mallory, &[8u8; 32]);
        forged.node_id = theirs.node_id;
        forged.sig = mallory.sign_ctx("device-cert", &DeviceCert::signed_part(&forged.identity, &forged.node_id, &forged.kem));
        assert_eq!(forged.verify(&mallory.public()), Err(CryptoError::InvalidSignature));
        forged.node_sig = theirs.node_sig;
        assert_eq!(forged.verify(&mallory.public()), Err(CryptoError::InvalidSignature));
    }
}
