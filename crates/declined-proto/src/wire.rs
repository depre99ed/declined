//! Échanges entre appareils (ALPN `declined/msg/1`).
//!
//! Une requête par flux QUIC bidirectionnel : `PeerRequest` → `PeerReply`. Avant le
//! chiffrement de bout en bout, un pair ne peut obtenir que `Bundle` (clés PUBLIQUES et preuve
//! de version). Tout le reste voyage dans `Pairwise` : session hybride propre à chaque paire
//! d'appareils. Même dans un serveur, chaque destinataire reçoit sa propre version chiffrée :
//! pas de clé de groupe, donc rien à renouveler quand quelqu'un part (il ne reçoit plus rien).
//! Le contenu déchiffré est un `AppPayload`.

use serde::{Deserialize, Serialize};

pub type Bytes = Vec<u8>;

/// Taille maximale d'une trame (les fichiers passent par `declined/file/1`).
pub const MAX_FRAME: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct BuildProof {
    pub version: String,
    /// Empreinte du binaire.
    pub build_hash: [u8; 32],
    /// Signature hybride de publication sur `build_hash` (vide si version non officielle).
    pub release_signature: Bytes,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PeerRequest {
    /// Demande les clés publiques de l'appareil ; il faut connaître une invitation en cours
    /// (sinon n'importe qui, relais compris, pourrait relier un appareil à une identité).
    GetBundle { invite: [u8; 16] },
    /// Message d'une session chiffrée (avec poignée de main si c'est le premier).
    Pairwise(Bytes),
    /// Faux message : même taille qu'un vrai, réponse identique, jeté aussitôt.
    Noise(Bytes),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PeerReply {
    Bundle { bundle: Bytes, build: BuildProof },
    /// Reçu, déchiffré et enregistré.
    Ack,
    /// Indéchiffrable : ouvrir une nouvelle session et renvoyer.
    NeedSession,
    /// Pas maintenant (clés de l'expéditeur à revérifier) : garder et réessayer plus tard.
    Later,
    Refused,
}

/// Dépôt en boîte aux lettres, scellé par une clé que le relais n'a jamais (voir
/// `MailboxAddress::secret`) : il ne voit ni qui écrit, ni combien de messages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    /// Accusé par `EnvelopeAck` : tant qu'il n'arrive pas, l'expéditeur garde les messages.
    pub id: [u8; 16],
    /// Faux pour une enveloppe qui ne contient que des accusés : on n'accuse pas un accusé.
    pub wants_ack: bool,
    pub from_node: [u8; 32],
    /// Messages `Pairwise`, dans l'ordre.
    pub items: Vec<Bytes>,
    /// Remplissage d'une fausse enveloppe.
    pub filler: Bytes,
}

/// Une conversation : `space` = MP (`d…`), groupe privé (`g…`) ou serveur (`s…`) ;
/// `chan` = salon, fil, ou l'id du MP / groupe lui-même.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Scope {
    pub space: String,
    pub chan: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailboxAddress {
    /// Descripteur de relais (`url#jeton d'accès`).
    pub relay: String,
    pub relay_node_id: [u8; 32],
    pub mailbox_id: [u8; 32],
    /// Secret partagé avec ce contact uniquement. Deux clés en sont tirées : l'une est montrée
    /// au relais pour avoir le droit de déposer, l'autre scelle l'enveloppe et n'est JAMAIS
    /// envoyée.
    pub secret: [u8; 32],
}

/// Empreinte BLAKE3 d'une petite image (avatar, icône, emoji, décoration).
pub type AssetHash = [u8; 32];

/// Décorations portées : `builtin:<id>` ou `custom:<empreinte hexadécimale>`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Style {
    pub avatar_frame: Option<String>,
    pub profile_effect: Option<String>,
    pub nameplate: Option<String>,
    pub name_style: Option<String>,
    pub banner: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Profile {
    pub username: String,
    pub display_name: String,
    pub bio: String,
    pub pronouns: String,
    pub banner_color: Option<String>,
    pub avatar: Option<AssetHash>,
    pub banner: Option<AssetHash>,
    pub style: Style,
}

/// Carte de visite d'une personne. Toujours transportée signée par son identité
/// (`Signed`), car un membre peut transmettre la carte d'un autre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub revision: u64,
    pub profile: Profile,
    /// Paquet de pré-clés (contient l'identité et le certificat d'appareil).
    pub bundle: Bytes,
    /// Relais où joindre la personne (`url#jeton`), et adresses directes de repli.
    pub relays: Vec<String>,
    pub direct: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Signed {
    pub body: Bytes,
    /// Signature hybride de l'auteur.
    pub sig: Bytes,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InviteResult {
    Ok { server: Option<ServerCard> },
    Used,
    Expired,
    Unknown,
    /// Banni du serveur visé.
    Banned,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerCard {
    pub id: String,
    pub name: String,
    pub icon: Option<AssetHash>,
    pub member_count: u32,
}

/// Où joindre, pour un appel, quelqu'un qui cache son adresse IP : un appareil (le sien, ou un éphémère
/// créé pour l'appel) derrière un relais. `tor` : il ne touche ce relais qu'à travers Tor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallVia {
    pub node: [u8; 32],
    pub relays: Vec<String>,
    pub tor: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VoiceMsg {
    /// Appel privé : ça sonne.
    Ring { video: bool },
    Decline,
    /// Présence dans le vocal + état. Envoyé à chaque changement.
    State { joined_at: i64, mute: bool, deaf: bool, video: bool, streaming: bool, via: Option<CallVia> },
    Leave,
    /// Ma clé d'émission (chacun chiffre avec la sienne ; nouvelle à chaque départ).
    Key { key: Bytes },
    /// Modération (droits vérifiés par chaque appli).
    ServerMute { user: String, muted: bool },
    Disconnect { user: String },
    /// Je joue ce son : chacun joue sa propre copie (`builtin:…`, ou un son du serveur).
    Sound { id: String },
    /// Depuis la 1.3.0 : la modération déplace cette personne vers un autre salon vocal du serveur.
    Move { user: String, to: String },
}

/// Résumé d'un journal : (jour, nombre, empreinte des ids).
pub type Digest = Vec<(u32, u32, [u8; 8])>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AppPayload {
    // --- mise en relation
    Hello { card: Signed, build: BuildProof },
    InviteOpen { invite: [u8; 16], proof: [u8; 32] },
    InviteInfo { invite: [u8; 16], result: InviteResult },
    FriendRequest { invite: [u8; 16], proof: [u8; 32] },
    FriendAccept,
    FriendDecline,
    FriendRemove,
    /// Où me laisser des messages quand je suis absent.
    Mailbox(Option<MailboxAddress>),

    // --- présence
    /// `ghost` : mode fantôme actif, pour le proposer à l'autre.
    Presence { status: u8, custom: Option<Bytes>, recording: bool, ghost: bool },
    Typing { scope: Scope },
    Read { scope: Scope, msg: String },
    /// J'ai ouvert ton message à lecture unique : tu peux l'effacer aussi.
    Opened { scope: Scope, msg: String },
    /// Dépôts relevés et enregistrés.
    EnvelopeAck(Vec<[u8; 16]>),

    // --- messages : opérations de journal (format declined-core)
    /// MP à deux : authentifiées par la session elle-même, non signées (déni plausible).
    DmOps { scope: Scope, ops: Vec<Bytes> },
    /// Nouvelle durée des messages éphémères de notre MP.
    DmEphemeral { seconds: Option<u64> },
    /// Serveurs et groupes : signées, car un membre peut les transmettre à un autre.
    Ops { scope: Scope, ops: Vec<Signed> },

    // --- serveurs et groupes
    ServerOps { server: String, ops: Vec<Signed> },
    ServerJoin { invite: [u8; 16], proof: [u8; 32] },
    /// Cartes des membres.
    Cards { server: String, cards: Vec<Signed> },
    /// Il me manque la carte de ces auteurs pour vérifier leurs signatures.
    CardRequest { server: String, users: Vec<String> },

    // --- synchronisation
    /// `chan` vide = journal du serveur lui-même.
    SyncDigest { scope: Scope, digest: Digest },
    SyncHave { scope: Scope, days: Vec<(u32, Vec<String>)> },

    // --- petites images, par empreinte
    AssetRequest(Vec<AssetHash>),
    Asset(Bytes),

    // --- vie privée
    LeaseGrant(Bytes),
    LeaseRevocation(Bytes),
    Wipe(Bytes),

    // --- appels et fichiers
    Voice { scope: Scope, msg: VoiceMsg },
    /// Le fichier attend dans la boîte aux lettres du destinataire sous cet identifiant.
    FileInMailbox { file: String, blob: [u8; 16], size: u64 },

    /// Commande qui remplace la précédente du même genre (amitié, durée, boîte aux lettres).
    /// `n` ne fait que croître : une ancienne qui arrive en retard est ignorée.
    Dated { n: u64, what: Bytes },
    /// Ligne d'appairage à usage unique : une boîte aux lettres pour toi, sur mon relais.
    RelayGift(String),

    // --- depuis la 1.1.0 : seulement vers un appareil connu pour être au moins de cette version
    /// Un appareil ajouté se présente (ou l'appareil principal présente l'un des siens).
    Device(crate::account::DeviceHello),
    /// J'ai accepté ta liste d'appareils, jusqu'à cette version : ils peuvent tous m'écrire.
    ListSeen(u64),
    /// Entre mes propres appareils : `OwnMsg`.
    Own(Bytes),

    // --- depuis la 1.3.0 : seulement vers un bot, ou vers l'appareil qui vient de lui parler
    /// `extra::BotMsg`.
    Bot(Bytes),
}

/// Requête de fichier (ALPN `declined/file/1`), une par flux. Le fichier est déjà chiffré par
/// blocs ; sans la clé (transmise dans le message chiffré), les octets sont inutiles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRequest {
    pub file: String,
    pub from_chunk: u64,
    /// MAC(clé du fichier, id) : seules les personnes qui ont le message peuvent demander.
    pub proof: [u8; 32],
}

/// Réponse : cet en-tête, puis les blocs scellés à la suite.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FileReply {
    Found { chunk_hashes: Vec<[u8; 32]> },
    NotFound,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let p = AppPayload::Typing { scope: Scope { space: "d1".into(), chan: "d1".into() } };
        assert_eq!(crate::decode::<AppPayload>(&crate::encode(&p).unwrap()).unwrap(), p);
        let r = PeerRequest::Pairwise(vec![1, 2, 3]);
        assert_eq!(crate::decode::<PeerRequest>(&crate::encode(&r).unwrap()).unwrap(), r);
    }
}
