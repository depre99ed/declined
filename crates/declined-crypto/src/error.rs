//! Erreur unique de la bibliothèque.

/// Toutes les erreurs que peut renvoyer `declined-crypto`.
///
/// Les messages ne contiennent jamais de secret. Pour un déchiffrement raté,
/// l'erreur est volontairement vague ([`CryptoError::Decrypt`]) : on ne dit
/// pas *pourquoi* un message est refusé (pas d'oracle).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    /// Déchiffrement ou authentification refusé (clé fausse, donnée modifiée…).
    #[error("déchiffrement refusé (donnée modifiée ou mauvaise clé)")]
    Decrypt,
    /// Signature hybride invalide (l'une des deux moitiés, ou les deux).
    #[error("signature invalide")]
    InvalidSignature,
    /// Clé publique ou secrète invalide (taille ou contenu).
    #[error("clé invalide")]
    InvalidKey,
    /// Donnée reçue mal formée.
    #[error("donnée mal formée : {0}")]
    Malformed(&'static str),
    /// Version de format inconnue.
    #[error("version de format non prise en charge : {0}")]
    UnsupportedVersion(u8),
    /// Message déjà reçu (rejeu) ou trop ancien.
    #[error("message déjà reçu ou trop ancien (rejeu)")]
    Replay,
    /// Trop de messages manquants d'un coup.
    #[error("trop de messages sautés")]
    TooManySkipped,
    /// Le message appartient à une autre époque, un autre groupe ou une autre clé.
    #[error("époque, groupe ou clé inattendu")]
    WrongEpoch,
    /// L'empreinte ne correspond pas à l'identité attendue.
    #[error("l'identité ne correspond pas à l'empreinte attendue")]
    FingerprintMismatch,
    /// Mot de passe faux (ou fichier modifié).
    #[error("mot de passe incorrect ou fichier modifié")]
    WrongPassword,
    /// Paramètres hors limites (Argon2, tailles…).
    #[error("paramètres invalides : {0}")]
    InvalidParams(&'static str),
    /// Le bail est arrivé à échéance.
    #[error("bail expiré")]
    LeaseExpired,
    /// Objet signé expiré.
    #[error("expiré")]
    Expired,
    /// Code d'invitation illisible ou somme de contrôle fausse.
    #[error("code d'invitation invalide")]
    InvalidInvite,
    /// Bloc de fichier invalide (taille, indice).
    #[error("bloc de fichier invalide : {0}")]
    InvalidChunk(&'static str),
    /// Aucune clé de publication n'est embarquée dans cette compilation.
    #[error("aucune clé de publication embarquée")]
    NoReleaseKey,
    /// Compteur épuisé : il faut changer de clé.
    #[error("compteur épuisé, changer de clé")]
    CounterExhausted,
    /// La session n'est pas dans l'état voulu pour cette opération.
    #[error("état de session invalide : {0}")]
    State(&'static str),
}

/// Raccourci.
pub type Result<T> = core::result::Result<T, CryptoError>;
