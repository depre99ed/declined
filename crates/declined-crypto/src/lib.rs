//! # declined-crypto
//!
//! Tout le chiffrement de Declined, et le SEUL endroit du projet qui touche aux
//! primitives cryptographiques. Synchrone, sans entrée/sortie, sans `unsafe`.
//!
//! Principe : **hybride partout**. Chaque échange de clé combine X25519 et
//! ML-KEM-1024, chaque signature combine Ed25519 et ML-DSA-87 ; la sécurité ne
//! tombe que si le classique ET le post-quantique sont cassés tous les deux.
//!
//! Spécification complète : `docs/CRYPTO.md`. Modèle de menace :
//! `docs/THREAT-MODEL.md`.
//!
//! | Besoin | Module |
//! |---|---|
//! | Identité, appareils, pré-clés | [`identity`] |
//! | Mots de vérification | [`words`] |
//! | Session entre deux appareils | [`session`] |
//! | Groupes / salons | [`group`] |
//! | Fichiers | [`mod@file`] |
//! | Appels | [`call`] |
//! | Coffre local, fichier de secours | [`vault`] |
//! | Bail, révocation, ordre d'effacement | [`lease`] |
//! | Versions officielles | [`release`] |
//! | Codes d'invitation | [`invite`] |
//! | Ajout d'un appareil par QR code | [`link`] |
//! | Preuve de travail (relais ouvert à tous) | [`work`] |
//! | Dérivation / MAC / boîte scellée génériques | [`kdf`], [`secretbox`] |
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod call;
pub mod error;
pub mod file;
pub mod group;
pub mod identity;
pub mod invite;
pub mod kdf;
pub mod kem;
pub mod lease;
pub mod link;
pub mod order;
mod prim;
pub mod release;
pub mod secretbox;
pub mod session;
pub mod sig;
pub mod vault;
pub mod wordlist;
pub mod words;
pub mod work;

pub use call::{CallKey, FrameCrypter};
pub use error::{CryptoError, Result};
pub use file::{CHUNK_SIZE, FileDecryptor, FileEncryptor, FileKey};
pub use group::{GroupReceiver, GroupSender, SenderKeyDistribution};
pub use identity::{CertRequest, DeviceCert, DeviceKeyPair, DeviceList, Fingerprint, IdentityKeyPair, IdentityPublic, MAX_DEVICES, PendingDevice, PrekeyBundle, RootKeyPair, RootPublic};
pub use invite::{Invite, InviteTarget};
pub use kem::{KemPublic, KemSecret};
pub use lease::{LeaseGrant, LeaseKey, LeaseRevocation, WipeOrder, WipeScope};
pub use link::{Link, LinkCode, LinkHost};
pub use prim::{Secret, ct_eq, random_id};
pub use session::Session;
pub use sig::HybridSignature;
pub use vault::{KdfParams, Stretched, Vault, VaultHeader, backup, duress};
pub use words::verification_words;
