//! État déverrouillé : identité, contacts, conversations, file d'envoi. Tout est synchrone et
//! ne touche jamais au réseau : on y dépose des messages à envoyer (`enqueue`), et le moteur
//! asynchrone (`mod.rs`) les achemine.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use declined_crypto::{DeviceKeyPair, Fingerprint, HybridSignature, IdentityKeyPair, IdentityPublic, LeaseGrant, LeaseKey, PrekeyBundle, Session};
use declined_proto::account::AccountExtra;
use declined_proto::extra::CardExtra;
use declined_proto::wire::*;
use declined_proto::{decode, encode};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, oneshot, Notify};

use super::devices::{device_addr, node_of, uid_of, PeerRec, Shown};
use super::voice::Voice;
use crate::ids;
use crate::channel_log::{ChannelLog, Grants};
use crate::model::*;
use crate::net::NodeId;
use crate::server_state::{ServerLog, ServerOp};
use crate::store::Store;

pub type Uid = String;

/// Erreur destinée à l'interface : un code stable ou une phrase en français.
#[derive(Debug, Clone, PartialEq)]
pub struct Fail(pub String);
pub type Res<T> = Result<T, Fail>;

/// Mon disque a refusé d'enregistrer ce que je voulais envoyer.
pub const NOT_SAVED: &str = "Ce PC n'a pas pu enregistrer ton message (disque plein ?). Il n'est pas parti.";
/// Mon disque a refusé d'enregistrer ce qu'on m'envoie : l'autre doit le garder.
pub const DISK: &str = "disk";
/// Le traitement d'un message a échoué ici : à renvoyer.
pub const FAULT: &str = "fault";
/// Il a échoué trop de fois : ni reçu, ni à renvoyer.
pub const UNREADABLE: &str = "unreadable";

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl From<&str> for Fail {
    fn from(s: &str) -> Self {
        Fail(s.into())
    }
}
macro_rules! fail_from {
    ($($t:ty),*) => { $(impl From<$t> for Fail { fn from(e: $t) -> Self { Fail(e.to_string()) } })* };
}
fail_from!(
    crate::store::StoreError, declined_crypto::CryptoError, postcard::Error, std::io::Error, serde_json::Error,
    crate::net::NetError, crate::channel_log::MsgError, crate::server_state::OpError, image::ImageError
);

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn dm_id(a: &str, b: &str) -> String {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    ids::derive('d', "mp", &[x.as_bytes(), y.as_bytes()])
}

pub(crate) const PAIR_AD: &[u8] = b"declined/pairwise/1";
pub(crate) const OP_CONTEXT: &str = "declined/op/1";
pub(crate) const CARD_CONTEXT: &str = "declined/card/1";
const MAX_SESSIONS: usize = 6;
/// Marge sous la taille maximale d'une trame (chiffrement, poignée de main).
pub const MAX_PAYLOAD: usize = declined_proto::wire::MAX_FRAME - (64 << 10);
const MAX_SEEN_HANDSHAKES: usize = 256;
const MAX_STRANGERS: usize = 256;
/// Un inconnu de passage est oublié au bout de dix minutes.
pub(crate) const STRANGER_LIFE: std::time::Duration = std::time::Duration::from_secs(600);

/// Ce qu'on garde d'une personne.
#[derive(Clone, Serialize, Deserialize)]
pub struct ContactRec {
    pub card: Signed,
    pub rel: Relationship,
    pub since: Option<i64>,
    pub note: String,
    pub official: bool,
    pub version: String,
    pub key_changed: bool,
    pub mailbox: Option<MailboxAddress>,
    /// Révision de MA carte que cette personne a reçue.
    pub sent_rev: u64,
    /// Secret de dépôt que je lui ai donné pour ma boîte aux lettres.
    pub my_token: Option<[u8; 32]>,
    /// Demande d'ami envoyée avec ce code (pour la renvoyer).
    pub invite: Option<([u8; 16], [u8; 32])>,
    /// Dernier numéro de commande envoyé, et derniers reçus par genre (voir `AppPayload::Dated`).
    pub sent_state: u64,
    pub seen_state: [u64; 3],
}

pub struct Contact {
    pub rec: ContactRec,
    pub card: Card,
    /// Ce que sa carte dit en plus (style du pseudo, thème), depuis la 1.0.5.
    pub extra: CardExtra,
    pub identity: IdentityPublic,
    pub node: NodeId,
    pub online: bool,
    pub status: Status,
    pub custom: Option<CustomStatus>,
    pub recording: bool,
    pub ghost: bool,
    /// Inconnu de passage (invitation en cours) : jamais écrit sur le disque.
    pub transient: bool,
    pub seen: Instant,
    /// Ses autres appareils, et la racine qui les autorise.
    pub peer: PeerRec,
    /// Ses appareils reliés en ce moment, et ce que chacun montre.
    pub up: BTreeSet<NodeId>,
    pub shown: BTreeMap<NodeId, Shown>,
}

impl Contact {
    pub fn open(rec: ContactRec) -> Res<Contact> {
        let card: Card = decode(&rec.card.body)?;
        let bundle = PrekeyBundle::from_bytes(&card.bundle)?;
        Ok(Contact {
            node: bundle.cert.node_id,
            identity: bundle.identity,
            extra: declined_proto::extra::after::<Card, CardExtra>(&rec.card.body).unwrap_or_default().checked(),
            card,
            rec,
            online: false,
            status: Status::Offline,
            custom: None,
            recording: false,
            ghost: false,
            transient: false,
            seen: Instant::now(),
            peer: PeerRec::default(),
            up: BTreeSet::new(),
            shown: BTreeMap::new(),
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct SessionBox {
    /// La dernière est celle qui sert à émettre.
    pub list: Vec<Session>,
    pub seen: VecDeque<[u8; 16]>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DmRec {
    pub peer: Uid,
    pub open: bool,
    pub request: bool,
    pub ephemeral: Option<u64>,
}

/// Réglages locaux d'un serveur ou d'un groupe (jamais partagés).
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SpaceRec {
    pub position: i32,
    pub collapsed: BTreeSet<String>,
    pub muted: BTreeSet<String>,
}

pub struct Space {
    pub log: ServerLog,
    pub rec: SpaceRec,
}

/// Résumé d'une conversation : évite de charger son journal en mémoire.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ChanRec {
    pub space: String,
    /// Salon parent si c'est un fil.
    pub parent: Option<String>,
    pub last_at: Option<i64>,
    pub read_at: i64,
    pub read_id: Option<String>,
    pub unread: u32,
    pub mentions: u32,
    /// jour → (nombre d'opérations, ou exclusif de leurs empreintes)
    pub digest: BTreeMap<u32, (u32, u64)>,
    /// Je suis ce fil.
    pub joined: bool,
    pub messages: u32,
}

pub struct LogSlot {
    pub log: ChannelLog,
    pub used: Instant,
}

/// Opération de message telle que rangée (scellée par le bail de son auteur si ce n'est pas moi).
#[derive(Serialize, Deserialize)]
pub struct StoredOp {
    pub body: Vec<u8>,
    pub sig: Vec<u8>,
    pub grants: Grants,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LeaseRec {
    pub author: Uid,
    pub key: LeaseKey,
    /// Millisecondes.
    pub expires_at: i64,
    pub seq: u32,
}

#[derive(Clone)]
pub struct OutItem {
    pub seq: u64,
    pub durable: bool,
    pub payload: Arc<Vec<u8>>,
    /// Message dont l'envoi met à jour l'état affiché.
    pub track: Option<(String, String)>,
    /// Messages dont le texte se trouve dedans : s'ils sont effacés, l'élément l'est aussi.
    pub refs: Vec<String>,
    /// Déposé en boîte aux lettres, accusé attendu (identifiant de l'enveloppe, date).
    pub deposited: Option<([u8; 16], i64)>,
    /// Genre de commande : une nouvelle remplace l'ancienne.
    pub class: Option<u8>,
    /// Appel, effacement : jamais retardé.
    pub urgent: bool,
}

/// Partie enregistrée d'un élément.
#[derive(Serialize, Deserialize)]
pub struct OutRec {
    pub payload: Vec<u8>,
    pub track: Option<(String, String)>,
    pub refs: Vec<String>,
    pub deposited: Option<([u8; 16], i64)>,
    pub class: Option<u8>,
}

/// Suivi d'un message à lecture unique.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct OnceRec {
    pub scope: Option<Scope>,
    pub at: i64,
    /// Écrit par moi : personnes qui l'ont ouvert.
    pub readers: BTreeSet<Uid>,
    /// Ouvert ici : fichiers à détruire à la fermeture, et heure d'ouverture.
    pub files: Vec<String>,
    pub opened_at: Option<i64>,
}

/// Journal de serveur reçu en partie.
pub struct Arriving {
    pub from: Uid,
    pub at: Instant,
    pub ops: Vec<Signed>,
}

/// Commandes dont seule la dernière compte, par genre.
pub fn state_class(p: &AppPayload) -> Option<u8> {
    match p {
        AppPayload::FriendRequest { .. } | AppPayload::FriendAccept | AppPayload::FriendDecline | AppPayload::FriendRemove => Some(0),
        AppPayload::DmEphemeral { .. } => Some(1),
        AppPayload::Mailbox(_) => Some(2),
        _ => None,
    }
}

/// Ce qui reste d'une personne qui a tout effacé.
pub fn erased_profile() -> Profile {
    Profile { username: "efface".into(), display_name: "Compte effacé".into(), ..Default::default() }
}

/// Ce contenu sans le texte d'un message effacé, et les messages qu'il porte encore.
fn without(payload: &[u8], msg: &str) -> Option<(Vec<u8>, Vec<String>)> {
    let mut refs = Vec::new();
    let mut keep = |scope: &Scope, body: &[u8]| {
        let r = super::chat::decode_msg_op(scope, body).map(|o| super::chat::text_refs(&o)).unwrap_or_else(|_| vec![msg.into()]);
        let ok = !r.iter().any(|m| m == msg);
        if ok {
            refs.extend(r);
        }
        ok
    };
    let p = match decode::<AppPayload>(payload).ok()? {
        AppPayload::DmOps { scope, mut ops } => {
            ops.retain(|o| keep(&scope, o));
            (!ops.is_empty()).then_some(AppPayload::DmOps { scope, ops })?
        }
        AppPayload::Ops { scope, mut ops } => {
            ops.retain(|o| keep(&scope, &o.body));
            (!ops.is_empty()).then_some(AppPayload::Ops { scope, ops })?
        }
        _ => return None,
    };
    Some((encode(&p).ok()?, refs))
}

#[derive(Clone, Serialize, Deserialize)]
pub struct InviteRec {
    pub invite: declined_crypto::Invite,
    pub uses: BTreeSet<Uid>,
    pub revoked: bool,
    pub created_at: i64,
    pub channel: Option<String>,
}

/// Ma boîte aux lettres sur un relais.
#[derive(Clone, Serialize, Deserialize)]
pub struct MyMailbox {
    pub relay: String,
    pub node: [u8; 32],
    pub mailbox: [u8; 32],
    /// Prêtée par quelqu'un : son relais n'est pas à moi, il ne doit pas voir mon adresse quand Tor la cache.
    pub lent: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RelayRec {
    /// `url#jeton`
    pub desc: String,
    pub label: String,
    pub mailbox: Option<MyMailbox>,
}

pub type InviteWaiter = oneshot::Sender<InviteResult>;

pub struct State {
    pub store: Store,
    pub identity: IdentityKeyPair,
    pub me: Uid,
    pub device: DeviceKeyPair,
    pub created_at: i64,
    pub profile: Profile,
    pub card_rev: u64,
    pub my_card: Signed,
    /// Mon style de pseudo et mon thème de profil.
    pub my_extra: CardExtra,
    pub status: Status,
    pub custom: Option<CustomStatus>,
    pub settings: Settings,
    pub relays: Vec<RelayRec>,
    pub direct: Vec<String>,
    pub build: BuildProof,
    pub official: bool,
    pub contacts: BTreeMap<Uid, Contact>,
    pub by_node: HashMap<NodeId, Uid>,
    /// Appareils connectés en ce moment.
    pub online_nodes: HashSet<NodeId>,
    /// Liaisons fermées exprès pendant le repos d'un téléphone (voir `nap`).
    pub naps: HashMap<NodeId, super::nap::Nap>,
    /// N'ont pas répondu quand je les ai rappelés, et quand : leur liaison reste ouverte.
    pub light_sleepers: HashMap<NodeId, i64>,
    pub sessions: HashMap<NodeId, SessionBox>,
    pub dms: BTreeMap<String, DmRec>,
    pub spaces: BTreeMap<String, Space>,
    pub chans: BTreeMap<String, ChanRec>,
    pub logs: HashMap<String, LogSlot>,
    pub leases: HashMap<String, LeaseRec>,
    pub my_leases: HashMap<Uid, LeaseGrant>,
    pub invites: BTreeMap<[u8; 16], InviteRec>,
    pub invite_waiters: HashMap<[u8; 16], InviteWaiter>,
    pub assets: HashSet<AssetHash>,
    /// Celles qui bougent (GIF, APNG, WebP animé) : l'interface les fige hors survol.
    pub animated: HashSet<AssetHash>,
    pub outbox: BTreeMap<Uid, VecDeque<OutItem>>,
    pub out_seq: u64,
    /// Personnes dont la file a bougé ; `wake` réveille l'acheminement.
    pub dirty: BTreeSet<Uid>,
    pub wake: Arc<Notify>,
    pub events: broadcast::Sender<CoreEvent>,
    /// Lu jusqu'à (conversation → personne → date), en mémoire seulement.
    pub read_by: HashMap<String, BTreeMap<Uid, i64>>,
    pub delivered: HashMap<String, DeliveryState>,
    pub voice: Voice,
    pub recorders: Vec<String>,
    /// Plus grande heure jamais vue : reculer l'horloge ne prolonge pas un bail.
    pub clock: i64,
    pub clock_warned: bool,
    pub last_backup: Option<i64>,
    pub wanted_files: BTreeSet<String>,
    /// Fichiers complets dont la source n'est plus lisible (déplacée, modifiée) : à reprendre ailleurs.
    /// Avec les blocs qui n'ont pas pu être lus.
    pub lost: HashMap<String, BTreeSet<u64>>,
    /// Téléchargements demandés d'un clic : ils passent avant les autres.
    pub first_files: VecDeque<String>,
    /// Téléchargements annulés par la personne.
    pub paused: HashSet<String>,
    /// Messages dont le traitement a échoué chez moi : combien de fois, et quand.
    pub faults: HashMap<String, (u32, i64)>,
    /// Essais : les prochains messages reçus font échouer leur traitement.
    #[cfg(test)]
    pub trip: u32,
    pub progress: HashMap<String, (TransferState, f32)>,
    /// Serveurs que j'ai demandé à rejoindre, et par qui.
    pub joining: HashMap<String, Uid>,
    /// Images d'un aperçu d'invitation (la personne n'est pas encore un contact).
    pub preview_assets: HashSet<AssetHash>,
    pub bots: super::bots::Bots,
    /// Photos des webhooks vus dans mes MP et groupes (« conversation/personne »).
    pub hook_faces: HashMap<String, Vec<AssetHash>>,
    /// (conversation, personne) → tout ce qu'elle y a daté d'avant ceci a été effacé.
    pub wiped: HashMap<(String, Uid), i64>,
    /// Des lignes effacées traînent encore dans les fichiers de la base.
    pub need_compact: bool,
    /// Dernière demande de complément par personne et serveur (évite les boucles).
    pub asked: HashMap<(Uid, String), Instant>,
    /// Exclusions en cours au dernier contrôle (serveur, personne) : pour réagir quand elles
    /// commencent et quand elles finissent.
    pub timed_out: BTreeSet<(String, Uid)>,
    /// Journal d'un serveur en cours d'arrivée, et cartes demandées.
    pub arriving: HashMap<String, Arriving>,
    /// Opérations refusées (salon → opération → jour, refus définitif), pour ne pas les redemander.
    pub refused: HashMap<String, HashMap<String, (u32, bool)>>,
    /// Personnes dont j'ouvre le code d'invitation : leurs images peuvent dépasser la limite des inconnus.
    pub opening: HashMap<Uid, Instant>,
    pub missing_cards: HashSet<(Uid, String)>,
    /// Conversations cachées, et le code qui les montre (sel, empreinte).
    pub hidden: BTreeSet<String>,
    pub hidden_code: Option<([u8; 16], [u8; 32])>,
    pub hidden_open: bool,
    /// Conversations cachées rouvertes comme neuves depuis la liste d'amis : ce qui s'y écrit depuis reste
    /// visible jusqu'au verrouillage (un message qui disparaît aussitôt trahirait la conversation).
    pub blank_since: HashMap<String, i64>,
    /// Identité séparée (voir personas.rs) : ne donne jamais ses adresses.
    pub persona: bool,
    /// Un relais va arriver (celui de l'invitation) : cachée dès la première seconde, sans attendre.
    pub expects_relay: bool,
    /// Lectures uniques ouvertes ici, ou écrites par moi et pas encore lues par tous.
    pub once: HashMap<String, OnceRec>,
    /// Capsules en attente, par identifiant de leur carte.
    pub capsules: BTreeMap<String, super::capsules::CapsuleRec>,
    /// Octets servis à chacun sur demande dans la minute en cours.
    pub served: HashMap<Uid, (Instant, usize)>,
    /// Heure à laquelle ce qu'on est en train de lire était déjà arrivé, si c'est avant maintenant.
    pub arrived: Option<i64>,
    /// Sondage pas encore reçu → votes déjà là. En mémoire seulement : la comparaison des journaux les rend.
    pub early_votes: HashMap<String, Vec<super::polls::EarlyVote>>,
    /// Personnes reconnectées dont les dépôts non accusés seront renvoyés en direct.
    pub recheck: HashMap<Uid, Instant>,
    /// Reconnectées alors que l'ancienne connexion vivait encore : sont-elles toujours dans leur appel ?
    pub voice_doubt: HashSet<Uid>,
    /// Les jetons de ma boîte aux lettres sont à déclarer au relais.
    pub tokens_dirty: bool,
    /// Boîtes offertes sur mon relais : personne → (date de l'offre, son appareil).
    pub gifts: BTreeMap<Uid, (i64, NodeId)>,
    /// Offre reçue, à accepter : (de qui, ligne d'appairage).
    pub gift: Option<(Uid, String)>,
    /// Salons et serveurs muets pour un temps : fin de chacun.
    pub mute_until: BTreeMap<String, i64>,
    /// Demandes d'ami refusées, avec le code présenté : il ne me relancera pas.
    pub declined: HashSet<([u8; 16], Uid)>,
    /// Mes autres appareils. Absent tant que je n'en ai jamais ajouté : rien ne change alors.
    pub account: Option<super::own::Account>,
    /// Liaisons à fermer : appareils retirés.
    pub hang_up: Vec<NodeId>,
    /// Mots comparés et amitiés finies (voir `doors.rs`).
    pub trust: BTreeMap<Uid, super::doors::TrustRec>,
    pub strays: HashMap<NodeId, Uid>,
    /// Ce coffre doit disparaître (appareil retiré, ou panique depuis un autre de mes appareils).
    pub erase: Option<super::own::Erase>,
    /// Réveille la coque quand `erase` est posé.
    pub erased: Arc<Notify>,
    /// Essais : se conduit comme une 1.0.6, qui ne lit pas la suite d'une carte.
    #[cfg(test)]
    pub as_1_0_6: bool,
}

impl State {
    /// Heure d'arrivée de ce qu'on lit : maintenant, ou celle du dépôt dans ma boîte aux lettres (donnée par
    /// mon relais). L'expéditeur n'y peut rien.
    pub fn arrival(&self) -> i64 {
        let now = now_ms();
        self.arrived.unwrap_or(now).min(now)
    }

    pub fn emit(&self, e: CoreEvent) {
        // Rien ne trahit une conversation cachée : ni message, ni appel, ni notification.
        if self.hides(&e) {
            return;
        }
        let _ = self.events.send(e);
    }

    pub fn toast(&self, level: &str, text: impl Into<String>) {
        self.emit(CoreEvent::Toast { level: level.into(), text: text.into() });
    }

    // ------------------------------------------------------------ ma carte

    /// Reconstruit et signe ma carte (profil, clés, relais) ; elle repart à tous mes contacts.
    pub fn refresh_card(&mut self) -> Res<()> {
        self.card_rev = self.card_rev.max(now_ms() as u64) + 1;
        self.refresh_hello()?;
        if !self.is_main() {
            // La carte du compte est celle de l'appareil principal, seul à l'écrire : deux auteurs se
            // disputeraient son numéro de révision et ses pré-clés.
            self.store.put("profile", &self.profile)?;
            self.store.put("profile_extra", &self.my_extra)?;
            self.store.put("card", &(self.card_rev, &self.my_card))?;
            for uid in self.everyone() {
                self.greet(&uid);
            }
            return Ok(());
        }
        let card = Card {
            revision: self.card_rev,
            profile: self.profile.clone(),
            bundle: self.device.prekey_bundle(&self.identity).to_bytes(),
            // Mêmes bornes que chez ceux qui la reçoivent (`learn_card`).
            relays: self.relays.iter().map(|r| r.desc.clone()).filter(|r| r.len() <= 400).take(3).collect(),
            direct: self.direct.iter().filter(|r| r.len() <= 400).take(4).cloned().collect(),
        };
        let mut body = encode(&card)?;
        // Le compte vient après le style : celui-ci est alors toujours écrit, même vide.
        let account = self.account.as_ref().map(|a| AccountExtra { root: a.root_public.clone(), list: a.announced.clone() });
        if self.my_extra != CardExtra::default() || account.is_some() {
            body.extend(declined_proto::extra::tail(&self.my_extra));
        }
        if let Some(a) = account {
            body.extend(declined_proto::extra::tail(&a));
        }
        let sig = self.identity.sign_with_context(CARD_CONTEXT, &body).as_bytes().to_vec();
        self.my_card = Signed { body, sig };
        self.store.put("profile", &self.profile)?;
        self.store.put("profile_extra", &self.my_extra)?;
        self.store.put("card", &(self.card_rev, &self.my_card))?;
        for uid in self.everyone() {
            self.greet(&uid);
        }
        Ok(())
    }

    /// Toutes les personnes avec qui je partage quelque chose.
    pub fn everyone(&self) -> Vec<Uid> {
        let mut s: BTreeSet<Uid> = self
            .contacts
            .iter()
            .filter(|(_, c)| matches!(c.rec.rel, Relationship::Friend | Relationship::PendingIn | Relationship::PendingOut))
            .map(|(u, _)| u.clone())
            .collect();
        for sp in self.spaces.values() {
            s.extend(sp.log.state().members.keys().cloned());
        }
        s.extend(self.dms.values().filter(|d| !d.request && !self.parted(&d.peer)).map(|d| d.peer.clone()));
        s.remove(&self.me);
        s.retain(|u| self.contacts.get(u).is_some_and(|c| c.rec.rel != Relationship::Blocked));
        s.into_iter().collect()
    }

    /// Envoie ma carte et ma preuve de version à ceux de ses appareils qui n'ont pas la dernière.
    pub fn greet(&mut self, uid: &str) {
        let Some(c) = self.contacts.get(uid) else { return };
        // Mes appareils ajoutés ne se présentent qu'à qui les attend : ailleurs, ils passeraient pour une clé volée.
        if !self.is_main() && !self.is_known_by(uid) {
            return;
        }
        let (rev, main) = (self.card_rev, c.node);
        let late: Vec<NodeId> = std::iter::once((main, c.rec.sent_rev)).chain(c.peer.devices.iter().filter(|d| d.hello.is_some()).map(|d| (d.node, d.sent_rev))).filter(|d| d.1 < rev).map(|d| d.0).collect();
        if late.is_empty() {
            return;
        }
        let p = match (self.is_main(), self.account.as_ref().and_then(|a| a.hello.clone())) {
            (true, _) => AppPayload::Hello { card: self.my_card.clone(), build: self.build.clone() },
            (false, Some(h)) => AppPayload::Device(h),
            (false, None) => return,
        };
        for n in late {
            if let Some(c) = self.contacts.get_mut(uid) {
                if n == main {
                    c.rec.sent_rev = rev;
                } else if let Some(d) = c.peer.device_mut(&n) {
                    d.sent_rev = rev;
                }
            }
            self.enqueue(&device_addr(uid, &n), &p, true, None);
        }
        self.save_contact(uid);
        self.save_peer(uid);
    }

    /// Il faudra se représenter à cette personne (elle a pu tout oublier).
    pub fn regreet(&mut self, uid: &str, node: &NodeId) {
        if let Some(c) = self.contacts.get_mut(uid) {
            if c.node == *node {
                c.rec.sent_rev = 0;
            } else if let Some(d) = c.peer.device_mut(node) {
                d.sent_rev = 0;
            }
        }
    }

    // ------------------------------------------------------------ contacts

    pub fn save_contact(&self, uid: &str) {
        if let Some(c) = self.contacts.get(uid).filter(|c| !c.transient) {
            if let Err(e) = self.store.put_record("contact", uid, &c.rec) {
                tracing::error!("contact : {e}");
            }
        }
    }

    /// Carte à transmettre à un tiers. De quelqu'un qui a tout effacé, il ne reste que les clés :
    /// il les faut encore pour vérifier ses anciennes opérations dans un serveur.
    pub fn card_to_share(&self, uid: &str) -> Option<Signed> {
        if uid == self.me {
            return Some(self.my_card.clone());
        }
        let c = self.contacts.get(uid)?;
        if !c.rec.card.sig.is_empty() {
            return Some(c.rec.card.clone());
        }
        if encode(&c.card.profile).ok()? != encode(&erased_profile()).ok()? {
            return None;
        }
        let stub = Card { revision: 0, profile: erased_profile(), bundle: c.card.bundle.clone(), relays: Vec::new(), direct: Vec::new() };
        Some(Signed { body: encode(&stub).ok()?, sig: Vec::new() })
    }

    /// Range une carte signée. Vérifie la signature et la révision. Renvoie la personne.
    ///
    /// `via` : l'appareil qui me l'a présentée lui-même ; `None` si quelqu'un d'autre la transmet. Une
    /// fois la racine d'une personne épinglée, sa carte n'est crue que de son appareil principal : qui n'a
    /// que sa clé d'identité pourrait sinon en publier une au numéro énorme, et plus aucune vraie carte
    /// (donc plus aucun retrait d'appareil) ne passerait.
    pub fn learn_card(&mut self, signed: &Signed, expect: Option<&str>, transient: bool, via: Option<NodeId>) -> Res<Uid> {
        let card: Card = decode(&signed.body)?;
        let bundle = PrekeyBundle::from_bytes(&card.bundle)?;
        let uid = bundle.identity.fingerprint().to_hex();
        if expect.is_some_and(|e| e != uid) {
            return Err("carte d'une autre personne".into());
        }
        if uid == self.me {
            return Ok(uid);
        }
        if card.relays.len() > 3 || card.direct.len() > 4 || card.relays.iter().chain(&card.direct).any(|r| r.len() > 400) {
            return Err("trop d'adresses".into());
        }
        // Un appareil n'appartient qu'à une personne (le certificat prouve son accord).
        if self.by_node.get(&bundle.cert.node_id).is_some_and(|u| *u != uid) {
            return Err("appareil déjà connu sous une autre identité".into());
        }
        if via.is_some_and(|n| n != bundle.cert.node_id) {
            return Err("carte d'un autre appareil".into());
        }
        let account = super::devices::account_of(signed);
        #[cfg(test)]
        let account = account.filter(|_| !self.as_1_0_6);
        // Une carte arrivée par quelqu'un d'autre a pu être forgée avec un numéro énorme : celle que l'appareil
        // principal présente lui-même la remplace, quel que soit son numéro.
        let stale = self.contacts.get(&uid).is_some_and(|c| card.revision <= c.card.revision && !(c.peer.relayed && via == Some(c.node) && card.revision != c.card.revision));
        if stale && account.is_none() {
            return Ok(uid);
        }
        if signed.sig.is_empty() {
            // Compte effacé : rien que ses clés, qui se prouvent seules (l'identifiant est leur
            // empreinte, le certificat est signé). Aucun autre contenu n'est cru sans signature.
            let blank = card.revision == 0 && account.is_none() && card.relays.is_empty() && card.direct.is_empty() && encode(&card.profile)? == encode(&erased_profile())?;
            if !blank {
                return Err("carte non signée".into());
            }
        } else {
            bundle.identity.verify_with_context(CARD_CONTEXT, &signed.body, &HybridSignature::from_bytes(&signed.sig)?)?;
        }
        if let Some(c) = self.contacts.get(&uid) {
            let pinned = c.peer.pin.as_ref().map(|p| p.root.clone());
            let main = c.node == bundle.cert.node_id;
            if let Some(root) = pinned {
                // L'appareil d'abord, la racine ensuite : la racine et la liste sont publiques, un voleur les recopie
                // telles quelles à côté de SON certificat. Un autre appareil principal que celui que je connais n'est
                // donc jamais cru, quoi que dise la suite de la carte ; la vraie reste, et rien n'est à revérifier.
                if !main {
                    return self.identity_misused(&uid);
                }
                match &account {
                    Some(a) if a.root == root => self.update_account(&uid, a, via)?,
                    // Une autre racine : seul son appareil principal en personne peut la proposer (restauration d'un
                    // vieux fichier de secours), et elle attendra les mots.
                    Some(_) if via.is_none() => return self.identity_misused(&uid),
                    _ => {}
                }
                if stale || via.is_none() {
                    return Ok(uid);
                }
            } else if stale {
                if let Some(a) = &account {
                    self.note_origin(&uid, via);
                    self.pin_account(&uid, a, via)?;
                }
                return Ok(uid);
            }
        }
        bundle.verify()?;
        check_profile(&card.profile)?;
        if transient && !self.contacts.contains_key(&uid) {
            self.make_room();
        }
        let old = self.contacts.remove(&uid);
        let mut rec = match &old {
            Some(o) => o.rec.clone(),
            None => ContactRec {
                card: signed.clone(),
                rel: Relationship::None,
                since: None,
                note: String::new(),
                official: true,
                version: String::new(),
                key_changed: false,
                mailbox: None,
                sent_rev: 0,
                my_token: None,
                invite: None,
                sent_state: 0,
                seen_state: [0; 3],
            },
        };
        rec.card = signed.clone();
        if let Some(o) = &old {
            let before = PrekeyBundle::from_bytes(&o.card.bundle)?;
            // Même identité mais autre appareil : restauration d'une sauvegarde… ou vol de clé.
            let changed = before.cert != bundle.cert;
            if changed && o.card.revision > 0 && !o.transient {
                rec.key_changed = true;
            }
            let other_root = o.peer.pin.as_ref().is_some_and(|p| account.as_ref().is_some_and(|a| a.root != p.root));
            rec.key_changed |= other_root;
            if changed {
                // Il a oublié mes appareils avec ses anciennes clés : il faudra se représenter.
                self.forget_met(&o.node);
                rec.sent_rev = 0;
            }
            self.by_node.remove(&o.node);
        }
        let mut c = Contact::open(rec)?;
        if let Some(o) = old {
            (c.online, c.status, c.custom, c.recording) = (o.online, o.status, o.custom, o.recording);
            c.transient = o.transient && transient;
            (c.peer, c.up, c.shown) = (o.peer, o.up, o.shown);
            if o.node != c.node {
                c.up.remove(&o.node);
                c.merge_presence();
            }
        } else {
            c.transient = transient;
        }
        self.by_node.insert(c.node, uid.clone());
        let wanted: Vec<_> = profile_assets(&c.card.profile).into_iter().filter(|h| !self.assets.contains(h)).collect();
        self.contacts.insert(uid.clone(), c);
        self.save_contact(&uid);
        self.note_origin(&uid, via);
        if let Some(a) = &account {
            // Une liste refusée ne fait pas perdre la carte : on ne parlera qu'à l'appareil principal.
            if let Err(e) = self.pin_account(&uid, a, via) {
                tracing::warn!("appareils refusés : {e}");
            }
        }
        if !wanted.is_empty() && !transient {
            self.enqueue(&uid, &AppPayload::AssetRequest(wanted), true, None);
        }
        self.emit_user(&uid);
        self.contact_changed(&uid);
        Ok(uid)
    }

    /// Retient si la carte rangée vient de l'appareil principal en personne ou de quelqu'un d'autre.
    fn note_origin(&mut self, uid: &str, via: Option<NodeId>) {
        let Some(c) = self.contacts.get_mut(uid) else { return };
        let relayed = via != Some(c.node);
        if c.peer.relayed != relayed {
            c.peer.relayed = relayed;
            self.save_peer(uid);
        }
    }

    /// Quelqu'un se sert de son identité depuis un appareil que sa racine n'autorise pas. Je connais déjà le vrai
    /// par sa clé réseau et sa racine : on alerte, sans bloquer. Bloquer donnerait au voleur le moyen de couper
    /// la conversation autant de fois qu'il veut, et comparer les mots n'apprendrait rien (ils sont justes).
    fn identity_misused(&mut self, uid: &str) -> Res<Uid> {
        const AGAIN: std::time::Duration = std::time::Duration::from_secs(3600);
        let k = (uid.to_string(), "identité volée".to_string());
        // Une conversation cachée ne se trahit pas par son nom.
        if !self.is_hidden(&dm_id(&self.me, uid)) && self.asked.get(&k).is_none_or(|t| t.elapsed() > AGAIN) {
            self.asked.insert(k, Instant::now());
            let name = self.name_of(uid);
            self.toast("warning", format!("Quelqu'un utilise l'identité de {name} sur un appareil que {name} n'a pas autorisé. Rien n'est passé. Préviens {name} : un de ses appareils a peut-être été volé."));
        }
        Err("racine ou appareil principal inattendu".into())
    }

    /// Oublie les inconnus de passage trop anciens (et, si besoin, le plus ancien).
    pub fn make_room(&mut self) {
        self.opening.retain(|_, t| t.elapsed() < STRANGER_LIFE);
        let mut v: Vec<(Instant, Uid)> = self.contacts.iter().filter(|(u, c)| c.transient && !self.opening.contains_key(*u)).map(|(u, c)| (c.seen, u.clone())).collect();
        v.sort();
        let extra = (v.len() + 1).saturating_sub(MAX_STRANGERS);
        for (i, (t, u)) in v.into_iter().enumerate() {
            if i < extra || t.elapsed() > STRANGER_LIFE {
                if let Some(c) = self.contacts.remove(&u) {
                    for n in c.nodes() {
                        self.by_node.remove(&n);
                        self.sessions.remove(&n);
                        self.outbox.remove(&device_addr(&u, &n));
                    }
                }
                self.outbox.remove(&u);
            }
        }
    }

    /// Première approche par un code d'invitation : on n'a que les clés (vérifiées contre le
    /// code), pas encore le profil. La vraie carte signée la remplacera.
    pub fn learn_bundle(&mut self, bundle: &PrekeyBundle, relays: Vec<String>, direct: Vec<String>) -> Res<Uid> {
        let uid = bundle.identity.fingerprint().to_hex();
        if uid == self.me {
            return Err("C'est ton propre code.".into());
        }
        if self.contacts.contains_key(&uid) {
            return Ok(uid);
        }
        if self.by_node.contains_key(&bundle.cert.node_id) {
            return Err("appareil déjà connu sous une autre identité".into());
        }
        self.make_room();
        let card = Card { revision: 0, profile: Profile::default(), bundle: bundle.to_bytes(), relays, direct };
        let mut c = Contact::open(ContactRec {
            card: Signed { body: encode(&card)?, sig: Vec::new() },
            rel: Relationship::None,
            since: None,
            note: String::new(),
            official: true,
            version: String::new(),
            key_changed: false,
            mailbox: None,
            sent_rev: 0,
            my_token: None,
            invite: None,
            sent_state: 0,
            seen_state: [0; 3],
        })?;
        c.transient = true;
        self.by_node.insert(c.node, uid.clone());
        self.contacts.insert(uid.clone(), c);
        Ok(uid)
    }

    /// Un inconnu devient quelqu'un à garder.
    pub fn keep(&mut self, uid: &str) {
        if let Some(c) = self.contacts.get_mut(uid) {
            c.transient = false;
        }
        self.save_contact(uid);
        self.save_peer(uid);
        for n in self.contacts.get(uid).map(|c| c.nodes().collect::<Vec<_>>()).unwrap_or_default() {
            let _ = self.save_sessions(&n);
        }
        self.contact_changed(uid);
        let wanted: Vec<_> = self
            .contacts
            .get(uid)
            .map(|c| profile_assets(&c.card.profile).into_iter().filter(|h| !self.assets.contains(h)).collect())
            .unwrap_or_default();
        if !wanted.is_empty() {
            self.enqueue(uid, &AppPayload::AssetRequest(wanted), true, None);
        }
    }

    pub fn identity_of(&self, uid: &str) -> Option<IdentityPublic> {
        if uid == self.me { Some(self.identity.public()) } else { self.contacts.get(uid).map(|c| c.identity.clone()) }
    }

    pub fn fingerprint(&self) -> Fingerprint {
        self.identity.fingerprint()
    }

    /// Puis-je échanger du contenu avec cette personne ?
    pub fn can_talk(&self, uid: &str) -> Res<()> {
        let c = self.contacts.get(uid).ok_or(Fail::from("personne inconnue"))?;
        if c.rec.rel == Relationship::Blocked {
            return Err("blocked".into());
        }
        if c.rec.key_changed {
            return Err("La clé de cette personne a changé : revérifie les mots avant de continuer.".into());
        }
        if !c.rec.official {
            return Err("not_official".into());
        }
        Ok(())
    }

    // ------------------------------------------------------------ sessions

    fn load_sessions(&mut self, node: NodeId) -> &mut SessionBox {
        let store = &self.store;
        self.sessions
            .entry(node)
            .or_insert_with(|| store.get_record("session", &hex::encode(node)).ok().flatten().unwrap_or_default())
    }

    fn save_sessions(&self, node: &NodeId) -> Res<()> {
        // Rien d'un inconnu de passage n'est écrit sur le disque.
        if !self.is_own(node) && self.by_node.get(node).and_then(|u| self.contacts.get(u)).is_none_or(|c| c.transient) {
            return Ok(());
        }
        if let Some(b) = self.sessions.get(node) {
            self.store.put_record("session", &hex::encode(node), b)?;
        }
        Ok(())
    }

    pub fn has_session(&mut self, node: NodeId) -> bool {
        !self.load_sessions(node).list.is_empty()
    }

    /// Ouvre une session neuve À CÔTÉ des anciennes : ce qui est encore en route avec elles
    /// reste lisible. `key` : une file d'envoi, donc un appareil précis.
    pub fn open_session(&mut self, key: &str) -> Res<()> {
        let d = self.dest(key).ok_or(Fail::from("personne inconnue"))?;
        let bundle = PrekeyBundle::from_bytes(&d.bundle)?;
        if bundle.identity.fingerprint().to_hex() != d.uid || bundle.cert.node_id != d.node {
            return Err("identité inattendue".into());
        }
        let s = Session::initiate(&self.identity, &self.device, &bundle)?;
        let b = self.load_sessions(d.node);
        b.list.push(s);
        if b.list.len() > MAX_SESSIONS {
            b.list.remove(0);
        }
        Ok(())
    }

    /// Chiffre pour un appareil d'une personne. L'état est écrit sur le disque AVANT de rendre
    /// le chiffré (sinon une coupure ferait réutiliser une clé).
    pub fn encrypt_for(&mut self, key: &str, payload: &[u8]) -> Res<(NodeId, Vec<u8>)> {
        let d = self.dest(key).ok_or(Fail::from("personne inconnue"))?;
        // La session doit être avec CETTE personne, pas seulement avec cet appareil.
        let ok = self.load_sessions(d.node).list.last().is_some_and(|s| s.peer_identity().fingerprint().to_hex() == d.uid);
        if !ok {
            self.open_session(key)?;
        }
        let b = self.load_sessions(d.node);
        let ct = b.list.last_mut().ok_or(Fail::from("session"))?.encrypt(payload, PAIR_AD)?;
        self.save_sessions(&d.node)?;
        Ok((d.node, ct))
    }

    /// Déchiffre ce qui vient de l'appareil `node`. `Err` : il faut une nouvelle session.
    /// Le repère en tête du message désigne la session ; on n'en essaie pas d'autre.
    pub fn decrypt_from(&mut self, node: NodeId, ct: &[u8]) -> Res<(Uid, Vec<u8>)> {
        if declined_crypto::order::is_order(ct) {
            // Ordre d'effacement préparé d'avance : rien d'autre ne passe par là, et c'est sa signature
            // qui dit de qui il vient.
            let pt = declined_crypto::order::open(&self.device, ct)?;
            let uid = self.by_node.get(&node).cloned().ok_or(Fail::from("inconnu"))?;
            return match decode::<AppPayload>(&pt)? {
                AppPayload::Wipe(_) => Ok((uid, pt)),
                _ => Err("ordre inattendu".into()),
            };
        }
        let tag = Session::tag_of(ct)?;
        self.load_sessions(node);
        let b = self.sessions.get_mut(&node).ok_or(Fail::from("session"))?;
        if let Some(i) = b.list.iter().position(|s| s.tag() == tag) {
            let pt = b.list[i].decrypt(ct, PAIR_AD)?;
            let uid = b.list[i].peer_identity().fingerprint().to_hex();
            // La dernière session qui a servi à recevoir devient celle d'émission :
            // si les deux côtés en ont ouvert une en même temps, ils convergent.
            let s = b.list.remove(i);
            b.list.push(s);
            self.save_sessions(&node)?;
            return Ok((uid, pt));
        }
        if !Session::is_handshake_message(ct) {
            return Err("session inconnue".into());
        }
        let hs = Session::handshake_id_of(ct)?;
        if b.seen.contains(&hs) {
            return Err("poignée de main déjà vue".into());
        }
        let (s, pt) = Session::respond_with_ad(&self.identity, &self.device, ct, PAIR_AD)?;
        if s.peer_device().node_id != node {
            return Err("l'appareil ne correspond pas à son certificat".into());
        }
        let uid = s.peer_identity().fingerprint().to_hex();
        if self.by_node.get(&node).is_some_and(|known| *known != uid) {
            return Err("identité inattendue pour cet appareil".into());
        }
        b.seen.push_back(hs);
        if b.seen.len() > MAX_SEEN_HANDSHAKES {
            b.seen.pop_front();
        }
        b.list.push(s);
        if b.list.len() > MAX_SESSIONS {
            b.list.remove(0);
        }
        self.save_sessions(&node)?;
        Ok((uid, pt))
    }

    // ------------------------------------------------------------ file d'envoi

    /// Dépose un message pour quelqu'un. `durable` : gardé jusqu'à remise (sinon, n'a de sens
    /// que si la personne est connectée maintenant). `to` : une personne, donc chacun de ses appareils,
    /// ou l'un d'eux seulement (`device_addr`).
    pub fn enqueue(&mut self, to: &str, p: &AppPayload, durable: bool, track: Option<(String, String)>) {
        self.enqueue_with(to, p, durable, track, Vec::new());
    }

    pub fn enqueue_with(&mut self, to: &str, p: &AppPayload, durable: bool, track: Option<(String, String)>, refs: Vec<String>) {
        let uid = uid_of(to);
        if uid == self.me {
            // À moi, seulement un appareil précis, avec le message que l'appelant a choisi pour lui.
            if let Some(d) = node_of(to).filter(|n| self.is_own(n)) {
                self.push_item(&device_addr(uid, &d), p, None, durable, track, refs);
            }
            return;
        }
        let Some(c) = self.contacts.get(uid) else { return };
        if c.rec.rel == Relationship::Blocked && !matches!(p, AppPayload::Wipe(_) | AppPayload::LeaseRevocation(_)) {
            return;
        }
        if !durable && c.rec.key_changed {
            return;
        }
        if !self.is_main() {
            // Un appareil ajouté n'écrit qu'à ceux qui le connaissent ; pour les autres, l'appareil principal s'en charge.
            let ok = if node_of(to).is_some() { self.is_known_by(uid) } else { self.reaches(uid) };
            if !ok {
                if durable {
                    self.send_through_main(&[uid.to_string()], p, track, refs);
                }
                return;
            }
        }
        let keys = self.queues(to);
        if !durable && !keys.iter().any(|k| self.is_up(k)) {
            return;
        }
        let class = state_class(p);
        let mut dated = None;
        if let (Some(_), Ok(what)) = (class, encode(p)) {
            let tick = if self.account.is_some() { self.tick() } else { now_ms() as u64 };
            if let Some(c) = self.contacts.get_mut(uid) {
                c.rec.sent_state = c.rec.sent_state.max(tick) + 1;
                dated = Some(AppPayload::Dated { n: c.rec.sent_state, what });
            }
            self.save_contact(uid);
        }
        for k in keys {
            if let Some(class) = class {
                self.drop_class(&k, class);
            }
            if durable || self.is_up(&k) {
                self.push_item(&k, dated.as_ref().unwrap_or(p), class, durable, track.clone(), refs.clone());
            }
        }
    }

    /// `key` : la file d'un appareil.
    pub(super) fn push_item(&mut self, key: &str, p: &AppPayload, class: Option<u8>, durable: bool, track: Option<(String, String)>, refs: Vec<String>) {
        let payload = match encode(p) {
            Ok(b) if b.len() <= MAX_PAYLOAD => Arc::new(b),
            Ok(b) => return tracing::error!("message trop gros ({} octets)", b.len()),
            Err(e) => return tracing::error!("encodage : {e}"),
        };
        self.out_seq += 1;
        let urgent = matches!(p, AppPayload::Voice { .. } | AppPayload::Wipe(_) | AppPayload::LeaseRevocation(_));
        let item = OutItem { seq: self.out_seq, durable, payload, track, refs, deposited: None, class, urgent };
        let transient = self.contacts.get(uid_of(key)).is_some_and(|c| c.transient);
        if durable && !transient {
            self.save_out(key, &item);
        }
        self.outbox.entry(key.into()).or_default().push_back(item);
        self.dirty.insert(key.into());
        self.wake.notify_one();
    }

    /// Retire les commandes en attente d'un genre donné, déposées ou non.
    pub fn drop_class(&mut self, uid: &str, class: u8) {
        let old: Vec<u64> = self.outbox.get(uid).into_iter().flatten().filter(|i| i.class == Some(class)).map(|i| i.seq).collect();
        for s in old {
            self.sent(uid, s, false);
        }
    }

    pub fn save_out(&self, uid: &str, i: &OutItem) {
        let r = OutRec { payload: i.payload.to_vec(), track: i.track.clone(), refs: i.refs.clone(), deposited: i.deposited, class: i.class };
        if let Err(e) = self.store.put_record("outbox", &format!("{uid}/{:016x}", i.seq), &r) {
            tracing::error!("file d'envoi : {e}");
        }
    }

    /// Un élément est parti : `delivered` (enregistré chez l'autre) ou abandonné.
    pub fn sent(&mut self, uid: &str, seq: u64, delivered: bool) {
        let Some(q) = self.outbox.get_mut(uid) else { return };
        let Some(i) = q.iter().position(|x| x.seq == seq) else { return };
        let item = q.remove(i).expect("présent");
        if q.is_empty() {
            self.outbox.remove(uid);
        }
        if item.durable {
            let _ = self.store.delete_record("outbox", &format!("{uid}/{seq:016x}"));
        }
        if delivered {
            self.after_delivery(uid, &item.payload);
        }
        // Remis à un autre de MES appareils : parti, mais pas encore chez la personne.
        if let (Some((chan, msg)), true) = (&item.track, delivered && uid_of(uid) == self.me) {
            self.set_delivery(chan, msg, DeliveryState::Sent);
            return;
        }
        if let (Some((chan, msg)), true) = (item.track, delivered) {
            // Pour que la coche soit encore juste au prochain lancement. Seul le dernier message en montre une.
            if self.dms.contains_key(&chan) {
                let _ = self.store.put_record("delivered", &chan, &msg);
            }
            self.set_delivery(&chan, &msg, DeliveryState::Delivered);
        }
    }

    /// Des éléments attendent dans la boîte aux lettres : on les garde jusqu'à l'accusé.
    pub fn deposited(&mut self, uid: &str, seqs: &[u64], envelope: [u8; 16], wants_ack: bool) {
        if !wants_ack {
            seqs.iter().for_each(|s| self.sent(uid, *s, false));
            return;
        }
        let mut tracks = Vec::new();
        let mut items = Vec::new();
        for i in self.outbox.get_mut(uid).into_iter().flatten().filter(|i| seqs.contains(&i.seq)) {
            i.deposited = Some((envelope, now_ms()));
            tracks.extend(i.track.clone());
            items.push(i.clone());
        }
        for i in &items {
            self.save_out(uid, i);
        }
        for (chan, msg) in tracks {
            self.set_delivery(&chan, &msg, DeliveryState::Sent);
        }
    }

    pub fn envelope_acked(&mut self, uid: &str, ids: &[[u8; 16]]) {
        let seqs: Vec<u64> = self.outbox.get(uid).into_iter().flatten().filter(|i| i.deposited.is_some_and(|d| ids.contains(&d.0))).map(|i| i.seq).collect();
        for s in seqs {
            self.sent(uid, s, true);
        }
    }

    /// Dépôts restés sans accusé : à renvoyer (tout est sans effet en double).
    pub fn requeue(&mut self, uid: &str) {
        let mut items = Vec::new();
        for i in self.outbox.get_mut(uid).into_iter().flatten().filter(|i| i.deposited.is_some()) {
            i.deposited = None;
            items.push(i.clone());
        }
        if !items.is_empty() {
            for i in &items {
                self.save_out(uid, i);
            }
            self.dirty.insert(uid.into());
            self.wake.notify_one();
        }
    }

    /// Vide la file d'une personne, y compris sur le disque.
    pub fn purge_outbox(&mut self, uid: &str) {
        for i in self.outbox.remove(uid).into_iter().flatten().filter(|i| i.durable) {
            let _ = self.store.delete_record("outbox", &format!("{uid}/{:016x}", i.seq));
        }
    }

    /// Retire des files le texte d'un message effacé ; les autres messages du même lot restent.
    pub fn purge_refs(&mut self, msg: &str) {
        let (mut gone, mut cut) = (Vec::new(), Vec::new());
        for (u, q) in self.outbox.iter_mut() {
            for i in q.iter_mut().filter(|i| i.refs.iter().any(|r| r == msg)) {
                let Some((payload, refs)) = without(&i.payload, msg) else {
                    gone.push((u.clone(), i.seq));
                    continue;
                };
                (i.payload, i.refs) = (Arc::new(payload), refs);
                i.track = i.track.take().filter(|t| t.1 != msg);
                if i.durable {
                    cut.push((u.clone(), i.clone()));
                }
            }
        }
        for (u, i) in cut {
            self.save_out(&u, &i);
        }
        for (u, s) in gone {
            self.sent(&u, s, false);
        }
    }

    pub fn set_delivery(&mut self, chan: &str, msg: &str, new: DeliveryState) {
        let rank = |d: DeliveryState| match d {
            DeliveryState::Failed | DeliveryState::Sending => 0,
            DeliveryState::Sent => 1,
            DeliveryState::Delivered => 2,
            DeliveryState::Read => 3,
        };
        // Accusé en retard, pour un salon supprimé entre-temps : ne pas lui refaire un journal.
        if !self.chans.contains_key(chan) && self.locate(chan).is_none() {
            return;
        }
        let old = self.delivered.get(msg).copied().unwrap_or(DeliveryState::Sending);
        if rank(new) > rank(old) {
            self.delivered.insert(msg.into(), new);
            self.emit_message(chan, msg, false);
            self.tell_receipt(chan, msg, new);
        }
    }

    // ------------------------------------------------------------ petites images

    pub fn add_asset(&mut self, bytes: &[u8]) -> Res<AssetHash> {
        super::images::check_asset(bytes)?;
        let h = *blake3::hash(bytes).as_bytes();
        if self.assets.insert(h) {
            self.store.put_record("asset", &hex::encode(h), bytes)?;
        }
        if super::images::is_animated(bytes) {
            self.animated.insert(h);
        }
        Ok(h)
    }

    // ------------------------------------------------------------ journaux de messages

    pub fn log(&mut self, chan: &str) -> &mut ChannelLog {
        if !self.logs.contains_key(chan) {
            let log = self.read_log(chan).unwrap_or_else(|e| {
                tracing::error!("journal illisible : {e}");
                ChannelLog::default()
            });
            self.logs.insert(chan.into(), LogSlot { log, used: Instant::now() });
        }
        let slot = self.logs.get_mut(chan).expect("chargé");
        slot.used = Instant::now();
        &mut slot.log
    }

    fn read_log(&self, chan: &str) -> Res<ChannelLog> {
        // Pas de fiche : un salon que je vois et où rien ne m'est encore arrivé (un bot, surtout). Il est vide.
        let space = self.chans.get(chan).map(|r| r.space.clone()).or_else(|| Some(self.locate(chan)?.0)).ok_or(Fail::from("conversation inconnue"))?;
        let scope = Scope { space, chan: chan.into() };
        let mut ops = Vec::new();
        for row in self.store.load_channel_ops(chan)? {
            // Bail disparu : la ligne est du bruit, elle sera effacée avec les autres.
            let Some(st) = self.open_op(&row) else { continue };
            if let Ok(op) = super::chat::decode_msg_op(&scope, &st.body) {
                ops.push((op, st.grants));
            }
        }
        Ok(ChannelLog::load(ops))
    }

    pub fn open_op(&self, row: &crate::store::OpRow) -> Option<StoredOp> {
        let bytes = match &row.lease {
            Some(l) => self.leases.get(l)?.key.open(row.op_id.as_bytes(), &row.payload).ok()?,
            None => row.payload.clone(),
        };
        decode(&bytes).ok()
    }

    /// Conversation d'un identifiant, et salon parent si c'est un fil. L'état des serveurs et
    /// des MP fait foi ; les résumés locaux ne servent que pour les fils.
    pub fn locate(&self, chan: &str) -> Option<(String, String)> {
        match chan.as_bytes().first()? {
            b'd' => self.dms.contains_key(chan).then(|| (chan.into(), chan.into())),
            b'g' => self.spaces.contains_key(chan).then(|| (chan.into(), chan.into())),
            b'c' => self.spaces.iter().find(|(_, s)| s.log.state().channels.contains_key(chan)).map(|(id, _)| (id.clone(), chan.to_string())),
            b't' => {
                let r = self.chans.get(chan)?;
                let parent = r.parent.clone().filter(|p| !p.starts_with('t'))?;
                let (space, _) = self.locate(&parent)?;
                (space == r.space).then_some((space, parent))
            }
            _ => None,
        }
    }

    pub fn scope(&self, chan: &str) -> Res<Scope> {
        let (space, _) = self.locate(chan).ok_or(Fail::from("conversation introuvable"))?;
        Ok(Scope { space, chan: chan.into() })
    }

    /// Qui doit recevoir ce qui se passe ici (sans moi).
    pub fn audience(&self, chan: &str) -> Vec<Uid> {
        let Some((space, parent)) = self.locate(chan) else { return Vec::new() };
        let mut v = match self.dms.get(&space) {
            Some(d) => vec![d.peer.clone()],
            None => self.spaces.get(&space).map(|s| s.log.state().readers(&parent)).unwrap_or_default(),
        };
        v.retain(|u| *u != self.me);
        v
    }

    pub fn save_chan(&self, chan: &str) {
        if let Some(r) = self.chans.get(chan) {
            if let Err(e) = self.store.put_record("chan", chan, r) {
                tracing::error!("salon : {e}");
            }
        }
    }

    pub fn server_ops_signed(&self, space: &str) -> Vec<Signed> {
        self.store.load_server_ops::<Signed>(space).unwrap_or_default()
    }

    /// Lit une opération de serveur et calcule son identifiant. L'acte de création n'est
    /// accepté que si l'identifiant du serveur en découle.
    pub fn decode_server_op(space: &str, s: &Signed) -> Option<ServerOp> {
        if s.body.len() > MAX_SERVER_OP {
            return None;
        }
        let (mut op, rest): (ServerOp, &[u8]) = postcard::take_from_bytes(&s.body).ok()?;
        op.extra = rest.to_vec();
        op.id = ids::derive('o', "serveur", &[space.as_bytes(), &s.body]);
        if op.kind.is_genesis() && space_id(&op.kind, &s.body) != space {
            return None;
        }
        Some(op)
    }

    /// Efface pour de bon les lignes supprimées encore présentes dans les fichiers.
    pub fn compact_if_needed(&mut self) {
        if std::mem::take(&mut self.need_compact) {
            let _ = self.store.flush_deleted();
        }
    }
}

/// Taille maximale d'une opération de serveur.
pub const MAX_SERVER_OP: usize = 64 << 10;
/// Taille maximale d'une opération de message (dix vignettes comprises).
pub const MAX_MSG_OP: usize = 512 << 10;

/// Identifiant d'un serveur ou d'un groupe, tiré de son acte de création.
pub fn space_id(kind: &crate::server_state::ServerOpKind, body: &[u8]) -> String {
    let p = if matches!(kind, crate::server_state::ServerOpKind::CreateGroup { .. }) { 'g' } else { 's' };
    ids::derive(p, "création", &[body])
}

pub fn profile_assets(p: &Profile) -> Vec<AssetHash> {
    let mut v: Vec<AssetHash> = p.avatar.iter().chain(p.banner.iter()).copied().collect();
    let s = &p.style;
    for d in [&s.avatar_frame, &s.profile_effect, &s.nameplate, &s.banner].into_iter().flatten() {
        if let Some(h) = d.strip_prefix("custom:").and_then(|h| hex::decode(h).ok()).and_then(|h| h.try_into().ok()) {
            v.push(h);
        }
    }
    v
}

/// Code de 8 caractères dérivé de l'identité : distingue deux personnes de même nom.
pub fn tag_of(uid: &str) -> String {
    const A: &[u8; 32] = b"abcdefghjkmnpqrstuvwxyz023456789";
    let h = blake3::derive_key("declined/v1 code de compte", uid.as_bytes());
    h[..8].iter().map(|b| A[(b & 31) as usize] as char).collect()
}

/// Règles du nom de compte (celles de Discord).
pub fn valid_username(u: &str) -> bool {
    (2..=32).contains(&u.len()) && u.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_') && !u.contains("..")
}

pub fn check_profile(p: &Profile) -> Res<()> {
    if !valid_username(&p.username) {
        return Err("Nom de compte : 2 à 32 caractères, lettres minuscules, chiffres, point ou tiret bas.".into());
    }
    let long = |s: &str, n: usize| s.chars().count() > n;
    let style = [&p.style.avatar_frame, &p.style.profile_effect, &p.style.nameplate, &p.style.name_style, &p.style.banner];
    if !ids::clean_text(&p.display_name) || !ids::clean_text(&p.pronouns) || !ids::clean_text(&p.bio.replace('\n', " ")) {
        return Err("Un nom ou une bio ne peut pas contenir de caractères invisibles.".into());
    }
    if p.display_name.trim().is_empty()
        || long(&p.display_name, 32)
        || long(&p.bio, 190)
        || long(&p.pronouns, 40)
        || p.banner_color.as_ref().is_some_and(|c| c.len() != 7 || !c.starts_with('#') || !c[1..].chars().all(|x| x.is_ascii_hexdigit()))
        || style.into_iter().flatten().any(|s| s.len() > 80)
    {
        return Err("Profil invalide : nom de 1 à 32 caractères, bio de 190 au plus.".into());
    }
    Ok(())
}
