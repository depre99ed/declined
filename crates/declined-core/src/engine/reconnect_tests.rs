//! Se retrouver tout seul après un démarrage du PC, une coupure ou une longue absence : jamais besoin de
//! relancer l'appli. Chaque PC simulé passe par son propre « câble », qu'on peut couper.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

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
struct Cable(Arc<AtomicU8>, String, Arc<Mutex<Vec<u8>>>, Arc<AtomicU64>);

impl Cable {
    async fn new() -> Cable {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let state = Arc::new(AtomicU8::new(UP));
        let s = state.clone();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let count = Arc::new(AtomicU64::new(0));
        let sum = count.clone();
        tokio::spawn(async move {
            while let Ok((c, _)) = l.accept().await {
                let (s, log, sum) = (s.clone(), log.clone(), sum.clone());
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
                        tokio::select! { _ = pump(&mut ir, &mut fw, &s1, &log, &sum) => {}, _ = pump(&mut fr, &mut iw, &s2, &log, &sum) => {} }
                    });
                    Ok(near)
                }));
            }
        });
        Cable(state, url, seen, count)
    }

    fn set(&self, v: u8) {
        self.0.store(v, Ordering::Relaxed);
    }
}

async fn pump(r: &mut (impl tokio::io::AsyncRead + Unpin), w: &mut (impl tokio::io::AsyncWrite + Unpin), s: &AtomicU8, log: &Mutex<Vec<u8>>, sum: &AtomicU64) {
    let mut b = vec![0; 16 * 1024];
    loop {
        match tokio::time::timeout(Duration::from_millis(100), r.read(&mut b)).await {
            _ if s.load(Ordering::Relaxed) == CUT => return,
            Ok(Ok(n)) if n > 0 => {
                sum.fetch_add(1, Ordering::Relaxed);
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

/// (envois et réceptions, octets) sur ce câble pendant `secs`.
async fn traffic(c: &Cable, secs: u64) -> (u64, usize) {
    let (n, b) = (c.3.load(Ordering::Relaxed), c.2.lock().unwrap().len());
    tokio::time::sleep(Duration::from_secs(secs)).await;
    (c.3.load(Ordering::Relaxed) - n, c.2.lock().unwrap().len() - b)
}

async fn linked(a: &Pc, b: &Pc) -> bool {
    let e = a.app.engine().unwrap();
    let node = e.st.lock().await.contacts[&b.id].node;
    e.net().is_connected(&node)
}

/// Écran éteint, le téléphone raccroche. Bob le voit toujours en ligne, et le joint aussitôt : message, puis appel.
#[tokio::test(flavor = "multi_thread")]
async fn a_resting_phone_hangs_up_but_stays_reachable() {
    let (_r, phone, cp, b, _cb, dm) = two_friends().await;
    for p in [&phone, &b] {
        p.call("updateSettings", json!({ "patch": { "decoyEnabled": false } })).await;
    }
    tokio::time::sleep(Duration::from_secs(5)).await;
    let before = traffic(&cp, 20).await;
    phone.app.set_resting(true);
    until("raccroché", || async { !linked(&phone, &b).await && !linked(&b, &phone).await }).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    let after = traffic(&cp, 20).await;
    eprintln!("repos : {} échanges et {} octets en 20 s, contre {} et {} avant", after.0, after.1, before.0, before.1);
    assert!(after.0 * 5 < before.0, "le repos doit diviser les réveils par 5 au moins");
    assert!(see_each_other(&phone, &b).await, "le téléphone doit rester « en ligne »");

    let t = Instant::now();
    b.say(&dm, "tu dors ?").await;
    until("message reçu", || async { phone.texts(&dm).await.iter().any(|t| t == "tu dors ?") }).await;
    eprintln!("message au repos : {:.1} s", t.elapsed().as_secs_f32());
    assert!(t.elapsed() < Duration::from_secs(3));
    until("raccroché de nouveau", || async { !linked(&phone, &b).await }).await;

    let t = Instant::now();
    b.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    until("ça sonne", || async { phone.saw(|e| e["type"] == "call.incoming") }).await;
    eprintln!("appel au repos : {:.1} s", t.elapsed().as_secs_f32());
    assert!(t.elapsed() < Duration::from_secs(3));
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(linked(&phone, &b).await, "pas de repos pendant que ça sonne");
    b.call("leaveVoice", json!({})).await;
    until("raccroché après l'appel", || async { !linked(&phone, &b).await }).await;

    phone.app.set_resting(false);
    until("rappelé au retour", || linked(&phone, &b)).await;
    assert!(see_each_other(&phone, &b).await);
}

/// La présence d'un ami s'est perdue en route : il est relié, mais affiché absent. Ça se répare seul, qu'il se repose ou non.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_presence_is_asked_again() {
    let (_r, phone, _cp, b, _cb, _) = two_friends().await;
    for rest in [false, true] {
        phone.app.set_resting(rest);
        if rest {
            until("raccroché", || async { !linked(&phone, &b).await }).await;
        }
        {
            let e = b.app.engine().unwrap();
            let mut st = e.st.lock().await;
            let c = st.contacts.get_mut(&phone.id).unwrap();
            c.shown.clear();
            c.merge_presence();
        }
        assert_eq!(b.user(&phone.id).await["status"], "offline");
        let t = Instant::now();
        until("présence retrouvée", || async { b.user(&phone.id).await["status"] == "online" }).await;
        eprintln!("présence perdue (repos : {rest}) : {:.1} s", t.elapsed().as_secs_f32());
    }
}

/// Le téléphone se repose ; l'ami ferme son appli et la rouvre : il le retrouve en ligne, et peut lui écrire.
#[tokio::test(flavor = "multi_thread")]
async fn a_friend_who_restarts_finds_the_resting_phone() {
    let (_r, phone, _cp, b, cb, dm) = two_friends().await;
    phone.app.set_resting(true);
    until("raccroché", || async { !linked(&phone, &b).await }).await;
    for (n, sudden) in [(1, false), (2, true)] {
        // Coupure nette : le téléphone n'apprend rien de son départ.
        cb.set(if sudden { CUT } else { UP });
        b.call("lock", json!({})).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        cb.set(UP);
        b.call("unlock", json!({ "password": PW })).await;
        let t = Instant::now();
        until("vu en ligne après la réouverture", || async { b.user(&phone.id).await["status"] == "online" }).await;
        eprintln!("réouverture {n} : {:.1} s", t.elapsed().as_secs_f32());
        let text = format!("rouvert {n}");
        b.say(&dm, &text).await;
        until("message reçu", || async { phone.texts(&dm).await.contains(&text) }).await;
        until("raccroché de nouveau", || async { !linked(&b, &phone).await }).await;
        assert_eq!(b.user(&phone.id).await["status"], "online");
    }
}

/// Android annonce le retour à l'écran depuis son propre fil, hors de tokio. Dix allers-retours, et tout marche encore :
/// envoyer, recevoir, se retrouver. (1.1.2 et 1.1.3 : plus rien ne partait après le premier retour.)
#[tokio::test(flavor = "multi_thread")]
async fn coming_back_from_a_foreign_thread_breaks_nothing() {
    let (_r, phone, _cp, b, _cb, dm) = two_friends().await;
    for i in 0..10 {
        let app = phone.app.clone();
        std::thread::spawn(move || app.set_resting(i % 2 == 0)).join().expect("aucune panne dans le fil d'Android");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    phone.say(&dm, "je suis revenu").await;
    until("message parti", || async { b.texts(&dm).await.iter().any(|t| t == "je suis revenu") }).await;
    b.say(&dm, "moi aussi").await;
    until("message reçu", || async { phone.texts(&dm).await.iter().any(|t| t == "moi aussi") }).await;
    b.call("lock", json!({})).await;
    b.call("unlock", json!({ "password": PW })).await;
    until("retrouvés", || see_each_other(&phone, &b)).await;
}

/// Un ami qui ne connaît pas le repos (ancienne version) ou qui n'arrive pas à rappeler garde sa liaison. Et un
/// téléphone éteint pendant son repos finit par disparaître.
#[tokio::test(flavor = "multi_thread")]
async fn a_nap_needs_consent_and_ends() {
    let (_r, phone, cp, b, _cb, dm) = two_friends().await;
    let node = b.app.engine().unwrap().st.lock().await.contacts[&phone.id].node;
    b.app.engine().unwrap().st.lock().await.light_sleepers.insert(node, now_ms());
    phone.app.set_resting(true);
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert!(linked(&phone, &b).await && see_each_other(&phone, &b).await, "il a refusé : rien ne change");
    phone.app.set_resting(false);
    b.app.engine().unwrap().st.lock().await.light_sleepers.clear();
    tokio::time::sleep(Duration::from_secs(2)).await;
    phone.app.set_resting(true);
    // Déjà refusé il y a peu : on ne redemande pas avant une demi-heure. Nouveau moteur, nouvelle demande.
    phone.call("lock", json!({})).await;
    phone.call("unlock", json!({ "password": PW })).await;
    until("revenu", || see_each_other(&phone, &b)).await;
    phone.app.set_resting(false);
    phone.app.set_resting(true);
    until("raccroché", || async { !linked(&b, &phone).await }).await;
    // Plus de batterie : personne ne le sait encore, jusqu'au premier message, qui attend alors chez le relais ou ici.
    cp.set(CUT);
    assert_eq!(b.user(&phone.id).await["status"], "online");
    b.say(&dm, "encore là ?").await;
    until("vu absent", || async { b.user(&phone.id).await["status"] == "offline" }).await;
    cp.set(UP);
    until("message arrivé au retour", || async { phone.texts(&dm).await.iter().any(|t| t == "encore là ?") }).await;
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
    // Gardé au moment du dépôt : un appareil encore allumé peut le relever aussitôt, et le relais l'efface.
    let held = Mutex::new(Vec::new());
    until("déposé sur le relais", || async {
        let d = disk();
        let there = d.len() > before + 500;
        if there {
            *held.lock().unwrap() = d;
        }
        there
    })
    .await;
    b.call("lock", json!({})).await;
    phone.call("lock", json!({})).await;

    let wire = seen();
    let mut places = vec![("câble", wire), ("câble du téléphone", cp.2.lock().unwrap().clone()), ("disque du relais, message en attente", held.into_inner().unwrap())];
    for (n, d) in [("disque d'Alice", a.dir.path().to_path_buf()), ("disque de Bob", b.dir.path().into()), ("disque du téléphone", phone.dir.path().into())] {
        places.push((n, walk(&d).iter().filter_map(|f| std::fs::read(f).ok()).flatten().collect()));
    }
    places.push(("disque du relais, à la fin", [disk(), vec![0; 1001]].concat())); // peut être vide : il a tout effacé
    for (n, bytes) in &places {
        eprintln!("{n} : {} octets fouillés", bytes.len());
        assert!(bytes.len() > 1000, "{n} : rien à fouiller, l'essai ne prouve rien");
        for secret in [text.as_bytes(), b"moulin deux", name.as_bytes(), &body[..27], &voice[..13], b"alice", b"ALICE", b"Pixel", PW.as_bytes()].into_iter().chain(keys.iter().map(Vec::as_slice)) {
            assert!(!holds(bytes, secret), "{n} : « {} » en clair", String::from_utf8_lossy(secret));
        }
    }
    assert!(places[0].1.len() > body.len(), "le fichier doit être passé par le câble");
}

/// L'ami accepte le repos alors que l'appli vient de revenir à l'écran : la liaison se refait aussitôt, au lieu de rester
/// fermée une demi-heure.
#[tokio::test(flavor = "multi_thread")]
async fn a_nap_agreed_too_late_does_not_hang_up_for_good() {
    let (_r, phone, _cp, b, _cb, dm) = two_friends().await;
    let e = phone.app.engine().unwrap();
    let node = e.st.lock().await.contacts[&b.id].node;
    assert!(!e.resting());
    let net = e.net();
    assert!(e.nap(&net, node).await);
    let t = Instant::now();
    until("raccroché puis refait", || async { linked(&phone, &b).await && !e.st.lock().await.napping(&node) }).await;
    assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
    b.say(&dm, "toujours là").await;
    until("message reçu", || async { phone.texts(&dm).await.iter().any(|t| t == "toujours là") }).await;
    assert!(see_each_other(&phone, &b).await);
}
