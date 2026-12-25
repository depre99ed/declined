//! Ajouter un appareil : du QR code au compte recopié.
//!
//! 1. L'appareil principal ouvre un point réseau **éphémère** et montre un QR code, deux minutes, une fois.
//! 2. Le nouvel appareil le lit, s'y connecte et ouvre un canal chiffré lié au code (`declined_crypto::link`).
//! 3. Les deux écrans montrent trois mots. Rien ne part avant que la personne ait confirmé sur le principal :
//!    photographier le code ne suffit pas.
//! 4. Le nouvel appareil envoie ses clés PUBLIQUES ; le principal les certifie, signe la nouvelle liste, et
//!    envoie la clé d'identité et l'état du compte. Jamais la clé racine, un mot de passe, une session, un
//!    jeton de boîte aux lettres ni une identité séparée.
//! 5. Le nouvel appareil enregistre tout d'un bloc, puis le dit. Alors seulement les amis sont prévenus.
//!    Coupure avant ce mot : le principal signe une liste sans lui, et il n'en reste rien.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use declined_crypto::{CertRequest, DeviceCert, DeviceKeyPair, DeviceList, IdentityKeyPair, Link, LinkCode, LinkHost, PrekeyBundle, Secret};
use declined_proto::account::DeviceHello;
use declined_proto::extra::CardExtra;
use declined_proto::wire::*;
use declined_proto::{decode, encode, ALPN_FILE};
use iroh::endpoint::{RecvStream, SendStream};
use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, Notify};

use super::devices::PeerRec;
use super::files::FileRec;
use super::own::{clean_name, OwnDevice};
use super::privacy::Backup;
use super::state::*;
use super::Engine;
use crate::channel_log::{MsgOp, MsgOpKind};
use crate::model::*;
use crate::net::{self, Inbound, Net, NetOptions, NodeId, RelayDesc};

/// Durée de vie du QR code, puis temps laissé pour comparer les mots.
const CODE_LIFE: u64 = 120;
const CONFIRM: Duration = Duration::from_secs(180);
/// Une étape qui ne vient pas : la liaison est tombée.
const STEP: Duration = Duration::from_secs(60);
const PART: usize = 1 << 20;
const MAX_PACKAGE: u64 = 1 << 30;
const MAX_FRAME: usize = PART + (64 << 10);
/// Messages recopiés : ceux des trente derniers jours.
pub const HISTORY_MS: i64 = 30 * 86_400_000;
/// À changer si le format du colis change.
const FORMAT: u32 = 1;

pub const REFUSED: &str = "L'ajout a été refusé sur ton appareil principal.";
const USED: &str = "Ce code a expiré ou a déjà servi. Si ce n'est pas toi, quelqu'un a pu le voir : refuse sur ton appareil principal, puis recommence avec un nouveau code.";
const CUT: &str = "La liaison entre les deux appareils s'est coupée. Rien n'a été ajouté : recommence.";
const LATE_CUT: &str = "La liaison s'est coupée à la toute fin. L'autre appareil est déjà retiré de ton compte ; s'il a eu le temps de l'enregistrer, il l'effacera dès sa prochaine connexion. Tu peux recommencer.";
const VERSIONS: &str = "Les deux appareils n'ont pas la même version de Declined. Mets-les à jour, puis recommence.";

#[derive(Serialize, Deserialize)]
struct Hello {
    format: u32,
    name: String,
}

/// Messages du canal chiffré.
#[derive(Serialize, Deserialize)]
enum Step {
    /// Le code est bon : compare les mots.
    Compare,
    Refused,
    /// Confirmé : voici l'empreinte du compte, envoie tes clés publiques.
    Accepted { account: [u8; 32] },
    Keys(Box<CertRequest>),
    /// Ton certificat, et la taille du colis qui suit.
    Granted { cert: Box<DeviceCert>, size: u64, hash: [u8; 32] },
    Part(Vec<u8>),
    /// Tout est enregistré.
    Saved,
    Welcome,
}

/// Le compte, tel qu'un nouvel appareil le reçoit.
#[derive(Serialize, Deserialize)]
pub struct Package {
    format: u32,
    pub backup: Backup,
    pub extra: CardExtra,
    pub status: (Status, Option<CustomStatus>),
    pub root_public: Vec<u8>,
    pub list: Vec<u8>,
    pub since: u64,
    pub floor: i64,
    /// La carte du compte, signée par l'appareil principal.
    pub card: Signed,
    /// Mes autres appareils : nœud, carte, nom, première version de la liste.
    pub others: Vec<(NodeId, Option<DeviceHello>, String, u64)>,
    pub peers: Vec<(Uid, PeerRec)>,
    pub regs: Vec<(String, (u64, [u8; 16]))>,
    pub leases: Vec<(Uid, declined_crypto::LeaseGrant)>,
    pub files: Vec<(String, FileRec)>,
    pub mutes: Vec<(String, i64)>,
    /// Lectures uniques déjà ouvertes : aucun contenu, juste de quoi refuser une seconde lecture.
    pub opened: Vec<(String, OnceRec)>,
    pub cues: Vec<(String, String, Vec<u8>)>,
    pub sounds: Vec<(String, super::sounds::MySound)>,
    pub stickers: Vec<(String, super::stickers::MySticker)>,
}

/// Ce qu'il faut pour ouvrir le coffre d'un nouvel appareil.
pub struct Joined {
    pub package: Package,
    pub device: DeviceKeyPair,
    pub node_secret: [u8; 32],
    pub name: String,
}

/// Ajout en cours sur l'appareil principal.
pub(crate) struct Linking {
    pub state: LinkState,
    decide: Option<oneshot::Sender<bool>>,
    stop: Arc<Notify>,
}

fn e(x: impl std::fmt::Display) -> Fail {
    tracing::debug!("ajout d'un appareil : {x}");
    Fail(CUT.into())
}

fn state(phase: &str) -> LinkState {
    LinkState { phase: phase.into(), name: String::new(), words: Vec::new(), progress: 0.0, error: None }
}

fn words(l: &Link) -> Vec<String> {
    l.words().iter().map(|w| w.to_string()).collect()
}

/// Canal ouvert : un message chiffré par trame.
struct Pipe {
    link: Link,
    send: SendStream,
    recv: RecvStream,
}

impl Pipe {
    async fn say(&mut self, s: &Step) -> Res<()> {
        let b = self.link.seal(&encode(s)?)?;
        tokio::time::timeout(STEP, net::write_frame(&mut self.send, &b)).await.map_err(e)?.map_err(e)
    }

    async fn hear(&mut self, wait: Duration) -> Res<Step> {
        let b = tokio::time::timeout(wait, net::read_frame(&mut self.recv, MAX_FRAME)).await.map_err(e)?.map_err(e)?;
        decode(&self.link.open(&b)?).map_err(|_| VERSIONS.into())
    }
}

// ---------------------------------------------------------------- appareil principal

impl Engine {
    /// Prépare un QR code. Le mot de passe a déjà été redemandé.
    pub async fn start_link(self: &Arc<Self>) -> Res<LinkCodeView> {
        self.cancel_link().await;
        let opt = {
            let mut st = self.st.lock().await;
            if st.persona || !st.is_main() {
                return Err("Un appareil s'ajoute depuis ton appareil principal.".into());
            }
            if st.account.as_ref().is_some_and(|a| a.list.devices.len() >= declined_crypto::MAX_DEVICES) {
                return Err("Cinq appareils au maximum : retires-en un d'abord.".into());
            }
            st.refresh_hello()?;
            NetOptions { port: 0, ..Self::net_options(&st, &self.tor_proxy) }
        };
        let relays: Vec<String> = opt.relays.iter().map(ToString::to_string).filter(|r| r.len() <= 255).take(1).collect();
        // Une clé réseau qui ne servira qu'à ça : celle de ce PC n'apparaît pas dans le code.
        let secret: [u8; 32] = *Secret::<32>::random().expose();
        let (net, rx) = Net::start(secret, opt).await?;
        for _ in 0..30 {
            if relays.is_empty() || net.relay_connected() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let mut addresses = relays;
        if !net.is_hidden() {
            let mut local: Vec<_> = net.local_addrs().into_iter().filter(|a| a.is_ipv4()).map(|a| format!("direct:{a}")).collect();
            local.sort();
            addresses.extend(local.into_iter().take(3));
        }
        let expires = now_ms() as u64 / 1000 + CODE_LIFE;
        let host = LinkHost::new(&secret, addresses, expires)?;
        let code = host.code().encode()?;
        let view = qr(&code, expires as i64 * 1000)?;
        let (tx, decide) = oneshot::channel();
        let stop = Arc::new(Notify::new());
        *self.linking.lock().unwrap() = Some(Linking { state: state("waiting"), decide: Some(tx), stop: stop.clone() });
        self.show_link();
        let me = self.clone();
        self.spawn(async move {
            let r = tokio::select! {
                r = me.host_link(host, rx, decide) => r,
                _ = stop.notified() => Err("annulé".into()),
            };
            net.shutdown().await;
            // Annulé, ou remplacé par un autre code : ce n'est plus à nous d'écrire l'état.
            if me.linking.lock().unwrap().as_ref().is_none_or(|l| !Arc::ptr_eq(&l.stop, &stop)) {
                return;
            }
            match r {
                Ok(()) => me.link_state(|s| s.phase = "done".into()),
                Err(x) => me.link_state(|s| (s.phase, s.error) = ("failed".into(), Some(x.0.clone()))),
            }
        });
        Ok(view)
    }

    pub fn link_view(&self) -> Option<LinkState> {
        self.linking.lock().unwrap().as_ref().map(|l| l.state.clone())
    }

    fn show_link(&self) {
        let _ = self.events.send(CoreEvent::DeviceLink { link: self.link_view() });
    }

    fn link_state(&self, f: impl FnOnce(&mut LinkState)) {
        if let Some(l) = self.linking.lock().unwrap().as_mut() {
            f(&mut l.state);
        }
        self.show_link();
    }

    /// « Les mots sont les mêmes » (ou non).
    pub fn decide_link(&self, yes: bool) -> Res<()> {
        let tx = self.linking.lock().unwrap().as_mut().filter(|l| l.state.phase == "confirm").and_then(|l| l.decide.take());
        tx.ok_or(Fail::from("Aucun appareil n'attend."))?.send(yes).map_err(|_| Fail::from(CUT))
    }

    pub async fn cancel_link(&self) {
        let old = self.linking.lock().unwrap().take();
        if let Some(l) = old {
            l.stop.notify_one();
            self.show_link();
        }
    }

    /// Attend l'appareil qui a lu le code. Ce qui arrive sans le bon secret est ignoré.
    async fn host_link(self: &Arc<Self>, mut host: LinkHost, mut rx: tokio::sync::mpsc::Receiver<Inbound>, decide: oneshot::Receiver<bool>) -> Res<()> {
        let end = tokio::time::Instant::now() + Duration::from_secs(CODE_LIFE);
        let (mut pipe, name) = loop {
            let ev = tokio::time::timeout_at(end, rx.recv()).await.map_err(|_| Fail::from("Le code a expiré."))?.ok_or(Fail::from(CUT))?;
            let Inbound::Connection { alpn, conn, .. } = ev else { continue };
            if alpn != ALPN_FILE {
                continue;
            }
            match tokio::time::timeout(Duration::from_secs(10), Self::greet_guest(&mut host, &conn)).await {
                Ok(Ok(x)) => break x,
                Ok(Err(x)) => tracing::debug!("code refusé : {x}"),
                Err(_) => {}
            }
            conn.close(1u32.into(), b"");
        };
        // Le code a servi : toute autre personne qui l'a lu trouve porte close, et le voit.
        let guard = tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                if let Inbound::Connection { conn, .. } = ev {
                    conn.close(2u32.into(), b"");
                }
            }
        });
        let w = words(&pipe.link);
        self.link_state(|s| *s = LinkState { name: name.clone(), words: w, ..state("confirm") });
        let r = self.serve_guest(&mut pipe, &name, decide).await;
        let _ = pipe.send.finish();
        let _ = tokio::time::timeout(Duration::from_secs(3), pipe.send.stopped()).await;
        guard.abort();
        r
    }

    async fn greet_guest(host: &mut LinkHost, conn: &iroh::endpoint::Connection) -> Res<(Pipe, String)> {
        let (mut send, mut recv) = conn.accept_bi().await.map_err(e)?;
        net::read_frame(&mut recv, 64).await.map_err(e)?;
        net::write_frame(&mut send, &host.bundle().to_bytes()).await.map_err(e)?;
        let first = net::read_frame(&mut recv, 64 << 10).await.map_err(e)?;
        let (link, hello) = host.accept(&first, now_ms() as u64 / 1000)?;
        let h: Hello = decode(&hello)?;
        let mut pipe = Pipe { link, send, recv };
        if h.format != FORMAT {
            return Err(VERSIONS.into());
        }
        pipe.say(&Step::Compare).await?;
        Ok((pipe, clean_name(&h.name)))
    }

    async fn serve_guest(self: &Arc<Self>, pipe: &mut Pipe, name: &str, decide: oneshot::Receiver<bool>) -> Res<()> {
        let yes = tokio::select! {
            y = tokio::time::timeout(CONFIRM, decide) => y.is_ok_and(|y| y.unwrap_or(false)),
            // L'autre n'a rien à dire avant ma réponse : s'il parle ou s'en va, c'est fini.
            _ = pipe.recv.received_reset() => return Err(CUT.into()),
        };
        if !yes {
            let _ = pipe.say(&Step::Refused).await;
            return Err("Ajout refusé. Rien n'a été envoyé.".into());
        }
        let account = self.st.lock().await.fingerprint().0;
        pipe.say(&Step::Accepted { account }).await?;
        let Step::Keys(req) = pipe.hear(STEP).await? else { return Err(CUT.into()) };
        self.link_state(|s| s.phase = "sending".into());
        let node = req.node_id;
        let r = self.hand_over(pipe, name, &req).await;
        let mut st = self.st.lock().await;
        match r {
            // Il a tout : maintenant seulement, les amis apprennent la nouvelle liste.
            Ok(()) => st.announce_devices(),
            // Il a peut-être tout enregistré, et seul son dernier mot s'est perdu : s'il se présente un jour, il
            // recevra l'ordre de s'effacer.
            Err(x) => {
                let _ = st.remove_device(&node, true);
                Err(x)
            }
        }
    }

    async fn hand_over(self: &Arc<Self>, pipe: &mut Pipe, name: &str, req: &CertRequest) -> Res<()> {
        let (cert, bytes) = {
            let mut st = self.st.lock().await;
            let cert = st.identity.certify(req)?;
            st.add_device(cert.clone(), name)?;
            let p = st.package_for(&req.node_id)?;
            (cert, encode(&p)?)
        };
        let (size, hash) = (bytes.len() as u64, *blake3::hash(&bytes).as_bytes());
        if size > MAX_PACKAGE {
            return Err("Ton compte est trop gros pour être recopié d'un coup. Efface d'anciennes images, puis recommence.".into());
        }
        pipe.say(&Step::Granted { cert: Box::new(cert), size, hash }).await?;
        for (i, part) in bytes.chunks(PART).enumerate() {
            pipe.say(&Step::Part(part.to_vec())).await?;
            let p = ((i + 1) * PART) as f32 / size.max(1) as f32;
            self.link_state(|s| s.progress = p.min(1.0));
        }
        // Il crée son coffre (un calcul volontairement lent), puis confirme.
        let Ok(Step::Saved) = pipe.hear(Duration::from_secs(180)).await else { return Err(LATE_CUT.into()) };
        let _ = pipe.say(&Step::Welcome).await;
        Ok(())
    }
}

/// Le QR code, dessiné ici : aucune bibliothèque de l'interface, aucun réseau.
fn qr(code: &str, expires_at: i64) -> Res<LinkCodeView> {
    let q = qrcodegen::QrCode::encode_text(code, qrcodegen::QrCodeEcc::Low).map_err(|_| Fail::from("Ce code est trop long pour un QR code."))?;
    let n = q.size();
    let modules = (0..n).flat_map(|y| (0..n).map(move |x| (x, y))).map(|(x, y)| if q.get_module(x, y) { '1' } else { '0' }).collect();
    Ok(LinkCodeView { code: code.into(), size: n as u32, modules, expires_at })
}

impl State {
    /// Le compte pour cet appareil, qui vient d'entrer dans la liste.
    fn package_for(&mut self, node: &NodeId) -> Res<Package> {
        self.scan_regs();
        let floor = (now_ms() - HISTORY_MS).max(0);
        let mut b = self.export([0; 32], true)?;
        b.relays.clear();
        b.card_rev = 0;
        let here = |id: &String| self.spaces.contains_key(id) || self.dms.contains_key(id);
        // Rien ne laisse deviner une identité séparée.
        b.hidden.retain(&here);
        b.folders.iter_mut().for_each(|f| f.server_ids.retain(&here));
        b.folders.retain(|f| !f.server_ids.is_empty());
        for (_, c) in &mut b.contacts {
            // Les jetons disent d'où vient un dépôt : ceux de cet appareil ne servent pas à un autre.
            (c.mailbox, c.my_token, c.sent_rev, c.invite) = (None, None, 0, None);
        }
        let mut files = Vec::new();
        let mut seen = BTreeSet::new();
        let mut dropped = Vec::new();
        b.messages.retain(|(chan, id, op, ..)| {
            let Some(m) = decode::<StoredOp>(op).ok().and_then(|o| decode::<MsgOp>(&o.body).ok()) else { return false };
            if m.at < floor {
                dropped.push((chan.clone(), id.clone(), m.at, matches!(m.kind, MsgOpKind::Post { .. })));
                return false;
            }
            if let MsgOpKind::Post { attachments, .. } = &m.kind {
                files.extend(attachments.iter().map(|a| a.id.clone()).filter(|a| seen.insert(a.clone())));
            }
            true
        });
        for (chan, id, at, post) in dropped {
            if let Some((_, r)) = b.chans.iter_mut().find(|(c, _)| *c == chan) {
                r.toggle(&id, at, false);
                r.messages = r.messages.saturating_sub(post as u32);
            }
        }
        let files = files
            .into_iter()
            .filter_map(|id| {
                let r = self.file(&id)?;
                Some((id, FileRec { path: None, blank: Vec::new(), hashes: Vec::new(), have: 0, mailbox: None, ..r }))
            })
            .collect();
        let settings: Settings = serde_json::from_str(&b.settings).unwrap_or_default();
        b.settings = serde_json::to_string(&for_new_device(settings))?;
        let me = *self.device.node_id();
        let peers = self
            .contacts
            .iter()
            .filter(|(_, c)| !c.transient)
            .map(|(u, c)| {
                let mut p = c.peer.clone();
                for d in &mut p.devices {
                    (d.mailbox, d.my_token, d.sent_rev, d.seen_mailbox) = (None, None, 0, 0);
                }
                (u.clone(), p)
            })
            .collect();
        let mut told = std::collections::BTreeMap::new();
        for u in self.contacts.keys() {
            told.extend(self.told_of(u).map(|h| (u.clone(), h)));
        }
        let (cues, sounds, stickers) = (self.cues()?, self.my_sounds()?, self.my_stickers()?);
        let a = self.account.as_mut().ok_or(Fail::from("compte"))?;
        let since = a.other(node).map(|d| d.since).ok_or(Fail::from("appareil inconnu"))?;
        let others = std::iter::once((me, a.hello.clone(), a.name.clone(), 0)).chain(a.others.iter().filter(|d| d.node != *node).map(|d| (d.node, d.hello.clone(), d.name.clone(), d.since))).collect();
        if let Some(d) = a.other_mut(node) {
            (d.floor, d.told) = (floor, told);
        }
        let (root_public, list, regs) = (a.root_public.clone(), a.list.to_bytes(), a.regs.iter().map(|(k, r)| (k.clone(), *r)).collect());
        self.save_own(node);
        Ok(Package {
            format: FORMAT,
            backup: b,
            extra: self.my_extra.clone(),
            status: (self.status, self.custom.clone()),
            root_public,
            list,
            since,
            floor,
            card: self.my_card.clone(),
            others,
            peers,
            regs,
            leases: self.my_leases.iter().map(|(u, g)| (u.clone(), g.clone())).collect(),
            files,
            opened: self.once.iter().filter(|(_, r)| r.opened_at.is_some()).map(|(i, r)| (i.clone(), OnceRec { files: Vec::new(), readers: Default::default(), ..r.clone() })).collect(),
            mutes: self.mute_until.iter().map(|(i, t)| (i.clone(), *t)).collect(),
            cues,
            sounds,
            stickers,
        })
    }
}

/// Réglages de départ d'un nouvel appareil : les mêmes choix de confidentialité, sans ce qui dépend du
/// matériel ou de Windows.
fn for_new_device(s: Settings) -> Settings {
    let d = Settings::default();
    Settings {
        relays: Vec::new(),
        input_device_id: None,
        output_device_id: None,
        video_device_id: None,
        mic_share_device_id: None,
        udp_port: 0,
        autostart: false,
        call_volumes: d.call_volumes,
        push_to_talk: false,
        push_to_talk_key: String::new(),
        overlay_enabled: d.overlay_enabled,
        // Chaque appareil a sa propre boîte et sa propre connexion : on le lui propose, il ne l'hérite pas.
        community_relay: false,
        open_port: false,
        setup_done: true,
        ..s
    }
}

impl Package {
    /// Dernier contrôle avant d'écrire quoi que ce soit : le compte, la liste et la carte se tiennent.
    fn check(&self, account: &[u8; 32], device: &DeviceKeyPair) -> Res<()> {
        let id = IdentityKeyPair::from_secret_bytes(&self.backup.identity)?.public();
        if self.format != FORMAT {
            return Err(VERSIONS.into());
        }
        let list = DeviceList::from_bytes(&self.list)?;
        list.verify(&declined_crypto::RootPublic::from_bytes(&self.root_public)?, &id)?;
        let card: Card = decode(&self.card.body)?;
        let main = PrekeyBundle::from_bytes(&card.bundle)?.cert;
        let ok = id.fingerprint().0 == *account && list.devices.first() == Some(&main) && list.devices[1..].contains(device.cert()) && self.others.iter().all(|o| list.contains(&o.0));
        if ok { Ok(()) } else { Err("Ce compte est incomplet. Rien n'a été enregistré.".into()) }
    }

    /// Écrit le compte dans un coffre neuf (tout dans le même bloc).
    pub(super) fn store_extras(&self, s: &crate::store::Store, name: &str) -> crate::store::Result<()> {
        s.put("account", &super::own::AccountRec { root_public: self.root_public.clone(), list: self.list.clone(), since: self.since, name: name.into(), floor: self.floor })?;
        s.put("card", &(0u64, &self.card))?;
        s.put("profile_extra", &self.extra)?;
        s.put("status", &self.status)?;
        for (n, hello, name, since) in &self.others {
            let d = OwnDevice { hello: hello.clone(), joined: true, ..OwnDevice::new(*n, name.clone(), *since) };
            s.put_record("own", &hex::encode(n), &d)?;
        }
        for (u, p) in &self.peers {
            s.put_record("peer", u, p)?;
        }
        for (k, r) in &self.regs {
            s.put_record("reg", k, r)?;
        }
        for (u, g) in &self.leases {
            s.put_record("mylease", u, g)?;
        }
        for (i, f) in &self.files {
            s.put_record("file", i, f)?;
        }
        for (i, t) in &self.mutes {
            s.put_record("mute", i, t)?;
        }
        for (i, r) in &self.opened {
            s.put_record("once", i, r)?;
        }
        for (c, n, b) in &self.cues {
            s.put_record("cue", c, &(n, b))?;
        }
        for (i, x) in &self.sounds {
            s.put_record("mysound", i, x)?;
        }
        for (i, x) in &self.stickers {
            s.put_record("mysticker", i, x)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- nouvel appareil

/// Attend que l'appareil principal sache que tout est enregistré.
pub struct Thanks {
    pipe: Pipe,
    net: Net,
}

impl Thanks {
    pub async fn say(mut self) -> Res<()> {
        self.pipe.say(&Step::Saved).await?;
        let r = self.pipe.hear(STEP).await;
        let _ = self.pipe.send.finish();
        self.net.shutdown().await;
        match r {
            Ok(Step::Welcome) => Ok(()),
            _ => Err(CUT.into()),
        }
    }
}

/// Ce code ne mène à l'appareil principal que par Tor, ou vient d'un compte qui cache son adresse : le nouvel appareil doit
/// alors passer par Tor dès sa première connexion. Il n'a encore aucun réglage : c'est à la coque de le démarrer.
pub fn needs_tor(code: &str) -> bool {
    let Ok(c) = LinkCode::decode(code) else { return false };
    let hidden = !c.addresses.iter().any(|a| a.starts_with("direct:"));
    let mut relays = c.addresses.iter().filter(|a| !a.starts_with("direct:")).filter_map(|a| RelayDesc::parse(a)).peekable();
    relays.peek().is_some() && relays.all(|d| d.tor_only() || hidden && d.onion.is_some())
}

/// Lit le code et demande à rejoindre le compte. Rend de quoi créer le coffre, rien n'est écrit ici.
/// `tell` reçoit l'avancement.
pub async fn join(code: &str, name: &str, tor_proxy: Option<String>, tell: impl Fn(LinkState)) -> Res<(Joined, Thanks)> {
    let c = LinkCode::decode(code).map_err(|_| Fail::from("Ce n'est pas un code d'ajout d'appareil, ou il est incomplet."))?;
    tell(state("waiting"));
    let direct: Vec<String> = c.addresses.iter().filter_map(|a| a.strip_prefix("direct:")).map(String::from).collect();
    let relays: Vec<String> = c.addresses.iter().filter(|a| !a.starts_with("direct:")).cloned().collect();
    let tor = tor_proxy.is_some();
    if !tor && direct.is_empty() && !relays.is_empty() && relays.iter().all(|r| RelayDesc::parse(r).is_some_and(|d| d.tor_only())) {
        return Err("Ce compte n'est joignable que par Tor : active Tor sur cet appareil, puis recommence.".into());
    }
    let node_secret: [u8; 32] = *Secret::<32>::random().expose();
    // Clé réseau de passage : la vraie n'apparaît que dans le canal chiffré.
    let (net, _rx) = Net::start(*Secret::<32>::random().expose(), NetOptions { tor_proxy, open: tor && !direct.is_empty(), ..Default::default() }).await?;
    let r = async {
        net.add_peer(c.node_id, &relays, &direct).await;
        let begun = tokio::time::Instant::now();
        let conn = loop {
            match net.dial(c.node_id, ALPN_FILE).await {
                // Tor démarre peut-être seulement : on insiste tant que le code peut encore servir.
                Err(_) if tor && begun.elapsed() < Duration::from_secs(CODE_LIFE - 30) => tokio::time::sleep(Duration::from_secs(1)).await,
                r => break r,
            }
        }
        .map_err(|_| Fail::from("Ton appareil principal ne répond pas. Vérifie que le code est encore affiché et que les deux appareils ont du réseau."))?;
        let (mut send, mut recv) = conn.open_bi().await.map_err(|_| Fail::from(USED))?;
        let opening = async {
            net::write_frame(&mut send, b"declined/link/1").await.ok()?;
            let b = net::read_frame(&mut recv, 64 << 10).await.ok()?;
            PrekeyBundle::from_bytes(&b).ok()
        };
        let bundle = tokio::time::timeout(Duration::from_secs(20), opening).await.ok().flatten().ok_or(Fail::from(USED))?;
        let (link, first) = c.connect(&bundle, &encode(&Hello { format: FORMAT, name: clean_name(name) })?).map_err(|_| Fail::from("Ce n'est pas ton appareil principal qui a répondu. Recommence avec un nouveau code."))?;
        net::write_frame(&mut send, &first).await.map_err(e)?;
        let mut pipe = Pipe { link, send, recv };
        let w = words(&pipe.link);
        let Ok(Step::Compare) = pipe.hear(Duration::from_secs(20)).await else { return Err(Fail::from(USED)) };
        tell(LinkState { words: w.clone(), ..state("confirm") });
        let account = match pipe.hear(CONFIRM + Duration::from_secs(10)).await? {
            Step::Accepted { account } => account,
            Step::Refused => return Err(REFUSED.into()),
            _ => return Err(CUT.into()),
        };
        let (pending, req) = DeviceKeyPair::request(&declined_crypto::Fingerprint(account), &node_secret);
        pipe.say(&Step::Keys(Box::new(req))).await?;
        let Step::Granted { cert, size, hash } = pipe.hear(STEP).await? else { return Err(CUT.into()) };
        if size > MAX_PACKAGE {
            return Err(CUT.into());
        }
        let mut bytes = Vec::new();
        while (bytes.len() as u64) < size {
            let Step::Part(p) = pipe.hear(STEP).await? else { return Err(CUT.into()) };
            if p.is_empty() {
                return Err(CUT.into());
            }
            bytes.extend(p);
            tell(LinkState { words: w.clone(), progress: (bytes.len() as f32 / size as f32).min(1.0), ..state("sending") });
            // Sur un réseau rapide, tout arrive d'une traite : laisse passer « Annuler ».
            tokio::task::yield_now().await;
        }
        if bytes.len() as u64 != size || *blake3::hash(&bytes).as_bytes() != hash {
            return Err(CUT.into());
        }
        let package: Package = decode(&bytes).map_err(|_| Fail::from(VERSIONS))?;
        let id = IdentityKeyPair::from_secret_bytes(&package.backup.identity)?.public();
        let device = pending.finish(*cert, &id)?;
        package.check(&account, &device)?;
        Ok((Joined { package, device, node_secret, name: clean_name(name) }, pipe))
    }
    .await;
    match r {
        Ok((j, pipe)) => Ok((j, Thanks { pipe, net })),
        Err(x) => {
            net.shutdown().await;
            Err(x)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un appareil neuf n'a aucun réglage : c'est le code qui dit s'il faut Tor dès la première connexion.
    #[test]
    fn the_code_tells_when_tor_is_needed() {
        let onion = format!("{}.onion", "a".repeat(56));
        let code = |a: &[String]| LinkHost::new(&[7; 32], a.to_vec(), now_ms() as u64 / 1000 + 60).unwrap().code().encode().unwrap();
        let (tor, both, plain, home) = (format!("http://{onion}/#jeton"), format!("https://relais.test/#jeton#{onion}"), "https://relais.test/#jeton".to_string(), "direct:192.168.1.5:4000".to_string());
        assert!(needs_tor(&code(&[tor.clone()])));
        assert!(needs_tor(&code(&[tor, home.clone()])), "les deux appareils ne sont pas forcément sur le même réseau");
        assert!(needs_tor(&code(&[both.clone()])), "l'autre cache son adresse : ne pas montrer celle d'ici");
        assert!(!needs_tor(&code(&[both, home.clone()])));
        assert!(!needs_tor(&code(&[plain])) && !needs_tor(&code(&[home])) && !needs_tor(&code(&[])) && !needs_tor("n'importe quoi"));
    }
}
