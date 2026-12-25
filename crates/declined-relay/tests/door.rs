//! The relay's public door, on ready-made sockets, with real iroh apps: HTTPS works, each app learns the address it
//! is seen from, and nobody enters without the right key.

use std::{net::UdpSocket, sync::Arc, time::Duration};

use declined_relay::server::{self, config::TlsMode, door, Config, MailboxService, ManualClock};
use iroh::{endpoint::presets, tls::CaTlsConfig, Endpoint, RelayConfig, RelayMap, RelayMode, TransportAddr};

const T0: u64 = 1_900_000_000;
const NAME: &str = "relais.declined.test";

fn write_pair(dir: &std::path::Path) -> rcgen::CertifiedKey<rcgen::KeyPair> {
    let ck = rcgen::generate_simple_self_signed(vec![NAME.to_string()]).unwrap();
    std::fs::write(dir.join("cle.pem"), ck.signing_key.serialize_pem()).unwrap();
    std::fs::write(dir.join("certificat.pem"), ck.cert.pem()).unwrap();
    ck
}

#[tokio::test(flavor = "multi_thread")]
async fn apps_enter_and_learn_their_own_address() {
    let dir = tempfile::tempdir().unwrap();
    let ck = write_pair(dir.path());
    let (tcp, udp) = (tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
    let (port, quic) = (tcp.local_addr().unwrap().port(), udp.local_addr().unwrap().port());
    let url = format!("https://{NAME}:{port}");

    let mut c = Config::local_test(dir.path().join("donnees"));
    c.tls = TlsMode::Onion;
    c.onion = Some("a".repeat(56) + ".onion");
    c.public_url = Some(url.clone());
    let run = server::start(c, Arc::new(ManualClock::new(T0)), true).await.unwrap();
    let cert = door::Certificate::open(&dir.path().join("certificat.pem"), &dir.path().join("cle.pem")).unwrap();
    let (tls, to) = (door::acceptor(cert.clone()), ([127, 0, 0, 1], run.bound_port).into());
    tokio::spawn(async move {
        while let Ok((s, _)) = tcp.accept().await {
            let tls = tls.clone();
            tokio::spawn(async move { door::https(s, &tls, to).await });
        }
    });
    udp.set_nonblocking(true).unwrap();
    use noq::Runtime;
    tokio::spawn(door::addresses(noq::TokioRuntime.wrap_udp_socket(udp).unwrap(), cert));

    let app = |auth: String, ck: &rcgen::CertifiedKey<rcgen::KeyPair>| {
        let mut rc = RelayConfig::from(url.parse::<iroh::RelayUrl>().unwrap()).with_auth_token(auth);
        rc.quic = Some(iroh_relay::RelayQuicConfig::new(quic));
        let ca = CaTlsConfig::custom_roots([ck.cert.der().clone()]);
        let dns = iroh::dns::DnsResolver::custom(server::LoopbackResolver::new(NAME, ([127, 0, 0, 1], port).into()));
        // Sous Windows, une prise ouverte à tout le réseau ferait apparaître une demande du pare-feu.
        let b = Endpoint::builder(presets::Minimal);
        let b = if cfg!(windows) { b.clear_ip_transports().bind_addr((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap() } else { b };
        async move { b.relay_mode(RelayMode::Custom(RelayMap::from(rc))).clear_address_lookup().net_report_config(declined_relay::common::net_report_config()).ca_tls_config(ca).dns_resolver(dns).alpns(vec![b"essai".to_vec()]).bind().await.unwrap() }
    };
    let code = || MailboxService::create_pairing_code(run.service.data_dir(), T0, 15).unwrap();
    let (a, b) = (app(code(), &ck).await, app(code(), &ck).await);
    for e in [&a, &b] {
        tokio::time::timeout(Duration::from_secs(15), e.online()).await.expect("entre par la porte publique");
    }
    // L'adresse vue par le relais : ici 127.0.0.1, que l'appli ne s'attribue jamais seule.
    let seen = async {
        while !a.addr().addrs.iter().any(|t| matches!(t, TransportAddr::Ip(s) if s.ip().is_loopback())) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(20), seen).await.expect("apprend son adresse");

    // Sans code ni jeton, le relais refuse ; un mauvais certificat n'est pas accepté par l'appli.
    let stranger = app("inconnu".into(), &ck).await;
    assert!(tokio::time::timeout(Duration::from_secs(4), stranger.online()).await.is_err());
    let other = rcgen::generate_simple_self_signed(vec![NAME.to_string()]).unwrap();
    assert!(tokio::time::timeout(Duration::from_secs(4), app(code(), &other).await.online()).await.is_err());

    // Un inconnu qui se tait est mis dehors ; un ami relié reste.
    let mut idle = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let t = std::time::Instant::now();
    let mut one = [0; 1];
    let _ = tokio::time::timeout(Duration::from_secs(12), tokio::io::AsyncReadExt::read(&mut idle, &mut one)).await.expect("fermé par la porte");
    assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
    tokio::time::sleep(Duration::from_secs(12)).await;
    tokio::time::timeout(Duration::from_secs(5), a.online()).await.expect("toujours relié");
}
