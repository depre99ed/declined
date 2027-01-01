//! Moteur : relie l'état (tout ce qui est décidé et rangé) au réseau (tout ce qui voyage).

pub mod album;
pub mod bots;
pub mod callplus;
pub mod calm;
pub mod capsules;
pub mod chat;
pub mod community;
pub mod decoy;
pub mod devices;
pub mod diagnostics;
pub mod doors;
pub mod events;
pub mod secret;
pub mod files;
pub mod forum;
pub mod guild;
pub mod hooks;
pub mod images;
pub mod link;
pub mod mailbox;
pub mod moderation;
pub mod nap;
pub mod notices;
pub mod own;
pub mod passage;
pub mod player;
pub mod polls;
pub mod privacy;
pub mod social;
pub mod sounds;
pub mod stickers;
pub mod state;
pub mod view;
pub mod voice;

#[cfg(test)]
mod devices_tests;
#[cfg(test)]
mod doors_tests;
#[cfg(test)]
mod hooks_tests;
#[cfg(test)]
mod bots_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod reconnect_tests;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use declined_crypto::{DeviceKeyPair, IdentityKeyPair, Invite, PrekeyBundle};
use declined_proto::wire::*;
use declined_proto::{decode, encode, ALPN_CALL, ALPN_FILE};
use iroh::endpoint::Connection;
use tokio::sync::{broadcast, mpsc, oneshot, Notify};
use tokio::task::JoinHandle;

use crate::model::*;
use crate::net::{self, Inbound, Net, NetOptions, NodeId, RelayDesc};
use crate::server_state::ServerLog;
use crate::store::Store;
use state::*;
pub(crate) use voice::media::transport as call_transport;
use voice::{Hub, Voice};

/// Preuve qu'une appli est une version officielle signée. Tant qu'aucune clé de publication
/// n'est embarquée, le contrôle est sans objet et tout le monde est accepté.
pub fn check_build(b: &BuildProof) -> bool {
    use declined_crypto::release;
    if release::embedded_public_key().is_none() {
        return true;
    }
    declined_crypto::HybridSignature::from_bytes(&b.release_signature).is_ok_and(|s| release::verify_official(&b.build_hash, &s).is_ok())
}

fn is_hello(payload: &[u8]) -> bool {
    matches!(decode(payload), Ok(AppPayload::Hello { .. }))
}

/// Ce qu'il faut pour un premier démarrage.
pub enum Origin {
    New { username: String, display_name: String },
    Backup(Box<privacy::Backup>),
    /// Nouvel appareil d'un compte qui existe déjà.
    Linked(Box<link::Joined>),
    Existing,
}

pub struct Engine {
    pub st: tokio::sync::Mutex<State>,
    net: RwLock<Net>,
    pub dir: PathBuf,
    pub device_secret: [u8; 32],
    /// Fichiers en cours de dépôt chez un relais.
    pub(crate) depositing: Mutex<HashSet<String>>,
    pub staged: Mutex<HashMap<String, (String, Vec<u8>)>>,
    /// Vidéo choisie pour le cinéma, lisible par l'interface le temps de l'essayer : (jeton, chemin, type).
    pub trial: Mutex<Option<(String, std::path::PathBuf, &'static str)>>,
    pub downloading: Mutex<HashSet<String>>,
    /// Téléchargements à arrêter.
    pub(crate) cancel: tokio::sync::broadcast::Sender<String>,
    flushing: Mutex<HashMap<Uid, bool>>,
    pub(crate) backoff: Mutex<HashMap<Uid, (Instant, u32)>>,
    dialing: Mutex<HashSet<Uid>>,
    /// Personnes qu'on cherche à joindre en ce moment.
    seeking: Mutex<HashSet<Uid>>,
    /// Refait tout de suite un tour des absents.
    look: Notify,
    /// Mon réseau vient de revenir : les recherches commencées dans le vide repartent de zéro.
    again: Notify,
    pub(crate) owner: tokio::sync::Mutex<Option<mailbox::Owner>>,
    pub(crate) depositors: mailbox::Depositors,
    pub(crate) seen_blobs: Mutex<HashSet<[u8; 16]>>,
    pub hub: Arc<Mutex<Hub>>,
    /// Ce que joue un bot en ce moment.
    pub(crate) player: Mutex<Option<Arc<player::Track>>>,
    /// Ralentit les fichiers pendant un appel qui souffre.
    pub(crate) calm: Arc<calm::Calm>,
    wake: Arc<Notify>,
    events: broadcast::Sender<CoreEvent>,
    conn_state: Mutex<&'static str>,
    started: Instant,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    rt: tokio::runtime::Handle,
    pub tor_proxy: Option<String>,
    pub paths: Arc<Paths>,
    pub(crate) pace: decoy::Pace,
    /// Téléphone dont l'appli n'est pas devant : les boucles s'espacent.
    resting: std::sync::atomic::AtomicBool,
    /// Tire les boucles de leur pause.
    roused: Notify,
    /// Le repos commence.
    rested: Notify,
    /// Ajout d'un appareil en cours.
    pub(crate) linking: Mutex<Option<link::Linking>>,
    pub(crate) community: Mutex<community::Ask>,
    pub(crate) passage: Mutex<passage::Passage>,
}

/// Chemins que l'utilisateur a désignés lui-même (boîte de dialogue, glisser-déposer). Un
/// script injecté dans l'interface ne peut donc ni lire ni écrire un autre fichier.
#[derive(Default)]
pub struct Paths {
    pub strict: std::sync::atomic::AtomicBool,
    pub allowed: Mutex<HashSet<PathBuf>>,
}

impl Paths {
    pub fn allow(&self, p: impl Into<PathBuf>) {
        let mut a = self.allowed.lock().unwrap();
        if a.len() > 500 {
            a.clear();
        }
        a.insert(p.into());
    }

    pub fn check(&self, p: &std::path::Path) -> Res<()> {
        if !self.strict.load(std::sync::atomic::Ordering::Relaxed) || self.allowed.lock().unwrap().contains(p) {
            Ok(())
        } else {
            Err("Choisis ce fichier depuis l'appli.".into())
        }
    }
}

/// Un message qui fait échouer son traitement est redemandé jusque-là.
const FAULTS_MAX: u32 = 3;

impl State {
    #[allow(clippy::too_many_arguments)]
    pub fn open(store: Store, origin: Origin, build: BuildProof, events: broadcast::Sender<CoreEvent>) -> Res<(State, [u8; 32])> {
        let mut messages = Vec::new();
        match origin {
            Origin::Existing => {}
            Origin::New { username, display_name } => {
                // Garde-fou : une identité ne se remplace jamais.
                if store.get::<Vec<u8>>("identity")?.is_some() {
                    return Err("Une identité existe déjà sur ce PC.".into());
                }
                let id = IdentityKeyPair::generate();
                let secret = iroh::SecretKey::generate();
                let (dev, _) = DeviceKeyPair::generate(&id, &secret.to_bytes());
                let profile = Profile { username: username.trim().to_lowercase(), display_name: display_name.trim().into(), ..Default::default() };
                check_profile(&profile)?;
                store.batch(|s| {
                    s.put("identity", &id.to_secret_bytes().expose().to_vec())?;
                    s.put("device_secret", &secret.to_bytes())?;
                    s.put("device", &dev)?;
                    s.put("created", &now_ms())?;
                    s.put("prekey_at", &now_ms())?;
                    s.put("profile", &profile)
                })?;
            }
            Origin::Backup(_) | Origin::Linked(_) => {
                if store.get::<Vec<u8>>("identity")?.is_some() {
                    return Err("Une identité existe déjà sur ce PC.".into());
                }
                // Ni l'un ni l'autre ne contient de session. Une sauvegarde rend sa clé réseau à l'appareil
                // principal, avec des clés d'appareil neuves ; un appareil ajouté arrive avec les siennes.
                let (b, dev, linked) = match origin {
                    Origin::Backup(b) => {
                        let id = IdentityKeyPair::from_secret_bytes(&b.identity)?;
                        let dev = DeviceKeyPair::generate(&id, &b.device_secret).0;
                        (*b, dev, None)
                    }
                    Origin::Linked(mut j) => {
                        j.package.backup.device_secret = j.node_secret;
                        (std::mem::replace(&mut j.package.backup, privacy::Backup::empty()), j.device, Some((j.package, j.name)))
                    }
                    _ => unreachable!(),
                };
                store.batch(|s| {
                    s.put("identity", &b.identity)?;
                    s.put("device_secret", &b.device_secret)?;
                    s.put("device", &dev)?;
                    s.put("created", &b.created_at)?;
                    s.put("prekey_at", &now_ms())?;
                    s.put("profile", &b.profile)?;
                    s.put("card", &(b.card_rev, &Signed { body: Vec::new(), sig: Vec::new() }))?;
                    s.put("settings", &b.settings)?;
                    s.put("relays", &b.relays)?;
                    s.put("last_backup", &now_ms())?;
                    s.put("hidden", &secret::pack_hidden(&b.hidden, &b.hidden_code))?;
                    s.put("folders", &b.folders)?;
                    for (u, c) in &b.contacts {
                        s.put_record("contact", u, c)?;
                    }
                    for (i, d) in &b.dms {
                        s.put_record("dm", i, d)?;
                    }
                    for (i, r, ops) in &b.spaces {
                        s.put_record("space", i, r)?;
                        for o in ops {
                            if let Some(op) = State::decode_server_op(i, o) {
                                s.append_server_op(i, &op.id, o)?;
                            }
                        }
                    }
                    for a in &b.assets {
                        s.put_record("asset", &hex::encode(blake3::hash(a).as_bytes()), a)?;
                    }
                    for (i, kind, name) in &b.decorations {
                        s.put_record("decoration", i, &(kind, name))?;
                    }
                    for (c, r) in &b.chans {
                        s.put_record("chan", c, r)?;
                    }
                    for (i, l) in &b.leases {
                        s.put_record("lease", i, l)?;
                    }
                    for ((sp, u), t) in &b.wiped {
                        s.put_record("wiped", &format!("{sp}/{u}"), t)?;
                    }
                    if let Some((p, name)) = &linked {
                        p.store_extras(s, name)?;
                    }
                    Ok(())
                })?;
                messages = b.messages;
            }
        }
        let identity = IdentityKeyPair::from_secret_bytes(&store.get::<Vec<u8>>("identity")?.ok_or(Fail::from("coffre incomplet"))?)?;
        let device: DeviceKeyPair = store.get("device")?.ok_or(Fail::from("coffre incomplet"))?;
        let secret: [u8; 32] = store.get("device_secret")?.ok_or(Fail::from("coffre incomplet"))?;
        let (card_rev, my_card) = store.get::<(u64, Signed)>("card")?.unwrap_or((0, Signed { body: Vec::new(), sig: Vec::new() }));
        let mut settings: Settings = store.get::<String>("settings")?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        settings.voice_change = crate::guard::voice_mode(&settings.voice_change).into();
        let (status, custom) = store.get("status")?.unwrap_or((Status::Online, None));
        let mut contacts = BTreeMap::new();
        let mut by_node = HashMap::new();
        let mut peers: HashMap<Uid, devices::PeerRec> = store.list_records("peer")?.into_iter().collect();
        for (u, rec) in store.list_records::<ContactRec>("contact")? {
            match Contact::open(rec) {
                Ok(mut c) => {
                    c.peer = peers.remove(&u).unwrap_or_default();
                    by_node.extend(c.nodes().map(|n| (n, u.clone())));
                    contacts.insert(u, c);
                }
                Err(e) => tracing::error!("contact illisible : {e}"),
            }
        }
        let mut spaces = BTreeMap::new();
        for (id, rec) in store.list_records::<SpaceRec>("space")? {
            let ops = store.load_server_ops::<Signed>(&id)?.iter().filter_map(|s| State::decode_server_op(&id, s)).collect();
            let mut log = ServerLog::new(&id);
            log.extend(ops);
            spaces.insert(id, Space { log, rec });
        }
        let mut outbox: BTreeMap<Uid, std::collections::VecDeque<OutItem>> = BTreeMap::new();
        let mut out_seq = 0;
        let mut items = store.list_records::<OutRec>("outbox")?;
        items.sort_by(|a, b| a.0.cmp(&b.0));
        for (id, r) in items {
            let Some((uid, seq)) = id.split_once('/') else { continue };
            let Ok(seq) = u64::from_str_radix(seq, 16) else { continue };
            out_seq = out_seq.max(seq);
            outbox.entry(uid.into()).or_default().push_back(OutItem { seq, durable: true, payload: Arc::new(r.payload), track: r.track, refs: r.refs, deposited: r.deposited, class: r.class, urgent: false });
        }
        // Coches d'avant la fermeture : ce que l'autre a confirmé, et ce qui attend sur un relais.
        let mut delivered: HashMap<String, DeliveryState> = store.list_records::<String>("delivered")?.into_iter().map(|(_, m)| (m, DeliveryState::Delivered)).collect();
        for i in outbox.values().flatten().filter(|i| i.deposited.is_some()) {
            if let Some((_, m)) = &i.track {
                delivered.insert(m.clone(), DeliveryState::Sent);
            }
        }
        let (hidden, hidden_code) = secret::unpack_hidden(store.get::<Vec<u8>>("hidden")?);
        let account = own::Account::load(&store, &identity.public(), device.node_id())?;
        by_node.extend(account.iter().flat_map(|a| &a.others).map(|d| (d.node, identity.fingerprint().to_hex())));
        let mut st = State {
            me: identity.fingerprint().to_hex(),
            identity,
            device,
            created_at: store.get("created")?.unwrap_or(0),
            profile: store.get("profile")?.unwrap_or_default(),
            card_rev,
            my_card,
            my_extra: store.get("profile_extra")?.unwrap_or_default(),
            status,
            custom,
            settings,
            relays: store.get("relays")?.unwrap_or_default(),
            direct: Vec::new(),
            official: declined_crypto::release::embedded_public_key().is_some() && check_build(&build),
            build,
            dirty: outbox.keys().cloned().collect::<BTreeSet<_>>(),
            contacts,
            by_node,
            sessions: HashMap::new(),
            dms: store.list_records("dm")?.into_iter().collect(),
            spaces,
            chans: store.list_records("chan")?.into_iter().collect(),
            logs: HashMap::new(),
            leases: store.list_records("lease")?.into_iter().collect(),
            my_leases: store.list_records("mylease")?.into_iter().collect(),
            invites: store.list_records::<InviteRec>("invite")?.into_iter().map(|(_, r)| (r.invite.id(), r)).collect(),
            invite_waiters: HashMap::new(),
            assets: HashSet::new(),
            animated: HashSet::new(),
            outbox,
            out_seq,
            wake: Arc::new(Notify::new()),
            events,
            read_by: HashMap::new(),
            delivered,
            voice: Voice::default(),
            recorders: Vec::new(),
            clock: store.get("clock")?.unwrap_or(0),
            last_backup: store.get("last_backup")?,
            wanted_files: BTreeSet::new(),
            lost: HashMap::new(),
            first_files: Default::default(),
            paused: HashSet::new(),
            faults: HashMap::new(),
            #[cfg(test)]
            trip: 0,
            progress: HashMap::new(),
            joining: HashMap::new(),
            preview_assets: HashSet::new(),
            bots: Default::default(),
            hook_faces: store.list_records("hookface")?.into_iter().collect(),
            wiped: store.list_records::<i64>("wiped")?.into_iter().filter_map(|(k, t)| k.split_once('/').map(|(s, u)| ((s.to_string(), u.to_string()), t))).collect(),
            need_compact: false,
            asked: HashMap::new(),
            timed_out: BTreeSet::new(),
            arriving: HashMap::new(),
            refused: HashMap::new(),
            opening: HashMap::new(),
            missing_cards: HashSet::new(),
            hidden,
            hidden_code,
            hidden_open: false,
            blank_since: HashMap::new(),
            persona: false,
            expects_relay: false,
            once: store.list_records("once")?.into_iter().collect(),
            capsules: store.list_records("capsule")?.into_iter().collect(),
            served: HashMap::new(),
            arrived: None,
            early_votes: HashMap::new(),
            recheck: HashMap::new(),
            voice_doubt: HashSet::new(),
            clock_warned: false,
            tokens_dirty: true,
            gifts: store.get("gifts")?.unwrap_or_default(),
            gift: None,
            mute_until: store.list_records::<i64>("mute")?.into_iter().collect(),
            declined: store.list_records::<bool>("declined")?.into_iter().filter_map(|(k, _)| k.split_once('/').and_then(|(i, u)| Some((hex::decode(i).ok()?.try_into().ok()?, u.to_string())))).collect(),
            online_nodes: HashSet::new(),
            naps: HashMap::new(),
            light_sleepers: HashMap::new(),
            account,
            hang_up: Vec::new(),
            trust: store.list_records("trust")?.into_iter().collect(),
            strays: HashMap::new(),
            erase: store.get("erase")?,
            erased: Arc::new(Notify::new()),
            #[cfg(test)]
            as_1_0_6: false,
            store,
        };
        for (_, b) in st.store.list_records::<Vec<u8>>("asset")? {
            let h = *blake3::hash(&b).as_bytes();
            st.assets.insert(h);
            if images::is_animated(&b) {
                st.animated.insert(h);
            }
        }
        if !messages.is_empty() {
            st.import_messages(messages)?;
        }
        // Appli mise à jour : on se représente, sinon les autres voient encore l'ancienne version.
        let updated = st.store.get::<String>("card_version")?.as_ref() != Some(&st.build.version);
        if st.card_rev == 0 || st.my_card.body.is_empty() || updated {
            st.refresh_card()?;
            st.store.put("card_version", &st.build.version)?;
        } else {
            st.refresh_hello()?;
        }
        st.save_hidden()?;
        st.date_old_partings();
        // Arrivées de webhooks coupées net : leur clé n'existe plus, personne ne peut les lire.
        for f in std::fs::read_dir(st.store.dir()).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().starts_with(files::INCOMING) {
                let _ = std::fs::remove_file(f.path());
            }
        }
        // Ce qui a expiré pendant l'absence disparaît avant tout affichage.
        st.settle_clock();
        st.finish_once(true);
        st.housekeeping();
        st.store.sweep_blobs();
        // Un téléchargement annulé le reste, jusqu'à ce qu'on le redemande.
        st.paused = st.store.list_records::<()>("paused")?.into_iter().map(|(i, _)| i).collect();
        st.want_auto_files();
        for (id, f) in st.store.list_records::<(u32, i64)>("fault")? {
            if now_ms() - f.1 > 30 * 86_400_000 {
                let _ = st.store.delete_record("fault", &id);
            } else {
                st.faults.insert(id, f);
            }
        }
        Ok((st, secret))
    }

    /// Traite un message chiffré venu d'un appareil. `Err` : il faut une nouvelle session (ou
    /// `LATER`). Tout (session et contenu) est écrit d'un bloc : une coupure ne laisse rien à moitié.
    pub fn receive(&mut self, node: NodeId, ct: &[u8]) -> Res<()> {
        self.store.take_failure();
        self.store.begin().map_err(|_| Fail::from(DISK))?;
        let r = self.decrypt_from(node, ct);
        let mut later = false;
        let mut faulty = None;
        if let Ok((uid, pt)) = &r {
            let key = format!("{uid}/{}/{}", self.build.version, hex::encode(&declined_crypto::kdf::mac(&[0; 32], "fault", pt)[..16]));
            let tries = self.faults.get(&key).map_or(0, |f| f.0);
            // Un défaut dans le traitement d'un message ne doit jamais fermer l'appli, ni laisser
            // la moitié de son effet : on ne garde que l'avancée de la session.
            self.store.savepoint()?;
            let h = if tries >= FAULTS_MAX {
                faulty = Some(tries);
                Ok(Ok(()))
            } else {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    #[cfg(test)]
                    if self.trip > 0 {
                        self.trip -= 1;
                        panic!("essai");
                    }
                    self.handle(uid, node, pt)
                }))
            };
            match h {
                _ if faulty.is_some() => {}
                Ok(Ok(())) if *uid != self.me => self.relay_to_own(uid, &node, pt),
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    later = e.0 == social::LATER;
                    tracing::debug!("message refusé : {e}");
                }
                Err(_) => {
                    tracing::error!("message ignoré : défaut interne");
                    self.store.rollback_to_savepoint()?;
                    self.logs.clear(); // relus depuis le disque
                    faulty = Some(tries + 1);
                    self.faults.insert(key.clone(), (tries + 1, now_ms()));
                    let _ = self.store.put_record("fault", &key, &(tries + 1, now_ms()));
                    if tries + 1 == FAULTS_MAX {
                        let who = if *uid == self.me { "un de tes appareils".to_string() } else { self.name_of(uid) };
                        self.toast("error", format!("Un envoi de {who} n'a pas pu être lu : Declined a rencontré un défaut. Il n'est pas marqué comme reçu."));
                    }
                }
            }
        }
        // Rien n'est accusé si le disque n'a pas suivi : l'expéditeur garde sa copie et recommencera.
        if self.store.take_failure() || self.store.commit().is_err() {
            self.store.abort();
            self.logs.clear();
            return Err(DISK.into());
        }
        self.compact_if_needed();
        r?;
        // Annulé ici, donc pas reçu : l'expéditeur garde sa copie et recommence, un nombre limité de fois.
        if let Some(n) = faulty {
            return Err(if n >= FAULTS_MAX { UNREADABLE } else { FAULT }.into());
        }
        if later { Err(social::LATER.into()) } else { Ok(()) }
    }
}

/// Au repos, chaque réveil coûte de la batterie : une recherche des absents toutes les dix minutes suffit (eux
/// aussi me cherchent), et l'horloge ne sert plus qu'à effacer ce qui expire.
const SWEEP_REST: Duration = Duration::from_secs(600);
const TICK_REST: Duration = Duration::from_secs(60);
/// Une présence arrive avec la liaison, même par Tor. Au-delà, elle s'est perdue.
const SILENT: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 30 });

impl Engine {
    pub async fn start(dir: PathBuf, st: State, device_secret: [u8; 32], tor_proxy: Option<String>, paths: Arc<Paths>) -> Res<Arc<Engine>> {
        // Sans relais, la seule adresse que connaissent mes contacts est celle de ma dernière carte.
        let alone = st.relays.is_empty() && tor_proxy.is_none() && !st.persona;
        let opt = NetOptions { port: if st.settings.udp_port != 0 { st.settings.udp_port } else if alone { st.store.get("udp_port")?.unwrap_or(0) } else { 0 }, ..Self::net_options(&st, &tor_proxy) };
        let (net, rx) = Net::start(device_secret, opt).await?;
        if let Some(p) = net.endpoint().bound_sockets().iter().find(|a| a.is_ipv4()).map(|a| a.port()).filter(|_| alone) {
            st.store.put("udp_port", &p)?;
        }
        let eng = Arc::new(Engine {
            net: RwLock::new(net),
            dir,
            device_secret,
            depositing: Mutex::default(),
            staged: Mutex::default(),
            trial: Mutex::default(),
            downloading: Mutex::default(),
            cancel: tokio::sync::broadcast::channel(16).0,
            flushing: Mutex::default(),
            backoff: Mutex::default(),
            dialing: Mutex::default(),
            seeking: Mutex::default(),
            look: Notify::new(),
            again: Notify::new(),
            owner: tokio::sync::Mutex::new(None),
            depositors: mailbox::Depositors::new(tor_proxy.clone()),
            seen_blobs: Mutex::default(),
            hub: st.voice.hub.clone(),
            player: Default::default(),
            calm: Arc::new(calm::Calm::new(st.voice.hub.clone())),
            wake: st.wake.clone(),
            events: st.events.clone(),
            // Sans relais, il n'y a rien à attendre.
            conn_state: Mutex::new(if st.relays.is_empty() { "online" } else { "connecting" }),
            started: Instant::now(),
            tasks: Mutex::default(),
            rt: tokio::runtime::Handle::current(),
            tor_proxy,
            paths,
            pace: Default::default(),
            resting: Default::default(),
            roused: Notify::new(),
            rested: Notify::new(),
            linking: Mutex::default(),
            community: Default::default(),
            passage: Default::default(),
            st: tokio::sync::Mutex::new(st),
        });
        eng.update_direct().await;
        eng.note_backups().await;
        eng.spawn(eng.clone().inbound_loop(rx));
        eng.spawn(eng.clone().pump_loop());
        eng.spawn(eng.clone().sweep_loop());
        eng.spawn(eng.clone().mailbox_loop());
        eng.spawn(eng.clone().tick_loop());
        eng.spawn(eng.clone().decoy_loop());
        eng.spawn(eng.clone().nap_loop());
        eng.spawn(eng.clone().check_sources());
        Ok(eng)
    }

    pub fn spawn(&self, f: impl std::future::Future<Output = ()> + Send + 'static) {
        // Android appelle depuis ses propres fils, hors de tokio : `tokio::spawn` y plantait, verrou tenu, et plus rien ne
        // partait ensuite. Lancée avant de prendre le verrou, qui survit de toute façon à une panne.
        let task = self.rt.spawn(f);
        let mut t = self.tasks.lock().unwrap_or_else(|e| e.into_inner());
        t.retain(|h| !h.is_finished());
        t.push(task);
    }

    pub(crate) fn resting(&self) -> bool {
        self.resting.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Repos (téléphone seulement) : pas de faux trafic, recherches et relèves espacées. En sortir relance tout.
    pub fn set_resting(self: &Arc<Self>, on: bool) {
        let was = self.resting.swap(on, std::sync::atomic::Ordering::Relaxed);
        if on && !was {
            self.rested.notify_one();
        } else if was && !on {
            self.rouse();
            let me = self.clone();
            self.spawn(async move { me.end_my_naps().await });
        }
    }

    /// Fait tout de suite un tour de chaque boucle.
    pub fn rouse(&self) {
        self.roused.notify_waiters();
        self.look_again();
    }

    /// Pause d'une boucle : `rest` au repos, interrompue par `rouse`.
    pub(crate) async fn pause(&self, awake: Duration, rest: Duration) {
        if !self.resting() {
            return tokio::time::sleep(awake).await;
        }
        tokio::select! {
            _ = tokio::time::sleep(rest) => {}
            _ = self.roused.notified() => {}
        }
    }

    pub fn net(&self) -> Net {
        self.net.read().unwrap().clone()
    }

    /// Verrouillage : plus rien ne tourne, plus aucune clé en mémoire.
    pub async fn stop(&self) {
        self.quiet().await;
        self.close_net().await.await;
    }

    fn net_options(st: &State, tor_proxy: &Option<String>) -> NetOptions {
        NetOptions { relays: st.relays.iter().filter_map(|r| RelayDesc::parse(&r.desc)).collect(), tor_proxy: tor_proxy.clone(), hidden: st.settings.relay_calls || st.persona && (st.expects_relay || !st.relays.is_empty()), open: tor_proxy.is_some() && !st.settings.relay_calls && !st.persona, barred: st.barred(), port: if st.persona { 0 } else { st.settings.udp_port } }
    }

    /// Repart avec un réseau neuf. iroh lit le jeton d'un relais une seule fois, à la première liaison, et le
    /// garde même si on le remplace ou si on retire le relais : après un appairage, il se présenterait avec un
    /// code déjà servi et serait refusé à chaque reconnexion.
    async fn renew_net(self: &Arc<Self>) -> Res<()> {
        let opt = {
            let st = self.st.lock().await;
            if st.voice.mine.is_some() {
                return Ok(()); // en appel : le prochain démarrage s'en chargera
            }
            Self::net_options(&st, &self.tor_proxy)
        };
        self.close_net().await.await;
        let (net, rx) = Net::start(self.device_secret, opt).await?;
        *self.net.write().unwrap() = net;
        self.spawn(self.clone().inbound_loop(rx));
        self.backoff.lock().unwrap().clear();
        self.wake.notify_one();
        Ok(())
    }

    /// Plus rien ne tourne ; le réseau est encore ouvert.
    pub async fn quiet(&self) {
        {
            let mut st = self.st.lock().await;
            st.voice_leave();
            st.scan_regs();
        }
        // Laisse partir « je quitte l'appel » et les derniers messages.
        self.wake.notify_one();
        tokio::time::sleep(Duration::from_millis(150)).await;
        for t in self.tasks.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            t.abort();
        }
        self.close_passage();
    }

    /// Fermeture du réseau, à attendre à part : elle prend des secondes quand un relais ne répond plus, et
    /// ne garde ni le moteur ni ses clés en mémoire.
    pub async fn close_net(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        let net = self.net();
        let owner = self.owner.lock().await.take();
        let depositors: Vec<_> = self.depositors.open.lock().await.drain().collect();
        Box::pin(async move {
            let all = async {
                net.shutdown().await;
                drop(owner);
                for (_, (ep, _)) in depositors {
                    ep.close().await;
                }
            };
            let _ = tokio::time::timeout(Duration::from_secs(3), all).await;
        })
    }

    /// Sans relais, mes adresses sur le réseau local servent de repli.
    async fn update_direct(&self) {
        let mut st = self.st.lock().await;
        let direct: Vec<String> = if st.relays.is_empty() && self.tor_proxy.is_none() && !st.persona && !st.settings.relay_calls {
            let mut v: Vec<_> = self.net().local_addrs().into_iter().filter(|a| a.is_ipv4()).map(|a| a.to_string()).collect();
            v.sort();
            v.truncate(4);
            v
        } else {
            Vec::new()
        };
        if direct != st.direct {
            st.direct = direct;
            if let Err(e) = st.refresh_card() {
                tracing::error!("carte : {e}");
            }
        }
    }

    // ------------------------------------------------------------ arrivées

    async fn inbound_loop(self: Arc<Self>, mut rx: mpsc::Receiver<Inbound>) {
        while let Some(ev) = rx.recv().await {
            match ev {
                Inbound::Request { from, bytes, reply } => {
                    let r = self.on_request(from, &bytes).await;
                    self.trust(from).await;
                    let _ = reply.send(encode(&r).unwrap_or_default());
                }
                Inbound::Connected { node } => {
                    self.trust(node).await;
                    let mut st = self.st.lock().await;
                    let napped = st.naps.remove(&node).is_some();
                    let again = !st.online_nodes.insert(node) && !napped;
                    if st.is_own(&node) {
                        self.backoff.lock().unwrap().remove(&devices::device_addr(&st.me, &node));
                        st.on_own_connected(node);
                    } else if let Some(uid) = st.by_node.get(&node).cloned() {
                        if again {
                            st.voice_doubt.insert(uid.clone());
                        }
                        self.backoff.lock().unwrap().remove(&st.queue_key(&uid, &node));
                        st.on_connected(&uid, node);
                    }
                }
                Inbound::Restarted { node } => {
                    let mut st = self.st.lock().await;
                    // Pas revenue dans son appel depuis : elle n'y est plus.
                    if let Some(uid) = st.by_node.get(&node).cloned().filter(|u| st.voice_doubt.contains(u)) {
                        st.voice_device_gone(&uid, &node);
                    }
                }
                Inbound::Disconnected { node } => {
                    let mut st = self.st.lock().await;
                    if st.napping(&node) {
                        continue; // fermée exprès : cette personne reste joignable
                    }
                    st.online_nodes.remove(&node);
                    if let Some(uid) = st.by_node.get(&node).cloned() {
                        st.on_disconnected(&uid, &node);
                    }
                }
                Inbound::Connection { from, alpn, conn } => {
                    let me = self.clone();
                    if alpn == ALPN_FILE {
                        self.spawn(me.serve_files(conn));
                    } else if alpn == ALPN_CALL {
                        self.spawn(me.accept_call(from, conn));
                    }
                }
            }
        }
    }

    /// Les gens que je connais (ou que j'essaie de rejoindre) peuvent envoyer de gros messages.
    async fn trust(&self, node: NodeId) {
        let yes = {
            let st = self.st.lock().await;
            st.is_own(&node) || st.by_node.get(&node).is_some_and(|u| st.contacts.get(u).is_some_and(|c| !c.transient && c.rec.rel != Relationship::Blocked) || st.joining.values().any(|j| j == u) || st.opening.get(u).is_some_and(|t| t.elapsed() < STRANGER_LIFE))
        };
        self.net().trust(node, yes);
    }

    async fn on_request(&self, from: NodeId, bytes: &[u8]) -> PeerReply {
        let mut st = self.st.lock().await;
        match decode::<PeerRequest>(bytes) {
            Ok(PeerRequest::GetBundle { invite }) => {
                let ok = st.invites.get(&invite).is_some_and(|r| !r.revoked && !r.invite.is_expired(now_ms() as u64 / 1000));
                if !ok {
                    return PeerReply::Refused;
                }
                PeerReply::Bundle { bundle: st.device.prekey_bundle(&st.identity).to_bytes(), build: st.build.clone() }
            }
            Ok(PeerRequest::Pairwise(ct)) => {
                match st.receive(from, &ct) {
                    Ok(()) => PeerReply::Ack,
                    Err(e) if e.0 == social::LATER || e.0 == DISK => PeerReply::Later,
                    // Il le retire de sa file sans le croire remis : la suite passe.
                    Err(e) if e.0 == UNREADABLE => PeerReply::Refused,
                    Err(e) => {
                        tracing::debug!("session à refaire : {e}");
                        PeerReply::NeedSession
                    }
                }
            }
            Ok(PeerRequest::Noise(b)) if b == nap::ASK => st.accept_nap(from, self.tor()),
            Ok(PeerRequest::Noise(_)) => PeerReply::Ack,
            Err(_) => PeerReply::Refused,
        }
    }

    // ------------------------------------------------------------ départs

    async fn pump_loop(self: Arc<Self>) {
        loop {
            self.wake.notified().await;
            self.close_doors().await;
            let (dirty, files, at_once) = {
                let mut st = self.st.lock().await;
                for n in std::mem::take(&mut st.hang_up) {
                    // Retiré, ou plus dans la liste d'un correspondant : sa liaison ne sert plus à rien.
                    if !st.by_node.contains_key(&n) {
                        let net = self.net();
                        net.trust(n, false);
                        net.hang_up(&n);
                        st.online_nodes.remove(&n);
                    }
                }
                (std::mem::take(&mut st.dirty), st.next_files(), st.settings.parallel_downloads as usize)
            };
            for uid in dirty {
                self.kick(uid);
            }
            self.fetch_files(files, at_once);
            self.call_tick().await;
        }
    }

    /// Lance l'acheminement pour un appareil d'une personne (un seul à la fois ; sinon il refera un tour).
    fn kick(self: &Arc<Self>, uid: Uid) {
        {
            let mut f = self.flushing.lock().unwrap();
            if let Some(again) = f.get_mut(&uid) {
                *again = true;
                return;
            }
            f.insert(uid.clone(), false);
        }
        let me = self.clone();
        self.spawn(async move {
            loop {
                if let Err(e) = me.flush(&uid).await {
                    tracing::debug!("envoi à {} : {e}", &uid[..8]);
                }
                let mut f = me.flushing.lock().unwrap();
                if f.get(&uid) == Some(&true) {
                    f.insert(uid.clone(), false);
                    continue;
                }
                f.remove(&uid);
                return;
            }
        });
    }

    async fn flush(self: &Arc<Self>, uid: &str) -> Res<()> {
        self.wait_turn(uid).await;
        let (node, durable, asleep, last) = {
            let mut st = self.st.lock().await;
            let Some(node) = st.dest(uid).map(|d| d.node) else {
                st.purge_outbox(uid);
                return Ok(());
            };
            match st.outbox.get(uid) {
                None => return Ok(()),
                // Une personne au repos n'est réveillée que pour ce qui en vaut la peine : un message, un appel.
                Some(q) => (node, q.iter().any(|i| i.durable && i.deposited.is_none()) || st.napping(&node) && st.calling(uid), st.napping(&node), q.iter().map(|i| i.seq).max().unwrap_or(0)),
            }
        };
        // Clé à revérifier : tout reste ici, rien ne part vers ce nouvel appareil.
        if self.st.lock().await.contacts.get(devices::uid_of(uid)).is_some_and(|c| c.rec.key_changed) {
            return Ok(());
        }
        self.trust(node).await;
        let mut up = self.net().is_connected(&node);
        if !up && durable && !self.in_backoff(uid) {
            // Une personne en ligne est presque toujours déjà reliée. Si elle a une boîte aux lettres, on ne la
            // cherche pas longtemps : le message part chez le relais avant que j'éteigne mon PC.
            let mailbox = self.st.lock().await.dest(uid).is_some_and(|d| d.mailbox.is_some());
            let wait = Duration::from_secs(if asleep { net::connect_timeout(self.tor()).as_secs() } else if !mailbox { 60 } else if self.tor_proxy.is_some() { 8 } else { 2 });
            up = match tokio::time::timeout(wait, self.reach(uid)).await {
                Ok(up) => up,
                Err(_) => {
                    self.hold(uid, 20);
                    false
                }
            };
            if asleep && !up {
                self.st.lock().await.nap_failed(uid, &node);
            }
        }
        if up {
            match self.flush_direct(uid, node).await {
                Ok(()) => return Ok(()),
                Err(e) => tracing::debug!("direct : {e}"),
            }
            // Son téléphone vient de raccrocher pour se reposer, pile à ce moment : on le rappelle.
            if self.st.lock().await.napping(&node) && self.reach(uid).await && self.flush_direct(uid, node).await.is_ok() {
                return Ok(());
            }
        }
        {
            // Ce qui n'a de sens que sur le moment (saisie, présence) ne s'accumule pas. Ce qui s'est ajouté pendant
            // l'essai manqué est pour la liaison suivante : l'effacer laissait un ami « hors ligne » alors qu'il est relié.
            let mut st = self.st.lock().await;
            if let Some(q) = st.outbox.get_mut(uid) {
                q.retain(|i| i.durable || i.seq > last);
                if q.is_empty() {
                    st.outbox.remove(uid);
                    return Ok(());
                }
                if q.iter().all(|i| !i.durable) {
                    if self.net().is_connected(&node) {
                        st.dirty.insert(uid.into());
                        self.wake.notify_one();
                    }
                    return Ok(());
                }
            }
        }
        self.deposit(uid).await
    }

    async fn flush_direct(&self, uid: &str, node: NodeId) -> Res<()> {
        let (mut resets, mut retries) = (0, 0);
        // Refusé pour l'instant : l'autre attend de comparer les mots. Il lit quand même une présentation : une
        // carte plus récente ne doit pas attendre derrière le reste, elle dit peut-être quoi comparer.
        let mut held: Option<HashSet<u64>> = None;
        loop {
            let (seq, frame) = {
                let mut st = self.st.lock().await;
                let Some(item) = st.outbox.get(uid).and_then(|q| q.iter().find(|i| i.deposited.is_none() && held.as_ref().is_none_or(|h| !h.contains(&i.seq) && is_hello(&i.payload)))).cloned() else {
                    return if held.is_some() { Err("l'autre doit d'abord revérifier".into()) } else { Ok(()) };
                };
                if st.contacts.get(devices::uid_of(uid)).is_some_and(|c| c.rec.key_changed) || st.dest(uid).is_none_or(|d| d.node != node) {
                    return Ok(());
                }
                let (_, ct) = st.encrypt_for(uid, &item.payload)?;
                (item.seq, encode(&PeerRequest::Pairwise(ct))?)
            };
            self.pace.real();
            let reply = match self.net().request(node, &frame).await {
                Ok(r) => r,
                // Une liaison plus récente est ouverte : on recommence dessus (rechiffré, donc sans doublon).
                Err(_) if retries < 2 && self.net().is_connected(&node) => {
                    retries += 1;
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            match decode::<PeerReply>(&reply)? {
                PeerReply::Ack => {
                    resets = 0;
                    self.st.lock().await.sent(uid, seq, true);
                }
                PeerReply::NeedSession => {
                    resets += 1;
                    // Une session neuve à côté des autres : rien de ce qui est en route n'est perdu.
                    self.st.lock().await.open_session(uid)?;
                    if resets >= 3 {
                        // Ses clés viennent peut-être de changer et sa nouvelle carte n'est pas
                        // encore arrivée : on garde tout et on réessaiera.
                        return Err("session refusée".into());
                    }
                }
                PeerReply::Later => {
                    self.st.lock().await.main_refuses(uid);
                    held.get_or_insert_default().insert(seq);
                }
                // Demande incompréhensible pour l'autre appli : insister ne servirait à rien.
                _ => self.st.lock().await.sent(uid, seq, false),
            }
        }
    }

    pub(crate) fn in_backoff(&self, uid: &str) -> bool {
        self.backoff.lock().unwrap().get(uid).is_some_and(|(t, _)| *t > Instant::now())
    }

    /// Un appareil d'une personne, après avoir rappelé au réseau comment le joindre.
    async fn locate_peer(&self, uid: &str) -> Option<NodeId> {
        let (node, relays, direct) = {
            let st = self.st.lock().await;
            let d = st.dest(uid)?;
            let mut relays = d.relays;
            // Une personne sans relais à elle passe par ceux de ses contacts.
            for r in &st.relays {
                if !relays.contains(&r.desc) {
                    relays.push(r.desc.clone());
                }
            }
            (d.node, relays, d.direct)
        };
        self.net().add_peer(node, &relays, &direct).await;
        Some(node)
    }

    /// Ouvre une connexion dédiée (fichier, appel) vers une personne.
    pub async fn dial(&self, uid: &str, alpn: &[u8]) -> Res<Connection> {
        let node = self.locate_peer(uid).await.ok_or(Fail::from("personne inconnue"))?;
        Ok(self.net().dial(node, alpn).await?)
    }

    /// Essaie d'établir la connexion de messages avec une personne.
    pub async fn reach(&self, uid: &str) -> bool {
        let Some(node) = self.locate_peer(uid).await else { return false };
        let net = self.net();
        let ok = net.connect(node).await.is_ok();
        net.drop_foreign_relays().await;
        // Par un relais qui n'est pas le mien, chaque essai me montre à son propriétaire : on espace davantage.
        let longest = if self.shares_a_relay(uid).await { 60 } else { 320 };
        let mut b = self.backoff.lock().unwrap();
        if ok {
            b.remove(uid);
        } else {
            let n = b.get(uid).map(|b| b.1 + 1).unwrap_or(0).min(4);
            b.insert(uid.into(), (Instant::now() + Duration::from_secs((20 << n).min(longest)), n));
        }
        ok
    }

    /// Cette personne passe-t-elle par un relais que j'utilise déjà (ou n'en a-t-elle aucun à elle) ?
    async fn shares_a_relay(&self, uid: &str) -> bool {
        let st = self.st.lock().await;
        let mine: Vec<_> = st.relays.iter().filter_map(|r| RelayDesc::parse(&r.desc)).collect();
        st.dest(uid).is_none_or(|d| d.relays.iter().filter_map(|r| RelayDesc::parse(r)).all(|d| mine.iter().any(|m| m.same(&d))))
    }

    /// Les échecs d'avant ne comptent plus : on recherche tout le monde maintenant.
    fn look_again(&self) {
        self.backoff.lock().unwrap().clear();
        self.again.notify_waiters();
        self.look.notify_one();
        self.wake.notify_one();
    }

    /// On veut parler à ces personnes maintenant (appel, conversation ouverte) : sans attendre.
    pub fn look_for(&self, who: &[Uid]) {
        self.backoff.lock().unwrap().retain(|k, _| !who.iter().any(|u| u == devices::uid_of(k)));
        self.look.notify_one();
    }

    /// Une seule recherche à la fois par personne.
    fn seek(self: &Arc<Self>, uid: Uid) {
        if !self.seeking.lock().unwrap().insert(uid.clone()) {
            return;
        }
        let me = self.clone();
        self.spawn(async move {
            loop {
                tokio::select! {
                    _ = me.reach(&uid) => break,
                    _ = me.again.notified() => {}
                }
            }
            me.seeking.lock().unwrap().remove(&uid);
        });
    }

    /// Ce que je crois de la présence des gens doit suivre les liaisons vraiment ouvertes. Deux nouvelles
    /// arrivées dans le désordre (l'ancienne liaison meurt pendant que la neuve s'ouvre) laissaient
    /// quelqu'un « hors ligne » tant que sa liaison tenait : ni présence, ni appel.
    async fn check_presence(&self, doubt: &mut HashSet<NodeId>, silent: &mut HashMap<NodeId, (Instant, u8)>) {
        let net = self.net();
        let mut st = self.st.lock().await;
        // Des amis reliés qui ne m'ont pas dit leur présence (perdue en route) : on se présente de nouveau, trois fois au plus.
        let quiet: Vec<(NodeId, Uid)> = st.contacts.iter().filter(|(_, c)| c.rec.rel == Relationship::Friend).flat_map(|(u, c)| c.up.iter().filter(|n| !c.shown.contains_key(*n)).map(|n| (*n, u.clone()))).collect();
        silent.retain(|n, _| quiet.iter().any(|q| q.0 == *n));
        for (node, uid) in quiet {
            let (since, tries) = silent.entry(node).or_insert((Instant::now(), 0));
            // Jamais pendant un appel : raccrocher l'en ferait sortir.
            if *tries >= 3 || since.elapsed() < SILENT || st.voice.mine.is_some() {
                continue;
            }
            (*since, *tries) = (Instant::now(), *tries + 1);
            if st.napping(&node) {
                st.call_back(&node);
            } else {
                net.hang_up(&node);
            }
            self.look_for(std::slice::from_ref(&uid));
        }
        let wrong: Vec<(NodeId, Uid, bool)> = st
            .by_node
            .iter()
            .filter_map(|(n, u)| {
                let (live, shown) = (net.is_connected(n), if *u == st.me { st.online_nodes.contains(n) } else { st.contacts.get(u)?.up.contains(n) });
                (live != shown && !st.napping(n)).then(|| (*n, u.clone(), live))
            })
            .collect();
        // Deux fois de suite, sinon la nouvelle est simplement en route.
        let before = std::mem::replace(doubt, wrong.iter().map(|w| w.0).collect());
        for (node, uid, live) in wrong.into_iter().filter(|w| before.contains(&w.0)) {
            doubt.remove(&node);
            if live {
                // L'autre me croit là et ne se représentera pas : une liaison neuve remet les deux d'accord.
                net.hang_up(&node);
                self.look_for(std::slice::from_ref(&uid));
            } else {
                st.online_nodes.remove(&node);
                st.on_disconnected(&uid, &node);
            }
        }
    }

    /// Avec Tor : l'adresse ordinaire de MES relais, si leur `.onion` ne répond plus. Jamais en mode fantôme.
    async fn note_backups(&self) {
        let st = self.st.lock().await;
        let on = self.tor_proxy.is_some() && !st.settings.ghost_mode;
        net::set_backups(st.relays.iter().filter(|_| on).filter_map(|r| RelayDesc::parse(&r.desc)));
    }

    /// Cherche régulièrement à joindre les personnes hors ligne, et vide les files.
    async fn sweep_loop(self: Arc<Self>) {
        loop {
            let (who, pending, called) = {
                let st = self.st.lock().await;
                // Pendant qu'un appel sonne, on n'attend pas entre deux essais.
                let called = st.voice.mine.as_ref().filter(|m| now_ms() - m.me.joined_at < 60_000).map(|m| st.recipients(&m.chan)).unwrap_or_default();
                let own = st.own_keys();
                (
                    st.everyone().into_iter().filter(|u| st.is_known_by(u)).flat_map(|u| st.queues(&u)).chain(own).filter(|k| !st.is_up(k) || st.nap_due(k)).collect::<Vec<_>>(),
                    st.outbox.keys().cloned().collect::<Vec<_>>(),
                    called,
                )
            };
            for uid in who.into_iter().filter(|k| called.iter().any(|u| u == devices::uid_of(k)) || !self.in_backoff(k)) {
                self.seek(uid);
            }
            for uid in pending {
                self.kick(uid);
            }
            self.deposit_files().await;
            self.close_doors().await;
            self.wake.notify_one();
            tokio::select! {
                _ = self.pause(Duration::from_secs(10), SWEEP_REST) => {}
                _ = self.look.notified() => {}
            }
        }
    }

    fn fetch_files(self: &Arc<Self>, ids: Vec<String>, at_once: usize) {
        for id in ids {
            let key = format!("file:{id}");
            if self.in_backoff(&key) {
                continue;
            }
            // La place est prise avant de lancer : sinon tous partiraient avant que le premier se compte.
            {
                let mut d = self.downloading.lock().unwrap();
                if d.len() >= at_once {
                    return;
                }
                if !d.insert(id.clone()) {
                    continue;
                }
            }
            self.backoff.lock().unwrap().insert(key, (Instant::now() + Duration::from_secs(8), 0));
            // Abonné avant de partir : une annulation immédiate n'est pas manquée.
            let stop = self.cancel.subscribe();
            let me = self.clone();
            self.spawn(async move {
                let _ = me.download_held(&id, stop).await;
                me.st.lock().await.wake.notify_one(); // une place se libère
            });
        }
    }

    // ------------------------------------------------------------ horloge

    async fn tick_loop(self: Arc<Self>) {
        let mut n = 0u64;
        let (mut was_up, mut looked, mut doubt, mut silent) = (false, None::<Instant>, HashSet::new(), HashMap::new());
        loop {
            self.pause(Duration::from_secs(1), TICK_REST).await;
            n += 1;
            // Mon relais revient (PC démarré avant le réseau, coupure, sortie de veille). Un relais qui clignote
            // ne relance pas tout à chaque fois.
            let up = self.net().relay_connected();
            if up && !was_up && looked.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
                // encore trop tôt : au prochain tour
            } else {
                if up && !was_up {
                    looked = Some(Instant::now());
                    self.look_again();
                }
                was_up = up;
            }
            if n % 2 == 0 {
                self.check_presence(&mut doubt, &mut silent).await;
            }
            if n % 5 == 0 {
                self.note_backups().await;
            }
            self.call_tick().await;
            self.st.lock().await.own_housekeeping();
            if n % 3 == 0 {
                self.update_conn_state().await;
            }
            if n % 5 == 0 {
                let mut st = self.st.lock().await;
                st.housekeeping();
                st.remind_events(now_ms());
                // Pas tout de suite au démarrage : la suppression d'une carte décidée par un autre
                // pendant mon absence doit avoir le temps d'arriver.
                if n >= 15 {
                    st.open_due_capsules(now_ms());
                }
            }
            if n == 30 || n % 3600 == 0 {
                let mut st = self.st.lock().await;
                st.slow_housekeeping();
                st.sweep_brief(now_ms());
            }
            if n % 30 == 0 {
                self.net().drop_foreign_relays().await;
            }
            if n % 30 == 0 && self.net().local_addrs().len() > 1 {
                self.update_direct().await;
            }
        }
    }

    async fn update_conn_state(&self) {
        let (none, someone) = {
            let st = self.st.lock().await;
            (st.relays.is_empty(), !st.online_nodes.is_empty())
        };
        let s = if none || self.net().relay_connected() {
            "online"
        } else if self.started.elapsed() < Duration::from_secs(12) {
            "connecting"
        } else if someone {
            "relay_unreachable"
        } else {
            "offline"
        };
        let mut cur = self.conn_state.lock().unwrap();
        if *cur != s {
            *cur = s;
            let _ = self.events.send(CoreEvent::Connection { state: s });
        }
    }

    pub fn connection_state(&self) -> &'static str {
        *self.conn_state.lock().unwrap()
    }

    // ------------------------------------------------------------ invitations

    /// Joint la personne derrière un code, et vérifie que ses clés sont bien celles du code.
    pub async fn open_invite(self: &Arc<Self>, code: &str) -> Res<(Uid, Invite, InviteResult)> {
        let inv = Invite::decode(code).map_err(|_| Fail::from("invite_invalid"))?;
        if inv.fingerprint == self.st.lock().await.fingerprint() {
            return Err("invite_mine".into());
        }
        if inv.is_expired(now_ms() as u64 / 1000) {
            return Err("invite_expired".into());
        }
        let direct: Vec<String> = inv.relays.iter().filter_map(|r| r.strip_prefix("direct:")).map(String::from).collect();
        let relays: Vec<String> = inv.relays.iter().filter(|r| !r.starts_with("direct:")).cloned().collect();
        // Créé sans relais : il ne contient qu'une adresse du réseau de la maison.
        let inv_is_local = relays.is_empty();
        self.expect(&inv.node_id).await;
        let net = self.net();
        net.add_peer(inv.node_id, &relays, &direct).await;
        net.refresh(inv.node_id, &encode(&PeerRequest::Noise(Vec::new()))?).await;
        let req = encode(&PeerRequest::GetBundle { invite: inv.id() })?;
        // Le premier contact avec un nouveau relais prend quelques secondes, parfois une minute par Tor.
        let give_up = Instant::now() + Duration::from_secs(if inv_is_local { 4 } else if self.tor_proxy.is_some() { 150 } else { 30 });
        let reply = loop {
            match net.request(inv.node_id, &req).await {
                Ok(r) => break r,
                Err(_) if Instant::now() < give_up => tokio::time::sleep(Duration::from_secs(1)).await,
                Err(_) => return Err(if inv_is_local { "invite_local" } else { "peer_unreachable" }.into()),
            }
        };
        let PeerReply::Bundle { bundle, .. } = decode(&reply)? else {
            return Err("invite_dead".into());
        };
        let bundle = PrekeyBundle::from_bytes(&bundle)?;
        inv.verify_bundle(&bundle).map_err(|_| Fail::from("invite_invalid"))?;
        let (tx, rx) = oneshot::channel();
        let uid = {
            let mut st = self.st.lock().await;
            let uid = st.learn_bundle(&bundle, relays, direct)?;
            // On se présente à chaque code ouvert : l'autre a pu redémarrer et oublier une présentation sans suite.
            if let Some(c) = st.contacts.get_mut(&uid) {
                c.rec.sent_rev = 0;
            }
            st.regreet(&uid, &inv.node_id);
            st.opening.insert(uid.clone(), Instant::now());
            // La connexion s'est ouverte avant qu'on sache à qui elle mène. L'autre me connaît peut-être déjà
            // (codes essayés dans les deux sens) et ne se présentera pas de nouveau : c'est à moi de le noter.
            if st.online_nodes.contains(&inv.node_id) && st.contacts.get(&uid).is_some_and(|c| !c.online) {
                st.on_connected(&uid, inv.node_id);
            }
            st.greet(&uid);
            st.invite_waiters.insert(inv.id(), tx);
            let proof = inv.request_proof(&st.identity.public());
            st.enqueue_inviter(&uid, &inv, &AppPayload::InviteOpen { invite: inv.id(), proof });
            uid
        };
        let wait = Duration::from_secs(if self.tor_proxy.is_some() { 60 } else { 20 });
        let r = tokio::time::timeout(wait, rx).await.map_err(|_| Fail::from("peer_unreachable"))?.map_err(|_| Fail::from("peer_unreachable"))?;
        Ok((uid, inv, r))
    }

    pub async fn preview_invite(self: &Arc<Self>, code: &str) -> Res<InvitePreview> {
        let (uid, inv, r) = self.open_invite(code).await?;
        let (server, used) = match r {
            InviteResult::Ok { server } => (server, false),
            // Mon propre passage : ce n'est pas quelqu'un d'autre qui a pris le code.
            InviteResult::Used if self.st.lock().await.contacts.get(&uid).is_some_and(|c| c.rec.invite.is_some_and(|i| i.0 == inv.id())) => return Err("invite_again".into()),
            InviteResult::Used => (None, true),
            r => return Err(social::refusal(&r).into()),
        };
        {
            // Avatar et icône, si on ne les a pas (deux secondes au plus).
            let mut st = self.st.lock().await;
            let mut want: Vec<AssetHash> = st.contacts.get(&uid).map(|c| profile_assets(&c.card.profile)).unwrap_or_default();
            want.extend(server.iter().filter_map(|s| s.icon));
            want.retain(|h| !st.assets.contains(h));
            if !want.is_empty() {
                st.preview_assets.extend(want.iter().copied());
                st.enqueue_any(&uid, &AppPayload::AssetRequest(want.clone()));
                drop(st);
                for _ in 0..20 {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    if self.st.lock().await.assets.is_superset(&want.iter().copied().collect()) {
                        break;
                    }
                }
            }
        }
        let st = self.st.lock().await;
        let c = st.contacts.get(&uid).ok_or(Fail::from("offline"))?;
        let p = &c.card.profile;
        let have = |h: &Option<AssetHash>| h.as_ref().filter(|h| st.assets.contains(*h)).map(view::asset_ref);
        Ok(InvitePreview {
            kind: if matches!(inv.target, declined_crypto::InviteTarget::Friend) { InviteKind::Friend } else { InviteKind::Server },
            inviter: InviterPreview {
                user_id: uid.clone(),
                username: p.username.clone(),
                tag: tag_of(&uid),
                homonym: st.homonym(&uid),
                display_name: p.display_name.clone(),
                avatar: have(&p.avatar),
            },
            server: server.map(|s| crate::model::ServerPreview { icon: have(&s.icon), id: s.id, name: s.name, member_count: s.member_count }),
            verification_words: st.words(&uid)?,
            expires_at: (inv.expires_at != 0).then_some(inv.expires_at as i64 * 1000),
            already_used: used,
        })
    }

    /// Sans relais à soi, on adopte celui de la personne qui nous invite.
    async fn adopt_relay(&self, uid: &str, inv: &Invite) -> Res<()> {
        let desc = inv.relays.iter().filter(|r| !r.starts_with("direct:")).find_map(|r| RelayDesc::parse(r));
        let mut st = self.st.lock().await;
        if let (true, Some(d)) = (st.relays.is_empty(), desc) {
            let label = format!("Relais de {}", st.name_of(uid));
            st.relays.push(RelayRec { desc: d.to_string(), label, mailbox: None });
            st.store.put("relays", &st.relays)?;
            st.store.put("relay_from", &(d.to_string(), uid))?;
            st.direct.clear();
            st.refresh_card()?;
            drop(st);
            self.net().insert_relay(&d).await;
        }
        Ok(())
    }

    pub async fn request_friend(self: &Arc<Self>, code: &str) -> Res<User> {
        let (uid, inv, r) = self.open_invite(code).await?;
        match r {
            InviteResult::Ok { .. } => {}
            r => return Err(social::refusal(&r).into()),
        }
        self.adopt_relay(&uid, &inv).await?;
        let mut st = self.st.lock().await;
        st.send_friend_request(&uid, &inv)?;
        st.mark_verified(&uid);
        st.view_user(&uid).ok_or("personne inconnue".into())
    }

    pub async fn join_server(self: &Arc<Self>, code: &str) -> Res<Server> {
        let (uid, inv, r) = self.open_invite(code).await?;
        let server = match r {
            InviteResult::Ok { server: Some(s) } => s,
            r => return Err(social::refusal(&r).into()),
        };
        self.adopt_relay(&uid, &inv).await?;
        // Le refus peut encore venir maintenant (bannissement, serveur complet…) : on l'écoute aussi.
        let (tx, mut refused) = oneshot::channel();
        {
            let mut st = self.st.lock().await;
            if let Some(s) = st.view_server(&server.id) {
                return Ok(s);
            }
            st.invite_waiters.insert(inv.id(), tx);
            st.keep(&uid);
            st.joining.insert(server.id.clone(), uid.clone());
            st.mark_verified(&uid); // ses mots viennent d'être comparés, pas ceux des autres membres
            let proof = inv.request_proof(&st.identity.public());
            st.enqueue_inviter(&uid, &inv, &AppPayload::ServerJoin { invite: inv.id(), proof });
        }
        for _ in 0..200 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let mut st = self.st.lock().await;
            if let Some(s) = st.view_server(&server.id) {
                return Ok(s);
            }
            if let Ok(r) = refused.try_recv() {
                st.joining.remove(&server.id);
                return Err(social::refusal(&r).into());
            }
        }
        self.st.lock().await.invite_waiters.remove(&inv.id());
        Err("Ta demande est partie. Le serveur apparaîtra dès que la personne qui t'invite l'aura reçue.".into())
    }

    // ------------------------------------------------------------ appels

    async fn accept_call(self: Arc<Self>, from: NodeId, conn: Connection) {
        for _ in 0..50 {
            let uid = self.st.lock().await.call_uid(&from);
            if let Some(uid) = uid.filter(|u| self.hub.lock().unwrap().peers.contains_key(u)) {
                return self.attach_call(uid, conn);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        conn.close(1u32.into(), b"");
    }

    fn attach_call(self: &Arc<Self>, uid: Uid, conn: Connection) {
        voice::media::attach(&self.hub, &uid, conn);
    }

    /// Établit et surveille les liaisons de l'appel en cours.
    async fn call_tick(self: &Arc<Self>) {
        let mut changed = false;
        let mut dial = Vec::new();
        let dialable = {
            let mut st = self.st.lock().await;
            for n in st.voice.closing.drain(..) {
                tokio::spawn(async move { n.shutdown().await });
            }
            changed |= self.passage_tick(&mut st);
            if st.voice.mine.is_none() {
                return;
            }
            st.film_tick();
            st.call_targets()
        };
        for (uid, p) in self.hub.lock().unwrap().peers.iter_mut() {
            match p.conn.as_ref().filter(|c| c.close_reason().is_none()) {
                None => {
                    p.direct = false;
                    if let Some(via) = dialable.get(uid) {
                        dial.push((uid.clone(), via.clone()));
                    }
                }
                Some(c) => p.direct = p.fits(c, net::is_direct),
            }
            if p.direct {
                p.since = Instant::now();
            }
            // Tant que quelque chose arrive de cette personne, il y a bien une liaison.
            let bad = !p.direct && p.since.elapsed() > Duration::from_secs(12) && p.got.is_none_or(|t| t.elapsed() > Duration::from_secs(6));
            changed |= bad != p.warned;
            p.warned = bad;
        }
        for (uid, via) in dial {
            if !self.dialing.lock().unwrap().insert(uid.clone()) {
                continue;
            }
            let me = self.clone();
            tokio::spawn(async move {
                match me.dial_call(&uid, via).await {
                    Ok(c) => me.attach_call(uid.clone(), c),
                    Err(e) => {
                        tracing::debug!("appel : {e}");
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                }
                me.dialing.lock().unwrap().remove(&uid);
            });
        }
        if changed {
            let st = self.st.lock().await;
            if let Some(m) = &st.voice.mine {
                st.emit_voice(&m.chan);
                st.emit_call();
            }
        }
    }

    // ------------------------------------------------------------ quitter le compte

    /// Cet appareil part de lui-même. Le principal l'apprend tout de suite s'il répond, sinon par sa boîte aux
    /// lettres ; l'effacement ici n'attend pas plus de dix secondes.
    pub async fn leave_account(self: &Arc<Self>) -> Res<()> {
        {
            let mut st = self.st.lock().await;
            if st.is_main() {
                return Err("L'appareil principal ne peut pas quitter le compte. Pour tout effacer ici, utilise le bouton panique.".into());
            }
            let main = st.main_node();
            st.tell(&main, &declined_proto::account::OwnMsg::Leave, true);
        }
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let st = self.st.lock().await;
            let key = devices::device_addr(&st.me, &st.main_node());
            if st.outbox.get(&key).is_none_or(|q| q.iter().all(|i| i.deposited.is_some())) {
                break;
            }
        }
        self.st.lock().await.order_erase(own::Erase::Removed)
    }

    /// Efface tout ici, sans rien ordonner aux autres : mes amis gardent nos conversations, et mes autres
    /// appareils aussi.
    pub async fn erase_here(self: Arc<Self>) -> Res<()> {
        {
            let mut st = self.st.lock().await;
            st.voice_leave();
            self.hub.lock().unwrap().peers.clear();
            st.store = Store::memory()?;
            st.capsules.clear();
        }
        for t in self.tasks.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            t.abort();
        }
        let dir = self.dir.clone();
        let wiped = tokio::task::spawn_blocking(move || crate::store::wipe_dir(&dir)).await.map_err(|e| Fail(e.to_string()))?;
        let me = self.clone();
        tokio::spawn(async move {
            // Sa boîte aux lettres ne sert plus à personne.
            if let Ok(Some(o)) = tokio::time::timeout(Duration::from_secs(1), async { me.owner.lock().await.take() }).await {
                let _ = tokio::time::timeout(Duration::from_secs(30), o.client.delete_mailbox(o.mailbox)).await;
            }
            me.net().shutdown().await;
        });
        wiped.map_err(|_| Fail::from("Certains fichiers résistent encore : redémarre l'appareil, puis relance l'appli."))
    }

    // ------------------------------------------------------------ panique

    /// Efface tout ici, puis fait partir les ordres d'effacement chez les autres. Les ordres
    /// sont chiffrés d'abord (quelques millisecondes) ; l'effacement local n'attend pas le réseau.
    /// Un autre de mes appareils l'a demandé : même chose, ceux qui ne connaissent que celui-ci sont prévenus.
    pub async fn panic(self: Arc<Self>) -> Res<()> {
        let orders = {
            let mut st = self.st.lock().await;
            let o = st.panic_orders();
            self.hub.lock().unwrap().peers.clear();
            // La base se ferme : ses fichiers peuvent être effacés.
            st.store = Store::memory()?;
            st.capsules.clear();
            o
        };
        for t in self.tasks.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            t.abort();
        }
        let dir = self.dir.clone();
        let wiped = tokio::task::spawn_blocking(move || crate::store::wipe_dir(&dir)).await.map_err(|e| Fail(e.to_string()))?;
        let me = self.clone();
        tokio::spawn(async move {
            let send = async {
                let mut set = tokio::task::JoinSet::new();
                for (_, node, mb, ct) in orders {
                    let me = me.clone();
                    set.spawn(async move {
                        let direct = async {
                            let f = encode(&PeerRequest::Pairwise(ct.clone())).ok()?;
                            let r = me.net().request(node, &f).await.ok()?;
                            matches!(decode(&r), Ok(PeerReply::Ack)).then_some(())
                        };
                        if direct.await.is_none() {
                            if let Some(mb) = mb {
                                let _ = me.deposit_raw(&mb, declined_crypto::random_id(), false, vec![ct]).await;
                            }
                        }
                    });
                }
                while set.join_next().await.is_some() {}
            };
            // En même temps que les ordres : joindre un absent peut durer, et l'appli être fermée entre-temps.
            let mailbox = async {
                if let Ok(Some(o)) = tokio::time::timeout(Duration::from_secs(1), async { me.owner.lock().await.take() }).await {
                    let _ = tokio::time::timeout(Duration::from_secs(30), o.client.delete_mailbox(o.mailbox)).await;
                }
            };
            tokio::join!(tokio::time::timeout(Duration::from_secs(45), send), mailbox).0.ok();
            me.net().shutdown().await;
        });
        wiped.map_err(|_| Fail::from("Certains fichiers résistent encore : redémarre le PC, puis relance l'appli."))
    }
}
