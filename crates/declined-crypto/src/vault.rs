//! Coffre local : tout ce qui est écrit sur disque passe par ici.
//!
//! ```text
//! mot de passe ──Argon2id(sel, m, t, p)──▶ KEK ──▶ déverrouille la clé maîtresse (aléatoire)
//! clé maîtresse ──HKDF(usage)──▶ sous-clé par table ──▶ XChaCha20-Poly1305 par ligne
//! ```
//! Changer de mot de passe ne rechiffre que la clé maîtresse (48 octets).
//! Une clé USB peut s'ajouter au mot de passe : sans elle, le bon mot de passe n'ouvre rien.
//! Les paramètres Argon2 sont dans l'en-tête : on peut les augmenter plus tard.

use crate::error::{CryptoError, Result};
use crate::prim::{Reader, Secret, Writer, kdf32, random_array, xopen_random, xseal_random};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};

const VAULT_MAGIC: &[u8; 8] = b"DECLVLT1";
const VERSION: u8 = 1;

/// Paramètres Argon2id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    /// Mémoire en Kio.
    pub m_kib: u32,
    /// Nombre de passes.
    pub t: u32,
    /// Parallélisme (nombre de voies).
    pub p: u32,
}

impl KdfParams {
    /// Réglage par défaut : 256 Mio, 3 passes, 4 voies (≈ 1 s sur un PC courant).
    pub const DEFAULT: KdfParams = KdfParams { m_kib: 256 * 1024, t: 3, p: 4 };
    /// Plancher accepté (8 Mio, 1 passe) : en dessous, l'en-tête est refusé.
    /// Réservé aux tests ; ne jamais créer un vrai coffre avec.
    pub const MINIMUM: KdfParams = KdfParams { m_kib: 8 * 1024, t: 1, p: 1 };
    const MAX_M_KIB: u32 = 4 * 1024 * 1024;
    const MAX_T: u32 = 64;
    const MAX_P: u32 = 64;

    pub(crate) fn check(&self) -> Result<()> {
        let ok = (Self::MINIMUM.m_kib..=Self::MAX_M_KIB).contains(&self.m_kib)
            && (1..=Self::MAX_T).contains(&self.t)
            && (1..=Self::MAX_P).contains(&self.p);
        if ok { Ok(()) } else { Err(CryptoError::InvalidParams("Argon2 hors limites")) }
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        w.u32(self.m_kib).u32(self.t).u32(self.p);
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self> {
        let p = KdfParams { m_kib: r.u32()?, t: r.u32()?, p: r.u32()? };
        p.check()?;
        Ok(p)
    }
}

/// Argon2id → 32 octets.
pub(crate) fn stretch(password: &str, salt: &[u8], params: &KdfParams) -> Result<Secret<32>> {
    params.check()?;
    let p = Params::new(params.m_kib, params.t, params.p, Some(32))
        .map_err(|_| CryptoError::InvalidParams("Argon2"))?;
    let mut out = Secret([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(password.as_bytes(), salt, &mut out.0)
        .map_err(|_| CryptoError::InvalidParams("Argon2"))?;
    Ok(out)
}

/// En-tête du coffre (non secret) : à stocker à côté de la base.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultHeader {
    /// Paramètres Argon2id utilisés.
    pub params: KdfParams,
    /// Il faut aussi une clé USB.
    pub needs_key: bool,
    salt: [u8; 32],
    wrapped_master: Vec<u8>,
}

/// Taille d'un [`VaultHeader`] encodé.
pub const VAULT_HEADER_LEN: usize = 8 + 1 + 12 + 1 + 32 + 24 + 32 + 16;

impl VaultHeader {
    fn aad(params: &KdfParams, needs_key: bool, salt: &[u8; 32]) -> Vec<u8> {
        let mut w = Writer::new();
        w.raw(VAULT_MAGIC).u8(VERSION);
        params.write(&mut w);
        w.u8(needs_key as u8).raw(salt);
        w.done()
    }

    /// Encodage binaire (126 octets) : `DECLVLT1 ‖ version ‖ m ‖ t ‖ p ‖ clé USB ? ‖ sel ‖ clé scellée`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = Self::aad(&self.params, self.needs_key, &self.salt);
        v.extend_from_slice(&self.wrapped_master);
        v
    }

    /// Décodage.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        let mut r = Reader::new(b);
        if r.take(8)? != VAULT_MAGIC {
            return Err(CryptoError::Malformed("ce n'est pas un en-tête de coffre"));
        }
        let v = r.u8()?;
        if v != VERSION {
            return Err(CryptoError::UnsupportedVersion(v));
        }
        let params = KdfParams::read(&mut r)?;
        let needs_key = match r.u8()? {
            0 => false,
            1 => true,
            _ => return Err(CryptoError::Malformed("en-tête de coffre")),
        };
        let salt = r.array()?;
        let wrapped_master = r.take(24 + 32 + 16)?.to_vec();
        r.finish()?;
        Ok(VaultHeader { params, needs_key, salt, wrapped_master })
    }
}

/// Coffre déverrouillé (garde la clé maîtresse en mémoire, effacée à la destruction).
pub struct Vault {
    master: Secret<32>,
}

impl core::fmt::Debug for Vault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Vault(déverrouillé)")
    }
}

/// Mot de passe étiré par Argon2id. Un seul calcul sert à essayer le vrai mot de passe et celui de
/// contrainte : le temps de réponse ne dit pas lequel a été tapé.
pub struct Stretched(Secret<32>);

/// Pour l'ouverture sans mot de passe seulement : à ne jamais écrire sans la protection de Windows (DPAPI).
impl Stretched {
    /// La clé étirée, à protéger aussitôt.
    pub fn expose(&self) -> &[u8; 32] {
        self.0.expose()
    }
    /// Relit une clé étirée gardée par Windows.
    pub fn from_slice(b: &[u8]) -> Result<Self> {
        Ok(Stretched(Secret::from_slice(b)?))
    }
}

impl VaultHeader {
    /// Étire un mot de passe avec le sel et les paramètres de ce coffre (≈ 1 s).
    pub fn stretch(&self, password: &str) -> Result<Stretched> {
        Ok(Stretched(stretch(password, &self.salt, &self.params)?))
    }

    fn kek(&self, s: &Stretched, key: Option<&Secret<32>>) -> Result<(Vec<u8>, Secret<32>)> {
        let aad = Self::aad(&self.params, self.needs_key, &self.salt);
        let kek = match (self.needs_key, key) {
            (false, _) => kdf32("vault/kek", s.0.expose(), &[&aad]),
            (true, Some(k)) => kdf32("vault/kek-usb", s.0.expose(), &[k.expose(), &aad]),
            (true, None) => return Err(CryptoError::State("clé USB absente")),
        };
        Ok((aad, kek))
    }
}

impl Vault {
    /// Crée un coffre neuf avec les paramètres par défaut.
    pub fn create(password: &str) -> Result<(Vault, VaultHeader)> {
        Self::create_with_params(password, KdfParams::DEFAULT)
    }

    /// Crée un coffre avec des paramètres Argon2 choisis.
    pub fn create_with_params(password: &str, params: KdfParams) -> Result<(Vault, VaultHeader)> {
        let vault = Vault { master: Secret::<32>::random() };
        let blank = VaultHeader { params, needs_key: false, salt: random_array(), wrapped_master: Vec::new() };
        let header = vault.rewrap(&blank, &blank.stretch(password)?, None)?;
        Ok((vault, header))
    }

    /// Déverrouille. Mot de passe faux ou en-tête modifié : [`CryptoError::WrongPassword`].
    pub fn unlock(header: &VaultHeader, password: &str) -> Result<Vault> {
        Self::unlock_with(header, &header.stretch(password)?, None)
    }

    /// Déverrouille avec un mot de passe déjà étiré et, si le coffre la demande, la clé USB.
    pub fn unlock_with(header: &VaultHeader, s: &Stretched, key: Option<&Secret<32>>) -> Result<Vault> {
        let (aad, kek) = header.kek(s, key)?;
        let m = xopen_random(kek.expose(), &aad, &header.wrapped_master).map_err(|_| CryptoError::WrongPassword)?;
        Ok(Vault { master: Secret::from_slice(&m).map_err(|_| CryptoError::WrongPassword)? })
    }

    /// Nouvel en-tête pour un autre mot de passe ou une autre clé USB ; les données ne changent pas.
    /// Le sel reste : le mot de passe de contrainte en dépend. L'ancien en-tête doit être écrasé par
    /// l'appelant.
    pub fn rewrap(&self, old: &VaultHeader, s: &Stretched, key: Option<&Secret<32>>) -> Result<VaultHeader> {
        let mut h = VaultHeader { params: old.params, needs_key: key.is_some(), salt: old.salt, wrapped_master: Vec::new() };
        let (aad, kek) = h.kek(s, key)?;
        h.wrapped_master = xseal_random(kek.expose(), &aad, self.master.expose());
        Ok(h)
    }

    /// Coffre à part, tiré de celui-ci : le même mot de passe les ouvre tous.
    pub fn child(&self, name: &str) -> Vault {
        Vault { master: kdf32("vault/child", self.master.expose(), &[name.as_bytes()]) }
    }

    fn subkey(&self, purpose: &str) -> Secret<32> {
        kdf32("vault/row", self.master.expose(), &[purpose.as_bytes()])
    }

    fn row_aad(purpose: &str, row_id: &[u8]) -> Vec<u8> {
        let mut w = Writer::new();
        w.var(purpose.as_bytes()).var(row_id);
        w.done()
    }

    /// Scelle une ligne. `purpose` = nom de la table/colonne, `row_id` = clé
    /// primaire : la donnée ne se rouvre qu'au même endroit (pas de copier-coller
    /// d'une ligne chiffrée vers une autre). Sortie : `nonce (24) ‖ chiffré ‖ étiquette (16)`.
    pub fn seal(&self, purpose: &str, row_id: &[u8], data: &[u8]) -> Vec<u8> {
        xseal_random(self.subkey(purpose).expose(), &Self::row_aad(purpose, row_id), data)
    }

    /// Ouvre une ligne scellée par [`seal`](Self::seal).
    pub fn open(&self, purpose: &str, row_id: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
        xopen_random(self.subkey(purpose).expose(), &Self::row_aad(purpose, row_id), sealed)
    }

    /// Index aveugle : empreinte à clé de `value`, pour retrouver une ligne
    /// (p. ex. par empreinte de contact) sans stocker la valeur en clair.
    pub fn blind_index(&self, purpose: &str, value: &[u8]) -> [u8; 32] {
        let k = kdf32("vault/index", self.master.expose(), &[purpose.as_bytes()]);
        *blake3::keyed_hash(k.expose(), value).as_bytes()
    }
}

/// Fichier de secours, scellé par un SECOND mot de passe.
///
/// Format : `DECLBKP1 (8) ‖ version (1) ‖ m ‖ t ‖ p (3×4) ‖ sel (32) ‖ nonce (24) ‖ chiffré ‖ étiquette (16)`.
pub mod backup {
    use super::{KdfParams, stretch};
    use crate::error::{CryptoError, Result};
    use crate::prim::{Reader, Writer, kdf32, random_array, xopen_random, xseal_random};

    /// Octets magiques en tête de fichier.
    pub const MAGIC: &[u8; 8] = b"DECLBKP1";
    const VERSION: u8 = 1;
    const HEADER_LEN: usize = 8 + 1 + 12 + 32;

    /// Scelle `data` (identité, contacts, serveurs…) avec le mot de passe de secours.
    pub fn export(data: &[u8], password: &str) -> Result<Vec<u8>> {
        export_with_params(data, password, KdfParams::DEFAULT)
    }

    /// Comme [`export`], en choisissant les paramètres Argon2.
    pub fn export_with_params(data: &[u8], password: &str, params: KdfParams) -> Result<Vec<u8>> {
        let salt: [u8; 32] = random_array();
        let mut w = Writer::new();
        w.raw(MAGIC).u8(VERSION);
        params.write(&mut w);
        w.raw(&salt);
        let mut out = w.done();
        let key = kdf32("backup/key", stretch(password, &salt, &params)?.expose(), &[&out]);
        let sealed = xseal_random(key.expose(), &out, data);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    /// Ouvre un fichier de secours.
    pub fn import(file: &[u8], password: &str) -> Result<Vec<u8>> {
        let mut r = Reader::new(file);
        if r.take(8)? != MAGIC {
            return Err(CryptoError::Malformed("ce n'est pas un fichier de secours Declined"));
        }
        let v = r.u8()?;
        if v != VERSION {
            return Err(CryptoError::UnsupportedVersion(v));
        }
        let params = KdfParams::read(&mut r)?;
        let salt: [u8; 32] = r.array()?;
        let header = &file[..HEADER_LEN];
        let key = kdf32("backup/key", stretch(password, &salt, &params)?.expose(), &[header]);
        xopen_random(key.expose(), header, r.rest()).map_err(|_| CryptoError::WrongPassword)
    }
}

/// Mot de passe de contrainte.
///
/// Il n'ouvre **jamais** le coffre : il débloque une clé à part, vers laquelle l'appli scelle
/// régulièrement ce qu'il faut pour tout effacer (ordres déjà signés). Quelqu'un qui a copié le
/// disque avant de l'obtenir n'apprend donc aucun message.
///
/// La serrure existe toujours, même quand la fonction ne sert pas : elle est alors créée avec un mot
/// de passe au hasard que personne ne connaît, et rien ne distingue les deux cas.
pub mod duress {
    use super::{Stretched, VaultHeader};
    use crate::error::{CryptoError, Result};
    use crate::kem::{KEM_CT_LEN, KemPublic, KemSecret};
    use crate::prim::{Secret, kdf32, random_array, xopen_random, xseal_random};

    /// Taille de la serrure, en tête du fichier.
    pub const LOCK_LEN: usize = 24 + 96 + 16;
    const AD: &[u8] = b"serrure";
    /// Le paquet est complété à un multiple de cette taille : elle ne dit pas combien de personnes
    /// il contient.
    const BLOCK: usize = 2 << 20;

    /// Crée la serrure. `password` : `None` pour une serrure que personne ne peut ouvrir.
    pub fn create(password: Option<&Stretched>) -> (Vec<u8>, KemPublic) {
        let (x, m) = (Secret::<32>::random(), Secret::<64>::random());
        let k = match password {
            Some(s) => kdf32("vault/duress", s.0.expose(), &[]),
            None => Secret(random_array()),
        };
        let mut seeds = Secret([0u8; 96]);
        seeds.0[..32].copy_from_slice(x.expose());
        seeds.0[32..].copy_from_slice(m.expose());
        (xseal_random(k.expose(), AD, seeds.expose()), KemSecret::from_seeds(x, m).public().clone())
    }

    /// Scelle le paquet vers la serrure ; seul le mot de passe de contrainte le rouvrira.
    pub fn seal(to: &KemPublic, package: &[u8]) -> Result<Vec<u8>> {
        let (mut out, ss) = to.encapsulate(b"duress")?;
        let mut body = (package.len() as u64).to_le_bytes().to_vec();
        body.extend_from_slice(package);
        body.resize((body.len() / BLOCK + 1) * BLOCK, 0);
        out.extend_from_slice(&xseal_random(ss.expose(), AD, &body));
        Ok(out)
    }

    /// `file` : serrure suivie du paquet. Rend le paquet si c'est le mot de passe de contrainte.
    pub fn open(file: &[u8], s: &Stretched) -> Result<Vec<u8>> {
        if file.len() < LOCK_LEN + KEM_CT_LEN {
            return Err(CryptoError::WrongPassword);
        }
        let (lock, rest) = file.split_at(LOCK_LEN);
        let k = kdf32("vault/duress", s.0.expose(), &[]);
        let seeds = xopen_random(k.expose(), AD, lock).map_err(|_| CryptoError::WrongPassword)?;
        let secret = KemSecret::from_seeds(Secret::from_slice(&seeds[..32])?, Secret::from_slice(&seeds[32..])?);
        let (ct, sealed) = rest.split_at(KEM_CT_LEN);
        let body = xopen_random(secret.decapsulate(ct, b"duress")?.expose(), AD, sealed)?;
        let n = u64::from_le_bytes(body[..8].try_into().expect("8")) as usize;
        body.get(8..).and_then(|b| b.get(..n)).map(<[u8]>::to_vec).ok_or(CryptoError::Decrypt)
    }

    /// Le mot de passe de contrainte est-il le même que le vrai ?
    pub fn same(header: &VaultHeader, s: &Stretched, key: Option<&Secret<32>>) -> bool {
        super::Vault::unlock_with(header, s, key).is_ok()
    }
}
