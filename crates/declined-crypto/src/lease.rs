//! Bail de lecture (« crypto-shredding ») et ordre d'effacement.
//!
//! Les messages d'Alice gardés sur le PC de Bob sont scellés par une clé de
//! bail fournie par Alice, avec une échéance. À l'échéance, ou dès qu'Alice
//! envoie une révocation signée, l'appli de Bob détruit la clé : les messages
//! deviennent illisibles d'un coup, même s'ils traînent encore sur le disque
//! ou dans une sauvegarde. Tant qu'Alice se connecte, elle renouvelle le bail.
//!
//! Limite honnête : c'est l'appli de Bob qui détruit la clé. Une appli
//! modifiée peut la garder (voir `docs/THREAT-MODEL.md`).

use crate::error::{CryptoError, Result};
use crate::identity::{Fingerprint, IdentityKeyPair, IdentityPublic};
use crate::prim::{Secret, Writer, hash256, random_array, xopen_random, xseal_random};
use crate::sig::HybridSignature;
use serde::{Deserialize, Serialize};

const VERSION: u8 = 1;

/// Clé de bail : identifiant + 256 bits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseKey {
    /// Identifiant du bail (conservé d'un renouvellement à l'autre).
    pub id: [u8; 16],
    key: Secret<32>,
}

impl LeaseKey {
    /// Nouvelle clé de bail aléatoire.
    pub fn generate() -> Self {
        LeaseKey { id: random_array(), key: Secret::random() }
    }

    fn aad(&self, row_id: &[u8]) -> Vec<u8> {
        let mut w = Writer::new();
        w.raw(b"lease").raw(&self.id).var(row_id);
        w.done()
    }

    /// Scelle un message reçu avant de le ranger (`row_id` = identifiant du message).
    pub fn seal(&self, row_id: &[u8], data: &[u8]) -> Vec<u8> {
        xseal_random(self.key.expose(), &self.aad(row_id), data)
    }

    /// Rouvre un message. Sans contrôle d'échéance : préférer [`LeaseGrant::open`].
    pub fn open(&self, row_id: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
        xopen_random(self.key.expose(), &self.aad(row_id), sealed)
    }
}

/// Bail accordé par un émetteur à un destinataire. **Secret** (contient la
/// clé) : ne voyage que dans la session chiffrée, se range dans le coffre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseGrant {
    /// Clé de bail.
    pub key: LeaseKey,
    /// Émetteur (propriétaire des messages).
    pub issuer: Fingerprint,
    /// Destinataire (celui qui garde les messages).
    pub recipient: Fingerprint,
    /// Numéro de renouvellement, croissant.
    pub seq: u32,
    /// Date d'émission (secondes Unix).
    pub issued_at: u64,
    /// Échéance (secondes Unix) : après, la clé doit être détruite.
    pub expires_at: u64,
    sig: HybridSignature,
}

impl LeaseGrant {
    fn signed_part(
        key: &LeaseKey,
        issuer: &Fingerprint,
        recipient: &Fingerprint,
        seq: u32,
        issued_at: u64,
        expires_at: u64,
    ) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION)
            .raw(&key.id)
            .raw(&hash256("lease/commit", &[&key.id, key.key.expose()]))
            .raw(&issuer.0)
            .raw(&recipient.0)
            .u32(seq)
            .u64(issued_at)
            .u64(expires_at);
        w.done()
    }

    /// Accorde un bail sur `key` à `recipient`, valable jusqu'à `expires_at`.
    pub fn issue(
        issuer: &IdentityKeyPair,
        recipient: &Fingerprint,
        key: &LeaseKey,
        now: u64,
        expires_at: u64,
    ) -> Result<Self> {
        Self::issue_seq(issuer, recipient, key, 0, now, expires_at)
    }

    fn issue_seq(
        issuer: &IdentityKeyPair,
        recipient: &Fingerprint,
        key: &LeaseKey,
        seq: u32,
        now: u64,
        expires_at: u64,
    ) -> Result<Self> {
        if expires_at <= now {
            return Err(CryptoError::InvalidParams("échéance dans le passé"));
        }
        let fp = issuer.fingerprint();
        let sig = issuer.sign_ctx("lease/grant", &Self::signed_part(key, &fp, recipient, seq, now, expires_at));
        Ok(LeaseGrant { key: key.clone(), issuer: fp, recipient: *recipient, seq, issued_at: now, expires_at, sig })
    }

    /// Renouvelle : même identifiant et même clé, nouvelle échéance, `seq + 1`.
    pub fn renew(&self, issuer: &IdentityKeyPair, now: u64, expires_at: u64) -> Result<Self> {
        if issuer.fingerprint() != self.issuer {
            return Err(CryptoError::FingerprintMismatch);
        }
        let seq = self.seq.checked_add(1).ok_or(CryptoError::CounterExhausted)?;
        Self::issue_seq(issuer, &self.recipient, &self.key, seq, now, expires_at)
    }

    /// Vérifie la signature de l'émetteur et l'échéance.
    pub fn verify(&self, issuer: &IdentityPublic, now: u64) -> Result<()> {
        if issuer.fingerprint() != self.issuer {
            return Err(CryptoError::FingerprintMismatch);
        }
        issuer.verify_ctx(
            "lease/grant",
            &Self::signed_part(&self.key, &self.issuer, &self.recipient, self.seq, self.issued_at, self.expires_at),
            &self.sig,
        )?;
        if self.is_expired(now) { Err(CryptoError::LeaseExpired) } else { Ok(()) }
    }

    /// Vrai si l'échéance est passée : la clé doit être détruite.
    pub fn is_expired(&self, now: u64) -> bool {
        now >= self.expires_at
    }

    /// Vrai si `self` est un renouvellement valable de `old` (même bail, même
    /// clé, numéro supérieur). N'accepter un nouveau bail qu'à cette condition.
    pub fn supersedes(&self, old: &LeaseGrant) -> bool {
        self.key == old.key && self.issuer == old.issuer && self.recipient == old.recipient && self.seq > old.seq
    }

    /// Scelle un message de l'émetteur avant de le ranger.
    pub fn seal(&self, row_id: &[u8], data: &[u8], now: u64) -> Result<Vec<u8>> {
        if self.is_expired(now) {
            return Err(CryptoError::LeaseExpired);
        }
        Ok(self.key.seal(row_id, data))
    }

    /// Rouvre un message ; refuse si le bail est échu.
    pub fn open(&self, row_id: &[u8], sealed: &[u8], now: u64) -> Result<Vec<u8>> {
        if self.is_expired(now) {
            return Err(CryptoError::LeaseExpired);
        }
        self.key.open(row_id, sealed)
    }
}

/// Révocation signée : « détruisez ce bail (ou tous mes baux) maintenant ».
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseRevocation {
    /// Émetteur des baux.
    pub issuer: Fingerprint,
    /// Bail visé ; `None` = tous les baux de cet émetteur.
    pub lease_id: Option<[u8; 16]>,
    /// Date d'émission (secondes Unix).
    pub issued_at: u64,
    sig: HybridSignature,
}

impl LeaseRevocation {
    fn signed_part(issuer: &Fingerprint, lease_id: &Option<[u8; 16]>, issued_at: u64) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION).raw(&issuer.0);
        match lease_id {
            Some(id) => w.u8(1).raw(id),
            None => w.u8(0).raw(&[0u8; 16]),
        };
        w.u64(issued_at);
        w.done()
    }

    /// Révoque un bail précis (`Some(id)`) ou tous (`None`).
    pub fn issue(issuer: &IdentityKeyPair, lease_id: Option<[u8; 16]>, now: u64) -> Self {
        let fp = issuer.fingerprint();
        let sig = issuer.sign_ctx("lease/revoke", &Self::signed_part(&fp, &lease_id, now));
        LeaseRevocation { issuer: fp, lease_id, issued_at: now, sig }
    }

    /// Vérifie que la révocation vient bien de `issuer`.
    pub fn verify(&self, issuer: &IdentityPublic) -> Result<()> {
        if issuer.fingerprint() != self.issuer {
            return Err(CryptoError::FingerprintMismatch);
        }
        issuer.verify_ctx("lease/revoke", &Self::signed_part(&self.issuer, &self.lease_id, self.issued_at), &self.sig)
    }

    /// Vrai si cette révocation (déjà vérifiée) vise `grant`.
    pub fn applies_to(&self, grant: &LeaseGrant) -> bool {
        self.issuer == grant.issuer && self.lease_id.is_none_or(|id| id == grant.key.id)
    }
}

/// Portée d'un ordre d'effacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WipeScope {
    /// Tout ce qui vient de l'émetteur (messages, fichiers, baux, clés).
    Everything,
    /// Seulement une conversation / un salon.
    Conversation([u8; 16]),
}

/// Ordre d'effacement signé (bouton panique) : « effacez tout ce qui vient de
/// moi, daté d'avant `issued_at` ». Appliqué sans confirmation par l'appli
/// officielle. Le rejouer plus tard n'efface rien de plus récent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WipeOrder {
    /// Auteur de l'ordre (seuls SES contenus sont visés).
    pub issuer: Fingerprint,
    /// Destinataire visé ; `None` = quiconque détient des contenus de l'auteur.
    pub recipient: Option<Fingerprint>,
    /// Portée.
    pub scope: WipeScope,
    /// Date de l'ordre (secondes Unix) : borne supérieure de ce qui est effacé.
    pub issued_at: u64,
    /// Identifiant unique de l'ordre.
    pub order_id: [u8; 16],
    sig: HybridSignature,
}

impl WipeOrder {
    fn signed_part(
        issuer: &Fingerprint,
        recipient: &Option<Fingerprint>,
        scope: &WipeScope,
        issued_at: u64,
        order_id: &[u8; 16],
    ) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(VERSION).raw(&issuer.0);
        match recipient {
            Some(r) => w.u8(1).raw(&r.0),
            None => w.u8(0).raw(&[0u8; 32]),
        };
        match scope {
            WipeScope::Everything => w.u8(0).raw(&[0u8; 16]),
            WipeScope::Conversation(id) => w.u8(1).raw(id),
        };
        w.u64(issued_at).raw(order_id);
        w.done()
    }

    /// Émet un ordre d'effacement.
    pub fn issue(issuer: &IdentityKeyPair, recipient: Option<Fingerprint>, scope: WipeScope, now: u64) -> Self {
        let fp = issuer.fingerprint();
        let order_id: [u8; 16] = random_array();
        let sig = issuer.sign_ctx("wipe-order", &Self::signed_part(&fp, &recipient, &scope, now, &order_id));
        WipeOrder { issuer: fp, recipient, scope, issued_at: now, order_id, sig }
    }

    /// Vérifie l'ordre : signé par `issuer`, et adressé à `me` (ou à tous).
    /// Après succès, effacer les contenus de `issuer` dans la portée indiquée,
    /// datés au plus de `issued_at`.
    pub fn verify(&self, issuer: &IdentityPublic, me: &Fingerprint) -> Result<()> {
        if issuer.fingerprint() != self.issuer {
            return Err(CryptoError::FingerprintMismatch);
        }
        issuer.verify_ctx(
            "wipe-order",
            &Self::signed_part(&self.issuer, &self.recipient, &self.scope, self.issued_at, &self.order_id),
            &self.sig,
        )?;
        match &self.recipient {
            Some(r) if r != me => Err(CryptoError::FingerprintMismatch),
            _ => Ok(()),
        }
    }
}
