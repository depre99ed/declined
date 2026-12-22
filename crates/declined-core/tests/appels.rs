//! Appels par un relais : l'adresse IP de celui qui la cache ne sort jamais, et on s'entend.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_core::net::proxy;
use declined_crypto::vault::KdfParams;
use declined_proto::wire::BuildProof;
use declined_relay::server::{self, Config, MailboxService, ManualClock, RunningRelay};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const PW: &str = "un mot de passe";
const T0: u64 = 1_900_000_000;

struct Pc {
    app: Arc<App>,
    _dir: tempfile::TempDir,
    id: String,
    /// Trames de voix reçues : (numéro, instant).
    heard: Arc<Mutex<Vec<(u16, Instant)>>>,
}

impl Pc {
    async fn new(name: &str) -> Pc {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap());
        let heard: Arc<Mutex<Vec<(u16, Instant)>>> = Arc::default();
        let h = heard.clone();
        app.set_media_sink(Arc::new(move |f: Vec<u8>| {
            if f.get(32) == Some(&0) && f.len() > 44 {
                h.lock().unwrap().push((u16::from_be_bytes([f[42], f[43]]), Instant::now()));
            }
        }));
        let mut p = Pc { app, _dir: dir, id: String::new(), heard };
        p.id = p.call("createIdentity", json!({ "username": name, "displayName": name, "password": PW })).await["userId"].as_str().unwrap().into();
        p
    }
    async fn run(&self, m: &str, a: Value) -> Result<Value, String> {
        self.app.dispatch(m, a).await.map_err(|e| e.0)
    }
    async fn call(&self, m: &str, a: Value) -> Value {
        self.run(m, a).await.unwrap_or_else(|e| panic!("{m} : {e}"))
    }
    async fn set(&self, patch: Value) {
        self.call("updateSettings", json!({ "patch": patch })).await;
    }
    fn speak(&self, seq: u16) {
        let mut f = vec![0u8; 10];
        f.extend_from_slice(&seq.to_be_bytes());
        f.extend_from_slice(&[0, 90, 0, 0, 120]);
        f.resize(10 + 249, 7);
        self.app.engine().unwrap().hub.lock().unwrap().send(&f, &tokio::runtime::Handle::current());
    }
    /// Chemins connus de la liaison d'appel avec cette personne : (genre, aller-retour ms).
    fn paths(&self, uid: &str) -> Vec<(bool, u128)> {
        let e = self.app.engine().unwrap();
        let hub = e.hub.lock().unwrap();
        let Some(c) = hub.peers.get(uid).and_then(|p| p.conn.as_ref()) else { return Vec::new() };
        let paths = c.paths();
        paths.iter().map(|p| (p.is_ip(), c.rtt(p.id()).unwrap_or_default().as_millis())).collect()
    }
}

async fn until<F: Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(40), "délai dépassé : {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn befriend(a: &Pc, b: &Pc) -> String {
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    b.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    let rel = |x: &Pc, id: String| {
        let app = x.app.clone();
        async move { app.dispatch("getUser", json!({ "userId": id })).await.map(|u| u["relationship"].clone()).unwrap_or(Value::Null) }
    };
    until("demande reçue", || async { rel(a, b.id.clone()).await == "pending_in" }).await;
    a.call("acceptFriendRequest", json!({ "userId": b.id, "wordsConfirmed": true })).await;
    until("amis", || async { rel(b, a.id.clone()).await == "friend" }).await;
    a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().into()
}

struct Relay {
    run: RunningRelay,
    dir: tempfile::TempDir,
}

async fn relay() -> Relay {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config::local_test(dir.path().to_path_buf());
    c.limits.relay_client_rx_kib_per_second = 0;
    Relay { run: server::start(c, Arc::new(ManualClock::new(T0)), true).await.unwrap(), dir }
}

impl Relay {
    fn ticket(&self) -> String {
        let code = MailboxService::create_pairing_code(self.dir.path(), T0, 15).unwrap();
        format!("{}{}#{}#{code}", declined_relay::common::TICKET_PREFIX, self.run.public_url, self.run.endpoint.id().to_z32())
    }
}

/// Les deux se voient en ligne.
async fn online(a: &Pc, b: &Pc) {
    for (x, y) in [(a, b), (b, a)] {
        until("en ligne", || async { x.app.engine().unwrap().st.lock().await.contacts.get(&y.id).is_some_and(|c| c.online) }).await;
    }
}

/// Appelle, parle 3 s dans les deux sens et rend (mise en relation, retard médian et pire de la voix, trames perdues).
async fn talk(a: &Pc, b: &Pc, dm: &str) -> (Duration, Duration, Duration, usize) {
    let t = Instant::now();
    a.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    let ringing = || async { b.app.engine().unwrap().st.lock().await.voice.ringing.contains_key(dm) };
    until("ça sonne", ringing).await;
    b.call("acceptCall", json!({ "dmId": dm })).await;
    let ok = |x: &Pc, y: &Pc| {
        let e = x.app.engine().unwrap();
        let hub = e.hub.lock().unwrap();
        hub.peers.get(&y.id).is_some_and(|p| p.conn.as_ref().is_some_and(|c| c.close_reason().is_none() && p.fits(c, declined_core::net::is_direct)))
    };
    until("liaison établie", || async { ok(a, b) && ok(b, a) }).await;
    // Une première trame passe dans chaque sens : les clés sont là.
    until("voix reçue", || async {
        a.speak(1);
        b.speak(1);
        tokio::time::sleep(Duration::from_millis(20)).await;
        !a.heard.lock().unwrap().is_empty() && !b.heard.lock().unwrap().is_empty()
    })
    .await;
    let up = t.elapsed();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    a.heard.lock().unwrap().clear();
    b.heard.lock().unwrap().clear();
    let mut sent = Vec::new();
    for i in 0..150u16 {
        sent.push(Instant::now());
        a.speak(100 + i);
        b.speak(100 + i);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let mut late: Vec<Duration> = [a, b].iter().flat_map(|x| x.heard.lock().unwrap().iter().filter(|(s, _)| (100..250).contains(s)).map(|(s, at)| *at - sent[*s as usize - 100]).collect::<Vec<_>>()).collect();
    late.sort();
    (up, late[late.len() / 2], *late.last().unwrap(), 300 - late.len())
}

async fn hang_up(a: &Pc, b: &Pc) {
    a.call("leaveVoice", json!({})).await;
    b.call("leaveVoice", json!({})).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    for x in [a, b] {
        let e = x.app.engine().unwrap();
        let st = e.st.lock().await;
        assert!(st.voice.route.is_none() && st.voice.next.is_none() && st.voice.closing.is_empty(), "rien ne reste ouvert après l'appel");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_of_the_two_is_enough_to_hide_behind_the_relay() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    // Sans relais, on refuse avec une phrase claire, jamais en direct « tant pis ».
    a.set(json!({ "relayCalls": true })).await;
    let lone = a.run("startDmCall", json!({ "dmId": "x", "video": false })).await.unwrap_err();
    assert!(lone.contains("il faut un relais"), "{lone}");
    a.set(json!({ "relayCalls": false })).await;

    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    let dm = befriend(&a, &b).await;
    let (up, mid, max, lost) = talk(&a, &b, &dm).await;
    println!("en direct        : {up:?} pour se joindre, voix {mid:?} (pire {max:?}), {lost} perdues");
    assert!(a.paths(&b.id).iter().any(|p| p.0), "sans réglage, la liaison est directe");
    hang_up(&a, &b).await;

    for (who, ha, hb) in [("l'appelant", true, false), ("l'appelé", false, true), ("les deux", true, true)] {
        a.set(json!({ "relayCalls": ha })).await;
        b.set(json!({ "relayCalls": hb })).await;
        for (x, hidden) in [(&a, ha), (&b, hb)] {
            assert_eq!(x.app.engine().unwrap().net().endpoint().bound_sockets().is_empty(), hidden, "prise UDP");
        }
        // Une fois sur les trois, on appelle sans attendre : ça doit sonner dès que l'autre est joignable.
        if ha != hb {
            online(&a, &b).await;
        }
        let (up, mid, max, lost) = talk(&a, &b, &dm).await;
        println!("caché : {who:10} : {up:?} pour se joindre, voix {mid:?} (pire {max:?}), {lost} perdues");
        // iroh a eu cinq secondes pour tenter un chemin direct : il n'en existe aucun, même inutilisé.
        for (x, y) in [(&a, &b), (&b, &a)] {
            let p = x.paths(&y.id);
            assert!(!p.is_empty() && p.iter().all(|p| !p.0), "{who} : chemins {p:?}");
        }
        assert!(mid < Duration::from_millis(80) && lost < 6);
        hang_up(&a, &b).await;
    }
}

/// Faux Tor : relie au relais local et retarde chaque sens, avec des à-coups (comme un vrai circuit).
async fn fake_tor(delay: u64, wobble: u64) -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let log = log.clone();
            tokio::spawn(proxy::serve(s, move |t| async move {
                log.lock().unwrap().push(format!("{}:{}", t.host, t.port));
                let real = TcpStream::connect(("127.0.0.1", t.port)).await?;
                let (near, far) = tokio::io::duplex(1 << 20);
                let ((mut fr, mut fw), (mut rr, mut rw)) = (tokio::io::split(far), real.into_split());
                tokio::spawn(async move { lag(&mut fr, &mut rw, delay, wobble).await });
                tokio::spawn(async move { lag(&mut rr, &mut fw, delay, wobble).await });
                Ok(near)
            }));
        }
    });
    (url, seen)
}

async fn lag(r: &mut (impl AsyncReadExt + Unpin), w: &mut (impl AsyncWriteExt + Unpin), delay: u64, wobble: u64) {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(Instant, Vec<u8>)>(4096);
    let read = async {
        let mut buf = vec![0; 16384];
        while let Ok(n @ 1..) = r.read(&mut buf).await {
            let extra = rand::random::<u64>() % (wobble + 1);
            let _ = tx.send((Instant::now() + Duration::from_millis(delay + extra), buf[..n].to_vec())).await;
        }
        drop(tx);
    };
    let write = async {
        while let Some((at, b)) = rx.recv().await {
            tokio::time::sleep_until(at.into()).await;
            if w.write_all(&b).await.is_err() {
                break;
            }
        }
    };
    tokio::join!(read, write);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_tor_calls_use_my_relay_and_never_a_direct_path() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    let dm = befriend(&a, &b).await;
    // Un circuit rapide : 75 ms par sens, jusqu'à 60 ms d'à-coups. Autre circuit : DECLINED_TOR=300,250
    let env = std::env::var("DECLINED_TOR").ok();
    let (delay, wobble) = env.as_deref().and_then(|v| v.split_once(',')).map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).unwrap_or((75, 60));
    let (tor, _seen) = fake_tor(delay, wobble).await;

    // Alice a Tor et son relais : la voix passe par lui sans Tor, sous un appareil éphémère.
    a.app.set_tor_proxy(Some(tor.clone()));
    a.set(json!({ "torEnabled": true, "relayCalls": true })).await;
    online(&a, &b).await;
    let (up, mid, max, lost) = talk(&a, &b, &dm).await;
    println!("Tor, mon relais  : {up:?} pour se joindre, voix {mid:?} (pire {max:?}), {lost} perdues");
    {
        let e = a.app.engine().unwrap();
        let st = e.st.lock().await;
        let route = st.voice.route.as_ref().unwrap();
        assert!(route.net.is_some() && !route.via.tor && route.via.node != e.net().node_id());
    }
    assert!(b.paths(&a.id).iter().all(|p| !p.0) && a.paths(&b.id).iter().all(|p| !p.0));
    assert!(mid < Duration::from_millis(80));
    hang_up(&a, &b).await;

    // Bob n'a que le relais d'Alice, qui verrait son adresse : il y reste à travers Tor.
    a.set(json!({ "torEnabled": false, "relayCalls": false })).await;
    b.app.set_tor_proxy(Some(tor));
    b.set(json!({ "torEnabled": true, "relayCalls": true })).await;
    online(&a, &b).await;
    let (up, mid, max, lost) = talk(&a, &b, &dm).await;
    println!("Tor, relais d'ami : {up:?} pour se joindre, voix {mid:?} (pire {max:?}), {lost} perdues");
    {
        let e = b.app.engine().unwrap();
        let st = e.st.lock().await;
        let route = st.voice.route.as_ref().unwrap();
        assert!(route.net.is_none() && route.via.tor);
    }
    assert!(b.paths(&a.id).iter().all(|p| !p.0) && a.paths(&b.id).iter().all(|p| !p.0));
    hang_up(&a, &b).await;
}

/// Tor pour joindre le relais, sans cacher son adresse : deux inconnus deviennent amis, se voient aussitôt en
/// ligne, et l'appel passe en direct.
#[tokio::test(flavor = "multi_thread")]
async fn new_friends_through_tor_are_online_and_call_directly() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let (tor, _seen) = fake_tor(300, 100).await;
    let with_tor = |p: &Pc| p.app.set_tor_proxy(Some(tor.clone()));
    with_tor(&a);
    a.set(json!({ "torEnabled": true })).await;
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    // Chacun a d'abord essayé le code de l'autre, avant que Bob n'active Tor.
    let his = b.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    a.call("previewInvite", json!({ "code": his, "separateIdentity": null })).await;
    with_tor(&b);
    b.set(json!({ "torEnabled": true })).await;
    let dm = befriend(&a, &b).await;
    online(&a, &b).await;
    for (x, y, name) in [(&a, &b, "bob"), (&b, &a, "alice")] {
        until("vu en ligne, sous son nom", || async { let u = x.call("getUser", json!({ "userId": y.id })).await; u["status"] == "online" && u["username"] == name }).await;
    }
    let (up, mid, max, lost) = talk(&a, &b, &dm).await;
    println!("Tor puis direct  : {up:?} pour se joindre, voix {mid:?} (pire {max:?}), {lost} perdues");
    assert!(b.paths(&a.id).iter().any(|p| p.0) && mid < Duration::from_millis(80));
}
