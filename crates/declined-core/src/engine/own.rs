//! Mes autres appareils : qui ils sont, et comment ils restent d'accord.
//!
//! Un compte a un appareil **principal** et jusqu'à quatre appareils ajoutés. Le principal tient seul la
//! clé racine, la carte du compte et les nouvelles relations ; il parle pour les autres aux personnes
//! restées en 1.0.6. Tous partagent la clé d'identité, et rien d'autre : ni session, ni clé d'appareil,
//! ni jeton de boîte aux lettres.
//!
//! **Rester d'accord.** Trois mécanismes, tous sans effet en double :
//! * ce que j'envoie est recopié aussitôt à mes autres appareils (`Sent`), et ce que le principal reçoit
//!   de quelqu'un qui ne les connaît pas leur est transmis (`Relayed`) ;
//! * à chaque connexion, les journaux sont comparés comme avec un ami (`SyncDigest`, `SyncHave`) ;
//! * les choix (lu, muet, dossiers, amitiés…) sont des **registres** : une valeur et une date, la plus
//!   récente gagne. La date vient d'une horloge commune qui ne recule jamais et rattrape toujours celle
//!   des autres : un téléphone mal réglé ne fait donc perdre aucun choix fait après s'être vus.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use declined_crypto::{DeviceCert, DeviceList, LeaseGrant, PrekeyBundle, RootKeyPair, RootPublic, WipeOrder, WipeScope, MAX_DEVICES};
use declined_proto::account::*;
use declined_proto::extra::CardExtra;
use declined_proto::wire::*;
use declined_proto::{decode, encode};
use serde::{Deserialize, Serialize};

use super::chat::{day, decode_msg_op, server_digest, text_refs, wire_digest, PastStates};
use super::devices::*;
use super::social::LATER;
use super::state::*;
use crate::model::*;
use crate::net::NodeId;

/// Taille visée d'un lot entre mes appareils.
const BATCH: usize = 2 << 20;
/// Un registre daté de plus loin que ça vient d'une horloge folle : le croire figerait ce choix.
pub(super) const MAX_AHEAD: u64 = 10 * 366 * 86_400_000;
const MAX_REG: usize = 256 << 10;
/// Genre d'une présentation dans une file d'envoi (0 à 2 : commandes aux amis, voir `state_class`).
const OWN_HELLO: u8 = 10;
/// Copies en attente pour un même appareil, au plus.
const QUEUE_MAX: usize = 64 << 20;
/// Un appareil ajouté éteint depuis plus longtemps ne trouve plus de copies en attente : elles rempliraient ce
/// disque pour rien. À son retour, la comparaison des journaux lui rend ce qui manque.
const ASLEEP_MS: i64 = 30 * 86_400_000;
/// Un appareil retiré qu'on n'a plus revu depuis : on cesse de le chercher.
const GONE_MS: i64 = 180 * 86_400_000;
/// Réglages communs à tous mes appareils. Les autres (micro, Tor, fenêtre…) dépendent de l'appareil.
const SHARED: [&str; 14] = [
    "sendTyping",
    "sendReadReceipts",
    "sharePresence",
    "defaultEphemeralSeconds",
    "leaseDays",
    "allowMessageRequests",
    "myMessagesExpire",
    "disguiseFiles",
    "delayMessages",
    "hideNameStyles",
    "hearEntrySounds",
    "entranceSound",
    "recentEmojis",
    "colorTheme",
];

/// Pourquoi ce coffre doit disparaître.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Erase {
    /// L'appareil principal m'a retiré, ou j'ai demandé à partir.
    Removed,
    /// Panique depuis un autre de mes appareils : les ordres partent aussi d'ici.
    Panic,
}

/// Un autre de mes appareils.
#[derive(Clone, Serialize, Deserialize)]
pub struct OwnDevice {
    pub node: NodeId,
    pub hello: Option<DeviceHello>,
    pub name: String,
    /// Première version de ma liste où il figure : qui a accepté celle-ci le connaît.
    pub since: u64,
    /// Rien de plus ancien n'est gardé là-bas (ms).
    pub floor: i64,
    pub last_seen: i64,
    pub mailbox: Option<MailboxAddress>,
    pub seen_mailbox: u64,
    pub my_token: Option<[u8; 32]>,
    /// Appareils de mes correspondants qui lui parlent directement.
    pub met: BTreeSet<NodeId>,
    /// Personnes déjà transmises : empreinte de ce qu'il a reçu.
    pub told: BTreeMap<Uid, [u8; 8]>,
    /// Il a enregistré le compte et s'est présenté.
    pub joined: bool,
    /// Gardé après son retrait, pour reconnaître sa présentation et lui répondre qu'il doit s'effacer.
    pub cert: Option<DeviceCert>,
}

impl OwnDevice {
    pub fn new(node: NodeId, name: String, since: u64) -> Self {
        OwnDevice { node, hello: None, name, since, floor: 0, last_seen: 0, mailbox: None, seen_mailbox: 0, my_token: None, met: BTreeSet::new(), told: BTreeMap::new(), joined: false, cert: None }
    }
}

/// Partie enregistrée du compte (`account`). La clé racine est à part (`root`).
#[derive(Clone, Serialize, Deserialize)]
pub struct AccountRec {
    pub root_public: Vec<u8>,
    pub list: Vec<u8>,
    /// Version de la liste où CET appareil est apparu.
    pub since: u64,
    pub name: String,
    pub floor: i64,
}

/// À la suite du fichier de secours, depuis la 1.1.0.
#[derive(Serialize, Deserialize)]
pub struct AccountBackup {
    pub root: Vec<u8>,
    pub version: u64,
    pub others: Vec<OwnDevice>,
    pub peers: Vec<(Uid, PeerRec)>,
}

pub struct Account {
    /// Sur l'appareil principal seulement.
    pub root: Option<RootKeyPair>,
    pub root_public: Vec<u8>,
    pub list: DeviceList,
    pub since: u64,
    pub name: String,
    pub floor: i64,
    pub others: Vec<OwnDevice>,
    /// Retirés, pas encore prévenus.
    pub gone: Vec<OwnDevice>,
    /// Ce que cet appareil présente (`DeviceCard` signée).
    pub hello: Option<DeviceHello>,
    /// Appareils de mes correspondants à qui CET appareil s'est présenté (appareil ajouté).
    pub met: BTreeSet<NodeId>,
    /// Dernière liste montrée à mes correspondants : un ajout en cours n'y est pas encore.
    pub announced: Vec<u8>,
    /// Mon appareil principal refuse de me parler : il ne me connaît sans doute plus.
    pub refused: bool,
    /// Je ne suis plus dans la liste (compte restauré ailleurs) : plus rien ne part.
    pub detached: bool,
    /// Registres : clé → (date, empreinte de la valeur).
    pub regs: BTreeMap<String, (u64, [u8; 16])>,
    pub clock: u64,
    /// Dernière comparaison des journaux avec chacun.
    pub compared: BTreeMap<NodeId, Instant>,
    /// Dernière fois que j'ai dû dépasser un numéro de liste vu par un ami.
    pub outran: Option<Instant>,
}

impl Account {
    pub fn rec(&self) -> AccountRec {
        AccountRec { root_public: self.root_public.clone(), list: self.list.to_bytes(), since: self.since, name: self.name.clone(), floor: self.floor }
    }

    pub fn main(&self) -> NodeId {
        self.list.devices[0].node_id
    }

    pub fn other(&self, node: &NodeId) -> Option<&OwnDevice> {
        self.others.iter().find(|d| d.node == *node)
    }

    pub fn other_mut(&mut self, node: &NodeId) -> Option<&mut OwnDevice> {
        self.others.iter_mut().find(|d| d.node == *node)
    }

    /// Relit le compte dans le coffre.
    pub fn load(store: &crate::store::Store, identity: &declined_crypto::IdentityPublic, me: &NodeId) -> Res<Option<Account>> {
        let Some(r) = store.get::<AccountRec>("account")? else { return Ok(None) };
        let list = DeviceList::from_bytes(&r.list)?;
        // Même décodeur et mêmes contrôles que pour ce qui vient du réseau.
        list.verify(&RootPublic::from_bytes(&r.root_public)?, identity)?;
        let root = store.get::<Vec<u8>>("root")?.map(|b| RootKeyPair::from_secret_bytes(&b)).transpose()?;
        let all = |kind| store.list_records::<OwnDevice>(kind).map(|v| v.into_iter().map(|d| d.1).collect::<Vec<_>>());
        let regs: BTreeMap<String, (u64, [u8; 16])> = store.list_records("reg")?.into_iter().collect();
        Ok(Some(Account {
            detached: !list.contains(me),
            root,
            root_public: r.root_public,
            announced: r.list,
            refused: false,
            list,
            since: r.since,
            name: r.name,
            floor: r.floor,
            others: all("own")?,
            gone: all("gone")?,
            hello: None,
            met: store.get("met")?.unwrap_or_default(),
            clock: regs.values().map(|r| r.0).max().unwrap_or(0).max(store.get("own_clock")?.unwrap_or(0)),
            regs,
            compared: BTreeMap::new(),
            outran: None,
        }))
    }
}

fn short(b: &[u8]) -> [u8; 8] {
    blake3::hash(b).as_bytes()[..8].try_into().expect("8")
}

fn hash16(b: &[u8]) -> [u8; 16] {
    blake3::hash(b).as_bytes()[..16].try_into().expect("16")
}

/// Ce qu'un appareil ajouté peut faire envoyer par le principal, et ce que le principal lui transmet.
fn travels(p: &AppPayload) -> bool {
    matches!(
        p,
        AppPayload::DmOps { .. } | AppPayload::Ops { .. } | AppPayload::ServerOps { .. } | AppPayload::Cards { .. } | AppPayload::Read { .. } | AppPayload::Opened { .. } | AppPayload::LeaseRevocation(_) | AppPayload::Wipe(_)
    )
}

fn for_main(p: &AppPayload) -> bool {
    travels(p) || matches!(p, AppPayload::FriendAccept | AppPayload::FriendDecline | AppPayload::FriendRemove | AppPayload::DmEphemeral { .. })
}

fn from_main(p: &AppPayload) -> bool {
    match p {
        AppPayload::Dated { what, .. } => matches!(decode(what), Ok(AppPayload::DmEphemeral { .. })),
        AppPayload::LeaseGrant(_) => true,
        p => travels(p),
    }
}

impl State {
    // ------------------------------------------------------------ qui suis-je

    /// Appareil principal du compte (toujours vrai pour qui n'en a qu'un).
    pub fn is_main(&self) -> bool {
        self.account.as_ref().is_none_or(|a| a.root.is_some())
    }

    /// Appareil sur lequel portent les mots de vérification.
    pub fn main_node(&self) -> NodeId {
        self.account.as_ref().map_or(*self.device.node_id(), Account::main)
    }

    pub fn is_own(&self, node: &NodeId) -> bool {
        self.account.as_ref().is_some_and(|a| a.others.iter().chain(&a.gone).any(|d| d.node == *node))
    }

    /// Files de mes autres appareils, y compris un retiré qui ne le sait pas encore.
    pub(super) fn own_keys(&self) -> Vec<String> {
        self.account.iter().flat_map(|a| a.others.iter().chain(&a.gone)).map(|d| device_addr(&self.me, &d.node)).collect()
    }

    pub(super) fn own_dest(&self, node: &NodeId) -> Option<Dest> {
        let d = self.account.as_ref()?.others.iter().chain(&self.account.as_ref()?.gone).find(|d| d.node == *node)?;
        let card: DeviceCard = decode(&d.hello.as_ref()?.card.body).ok()?;
        Some(Dest { uid: self.me.clone(), node: *node, bundle: card.bundle, relays: card.relays, direct: card.direct, mailbox: d.mailbox.clone() })
    }

    /// Cette personne a-t-elle accepté une liste où je figure ?
    pub fn is_known_by(&self, uid: &str) -> bool {
        match &self.account {
            Some(a) if a.root.is_none() => !a.detached && self.contacts.get(uid).is_some_and(|c| c.peer.knows >= a.since),
            _ => true,
        }
    }

    /// Puis-je lui faire parvenir quelque chose sans passer par mon appareil principal ?
    pub fn reaches(&self, uid: &str) -> bool {
        self.is_main() || self.is_known_by(uid) && self.contacts.get(uid).is_some_and(|c| self.account.as_ref().is_some_and(|a| a.met.contains(&c.node)) && (!c.up.is_empty() || c.rec.mailbox.is_some()))
    }

    // ------------------------------------------------------------ compte

    pub fn save_account(&self) -> Res<()> {
        if let Some(a) = &self.account {
            self.store.put("account", &a.rec())?;
        }
        Ok(())
    }

    pub fn save_own(&self, node: &NodeId) {
        if let Some(d) = self.account.as_ref().and_then(|a| a.other(node)) {
            if let Err(e) = self.store.put_record("own", &hex::encode(node), d) {
                tracing::error!("mes appareils : {e}");
            }
        }
    }

    /// Première fois : la racine naît ici, sur l'appareil principal.
    pub fn create_account(&mut self) -> Res<()> {
        if self.account.is_some() {
            return Ok(());
        }
        let root = RootKeyPair::generate();
        let list = DeviceList::issue(&root, &self.fingerprint(), now_ms() as u64, vec![self.device.cert().clone()]);
        let name = "Appareil principal".to_string();
        self.store.batch(|s| s.put("root", &root.to_secret_bytes().expose().to_vec()))?;
        let a = Account { root_public: root.public().to_bytes(), since: list.version, announced: list.to_bytes(), refused: false, list, root: Some(root), name, floor: 0, others: Vec::new(), gone: Vec::new(), hello: None, met: BTreeSet::new(), detached: false, regs: BTreeMap::new(), clock: 0, compared: BTreeMap::new(), outran: None };
        self.account = Some(a);
        self.save_account()?;
        self.scan_regs();
        self.refresh_hello()
    }

    /// Signe une nouvelle liste. La version suit l'heure : après une restauration, elle dépasse encore
    /// celles que mes amis ont déjà vues.
    fn issue_list(&mut self, devices: Vec<DeviceCert>) -> Res<()> {
        let fp = self.fingerprint();
        let a = self.account.as_mut().ok_or(Fail::from("compte"))?;
        let root = a.root.as_ref().ok_or(Fail::from("Seul l'appareil principal peut faire cela."))?;
        let version = a.list.version.max(now_ms() as u64) + 1;
        a.list = DeviceList::issue(root, &fp, version, devices);
        self.save_account()
    }

    /// Signe la même liste avec un numéro plus grand que `seen`.
    pub(super) fn outrun_list(&mut self, seen: u64) -> Res<()> {
        let Some(a) = self.account.as_mut() else { return Ok(()) };
        // Une fois suffit après une restauration ; plus souvent, quelqu'un s'amuse à me faire tout renvoyer.
        if a.outran.is_some_and(|t| t.elapsed() < Duration::from_secs(600)) {
            return Ok(());
        }
        a.outran = Some(Instant::now());
        a.list.version = a.list.version.max(seen);
        let devices = a.list.devices.clone();
        self.issue_list(devices)?;
        self.announce_devices()
    }

    /// Ajoute un appareil à la liste. Les amis ne sont prévenus qu'une fois le compte enregistré là-bas
    /// (`announce_devices`).
    pub fn add_device(&mut self, cert: DeviceCert, name: &str) -> Res<()> {
        self.create_account()?;
        let a = self.account.as_ref().expect("créé");
        if a.list.devices.len() >= MAX_DEVICES {
            return Err("Cinq appareils au maximum : retires-en un d'abord.".into());
        }
        if a.list.contains(&cert.node_id) || self.by_node.contains_key(&cert.node_id) {
            return Err("Cet appareil est déjà connu.".into());
        }
        let node = cert.node_id;
        let devices = a.list.devices.iter().cloned().chain([cert]).collect();
        self.issue_list(devices)?;
        let a = self.account.as_mut().expect("créé");
        let d = OwnDevice::new(node, name.into(), a.list.version);
        a.others.push(d);
        self.by_node.insert(node, self.me.clone());
        self.save_own(&node);
        Ok(())
    }

    /// Ma carte repart à tous avec la liste, et mes autres appareils la reçoivent aussi.
    pub fn announce_devices(&mut self) -> Res<()> {
        if let Some(a) = &mut self.account {
            a.announced = a.list.to_bytes();
        }
        self.refresh_card()?;
        for n in self.other_nodes() {
            self.send_own_hello(&n, true);
        }
        self.introduce_siblings();
        self.emit(CoreEvent::DevicesChanged);
        Ok(())
    }

    pub fn other_nodes(&self) -> Vec<NodeId> {
        self.account.as_ref().map(|a| a.others.iter().map(|d| d.node).collect()).unwrap_or_default()
    }

    /// Retire un appareil : il sort de la liste, plus personne ne chiffre pour lui, et il reçoit l'ordre
    /// de tout effacer. `tell` : faux s'il part de lui-même.
    pub fn remove_device(&mut self, node: &NodeId, tell: bool) -> Res<()> {
        let a = self.account.as_ref().ok_or(Fail::from("appareil inconnu"))?;
        if a.root.is_none() {
            return Err("Seul l'appareil principal peut retirer un appareil.".into());
        }
        let cert = a.list.devices.iter().find(|c| c.node_id == *node).cloned();
        let d = OwnDevice { last_seen: now_ms(), cert, ..a.other(node).cloned().ok_or(Fail::from("appareil inconnu"))? };
        let left = a.list.devices.iter().filter(|c| c.node_id != *node).cloned().collect();
        self.issue_list(left)?;
        self.forget_own(node);
        if tell {
            let list = self.account.as_ref().map(|a| a.list.to_bytes()).unwrap_or_default();
            let _ = self.store.put_record("gone", &hex::encode(node), &d);
            if let Some(a) = &mut self.account {
                a.gone.push(d);
            }
            // Sans sa carte (jamais présenté), l'ordre partira à sa première connexion : voir `answer_gone`.
            self.tell(node, &OwnMsg::Removed { list }, true);
        } else {
            self.sessions.remove(node);
            let _ = self.store.delete_record("session", &hex::encode(node));
            self.hang_up.push(*node);
        }
        self.replace_all_leases();
        self.announce_devices()
    }

    /// Un appareil retiré se présente sans le savoir (la liaison a pu tomber au dernier mot de son ajout) : il
    /// reçoit l'ordre de s'effacer.
    fn answer_gone(&mut self, via: &NodeId, p: AppPayload) -> Res<()> {
        let AppPayload::Own(b) = p else { return Err(LATER.into()) };
        let Ok(OwnMsg::Hello { hello, .. }) = decode(&b) else { return Err(LATER.into()) };
        let id = self.identity.public();
        let Some(a) = self.account.as_mut().filter(|a| a.root.is_some()) else { return Err(LATER.into()) };
        let list = a.list.to_bytes();
        let Some(d) = a.gone.iter_mut().find(|d| d.node == *via) else { return Err(LATER.into()) };
        let Some(cert) = d.cert.clone().filter(|_| d.hello.is_none()) else { return Err(LATER.into()) };
        check_device_card(&hello, &id, &cert)?;
        d.hello = Some(hello);
        let _ = self.store.put_record("gone", &hex::encode(via), &d.clone());
        self.tell(via, &OwnMsg::Removed { list }, true);
        Err(LATER.into())
    }

    fn forget_own(&mut self, node: &NodeId) {
        self.purge_outbox(&device_addr(&self.me, node));
        self.by_node.remove(node);
        if let Some(a) = &mut self.account {
            a.others.retain(|d| d.node != *node);
            a.compared.remove(node);
        }
        let _ = self.store.delete_record("own", &hex::encode(node));
        self.own_voice_gone(node);
        self.tokens_dirty = true;
    }

    /// L'appareil retiré a reçu l'ordre : on ne garde plus rien de lui.
    fn forget_gone(&mut self, node: &NodeId) {
        if let Some(a) = &mut self.account {
            a.gone.retain(|d| d.node != *node);
        }
        let _ = self.store.delete_record("gone", &hex::encode(node));
        self.sessions.remove(node);
        let _ = self.store.delete_record("session", &hex::encode(node));
        self.hang_up.push(*node);
        self.wake.notify_one();
    }

    /// Adopte une liste plus récente de mon propre compte (appareil ajouté).
    fn adopt_list(&mut self, bytes: &[u8]) -> Res<()> {
        let Some(a) = &self.account else { return Ok(()) };
        let list = DeviceList::from_bytes(bytes)?;
        if a.root.is_some() || list.version <= a.list.version {
            return Ok(());
        }
        list.verify(&RootPublic::from_bytes(&a.root_public)?, &self.identity.public())?;
        if list.devices[0].node_id != a.main() {
            return Err("autre appareil principal".into());
        }
        let me = *self.device.node_id();
        let gone: Vec<NodeId> = a.others.iter().map(|d| d.node).filter(|n| !list.contains(n)).collect();
        for n in gone {
            self.forget_own(&n);
            self.sessions.remove(&n);
            let _ = self.store.delete_record("session", &hex::encode(n));
            self.hang_up.push(n);
        }
        let new: Vec<NodeId> = list.devices.iter().map(|d| d.node_id).filter(|n| *n != me && !self.is_own(n)).collect();
        for n in new {
            self.by_node.insert(n, self.me.clone());
            if let Some(a) = &mut self.account {
                a.others.push(OwnDevice::new(n, "Appareil".into(), list.version));
            }
            self.save_own(&n);
        }
        let Some(a) = &mut self.account else { return Ok(()) };
        a.detached = !list.contains(&me);
        a.list = list;
        let detached = a.detached;
        self.save_account()?;
        if detached {
            self.toast("warning", "Cet appareil ne fait plus partie de ton compte. Efface-le, puis ajoute-le de nouveau depuis ton appareil principal.");
        }
        self.emit(CoreEvent::DevicesChanged);
        Ok(())
    }

    /// Ce que cet appareil présente aux autres : où le joindre, signé.
    pub(super) fn refresh_hello(&mut self) -> Res<()> {
        if self.account.is_none() {
            return Ok(());
        }
        let card = DeviceCard {
            revision: self.card_rev.max(now_ms() as u64),
            bundle: self.device.prekey_bundle(&self.identity).to_bytes(),
            relays: self.relays.iter().map(|r| r.desc.clone()).filter(|r| r.len() <= 400).take(3).collect(),
            direct: self.direct.iter().filter(|r| r.len() <= 400).take(4).cloned().collect(),
        };
        let body = encode(&card)?;
        let sig = self.identity.sign_with_context(DEVICE_CONTEXT, &body).as_bytes().to_vec();
        let hello = DeviceHello { card: Signed { body, sig }, build: self.build.clone() };
        if let Some(a) = &mut self.account {
            a.hello = Some(hello);
        }
        for n in self.other_nodes() {
            self.send_own_hello(&n, true);
        }
        Ok(())
    }

    // ------------------------------------------------------------ parler à mes appareils

    /// Dépose un message pour un autre de mes appareils.
    pub(super) fn tell(&mut self, node: &NodeId, m: &OwnMsg, durable: bool) {
        self.tell_with(node, m, durable, None, Vec::new());
    }

    fn tell_with(&mut self, node: &NodeId, m: &OwnMsg, durable: bool, track: Option<(String, String)>, refs: Vec<String>) {
        let to = device_addr(&self.me, node);
        if self.account.as_ref().is_none_or(|a| a.detached) || self.dest(&to).is_none() || (!durable && !self.is_up(&to)) {
            return;
        }
        let asleep = self.is_main() && self.account.as_ref().and_then(|a| a.other(node)).is_some_and(|d| d.joined && d.last_seen < now_ms() - ASLEEP_MS);
        if asleep && durable && !matches!(m, OwnMsg::Hello { .. }) {
            return;
        }
        // Copies pour un appareil éteint : bornées, un correspondant bavard ne doit pas remplir ce disque. La
        // comparaison des journaux rend le reste. (Vers le principal, rien n'est jamais jeté : il fait suivre.)
        if self.is_main() && matches!(m, OwnMsg::Sent { .. } | OwnMsg::Relayed { .. }) && self.outbox.get(&to).is_some_and(|q| q.iter().map(|i| i.payload.len()).sum::<usize>() > QUEUE_MAX) {
            return;
        }
        let Ok(b) = encode(m) else { return };
        // Une présentation remplace la précédente : un appareil longtemps éteint n'en trouvera qu'une.
        let class = matches!(m, OwnMsg::Hello { .. }).then_some(OWN_HELLO);
        if let Some(c) = class {
            self.drop_class(&to, c);
        }
        self.push_item(&to, &AppPayload::Own(b), class, durable, track, refs);
    }

    pub(crate) fn tell_all(&mut self, m: &OwnMsg, durable: bool) {
        for n in self.other_nodes() {
            self.tell(&n, m, durable);
        }
    }

    fn send_own_hello(&mut self, node: &NodeId, durable: bool) {
        let Some(a) = &self.account else { return };
        let Some(hello) = a.hello.clone() else { return };
        let card = a.root.is_some().then(|| self.my_card.clone()).filter(|c| !c.body.is_empty());
        let m = OwnMsg::Hello { hello, name: a.name.clone(), floor: a.floor, list: a.list.to_bytes(), card };
        self.tell(node, &m, durable);
    }

    /// Empreinte de ce que l'appareil principal dirait de cette personne.
    pub(super) fn told_of(&self, uid: &str) -> Option<[u8; 8]> {
        encode(&self.own_contact(uid)?).ok().map(|b| short(&b))
    }

    /// Mon appareil principal ne veut pas de ce que je lui envoie.
    pub(super) fn main_refuses(&mut self, key: &str) {
        let main = self.main_node();
        if self.is_main() || node_of(key) != Some(main) || uid_of(key) != self.me {
            return;
        }
        if let Some(a) = self.account.as_mut().filter(|a| !a.refused) {
            a.refused = true;
            self.toast("warning", "Ton appareil principal ne reconnaît plus celui-ci. S'il a été restauré, efface cet appareil et ajoute-le de nouveau.");
            self.emit(CoreEvent::DevicesChanged);
        }
    }

    // ------------------------------------------------------------ fichier de secours

    /// Racine, et ce que je sais des comptes de mes correspondants. Seulement depuis l'appareil principal.
    pub fn export_account(&self) -> Option<AccountBackup> {
        let a = self.account.as_ref()?;
        let peers = self.contacts.iter().filter(|(_, c)| !c.transient).map(|(u, c)| (u.clone(), PeerRec { devices: Vec::new(), knows: 0, ..c.peer.clone() })).collect();
        Some(AccountBackup { root: a.root.as_ref()?.to_secret_bytes().expose().to_vec(), version: a.list.version, others: a.others.iter().map(|d| OwnDevice { mailbox: None, my_token: None, met: BTreeSet::new(), told: BTreeMap::new(), ..d.clone() }).collect(), peers })
    }

    /// Après une restauration : la même racine signe une liste où cet appareil est seul. Un appareil retiré
    /// depuis la sauvegarde ne doit pas revenir avec elle ; les autres s'ajoutent de nouveau.
    pub fn restore_account(&mut self, b: AccountBackup) -> Res<()> {
        let root = RootKeyPair::from_secret_bytes(&b.root)?;
        self.store.put("root", &b.root)?;
        let list = DeviceList::issue(&root, &self.fingerprint(), b.version.max(now_ms() as u64) + 1, vec![self.device.cert().clone()]);
        let orphans: Vec<OwnDevice> = b.others.into_iter().filter(|d| d.hello.is_some()).take(MAX_DEVICES).map(|d| OwnDevice { mailbox: None, my_token: None, ..d }).collect();
        for d in &orphans {
            self.store.put_record("gone", &hex::encode(d.node), d)?;
        }
        self.account = Some(Account { root_public: root.public().to_bytes(), since: list.version, announced: list.to_bytes(), refused: false, list, root: Some(root), name: "Appareil principal".into(), floor: 0, others: Vec::new(), gone: orphans, hello: None, met: BTreeSet::new(), detached: false, regs: BTreeMap::new(), clock: 0, compared: BTreeMap::new(), outran: None });
        self.save_account()?;
        for (u, p) in b.peers {
            // La racine épinglée reste ; ses listes reviendront avec sa prochaine carte.
            let Some(c) = self.contacts.get_mut(&u).filter(|c| c.peer.pin.is_none()) else { continue };
            // La liste connue reste la plus récente connue : une plus ancienne, rejouée, ne ferait pas revenir un
            // appareil qu'il a retiré. Ses appareils se présenteront de nouveau.
            let (node, Some(pin)) = (c.node, p.pin) else { continue };
            let listed: Vec<NodeId> = DeviceList::from_bytes(&pin.list).map(|l| l.devices.iter().map(|d| d.node_id).filter(|n| *n != node).collect()).unwrap_or_default();
            c.peer.pin = Some(pin);
            for n in listed {
                if !self.by_node.contains_key(&n) {
                    self.by_node.insert(n, u.clone());
                    if let Some(c) = self.contacts.get_mut(&u) {
                        c.peer.devices.push(DeviceRec { node: n, hello: None, official: true, mailbox: None, seen_mailbox: 0, sent_rev: 0, my_token: None });
                    }
                }
            }
            self.save_peer(&u);
        }
        self.refresh_card()?;
        // Ils apprennent qu'ils ne font plus partie du compte, sans rien perdre de ce qu'ils gardent.
        for n in self.account.as_ref().map(|a| a.gone.iter().map(|d| d.node).collect::<Vec<_>>()).unwrap_or_default() {
            self.send_own_hello(&n, true);
        }
        Ok(())
    }

    /// Du principal : fait connaître mes appareils ajoutés les uns aux autres.
    fn introduce_siblings(&mut self) {
        let Some(a) = self.account.as_ref().filter(|a| a.root.is_some()) else { return };
        let all: Vec<(NodeId, OwnMsg)> = a.others.iter().filter_map(|d| Some((d.node, OwnMsg::Sibling { hello: d.hello.clone()?, name: d.name.clone() }))).collect();
        for n in self.other_nodes() {
            for (_, m) in all.iter().filter(|(x, _)| *x != n) {
                self.tell(&n, m, true);
            }
        }
    }

    /// Ce que je viens d'envoyer : mes autres appareils le rangent aussi. Le principal le fait en plus
    /// parvenir à `far`, que cet appareil ne peut pas joindre.
    pub(super) fn copy_to_own(&mut self, p: &AppPayload, far: &[Uid], track: Option<(String, String)>, refs: &[String]) {
        if self.account.is_none() {
            return;
        }
        let Ok(payload) = encode(p) else { return };
        let main = self.main_node();
        for n in self.other_nodes() {
            let to = if n == main { far.to_vec() } else { Vec::new() };
            let track = track.clone().filter(|_| !to.is_empty());
            self.tell_with(&n, &OwnMsg::Sent { payload: payload.clone(), to }, true, track, refs.to_vec());
        }
    }

    /// Un appareil ajouté confie un message au principal, pour des personnes qui ne le connaissent pas.
    pub(super) fn send_through_main(&mut self, to: &[Uid], p: &AppPayload, track: Option<(String, String)>, refs: Vec<String>) {
        if !for_main(p) || self.is_main() {
            return;
        }
        let (Ok(payload), main) = (encode(p), self.main_node()) else { return };
        self.tell_with(&main, &OwnMsg::Sent { payload, to: to.to_vec() }, true, track, refs);
    }

    /// Envoie à plusieurs personnes ce que je viens d'écrire, et une copie à mes autres appareils.
    pub(super) fn send_mine(&mut self, to: &[Uid], p: &AppPayload, track: Option<(String, String)>, refs: Vec<String>) {
        let (near, far): (Vec<Uid>, Vec<Uid>) = to.iter().cloned().partition(|u| self.reaches(u));
        for u in &near {
            self.enqueue_with(u, p, true, track.clone(), refs.clone());
        }
        self.copy_to_own(p, &far, track, &refs);
    }

    // ------------------------------------------------------------ arrivées

    /// Reliés : on se présente, puis on compare tout ce qu'on partage.
    pub(super) fn on_own_connected(&mut self, node: NodeId) {
        let to = device_addr(&self.me, &node);
        let gone = self.account.as_ref().is_some_and(|a| a.gone.iter().any(|d| d.node == node));
        self.recheck.insert(to.clone(), Instant::now());
        self.dirty.insert(to);
        self.wake.notify_one();
        if gone {
            return;
        }
        if let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(&node)) {
            d.last_seen = now_ms();
        }
        self.save_own(&node);
        self.send_own_hello(&node, false);
        self.compare_with(&node);
        if self.account.as_ref().is_some_and(|a| a.other(&node).is_some_and(|d| d.my_token.is_none())) {
            self.share_own_mailbox(&node);
        }
        if let Some((scope, msg)) = self.own_voice_state() {
            self.tell(&node, &OwnMsg::Voice { scope, msg }, false);
            self.tell_room();
        }
        self.emit(CoreEvent::DevicesChanged);
    }

    /// Compare registres, baux et journaux.
    fn compare_with(&mut self, node: &NodeId) {
        self.scan_regs();
        self.sync_contacts();
        let Some(a) = &mut self.account else { return };
        a.compared.insert(*node, Instant::now());
        let have = a.regs.iter().map(|(k, r)| (short(k.as_bytes()), r.0)).collect();
        let met: Vec<NodeId> = a.met.iter().copied().collect();
        let (is_main, floor) = (a.root.is_some(), a.floor.max(a.other(node).map_or(0, |d| d.floor)));
        self.tell(node, &OwnMsg::RegHave(have), false);
        if !is_main {
            self.tell(node, &OwnMsg::Met(met), false);
        }
        let leases: Vec<(Uid, Vec<u8>)> = self.my_leases.iter().filter_map(|(u, g)| Some((u.clone(), encode(g).ok()?))).collect();
        for part in leases.chunks(200) {
            self.tell(node, &OwnMsg::Leases(part.to_vec()), false);
        }
        let to = device_addr(&self.me, node);
        let mut out: Vec<(Scope, Digest)> = self.spaces.iter().map(|(id, s)| (Scope { space: id.clone(), chan: String::new() }, server_digest(s.log.op_ids().iter()))).collect();
        let since = day(floor);
        for (c, r) in &self.chans {
            if self.locate(c).is_some() {
                out.push((Scope { space: r.space.clone(), chan: c.clone() }, wire_digest(r).into_iter().filter(|d| d.0 >= since).collect()));
            }
        }
        for (scope, digest) in out {
            self.enqueue(&to, &AppPayload::SyncDigest { scope, digest }, false, None);
        }
    }

    /// Un autre de mes appareils m'écrit. La session prouve qu'il a la clé d'identité et la clé réseau ;
    /// ma liste, qu'il en a le droit.
    pub(super) fn handle_own(&mut self, via: NodeId, p: AppPayload) -> Res<()> {
        let Some(a) = &self.account else { return Err(LATER.into()) };
        if a.gone.iter().any(|d| d.node == via) {
            return self.answer_gone(&via, p);
        }
        if a.other(&via).is_none() || a.detached {
            // Retiré : l'ordre l'attend déjà dans sa file. Inconnu : peut-être ajouté depuis, la liste viendra.
            return Err(LATER.into());
        }
        let main = via == a.main();
        let to = device_addr(&self.me, &via);
        self.seen_now(&via);
        match p {
            AppPayload::Own(b) => self.on_own_msg(via, main, decode(&b)?),
            AppPayload::EnvelopeAck(ids) => {
                self.envelope_acked(&to, &ids);
                Ok(())
            }
            AppPayload::Wipe(b) => {
                let w: WipeOrder = decode(&b)?;
                w.verify(&self.identity.public(), &self.fingerprint())?;
                match w.scope {
                    WipeScope::Everything => self.order_erase(Erase::Panic)?,
                    WipeScope::Conversation(_) => self.on_own_wipe(&w),
                }
                Ok(())
            }
            AppPayload::SyncDigest { scope, digest } => {
                self.on_own_digest(via, scope, digest);
                Ok(())
            }
            AppPayload::SyncHave { scope, days } => {
                self.on_own_have(via, scope, days);
                Ok(())
            }
            AppPayload::AssetRequest(hashes) => {
                for h in hashes.iter().take(64) {
                    if let Some(b) = self.store.get_record::<Vec<u8>>("asset", &hex::encode(h)).ok().flatten() {
                        self.enqueue(&to, &AppPayload::Asset(b), false, None);
                    }
                }
                Ok(())
            }
            AppPayload::Asset(bytes) => self.take_asset(&bytes),
            _ => Err("inattendu entre mes appareils".into()),
        }
    }

    /// Cet appareil donne signe de vie (écrit au plus une fois par heure).
    fn seen_now(&mut self, node: &NodeId) {
        let now = now_ms();
        if let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(node)).filter(|d| (now - d.last_seen).abs() > 3_600_000) {
            d.last_seen = now;
            self.save_own(node);
        }
    }

    fn on_own_msg(&mut self, via: NodeId, main: bool, m: OwnMsg) -> Res<()> {
        let i_am_main = self.is_main();
        match m {
            OwnMsg::Hello { hello, name, floor, list, card } => {
                if main {
                    self.adopt_list(&list)?;
                    if let Some(c) = card {
                        self.adopt_card(c)?;
                    }
                }
                self.take_own_hello(via, hello)?;
                let first = {
                    let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(&via)) else { return Ok(()) };
                    let first = !d.joined;
                    (d.name, d.floor, d.joined, d.last_seen) = (clean_name(&name), floor.clamp(0, now_ms()), true, now_ms());
                    first
                };
                self.save_own(&via);
                self.emit(CoreEvent::DevicesChanged);
                if first {
                    if i_am_main {
                        self.introduce_siblings();
                    }
                    if self.online_nodes.contains(&via) {
                        self.on_own_connected(via);
                    }
                }
                Ok(())
            }
            OwnMsg::Sibling { hello, name } if main => {
                let card: DeviceCard = decode(&hello.card.body)?;
                let node = PrekeyBundle::from_bytes(&card.bundle)?.cert.node_id;
                self.take_own_hello(node, hello)?;
                if let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(&node)) {
                    d.name = clean_name(&name);
                }
                self.save_own(&node);
                self.emit(CoreEvent::DevicesChanged);
                Ok(())
            }
            OwnMsg::Removed { list } if main => {
                let a = self.account.as_ref().ok_or(Fail::from("compte"))?;
                let l = DeviceList::from_bytes(&list)?;
                l.verify(&RootPublic::from_bytes(&a.root_public)?, &self.identity.public())?;
                if l.version <= a.list.version || l.contains(self.device.node_id()) {
                    return Err("retrait périmé".into());
                }
                self.order_erase(Erase::Removed)
            }
            OwnMsg::Leave if i_am_main => self.remove_device(&via, false),
            OwnMsg::Contact(c) if main => self.on_own_contact(*c),
            OwnMsg::Met(nodes) if i_am_main => {
                if let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(&via)) {
                    d.met = nodes.into_iter().take(5_000).collect();
                }
                self.save_own(&via);
                Ok(())
            }
            OwnMsg::Regs(v) => {
                self.take_regs(v);
                Ok(())
            }
            OwnMsg::RegHave(theirs) => {
                let theirs: BTreeMap<[u8; 8], u64> = theirs.into_iter().collect();
                let now: BTreeMap<String, Vec<u8>> = self.read_regs().into_iter().collect();
                let regs = self.account.as_ref().map(|a| a.regs.clone()).unwrap_or_default();
                let newer: Vec<Reg> = regs.into_iter().filter(|(k, r)| theirs.get(&short(k.as_bytes())).is_none_or(|t| *t < r.0)).map(|(key, r)| Reg { value: now.get(&key).cloned().unwrap_or_default(), at: r.0, key }).collect();
                self.send_regs(&[via], newer);
                Ok(())
            }
            OwnMsg::Sent { payload, to } => self.on_own_sent(decode(&payload)?, to, i_am_main),
            OwnMsg::History(b) => self.on_own_history(decode(&b)?),
            OwnMsg::Relayed { from, payload } if main => {
                let p: AppPayload = decode(&payload)?;
                let node = self.contacts.get(&from).map(|c| c.node).ok_or(Fail::from("inconnu"))?;
                if !from_main(&p) {
                    return Err("transmission inattendue".into());
                }
                self.handle(&from, node, &payload)
            }
            OwnMsg::Voice { scope, msg } => {
                self.on_own_voice(via, scope, msg);
                Ok(())
            }
            OwnMsg::Room { chan, people } => {
                self.voice.elsewhere = Some((via, chan, people.into_iter().take(500).collect()));
                Ok(())
            }
            OwnMsg::CallTaken { chan } => {
                self.stop_ringing(&chan);
                Ok(())
            }
            OwnMsg::Receipt { chan, msg, state } => {
                let s = if state >= 3 { DeliveryState::Read } else { DeliveryState::Delivered };
                let me = self.me.clone();
                if self.chans.contains_key(&chan) && self.log(&chan).get(&msg).is_some_and(|m| m.author == me) && self.delivered.get(&msg) != Some(&DeliveryState::Read) {
                    self.delivered.insert(msg.clone(), s);
                    self.emit_message(&chan, &msg, false);
                }
                Ok(())
            }
            OwnMsg::Leases(v) => {
                for (u, b) in v.into_iter().take(5_000) {
                    self.take_my_lease(&u, &b);
                }
                Ok(())
            }
            OwnMsg::Gift(ticket) if main => {
                // Celle de la communauté cède la place : mon propre relais vaut mieux.
                if ticket.len() < 1_000 && !self.has_own_mailbox() {
                    self.gift = Some((self.me.clone(), ticket));
                }
                Ok(())
            }
            OwnMsg::Mailbox { n, addr } => {
                if let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(&via)).filter(|d| n > d.seen_mailbox) {
                    (d.seen_mailbox, d.mailbox) = (n, addr);
                }
                self.save_own(&via);
                Ok(())
            }
            OwnMsg::Sibling { .. } | OwnMsg::Removed { .. } | OwnMsg::Leave | OwnMsg::Contact(_) | OwnMsg::Met(_) | OwnMsg::Relayed { .. } | OwnMsg::Gift(_) => Err("pas de cet appareil".into()),
        }
    }

    /// Noté sur le disque : verrouiller l'appli à cet instant ne fait pas oublier l'ordre.
    pub(super) fn order_erase(&mut self, why: Erase) -> Res<()> {
        self.store.put("erase", &why)?;
        self.erase = Some(why);
        self.erased.notify_one();
        Ok(())
    }

    /// Range la carte d'un de mes appareils, si elle est bien à lui.
    fn take_own_hello(&mut self, node: NodeId, hello: DeviceHello) -> Res<()> {
        let id = self.identity.public();
        let a = self.account.as_mut().ok_or(Fail::from("compte"))?;
        let cert = a.list.devices.iter().find(|d| d.node_id == node).cloned().ok_or(Fail::from("appareil inconnu"))?;
        let card = check_device_card(&hello, &id, &cert)?;
        let d = a.other_mut(&node).ok_or(Fail::from("appareil inconnu"))?;
        let old = d.hello.as_ref().and_then(|h| decode::<DeviceCard>(&h.card.body).ok()).map_or(0, |c| c.revision);
        if card.revision >= old {
            d.hello = Some(hello);
        }
        self.save_own(&node);
        Ok(())
    }

    /// La carte du compte, signée par l'appareil principal : je la transmets aux membres de mes serveurs.
    fn adopt_card(&mut self, c: Signed) -> Res<()> {
        let card: Card = decode(&c.body)?;
        let b = PrekeyBundle::from_bytes(&card.bundle)?;
        if b.identity != self.identity.public() || b.cert.node_id != self.main_node() {
            return Err("carte d'un autre".into());
        }
        b.identity.verify_with_context(CARD_CONTEXT, &c.body, &declined_crypto::HybridSignature::from_bytes(&c.sig)?)?;
        if decode::<Card>(&self.my_card.body).is_ok_and(|o| o.revision >= card.revision) {
            return Ok(());
        }
        self.my_card = c;
        self.store.put("card", &(self.card_rev, &self.my_card))?;
        Ok(())
    }

    // ------------------------------------------------------------ personnes

    /// Une personne a changé : l'appareil principal le dit aux autres.
    pub(crate) fn contact_changed(&mut self, uid: &str) {
        if self.account.as_ref().is_some_and(|a| a.root.is_some() && !a.others.is_empty()) {
            self.sync_contact(uid);
        }
    }

    fn sync_contacts(&mut self) {
        if self.account.as_ref().is_some_and(|a| a.root.is_some() && !a.others.is_empty()) {
            for u in self.contacts.keys().cloned().collect::<Vec<_>>() {
                self.sync_contact(&u);
            }
        }
    }

    fn own_contact(&self, uid: &str) -> Option<OwnContact> {
        let c = self.contacts.get(uid).filter(|c| !c.transient && !c.rec.card.sig.is_empty())?;
        Some(OwnContact {
            user: uid.into(),
            card: c.rec.card.clone(),
            account: c.peer.pin.as_ref().map(|p| AccountExtra { root: p.root.clone(), list: p.list.clone() }),
            devices: c.peer.devices.iter().filter_map(|d| d.hello.clone()).collect(),
            official: c.rec.official,
            version: c.rec.version.clone(),
            knows: c.peer.knows,
            changed: c.rec.key_changed,
        })
    }

    fn sync_contact(&mut self, uid: &str) {
        let Some(m) = self.own_contact(uid) else { return };
        let Ok(b) = encode(&m) else { return };
        let h = short(&b);
        for n in self.other_nodes() {
            let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(&n)) else { continue };
            if d.told.get(uid) == Some(&h) || !d.joined || d.last_seen < now_ms() - ASLEEP_MS {
                continue;
            }
            d.told.insert(uid.into(), h);
            self.save_own(&n);
            // Une fiche remplace la précédente, sinon une personne qui change sans cesse de carte remplirait ce disque.
            let (key, tag) = (device_addr(&self.me, &n), format!("contact:{uid}"));
            let old: Vec<u64> = self.outbox.get(&key).into_iter().flatten().filter(|i| i.refs.contains(&tag)).map(|i| i.seq).collect();
            for s in old {
                self.sent(&key, s, false);
            }
            self.tell_with(&n, &OwnMsg::Contact(Box::new(m.clone())), true, None, vec![tag]);
        }
    }

    /// Une personne, telle que mon appareil principal la connaît : il a vérifié d'où venait sa racine.
    fn on_own_contact(&mut self, m: OwnContact) -> Res<()> {
        let card: Card = decode(&m.card.body)?;
        let node = PrekeyBundle::from_bytes(&card.bundle)?.cert.node_id;
        self.learn_card(&m.card, Some(&m.user), false, Some(node))?;
        self.keep(&m.user);
        let old = self.contacts.get(&m.user).and_then(|c| c.peer.pin.as_ref().map(|p| p.root.clone()));
        if old != m.account.as_ref().map(|a| a.root.clone()) {
            // Racine changée après une vérification des mots sur l'appareil principal.
            for n in self.contacts.get(&m.user).map(|c| c.peer.devices.iter().map(|d| d.node).collect::<Vec<_>>()).unwrap_or_default() {
                self.drop_device(&m.user, &n);
            }
            if let Some(c) = self.contacts.get_mut(&m.user) {
                c.peer.pin = None;
            }
        }
        if let Some(a) = &m.account {
            self.pin_account(&m.user, a, Some(node))?;
            self.update_account(&m.user, a, None)?;
        }
        let list = m.account.as_ref().and_then(|a| DeviceList::from_bytes(&a.list).ok());
        for h in m.devices {
            let (Some(l), Some(c)) = (&list, self.contacts.get_mut(&m.user)) else { break };
            let Ok(dc) = decode::<DeviceCard>(&h.card.body) else { continue };
            let Some(cert) = PrekeyBundle::from_bytes(&dc.bundle).ok().and_then(|b| l.devices.iter().find(|x| **x == b.cert)) else { continue };
            if check_device_card(&h, &c.identity, cert).is_err() {
                continue;
            }
            if let Some(d) = c.peer.device_mut(&cert.node_id).filter(|d| d.hello.as_ref().and_then(|o| decode::<DeviceCard>(&o.card.body).ok()).is_none_or(|o| o.revision < dc.revision)) {
                d.official = super::check_build(&h.build);
                d.hello = Some(h);
            }
        }
        if let Some(c) = self.contacts.get_mut(&m.user) {
            c.rec.official = m.official;
            c.rec.version = m.version.chars().filter(|c| c.is_ascii_graphic()).take(40).collect();
            c.peer.knows = m.knows;
            // Le principal décide : c'est lui qui a vu d'où venait la carte.
            c.rec.key_changed = m.changed;
        }
        self.save_contact(&m.user);
        self.save_peer(&m.user);
        self.settle_reg(&format!("rel/{}", m.user));
        self.greet(&m.user);
        self.emit_user(&m.user);
        Ok(())
    }

    /// Cet appareil d'un correspondant a oublié les miens (clés neuves) : il faudra se représenter.
    pub(super) fn forget_met(&mut self, node: &NodeId) {
        if self.account.as_mut().is_some_and(|a| a.met.remove(node)) {
            self.save_met();
        }
    }

    fn save_met(&mut self) {
        let Some(a) = &self.account else { return };
        let met: Vec<NodeId> = a.met.iter().copied().collect();
        let _ = self.store.put("met", &a.met);
        let main = a.main();
        self.tell(&main, &OwnMsg::Met(met), false);
    }

    /// Un élément a été remis et enregistré : ce que ça change pour mes appareils.
    pub(super) fn after_delivery(&mut self, key: &str, payload: &[u8]) {
        if self.account.is_none() {
            return;
        }
        match decode::<AppPayload>(payload) {
            Ok(AppPayload::Device(_)) => {
                let Some(n) = self.dest(key).map(|d| d.node) else { return };
                if self.account.as_mut().is_some_and(|a| a.met.insert(n)) {
                    self.save_met();
                }
            }
            Ok(AppPayload::Own(b)) if matches!(decode(&b), Ok(OwnMsg::Removed { .. } | OwnMsg::Hello { .. })) => {
                if let Some(n) = node_of(key).filter(|n| self.account.as_ref().is_some_and(|a| a.gone.iter().any(|d| d.node == *n))) {
                    self.forget_gone(&n);
                }
            }
            _ => {}
        }
    }

    /// Le principal a reçu ceci d'un appareil d'un correspondant : mes appareils qu'il ne connaît pas
    /// doivent l'avoir aussi.
    pub(super) fn relay_to_own(&mut self, from: &str, via: &NodeId, payload: &[u8]) {
        let Some(a) = self.account.as_ref().filter(|a| a.root.is_some()) else { return };
        let to: Vec<NodeId> = a.others.iter().filter(|d| d.joined && !d.met.contains(via)).map(|d| d.node).collect();
        let blocked = self.contacts.get(from).is_none_or(|c| c.rec.rel == Relationship::Blocked || c.transient);
        if to.is_empty() || blocked || !decode::<AppPayload>(payload).is_ok_and(|p| from_main(&p)) {
            return;
        }
        let refs = payload_refs(payload);
        for n in to {
            self.tell_with(&n, &OwnMsg::Relayed { from: from.into(), payload: payload.to_vec() }, true, None, refs.clone());
        }
    }

    // ------------------------------------------------------------ messages

    /// Un autre de mes appareils vient d'écrire. Ici comme si je l'avais fait moi-même, puis, si je suis le
    /// principal, chez ceux qu'il ne peut pas joindre.
    fn on_own_sent(&mut self, mut p: AppPayload, to: Vec<Uid>, i_am_main: bool) -> Res<()> {
        if !for_main(&p) {
            return Err("envoi inattendu".into());
        }
        // Un effacement daté de loin (téléphone mal réglé, ou volé) effacerait, à son arrivée chez l'ami, ce que
        // j'aurai écrit d'ici là : je le signe de nouveau à l'heure qu'il est ici.
        if let AppPayload::Wipe(b) = &p {
            let w: WipeOrder = decode(b)?;
            w.verify(&self.identity.public(), &self.fingerprint())?;
            if (w.issued_at.min(1 << 40) as i64) * 1000 > now_ms() + super::privacy::CLOCK_SLACK {
                p = AppPayload::Wipe(encode(&WipeOrder::issue(&self.identity, None, w.scope, now_ms() as u64 / 1000))?);
            }
        }
        let mut track = None;
        let mut allowed: Option<BTreeSet<Uid>> = None;
        // Mes choix n'arrivent qu'après ma file : accepter un ami puis lui écrire doit marcher dans cet ordre.
        for u in &to {
            let rel = self.contacts.get(u).map(|c| c.rec.rel);
            if matches!(p, AppPayload::FriendAccept) && rel == Some(Relationship::PendingIn) {
                self.become_friends(u);
            }
            if matches!(&p, AppPayload::DmOps { scope, .. } if scope.space == dm_id(&self.me, u)) && rel.is_some() && !self.dms.contains_key(&dm_id(&self.me, u)) {
                self.open_dm(u)?;
            }
        }
        match &p {
            AppPayload::DmOps { scope, .. } | AppPayload::Ops { scope, .. } => {
                let ops = ops_of(&p);
                // Au nom de personne d'autre : ce chemin mène chez les amis.
                let mine: Vec<_> = ops.iter().map(|o| decode_msg_op(scope, &o.body)).collect::<Res<_>>()?;
                if mine.iter().any(|o| o.author != self.me) {
                    return Err("message d'un autre".into());
                }
                track = mine.last().filter(|o| o.id.starts_with('m')).map(|o| (scope.chan.clone(), o.id.clone()));
                // Avant de les appliquer : une suppression ferait oublier à quel bot le message était adressé.
                let bots: Vec<Uid> = mine.iter().flat_map(|o| self.recipients_of(&scope.chan, o)).collect();
                self.take_own_ops(scope, ops);
                // Membres d'aujourd'hui : l'autre appareil a pu manquer un départ.
                allowed = Some(self.recipients(&scope.chan).into_iter().chain(bots).collect());
            }
            AppPayload::ServerOps { server, ops } => {
                let me = self.me.clone();
                let before: BTreeSet<Uid> = self.member_ids(server).into_iter().collect();
                self.on_server_ops(&me, server, ops.clone())?;
                allowed = Some(before.into_iter().chain(self.member_ids(server)).collect());
            }
            AppPayload::Opened { scope, msg } => self.on_own_opened(scope, msg),
            AppPayload::Wipe(b) => {
                let w: WipeOrder = decode(b)?;
                w.verify(&self.identity.public(), &self.fingerprint())?;
                if !matches!(w.scope, WipeScope::Conversation(_)) {
                    return Err("ordre inattendu".into());
                }
                self.on_own_wipe(&w);
            }
            _ => {}
        }
        if !i_am_main {
            return Ok(());
        }
        let refs = encode(&p).map(|b| payload_refs(&b)).unwrap_or_default();
        for u in to.into_iter().collect::<BTreeSet<_>>() {
            if allowed.as_ref().is_none_or(|a| a.contains(&u)) && self.contacts.get(&u).is_some_and(|c| !c.transient) {
                self.ensure_lease(&u);
                self.enqueue_with(&u, &p, true, track.clone(), refs.clone());
            }
        }
        Ok(())
    }

    /// Historique venu d'un autre de mes appareils : de moi ou des autres.
    fn on_own_history(&mut self, p: AppPayload) -> Res<()> {
        match &p {
            AppPayload::DmOps { scope, .. } | AppPayload::Ops { scope, .. } => self.take_own_ops(scope, ops_of(&p)),
            AppPayload::ServerOps { server, ops } => {
                let me = self.me.clone();
                self.on_server_ops(&me, server, ops.clone())?;
            }
            _ => return Err("historique inattendu".into()),
        }
        Ok(())
    }

    fn take_own_ops(&mut self, scope: &Scope, ops: Vec<Signed>) {
        if self.locate(&scope.chan).is_none_or(|(s, _)| s != scope.space) {
            return; // la comparaison des journaux les rendra
        }
        let (me, mut cache) = (self.me.clone(), PastStates::new());
        for s in ops {
            if let Err(e) = self.ingest(&me, scope, &s, &mut cache) {
                tracing::debug!("de mon autre appareil : {e}");
            }
        }
    }

    /// Lecture unique ouverte ailleurs : elle ne s'ouvre plus ici.
    fn on_own_opened(&mut self, scope: &Scope, id: &str) {
        if self.locate(&scope.chan).is_none_or(|(s, _)| s != scope.space) || self.once.get(id).is_some_and(|r| r.opened_at.is_some()) || !crate::ids::valid(id, "m") {
            return;
        }
        let me = self.me.clone();
        let m = self.log(&scope.chan).get(id).filter(|m| m.once && m.author != me).cloned();
        self.opened_elsewhere(scope, id, m.as_ref().map_or_else(now_ms, |m| m.at), m.map(|m| m.attachments.iter().map(|a| a.id.clone()).collect()).unwrap_or_default());
        self.emit_message(&scope.chan, id, false);
    }

    fn on_own_wipe(&mut self, w: &WipeOrder) {
        let WipeScope::Conversation(b) = w.scope else { return };
        let Some(space) = self.dms.keys().chain(self.spaces.keys()).find(|s| crate::ids::raw(s) == Some(b)).cloned() else { return };
        let me = self.me.clone();
        self.drop_capsules(|r| r.space == space);
        self.wipe_user(&me, (w.issued_at.min(1 << 40) as i64) * 1000 + 999, Some(&space));
    }

    fn on_own_digest(&mut self, via: NodeId, scope: Scope, theirs: Digest) {
        let to = device_addr(&self.me, &via);
        if scope.chan.is_empty() {
            if !crate::ids::valid(&scope.space, "sg") {
                return;
            }
            let mine: BTreeSet<String> = self.spaces.get(&scope.space).map(|s| s.log.op_ids().into_iter().collect()).unwrap_or_default();
            if server_digest(mine.iter()) != theirs {
                self.enqueue(&to, &AppPayload::SyncHave { scope, days: vec![(0, mine.into_iter().collect())] }, false, None);
            }
            return;
        }
        if theirs.len() > 40_000 || self.locate(&scope.chan).is_none_or(|(s, _)| s != scope.space) {
            return;
        }
        let Some(a) = &self.account else { return };
        let since = day(a.floor.max(a.other(&via).map_or(0, |d| d.floor)));
        let mine: BTreeMap<u32, _> = self.chans.get(&scope.chan).map(wire_digest).unwrap_or_default().into_iter().map(|d| (d.0, d)).collect();
        let theirs: BTreeMap<u32, _> = theirs.into_iter().map(|d| (d.0, d)).collect();
        let days = mine.keys().chain(theirs.keys()).copied().filter(|d| *d >= since && mine.get(d) != theirs.get(d)).collect::<BTreeSet<_>>().into_iter().collect();
        self.tell_have(&to, scope, days);
    }

    /// L'autre a dit ce qu'il a : je lui envoie le reste, de tous les auteurs.
    fn on_own_have(&mut self, via: NodeId, scope: Scope, days: Vec<(u32, Vec<String>)>) {
        let known: std::collections::HashSet<String> = days.iter().flat_map(|d| d.1.iter().cloned()).collect();
        let mut batch: Vec<Signed> = Vec::new();
        let (mut size, mut refs) = (0, Vec::new());
        let all: Vec<Signed> = if scope.chan.is_empty() {
            let mut v: Vec<_> = self.server_ops_signed(&scope.space).into_iter().filter_map(|s| Some((Self::decode_server_op(&scope.space, &s).filter(|o| !known.contains(&o.id))?.lamport, s))).collect();
            v.sort_by_key(|x| x.0);
            v.into_iter().map(|x| x.1).collect()
        } else {
            if self.locate(&scope.chan).is_none_or(|(s, _)| s != scope.space) {
                return;
            }
            let wanted: BTreeSet<u32> = days.iter().map(|d| d.0).collect();
            let ids: Vec<String> = self.log(&scope.chan).ops().filter(|o| wanted.contains(&day(o.at)) && !known.contains(&o.id)).map(|o| o.id.clone()).collect();
            ids.iter().filter_map(|id| self.store.load_channel_op(&scope.chan, id).ok().flatten()).filter_map(|r| self.open_op(&r)).map(|s| Signed { body: s.body, sig: s.sig }).collect()
        };
        let n = all.len();
        for (i, s) in all.into_iter().enumerate() {
            size += s.body.len() + s.sig.len();
            if !scope.chan.is_empty() {
                refs.extend(decode_msg_op(&scope, &s.body).map(|o| text_refs(&o)).unwrap_or_default());
            }
            batch.push(s);
            if size < BATCH && i + 1 < n {
                continue;
            }
            size = 0;
            let ops = std::mem::take(&mut batch);
            let p = if scope.chan.is_empty() {
                AppPayload::ServerOps { server: scope.space.clone(), ops }
            } else if scope.space.starts_with('d') {
                AppPayload::DmOps { scope: scope.clone(), ops: ops.into_iter().map(|s| s.body).collect() }
            } else {
                AppPayload::Ops { scope: scope.clone(), ops }
            };
            if let Ok(b) = encode(&p) {
                self.tell_with(&via, &OwnMsg::History(b), false, None, std::mem::take(&mut refs));
            }
        }
    }

    pub(super) fn tell_receipt(&mut self, chan: &str, msg: &str, s: DeliveryState) {
        let state = match s {
            DeliveryState::Delivered => 2,
            DeliveryState::Read => 3,
            _ => return,
        };
        if self.account.is_some() {
            self.tell_all(&OwnMsg::Receipt { chan: chan.into(), msg: msg.into(), state }, false);
        }
    }

    // ------------------------------------------------------------ baux que je donne

    pub(super) fn tell_lease(&mut self, uid: &str, g: &LeaseGrant) {
        if let (true, Ok(b)) = (self.account.is_some(), encode(g)) {
            self.tell_all(&OwnMsg::Leases(vec![(uid.into(), b)]), false);
        }
    }

    /// N'importe lequel de mes appareils prolonge un bail : le numéro le plus haut fait foi partout, sinon
    /// le suivant serait refusé chez l'ami comme déjà vu.
    fn take_my_lease(&mut self, uid: &str, b: &[u8]) {
        let (Ok(g), Some(c)) = (decode::<LeaseGrant>(b), self.contacts.get(uid)) else { return };
        if g.recipient != c.identity.fingerprint() || g.verify(&self.identity.public(), now_ms() as u64 / 1000).is_err() {
            return;
        }
        // Autre clé : le plus récent (un retrait d'appareil les remplace toutes). Même clé : le numéro.
        if self.my_leases.get(uid).is_none_or(|o| if o.key.id == g.key.id { (g.seq, g.expires_at) > (o.seq, o.expires_at) } else { g.issued_at > o.issued_at }) {
            let _ = self.store.put_record("mylease", uid, &g);
            self.my_leases.insert(uid.into(), g);
        }
    }

    // ------------------------------------------------------------ boîtes aux lettres

    /// Donne à un de mes appareils l'adresse de ma boîte, avec un jeton à lui seul.
    pub(super) fn share_own_mailbox(&mut self, node: &NodeId) {
        if self.own_dest(node).is_none() {
            return; // pas encore présenté : le message se perdrait, et ce jeton ne serait plus jamais redonné
        }
        let mine = self.relays.iter().find_map(|r| r.mailbox.clone());
        let n = self.tick();
        let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(node)) else { return };
        let addr = match mine {
            None if d.my_token.is_none() => return,
            None => {
                d.my_token = None;
                None
            }
            Some(m) => {
                let secret = *d.my_token.get_or_insert_with(declined_relay::common::new_token);
                Some(MailboxAddress { relay: m.relay, relay_node_id: m.node, mailbox_id: m.mailbox, secret })
            }
        };
        self.save_own(node);
        self.tokens_dirty = true;
        self.tell(node, &OwnMsg::Mailbox { n, addr }, true);
    }

    pub(super) fn share_own_mailboxes(&mut self) {
        for n in self.other_nodes() {
            self.share_own_mailbox(&n);
        }
    }

    // ------------------------------------------------------------ registres

    /// Prochaine date commune à mes appareils.
    pub(super) fn tick(&mut self) -> u64 {
        let now = now_ms() as u64;
        let Some(a) = &mut self.account else { return now };
        a.clock = a.clock.max(now) + 1;
        let at = a.clock;
        // Gardée : après un redémarrage, elle ne doit pas revenir derrière ce qu'elle a déjà daté.
        let _ = self.store.put("own_clock", &at);
        at
    }

    /// Valeur actuelle de chaque choix partagé.
    fn read_regs(&self) -> Vec<(String, Vec<u8>)> {
        let mut v = Vec::new();
        let mut put = |k: String, x: postcard::Result<Vec<u8>>| v.extend(x.ok().map(|x| (k, x)));
        for (u, c) in self.contacts.iter().filter(|(_, c)| !c.transient) {
            put(format!("rel/{u}"), encode(&(c.rec.rel, c.rec.since, c.rec.key_changed)));
            if !c.rec.note.is_empty() {
                put(format!("note/{u}"), encode(&c.rec.note));
            }
        }
        for (id, d) in &self.dms {
            put(format!("dm/{id}"), encode(&(&d.peer, d.request, d.ephemeral)));
        }
        for (c, r) in &self.chans {
            if r.read_at > 0 || r.joined {
                put(format!("read/{c}"), encode(&(r.read_at, &r.read_id, r.joined)));
            }
        }
        for (id, s) in &self.spaces {
            put(format!("space/{id}"), encode(&s.rec));
        }
        for (id, t) in &self.mute_until {
            put(format!("mute/{id}"), encode(t));
        }
        // Une identité séparée ne doit pas se deviner sur un autre appareil : ses serveurs n'y sont pas nommés.
        let here = |id: &String| self.spaces.contains_key(id) || self.dms.contains_key(id);
        let mut folders: Vec<ServerFolder> = self.store.get("folders").ok().flatten().unwrap_or_default();
        folders.iter_mut().for_each(|f| f.server_ids.retain(here));
        folders.retain(|f| !f.server_ids.is_empty());
        put("folders".into(), encode(&folders));
        let hidden: BTreeSet<&String> = self.hidden.iter().filter(|i| here(i)).collect();
        put("hidden".into(), encode(&(hidden, self.hidden_code)));
        put("profile".into(), encode(&(&self.profile, &self.my_extra)));
        put("status".into(), encode(&(self.status, &self.custom)));
        put("settings".into(), encode(&self.shared_settings().to_string()));
        v
    }

    fn shared_settings(&self) -> serde_json::Value {
        let all = serde_json::to_value(&self.settings).unwrap_or_default();
        SHARED.iter().map(|k| (k.to_string(), all[*k].clone())).collect::<serde_json::Map<_, _>>().into()
    }

    /// Repère ce qui a changé ici depuis la dernière fois, le date, et le dit aux autres. Un choix qui
    /// disparaît (note vidée, sourdine levée) devient une valeur vide.
    pub(super) fn scan_regs(&mut self) {
        if self.account.is_none() {
            return;
        }
        let now: BTreeMap<String, Vec<u8>> = self.read_regs().into_iter().collect();
        let old = &self.account.as_ref().expect("présent").regs;
        let empty = hash16(&[]);
        let mut changed: Vec<(String, Vec<u8>)> = now.iter().filter(|(k, v)| old.get(*k).is_none_or(|r| r.1 != hash16(v))).map(|(k, v)| (k.clone(), v.clone())).collect();
        changed.extend(old.iter().filter(|(k, r)| !now.contains_key(*k) && r.1 != empty).map(|(k, _)| (k.clone(), Vec::new())));
        if changed.is_empty() {
            return;
        }
        let mut out = Vec::new();
        let grouped = self.store.begin().is_ok();
        for (key, value) in changed {
            let at = self.tick();
            self.stamp(&key, at, hash16(&value));
            out.push(Reg { key, at, value });
        }
        if grouped {
            let _ = self.store.commit();
        }
        self.send_regs(&self.other_nodes(), out);
    }

    fn stamp(&mut self, key: &str, at: u64, h: [u8; 16]) {
        let _ = self.store.put_record("reg", key, &(at, h));
        if let Some(a) = &mut self.account {
            a.clock = a.clock.max(at);
            a.regs.insert(key.into(), (at, h));
        }
    }

    fn send_regs(&mut self, to: &[NodeId], regs: Vec<Reg>) {
        for part in regs.chunks(300) {
            for n in to {
                self.tell(n, &OwnMsg::Regs(part.to_vec()), false);
            }
        }
    }

    /// Applique les choix faits ailleurs, quand ils sont plus récents que les miens.
    fn take_regs(&mut self, mut v: Vec<Reg>) {
        // Ce que je viens de changer moi-même, pas encore daté, l'est d'abord : sinon il passerait pour ancien.
        self.scan_regs();
        v.truncate(5_000);
        v.sort_by(|a, b| a.at.cmp(&b.at));
        let mut done = Vec::new();
        for r in v {
            match self.take_reg(&r) {
                Ok(true) => done.push((r.key, r.at)),
                Ok(false) => {}
                Err(e) => tracing::debug!("choix {} : {e}", r.key.split('/').next().unwrap_or_default()),
            }
        }
        if done.is_empty() {
            return;
        }
        // L'empreinte gardée est celle de MA valeur : ce qui n'existe pas ici (un serveur inconnu dans un
        // dossier) ne doit pas passer pour un changement de ma part.
        let now: BTreeMap<String, Vec<u8>> = self.read_regs().into_iter().collect();
        for (key, at) in done {
            let h = hash16(now.get(&key).map_or(&[], Vec::as_slice));
            self.stamp(&key, at, h);
        }
    }

    /// Cette valeur vient d'un autre de mes appareils : elle n'est pas un choix fait ici.
    fn settle_reg(&mut self, key: &str) {
        let h = self.read_regs().into_iter().find(|(k, _)| k == key).map_or_else(|| hash16(&[]), |(_, v)| hash16(&v));
        let at = self.account.as_ref().and_then(|a| a.regs.get(key)).map_or(0, |r| r.0);
        self.stamp(key, at, h);
    }

    /// Vrai si ce choix a été appliqué.
    fn take_reg(&mut self, r: &Reg) -> Res<bool> {
        if r.key.len() > 200 || r.value.len() > MAX_REG || r.at > now_ms() as u64 + MAX_AHEAD {
            return Err("hors bornes".into());
        }
        let theirs = (r.at, hash16(&r.value));
        // À date égale, l'empreinte départage : les deux appareils tranchent pareil.
        if self.account.as_ref().and_then(|a| a.regs.get(&r.key)).is_some_and(|mine| *mine >= theirs) {
            return Ok(false);
        }
        self.apply_reg(&r.key, &r.value)?;
        // Daté tout de suite : une valeur plus ancienne du même lot ne repassera pas derrière.
        if let Some(a) = &mut self.account {
            a.regs.insert(r.key.clone(), theirs);
        }
        Ok(true)
    }

    fn apply_reg(&mut self, key: &str, v: &[u8]) -> Res<()> {
        let (kind, id) = key.split_once('/').unwrap_or((key, ""));
        let gone = v.is_empty();
        match kind {
            "rel" if !gone => {
                let (rel, since, changed): (Relationship, Option<i64>, bool) = decode(v)?;
                let old = self.contacts.get(id).map(|c| (c.rec.rel, c.rec.key_changed)).ok_or(Fail::from("inconnu"))?;
                if rel != old.0 {
                    match rel {
                        Relationship::Friend => self.become_friends(id),
                        Relationship::Blocked => {
                            self.set_rel(id, rel);
                            self.forget_queues(id);
                            let dm = dm_id(&self.me, id);
                            self.drop_capsules(|r| r.space == dm);
                        }
                        _ => self.set_rel(id, rel),
                    }
                }
                if let Some(c) = self.contacts.get_mut(id) {
                    (c.rec.since, c.rec.key_changed) = (since, changed);
                }
                self.tokens_dirty = true; // qui n'est plus rien pour moi ne dépose plus dans ma boîte
                self.save_contact(id);
                if old.1 && !changed {
                    self.repin(id);
                }
                self.emit_user(id);
            }
            "note" => {
                let note: String = if gone { String::new() } else { decode(v)? };
                let c = self.contacts.get_mut(id).ok_or(Fail::from("inconnu"))?;
                c.rec.note = note.chars().take(256).collect();
                self.save_contact(id);
                self.emit_user(id);
            }
            "dm" if !gone => {
                let (peer, request, ephemeral): (Uid, bool, Option<u64>) = decode(v)?;
                if id != dm_id(&self.me, &peer) || !self.contacts.contains_key(&peer) {
                    return Err("conversation inconnue".into());
                }
                let d = self.dms.entry(id.into()).or_insert_with(|| DmRec { peer, open: false, request, ephemeral });
                (d.request, d.ephemeral) = (request, ephemeral);
                self.save_dm(id);
                self.chans.entry(id.into()).or_insert_with(|| ChanRec { space: id.into(), ..Default::default() });
                self.save_chan(id);
                self.emit_space(id);
            }
            "read" if !gone => {
                let (at, msg, joined): (i64, Option<String>, bool) = decode(v)?;
                if !self.chans.contains_key(id) {
                    return Err("conversation inconnue".into());
                }
                let me = self.me.clone();
                let left = self.log(id).messages().rev().take_while(|m| m.at > at).filter(|m| m.author != me).count() as u32;
                let r = self.chans.get_mut(id).expect("présent");
                (r.read_at, r.read_id, r.joined, r.unread, r.mentions) = (at, msg, joined, left, r.mentions.min(left));
                let space = r.space.clone();
                self.save_chan(id);
                self.emit_space(&space);
                if id.starts_with('t') {
                    self.emit_thread(id);
                }
            }
            "space" if !gone => {
                let rec: SpaceRec = decode(v)?;
                self.spaces.get_mut(id).ok_or(Fail::from("serveur inconnu"))?.rec = rec;
                self.save_space(id);
                self.emit_space(id);
            }
            "mute" => {
                if gone {
                    self.forget_mute(id);
                } else {
                    let t: i64 = decode(v)?;
                    self.mute_until.insert(id.into(), t);
                    self.store.put_record("mute", id, &t)?;
                }
            }
            "folders" if !gone => {
                let new: Vec<ServerFolder> = decode(v)?;
                let mine: Vec<ServerFolder> = self.store.get("folders")?.unwrap_or_default();
                self.store.put("folders", &self.merge_folders(new, mine))?;
                self.emit(CoreEvent::HiddenChanged);
            }
            "hidden" if !gone => {
                let (ids, code): (BTreeSet<String>, _) = decode(v)?;
                let keep: Vec<String> = self.hidden.iter().filter(|i| !self.spaces.contains_key(*i) && !self.dms.contains_key(*i)).cloned().collect();
                self.hidden = ids.into_iter().chain(keep).collect();
                self.hidden_code = code;
                if self.hidden_code.is_none() {
                    self.hidden.clear();
                }
                self.save_hidden()?;
                self.emit(CoreEvent::HiddenChanged);
            }
            "profile" if !gone => {
                let (p, x): (Profile, CardExtra) = decode(v)?;
                check_profile(&p)?;
                (self.profile, self.my_extra) = (p, x.checked());
                self.refresh_card()?;
                let missing: Vec<AssetHash> = profile_assets(&self.profile).into_iter().filter(|h| !self.assets.contains(h)).collect();
                if !missing.is_empty() {
                    for n in self.other_nodes() {
                        self.enqueue(&device_addr(&self.me, &n), &AppPayload::AssetRequest(missing.clone()), false, None);
                    }
                }
                self.emit_me();
            }
            "status" if !gone => {
                (self.status, self.custom) = decode(v)?;
                self.store.put("status", &(self.status, &self.custom))?;
                self.broadcast_presence();
                self.emit_me();
            }
            "settings" if !gone => {
                let new: serde_json::Value = serde_json::from_str(&decode::<String>(v)?)?;
                let mut all = serde_json::to_value(&self.settings)?;
                for k in SHARED {
                    if let Some(x) = new.get(k) {
                        all[k] = x.clone();
                    }
                }
                let mut s: Settings = serde_json::from_value(all)?;
                s.lease_days = s.lease_days.clamp(1, 3650);
                s.my_messages_expire = s.my_messages_expire.filter(|t| *t > 0).map(|t| t.clamp(60, 365 * 86_400));
                s.recent_emojis.truncate(27);
                s.recent_emojis.retain(|e| e.len() <= 80);
                let shares = s.share_presence != self.settings.share_presence;
                self.settings = s;
                self.store.put("settings", &serde_json::to_string(&self.settings)?)?;
                if shares {
                    self.broadcast_presence();
                }
                self.emit(CoreEvent::SettingsChanged);
            }
            _ => return Err("choix inconnu".into()),
        }
        Ok(())
    }

    /// Dossiers choisis ailleurs. Un serveur d'une identité séparée n'y figure pas : il garde sa place ici.
    fn merge_folders(&self, mut new: Vec<ServerFolder>, mine: Vec<ServerFolder>) -> Vec<ServerFolder> {
        for f in mine {
            let foreign: Vec<String> = f.server_ids.iter().filter(|i| !self.spaces.contains_key(*i)).cloned().collect();
            if foreign.is_empty() {
                continue;
            }
            match new.iter_mut().find(|n| n.id == f.id) {
                Some(n) => n.server_ids.extend(foreign),
                None => new.push(ServerFolder { server_ids: foreign, ..f }),
            }
        }
        for f in &mut new {
            let mut seen = BTreeSet::new();
            f.server_ids.retain(|i| seen.insert(i.clone()));
        }
        new
    }

    // ------------------------------------------------------------ ménage

    /// Chaque seconde : ce qui a changé ici part chez les autres ; les journaux sont recomparés de temps en temps.
    pub(super) fn own_housekeeping(&mut self) {
        let Some(a) = &self.account else { return };
        if a.detached {
            return;
        }
        let here: Vec<NodeId> = a.others.iter().map(|d| d.node).filter(|n| self.online_nodes.contains(n)).collect();
        for n in here {
            self.seen_now(&n);
        }
        let Some(a) = &self.account else { return };
        let asleep: Vec<NodeId> = a.others.iter().filter(|d| a.root.is_some() && d.joined && d.last_seen < now_ms() - ASLEEP_MS && !d.told.is_empty()).map(|d| d.node).collect();
        let over: Vec<NodeId> = a.gone.iter().filter(|d| d.last_seen < now_ms() - GONE_MS).map(|d| d.node).collect();
        let due: Vec<NodeId> = a.others.iter().map(|d| d.node).filter(|n| self.online_nodes.contains(n) && !self.napping(n) && a.compared.get(n).is_none_or(|t| t.elapsed() > Duration::from_secs(600))).collect();
        for n in asleep {
            self.purge_outbox(&device_addr(&self.me, &n));
            // Les personnes lui seront toutes redites à son retour.
            if let Some(d) = self.account.as_mut().and_then(|a| a.other_mut(&n)) {
                d.told.clear();
            }
            self.save_own(&n);
        }
        for n in over {
            self.purge_outbox(&device_addr(&self.me, &n));
            self.forget_gone(&n);
        }
        self.scan_regs();
        for n in due {
            self.compare_with(&n);
        }
    }

    pub fn rename_device(&mut self, name: &str) -> Res<()> {
        if self.account.is_none() {
            return Err("Ajoute d'abord un autre appareil.".into());
        }
        let name = clean_name(name);
        if let Some(a) = &mut self.account {
            a.name = name;
        }
        self.save_account()?;
        for n in self.other_nodes() {
            self.send_own_hello(&n, true);
        }
        if self.is_main() {
            self.introduce_siblings();
        }
        self.emit(CoreEvent::DevicesChanged);
        Ok(())
    }

    // ------------------------------------------------------------ vue

    pub fn view_devices(&self) -> Vec<DeviceView> {
        let me = *self.device.node_id();
        let Some(a) = &self.account else {
            return vec![DeviceView { id: hex::encode(me), name: String::new(), main: true, this: true, online: true, last_seen: None, pending: false, detached: false }];
        };
        let lost = a.detached || a.refused;
        let gone = a.detached.then(|| DeviceView { id: hex::encode(me), name: a.name.clone(), main: false, this: true, online: true, last_seen: None, pending: false, detached: true });
        a.list
            .devices
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let d = a.other(&c.node_id);
                DeviceView {
                    id: hex::encode(c.node_id),
                    name: if c.node_id == me { a.name.clone() } else { d.map(|d| d.name.clone()).unwrap_or_default() },
                    main: i == 0,
                    this: c.node_id == me,
                    online: c.node_id == me || self.online_nodes.contains(&c.node_id),
                    last_seen: d.map(|d| d.last_seen).filter(|t| *t > 0),
                    pending: d.is_some_and(|d| !d.joined) && self.is_main(),
                    detached: lost && c.node_id == me,
                }
            })
            .chain(gone)
            .collect()
    }
}

/// Nom d'un appareil, tel qu'on l'affiche.
pub fn clean_name(n: &str) -> String {
    let n: String = n.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if n.is_empty() || !crate::ids::clean_text(&n) { "Appareil".into() } else { n }
}

fn ops_of(p: &AppPayload) -> Vec<Signed> {
    match p {
        AppPayload::DmOps { ops, .. } => ops.iter().map(|b| Signed { body: b.clone(), sig: Vec::new() }).collect(),
        AppPayload::Ops { ops, .. } => ops.clone(),
        _ => Vec::new(),
    }
}

/// Messages dont ce contenu porte le texte.
fn payload_refs(payload: &[u8]) -> Vec<String> {
    let Ok(p) = decode::<AppPayload>(payload) else { return Vec::new() };
    let (AppPayload::DmOps { scope, .. } | AppPayload::Ops { scope, .. }) = &p else { return Vec::new() };
    ops_of(&p).iter().filter_map(|s| decode_msg_op(scope, &s.body).ok()).flat_map(|o| text_refs(&o)).collect()
}
