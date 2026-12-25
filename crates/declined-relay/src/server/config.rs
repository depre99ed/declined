//! Configuration file (TOML) of the relay.

use std::net::SocketAddr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How the HTTPS certificate is obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TlsMode {
    /// Let's Encrypt, `tls-alpn-01` challenge on the HTTPS port (no port 80 needed).
    Acme,
    /// PEM files given by `cert_path` / `key_path`.
    Manual,
    /// No certificate: the relay is only reachable through Tor (`onion` is then required). The
    /// onion address authenticates the relay and Tor encrypts up to the Tor program next to it.
    /// The only listener is then `onion_bind`.
    Onion,
    /// Plain HTTP, **only** allowed on a loopback address (tests, local development).
    InsecureLocalHttp,
}

/// Who may use the iroh relay (forwarding of encrypted packets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RelayAccess {
    /// Only endpoints presenting a valid relay access token (or a pending pairing code).
    Token,
    /// Anyone (not recommended: strangers can use your bandwidth).
    Open,
}

/// An endpoint pre-authorised to create a mailbox without a pairing code.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerEntry {
    /// iroh `EndpointId` (z-base-32 or hex).
    pub node_id: String,
    /// Free text, for you only.
    #[serde(default)]
    pub label: String,
}

/// Limits. Every value has a safe default.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Limits {
    /// Max lifetime of a blob (days, 1..=14).
    pub max_ttl_days: u32,
    /// Total disk space for all mailboxes (MiB).
    pub disk_quota_mib: u64,
    /// Space per mailbox (MiB).
    pub mailbox_quota_mib: u64,
    /// Max size of one blob (MiB).
    pub max_blob_mib: u64,
    /// Max number of mailboxes on this relay.
    pub max_mailboxes: u32,
    /// Max registered tokens per mailbox (<= 1500).
    pub max_tokens_per_mailbox: u32,
    /// Max blobs per mailbox.
    pub max_blobs_per_mailbox: u32,
    /// Unfinished deposits are deleted after this many hours.
    pub partial_upload_ttl_hours: u32,
    /// Validity of a pairing code (minutes).
    pub pairing_code_minutes: u32,
    /// Max simultaneous connections to the mailbox service.
    pub max_mailbox_connections: u32,
    /// Max simultaneous mailbox connections from one iroh endpoint.
    pub max_mailbox_connections_per_node: u32,
    /// Max simultaneous requests (streams) per mailbox connection.
    pub max_streams_per_connection: u32,
    /// Requests per minute per token (deposits).
    pub requests_per_minute_per_token: u32,
    /// Requests per minute per connecting endpoint.
    pub requests_per_minute_per_node: u32,
    /// Pairing attempts per minute (whole relay).
    pub pairing_attempts_per_minute: u32,
    /// Max simultaneous relay clients (iroh endpoints) in total.
    pub max_relay_clients: u32,
    /// Max simultaneous relay connections per iroh endpoint.
    pub max_relay_connections_per_node: u32,
    /// Per-client receive rate limit of the relay (KiB/s, 0 = unlimited).
    pub relay_client_rx_kib_per_second: u32,
    /// Seconds without progress before a transfer is abandoned.
    pub transfer_idle_secs: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_ttl_days: 14,
            disk_quota_mib: 20 * 1024,
            mailbox_quota_mib: 5 * 1024,
            max_blob_mib: 4 * 1024,
            max_mailboxes: 64,
            max_tokens_per_mailbox: 1000,
            max_blobs_per_mailbox: 20_000,
            partial_upload_ttl_hours: 24,
            pairing_code_minutes: 15,
            max_mailbox_connections: 512,
            max_mailbox_connections_per_node: 8,
            max_streams_per_connection: 16,
            requests_per_minute_per_token: 240,
            requests_per_minute_per_node: 600,
            pairing_attempts_per_minute: 10,
            max_relay_clients: 2000,
            max_relay_connections_per_node: 4,
            relay_client_rx_kib_per_second: 8 * 1024,
            transfer_idle_secs: 60,
        }
    }
}

/// Public service: a small mailbox for anyone who asks, against a proof of work. Off by default. Everything here is
/// apart from [`Limits`], which stay reserved for the owner and their friends.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Public {
    /// Open to everybody. `declined-relay public on|off` changes it without a restart, and wins over this line.
    pub enabled: bool,
    /// Onion address for strangers, given by a second Tor program that serves nothing else. Never the friends' one:
    /// strangers must not learn it, and an attack on this one must not slow friends down. Without it the public
    /// service cannot open.
    pub onion: Option<String>,
    /// Unix socket where the relay waits for that second Tor program, in a directory of its own: this Tor must not
    /// see the friends' socket.
    pub socket: Option<PathBuf>,
    /// Or an address, when the two do not share a directory (containers). To be reachable by that Tor alone.
    pub bind: Option<SocketAddr>,
    /// Public mailboxes at most.
    pub max_mailboxes: u32,
    /// Disk for all of them together (MiB).
    pub disk_mib: u64,
    /// Space per mailbox (MiB).
    pub mailbox_mib: u64,
    /// Largest file (MiB).
    pub file_mib: u64,
    /// Max lifetime of a message (days, 1..=14).
    pub days: u32,
    /// A mailbox its owner has not opened for this many days is deleted.
    pub idle_days: u32,
    /// Deposits per minute in one mailbox.
    pub deposits_per_minute: u32,
    /// Bandwidth per person (KiB/s).
    pub kib_per_second: u32,
    /// Bandwidth for the whole public (KiB/s), both directions together. Eight times less while friends need it.
    pub total_kib_per_second: u32,
    /// Simultaneous connections for the whole public.
    pub connections: u32,
    /// Difficulty of the proof of work when all is quiet (0..=12). One more doubles it: 7 is 1 to 2 s on a PC.
    pub work_bits: u8,
}

impl Default for Public {
    fn default() -> Self {
        Self {
            enabled: false,
            onion: None,
            socket: None,
            bind: None,
            max_mailboxes: 1000,
            disk_mib: 10 * 1024,
            mailbox_mib: 40,
            file_mib: 25,
            days: 7,
            idle_days: 30,
            deposits_per_minute: 30,
            kib_per_second: 512,
            total_kib_per_second: 2048,
            connections: 300,
            work_bits: declined_crypto::work::BASE_BITS,
        }
    }
}

/// The whole configuration file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Public DNS name of the relay, e.g. `monrelais.duckdns.org`. Unused with `tls = "onion"`.
    #[serde(default)]
    pub domain: String,
    /// Onion address given by the Tor program running next to the relay. Works with every `tls` mode.
    #[serde(default)]
    pub onion: Option<String>,
    /// Where the relay waits for that Tor program: plain HTTP, to be reachable by it alone.
    /// Default `127.0.0.1:8080`.
    #[serde(default = "d_onion_bind")]
    pub onion_bind: SocketAddr,
    /// Unix socket the relay also opens for that Tor program, when both only share a directory (relay kept
    /// without any network). Linux only.
    #[serde(default)]
    pub onion_socket: Option<PathBuf>,
    /// With `tls = "onion"`: ordinary HTTPS address of this same relay. Apps without Tor use it; those with Tor keep
    /// the onion address. Reached either through the ports held by `declined-relay porte` (with `cert_path` and `key_path`), or
    /// through a tunnel (Tailscale Funnel, reverse proxy…) that ends TLS here and hands plain HTTP to `onion_socket`.
    /// E.g. `https://monrelais.duckdns.org` or `https://maison.exemple.ts.net:10000`.
    #[serde(default)]
    pub public_url: Option<String>,
    /// Port seen from the Internet (the one forwarded on the router). Default 443.
    #[serde(default = "d_public_port")]
    pub public_port: u16,
    /// Where the relay listens for HTTPS inside the container/host. Default `[::]:8443`.
    #[serde(default = "d_https_bind")]
    pub https_bind: SocketAddr,
    /// QUIC address discovery (helps apps find a direct path for calls). Default true.
    #[serde(default = "d_true")]
    pub quic_discovery: bool,
    /// Where QUIC address discovery listens (UDP). Default `[::]:7842`.
    #[serde(default = "d_quic_bind")]
    pub quic_bind: SocketAddr,
    /// Data directory (keys, state, blobs). Default `/data`.
    #[serde(default = "d_data_dir")]
    pub data_dir: PathBuf,
    /// Certificate mode. Default `acme`.
    #[serde(default = "d_tls")]
    pub tls: TlsMode,
    /// Use Let's Encrypt production (true) or staging (false, for trials).
    #[serde(default = "d_true")]
    pub acme_production: bool,
    /// Optional contact e-mail for Let's Encrypt (without `mailto:`).
    #[serde(default)]
    pub acme_contact: Option<String>,
    /// PEM certificate chain (mode `manual`).
    #[serde(default)]
    pub cert_path: Option<PathBuf>,
    /// PEM private key (mode `manual`).
    #[serde(default)]
    pub key_path: Option<PathBuf>,
    /// Who may use the relay. Default `token`.
    #[serde(default = "d_access")]
    pub relay_access: RelayAccess,
    /// Log filter (tracing `EnvFilter` syntax). IPs are never logged at the default level.
    #[serde(default = "d_log")]
    pub log: String,
    /// Limits.
    #[serde(default)]
    pub limits: Limits,
    /// Service for strangers. Off by default.
    #[serde(default)]
    pub public: Public,
    /// Endpoints allowed to create a mailbox without a pairing code.
    #[serde(default)]
    pub owners: Vec<OwnerEntry>,
}

fn d_public_port() -> u16 {
    443
}
fn d_https_bind() -> SocketAddr {
    "[::]:8443".parse().expect("valid")
}
fn d_onion_bind() -> SocketAddr {
    "127.0.0.1:8080".parse().expect("valid")
}
fn d_quic_bind() -> SocketAddr {
    "[::]:7842".parse().expect("valid")
}
fn d_data_dir() -> PathBuf {
    PathBuf::from("/data")
}
fn d_tls() -> TlsMode {
    TlsMode::Acme
}
fn d_true() -> bool {
    true
}
fn d_access() -> RelayAccess {
    RelayAccess::Token
}
fn d_log() -> String {
    "warn,declined_relay=info,iroh=error,iroh_relay=error,noq=error,noq_proto=error".into()
}

/// Configuration errors.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("lecture de {0}: {1}")]
    Read(PathBuf, std::io::Error),
    #[error("syntaxe TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("configuration invalide: {0}")]
    Invalid(String),
}

impl Config {
    /// Minimal config for local tests: plain HTTP on loopback, no QUIC discovery.
    pub fn local_test(data_dir: PathBuf) -> Self {
        Self {
            domain: "localhost".into(),
            onion: None,
            onion_bind: "127.0.0.1:0".parse().expect("valid"),
            onion_socket: None,
            public_url: None,
            public_port: 0,
            https_bind: "127.0.0.1:0".parse().expect("valid"),
            quic_discovery: false,
            quic_bind: d_quic_bind(),
            data_dir,
            tls: TlsMode::InsecureLocalHttp,
            acme_production: false,
            acme_contact: None,
            cert_path: None,
            key_path: None,
            relay_access: RelayAccess::Token,
            log: d_log(),
            limits: Limits::default(),
            public: Public::default(),
            owners: Vec::new(),
        }
    }

    /// Reads and validates a TOML file.
    pub fn load(path: &std::path::Path) -> Result<Self, ConfigError> {
        let text =
            std::fs::read_to_string(path).map_err(|e| ConfigError::Read(path.to_owned(), e))?;
        Self::parse(&text)
    }

    /// Parses and validates TOML text.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let c: Config = toml::from_str(text)?;
        c.validate()?;
        Ok(c)
    }

    /// Checks every value; fails closed on anything doubtful.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let bad = |m: &str| Err(ConfigError::Invalid(m.to_owned()));
        if self.onion.as_ref().is_some_and(|o| !crate::common::is_onion(o)) {
            return bad("`onion` doit être une adresse .onion v3 (56 caractères + .onion)");
        }
        if let Some(t) = &self.public_url {
            let ok = t.parse::<iroh::RelayUrl>().is_ok_and(|u| u.scheme() == "https" && matches!(u.path(), "" | "/") && u.query().is_none() && u.username().is_empty() && u.host_str().is_some_and(|h| h.contains('.')));
            if !ok {
                return bad("`public_url` doit être une adresse https simple (ex. https://maison.exemple.ts.net:10000)");
            }
            if self.tls != TlsMode::Onion {
                return bad("`public_url` ne sert qu'avec `tls = \"onion\"`");
            }
        }
        let d = self.host();
        if d.is_empty()
            || d.len() > 253
            || !d
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        {
            return bad("`domain` doit être un nom DNS simple (ex. monrelais.duckdns.org)");
        }
        let l = &self.limits;
        if !(1..=14).contains(&l.max_ttl_days) {
            return bad("`limits.max_ttl_days` doit être entre 1 et 14");
        }
        if l.max_tokens_per_mailbox == 0 || l.max_tokens_per_mailbox > 1500 {
            return bad("`limits.max_tokens_per_mailbox` doit être entre 1 et 1500");
        }
        if l.disk_quota_mib == 0 || l.mailbox_quota_mib == 0 || l.max_blob_mib == 0 {
            return bad("les quotas doivent être > 0");
        }
        if l.max_mailboxes == 0
            || l.max_blobs_per_mailbox == 0
            || l.max_mailbox_connections == 0
            || l.max_mailbox_connections_per_node == 0
            || l.max_streams_per_connection == 0
            || l.requests_per_minute_per_token == 0
            || l.requests_per_minute_per_node == 0
            || l.pairing_attempts_per_minute == 0
            || l.max_relay_clients == 0
            || l.max_relay_connections_per_node == 0
            || l.pairing_code_minutes == 0
            || l.partial_upload_ttl_hours == 0
            || l.transfer_idle_secs < 5
        {
            return bad("une limite vaut 0 (ou transfer_idle_secs < 5)");
        }
        let p = &self.public;
        if !(1..=14).contains(&p.days) || p.work_bits > declined_crypto::work::MAX_BITS {
            return bad("`public.days` doit être entre 1 et 14, `public.work_bits` entre 0 et 12");
        }
        if p.max_mailboxes == 0 || p.disk_mib == 0 || p.file_mib == 0 || p.idle_days == 0 || p.deposits_per_minute == 0 || p.kib_per_second == 0 || p.total_kib_per_second == 0 || p.connections == 0 {
            return bad("une limite de `[public]` vaut 0");
        }
        if p.mailbox_mib < p.file_mib {
            return bad("`public.mailbox_mib` doit être au moins `public.file_mib`");
        }
        if let Some(o) = &p.onion {
            if !crate::common::is_onion(o) {
                return bad("`public.onion` doit être une adresse .onion v3 (56 caractères + .onion)");
            }
            if self.onion.as_ref() == Some(o) {
                return bad("`public.onion` doit être une AUTRE adresse que `onion` : celle de tes amis ne se montre jamais aux inconnus");
            }
        }
        let dir = |s: &Option<PathBuf>| s.as_ref().and_then(|s| s.parent()).map(PathBuf::from);
        if dir(&p.socket).is_some() && dir(&p.socket) == dir(&self.onion_socket) {
            return bad("`public.socket` doit être dans un autre dossier que `onion_socket` : le Tor du public ne doit pas voir la prise de tes amis");
        }
        if p.bind.is_some_and(|b| b.port() != 0 && [self.onion_bind.port(), self.https_bind.port()].contains(&b.port())) {
            return bad("`public.bind` doit être un autre port que ceux de tes amis");
        }
        if p.enabled && !self.can_be_public() {
            return bad("`public.enabled` exige `public.onion`, et `public.socket` ou `public.bind` : les inconnus ont leur propre adresse Tor");
        }
        match self.tls {
            TlsMode::InsecureLocalHttp => {
                if !self.https_bind.ip().is_loopback() {
                    return bad(
                        "`tls = \"insecure-local-http\"` n'est permis que sur 127.0.0.1 / ::1",
                    );
                }
                if self.quic_discovery {
                    return bad("la découverte QUIC exige TLS");
                }
            }
            TlsMode::Onion => {
                if self.onion.is_none() {
                    return bad("`tls = \"onion\"` exige `onion`");
                }
                if self.quic_discovery {
                    return bad("`quic_discovery` doit valoir false sans port ouvert");
                }
            }
            TlsMode::Manual => {
                if self.cert_path.is_none() || self.key_path.is_none() {
                    return bad("`tls = \"manual\"` exige `cert_path` et `key_path`");
                }
            }
            TlsMode::Acme => {
                if d == "localhost" || !d.contains('.') {
                    return bad("Let's Encrypt exige un vrai nom DNS public");
                }
            }
        }
        for o in &self.owners {
            if parse_node_id(&o.node_id).is_none() {
                return bad(&format!("`owners`: identifiant invalide {}", o.node_id));
            }
        }
        Ok(())
    }

    /// Strangers have an onion address and a way in of their own, or there is no public service.
    pub fn can_be_public(&self) -> bool {
        self.public.onion.is_some() && (self.public.socket.is_some() || self.public.bind.is_some())
    }

    /// URL strangers use.
    pub fn stranger_url(&self) -> Option<String> {
        self.public.onion.as_ref().map(|o| format!("http://{o}"))
    }

    /// Main listening address.
    pub fn main_bind(&self) -> SocketAddr {
        if self.tls == TlsMode::Onion { self.onion_bind } else { self.https_bind }
    }

    /// URL of the onion address, if there is one.
    pub fn onion_url(&self) -> Option<String> {
        self.onion.as_ref().map(|o| format!("http://{o}"))
    }

    /// Name under which apps know this relay.
    pub fn host(&self) -> &str {
        match (self.tls, &self.onion) {
            (TlsMode::Onion, Some(o)) => o,
            _ => &self.domain,
        }
    }

    /// Public URL that apps use, e.g. `https://monrelais.duckdns.org`.
    pub fn public_url(&self, bound_port: u16) -> String {
        match self.tls {
            TlsMode::InsecureLocalHttp => {
                format!(
                    "http://{}",
                    std::net::SocketAddr::new(self.https_bind.ip(), bound_port)
                )
            }
            TlsMode::Onion => format!("http://{}", self.host()),
            _ if self.public_port == 443 => format!("https://{}", self.domain),
            _ => format!("https://{}:{}", self.domain, self.public_port),
        }
    }

    /// Address printed in pairing lines: the ordinary one when there is one, else [`Self::public_url`].
    pub fn advertised_url(&self, bound_port: u16) -> String {
        self.public_url.clone().unwrap_or_else(|| self.public_url(bound_port))
    }

    /// Onion address to print next to it, when it is not already the main address.
    pub fn advertised_onion(&self) -> Option<String> {
        self.onion.clone().filter(|_| self.tls != TlsMode::Onion || self.public_url.is_some())
    }

    /// URL used by the relay's own mailbox endpoint to reach the relay through loopback.
    pub fn internal_url(&self, bound_port: u16) -> String {
        match self.tls {
            TlsMode::InsecureLocalHttp => self.public_url(bound_port),
            TlsMode::Onion => format!("http://{}:{}", self.host(), bound_port),
            _ => format!("https://{}:{}", self.domain, bound_port),
        }
    }

    /// Example file, commented in French.
    pub fn example() -> &'static str {
        include_str!("../../config.example.toml")
    }
}

/// Parses an iroh endpoint id written as z-base-32 or hex.
pub fn parse_node_id(s: &str) -> Option<iroh::EndpointId> {
    let s = s.trim();
    if let Ok(k) = iroh::EndpointId::from_z32(s) {
        return Some(k);
    }
    s.parse::<iroh::EndpointId>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_parses() {
        let c = Config::parse(Config::example()).unwrap();
        assert_eq!(c.public_port, 443);
        assert_eq!(c.public_url(8443), "https://monrelais.duckdns.org");
        assert_eq!(c.internal_url(8443), "https://monrelais.duckdns.org:8443");
    }

    #[test]
    fn insecure_http_needs_loopback() {
        let mut c = Config::local_test("x".into());
        c.validate().unwrap();
        c.https_bind = "0.0.0.0:80".parse().unwrap();
        assert!(c.validate().is_err());
    }

    #[test]
    fn onion_only_needs_no_domain() {
        let onion = "a".repeat(56) + ".onion";
        let ok = format!("tls = \"onion\"\nquic_discovery = false\nonion = \"{onion}\"\n");
        let c = Config::parse(&ok).unwrap();
        assert_eq!(c.public_url(8080), format!("http://{onion}"));
        assert_eq!(c.main_bind().port(), 8080);
        assert_eq!(c.internal_url(8080), format!("http://{onion}:8080"));
        assert!(Config::parse(&ok.replace("quic_discovery = false\n", "")).is_err());
        assert!(Config::parse("tls = \"onion\"\nquic_discovery = false\n").is_err());
        // Adresse ordinaire en plus : les deux adresses sont annoncées, l'intérieur ne change pas.
        assert_eq!((c.advertised_url(8080), c.advertised_onion()), (format!("http://{onion}"), None));
        let t = Config::parse(&format!("{ok}public_url = \"https://maison.exemple.ts.net:10000\"\n")).unwrap();
        assert_eq!((t.advertised_url(8080), t.advertised_onion()), ("https://maison.exemple.ts.net:10000".into(), Some(onion.clone())));
        assert_eq!((t.public_url(8080), t.internal_url(8080)), (c.public_url(8080), c.internal_url(8080)));
        for bad in ["http://maison.exemple.ts.net", "https://maison.exemple.ts.net/x", "https://a:b@maison.exemple", "maison"] {
            assert!(Config::parse(&format!("{ok}public_url = \"{bad}\"\n")).is_err(), "{bad}");
        }
        assert!(Config::parse("quic_discovery = false\n").is_err());
        // Both addresses: the public one stays the name of the relay.
        let c = Config::parse(&format!("domain = \"a.b\"\nonion = \"{onion}\"\n")).unwrap();
        assert_eq!(c.public_url(8443), "https://a.b");
        assert!(Config::parse("domain = \"a.b\"\nonion = \"court.onion\"\n").is_err());
    }

    #[test]
    fn the_public_service_is_off_by_default_and_needs_tor() {
        let onion = "a".repeat(56) + ".onion";
        let old = format!("tls = \"onion\"\nquic_discovery = false\nonion = \"{onion}\"\n[limits]\nmax_mailboxes = 64\n");
        let c = Config::parse(&old).unwrap();
        assert!(!c.public.enabled && !c.can_be_public(), "jamais de repli sur l'adresse des amis");
        let own = "b".repeat(56) + ".onion";
        let old = old.replace("[limits]", "onion_socket = \"/r/porte/relais.sock\"\n[limits]");
        let with = |o: &str, d: &str| Config::parse(&format!("{old}[public]\nenabled = true\nonion = \"{o}\"\nsocket = \"{d}/public.sock\"\n"));
        assert!(with(&own, "/r/porte-public").unwrap().can_be_public());
        assert!(with(&onion, "/r/porte-public").is_err(), "la même adresse que les amis");
        assert!(with(&own, "/r/porte").is_err(), "le même dossier que les amis");
        assert!(with("relais.exemple.org", "/r/porte-public").is_err());
        assert!(Config::parse(&format!("{old}[public]\nenabled = true\n")).is_err());
        assert!(Config::parse(&format!("{old}[public]\nenabled = true\nonion = \"{own}\"\n")).is_err(), "sans prise");
        assert!(Config::parse("domain = \"a.b\"\n[public]\nenabled = true\n").is_err());
        for bad in ["days = 15", "connections = 0", "file_mib = 50", "work_bits = 13", "inconnu = 1"] {
            assert!(Config::parse(&format!("{old}[public]\n{bad}\n")).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_field_refused() {
        assert!(Config::parse("domain = \"a.b\"\nfoo = 1\n").is_err());
    }
}
