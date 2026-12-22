//! Groupes (serveurs ≤ 20 membres, salons, MP de groupe) : clés d'émetteur.
//!
//! Chaque membre possède, par groupe et par **époque**, une chaîne de hachage
//! d'émission. Il en distribue l'état courant à chaque autre membre par la
//! session chiffrée entre leurs deux appareils ([`SenderKeyDistribution`]).
//!
//! * **Confidentialité persistante** : une clé par message, la chaîne avance
//!   à sens unique.
//! * **Qui a écrit ?** Chaque message porte une étiquette d'authentification
//!   de 16 octets PAR destinataire, calculée avec une clé connue seulement de
//!   l'émetteur et de ce destinataire. Un autre membre du groupe (qui connaît
//!   la chaîne de chiffrement) ne peut donc pas écrire à la place de
//!   l'émetteur. C'est symétrique, donc résistant au quantique, et cela coûte
//!   16 octets par membre au lieu de 4,7 Ko pour une signature ML-DSA.
//! * **Départ / expulsion** : nouvelle époque = nouvelles clés aléatoires,
//!   jamais envoyées au membre retiré.

use crate::error::{CryptoError, Result};
use crate::identity::{Fingerprint, IdentityKeyPair, IdentityPublic};
use crate::prim::{MsgKey, Reader, Secret, Writer, ct_eq, hash256, kdf, kdf32, msg_open, msg_seal, pad, random_array, unpad};
use crate::sig::HybridSignature;
use serde::{Deserialize, Serialize};

const VERSION: u8 = 1;
const HEADER_LEN: usize = 1 + 16 + 8 + 8 + 4;
/// Taille d'une étiquette d'authentification par destinataire.
pub const GROUP_TAG_LEN: usize = 16;
/// Nombre maximal de destinataires par clé d'émetteur.
pub const MAX_GROUP_RECIPIENTS: usize = 255;
/// Nombre maximal de messages sautés acceptés / gardés par émetteur.
pub const MAX_GROUP_SKIP: u32 = 2000;

fn chain_step(ck: &Secret<32>) -> (MsgKey, Secret<32>) {
    let mut mk = Secret([0u8; 56]);
    kdf("group/msg", ck.expose(), &[], &mut mk.0);
    (mk, kdf32("group/chain", ck.expose(), &[]))
}

fn tag(auth: &Secret<32>, digest: &[u8; 32]) -> [u8; GROUP_TAG_LEN] {
    blake3::keyed_hash(auth.expose(), digest).as_bytes()[..GROUP_TAG_LEN]
        .try_into()
        .expect("16")
}

/// Côté émetteur : ma clé d'émission pour un groupe et une époque.
#[derive(Clone, Serialize, Deserialize)]
pub struct GroupSender {
    group_id: [u8; 16],
    epoch: u64,
    key_id: [u8; 8],
    sender: Fingerprint,
    chain: Secret<32>,
    iteration: u32,
    auth_master: Secret<32>,
    recipients: Vec<Fingerprint>,
}

/// Ce qu'un membre reçoit (par session chiffrée) pour lire un émetteur.
/// **Secret** : contient la clé de chaîne.
#[derive(Clone, Serialize, Deserialize)]
pub struct SenderKeyDistribution {
    /// Groupe (ou salon) concerné.
    pub group_id: [u8; 16],
    /// Époque.
    pub epoch: u64,
    /// Identifiant de la clé d'émetteur.
    pub key_id: [u8; 8],
    /// Émetteur.
    pub sender: Fingerprint,
    /// Destinataire de cette distribution.
    pub recipient: Fingerprint,
    /// Position de la chaîne au moment de la distribution.
    pub iteration: u32,
    chain: Secret<32>,
    auth: Secret<32>,
    sig: HybridSignature,
}

impl core::fmt::Debug for SenderKeyDistribution {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SenderKeyDistribution(époque {}, de {})", self.epoch, self.sender)
    }
}

impl SenderKeyDistribution {
    fn signed_part(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION)
            .raw(&self.group_id)
            .u64(self.epoch)
            .raw(&self.key_id)
            .raw(&self.sender.0)
            .raw(&self.recipient.0)
            .u32(self.iteration)
            .raw(&hash256("group/commit-chain", &[self.chain.expose()]))
            .raw(&hash256("group/commit-auth", &[self.auth.expose()]));
        w.done()
    }
}

impl GroupSender {
    /// Nouvelle clé d'émetteur pour (`group_id`, `epoch`). Toujours aléatoire :
    /// une époque ne se déduit jamais de la précédente.
    pub fn new(group_id: [u8; 16], epoch: u64, identity: &IdentityKeyPair) -> Self {
        GroupSender {
            group_id,
            epoch,
            key_id: random_array(),
            sender: identity.fingerprint(),
            chain: Secret::random(),
            iteration: 0,
            auth_master: Secret::random(),
            recipients: Vec::new(),
        }
    }

    /// Prépare la distribution destinée à `recipient` et l'ajoute aux
    /// destinataires des prochains messages. À envoyer UNIQUEMENT par la
    /// session chiffrée avec un appareil de ce destinataire.
    pub fn distribution_for(
        &mut self,
        identity: &IdentityKeyPair,
        recipient: &IdentityPublic,
    ) -> Result<SenderKeyDistribution> {
        if identity.fingerprint() != self.sender {
            return Err(CryptoError::FingerprintMismatch);
        }
        let rfp = recipient.fingerprint();
        if !self.recipients.contains(&rfp) {
            if self.recipients.len() >= MAX_GROUP_RECIPIENTS {
                return Err(CryptoError::InvalidParams("trop de destinataires"));
            }
            self.recipients.push(rfp);
        }
        let mut d = SenderKeyDistribution {
            group_id: self.group_id,
            epoch: self.epoch,
            key_id: self.key_id,
            sender: self.sender,
            recipient: rfp,
            iteration: self.iteration,
            chain: self.chain.clone(),
            auth: self.auth_for(&rfp),
            sig: HybridSignature::from_bytes(&[0u8; crate::sig::HYBRID_SIG_LEN])?,
        };
        d.sig = identity.sign_ctx("group/sender-key", &d.signed_part());
        Ok(d)
    }

    fn auth_for(&self, recipient: &Fingerprint) -> Secret<32> {
        kdf32("group/auth", self.auth_master.expose(), &[&recipient.0])
    }

    /// Identifiant du groupe.
    pub fn group_id(&self) -> &[u8; 16] {
        &self.group_id
    }
    /// Époque de cette clé.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    /// Destinataires actuels.
    pub fn recipients(&self) -> &[Fingerprint] {
        &self.recipients
    }

    /// Chiffre un message pour tous les destinataires enregistrés.
    pub fn encrypt(&mut self, plaintext: &[u8], ad: &[u8]) -> Result<Vec<u8>> {
        if self.iteration == u32::MAX {
            return Err(CryptoError::CounterExhausted);
        }
        let (mk, next) = chain_step(&self.chain);
        let mut w = Writer::new();
        w.u8(VERSION).raw(&self.group_id).u64(self.epoch).raw(&self.key_id).u32(self.iteration);
        let header = w.done();
        let aad = hash256("group/msg-ad", &[&header, ad]);
        let ct = msg_seal(&mk, &aad, &pad(plaintext));
        let digest = hash256("group/auth-input", &[&header, &aad, &ct]);

        let mut out = Writer::new();
        out.raw(&header).u8(self.recipients.len() as u8);
        for r in &self.recipients {
            out.raw(&tag(&self.auth_for(r), &digest));
        }
        out.raw(&ct);
        self.chain = next;
        self.iteration += 1;
        Ok(out.done())
    }
}

/// Côté destinataire : de quoi lire UN émetteur pour UNE époque.
#[derive(Clone, Serialize, Deserialize)]
pub struct GroupReceiver {
    group_id: [u8; 16],
    epoch: u64,
    key_id: [u8; 8],
    sender: Fingerprint,
    chain: Secret<32>,
    next: u32,
    auth: Secret<32>,
    skipped: Vec<(u32, MsgKey)>,
}

impl GroupReceiver {
    /// Accepte une distribution reçue de `sender`.
    ///
    /// `sender` doit être l'identité authentifiée de la session par laquelle
    /// la distribution est arrivée ([`crate::Session::peer_identity`]), `me`
    /// ma propre empreinte. La signature hybride de l'émetteur est vérifiée, et
    /// une distribution préparée pour quelqu'un d'autre est refusée (sinon cet
    /// autre, qui en connaît la clé d'authentification, pourrait me faire
    /// accepter de faux messages).
    ///
    /// Anti-retour en arrière : l'appelant ne doit jamais remplacer un
    /// récepteur par un autre d'époque inférieure (comparer [`epoch`](Self::epoch)).
    pub fn from_distribution(dist: &SenderKeyDistribution, sender: &IdentityPublic, me: &Fingerprint) -> Result<Self> {
        if sender.fingerprint() != dist.sender || &dist.recipient != me {
            return Err(CryptoError::FingerprintMismatch);
        }
        sender.verify_ctx("group/sender-key", &dist.signed_part(), &dist.sig)?;
        Ok(GroupReceiver {
            group_id: dist.group_id,
            epoch: dist.epoch,
            key_id: dist.key_id,
            sender: dist.sender,
            chain: dist.chain.clone(),
            next: dist.iteration,
            auth: dist.auth.clone(),
            skipped: Vec::new(),
        })
    }

    /// Identifiant du groupe.
    pub fn group_id(&self) -> &[u8; 16] {
        &self.group_id
    }
    /// Époque de cette clé.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    /// Émetteur dont on lit les messages.
    pub fn sender(&self) -> &Fingerprint {
        &self.sender
    }

    /// Vérifie l'émetteur puis déchiffre. En cas d'erreur l'état est inchangé.
    pub fn decrypt(&mut self, message: &[u8], ad: &[u8]) -> Result<Vec<u8>> {
        let mut r = Reader::new(message);
        let header = r.take(HEADER_LEN)?;
        let mut hr = Reader::new(header);
        let v = hr.u8()?;
        if v != VERSION {
            return Err(CryptoError::UnsupportedVersion(v));
        }
        let group_id: [u8; 16] = hr.array()?;
        let epoch = hr.u64()?;
        let key_id: [u8; 8] = hr.array()?;
        let iteration = hr.u32()?;
        if group_id != self.group_id || epoch != self.epoch || key_id != self.key_id {
            return Err(CryptoError::WrongEpoch);
        }
        let n_tags = r.u8()? as usize;
        let tags = r.take(n_tags * GROUP_TAG_LEN)?;
        let ct = r.rest();

        // 1. Authentification de l'émetteur (avant de toucher à la chaîne).
        let aad = hash256("group/msg-ad", &[header, ad]);
        let digest = hash256("group/auth-input", &[header, &aad, ct]);
        let mine = tag(&self.auth, &digest);
        let mut ok = false;
        for t in tags.as_chunks::<GROUP_TAG_LEN>().0 {
            ok |= ct_eq(t, &mine);
        }
        if !ok {
            return Err(CryptoError::Decrypt);
        }

        // 2. Clé du message.
        if let Some(i) = self.skipped.iter().position(|(n, _)| *n == iteration) {
            let pt = msg_open(&self.skipped[i].1, &aad, ct)?;
            self.skipped.remove(i);
            return unpad(pt);
        }
        if iteration < self.next {
            return Err(CryptoError::Replay);
        }
        if iteration - self.next > MAX_GROUP_SKIP {
            return Err(CryptoError::TooManySkipped);
        }
        let mut chain = self.chain.clone();
        let mut pending = Vec::new();
        for n in self.next..iteration {
            let (mk, next) = chain_step(&chain);
            pending.push((n, mk));
            chain = next;
        }
        let (mk, next) = chain_step(&chain);
        let pt = unpad(msg_open(&mk, &aad, ct)?)?;
        self.skipped.append(&mut pending);
        let excess = self.skipped.len().saturating_sub(MAX_GROUP_SKIP as usize);
        self.skipped.drain(..excess);
        self.chain = next;
        self.next = iteration + 1;
        Ok(pt)
    }
}
