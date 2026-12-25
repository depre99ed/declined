//! Relay server (feature `server`): iroh relay + mailbox service in one process.

pub mod config;
pub mod door;
pub mod gate;
pub mod name;
pub mod public;
pub mod service;
pub mod store;
pub mod util;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use declined_proto::ALPN_MAILBOX;
use iroh::dns::{BoxIter, DnsError, DnsResolver, Resolver, TxtRecordData};
use iroh::endpoint::{QuicTransportConfig, VarInt, presets};
use iroh::{Endpoint, EndpointId, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey};
use iroh_relay::server::{
    self as relay, Access, AccessControl, AcmeConfig, CertConfig, ClientRateLimit, ClientRequest,
    ConnectionId, QuicConfig, RelayUrls, Server,
};
use iroh_relay::tls::CaTlsConfig;
use tracing::{info, warn};

use public::{Front, LANE_HEADER, Side};

pub use config::Config;
pub use service::MailboxService;
pub use util::{Clock, ManualClock, SystemClock};

use crate::common::MailboxAddr;
use config::TlsMode;

/// Startup errors.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("{0}")]
    Config(String),
    #[error("boîte aux lettres: {0}")]
    Service(#[from] service::ServiceError),
    #[error("entrées/sorties: {0}")]
    Io(#[from] std::io::Error),
    #[error("certificat TLS: {0}")]
    Tls(String),
    #[error("relais iroh: {0}")]
    Relay(String),
    #[error("point d'accès iroh: {0}")]
    Endpoint(String),
}

/// Gatekeeper of the public iroh relay. The front has already counted the places, and only it knows the lane.
#[derive(Debug)]
struct PublicGate {
    service: MailboxService,
    mailbox_node: EndpointId,
}

impl AccessControl for PublicGate {
    async fn on_connect(&self, req: &ClientRequest) -> Access {
        let id = req.endpoint_id();
        let lane = || {
            let person = self.service.stranger(req.auth_token().as_deref())?;
            let key = req.headers().get(LANE_HEADER)?.to_str().ok()?;
            Some(self.service.hall().claim(key, person, self.service.owns(person, id.as_bytes())))
        };
        if id == self.mailbox_node || lane() == Some(true) { Access::Allow } else { Access::Deny { reason: None } }
    }
}

/// Gatekeeper of the friends' iroh relay: who may forward packets through it.
#[derive(Debug)]
pub struct RelayGate {
    service: MailboxService,
    mailbox_node: EndpointId,
    max_total: u32,
    max_per_node: u32,
    total: AtomicU32,
    live: Mutex<HashMap<EndpointId, u32>>,
}

impl AccessControl for RelayGate {
    async fn on_connect(&self, req: &ClientRequest) -> Access {
        let id = req.endpoint_id();
        let deny = Access::Deny { reason: None };
        if id != self.mailbox_node && !self.service.relay_access_allowed(req.auth_token().as_deref()) {
            return deny;
        }
        let mut live = self.live.lock().expect("poisoned");
        let n = live.entry(id).or_insert(0);
        if *n >= self.max_per_node || self.total.load(Ordering::SeqCst) >= self.max_total {
            if *n == 0 {
                live.remove(&id);
            }
            return deny;
        }
        *n += 1;
        self.total.fetch_add(1, Ordering::SeqCst);
        Access::Allow
    }

    fn on_disconnect(&self, endpoint_id: EndpointId, _connection_id: ConnectionId) {
        let mut live = self.live.lock().expect("poisoned");
        if let Some(n) = live.get_mut(&endpoint_id) {
            *n -= 1;
            if *n == 0 {
                live.remove(&endpoint_id);
            }
            self.total.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// DNS resolver of the mailbox endpoint: the relay's own name points to loopback, every
/// other name fails. The mailbox endpoint therefore never talks to anything but this relay
/// (no NAT hairpin needed, no outgoing DNS).
#[derive(Debug, Clone)]
pub struct LoopbackResolver {
    domain: String,
    v4: bool,
    v6: bool,
}

impl LoopbackResolver {
    pub fn new(domain: &str, bind: SocketAddr) -> Self {
        let any = bind.ip().is_unspecified();
        Self {
            domain: domain.trim_end_matches('.').to_ascii_lowercase(),
            v4: bind.is_ipv4() || any,
            v6: bind.is_ipv6(),
        }
    }
    fn matches(&self, host: &str) -> bool {
        host.trim_end_matches('.')
            .eq_ignore_ascii_case(&self.domain)
    }
}

type BoxFut<T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'static>>;

impl Resolver for LoopbackResolver {
    fn lookup_ipv4(&self, host: String) -> BoxFut<Result<BoxIter<Ipv4Addr>, DnsError>> {
        let ok = self.v4 && self.matches(&host);
        Box::pin(async move {
            if ok {
                Ok(Box::new(std::iter::once(Ipv4Addr::LOCALHOST)) as BoxIter<Ipv4Addr>)
            } else {
                Err(n0_error::e!(DnsError::NxDomain))
            }
        })
    }
    fn lookup_ipv6(&self, host: String) -> BoxFut<Result<BoxIter<Ipv6Addr>, DnsError>> {
        let ok = self.v6 && self.matches(&host);
        Box::pin(async move {
            if ok {
                Ok(Box::new(std::iter::once(Ipv6Addr::LOCALHOST)) as BoxIter<Ipv6Addr>)
            } else {
                Err(n0_error::e!(DnsError::NxDomain))
            }
        })
    }
    fn lookup_txt(&self, _host: String) -> BoxFut<Result<BoxIter<TxtRecordData>, DnsError>> {
        Box::pin(async { Err(n0_error::e!(DnsError::NxDomain)) })
    }
    fn clear_cache(&self) {}
    fn reset(&self) -> Box<dyn Resolver> {
        Box::new(self.clone())
    }
}

/// A running relay: iroh relay server + mailbox endpoint + background tasks.
#[derive(Debug)]
pub struct RunningRelay {
    pub relay: Server,
    pub endpoint: Endpoint,
    pub service: MailboxService,
    /// URL apps use.
    pub public_url: RelayUrl,
    /// Port the HTTPS (or local HTTP) listener is bound to.
    pub bound_port: u16,
    /// Port of the listener reserved for the Tor program, when it is a separate one.
    pub onion_port: Option<u16>,
    /// Sorts visitors who speak plain HTTP: also serves those of a Unix socket.
    pub front: Front,
    /// The strangers' side, when the configuration gives it an address and a way in.
    pub public: Option<PublicSide>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

/// A second relay and mailbox service, for strangers only. An app connected to both sides is seen by each as if the
/// other did not exist: it can befriend someone on the other side without losing its place on its own.
#[derive(Debug)]
pub struct PublicSide {
    pub relay: Server,
    /// Not the friends' mailbox id: nobody can tell from it that both addresses lead to the same machine.
    pub endpoint: Endpoint,
    /// URL strangers use.
    pub url: RelayUrl,
    pub front: Front,
    /// Port of `public.bind`.
    pub port: Option<u16>,
}

impl RunningRelay {
    /// Address of the mailbox service, for apps.
    pub fn mailbox_addr(&self) -> MailboxAddr {
        MailboxAddr {
            relay_url: self.public_url.clone(),
            node: self.endpoint.id(),
        }
    }

    /// Graceful stop.
    pub async fn shutdown(self) {
        self.service.begin_shutdown();
        for t in &self.tasks {
            t.abort();
        }
        self.endpoint.close().await;
        if let Some(p) = self.public {
            p.endpoint.close().await;
            let _ = p.relay.shutdown().await;
        }
        self.service.flush().await;
        let _ = self.relay.shutdown().await;
    }
}

/// Loads (or creates) the mailbox endpoint's secret key.
pub fn mailbox_secret_key(cfg: &Config) -> std::io::Result<SecretKey> {
    let k = store::load_or_create_secret(&cfg.data_dir.join("keys").join("mailbox.key"))?;
    Ok(SecretKey::from_bytes(&k))
}

/// The same for the strangers' side.
pub fn public_secret_key(cfg: &Config) -> std::io::Result<SecretKey> {
    let k = store::load_or_create_secret(&cfg.data_dir.join("keys").join("public.key"))?;
    Ok(SecretKey::from_bytes(&k))
}

/// The mailbox endpoint of one side: relay-only, it talks to its own relay (`url`, answering on `inner`) through
/// this machine's loopback and to nothing else.
async fn mailbox_endpoint(l: &config::Limits, secret: SecretKey, url: RelayUrl, host: &str, inner: SocketAddr, roots: Vec<rustls::pki_types::CertificateDer<'static>>) -> Result<Endpoint, StartError> {
    let transport = QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(VarInt::from_u32(l.max_streams_per_connection))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .max_idle_timeout(Some(
            Duration::from_secs(60)
                .try_into()
                .expect("60 s fits a QUIC idle timeout"),
        ))
        .stream_receive_window(VarInt::from_u32(1024 * 1024))
        .receive_window(VarInt::from_u32(8 * 1024 * 1024))
        .build();
    let mut b = Endpoint::builder(presets::Minimal)
        .secret_key(secret)
        .alpns(vec![ALPN_MAILBOX.to_vec()])
        .relay_mode(RelayMode::Custom(RelayMap::from(RelayConfig::new(url, None))))
        .clear_ip_transports()
        .clear_address_lookup()
        .net_report_config(crate::common::net_report_config())
        .transport_config(transport)
        .min_relay_protocol_version(iroh::RelayProtocolVersion::V3)
        .dns_resolver(DnsResolver::custom(LoopbackResolver::new(host, inner)));
    if !roots.is_empty() {
        b = b.ca_tls_config(CaTlsConfig::default().with_extra_roots(roots));
    }
    b.bind().await.map_err(|e| StartError::Endpoint(e.to_string()))
}

/// Starts the strangers' side. It runs even while the service is closed (`public off`): it then lets nobody in, and
/// says so to the apps that ask.
async fn start_public(cfg: &Config, service: &MailboxService, tasks: &mut Vec<tokio::task::JoinHandle<()>>) -> Result<Option<PublicSide>, StartError> {
    let Some(onion) = cfg.public.onion.as_ref().filter(|_| cfg.can_be_public()) else { return Ok(None) };
    let bad = |e: iroh::RelayUrlParseError| StartError::Config(e.to_string());
    let secret = public_secret_key(cfg)?;
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    listener.set_nonblocking(true)?;
    let inner = listener.local_addr()?;
    let url: RelayUrl = format!("http://{onion}").parse().map_err(bad)?;
    let internal: RelayUrl = format!("http://{onion}:{}", inner.port()).parse().map_err(bad)?;
    let outside = match cfg.public.bind {
        Some(b) => Some(tokio::net::TcpListener::bind(b).await?),
        None => None,
    };
    let port = outside.as_ref().and_then(|l| l.local_addr().ok()).map(|a| a.port());
    // The same address as reached from this machine, without Tor: what tests use.
    let local: Option<RelayUrl> = match port.filter(|_| cfg.public.bind.is_some_and(|b| b.ip().is_loopback())) {
        Some(p) => Some(format!("http://{onion}:{p}").parse().map_err(bad)?),
        None => None,
    };
    let mut rc = relay::RelayConfig::from_http_listener(listener)?;
    rc.relay_urls = Some(RelayUrls::new([url.clone(), internal.clone()].into_iter().chain(local)).map_err(|e| StartError::Config(e.to_string()))?);
    rc.min_protocol_version = iroh::RelayProtocolVersion::V3;
    rc.key_cache_capacity = Some(4 * 1024);
    rc.listen_backlog = Some(256);
    rc.access = Arc::new(PublicGate { service: service.clone(), mailbox_node: secret.public() });
    let mut sc = relay::ServerConfig::default();
    sc.relay = Some(rc);
    let relay = Server::spawn(sc).await.map_err(|e| StartError::Relay(e.to_string()))?;
    let endpoint = mailbox_endpoint(&cfg.limits, secret, internal, onion, inner, Vec::new()).await?;
    let (svc, ep) = (service.clone(), endpoint.clone());
    tasks.push(tokio::spawn(async move { svc.serve(ep, Side::Public).await }));
    let front = Front { side: Side::Public, service: service.clone(), inner };
    if let Some(l) = outside {
        let f = front.clone();
        tasks.push(accept(l, move |s| f.clone().serve(s)));
    }
    Ok(Some(PublicSide { relay, endpoint, url, front, port }))
}

fn load_certs(
    cfg: &Config,
) -> Result<
    (
        Vec<rustls::pki_types::CertificateDer<'static>>,
        rustls::pki_types::PrivateKeyDer<'static>,
    ),
    StartError,
> {
    use rustls::pki_types::pem::PemObject;
    let cp = cfg
        .cert_path
        .as_ref()
        .ok_or(StartError::Tls("cert_path".into()))?;
    let kp = cfg
        .key_path
        .as_ref()
        .ok_or(StartError::Tls("key_path".into()))?;
    let certs = rustls::pki_types::CertificateDer::pem_file_iter(cp)
        .map_err(|e| StartError::Tls(e.to_string()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| StartError::Tls(e.to_string()))?;
    let key = rustls::pki_types::PrivateKeyDer::from_pem_file(kp)
        .map_err(|e| StartError::Tls(e.to_string()))?;
    Ok((certs, key))
}

/// Serves each connection of `l` on its own.
fn accept<F>(l: tokio::net::TcpListener, serve: impl Fn(tokio::net::TcpStream) -> F + Send + 'static) -> tokio::task::JoinHandle<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        loop {
            match l.accept().await {
                Ok((s, _)) => {
                    let _ = s.set_nodelay(true);
                    tokio::spawn(serve(s));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
            }
        }
    })
}

/// Starts everything. `wait_online`: wait until the mailbox endpoint is connected to the
/// relay (tests); in production the certificate may take a while to be issued.
pub async fn start(
    cfg: Config,
    clock: Arc<dyn Clock>,
    wait_online: bool,
) -> Result<RunningRelay, StartError> {
    cfg.validate()
        .map_err(|e| StartError::Config(e.to_string()))?;
    let service = MailboxService::open(cfg.clone(), clock).await?;
    let secret = mailbox_secret_key(&cfg)?;
    let mailbox_node = secret.public();

    // HTTPS (or local HTTP) listener, bound first so port 0 works in tests.
    let listener = std::net::TcpListener::bind(cfg.main_bind())?;
    listener.set_nonblocking(true)?;
    let bound_port = listener.local_addr()?.port();
    // With a public side, the friends' need for bandwidth is measured before their iroh relay, which then listens on
    // this machine's loopback only. Otherwise it keeps its port to itself, as it always has.
    let plain = matches!(cfg.tls, TlsMode::InsecureLocalHttp | TlsMode::Onion);
    let sorted = cfg.can_be_public();
    let (listener, outside) = if sorted {
        let ip = if cfg.tls == TlsMode::InsecureLocalHttp { cfg.https_bind.ip() } else { Ipv4Addr::LOCALHOST.into() };
        let inner = std::net::TcpListener::bind((ip, 0))?;
        inner.set_nonblocking(true)?;
        (inner, Some(tokio::net::TcpListener::from_std(listener)?))
    } else {
        (listener, None)
    };
    let inner = listener.local_addr()?;
    let public_url: RelayUrl = cfg
        .public_url(bound_port)
        .parse()
        .map_err(|e: iroh::RelayUrlParseError| StartError::Config(e.to_string()))?;
    let internal_url: RelayUrl = cfg
        .internal_url(inner.port())
        .parse()
        .map_err(|e: iroh::RelayUrlParseError| StartError::Config(e.to_string()))?;

    let onion_url: Option<RelayUrl> = match cfg.onion_url() {
        Some(u) => Some(u.parse().map_err(|e: iroh::RelayUrlParseError| StartError::Config(e.to_string()))?),
        None => None,
    };
    let ordinary_url: Option<RelayUrl> = match &cfg.public_url {
        Some(u) => Some(u.parse().map_err(|e: iroh::RelayUrlParseError| StartError::Config(e.to_string()))?),
        None => None,
    };
    // Public address too: the Tor program gets its own plain listener on the *same* relay, so that a
    // friend coming through Tor and another one coming through the open port can meet.
    let onion_listener = match onion_url {
        Some(_) if cfg.tls != TlsMode::Onion => Some(tokio::net::TcpListener::bind(cfg.onion_bind).await?),
        _ => None,
    };
    let onion_port = onion_listener.as_ref().and_then(|l| l.local_addr().ok()).map(|a| a.port());

    let provider = iroh_relay::tls::default_provider();
    let builder = || {
        rustls::ServerConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .expect("protocols supported by the default provider")
            .with_no_client_auth()
    };
    let mut extra_roots = Vec::new();
    let mut relay_cfg = match cfg.tls {
        TlsMode::InsecureLocalHttp | TlsMode::Onion => {
            relay::RelayConfig::from_http_listener(listener)?
        }
        mode => {
            let cert = if mode == TlsMode::Manual {
                let (certs, key) = load_certs(&cfg)?;
                extra_roots = certs.clone();
                let server_config = builder()
                    .with_single_cert(certs, key)
                    .map_err(|e| StartError::Tls(e.to_string()))?;
                CertConfig::Manual { server_config }
            } else {
                let mut acme = AcmeConfig::letsencrypt(cfg.acme_production)
                    .domains(vec![cfg.domain.clone()])
                    .cache_path(cfg.data_dir.join("acme"));
                if let Some(c) = cfg.acme_contact.as_ref().filter(|c| !c.is_empty()) {
                    acme = acme.contact(vec![format!("mailto:{c}")]);
                }
                CertConfig::LetsEncrypt {
                    acme_config: acme,
                    server_config_builder: builder(),
                }
            };
            // The plain-HTTP side service (captive portal probe) stays on loopback: it is
            // never exposed.
            let mut rc =
                relay::RelayConfig::new(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0));
            rc.tls = Some(relay::TlsConfig::from_https_listener(listener, cert)?);
            rc
        }
    };
    relay_cfg.relay_urls = Some(
        RelayUrls::new([public_url.clone(), internal_url.clone()].into_iter().chain(onion_url).chain(ordinary_url))
            .map_err(|e| StartError::Config(e.to_string()))?,
    );
    relay_cfg.min_protocol_version = iroh::RelayProtocolVersion::V3;
    let l = &cfg.limits;
    if let Some(kib) = NonZeroU32::new(l.relay_client_rx_kib_per_second) {
        let bps = NonZeroU32::new(kib.get().saturating_mul(1024)).expect("non zero");
        let mut rl = ClientRateLimit::new(bps);
        rl.max_burst_bytes = NonZeroU32::new(bps.get().saturating_mul(2));
        relay_cfg.limits.client_rx = Some(rl);
    }
    relay_cfg.key_cache_capacity = Some(16 * 1024);
    relay_cfg.listen_backlog = Some(256);
    relay_cfg.access = Arc::new(RelayGate {
        service: service.clone(),
        mailbox_node,
        max_total: l.max_relay_clients,
        max_per_node: l.max_relay_connections_per_node,
        total: AtomicU32::new(0),
        live: Mutex::new(HashMap::new()),
    });
    let mut server_cfg = relay::ServerConfig::default();
    server_cfg.relay = Some(relay_cfg);
    if cfg.quic_discovery && !matches!(cfg.tls, TlsMode::InsecureLocalHttp | TlsMode::Onion) {
        server_cfg.quic = Some(QuicConfig::new(cfg.quic_bind));
    }
    let relay = Server::spawn(server_cfg)
        .await
        .map_err(|e| StartError::Relay(e.to_string()))?;

    let endpoint = mailbox_endpoint(l, secret, internal_url, cfg.host(), inner, extra_roots).await?;

    let mut tasks = Vec::new();
    {
        let svc = service.clone();
        let ep = endpoint.clone();
        tasks.push(tokio::spawn(async move { svc.serve(ep, Side::Friends).await }));
    }
    let public = start_public(&cfg, &service, &mut tasks).await?;
    {
        let svc = service.clone();
        tasks.push(tokio::spawn(async move {
            let mut t = tokio::time::interval(Duration::from_secs(60));
            loop {
                t.tick().await;
                svc.purge_expired().await;
            }
        }));
    }
    {
        let svc = service.clone();
        tasks.push(tokio::spawn(async move { svc.public_loop().await }));
    }
    // With a certificate, the iroh relay only listens for HTTPS: those who come through Tor get a plain way in.
    let plain_inner = match (&onion_listener, relay.relay_service().cloned()) {
        (Some(_), Some(svc)) => {
            let l = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
            let at = l.local_addr()?;
            tasks.push(accept(l, move |s| svc.clone().handle_connection(s, None, Duration::from_secs(30))));
            at
        }
        _ => inner,
    };
    let front = Front { side: Side::Friends, service: service.clone(), inner: plain_inner };
    if let Some(l) = outside {
        if plain {
            let f = front.clone();
            tasks.push(accept(l, move |s| f.clone().serve(s)));
        } else {
            let f = Front { side: Side::Friends, service: service.clone(), inner };
            tasks.push(accept(l, move |s| f.clone().serve_tls(s)));
        }
    }
    if let Some(l) = onion_listener {
        let f = front.clone();
        tasks.push(accept(l, move |s| f.clone().serve(s)));
    }
    if wait_online {
        let online = async {
            endpoint.online().await;
            if let Some(p) = &public {
                p.endpoint.online().await;
            }
        };
        if tokio::time::timeout(Duration::from_secs(20), online).await.is_err() {
            warn!("le service boîte aux lettres n'a pas pu joindre le relais");
        }
    }
    info!(
        "relais prêt sur le port {bound_port} ; URL publique {public_url} ; boîte aux lettres {}",
        mailbox_node.fmt_short()
    );
    Ok(RunningRelay {
        relay,
        endpoint,
        service,
        public_url,
        bound_port,
        onion_port,
        front,
        public,
        tasks,
    })
}
