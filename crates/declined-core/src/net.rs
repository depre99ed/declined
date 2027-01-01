//! Transport pair-à-pair (iroh). Ne voit que des trames déjà chiffrées de bout en bout.
//!
//! - Aucun service tiers : seulement les relais configurés par l'utilisateur et ses contacts.
//!   Pas de DNS public de secours, pas de relais ni d'annuaire n0, pas d'UPnP (sauf `engine::passage`, sur demande).
//! - Une requête = un flux bidirectionnel QUIC : longueur (4 octets) + octets, dans chaque sens.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iroh::address_lookup::MemoryLookup;
use iroh::dns::{BoxIter, DnsError, DnsResolver, Resolver, TxtRecordData};
use iroh::endpoint::{presets, Connection, IncomingAddr, RecvStream, SendStream, WeakConnectionHandle};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey, TransportAddr};
use tokio::sync::{mpsc, oneshot, Semaphore};

use declined_proto::{wire::MAX_FRAME, ALPN_CALL, ALPN_FILE, ALPN_MSG};

use crate::engine::call_transport;

pub mod proxy;

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("réseau : {0}")]
    Other(String),
    #[error("trame trop grande")]
    TooLarge,
    #[error("délai dépassé")]
    Timeout,
}

fn err(e: impl std::fmt::Display) -> NetError {
    NetError::Other(e.to_string())
}

pub type NodeId = [u8; 32];

/// Ce qui arrive du réseau, pour la couche au-dessus.
#[derive(Debug)]
pub enum Inbound {
    /// Requête `declined/msg/1` d'un appareil (identifié par sa clé iroh, prouvée par TLS).
    Request { from: NodeId, bytes: Vec<u8>, reply: oneshot::Sender<Vec<u8>> },
    /// Connexion `declined/file/1` ou `declined/call/1`.
    Connection { from: NodeId, alpn: Vec<u8>, conn: Connection },
    Connected { node: NodeId },
    /// Une ancienne connexion est morte sans prévenir alors qu'une plus récente vit : son appli a redémarré.
    Restarted { node: NodeId },
    Disconnected { node: NodeId },
}

/// Relais : `https://nom.exemple#<jeton d'accès hexadécimal>#<adresse .onion>` (les deux derniers
/// facultatifs). Un relais sans aucun port ouvert n'a que sa `.onion` : `http://….onion#<jeton>`
/// (sans certificat : l'adresse est déjà la clé du relais, et Tor chiffre jusqu'à lui).
/// Deux amis, l'un par Tor et l'autre non, se retrouvent : c'est le même relais des deux côtés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayDesc {
    pub url: RelayUrl,
    pub token: Option<String>,
    /// Même relais, vu de Tor : préféré avec Tor, jamais utilisé sans.
    pub onion: Option<String>,
}

/// Essais seulement : certificat d'un relais local, qu'aucune autorité n'a signé.
#[cfg(test)]
pub static TEST_CA: std::sync::OnceLock<iroh::tls::CaTlsConfig> = std::sync::OnceLock::new();

fn test_ca(b: iroh::endpoint::Builder) -> iroh::endpoint::Builder {
    #[cfg(test)]
    if let Some(c) = TEST_CA.get() {
        return b.ca_tls_config(c.clone());
    }
    b
}

impl RelayDesc {
    pub fn parse(s: &str) -> Option<Self> {
        let mut parts = s.splitn(3, '#');
        let url = RelayUrl::from_str(parts.next()?).ok()?;
        let mut next = || parts.next().filter(|t| !t.is_empty()).map(str::to_string);
        let (token, onion) = (next(), next());
        if token.as_ref().is_some_and(|t| t.len() > 128 || !t.chars().all(|c| c.is_ascii_alphanumeric())) {
            return None;
        }
        if onion.as_ref().is_some_and(|o| !is_onion(o)) {
            return None;
        }
        Some(RelayDesc { url, token, onion })
    }

    /// Joignable seulement par Tor. Sans Tor, son nom ne doit même pas être cherché : la question DNS
    /// partirait en clair.
    pub fn tor_only(&self) -> bool {
        self.url.host_str().is_some_and(|h| h.trim_end_matches('.').ends_with(".onion"))
    }

    fn onion_name(&self) -> Option<&str> {
        self.onion.as_deref().or_else(|| self.url.host_str().filter(|_| self.tor_only()))
    }

    /// Le même relais, même annoncé sous une autre adresse : sa `.onion` est sa clé.
    pub fn same(&self, o: &RelayDesc) -> bool {
        self.url == o.url || self.onion_name().is_some() && self.onion_name() == o.onion_name()
    }

    /// Ce relais, connu par Tor seulement, avec l'adresse ordinaire que `o` lui donne. Le jeton reste le sien.
    pub fn with_address_of(&self, o: &RelayDesc) -> Option<RelayDesc> {
        (self.tor_only() && !o.tor_only() && o.url.scheme() == "https" && self.same(o)).then(|| RelayDesc { url: o.url.clone(), token: self.token.clone(), onion: self.onion_name().map(str::to_string) })
    }

    /// Adresse à utiliser, ou rien si ce relais est hors d'atteinte sans Tor.
    pub fn address(&self, tor: bool) -> Option<RelayUrl> {
        match &self.onion {
            Some(o) if tor => format!("http://{o}").parse().ok(),
            _ if self.tor_only() && !tor => None,
            _ => Some(self.url.clone()),
        }
    }

    pub fn config(&self, tor: bool) -> Option<RelayConfig> {
        let url = self.address(tor)?;
        // UDP 7842 : sert seulement à découvrir sa propre adresse publique (appels directs).
        // Jamais avec Tor : cette sonde partirait en direct.
        // Un tunnel Tailscale ne porte pas l'UDP : la sonde y attendrait pour rien.
        let tunnel = url.host_str().is_some_and(|h| h.trim_end_matches('.').ends_with(".ts.net"));
        let c = if url.scheme() == "https" && !tunnel && !tor { RelayConfig::from(url) } else { RelayConfig::new(url, None) };
        Some(match &self.token {
            Some(t) => c.with_auth_token(t.clone()),
            None => c,
        })
    }
}

impl std::fmt::Display for RelayDesc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.url)?;
        match (&self.token, &self.onion) {
            (t, Some(o)) => write!(f, "#{}#{o}", t.as_deref().unwrap_or_default()),
            (Some(t), None) => write!(f, "#{t}"),
            (None, None) => Ok(()),
        }
    }
}

/// Sans la sonde UDP qui sert à découvrir sa propre adresse publique.
fn discreet(mut c: RelayConfig, hidden: bool) -> RelayConfig {
    if hidden {
        c.quic = None;
    }
    c
}

pub use declined_relay::common::is_onion;

/// `.onion` de mes relais → leur adresse ordinaire (nom, port). Rempli seulement avec les relais que j'ai
/// choisis : l'adresse qu'un ami annonce pour « mon » relais n'y entre jamais, elle recevrait mon jeton.
static BACKUPS: Mutex<Vec<(String, (String, u16))>> = Mutex::new(Vec::new());

pub fn set_backups(relays: impl Iterator<Item = RelayDesc>) {
    let v = relays
        .filter(|d| d.url.scheme() == "https" && !d.tor_only())
        .filter_map(|d| Some((d.onion.clone()?, (d.url.host_str()?.trim_end_matches('.').to_string(), d.url.port_or_known_default()?))))
        .collect();
    *BACKUPS.lock().unwrap() = v;
}

/// Par où passer, toujours à travers Tor, quand cette `.onion` ne répond pas.
pub fn backup_of(onion: &str) -> Option<(String, u16)> {
    BACKUPS.lock().unwrap().iter().find(|(o, _)| o == onion).map(|(_, b)| b.clone())
}

/// Adresse du proxy Tor avec un nom au hasard : ce qui porte un autre nom prend d'autres circuits, et le
/// relais ne peut pas rapprocher mon appareil de mes dépôts par une adresse de sortie commune.
pub fn tor_identity(proxy: &str) -> String {
    proxy.replacen("://", &format!("://{}@", hex::encode(rand::random::<[u8; 8]>())), 1)
}

#[derive(Debug, Clone)]
struct NoDns;

type DnsFut<T> = std::pin::Pin<Box<dyn Future<Output = Result<BoxIter<T>, DnsError>> + Send + 'static>>;

impl Resolver for NoDns {
    fn lookup_ipv4(&self, _: String) -> DnsFut<std::net::Ipv4Addr> {
        Box::pin(async { Err(n0_error::e!(DnsError::NxDomain)) })
    }
    fn lookup_ipv6(&self, _: String) -> DnsFut<std::net::Ipv6Addr> {
        Box::pin(async { Err(n0_error::e!(DnsError::NxDomain)) })
    }
    fn lookup_txt(&self, _: String) -> DnsFut<TxtRecordData> {
        Box::pin(async { Err(n0_error::e!(DnsError::NxDomain)) })
    }
    fn clear_cache(&self) {}
    fn reset(&self) -> Box<dyn Resolver> {
        Box::new(NoDns)
    }
}

/// Avec Tor, aucune question DNS ne doit sortir du PC : c'est Tor qui résout les noms.
pub fn dns(tor: bool) -> DnsResolver {
    if tor {
        return DnsResolver::custom(NoDns);
    }
    DnsResolver::builder().with_system_defaults().disable_fallback().build()
}

#[derive(Default, Clone)]
pub struct NetOptions {
    pub relays: Vec<RelayDesc>,
    /// Proxy HTTP CONNECT local menant à Tor : plus aucune connexion directe, tout passe par
    /// les relais à travers Tor.
    pub tor_proxy: Option<String>,
    /// Sans Tor, cache mon adresse IP aux autres : aucune prise UDP, tout passe par les relais.
    pub hidden: bool,
    /// Avec Tor : les relais ne sont joints que par Tor, mais l'appareil garde ses prises UDP. Une liaison
    /// commence par le relais puis passe en direct dès que les deux PC se trouvent, si l'autre l'accepte
    /// aussi. Montre mon adresse aux personnes à qui je parle, jamais au relais.
    pub open: bool,
    /// Appareils refusés dès la première arrivée.
    pub barred: HashSet<NodeId>,
    /// Port UDP à reprendre (0 : au hasard). Sans relais, mes contacts me retrouvent à ma dernière adresse.
    pub port: u16,
}

/// Taille maximale d'une requête d'un appareil qu'on ne connaît pas encore.
pub const MAX_STRANGER_FRAME: usize = 128 << 10;
/// Requêtes traitées en même temps par connexion, connexions par appareil, arrivées simultanées.
const MAX_STREAMS: usize = 8;
const MAX_CONNS: usize = 8;
const MAX_INCOMING: usize = 128;
/// Un relais qui n'est pas le mien n'est gardé que le temps de joindre son propriétaire.
const FOREIGN_RELAY_LIFE: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Shared {
    conns: HashMap<EndpointId, Vec<Connection>>,
    /// Appareils de mes contacts : eux seuls peuvent envoyer de grosses requêtes.
    trusted: HashSet<NodeId>,
    own_relays: HashSet<RelayUrl>,
    foreign_relays: HashMap<RelayUrl, Instant>,
    /// Dernier échange par la liaison de messages de chacun.
    active: HashMap<EndpointId, Instant>,
    /// Appareils à qui ma porte est fermée (voir `engine/doors.rs`).
    barred: HashSet<NodeId>,
    /// Liaisons de fichiers et d'appels en cours, sans les garder ouvertes.
    others: Vec<(NodeId, WeakConnectionHandle)>,
}

impl Shared {
    fn is_barred(&self, node: &NodeId) -> bool {
        self.barred.contains(node)
    }

    fn note_other(&mut self, node: NodeId, conn: &Connection) {
        self.others.retain(|(_, w)| w.upgrade().is_some_and(|c| c.close_reason().is_none()));
        self.others.push((node, conn.weak_handle()));
    }
}

type Conns = Arc<Mutex<Shared>>;

#[derive(Clone)]
pub struct Net {
    ep: Endpoint,
    lookup: MemoryLookup,
    conns: Conns,
    tx: mpsc::Sender<Inbound>,
    tor: bool,
    hidden: bool,
    open: bool,
}

/// Versions d'essai : l'appli n'écoute que sur ce PC, sinon Windows ouvre une demande de pare-feu à chaque
/// compilation (rien de tel sur Android). `DECLINED_RESEAU=1` rouvre le réseau. Sans effet sur la version publiée.
pub(crate) fn loopback() -> bool {
    cfg!(all(debug_assertions, not(target_os = "android"))) && std::env::var_os("DECLINED_RESEAU").is_none()
}

fn local_only(b: iroh::endpoint::Builder) -> iroh::endpoint::Builder {
    if loopback() {
        b.clear_ip_transports().bind_addr((std::net::Ipv4Addr::LOCALHOST, 0)).expect("adresse locale")
    } else {
        b
    }
}

/// Le premier circuit vers une `.onion` peut prendre une dizaine de secondes ; les suivants le réutilisent.
pub fn connect_timeout(tor: bool) -> Duration {
    Duration::from_secs(if tor { 25 } else { 10 })
}

impl Net {
    pub async fn start(device_secret: [u8; 32], opt: NetOptions) -> Result<(Net, mpsc::Receiver<Inbound>), NetError> {
        let lookup = MemoryLookup::new();
        let map = RelayMap::empty();
        let tor = opt.tor_proxy.is_some();
        assert!(tor || !opt.open);
        let hidden = opt.hidden && !tor;
        for c in opt.relays.iter().filter_map(|r| r.config(tor)).map(|c| discreet(c, hidden)) {
            map.insert(c.url.clone(), Arc::new(c));
        }
        // Toujours « Custom », même vide : un relais peut être ajouté plus tard.
        let build = || local_only(test_ca(Endpoint::builder(presets::Minimal)))
            .secret_key(SecretKey::from_bytes(&device_secret))
            .alpns(vec![ALPN_MSG.to_vec(), ALPN_FILE.to_vec(), ALPN_CALL.to_vec()])
            .relay_mode(RelayMode::Custom(map.clone()))
            .clear_address_lookup()
            .address_lookup(lookup.clone())
            .transport_config(call_transport())
            .net_report_config(declined_relay::common::net_report_config())
            .dns_resolver(dns(tor));
        let mut b = build();
        if let Some(p) = &opt.tor_proxy {
            if !opt.open {
                b = b.clear_ip_transports();
            }
            b = b.proxy_url(tor_identity(p).parse().map_err(err)?);
        } else if hidden {
            b = b.clear_ip_transports();
        } else if opt.port != 0 && loopback() {
            b = b.clear_ip_transports().bind_addr((std::net::Ipv4Addr::LOCALHOST, opt.port)).map_err(err)?;
        } else if opt.port != 0 {
            b = b.bind_addr((std::net::Ipv4Addr::UNSPECIFIED, opt.port)).map_err(err)?;
        }
        let ep = match b.bind().await {
            Ok(ep) => ep,
            // Port repris par un autre programme : un autre fera l'affaire.
            Err(_) if opt.port != 0 && !tor && !hidden => build().bind().await.map_err(err)?,
            Err(e) => return Err(err(e)),
        };
        let (tx, rx) = mpsc::channel(64);
        let shared = Shared { own_relays: opt.relays.iter().filter_map(|r| r.address(tor)).collect(), barred: opt.barred, ..Default::default() };
        let net = Net { ep, lookup, conns: Arc::new(Mutex::new(shared)), tx, tor, hidden, open: opt.open };
        net.spawn_accept_loop();
        net.spawn_home_relay_loop();
        Ok((net, rx))
    }

    pub fn node_id(&self) -> NodeId {
        *self.ep.id().as_bytes()
    }

    pub fn is_tor(&self) -> bool {
        self.tor
    }

    /// Les autres ne voient jamais mon adresse IP.
    pub fn is_hidden(&self) -> bool {
        self.tor && !self.open || self.hidden
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.ep
    }

    /// Adresses locales (réseau domestique), pour les invitations quand aucun relais n'existe.
    pub fn local_addrs(&self) -> Vec<SocketAddr> {
        self.ep.addr().addrs.iter().filter_map(|t| if let TransportAddr::Ip(s) = t { Some(*s) } else { None }).collect()
    }

    /// Mémorise comment joindre un appareil. Les relais inconnus sont ajoutés avec leur jeton.
    pub async fn add_peer(&self, node: NodeId, relays: &[String], direct: &[String]) {
        let Ok(id) = EndpointId::from_bytes(&node) else { return };
        let mut addr = EndpointAddr::new(id);
        for r in relays.iter().filter_map(|r| RelayDesc::parse(r)?.config(self.tor)).map(|c| discreet(c, self.hidden)) {
            let url = r.url.clone();
            let mine = {
                let mut c = self.conns.lock().unwrap();
                let mine = c.own_relays.contains(&url);
                if !mine {
                    c.foreign_relays.insert(url.clone(), Instant::now());
                }
                mine
            };
            if !mine {
                self.ep.insert_relay(url.clone(), Arc::new(r)).await;
            }
            addr = addr.with_relay_url(url);
        }
        if !self.is_hidden() {
            for d in direct.iter().filter_map(|d| d.parse::<SocketAddr>().ok()) {
                addr = addr.with_ip_addr(d);
            }
        }
        self.lookup.set_endpoint_info(addr);
    }

    /// Autorise (ou non) un appareil à envoyer de grosses requêtes.
    pub fn trust(&self, node: NodeId, yes: bool) {
        let mut c = self.conns.lock().unwrap();
        if yes {
            c.trusted.insert(node);
        } else {
            c.trusted.remove(&node);
        }
    }

    /// Appareils à refuser désormais. Leurs liaisons en cours sont coupées, fichiers et appels compris.
    pub fn bar(&self, nodes: HashSet<NodeId>) {
        let cut: Vec<Connection> = {
            let mut c = self.conns.lock().unwrap();
            if c.barred == nodes {
                return;
            }
            let fresh: HashSet<NodeId> = nodes.difference(&c.barred).copied().collect();
            c.barred = nodes;
            let msgs = c.conns.iter().filter(|(id, _)| fresh.contains(id.as_bytes())).flat_map(|(_, v)| v.clone());
            msgs.chain(c.others.iter().filter(|(n, _)| fresh.contains(n)).filter_map(|(_, w)| w.upgrade())).collect()
        };
        for c in cut {
            c.close(1u32.into(), b"");
        }
    }

    /// Oublie les relais des autres dès qu'ils ne servent plus : rester connecté chez eux leur
    /// montrerait quand je suis là.
    pub async fn drop_foreign_relays(&self) {
        let old: Vec<RelayUrl> = {
            let mut c = self.conns.lock().unwrap();
            let used: HashSet<RelayUrl> = c
                .conns
                .values()
                .flatten()
                .filter(|c| c.close_reason().is_none())
                .flat_map(|c| c.paths().iter().filter_map(|p| if let TransportAddr::Relay(u) = p.remote_addr() { Some(u.clone()) } else { None }).collect::<Vec<_>>())
                .collect();
            let old: Vec<_> = c.foreign_relays.iter().filter(|(u, t)| t.elapsed() > FOREIGN_RELAY_LIFE && !used.contains(*u)).map(|(u, _)| u.clone()).collect();
            c.foreign_relays.retain(|u, _| !old.contains(u));
            old
        };
        for u in old {
            self.ep.remove_relay(&u).await;
        }
    }

    /// Mon relais. Sans effet s'il n'est joignable que par Tor et que Tor est coupé.
    pub async fn insert_relay(&self, d: &RelayDesc) {
        let Some(r) = d.config(self.tor).map(|c| discreet(c, self.hidden)) else { return };
        {
            let mut c = self.conns.lock().unwrap();
            c.own_relays.insert(r.url.clone());
            c.foreign_relays.remove(&r.url);
        }
        self.ep.insert_relay(r.url.clone(), Arc::new(r)).await;
    }

    /// Téléphone au repos : sans la sonde UDP, qui entretient une deuxième liaison avec mes relais. Celle qui porte les
    /// messages n'est pas touchée. La sonde déjà ouverte s'éteint à la mesure suivante (5 min au plus).
    pub async fn probe(&self, relays: &[RelayDesc], on: bool) {
        for r in relays.iter().filter_map(|d| d.config(self.tor)).filter(|c| c.quic.is_some() && !self.hidden) {
            self.ep.insert_relay(r.url.clone(), Arc::new(discreet(r, !on))).await;
        }
    }

    pub async fn remove_relay(&self, d: &RelayDesc) {
        let Some(url) = d.address(self.tor) else { return };
        self.conns.lock().unwrap().own_relays.remove(&url);
        self.ep.remove_relay(&url).await;
    }

    /// Au moins un relais répond-il ?
    pub fn relay_connected(&self) -> bool {
        use iroh::Watcher;
        self.ep.home_relay_status().get().iter().any(|s| s.is_connected())
    }

    /// Le relais répond, mais refuse le jeton présenté (faux, expiré, ou celui d'avant).
    pub fn relay_denied(&self) -> bool {
        use iroh::Watcher;
        self.ep.home_relay_status().get().iter().any(|s| s.auth_denied_reason().is_some())
    }

    pub fn home_relays(&self) -> Vec<RelayUrl> {
        self.ep.addr().addrs.iter().filter_map(|t| if let TransportAddr::Relay(u) = t { Some(u.clone()) } else { None }).collect()
    }

    fn live(&self, id: &EndpointId) -> Option<Connection> {
        let mut c = self.conns.lock().unwrap();
        let v = c.conns.get_mut(id)?;
        v.retain(|c| c.close_reason().is_none());
        v.last().cloned()
    }

    /// Par où passent en ce moment les données vers cet appareil : genre, adresse, aller-retour (ms).
    pub fn path_to(&self, node: &NodeId) -> Option<(&'static str, String, Option<u32>)> {
        let id = EndpointId::from_bytes(node).ok()?;
        let conn = self.conns.lock().unwrap().conns.get(&id)?.iter().rev().find(|c| c.close_reason().is_none()).cloned()?;
        let paths = conn.paths();
        let p = paths.iter().find(|p| p.is_selected()).or_else(|| paths.iter().next())?;
        Some(match p.remote_addr() {
            TransportAddr::Relay(u) => (if u.host_str().is_some_and(|h| h.trim_end_matches('.').ends_with(".onion")) || self.is_tor() { "tor" } else { "relay" }, u.to_string(), rtt_ms(&conn)),
            TransportAddr::Ip(a) => ("direct", a.to_string(), rtt_ms(&conn)),
            _ => ("other", String::new(), rtt_ms(&conn)),
        })
    }

    pub fn is_connected(&self, node: &NodeId) -> bool {
        EndpointId::from_bytes(node).ok().and_then(|id| self.live(&id)).is_some()
    }

    /// Appareils reliés avec qui rien ne s'est dit depuis `quiet`.
    pub fn quiet_nodes(&self, quiet: Duration) -> Vec<NodeId> {
        let c = self.conns.lock().unwrap();
        let live = c.conns.iter().filter(|(_, v)| v.iter().any(|c| c.close_reason().is_none())).map(|(id, _)| id);
        live.filter(|id| c.active.get(*id).is_none_or(|t| t.elapsed() >= quiet)).map(|id| *id.as_bytes()).collect()
    }

    /// Ferme les liaisons de messages avec cet appareil (un appel en cours a la sienne, à part).
    pub fn hang_up(&self, node: &NodeId) {
        let Ok(id) = EndpointId::from_bytes(node) else { return };
        for c in self.conns.lock().unwrap().conns.get(&id).into_iter().flatten() {
            c.close(1u32.into(), b"");
        }
    }

    /// Nouvelle connexion (fichiers, appels).
    pub async fn dial(&self, node: NodeId, alpn: &[u8]) -> Result<Connection, NetError> {
        let id = EndpointId::from_bytes(&node).map_err(err)?;
        // Ni fichier ni appel vers quelqu'un que je refuse : ma liaison lui montrerait mon adresse.
        if alpn != ALPN_MSG && self.conns.lock().unwrap().is_barred(&node) {
            return Err(NetError::Other("personne refusée".into()));
        }
        let addr = self.lookup.get_endpoint_info(id).map(|i| i.into_endpoint_addr()).unwrap_or_else(|| EndpointAddr::new(id));
        if addr.addrs.is_empty() {
            return Err(NetError::Other(if self.tor { "adresse inconnue" } else { "adresse inconnue, ou joignable seulement par Tor" }.into()));
        }
        let fut = async {
            // Pendant que le circuit Tor vers mon relais se fait, les premiers paquets se perdraient, et QUIC
            // espace de plus en plus ses nouveaux essais : on attend d'avoir mon relais pour commencer. Pas
            // plus de 10 s : l'autre peut être joignable par le sien.
            let asked = Instant::now();
            let mine = !self.conns.lock().unwrap().own_relays.is_empty();
            while (self.tor || self.hidden) && mine && !self.relay_connected() && asked.elapsed() < Duration::from_secs(10) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            self.ep.connect(addr, alpn).await.map_err(err)
        };
        let conn = tokio::time::timeout(connect_timeout(self.tor), fut).await.map_err(|_| NetError::Timeout)??;
        if alpn != ALPN_MSG {
            self.conns.lock().unwrap().note_other(node, &conn);
        }
        Ok(conn)
    }

    /// Ouvre (ou réutilise) la connexion de messages avec un appareil.
    pub async fn connect(&self, node: NodeId) -> Result<(), NetError> {
        let id = EndpointId::from_bytes(&node).map_err(err)?;
        if self.live(&id).is_some() {
            return Ok(());
        }
        let conn = self.dial(node, ALPN_MSG).await?;
        register(&self.conns, &self.tx, conn);
        Ok(())
    }

    /// Envoie une requête et attend la réponse.
    pub async fn request(&self, node: NodeId, bytes: &[u8]) -> Result<Vec<u8>, NetError> {
        if bytes.len() > MAX_FRAME {
            return Err(NetError::TooLarge);
        }
        self.connect(node).await?;
        let id = EndpointId::from_bytes(&node).map_err(err)?;
        let conn = self.live(&id).ok_or(NetError::Other("connexion perdue".into()))?;
        self.conns.lock().unwrap().active.insert(id, Instant::now());
        let fut = async {
            let (mut send, mut recv) = conn.open_bi().await.map_err(err)?;
            write_frame(&mut send, bytes).await?;
            send.finish().map_err(err)?;
            read_frame(&mut recv, 64 * 1024).await
        };
        let r = tokio::select! {
            r = tokio::time::timeout(Duration::from_secs(20), fut) => r.unwrap_or(Err(NetError::Timeout)),
            _ = self.replaced(&id, conn.stable_id()) => Err(NetError::Timeout),
        };
        if r.is_err() {
            conn.close(1u32.into(), b"");
        }
        r
    }

    /// Se termine quand une liaison plus récente existe et que celle-ci a eu le temps de répondre :
    /// l'autre PC a redémarré, l'ancienne ne répondra plus jamais.
    async fn replaced(&self, id: &EndpointId, mine: usize) {
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if self.live(id).is_some_and(|c| c.stable_id() != mine) {
                return tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }

    /// Vérifie que l'autre bout répond encore, sinon ferme : après un arrêt brutal, une liaison morte garde l'air
    /// vivante une trentaine de secondes, et tout ce qu'on y envoie attend pour rien.
    pub async fn refresh(&self, node: NodeId, probe: &[u8]) {
        let Ok(id) = EndpointId::from_bytes(&node) else { return };
        let Some(old) = self.live(&id) else { return };
        let limit = Duration::from_secs(if self.tor { 10 } else { 3 });
        let ask = async {
            let (mut send, mut recv) = old.open_bi().await.map_err(err)?;
            write_frame(&mut send, probe).await?;
            send.finish().map_err(err)?;
            read_frame(&mut recv, 64 * 1024).await
        };
        if !matches!(tokio::time::timeout(limit, ask).await, Ok(Ok(_))) {
            old.close(1u32.into(), b"");
        }
    }

    pub async fn shutdown(&self) {
        self.ep.close().await;
    }

    /// Deux lenteurs d'iroh qui se sentent surtout avec Tor, ou quand l'appli s'ouvre avant le réseau :
    /// - il choisit son relais par une mesure limitée à 3 s, refaite toutes les 20 s : trop court pour des
    ///   circuits tout neufs. Tant qu'il n'en a pas, on redemande la mesure plus souvent ;
    /// - après une coupure, QUIC espace ses nouveaux essais jusqu'à une quinzaine de secondes. Dès que le
    ///   relais est revenu, on lui dit de réessayer tout de suite.
    fn spawn_home_relay_loop(&self) {
        use iroh::Watcher;
        let net = self.clone();
        tokio::spawn(async move {
            let mut status = net.ep.home_relay_status();
            let (mut wait, mut lost, mut nudged) = (3, false, Instant::now());
            loop {
                let news = tokio::select! {
                    n = tokio::time::timeout(Duration::from_secs(wait), status.updated()) => n,
                    // Tout de suite : cette tâche garderait sinon le port occupé, et l'appli rouverte en changerait.
                    _ = net.ep.closed() => return,
                };
                match news {
                    Ok(Err(_)) => return, // réseau arrêté
                    Ok(Ok(_)) => {
                        let up = net.relay_connected();
                        if net.tor && up && lost && nudged.elapsed() > Duration::from_secs(5) {
                            nudged = Instant::now();
                            net.ep.network_change().await;
                        }
                        lost = !up;
                    }
                    Err(_) if net.conns.lock().unwrap().own_relays.is_empty() || !net.home_relays().is_empty() => wait = 3,
                    // Sans Tor, une liaison directe marche peut-être encore : ne pas la secouer.
                    Err(_) if !net.tor && net.conns.lock().unwrap().conns.values().flatten().any(|c| c.close_reason().is_none()) => {}
                    Err(_) => {
                        net.ep.network_change().await;
                        wait = (wait + 2).min(20);
                    }
                }
            }
        });
    }

    fn spawn_accept_loop(&self) {
        let (ep, conns, tx, limit) = (self.ep.clone(), self.conns.clone(), self.tx.clone(), connect_timeout(self.tor));
        let room = Arc::new(Semaphore::new(MAX_INCOMING));
        tokio::spawn(async move {
            while let Some(incoming) = ep.accept().await {
                // Par un relais, on sait qui arrive avant de répondre : sans réponse, il me croit absent.
                if let IncomingAddr::Relay { endpoint_id, .. } = incoming.remote_addr() {
                    if conns.lock().unwrap().is_barred(endpoint_id.as_bytes()) {
                        incoming.ignore();
                        continue;
                    }
                }
                let Ok(permit) = room.clone().try_acquire_owned() else {
                    incoming.refuse();
                    continue;
                };
                let (tx, conns) = (tx.clone(), conns.clone());
                tokio::spawn(async move {
                    let _permit = permit;
                    let Ok(accepting) = incoming.accept() else { return };
                    let Ok(Ok(conn)) = tokio::time::timeout(limit, accepting).await else { return };
                    let alpn = conn.alpn().to_vec();
                    let from = *conn.remote_id().as_bytes();
                    {
                        let mut c = conns.lock().unwrap();
                        // En direct, son identité n'arrive qu'à la fin de la poignée de main : on raccroche aussitôt.
                        if c.is_barred(&from) {
                            conn.close(1u32.into(), b"");
                            return;
                        }
                        if alpn != ALPN_MSG {
                            c.note_other(from, &conn);
                        }
                    }
                    if alpn == ALPN_MSG {
                        register(&conns, &tx, conn);
                    } else {
                        let _ = tx.send(Inbound::Connection { from, alpn, conn }).await;
                    }
                });
            }
        });
    }
}

/// Une connexion est-elle établie en direct (et pas seulement à travers un relais) ?
pub fn is_direct(conn: &Connection) -> bool {
    uses_only(conn, |p| p.is_ip())
}

/// Le chemin choisi est-il de ce genre ? Il arrive qu'iroh n'en désigne aucun sur cette connexion-ci (le
/// choix s'est fait sur une autre, avec la même personne) alors que les données passent : il faut alors que
/// TOUS les chemins ouverts soient de ce genre.
pub fn uses_only(conn: &Connection, kind: impl Fn(&iroh::endpoint::Path<'_>) -> bool) -> bool {
    let paths = conn.paths();
    match paths.iter().find(|p| p.is_selected()) {
        Some(p) => kind(&p),
        None => !paths.is_empty() && paths.iter().all(|p| kind(&p)),
    }
}

pub fn rtt_ms(conn: &Connection) -> Option<u32> {
    let paths = conn.paths();
    paths.iter().find(|p| p.is_selected()).and_then(|p| conn.rtt(p.id())).map(|d| d.as_millis() as u32)
}

/// Garde la connexion et sert les requêtes de l'autre jusqu'à sa fermeture.
fn register(conns: &Conns, tx: &mpsc::Sender<Inbound>, conn: Connection) {
    let id = conn.remote_id();
    let node = *id.as_bytes();
    {
        let mut c = conns.lock().unwrap();
        let v = c.conns.entry(id).or_default();
        v.retain(|c| c.close_reason().is_none());
        if v.len() >= MAX_CONNS {
            conn.close(1u32.into(), b"");
            return;
        }
        v.push(conn.clone());
        c.active.insert(id, Instant::now());
    }
    let (conns, tx) = (conns.clone(), tx.clone());
    tokio::spawn(async move {
        // À chaque fois, même s'il reste une ancienne connexion : après un arrêt brutal, elle met 30 s à mourir, et
        // l'autre, qui a tout oublié, attend qu'on se présente de nouveau.
        let _ = tx.send(Inbound::Connected { node }).await;
        let room = Arc::new(Semaphore::new(MAX_STREAMS));
        while let (Ok(permit), Ok((send, recv))) = (room.clone().acquire_owned().await, conn.accept_bi().await) {
            let max = {
                let mut c = conns.lock().unwrap();
                c.active.insert(id, Instant::now());
                if c.trusted.contains(&node) { MAX_FRAME } else { MAX_STRANGER_FRAME }
            };
            let tx = tx.clone();
            tokio::spawn(async move {
                serve(send, recv, node, tx, max).await;
                drop(permit);
            });
        }
        let last = {
            let mut c = conns.lock().unwrap();
            let v = c.conns.entry(id).or_default();
            v.retain(|c| c.close_reason().is_none());
            let last = v.is_empty();
            if last {
                c.conns.remove(&id);
                c.active.remove(&id);
            }
            last
        };
        if last {
            let _ = tx.send(Inbound::Disconnected { node }).await;
        } else if matches!(conn.close_reason(), Some(iroh::endpoint::ConnectionError::TimedOut)) {
            let _ = tx.send(Inbound::Restarted { node }).await;
        }
    });
}

async fn serve(mut send: SendStream, mut recv: RecvStream, from: NodeId, tx: mpsc::Sender<Inbound>, max: usize) {
    let Ok(Ok(bytes)) = tokio::time::timeout(Duration::from_secs(30), read_frame(&mut recv, max)).await else { return };
    let (reply, rx) = oneshot::channel();
    if tx.send(Inbound::Request { from, bytes, reply }).await.is_err() {
        return;
    }
    if let Ok(r) = rx.await {
        let _ = write_frame(&mut send, &r).await;
        let _ = send.finish();
    }
}

pub async fn write_frame(send: &mut SendStream, bytes: &[u8]) -> Result<(), NetError> {
    send.write_all(&(bytes.len() as u32).to_be_bytes()).await.map_err(err)?;
    send.write_all(bytes).await.map_err(err)
}

pub async fn read_frame(recv: &mut RecvStream, max: usize) -> Result<Vec<u8>, NetError> {
    let mut len = [0u8; 4];
    recv.read_exact(&mut len).await.map_err(err)?;
    let n = u32::from_be_bytes(len) as usize;
    if n > max {
        return Err(NetError::TooLarge);
    }
    // La mémoire suit ce qui arrive vraiment, pas la taille annoncée.
    let mut buf = Vec::with_capacity(n.min(64 << 10));
    while buf.len() < n {
        let at = buf.len();
        buf.resize(n.min(at + (64 << 10)), 0);
        recv.read_exact(&mut buf[at..]).await.map_err(err)?;
    }
    Ok(buf)
}

#[cfg(test)]
mod tor_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn two_devices_talk_without_any_relay() {
        let (a, _ra) = Net::start([1; 32], NetOptions::default()).await.unwrap();
        let (b, mut rb) = Net::start([2; 32], NetOptions::default()).await.unwrap();
        let port = b.endpoint().bound_sockets().into_iter().find(|s| s.is_ipv4()).unwrap().port();
        a.add_peer(b.node_id(), &[], &[format!("127.0.0.1:{port}")]).await;
        tokio::spawn(async move {
            while let Some(ev) = rb.recv().await {
                if let Inbound::Request { bytes, reply, .. } = ev {
                    let _ = reply.send(bytes.into_iter().rev().collect());
                }
            }
        });
        assert_eq!(a.request(b.node_id(), b"abc").await.unwrap(), b"cba");
        let big = vec![7u8; 60_000];
        assert_eq!(a.request(b.node_id(), &big).await.unwrap(), big);
        assert!(a.is_connected(&b.node_id()));
        // Un inconnu ne peut pas envoyer gros ; un contact, si.
        assert!(a.request(b.node_id(), &vec![7u8; 200_000]).await.is_err());
        b.trust(a.node_id(), true);
        assert!(matches!(a.request(b.node_id(), &vec![7u8; 200_000]).await, Err(NetError::TooLarge)));
    }

    /// L'autre PC s'est coupé net puis a rouvert : on n'attend pas 20 s sur l'ancienne liaison.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_restarted_device_replaces_its_dead_connection() {
        let port = |n: &Net| n.endpoint().bound_sockets().into_iter().find(|s| s.is_ipv4()).unwrap().port();
        let (a, _ra) = Net::start([1; 32], NetOptions::default()).await.unwrap();
        // Ne répond jamais, comme un PC éteint d'un coup.
        let (dead, _rd) = Net::start([2; 32], NetOptions::default()).await.unwrap();
        a.add_peer(dead.node_id(), &[], &[format!("127.0.0.1:{}", port(&dead))]).await;
        a.connect(dead.node_id()).await.unwrap();
        let t = std::time::Instant::now();
        let (r, _alive) = tokio::join!(a.request(dead.node_id(), b"abc"), async {
            let (b, rb) = Net::start([2; 32], NetOptions::default()).await.unwrap();
            b.add_peer(a.node_id(), &[], &[format!("127.0.0.1:{}", port(&a))]).await;
            b.connect(a.node_id()).await.unwrap();
            (b, rb)
        });
        assert!(r.is_err() && t.elapsed() < Duration::from_secs(8), "{:?} après {:?}", r, t.elapsed());
        assert!(a.is_connected(&dead.node_id()), "la nouvelle liaison doit rester");
    }

    #[test]
    fn relay_descriptor() {
        let d = RelayDesc::parse("https://relais.exemple.org/#00ff").unwrap();
        assert_eq!(d.token.as_deref(), Some("00ff"));
        assert_eq!(RelayDesc::parse(&d.to_string()), Some(d));
        assert!(RelayDesc::parse("https://x/#a b").is_none());

        let onion = "a".repeat(56) + ".onion";
        for s in [format!("https://relais.exemple.org/#00ff#{onion}"), format!("https://relais.exemple.org/##{onion}"), format!("http://{onion}/#00ff")] {
            let d = RelayDesc::parse(&s).unwrap();
            assert_eq!(d.to_string(), s);
            assert!(s.len() <= 400);
            assert_eq!(d.address(true).unwrap().to_string(), format!("http://{onion}/"));
            assert_eq!(d.address(false).is_some(), !d.tor_only());
        }
        assert!(RelayDesc::parse(&format!("http://{onion}./#00ff")).unwrap().tor_only());
        assert!(RelayDesc::parse("https://x/#00ff#pas-une-adresse.onion").is_none());
    }
}
