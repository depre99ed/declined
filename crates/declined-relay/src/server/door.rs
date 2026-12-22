//! Public door of the relay when it has no network of its own.
//!
//! Visitors reach it through `gate`, a separate program that holds the ports and hands over nothing but bytes. This
//! module ends TLS and passes plain HTTP to the relay's own loopback listener. It also answers "here is the address I see you from" (QUIC address discovery), which lets
//! two apps behind home routers find a direct path.

use std::{
    io,
    net::SocketAddr,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    task::{Context, Poll},
    time::{Duration, Instant, SystemTime},
};

use rustls::{
    pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
    server::{ClientHello, ResolvesServerCert},
    sign::CertifiedKey,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    sync::Semaphore,
};
use tokio_rustls::TlsAcceptor;

use super::gate::{visitor, Visitors, MAX_CONNECTIONS};

/// Same value as iroh's address discovery service.
const ALPN_ADDRESS: &[u8] = b"/iroh-qad/0";
/// Let's Encrypt checking that the name leads here (RFC 8737).
const ALPN_PROOF: &[u8] = b"acme-tls/1";

/// Certificate read from disk, and read again when the file changes: a renewal needs no restart.
#[derive(Debug)]
pub struct Certificate {
    cert: PathBuf,
    key: PathBuf,
    now: Mutex<(Option<SystemTime>, Instant, Option<Arc<CertifiedKey>>)>,
}

impl Certificate {
    /// Fails if the files cannot be used.
    pub fn open(cert: &Path, key: &Path) -> Result<Arc<Self>, String> {
        let c = Self { cert: cert.into(), key: key.into(), now: Mutex::new((None, Instant::now(), None)) };
        let k = c.read()?;
        *c.now.lock().expect("poisoned") = (c.changed_at(), Instant::now(), Some(Arc::new(k)));
        Ok(Arc::new(c))
    }

    fn changed_at(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.cert).and_then(|m| m.modified()).ok()
    }

    fn read(&self) -> Result<CertifiedKey, String> {
        let certs = CertificateDer::pem_file_iter(&self.cert).and_then(|i| i.collect::<Result<Vec<_>, _>>()).map_err(|e| format!("certificat {} : {e}", self.cert.display()))?;
        let key = PrivateKeyDer::from_pem_file(&self.key).map_err(|e| format!("clé {} : {e}", self.key.display()))?;
        CertifiedKey::from_der(certs, key, &iroh_relay::tls::default_provider()).map_err(|e| format!("certificat et clé : {e}"))
    }

    fn current(&self) -> Option<Arc<CertifiedKey>> {
        let mut n = self.now.lock().expect("poisoned");
        if n.1.elapsed() > Duration::from_secs(60) {
            n.1 = Instant::now();
            let at = self.changed_at();
            if at != n.0 {
                // A half-written pair is refused: the old one stays until the next look.
                match self.read() {
                    Ok(k) => {
                        n.0 = at;
                        n.2 = Some(Arc::new(k));
                        tracing::info!("nouveau certificat chargé");
                    }
                    Err(e) => tracing::warn!("nouveau certificat illisible, l'ancien reste : {e}"),
                }
            }
        }
        n.2.clone()
    }
}

impl ResolvesServerCert for Certificate {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        if inspector(&hello) {
            return proof(self.cert.parent()?);
        }
        self.current()
    }
}

fn inspector(hello: &ClientHello<'_>) -> bool {
    hello.alpn().is_some_and(|mut a| a.next() == Some(ALPN_PROOF) && a.next().is_none())
}

/// The certificate left by `declined-relay nom` for the time of the check, if there is one.
fn proof(dir: &Path) -> Option<Arc<CertifiedKey>> {
    let (cert, key) = super::name::PROOF;
    let certs = CertificateDer::pem_file_iter(dir.join(cert)).ok()?.collect::<Result<Vec<_>, _>>().ok()?;
    let key = PrivateKeyDer::from_pem_file(dir.join(key)).ok()?;
    let key = iroh_relay::tls::default_provider().key_provider.load_private_key(key).ok()?;
    // Not `from_der`: it refuses the critical extension this certificate exists for.
    Some(Arc::new(CertifiedKey::new(certs, key)))
}

#[derive(Debug)]
struct ProofOnly(Arc<CertifiedKey>);

impl ResolvesServerCert for ProofOnly {
    fn resolve(&self, hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        inspector(&hello).then(|| self.0.clone())
    }
}

/// A door that answers Let's Encrypt and nobody else, for the very first certificate.
pub fn proof_only(dir: &Path) -> Result<Arc<rustls::ServerConfig>, String> {
    let p = proof(dir).ok_or("preuve illisible")?;
    Ok(Arc::new(tls(Arc::new(ProofOnly(p)), &[ALPN_PROOF])))
}

fn tls(cert: Arc<dyn ResolvesServerCert>, alpn: &[&[u8]]) -> rustls::ServerConfig {
    let mut c = rustls::ServerConfig::builder_with_provider(iroh_relay::tls::default_provider())
        .with_safe_default_protocol_versions()
        .expect("protocols supported by the default provider")
        .with_no_client_auth()
        .with_cert_resolver(cert);
    c.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    c
}

/// Time to prove one is an app of this relay: TLS, then the switch to the relay's protocol.
const HELLO: Duration = Duration::from_secs(5);
const SWITCH: Duration = Duration::from_secs(15);

/// Ends TLS for one visitor and passes plain HTTP to `to`, the relay's loopback listener. Whoever does not become a
/// relay client quickly is shown out: an idle stranger must not keep a place.
pub async fn https<S: AsyncRead + AsyncWrite + Unpin>(s: S, acceptor: &TlsAcceptor, to: SocketAddr) {
    let Ok(Ok(mut s)) = tokio::time::timeout(HELLO, acceptor.accept(s)).await else { return };
    if s.get_ref().1.alpn_protocol() == Some(ALPN_PROOF) {
        return; // Let's Encrypt has seen what it came for
    }
    let Ok(relay) = TcpStream::connect(to).await else { return };
    let _ = relay.set_nodelay(true);
    let switched = Arc::new(AtomicBool::new(false));
    let mut relay = FirstAnswer { inner: relay, seen: false, switched: switched.clone() };
    tokio::select! {
        _ = tokio::io::copy_bidirectional(&mut s, &mut relay) => {}
        _ = async {
            tokio::time::sleep(SWITCH).await;
            if switched.load(Ordering::Relaxed) {
                std::future::pending::<()>().await;
            }
        } => {}
    }
}

/// Watches the relay's first answer: `101` means the visitor became a client.
struct FirstAnswer {
    inner: TcpStream,
    seen: bool,
    switched: Arc<AtomicBool>,
}

impl AsyncRead for FirstAnswer {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let from = b.filled().len();
        let r = Pin::new(&mut self.inner).poll_read(cx, b);
        if !self.seen && b.filled().len() > from {
            self.seen = true;
            self.switched.store(b.filled()[from..].starts_with(b"HTTP/1.1 101"), Ordering::Relaxed);
        }
        r
    }
}

impl AsyncWrite for FirstAnswer {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, b: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, b)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

pub fn acceptor(cert: Arc<Certificate>) -> TlsAcceptor {
    TlsAcceptor::from(Arc::new(tls(cert, &[b"http/1.1", ALPN_PROOF])))
}

/// Tells every visitor of `socket` the address it is seen from, and nothing else.
pub async fn addresses(socket: Box<dyn noq::AsyncUdpSocket>, cert: Arc<Certificate>) -> Result<(), String> {
    let crypto = noq::crypto::rustls::QuicServerConfig::try_from(tls(cert, &[ALPN_ADDRESS])).map_err(|e| e.to_string())?;
    let mut config = noq::ServerConfig::with_crypto(Arc::new(crypto));
    let t = Arc::get_mut(&mut config.transport).expect("not used yet");
    t.max_concurrent_uni_streams(0_u8.into())
        .max_concurrent_bidi_streams(0_u8.into())
        .datagram_receive_buffer_size(None)
        .max_idle_timeout(Some(noq::VarInt::from_u32(60_000).into()))
        .send_observed_address_reports(true);
    let ep = noq::Endpoint::new_with_abstract_socket(Default::default(), Some(config), socket, Arc::new(noq::TokioRuntime)).map_err(|e| e.to_string())?;
    let (slots, visitors) = (Arc::new(Semaphore::new(MAX_CONNECTIONS)), Arc::new(Visitors::default()));
    while let Some(i) = ep.accept().await {
        // A forged source address must not make us answer someone else.
        if !i.remote_address_validated() {
            let _ = i.retry();
            continue;
        }
        let (Ok(slot), Some(pass)) = (slots.clone().try_acquire_owned(), visitors.enter(visitor(i.remote_address().ip()), Instant::now())) else {
            i.refuse();
            continue;
        };
        tokio::spawn(async move {
            if let Ok(Ok(c)) = tokio::time::timeout(Duration::from_secs(10), i).await {
                c.closed().await;
            }
            drop((slot, pass));
        });
    }
    Ok(())
}
