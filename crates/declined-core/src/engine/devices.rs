//! Les appareils de mes correspondants.
//!
//! Une personne a un appareil **principal** (celui de sa carte, celui des mots de vérification) et
//! jusqu'à quatre autres. Ce qui les autorise : une liste signée par sa clé racine, que j'**épingle** la
//! première fois que son appareil principal me la montre lui-même. Posséder sa clé d'identité ne suffit
//! donc pas pour me faire accepter un appareil de plus.
//!
//! **Adresses.** `« personne »` désigne tous ses appareils ; `« personne#appareil »`, un seul. Les files
//! d'envoi, les attentes et les dépôts sont tenus par appareil, sous une clé (`queue_key`) qui vaut
//! `« personne »` pour le principal : rien ne change pour qui n'en a qu'un.

use std::collections::BTreeSet;

use declined_crypto::{DeviceList, HybridSignature, PrekeyBundle, RootPublic};
use declined_proto::account::{AccountExtra, DeviceCard, DeviceHello};
use declined_proto::extra::CardExtra;
use declined_proto::wire::*;
use declined_proto::decode;
use serde::{Deserialize, Serialize};

use super::social::LATER;
use super::state::*;
use crate::model::*;
use crate::net::NodeId;

pub(crate) const DEVICE_CONTEXT: &str = "declined/device/1";

/// Ce qu'on garde d'un appareil ajouté par une personne.
#[derive(Clone, Serialize, Deserialize)]
pub struct DeviceRec {
    pub node: NodeId,
    /// Absent tant qu'il ne s'est pas présenté : on ne peut pas encore chiffrer pour lui.
    pub hello: Option<DeviceHello>,
    pub official: bool,
    pub mailbox: Option<MailboxAddress>,
    /// Dernier numéro reçu de lui pour sa boîte aux lettres : elle est à lui, pas à la personne.
    pub seen_mailbox: u64,
    /// Révision de MA carte que cet appareil a reçue.
    pub sent_rev: u64,
    /// Secret de dépôt donné à CET appareil. Jamais le même que celui d'un autre : il prouve d'où vient
    /// un dépôt.
    pub my_token: Option<[u8; 32]>,
}

/// Racine épinglée, et dernière liste acceptée.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Pin {
    pub root: Vec<u8>,
    pub list: Vec<u8>,
    pub version: u64,
}

/// Rangé à côté du contact (enregistrement `peer`) : le format des contacts d'avant ne bouge pas.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PeerRec {
    pub pin: Option<Pin>,
    pub devices: Vec<DeviceRec>,
    /// Version de MA liste que cette personne a acceptée.
    pub knows: u64,
    /// La carte que j'ai m'est venue par quelqu'un d'autre, pas de son appareil principal.
    pub relayed: bool,
}

impl PeerRec {
    pub fn device(&self, node: &NodeId) -> Option<&DeviceRec> {
        self.devices.iter().find(|d| d.node == *node)
    }
    pub fn device_mut(&mut self, node: &NodeId) -> Option<&mut DeviceRec> {
        self.devices.iter_mut().find(|d| d.node == *node)
    }
    fn is_blank(&self) -> bool {
        self.pin.is_none() && self.knows == 0 && !self.relayed
    }
}

/// Ce qu'un appareil dit de la personne en ce moment.
#[derive(Clone)]
pub struct Shown {
    pub status: Status,
    pub custom: Option<CustomStatus>,
    pub recording: bool,
    pub ghost: bool,
}

/// Où envoyer : un appareil précis, et comment le joindre.
pub struct Dest {
    pub uid: Uid,
    pub node: NodeId,
    pub bundle: Vec<u8>,
    pub relays: Vec<String>,
    pub direct: Vec<String>,
    pub mailbox: Option<MailboxAddress>,
}

pub fn device_addr(uid: &str, node: &NodeId) -> String {
    format!("{uid}#{}", hex::encode(node))
}

pub fn uid_of(addr: &str) -> &str {
    addr.split_once('#').map_or(addr, |a| a.0)
}

pub fn node_of(addr: &str) -> Option<NodeId> {
    hex::decode(addr.split_once('#')?.1).ok()?.try_into().ok()
}

/// Ce qu'une carte dit du compte, à la suite du style.
pub fn account_of(card: &Signed) -> Option<AccountExtra> {
    declined_proto::extra::after::<(Card, CardExtra), AccountExtra>(&card.body)
}

/// Vérifie la carte d'un appareil ajouté : signée par l'identité, pour cet appareil-là, dans les bornes.
pub fn check_device_card(hello: &DeviceHello, identity: &declined_crypto::IdentityPublic, cert: &declined_crypto::DeviceCert) -> Res<DeviceCard> {
    let card: DeviceCard = decode(&hello.card.body)?;
    if card.relays.len() > 3 || card.direct.len() > 4 || card.relays.iter().chain(&card.direct).any(|r| r.len() > 400) {
        return Err("trop d'adresses".into());
    }
    let bundle = PrekeyBundle::from_bytes(&card.bundle)?;
    if bundle.cert != *cert || bundle.identity != *identity {
        return Err("carte d'un autre appareil".into());
    }
    identity.verify_with_context(DEVICE_CONTEXT, &hello.card.body, &HybridSignature::from_bytes(&hello.card.sig)?)?;
    bundle.verify()?;
    Ok(card)
}

impl Contact {
    pub fn has_device(&self, node: &NodeId) -> bool {
        self.node == *node || self.peer.device(node).is_some()
    }

    /// Son appareil principal est relié, ou ne l'est plus.
    pub fn set_online(&mut self, on: bool) {
        if on {
            self.up.insert(self.node);
        } else {
            self.up.clear();
        }
        self.online = on;
    }

    /// Tous ses appareils, le principal d'abord.
    pub fn nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::once(self.node).chain(self.peer.devices.iter().map(|d| d.node))
    }

    /// Ce qu'on affiche quand plusieurs appareils sont là : « ne pas déranger » est un choix, il l'emporte ;
    /// « inactif » ne vaut que si aucun n'est actif.
    pub fn merge_presence(&mut self) {
        let rank = |s: Status| match s {
            Status::Dnd => 0,
            Status::Online => 1,
            Status::Idle => 2,
            Status::Invisible => 3,
            Status::Offline => 4,
        };
        let here = &self.up;
        self.shown.retain(|n, _| here.contains(n));
        self.online = !self.up.is_empty();
        let best = self.shown.values().min_by_key(|s| rank(s.status)).cloned();
        self.recording = self.shown.values().any(|s| s.recording);
        self.ghost = self.shown.values().any(|s| s.ghost);
        self.status = best.as_ref().map_or(Status::Offline, |b| b.status);
        self.custom = best.and_then(|b| b.custom);
    }
}

impl State {
    pub fn save_peer(&self, uid: &str) {
        let Some(c) = self.contacts.get(uid).filter(|c| !c.transient) else { return };
        let r = if c.peer.is_blank() { self.store.delete_record("peer", uid) } else { self.store.put_record("peer", uid, &c.peer) };
        if let Err(e) = r {
            tracing::error!("appareils d'un contact : {e}");
        }
    }

    // ------------------------------------------------------------ adresses

    /// Appareil principal d'une personne (zéros si je ne la connais pas).
    pub fn main_of(&self, uid: &str) -> NodeId {
        self.contacts.get(uid).map_or([0; 32], |c| c.node)
    }

    /// File d'envoi d'un appareil.
    pub fn queue_key(&self, uid: &str, node: &NodeId) -> String {
        if self.contacts.get(uid).is_some_and(|c| c.node == *node) { uid.into() } else { device_addr(uid, node) }
    }

    /// Files où déposer ce qui est destiné à `addr`. Un appareil qui ne s'est jamais présenté n'en a pas.
    pub fn queues(&self, addr: &str) -> Vec<String> {
        let uid = uid_of(addr);
        if let Some(n) = node_of(addr) {
            return if self.dest(addr).is_some() { vec![self.queue_key(uid, &n)] } else { Vec::new() };
        }
        let Some(c) = self.contacts.get(uid) else { return Vec::new() };
        std::iter::once(uid.to_string()).chain(c.peer.devices.iter().filter(|d| d.hello.is_some() && d.official).map(|d| device_addr(uid, &d.node))).collect()
    }

    /// `key` : une file, ou l'adresse d'un appareil.
    pub fn dest(&self, key: &str) -> Option<Dest> {
        let uid = uid_of(key);
        if uid == self.me {
            return self.own_dest(&node_of(key)?);
        }
        let c = self.contacts.get(uid)?;
        match node_of(key).filter(|n| *n != c.node) {
            None => Some(Dest { uid: uid.into(), node: c.node, bundle: c.card.bundle.clone(), relays: c.card.relays.clone(), direct: c.card.direct.clone(), mailbox: c.rec.mailbox.clone() }),
            Some(n) => {
                let d = c.peer.device(&n)?;
                let card: DeviceCard = decode(&d.hello.as_ref()?.card.body).ok()?;
                Some(Dest { uid: uid.into(), node: n, bundle: card.bundle, relays: card.relays, direct: card.direct, mailbox: d.mailbox.clone() })
            }
        }
    }

    /// Cet appareil est-il relié en ce moment ?
    pub fn is_up(&self, key: &str) -> bool {
        self.dest(key).is_some_and(|d| if d.uid == self.me { self.online_nodes.contains(&d.node) } else { self.contacts.get(&d.uid).is_some_and(|c| c.up.contains(&d.node)) })
    }

    // ------------------------------------------------------------ racine et liste

    /// Traite ce que la carte signée d'une personne dit de son compte. `via` : l'appareil qui l'a
    /// présentée lui-même. À n'appeler qu'après avoir vérifié la signature de la carte.
    ///
    /// Une première racine n'est crue que de l'appareil principal en personne : quelqu'un qui n'a que la
    /// clé d'identité peut fabriquer une carte, pas se connecter avec la clé réseau de cet appareil.
    pub(super) fn pin_account(&mut self, uid: &str, a: &AccountExtra, via: Option<NodeId>) -> Res<()> {
        let Some(c) = self.contacts.get(uid) else { return Ok(()) };
        if c.peer.pin.is_some() || c.rec.key_changed || via != Some(c.node) {
            return Ok(());
        }
        let main = PrekeyBundle::from_bytes(&c.card.bundle)?.cert;
        let list = DeviceList::from_bytes(&a.list)?;
        if list.devices.first() != Some(&main) {
            return Err("liste d'un autre appareil principal".into());
        }
        self.take_list(uid, a, list)
    }

    /// Accepte une liste plus récente, signée par la racine déjà épinglée. Peu importe qui la transmet.
    pub(super) fn update_account(&mut self, uid: &str, a: &AccountExtra, via: Option<NodeId>) -> Res<()> {
        let Some(c) = self.contacts.get(uid) else { return Ok(()) };
        let list = DeviceList::from_bytes(&a.list)?;
        if via == Some(c.node) && c.peer.pin.as_ref().is_some_and(|p| p.root == a.root && list.version < p.version) {
            // Restauré avec une horloge en retard : il signe des listes que je ne peux plus croire. Il le saura.
            self.tell_list_seen(uid);
            return Ok(());
        }
        if c.peer.pin.as_ref().is_none_or(|p| p.root != a.root || list.version <= p.version) {
            return Ok(());
        }
        if list.devices.first().is_none_or(|d| d.node_id != c.node) {
            return Err("liste d'un autre appareil principal".into());
        }
        self.take_list(uid, a, list)
    }

    fn take_list(&mut self, uid: &str, a: &AccountExtra, list: DeviceList) -> Res<()> {
        let c = self.contacts.get(uid).ok_or(Fail::from("personne inconnue"))?;
        list.verify(&RootPublic::from_bytes(&a.root)?, &c.identity)?;
        // Un appareil n'appartient qu'à une personne.
        if list.devices.iter().any(|d| self.by_node.get(&d.node_id).is_some_and(|u| u != uid)) {
            return Err("appareil déjà connu sous une autre identité".into());
        }
        let wanted: BTreeSet<NodeId> = list.devices[1..].iter().map(|d| d.node_id).collect();
        let had: BTreeSet<NodeId> = c.peer.devices.iter().map(|d| d.node).collect();
        for n in had.difference(&wanted) {
            self.drop_device(uid, n);
        }
        // Un même appareil réseau avec d'autres clés n'est plus le même appareil.
        let changed: Vec<NodeId> = {
            let c = &self.contacts[uid];
            let cert = |d: &DeviceRec| d.hello.as_ref().and_then(|h| decode::<DeviceCard>(&h.card.body).ok()).and_then(|x| PrekeyBundle::from_bytes(&x.bundle).ok()).map(|b| b.cert);
            c.peer.devices.iter().filter(|d| cert(d).is_some_and(|k| list.devices.iter().all(|l| *l != k))).map(|d| d.node).collect()
        };
        for n in &changed {
            self.drop_device(uid, n);
        }
        let new = wanted.difference(&had).count();
        for n in &wanted {
            self.by_node.insert(*n, uid.into());
        }
        let c = self.contacts.get_mut(uid).expect("présent");
        for n in wanted {
            if c.peer.device(&n).is_none() {
                c.peer.devices.push(DeviceRec { node: n, hello: None, official: true, mailbox: None, seen_mailbox: 0, sent_rev: 0, my_token: None });
            }
        }
        c.peer.pin = Some(Pin { root: a.root.clone(), list: a.list.clone(), version: list.version });
        let friend = c.rec.rel == Relationship::Friend;
        self.save_peer(uid);
        self.tell_list_seen(uid);
        // Une fois par rafale : une personne qui en change sans cesse ne remplit pas mon écran.
        if new > 0 && friend && !self.is_hidden(&dm_id(&self.me, uid)) && self.may_ask(uid, "appareils") {
            let name = self.name_of(uid);
            self.toast("info", format!("{name} utilise un nouvel appareil."));
        }
        self.contact_changed(uid);
        Ok(())
    }

    /// Dit à son appareil principal que j'accepte sa liste : ses autres appareils peuvent m'écrire.
    pub(super) fn tell_list_seen(&mut self, uid: &str) {
        let Some(c) = self.contacts.get(uid) else { return };
        let (Some(v), main) = (c.peer.pin.as_ref().map(|p| p.version), c.node) else { return };
        self.enqueue(&device_addr(uid, &main), &AppPayload::ListSeen(v), true, None);
    }

    /// Après la comparaison des mots, la racine que SON appareil principal m'a montrée remplace l'ancienne.
    /// Une carte arrivée par quelqu'un d'autre ne suffit pas : les mots ne portent pas sur la racine.
    pub fn repin(&mut self, uid: &str) {
        let Some(c) = self.contacts.get(uid) else { return };
        if c.peer.relayed {
            return;
        }
        let (now, old, node) = (account_of(&c.rec.card), c.peer.pin.clone(), c.node);
        if now.as_ref().map(|a| &a.root) == old.as_ref().map(|p| &p.root) {
            return;
        }
        let gone: Vec<NodeId> = c.peer.devices.iter().map(|d| d.node).collect();
        for n in &gone {
            self.drop_device(uid, n);
        }
        if let Some(c) = self.contacts.get_mut(uid) {
            c.peer.pin = None;
        }
        self.save_peer(uid);
        if let Some(Err(e)) = now.map(|a| self.pin_account(uid, &a, Some(node))) {
            tracing::warn!("appareils refusés : {e}");
        }
    }

    /// Un appareil ne fait plus partie du compte de cette personne : plus rien n'est chiffré pour lui.
    pub fn drop_device(&mut self, uid: &str, node: &NodeId) {
        self.purge_outbox(&device_addr(uid, node));
        self.by_node.remove(node);
        self.sessions.remove(node);
        let _ = self.store.delete_record("session", &hex::encode(node));
        if let Some(c) = self.contacts.get_mut(uid) {
            c.peer.devices.retain(|d| d.node != *node);
            c.up.remove(node);
            c.merge_presence();
        }
        self.voice_device_gone(uid, node);
        self.hang_up.push(*node);
        self.tokens_dirty = true;
        self.save_peer(uid);
        self.wake.notify_one();
    }

    // ------------------------------------------------------------ arrivées

    /// Un appareil ajouté se présente.
    pub fn on_device(&mut self, from: &str, via: NodeId, hello: DeviceHello) -> Res<()> {
        let c = self.contacts.get(from).ok_or(Fail::from("inconnu"))?;
        // Pas (encore) dans la liste que je connais : il réessaiera quand l'appareil principal me l'aura dit.
        let (Some(d), Some(pin)) = (c.peer.device(&via), &c.peer.pin) else { return Err(LATER.into()) };
        let list = DeviceList::from_bytes(&pin.list)?;
        let cert = list.devices.iter().find(|x| x.node_id == via).ok_or(Fail::from(LATER))?;
        let card = check_device_card(&hello, &c.identity, cert)?;
        let first = d.hello.is_none();
        if d.hello.as_ref().and_then(|h| decode::<DeviceCard>(&h.card.body).ok()).is_some_and(|o| card.revision < o.revision) {
            return Ok(());
        }
        let official = super::check_build(&hello.build);
        if let Some(d) = self.contacts.get_mut(from).and_then(|c| c.peer.device_mut(&via)) {
            (d.hello, d.official) = (Some(hello), official);
        }
        self.save_peer(from);
        self.contact_changed(from);
        if first && self.online_nodes.contains(&via) {
            self.on_connected(from, via);
        }
        Ok(())
    }

    /// Cette personne a accepté ma liste : mes autres appareils peuvent lui parler sans passer par ici.
    pub fn on_list_seen(&mut self, from: &str, version: u64) {
        let Some(a) = &self.account else { return };
        let max = a.list.version;
        // Seulement les numéros qui veulent dire quelque chose (ma liste, ou celle où un de mes appareils est
        // apparu) : sinon chaque nombre inventé me ferait récrire cette personne à tous mes appareils.
        let knows = if version >= max { max } else { a.others.iter().map(|d| d.since).filter(|s| *s <= version).max().unwrap_or(0) };
        // On a déjà vu une liste de moi plus récente que la mienne : je repars au-dessus d'elle. Seulement
        // d'une personne que je garde, et borné : sinon n'importe qui épuiserait les numéros.
        if version > max {
            let kept = self.contacts.get(from).is_some_and(|c| !c.transient && c.rec.sent_rev > 0);
            if kept && version < now_ms() as u64 + super::own::MAX_AHEAD && self.is_main() {
                if let Err(e) = self.outrun_list(version) {
                    tracing::error!("liste des appareils : {e}");
                }
            }
            return;
        }
        let Some(c) = self.contacts.get_mut(from).filter(|c| c.peer.knows < knows) else { return };
        c.peer.knows = knows;
        self.save_peer(from);
        self.contact_changed(from);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let a = device_addr("ab", &[7; 32]);
        assert_eq!((uid_of(&a), node_of(&a)), ("ab", Some([7; 32])));
        assert_eq!((uid_of("ab"), node_of("ab")), ("ab", None));
        assert_eq!(node_of("ab#xyz"), None);
    }
}
