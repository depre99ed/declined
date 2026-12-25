//! Se retrouver tout seul après un démarrage du PC, une coupure ou une longue absence : jamais besoin de
//! relancer l'appli. Chaque PC simulé passe par son propre « câble », qu'on peut couper.

use std::sync::atomic::{AtomicU8, Ordering};

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::tests::*;
use super::*;

const UP: u8 = 0;
/// Plus de réseau : tout se ferme, rien ne s'ouvre.
const CUT: u8 = 1;
/// Les liaisons ont l'air ouvertes, mais plus rien ne passe (circuit Tor mort, box qui redémarre).
const DEAF: u8 = 2;

/// (état, adresse du proxy, tout ce qui est passé)
struct Cable(Arc<AtomicU8>, String, Arc<Mutex<Vec<u8>>>);

impl Cable {
    async fn new() -> Cable {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let state = Arc::new(AtomicU8::new(UP));
        let s = state.clone();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            while let Ok((c, _)) = l.accept().await {
                let (s, log) = (s.clone(), log.clone());
                tokio::spawn(crate::net::proxy::serve(c, move |t| async move {
                    if s.load(Ordering::Relaxed) != UP {
                        return Err(std::io::Error::other("coupé"));
                    }
                    let far = TcpStream::connect((t.host.as_str(), t.port)).await?;
                    let (near, inner) = tokio::io::duplex(64 * 1024);
                    let (mut ir, mut iw) = tokio::io::split(inner);
                    let (mut fr, mut fw) = far.into_split();
                    let (s1, s2) = (s.clone(), s);
                    tokio::spawn(async move {
                        tokio::select! { _ = pump(&mut ir, &mut fw, &s1, &log) => {}, _ = pump(&mut fr, &mut iw, &s2, &log) => {} }
                    });
                    Ok(near)
                }));
            }
        });
        Cable(state, url, seen)
    }

    fn set(&self, v: u8) {
        self.0.store(v, Ordering::Relaxed);
    }
}

async fn pump(r: &mut (impl tokio::io::AsyncRead + Unpin), w: &mut (impl tokio::io::AsyncWrite + Unpin), s: &AtomicU8, log: &Mutex<Vec<u8>>) {
    let mut b = vec![0; 16 * 1024];
    loop {
        match tokio::time::timeout(Duration::from_millis(100), r.read(&mut b)).await {
            _ if s.load(Ordering::Relaxed) == CUT => return,
            Ok(Ok(n)) if n > 0 => {
                log.lock().unwrap().extend_from_slice(&b[..n]);
                if s.load(Ordering::Relaxed) == UP && w.write_all(&b[..n]).await.is_err() {
                    return;
                }
            }
            Ok(_) => return,
            Err(_) => {}
        }
    }
}

async fn see_each_other(a: &Pc, b: &Pc) -> bool {
    a.user(&b.id).await["status"] == "online" && b.user(&a.id).await["status"] == "online"
}

/// Deux amis reliés seulement par un relais, chacun derrière son câble.
async fn two_friends() -> (Relay, Pc, Cable, Pc, Cable, String) {
    let r = relay().await;
    let (ca, cb) = (Cable::new().await, Cable::new().await);
    let (a, b) = (Pc::behind("alice", &ca.1).await, Pc::behind("bob", &cb.1).await);
    for p in [&a, &b] {
        // Tout par le relais : sur un même PC, ils se trouveraient sinon en direct.
        p.call("updateSettings", json!({ "patch": { "torEnabled": true, "relayCalls": true } })).await;
    }
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    let dm = befriend(&a, &b).await;
    until("en ligne", || see_each_other(&a, &b)).await;
    let e = a.app.engine().unwrap();
    let node = e.st.lock().await.contacts[&b.id].node;
    let path = e.net().path_to(&node).unwrap();
    assert!(e.net().is_tor() && path.0 == "tor", "pas par le câble : {path:?}");
    (r, a, ca, b, cb, dm)
}

async fn time_to_meet(a: &Pc, b: &Pc, max: u64) -> f32 {
    let t = Instant::now();
    while !see_each_other(a, b).await {
        assert!(t.elapsed() < Duration::from_secs(max), "toujours pas retrouvés après {max} s : a voit {}, b voit {}", a.user(&b.id).await["status"], b.user(&a.id).await["status"]);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    t.elapsed().as_secs_f32()
}

/// Une longue absence : l'attente entre deux recherches est à son maximum.
fn long_absence(p: &Pc, of: &Pc) {
    p.app.engine().unwrap().backoff.lock().unwrap().insert(of.id.clone(), (Instant::now() + Duration::from_secs(320), 4));
}

/// Le PC démarre, l'appli est ouverte avant que le réseau soit là.
#[tokio::test(flavor = "multi_thread")]
async fn opening_before_the_network_is_there() {
    let (_r, a, _ca, b, cb, _) = two_friends().await;
    b.call("lock", json!({})).await;
    until("absent", || async { a.user(&b.id).await["status"] == "offline" }).await;
    long_absence(&a, &b);
    cb.set(CUT);
    b.call("unlock", json!({ "password": PW })).await;
    tokio::time::sleep(Duration::from_secs(50)).await;
    cb.set(UP);
    eprintln!("réseau tardif : {:.1} s", time_to_meet(&a, &b, 40).await);
}

/// Mon appli est restée ouverte, ma liaison est tombée sans prévenir ; l'autre redémarre pendant ce temps.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_cut_while_the_other_restarts() {
    let (_r, a, ca, b, _cb, _) = two_friends().await;
    ca.set(DEAF);
    b.call("lock", json!({})).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    b.call("unlock", json!({ "password": PW })).await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    long_absence(&b, &a);
    long_absence(&a, &b);
    ca.set(UP);
    eprintln!("coupure muette : {:.1} s", time_to_meet(&a, &b, 40).await);
}

/// La liaison est ouverte mais l'un croit l'autre absent (deux nouvelles arrivées dans le désordre).
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_absence_corrects_itself() {
    let (_r, a, _ca, b, _cb, _) = two_friends().await;
    {
        let e = a.app.engine().unwrap();
        let mut st = e.st.lock().await;
        let node = st.contacts[&b.id].node;
        st.online_nodes.remove(&node);
        st.on_disconnected(&b.id, &node);
    }
    assert!(!see_each_other(&a, &b).await);
    eprintln!("absence fausse : {:.1} s", time_to_meet(&a, &b, 15).await);
}

/// Chacun appelle l'autre en même temps, juste après une longue absence : les deux se retrouvent dans l'appel.
#[tokio::test(flavor = "multi_thread")]
async fn calling_each_other_at_once_after_a_long_absence() {
    let (_r, a, _ca, b, _cb, dm) = two_friends().await;
    b.call("lock", json!({})).await;
    until("absent", || async { a.user(&b.id).await["status"] == "offline" }).await;
    b.call("unlock", json!({ "password": PW })).await;
    long_absence(&a, &b);
    long_absence(&b, &a);
    let t = Instant::now();
    let ask = json!({ "dmId": dm, "video": false });
    tokio::join!(a.call("startDmCall", ask.clone()), b.call("startDmCall", ask.clone()));
    for p in [&a, &b] {
        until("tous les deux dans l'appel", || async { p.call("getVoiceStates", json!({})).await[&dm].as_array().is_some_and(|v| v.len() == 2) }).await;
    }
    eprintln!("appel croisé : {:.1} s", t.elapsed().as_secs_f32());
}

fn holds(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// Un espion lit tout ce qui passe entre les deux PC et le relais (sans HTTPS ici, exprès), le disque du relais et
/// ceux des deux PC. Il ne trouve ni un message, ni un fichier et son nom, ni la voix, ni un pseudo.
#[tokio::test(flavor = "multi_thread")]
async fn a_spy_on_the_wire_and_on_the_disks_reads_nothing() {
    // Le relais est celui de Carole : Alice et Bob s'en servent, et tout passe par leurs câbles, appel compris.
    let r = relay().await;
    let c = Pc::new("carole").await;
    c.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    let (ca, cb) = (Cable::new().await, Cable::new().await);
    let (a, b) = (Pc::behind("alice", &ca.1).await, Pc::behind("bob", &cb.1).await);
    for p in [&a, &b] {
        p.call("updateSettings", json!({ "patch": { "torEnabled": true, "relayCalls": true } })).await;
        befriend(&c, p).await;
    }
    let dm = befriend(&a, &b).await;
    let seen = || [ca.2.lock().unwrap().clone(), cb.2.lock().unwrap().clone()].concat();
    let (text, name, body, voice) = ("rendez-vous au vieux moulin", "carte-du-tresor.bin", b"LE-TRESOR-EST-SOUS-LE-CHENE".repeat(4000), b"VOIX-SECRETE-".repeat(8));
    a.say(&dm, text).await;
    until("message lu", || async { b.texts(&dm).await.iter().any(|t| t == text) }).await;
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join(name);
    std::fs::write(&f, &body).unwrap();
    a.call("sendMessage", json!({ "channelId": dm, "content": "", "filePaths": [f] })).await;
    until("fichier reçu", || async {
        let m = b.messages(&dm).await;
        let Some(id) = m.iter().filter_map(|m| m["attachments"][0]["id"].as_str()).next().map(String::from) else { return false };
        let st = b.app.engine().unwrap();
        let st = st.st.lock().await;
        st.file(&id).is_some_and(|f| f.complete())
    })
    .await;
    // Un téléphone rejoint le compte d'Alice, par le relais : tout son compte passe par là.
    // Il garde les choix d'Alice : Tor et adresse cachée. Sans son propre « Tor », il ne se connecterait pas.
    let cp = Cable::new().await;
    let phone = Pc::bare().await;
    phone.app.set_tor_proxy(Some(cp.1.clone()));
    let phone = super::devices_tests::link_on(&a, phone, "Pixel").await;
    until("le téléphone a tout", || async { phone.texts(&dm).await.iter().any(|t| t == text) }).await;
    let keys: Vec<Vec<u8>> = {
        let (e, p) = (a.app.engine().unwrap(), phone.app.engine().unwrap());
        let st = e.st.lock().await;
        let (id, root) = (st.identity.to_secret_bytes(), st.account.as_ref().unwrap().root.as_ref().unwrap().to_secret_bytes());
        [id.expose().chunks(32), root.expose().chunks(32), e.device_secret.chunks(32), p.device_secret.chunks(32)].into_iter().flatten().map(<[u8]>::to_vec).collect()
    };
    // Un appel, avec une « voix » reconnaissable.
    a.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    until("ça sonne", || async { b.saw(|e| e["type"] == "call.incoming") }).await;
    let heard = Arc::new(Mutex::new(Vec::<u8>::new()));
    let h = heard.clone();
    b.app.engine().unwrap().hub.lock().unwrap().sink = Some(Arc::new(move |f| h.lock().unwrap().extend(f)));
    b.call("acceptCall", json!({ "dmId": dm })).await;
    let frame = [&[0u8, 0][..], &[1; 8], &voice].concat();
    let rt = tokio::runtime::Handle::current();
    until("voix entendue", || async {
        a.app.engine().unwrap().hub.lock().unwrap().send(&frame, &rt);
        holds(&heard.lock().unwrap(), &voice)
    })
    .await;
    let calls = seen().len();
    for _ in 0..200 {
        a.app.engine().unwrap().hub.lock().unwrap().send(&frame, &rt);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(seen().len() > calls + 200 * voice.len(), "la voix n'est pas passée par le câble");
    // Un message pour un absent : il attend sur le relais.
    until("bob connaît la boîte d'alice", || async { b.app.engine().unwrap().st.lock().await.contacts[&a.id].rec.mailbox.is_some() }).await;
    a.app.engine().unwrap().check_mailbox().await.unwrap(); // jetons déclarés
    c.call("lock", json!({})).await;
    a.call("lock", json!({})).await;
    let disk = || walk(r.run.service.data_dir()).iter().filter_map(|f| std::fs::read(f).ok()).flatten().collect::<Vec<u8>>();
    let before = disk().len();
    b.say(&dm, "et celui-ci attend: moulin deux").await;
    until("déposé sur le relais", || async { disk().len() > before + 500 }).await;
    b.call("lock", json!({})).await;
    phone.call("lock", json!({})).await;

    let wire = seen();
    let mut places = vec![("câble", wire), ("câble du téléphone", cp.2.lock().unwrap().clone())];
    for (n, d) in [("disque du relais", r.run.service.data_dir().to_path_buf()), ("disque d'Alice", a.dir.path().into()), ("disque de Bob", b.dir.path().into()), ("disque du téléphone", phone.dir.path().into())] {
        places.push((n, walk(&d).iter().filter_map(|f| std::fs::read(f).ok()).flatten().collect()));
    }
    for (n, bytes) in &places {
        eprintln!("{n} : {} octets fouillés", bytes.len());
        assert!(bytes.len() > 1000, "{n} : rien à fouiller, l'essai ne prouve rien");
        for secret in [text.as_bytes(), b"moulin deux", name.as_bytes(), &body[..27], &voice[..13], b"alice", b"ALICE", b"Pixel", PW.as_bytes()].into_iter().chain(keys.iter().map(Vec::as_slice)) {
            assert!(!holds(bytes, secret), "{n} : « {} » en clair", String::from_utf8_lossy(secret));
        }
    }
    assert!(places[0].1.len() > body.len(), "le fichier doit être passé par le câble");
}
