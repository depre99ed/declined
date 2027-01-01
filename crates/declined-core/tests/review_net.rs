//! Revue de sécurité, parties qui ont besoin du moteur réseau (relais local, plusieurs PC).
//! Même convention que `review_state.rs` : un échec = le défaut existe (les tests « ok » sont des
//! témoins).

use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_core::net::RelayDesc;
use declined_crypto::vault::KdfParams;
use declined_crypto::{kdf, secretbox};
use declined_proto::encode;
use declined_proto::wire::*;
use declined_relay::client::{relay_only_endpoint, MailboxClient};
use declined_relay::common::{new_blob_id, MailboxAddr, TICKET_PREFIX};
use declined_relay::server::{self, Config, MailboxService, ManualClock};
use serde_json::{json, Value};

const PW: &str = "un mot de passe";
const T0: u64 = 1_900_000_000;

struct Pc {
    app: Arc<App>,
    dir: tempfile::TempDir,
    id: String,
}

impl Pc {
    async fn new(name: &str) -> Pc {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap());
        let mut p = Pc { app, dir, id: String::new() };
        p.id = p.call("createIdentity", json!({ "username": name, "displayName": name, "password": PW })).await["userId"].as_str().unwrap().into();
        p
    }
    async fn call(&self, m: &str, a: Value) -> Value {
        self.app.dispatch(m, a).await.unwrap_or_else(|e| panic!("{m} : {}", e.0))
    }
    async fn texts(&self, chan: &str) -> Vec<String> {
        match self.app.dispatch("listMessages", json!({ "channelId": chan, "limit": 100 })).await {
            Ok(v) => v["messages"].as_array().unwrap().iter().map(|m| m["content"].as_str().unwrap().into()).collect(),
            Err(_) => Vec::new(),
        }
    }
    async fn say(&self, chan: &str, t: &str) {
        self.call("sendMessage", json!({ "channelId": chan, "content": t, "filePaths": [] })).await;
    }
    async fn rel(&self, id: &str) -> Value {
        self.app.dispatch("getUser", json!({ "userId": id })).await.map(|u| u["relationship"].clone()).unwrap_or(Value::Null)
    }
}

async fn until<F: Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(40), "délai dépassé : {what}");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

async fn befriend(a: &Pc, b: &Pc) -> String {
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    b.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    until("demande", || async { a.rel(&b.id).await == "pending_in" }).await;
    a.call("acceptFriendRequest", json!({ "userId": b.id, "wordsConfirmed": true })).await;
    until("amis", || async { b.rel(&a.id).await == "friend" }).await;
    a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().into()
}

/// Mallory, simple contact, dépose avec SON secret une enveloppe qui se dit venir de Bob.
/// Alice ne doit ni la croire, ni toucher à ses sessions avec Bob.
#[tokio::test(flavor = "multi_thread")]
async fn m1_a_contact_cannot_reset_someone_elses_session() {
    let (ok, left) = deposited_message_arrives(true).await;
    assert!(ok, "message de Bob perdu à cause de Mallory ; restant sur le relais : {left}");
}

/// Témoin : même scénario sans l'enveloppe forgée.
#[tokio::test(flavor = "multi_thread")]
async fn m0_ok_without_the_forged_envelope() {
    assert!(deposited_message_arrives(false).await.0);
}

struct Relay {
    _run: server::RunningRelay,
    dir: tempfile::TempDir,
    ticket: String,
}

async fn relay() -> Relay {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config::local_test(dir.path().to_path_buf());
    c.limits.relay_client_rx_kib_per_second = 0;
    let run = server::start(c, Arc::new(ManualClock::new(T0)), true).await.unwrap();
    let code = MailboxService::create_pairing_code(run.service.data_dir(), T0, 15).unwrap();
    let ticket = format!("{TICKET_PREFIX}{}#{}#{code}", run.public_url, run.endpoint.id().to_z32());
    Relay { _run: run, dir, ticket }
}

impl Pc {
    async fn waiting(&self) -> bool {
        self.app.engine().unwrap().st.lock().await.outbox.values().flatten().any(|i| i.durable && i.deposited.is_none())
    }
    async fn mailbox_of(&self, id: &str) -> Option<MailboxAddress> {
        self.app.engine().unwrap().st.lock().await.contacts.get(id).and_then(|c| c.rec.mailbox.clone())
    }
}

async fn deposited_message_arrives(forge: bool) -> (bool, u32) {
    let r = relay().await;
    let (a, b, m) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("mallory").await);
    a.call("addRelay", json!({ "ticket": r.ticket, "label": "" })).await;
    let dm = befriend(&a, &b).await;
    befriend(&a, &m).await;
    for x in [&b, &m] {
        until("boîte connue", || async { x.mailbox_of(&a.id).await.is_some() }).await;
    }
    a.say(&dm, "salut").await;
    until("reçu", || async { b.texts(&dm).await.len() == 1 }).await;
    b.say(&dm, "salut toi").await;
    until("reçu", || async { a.texts(&dm).await.len() == 2 }).await;
    a.app.engine().unwrap().check_mailbox().await.unwrap(); // jetons déclarés
    let bob_node = b.app.engine().unwrap().net().node_id();
    a.call("lock", json!({})).await;

    // Les enveloppes forgées arrivent les premières.
    if forge {
        let mb = m.mailbox_of(&a.id).await.unwrap();
        let d = RelayDesc::parse(&mb.relay).unwrap();
        let ep = relay_only_endpoint(iroh::RelayMap::from(d.config(false).unwrap()), None).await.unwrap();
        ep.online().await;
        let addr = MailboxAddr { relay_url: d.url.clone(), node: iroh::EndpointId::from_bytes(&mb.relay_node_id).unwrap() };
        let cl = MailboxClient::connect(&ep, &addr).await.unwrap();
        for wants_ack in [true, false] {
            let env = Envelope { id: [7; 16], wants_ack, from_node: bob_node, items: vec![b"n'importe quoi".to_vec()], filler: vec![] };
            let sealed = secretbox::seal(&kdf::derive("mailbox-envelope", &mb.secret), "mailbox-envelope", &mb.mailbox_id, &encode(&env).unwrap());
            cl.deposit_bytes(mb.mailbox_id, kdf::derive("mailbox-deposit", &mb.secret), new_blob_id(), &sealed, 0).await.unwrap();
        }
    }

    b.say(&dm, "message important").await;
    until("déposé", || async { !b.waiting().await }).await;
    b.call("lock", json!({})).await;

    a.call("unlock", json!({ "password": PW })).await;
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(25) && a.texts(&dm).await.len() < 3 {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (texts, left) = (a.texts(&dm).await, {
        let (c, mb) = a.app.engine().unwrap().owner_client().await.unwrap();
        c.status(mb).await.unwrap().complete_blobs
    });
    (texts.iter().any(|t| t == "message important"), left)
}

/// Le relais voit le jeton de dépôt et garde l'enveloppe : l'un n'ouvre pas l'autre.
#[tokio::test(flavor = "multi_thread")]
async fn h1_the_relay_cannot_open_envelopes_with_the_deposit_token() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("addRelay", json!({ "ticket": r.ticket, "label": "" })).await;
    befriend(&a, &b).await;
    until("boîte connue", || async { b.mailbox_of(&a.id).await.is_some() }).await;
    let ea = a.app.engine().unwrap();
    ea.check_mailbox().await.unwrap();
    let mb = b.mailbox_of(&a.id).await.unwrap();
    // Ce que le relais garde, lu tel qu'il le rendrait (la relève automatique peut passer avant : on insiste).
    let mut stored = Vec::new();
    for i in 0..10u8 {
        b.app.engine().unwrap().deposit_raw(&mb, [i; 16], true, vec![b"x".to_vec()]).await.unwrap();
        let (c, m) = ea.owner_client().await.unwrap();
        let (blobs, _) = c.list(m, 0, 10).await.unwrap();
        if let Some(x) = blobs.first() {
            if let Ok(v) = c.fetch_to_vec(m, x.blob, 1 << 20).await {
                stored = v;
                break;
            }
        }
    }
    let opens = |k: &[u8; 32]| secretbox::open(k, "mailbox-envelope", &mb.mailbox_id, &stored).is_ok();
    assert!(opens(&kdf::derive("mailbox-envelope", &mb.secret)), "mise en place : Alice, elle, l'ouvre");
    let seen = kdf::derive("mailbox-deposit", &mb.secret); // ce que le relais reçoit
    assert!(!opens(&seen) && !opens(&kdf::derive("mailbox-envelope", &seen)), "le relais ouvre l'enveloppe et voit qui écrit");
}

/// Bloquer quelqu'un vide sa file en mémoire seulement : tout repart au prochain lancement.
#[tokio::test(flavor = "multi_thread")]
async fn n23_blocking_someone_discards_what_was_waiting_for_them() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "un").await;
    until("reçu", || async { b.texts(&dm).await.len() == 1 }).await;
    b.call("lock", json!({})).await;
    a.say(&dm, "je regrette ce message").await;
    a.call("blockUser", json!({ "userId": b.id })).await;
    // Bob revient et cherche Alice, qui ne lui répond plus ; puis Alice relance l'appli.
    b.call("unlock", json!({ "password": PW })).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!a.app.engine().unwrap().st.lock().await.contacts[&b.id].online, "une personne bloquée se relie encore");
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(25) && b.texts(&dm).await.len() < 2 {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(b.texts(&dm).await, ["un"], "après redémarrage, le message part à la personne bloquée");
}

/// GIF de quelques centaines de Ko : exactement ce que l'appli accepte comme avatar animé.
fn heavy_gif() -> Vec<u8> {
    use image::codecs::gif::GifEncoder;
    let mut x = 1u32;
    let mut v = Vec::new();
    {
        let mut e = GifEncoder::new(&mut v);
        for _ in 0..3 {
            let img = image::RgbaImage::from_fn(280, 280, |_, _| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let b = (x >> 16) as u8;
                image::Rgba([b & 0xc0, b & 0x30, b & 0x0f, 255])
            });
            e.encode_frame(image::Frame::new(img)).unwrap();
        }
    }
    v
}

async fn invite_from_someone_with(gif: Option<Vec<u8>>) -> Result<Value, String> {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    if let Some(g) = gif {
        let f = a.dir.path().join("avatar.gif");
        assert!(g.len() > 150 << 10 && g.len() < 1 << 20, "{} octets", g.len());
        std::fs::write(&f, g).unwrap();
        a.call("updateProfile", json!({ "avatarPath": f.to_str().unwrap() })).await;
        assert!(a.app.engine().unwrap().st.lock().await.profile.avatar.is_some(), "mise en place");
    }
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    // L'interface montre toujours l'aperçu (et les mots) avant la demande.
    b.app.dispatch("previewInvite", json!({ "code": code })).await.map_err(|e| format!("aperçu : {}", e.0))?;
    b.app.dispatch("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await.map_err(|e| format!("demande : {}", e.0))
}

/// Réussit aujourd'hui SEULEMENT à cause du défaut n34 (review_state.rs) : la simple réception de
/// la carte fait de l'inviteur un contact de confiance. n34 corrigé seul, ce test doit échouer
/// (trame de plus de 128 Ko refusée, file bloquée). À garder.
#[tokio::test(flavor = "multi_thread")]
async fn n21_someone_with_an_animated_avatar_can_be_added() {
    let r = invite_from_someone_with(Some(heavy_gif())).await;
    assert!(r.is_ok(), "impossible d'ajouter Alice : {r:?}");
}

/// Témoin : même parcours, sans avatar.
#[tokio::test(flavor = "multi_thread")]
async fn n21_ok_without_avatar() {
    invite_from_someone_with(None).await.unwrap();
}

/// Panique pendant un déverrouillage : à la fin, plus rien ne doit rester ouvert ni sur le disque.
#[tokio::test(flavor = "multi_thread")]
async fn p1_panic_during_unlock_leaves_nothing() {
    let mut bad = Vec::new();
    for ms in [0u64, 5, 10, 20, 30, 45, 60, 80, 110, 150, 200, 300] {
        let p = Pc::new("alice").await;
        p.call("lock", json!({})).await;
        let app = p.app.clone();
        let h = tokio::spawn(async move { app.dispatch("unlock", json!({ "password": PW })).await.map_err(|e| e.0) });
        tokio::time::sleep(Duration::from_millis(ms)).await;
        let r = p.app.dispatch("panic", json!({})).await.map_err(|e| e.0);
        let u = h.await.unwrap();
        let phase = p.call("getAppState", json!({})).await["phase"].clone();
        let files = p.dir.path().join("data").exists();
        if phase != "no_vault" || files {
            bad.push(format!("à {ms} ms : phase {phase}, dossier présent {files}, panique {r:?}, déverrouillage {:?}", u.is_ok()));
        }
        if phase == "unlocked" {
            let _ = p.app.dispatch("lock", json!({})).await;
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
