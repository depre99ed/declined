//! Integration tests: a real iroh relay + mailbox service on 127.0.0.1, real iroh clients.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use declined_proto::mailbox::{ErrorCode, TokenPolicy};
use declined_relay::client::{ClientError, Deposit, MailboxClient, relay_only_endpoint};
use declined_relay::common::{
    MailboxAddr, PairingTicket, new_blob_id, new_token, relay_token_to_auth_string, token_hash,
};
use declined_relay::server::{self, Config, MailboxService, ManualClock, RunningRelay};
use iroh::{Endpoint, RelayConfig, RelayMap, SecretKey};
use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};

const T0: u64 = 1_900_000_000;

struct Harness {
    relay: RunningRelay,
    clock: Arc<ManualClock>,
    _dir: tempfile::TempDir,
}

fn test_config(dir: &std::path::Path) -> Config {
    let mut c = Config::local_test(dir.to_path_buf());
    c.limits.relay_client_rx_kib_per_second = 0;
    c
}

async fn start_with(cfg: Config, dir: tempfile::TempDir) -> Harness {
    if let Ok(f) = std::env::var("TEST_LOG") {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new(f))
            .with_test_writer()
            .try_init();
    }
    let clock = Arc::new(ManualClock::new(T0));
    let relay = server::start(cfg, clock.clone(), true)
        .await
        .expect("start relay");
    Harness {
        relay,
        clock,
        _dir: dir,
    }
}

async fn start() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let cfg = test_config(dir.path());
    start_with(cfg, dir).await
}

impl Harness {
    fn addr(&self) -> MailboxAddr {
        self.relay.mailbox_addr()
    }

    /// A relay-only endpoint presenting `auth` to the relay. `key = None` = throw-away key.
    async fn endpoint(&self, auth: &str, key: Option<SecretKey>) -> Endpoint {
        let rc = RelayConfig::new(self.relay.public_url.clone(), None).with_auth_token(auth);
        let map = RelayMap::from(rc);
        let ep = match key {
            None => relay_only_endpoint(map, None).await.unwrap(),
            Some(k) => Endpoint::builder(iroh::endpoint::presets::Minimal)
                .secret_key(k)
                .relay_mode(iroh::RelayMode::Custom(map))
                .clear_ip_transports()
                .clear_address_lookup()
                .net_report_config(declined_relay::common::net_report_config())
                .bind()
                .await
                .unwrap(),
        };
        let _ = tokio::time::timeout(Duration::from_secs(10), ep.online()).await;
        ep
    }

    fn pairing_code(&self) -> String {
        MailboxService::create_pairing_code(self.relay.service.data_dir(), T0, 15).unwrap()
    }
}

/// Owner device paired with a fresh mailbox + one registered token.
struct Owner {
    ep: Endpoint,
    client: MailboxClient,
    mailbox: [u8; 32],
    relay_auth: String,
}

async fn pair_owner(h: &Harness) -> Owner {
    let code = h.pairing_code();
    let ticket: PairingTicket = format!(
        "{}{}#{}#{}",
        declined_relay::common::TICKET_PREFIX,
        h.relay.public_url,
        h.relay.endpoint.id().to_z32(),
        code
    )
    .parse()
    .unwrap();
    // Before pairing, the code itself opens the relay.
    let ep = h.endpoint(&ticket.code, Some(SecretKey::generate())).await;
    let client = MailboxClient::connect(&ep, &h.addr()).await.unwrap();
    let p = client.pair(Some(&code.to_lowercase())).await.unwrap();
    Owner {
        ep,
        client,
        mailbox: p.mailbox,
        relay_auth: relay_token_to_auth_string(&p.relay_token),
    }
}

async fn register(o: &Owner, quota: u64, expires_at: Option<u64>) -> [u8; 32] {
    let token = new_token();
    o.client
        .register_token(
            o.mailbox,
            token_hash(&token),
            TokenPolicy {
                quota_bytes: quota,
                expires_at,
            },
        )
        .await
        .unwrap();
    token
}

fn code_of(e: ClientError) -> ErrorCode {
    e.code()
        .unwrap_or_else(|| panic!("expected a relay error, got {e:?}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn pair_deposit_list_fetch_ack() {
    let h = start().await;
    let o = pair_owner(&h).await;
    let token = register(&o, 10 << 20, None).await;

    // Depositor: throw-away key, relay access token from the owner.
    let dep_ep = h.endpoint(&o.relay_auth, None).await;
    assert_ne!(dep_ep.id(), o.ep.id());
    let dep = MailboxClient::connect(&dep_ep, &h.addr()).await.unwrap();
    let b1 = new_blob_id();
    let b2 = new_blob_id();
    dep.deposit_bytes(o.mailbox, token, b1, b"premier message chiffre", 0)
        .await
        .unwrap();
    dep.deposit_bytes(o.mailbox, token, b2, &vec![7u8; 200_000], 3600)
        .await
        .unwrap();
    // Idempotent re-deposit of a complete blob.
    dep.deposit_bytes(o.mailbox, token, b1, b"premier message chiffre", 0)
        .await
        .unwrap();

    let (list, more) = o.client.list(o.mailbox, 0, 100).await.unwrap();
    assert!(!more);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].blob, b1);
    assert_eq!(list[1].blob, b2);
    assert!(list[0].seq < list[1].seq);
    assert_eq!(list[1].expires_at, T0 + 3600);
    assert_eq!(list[0].expires_at, T0 + 14 * 86_400);
    assert_eq!(list[0].token_hash, token_hash(&token));

    let got = o.client.fetch_to_vec(o.mailbox, b1, 1 << 20).await.unwrap();
    assert_eq!(got, b"premier message chiffre");
    // Fetch from an offset (resume).
    let mut s = o.client.fetch(o.mailbox, b2, 150_000).await.unwrap();
    assert_eq!(s.total_len(), 200_000);
    let mut tail = Vec::new();
    s.read_to_end(&mut tail).await.unwrap();
    assert_eq!(tail, vec![7u8; 50_000]);

    // Cursor: nothing after the last seq.
    let (after, _) = o.client.list(o.mailbox, list[1].seq, 100).await.unwrap();
    assert!(after.is_empty());

    let st = o.client.status(o.mailbox).await.unwrap();
    assert_eq!(st.complete_blobs, 2);
    assert_eq!(st.used_bytes, 23 + 200_000);
    let tokens = o.client.list_tokens(o.mailbox).await.unwrap();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].blobs, 2);

    assert_eq!(
        o.client
            .ack(o.mailbox, &[b1, b2, new_blob_id()])
            .await
            .unwrap(),
        2
    );
    let (list, _) = o.client.list(o.mailbox, 0, 100).await.unwrap();
    assert!(list.is_empty());
    assert_eq!(o.client.status(o.mailbox).await.unwrap().used_bytes, 0);
    // Files are really gone.
    let files = std::fs::read_dir(h.relay.service.data_dir().join("blobs"))
        .unwrap()
        .count();
    assert_eq!(files, 0);
    h.relay.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn refusals_are_uniform_and_fail_closed() {
    let h = start().await;
    let o = pair_owner(&h).await;
    let token = register(&o, 1 << 20, None).await;
    let dep_ep = h.endpoint(&o.relay_auth, None).await;
    let dep = MailboxClient::connect(&dep_ep, &h.addr()).await.unwrap();

    // Unknown token.
    let e = dep
        .deposit_bytes(o.mailbox, new_token(), new_blob_id(), b"x", 0)
        .await
        .unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Unauthorized);
    // Unknown mailbox, valid token.
    let e = dep
        .deposit_bytes([9; 32], token, new_blob_id(), b"x", 0)
        .await
        .unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Unauthorized);
    // A depositor is not an owner.
    let e = dep.list(o.mailbox, 0, 10).await.unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Unauthorized);
    let e = dep.delete_mailbox(o.mailbox).await.unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Unauthorized);
    // Bad pairing code; pairing code reuse.
    let e = dep.pair(Some("0000-0000-0000")).await.unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Unauthorized);
    let e = dep.pair(None).await.unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Unauthorized);

    // Revocation (with purge of what the token deposited).
    let b = new_blob_id();
    dep.deposit_bytes(o.mailbox, token, b, b"avant revocation", 0)
        .await
        .unwrap();
    o.client
        .revoke_token(o.mailbox, token_hash(&token), true)
        .await
        .unwrap();
    let e = dep
        .deposit_bytes(o.mailbox, token, new_blob_id(), b"apres", 0)
        .await
        .unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Unauthorized);
    assert!(o.client.list(o.mailbox, 0, 10).await.unwrap().0.is_empty());

    // Blob id reused by another token = conflict.
    let t2 = register(&o, 1 << 20, None).await;
    let t3 = register(&o, 1 << 20, None).await;
    let b = new_blob_id();
    dep.deposit_bytes(o.mailbox, t2, b, b"a", 0).await.unwrap();
    let e = dep
        .deposit_bytes(o.mailbox, t3, b, b"a", 0)
        .await
        .unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Conflict);
    h.relay.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn relay_refuses_endpoints_without_access_token() {
    let h = start().await;
    let o = pair_owner(&h).await;
    // A stranger with a wrong relay token cannot even reach the mailbox service.
    let ep = h.endpoint(&"ab".repeat(32), None).await;
    let r = tokio::time::timeout(
        Duration::from_secs(8),
        MailboxClient::connect(&ep, &h.addr()),
    )
    .await;
    assert!(!matches!(r, Ok(Ok(_))), "stranger reached the mailbox");
    // The used pairing code no longer opens the relay.
    let ok = h.relay.service.relay_access_allowed(Some(&o.relay_auth));
    assert!(ok);
    assert!(!h.relay.service.relay_access_allowed(Some("0000-0000-0000")));
    assert!(!h.relay.service.relay_access_allowed(None));
    // Rotation invalidates the old relay token.
    let new = o.client.rotate_relay_token(o.mailbox).await.unwrap();
    assert!(!h.relay.service.relay_access_allowed(Some(&o.relay_auth)));
    assert!(
        h.relay
            .service
            .relay_access_allowed(Some(&relay_token_to_auth_string(&new)))
    );
    h.relay.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn quotas_are_enforced() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = test_config(dir.path());
    cfg.limits.max_blob_mib = 1;
    cfg.limits.mailbox_quota_mib = 3;
    let h = start_with(cfg, dir).await;
    let o = pair_owner(&h).await;
    let small = register(&o, 100_000, None).await;
    let big = register(&o, 100 << 20, None).await; // clamped to the 3 MiB mailbox quota
    let dep_ep = h.endpoint(&o.relay_auth, None).await;
    let dep = MailboxClient::connect(&dep_ep, &h.addr()).await.unwrap();

    dep.deposit_bytes(o.mailbox, small, new_blob_id(), &[1; 60_000], 0)
        .await
        .unwrap();
    let e = dep
        .deposit_bytes(o.mailbox, small, new_blob_id(), &[1; 60_000], 0)
        .await
        .unwrap_err();
    assert_eq!(code_of(e), ErrorCode::QuotaExceeded);
    let e = dep
        .deposit_bytes(o.mailbox, big, new_blob_id(), &vec![1; (1 << 20) + 1], 0)
        .await
        .unwrap_err();
    assert_eq!(code_of(e), ErrorCode::TooLarge);
    for _ in 0..2 {
        dep.deposit_bytes(o.mailbox, big, new_blob_id(), &vec![2; 1 << 20], 0)
            .await
            .unwrap();
    }
    // 60 000 + 2 MiB used; another MiB exceeds the 3 MiB mailbox quota.
    let e = dep
        .deposit_bytes(o.mailbox, big, new_blob_id(), &vec![3; 1 << 20], 0)
        .await
        .unwrap_err();
    assert_eq!(code_of(e), ErrorCode::QuotaExceeded);
    h.relay.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ttl_purge_and_token_expiry_with_injected_clock() {
    let h = start().await;
    let o = pair_owner(&h).await;
    let token = register(&o, 1 << 20, None).await;
    let short = register(&o, 1 << 20, Some(T0 + 600)).await;
    let dep_ep = h.endpoint(&o.relay_auth, None).await;
    let dep = MailboxClient::connect(&dep_ep, &h.addr()).await.unwrap();
    let keep = new_blob_id();
    dep.deposit_bytes(o.mailbox, token, new_blob_id(), b"une heure", 3600)
        .await
        .unwrap();
    dep.deposit_bytes(o.mailbox, token, keep, b"max", 0)
        .await
        .unwrap();
    // A TTL above the maximum is clamped to 14 days.
    let (l, _) = o.client.list(o.mailbox, 0, 10).await.unwrap();
    assert_eq!(l.len(), 2);

    h.clock.advance(3601);
    assert_eq!(h.relay.service.purge_expired().await, 1);
    let (l, _) = o.client.list(o.mailbox, 0, 10).await.unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].blob, keep);
    // The short-lived token expired (600 s) and is refused.
    let e = dep
        .deposit_bytes(o.mailbox, short, new_blob_id(), b"trop tard", 0)
        .await
        .unwrap_err();
    assert_eq!(code_of(e), ErrorCode::Unauthorized);
    assert_eq!(o.client.list_tokens(o.mailbox).await.unwrap().len(), 1);

    h.clock.advance(14 * 86_400);
    assert_eq!(h.relay.service.purge_expired().await, 1);
    assert!(o.client.list(o.mailbox, 0, 10).await.unwrap().0.is_empty());
    h.relay.shutdown().await;
}

/// Yields bytes `pos..limit` of a deterministic pattern, then ends, fails (`fail`) or never
/// returns (`stall`, simulates a hung sender).
struct Pattern {
    pos: u64,
    limit: u64,
    fail: bool,
    stall: bool,
}

fn pattern_byte(i: u64) -> u8 {
    (i.wrapping_mul(2_654_435_761) >> 13) as u8
}

impl AsyncRead for Pattern {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.pos >= self.limit {
            if self.stall {
                return Poll::Pending;
            }
            if self.fail {
                return Poll::Ready(Err(std::io::Error::other("coupure simulée")));
            }
            return Poll::Ready(Ok(()));
        }
        let n = (self.limit - self.pos)
            .min(buf.remaining() as u64)
            .min(32 * 1024);
        let start = self.pos;
        let bytes: Vec<u8> = (start..start + n).map(pattern_byte).collect();
        buf.put_slice(&bytes);
        self.pos += n;
        Poll::Ready(Ok(()))
    }
}

async fn hash_stream<R: AsyncRead + Unpin>(mut r: R) -> (blake3::Hash, u64) {
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf).await.unwrap();
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    (h.finalize(), n)
}

#[tokio::test(flavor = "multi_thread")]
async fn interrupted_deposit_resumes() {
    let h = start().await;
    let o = pair_owner(&h).await;
    let token = register(&o, 10 << 20, None).await;
    let total = 300_000u64;
    let blob = new_blob_id();
    let mut d = Deposit {
        mailbox: o.mailbox,
        token,
        blob,
        total_len: total,
        offset: 0,
        ttl_secs: 0,
    };

    // First attempt: sends 200 000 bytes then stalls; we then kill its connection.
    let ep1 = h.endpoint(&o.relay_auth, None).await;
    let c1 = MailboxClient::connect(&ep1, &h.addr()).await.unwrap();
    let d1 = d.clone();
    let task = tokio::spawn(async move {
        c1.deposit(
            &d1,
            Pattern {
                pos: 0,
                limit: 200_000,
                fail: false,
                stall: true,
            },
        )
        .await
    });
    // Watch progress from another throw-away endpoint.
    let ep2 = h.endpoint(&o.relay_auth, None).await;
    let c2 = MailboxClient::connect(&ep2, &h.addr()).await.unwrap();
    let mut received = 0;
    for _ in 0..100 {
        match c2.deposit_status(o.mailbox, token, blob).await {
            Ok(p) if p.received >= 131_072 => {
                assert!(!p.complete);
                assert_eq!(p.total_len, total);
                received = p.received;
                break;
            }
            Ok(_) | Err(ClientError::Refused(ErrorCode::NotFound)) => {}
            Err(e) => panic!("{e:?}"),
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        received >= 131_072,
        "relay never committed the first chunks"
    );
    task.abort();
    ep1.close().await;
    // Not visible to the owner while incomplete.
    assert!(o.client.list(o.mailbox, 0, 10).await.unwrap().0.is_empty());

    // Resume from what the relay has (whole 64 KiB chunks only).
    d.offset = c2
        .deposit_status(o.mailbox, token, blob)
        .await
        .unwrap()
        .received;
    assert_eq!(d.offset % 65_536, 0);
    assert!(d.offset >= 131_072 && d.offset <= 196_608);
    let mut done = false;
    for _ in 0..3 {
        let r = c2
            .deposit(
                &d,
                Pattern {
                    pos: d.offset,
                    limit: total,
                    fail: false,
                    stall: false,
                },
            )
            .await;
        match r {
            Ok(n) => {
                assert_eq!(n, total);
                done = true;
                break;
            }
            Err(ClientError::Refused(ErrorCode::OffsetMismatch { received })) => {
                d.offset = received
            }
            Err(e) => panic!("{e:?}"),
        }
    }
    assert!(done);

    let (l, _) = o.client.list(o.mailbox, 0, 10).await.unwrap();
    assert_eq!(l.len(), 1);
    let (got, n) = hash_stream(o.client.fetch(o.mailbox, blob, 0).await.unwrap()).await;
    let (want, _) = hash_stream(Pattern {
        pos: 0,
        limit: total,
        fail: false,
        stall: false,
    })
    .await;
    assert_eq!(n, total);
    assert_eq!(got, want);
    h.relay.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn large_blob_is_streamed() {
    let h = start().await;
    let o = pair_owner(&h).await;
    let token = register(&o, 100 << 20, None).await;
    let total = 50 * 1024 * 1024u64;
    let blob = new_blob_id();
    let ep = h.endpoint(&o.relay_auth, None).await;
    let dep = MailboxClient::connect(&ep, &h.addr()).await.unwrap();
    let d = Deposit {
        mailbox: o.mailbox,
        token,
        blob,
        total_len: total,
        offset: 0,
        ttl_secs: 0,
    };
    let t = std::time::Instant::now();
    dep.deposit(
        &d,
        Pattern {
            pos: 0,
            limit: total,
            fail: false,
            stall: false,
        },
    )
    .await
    .unwrap();
    let up = t.elapsed();
    let t = std::time::Instant::now();
    let (got, n) = hash_stream(o.client.fetch(o.mailbox, blob, 0).await.unwrap()).await;
    let down = t.elapsed();
    let (want, _) = hash_stream(Pattern {
        pos: 0,
        limit: total,
        fail: false,
        stall: false,
    })
    .await;
    assert_eq!(n, total);
    assert_eq!(got, want);
    eprintln!("50 MiB: dépôt {up:?}, relève {down:?}");
    // At rest: the file on disk is not the plaintext.
    let f = std::fs::read_dir(h.relay.service.data_dir().join("blobs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut head = vec![0u8; 4096];
    use std::io::Read;
    std::fs::File::open(f)
        .unwrap()
        .read_exact(&mut head)
        .unwrap();
    let plain: Vec<u8> = (0..4096u64).map(pattern_byte).collect();
    assert!(!head.windows(64).any(|w| plain.windows(64).any(|p| p == w)));
    h.relay.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn state_survives_restart_and_mailbox_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = test_config(dir.path());
    let path = dir.path().to_path_buf();
    let h = start_with(cfg.clone(), dir).await;
    let o = pair_owner(&h).await;
    let token = register(&o, 1 << 20, None).await;
    let b = new_blob_id();
    {
        let ep = h.endpoint(&o.relay_auth, None).await;
        let dep = MailboxClient::connect(&ep, &h.addr()).await.unwrap();
        dep.deposit_bytes(o.mailbox, token, b, b"persistant", 0)
            .await
            .unwrap();
    }
    let node = h.relay.endpoint.id();
    let Harness { relay, _dir, .. } = h;
    relay.shutdown().await;
    o.ep.close().await;

    let relay = server::start(cfg, Arc::new(ManualClock::new(T0 + 60)), true)
        .await
        .unwrap();
    assert_eq!(relay.endpoint.id(), node, "stable mailbox identity");
    let h = Harness {
        relay,
        clock: Arc::new(ManualClock::new(T0)),
        _dir,
    };
    assert!(h.relay.service.relay_access_allowed(Some(&o.relay_auth)));
    let s = server::service::summary(&path).unwrap();
    assert_eq!((s.mailboxes, s.tokens, s.blob_files), (1, 1, 1));
    // Same owner key, after restart.
    let ep = h
        .endpoint(&o.relay_auth, Some(o.ep.secret_key().clone()))
        .await;
    let c = MailboxClient::connect(&ep, &h.addr()).await.unwrap();
    assert_eq!(
        c.fetch_to_vec(o.mailbox, b, 1024).await.unwrap(),
        b"persistant"
    );
    // Panic button: everything goes.
    c.delete_mailbox(o.mailbox).await.unwrap();
    assert_eq!(
        code_of(c.list(o.mailbox, 0, 1).await.unwrap_err()),
        ErrorCode::Unauthorized
    );
    assert!(!h.relay.service.relay_access_allowed(Some(&o.relay_auth)));
    let s = server::service::summary(&path).unwrap();
    assert_eq!((s.mailboxes, s.blob_files), (0, 0));
    h.relay.shutdown().await;
}

/// Production-like path: HTTPS with a real certificate check, the relay's DNS name, the
/// mailbox endpoint reaching its own relay through the loopback resolver, QUIC address
/// discovery enabled, relay protocol v3 with two relay URLs (public + internal).
#[tokio::test(flavor = "multi_thread")]
async fn tls_hostname_and_loopback_resolver() {
    let dir = tempfile::tempdir().unwrap();
    let domain = "relais.declined.test";
    let ck = rcgen::generate_simple_self_signed(vec![domain.to_string()]).unwrap();
    let cert_path = dir.path().join("cert.pem");
    let key_path = dir.path().join("key.pem");
    std::fs::write(&cert_path, ck.cert.pem()).unwrap();
    std::fs::write(&key_path, ck.signing_key.serialize_pem()).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut cfg = Config::local_test(dir.path().join("data"));
    cfg.domain = domain.into();
    cfg.public_port = port;
    cfg.https_bind = format!("127.0.0.1:{port}").parse().unwrap();
    cfg.tls = server::config::TlsMode::Manual;
    cfg.cert_path = Some(cert_path);
    cfg.key_path = Some(key_path);
    cfg.quic_discovery = true;
    cfg.quic_bind = "127.0.0.1:0".parse().unwrap();
    let h = start_with(cfg, dir).await;
    assert_eq!(
        h.relay.public_url.to_string(),
        format!("https://{domain}:{port}/")
    );
    assert!(h.relay.relay.quic_addr().is_some());

    let resolver = || {
        iroh::dns::DnsResolver::custom(server::LoopbackResolver::new(
            domain,
            format!("127.0.0.1:{port}").parse().unwrap(),
        ))
    };
    let ca = || iroh::tls::CaTlsConfig::custom_roots([ck.cert.der().clone()]);
    let make_ep = |auth: String| {
        let rc = RelayConfig::new(h.relay.public_url.clone(), None).with_auth_token(auth);
        Endpoint::builder(iroh::endpoint::presets::Minimal)
            .relay_mode(iroh::RelayMode::Custom(RelayMap::from(rc)))
            .clear_ip_transports()
            .clear_address_lookup()
            .net_report_config(declined_relay::common::net_report_config())
            .dns_resolver(resolver())
            .ca_tls_config(ca())
            .min_relay_protocol_version(iroh::RelayProtocolVersion::V3)
            .bind()
    };
    let code = h.pairing_code();
    let owner_ep = make_ep(code.clone()).await.unwrap();
    let owner = MailboxClient::connect(&owner_ep, &h.addr()).await.unwrap();
    let p = owner.pair(Some(&code)).await.unwrap();
    let token = new_token();
    owner
        .register_token(
            p.mailbox,
            token_hash(&token),
            TokenPolicy {
                quota_bytes: 1 << 20,
                expires_at: None,
            },
        )
        .await
        .unwrap();
    let dep_ep = make_ep(relay_token_to_auth_string(&p.relay_token))
        .await
        .unwrap();
    let dep = MailboxClient::connect(&dep_ep, &h.addr()).await.unwrap();
    let b = new_blob_id();
    dep.deposit_bytes(p.mailbox, token, b, b"via TLS", 0)
        .await
        .unwrap();
    assert_eq!(
        owner.fetch_to_vec(p.mailbox, b, 1024).await.unwrap(),
        b"via TLS"
    );
    // Without the right CA the relay is not trusted (no silent downgrade).
    let rc = RelayConfig::new(h.relay.public_url.clone(), None)
        .with_auth_token(relay_token_to_auth_string(&p.relay_token));
    let untrusting = Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Custom(RelayMap::from(rc)))
        .clear_ip_transports()
        .clear_address_lookup()
        .dns_resolver(resolver())
        .bind()
        .await
        .unwrap();
    let r = tokio::time::timeout(
        Duration::from_secs(6),
        MailboxClient::connect(&untrusting, &h.addr()),
    )
    .await;
    assert!(!matches!(r, Ok(Ok(_))));
    h.relay.shutdown().await;
}
