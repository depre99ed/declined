//! En mode Tor, tout doit passer par le proxy : ni UDP, ni question DNS, ni liaison directe. Ici un faux
//! Tor local note ce qu'on lui demande et relie à un vrai relais Declined.

use std::sync::Arc;

use declined_relay::server::{self, config::TlsMode, Config, MailboxService, ManualClock, RunningRelay};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

use super::*;

/// Faux Tor : garde la liste des destinations, relie tout au relais local `port`.
async fn fake_tor(port: u16) -> (String, Arc<Mutex<Vec<proxy::Target>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let log = log.clone();
            tokio::spawn(proxy::serve(s, move |t| async move {
                log.lock().unwrap().push(t);
                TcpStream::connect(("127.0.0.1", port)).await
            }));
        }
    });
    (url, seen)
}

/// Relais sans aucun port ouvert, comme derrière une adresse `.onion`.
async fn onion_relay(dir: &std::path::Path, onion: &str) -> (RunningRelay, String) {
    let mut c = Config::local_test(dir.into());
    c.tls = TlsMode::Onion;
    c.onion = Some(onion.into());
    let run = server::start(c, Arc::new(ManualClock::new(1_800_000_000)), true).await.unwrap();
    let code = MailboxService::create_pairing_code(dir, 1_800_000_000, 60).unwrap();
    (run, code)
}

#[tokio::test(flavor = "multi_thread")]
async fn tor_mode_only_talks_to_the_proxy() {
    let dir = tempfile::tempdir().unwrap();
    let onion = "z".repeat(56) + ".onion";
    let (run, code) = onion_relay(dir.path(), &onion).await;
    let (tor, seen) = fake_tor(run.bound_port).await;
    // Le code d'appairage en attente ouvre le relais, comme un vrai jeton.
    let desc = format!("http://{onion}/#{}", code.replace('-', ""));
    let opt = || NetOptions { relays: vec![RelayDesc::parse(&desc).unwrap()], tor_proxy: Some(tor.clone()), ..Default::default() };
    let (a, _ra) = Net::start([1; 32], opt()).await.unwrap();
    let (b, mut rb) = Net::start([2; 32], opt()).await.unwrap();
    assert!(a.endpoint().bound_sockets().is_empty(), "aucune prise UDP");
    assert!(a.local_addrs().is_empty());
    tokio::spawn(async move {
        while let Some(ev) = rb.recv().await {
            if let Inbound::Request { bytes, reply, .. } = ev {
                let _ = reply.send(bytes);
            }
        }
    });
    // Pièges : une adresse directe et un relais « ordinaire » par son adresse IP.
    let (udp, tcp) = (UdpSocket::bind("127.0.0.1:0").await.unwrap(), TcpListener::bind("127.0.0.1:0").await.unwrap());
    a.add_peer(b.node_id(), &[desc.clone(), format!("http://{}/", tcp.local_addr().unwrap())], &[udp.local_addr().unwrap().to_string()]).await;
    assert_eq!(a.request(b.node_id(), b"coucou").await.unwrap(), b"coucou");
    assert!(!is_direct(&a.live(&EndpointId::from_bytes(&b.node_id()).unwrap()).unwrap()));

    let quiet = Duration::from_millis(500);
    assert!(tokio::time::timeout(quiet, udp.recv_from(&mut [0; 64])).await.is_err(), "un paquet UDP est parti en direct");
    assert!(tokio::time::timeout(quiet, tcp.accept()).await.is_err(), "une connexion est partie en direct");
    let seen = seen.lock().unwrap().clone();
    assert!(seen.iter().any(|t| t.host == onion && t.port == 80));
    // Chaque appareil a son propre nom auprès de Tor : pas de circuit commun.
    let users: HashSet<_> = seen.iter().map(|t| t.user.clone()).collect();
    assert_eq!(users.len(), 2, "{users:?}");
    assert!(!users.contains(""));
}

/// Relais aux deux adresses : un ami par Tor, l'autre par le port ouvert. C'est le même relais, ils se
/// retrouvent ; et celui qui a Tor ne touche jamais l'adresse publique.
#[tokio::test(flavor = "multi_thread")]
async fn friends_meet_with_and_without_tor() {
    let dir = tempfile::tempdir().unwrap();
    let onion = "x".repeat(56) + ".onion";
    let mut c = Config::local_test(dir.path().into());
    c.onion = Some(onion.clone());
    let run = server::start(c, Arc::new(ManualClock::new(1_800_000_000)), true).await.unwrap();
    let code = MailboxService::create_pairing_code(dir.path(), 1_800_000_000, 60).unwrap();
    let (tor, seen) = fake_tor(run.onion_port.unwrap()).await;
    let desc = format!("{}#{}#{onion}", run.public_url, code.replace('-', ""));
    let relays = vec![RelayDesc::parse(&desc).unwrap()];
    let (a, _ra) = Net::start([5; 32], NetOptions { relays: relays.clone(), tor_proxy: Some(tor), ..Default::default() }).await.unwrap();
    let (b, mut rb) = Net::start([6; 32], NetOptions { relays, tor_proxy: None, ..Default::default() }).await.unwrap();
    tokio::spawn(async move {
        while let Some(ev) = rb.recv().await {
            if let Inbound::Request { bytes, reply, .. } = ev {
                let _ = reply.send(bytes);
            }
        }
    });
    a.add_peer(b.node_id(), std::slice::from_ref(&desc), &[]).await;
    assert_eq!(a.request(b.node_id(), b"coucou").await.unwrap(), b"coucou");
    assert!(seen.lock().unwrap().iter().all(|t| t.host == onion));
    assert!(!seen.lock().unwrap().is_empty());
}

/// Appel avec Tor sans cacher son adresse : on se trouve par le relais, à travers Tor, puis la liaison passe
/// en direct. Si l'autre, lui, se cache, elle reste au relais et rien ne part en direct.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_call_leaves_tor_when_both_agree() {
    let dir = tempfile::tempdir().unwrap();
    let onion = "w".repeat(56) + ".onion";
    let (run, code) = onion_relay(dir.path(), &onion).await;
    let (tor, _) = fake_tor(run.bound_port).await;
    let desc = format!("http://{onion}/#{}", code.replace('-', ""));
    let opt = |open| NetOptions { relays: vec![RelayDesc::parse(&desc).unwrap()], tor_proxy: Some(tor.clone()), open, ..Default::default() };
    for both in [true, false] {
        let (a, _ra) = Net::start(rand::random(), opt(true)).await.unwrap();
        let (b, mut rb) = Net::start(rand::random(), opt(both)).await.unwrap();
        let (tx, mut got) = mpsc::channel(4);
        tokio::spawn(async move {
            while let Some(ev) = rb.recv().await {
                if let Inbound::Connection { conn, .. } = ev {
                    let _ = tx.send(conn).await;
                }
            }
        });
        a.add_peer(b.node_id(), std::slice::from_ref(&desc), &[]).await;
        let c = a.dial(b.node_id(), ALPN_CALL).await.unwrap();
        let theirs = got.recv().await.unwrap();
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(if both { 15 } else { 5 }) && !(is_direct(&c) && is_direct(&theirs)) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        println!("direct après {:.1} s : {}", t.elapsed().as_secs_f32(), is_direct(&c));
        assert_eq!((is_direct(&c), is_direct(&theirs)), (both, both));
    }
}

/// Tor pas encore prêt, puis prêt, puis coupé : on attend ou on échoue, jamais de chemin direct.
#[tokio::test(flavor = "multi_thread")]
async fn no_tor_means_no_network() {
    let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy = format!("http://{}", dead.local_addr().unwrap());
    drop(dead);
    let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let desc = format!("http://{}/#00ff", relay.local_addr().unwrap());
    let (a, _ra) = Net::start([3; 32], NetOptions { relays: vec![RelayDesc::parse(&desc).unwrap()], tor_proxy: Some(proxy), ..Default::default() }).await.unwrap();
    a.add_peer([2; 32], &[desc], &["127.0.0.1:9".into()]).await;
    a.endpoint().network_change().await;
    assert!(tokio::time::timeout(Duration::from_secs(5), relay.accept()).await.is_err(), "le relais a été joint sans Tor");
}

/// Sans Tor, une `.onion` n'est ni appelée ni cherchée par une question DNS.
#[tokio::test(flavor = "multi_thread")]
async fn onion_is_ignored_without_tor() {
    let onion = "y".repeat(56) + ".onion";
    let only = RelayDesc::parse(&format!("http://{onion}/#00ff")).unwrap();
    let both = RelayDesc::parse(&format!("http://127.0.0.1:9/#00ff#{onion}")).unwrap();
    let friend = *SecretKey::from_bytes(&[2; 32]).public().as_bytes();
    let (a, _ra) = Net::start([4; 32], NetOptions { relays: vec![only.clone(), both.clone()], tor_proxy: None, ..Default::default() }).await.unwrap();
    a.insert_relay(&only).await;
    a.add_peer(friend, &[only.to_string()], &[]).await;
    assert!(matches!(a.dial(friend, ALPN_MSG).await, Err(NetError::Other(m)) if m.contains("Tor")));
    let kept = a.lookup.get_endpoint_info(EndpointId::from_bytes(&friend).unwrap());
    assert!(kept.is_none_or(|i| i.into_endpoint_addr().addrs.is_empty()));
}

/// Un relais connu par Tor seulement gagne une adresse ordinaire : c'est le même, le jeton reste, et une adresse
/// qui ne vient pas avec SA `.onion` est ignorée.
#[test]
fn a_relay_keeps_its_identity_when_it_gains_an_address() {
    let (o, other) = ("a".repeat(56) + ".onion", "b".repeat(56) + ".onion");
    let d = |s: String| RelayDesc::parse(&s).unwrap();
    let old = d(format!("http://{o}/#abc"));
    let new = d(format!("https://maison.exemple.ts.net:10000/#zzz#{o}"));
    assert!(old.same(&new) && new.same(&old));
    let up = old.with_address_of(&new).unwrap();
    assert_eq!(up.to_string(), format!("https://maison.exemple.ts.net:10000/#abc#{o}"));
    assert_eq!(up.address(true).unwrap().as_str(), format!("http://{o}/"));
    assert!(up.config(false).unwrap().quic.is_none(), "un tunnel ne porte pas l'UDP");
    assert!(up.with_address_of(&new).is_none(), "déjà fait");
    for bad in [format!("https://mechant.exemple/#zzz#{other}"), "https://mechant.exemple/#zzz".into(), format!("http://mechant.exemple/#zzz#{o}")] {
        assert!(old.with_address_of(&d(bad.clone())).is_none(), "{bad}");
    }
}
