//! Protections du mode fantôme, entre plusieurs PC (contrat : docs/FANTOME.md).

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_core::guard::{self, Attempts, Drive};
use declined_core::model::CoreEvent;
use declined_crypto::vault::KdfParams;
use declined_proto::wire::BuildProof;
use serde_json::{json, Value};

const PW: &str = "un mot de passe";
const FORCED: &str = "sous la contrainte";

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
    async fn run(&self, m: &str, a: Value) -> Result<Value, String> {
        self.app.dispatch(m, a).await.map_err(|e| e.0)
    }
    async fn call(&self, m: &str, a: Value) -> Value {
        self.run(m, a).await.unwrap_or_else(|e| panic!("{m} : {e}"))
    }
    async fn messages(&self, chan: &str) -> Vec<Value> {
        self.run("listMessages", json!({ "channelId": chan, "limit": 100 })).await.map(|v| v["messages"].as_array().unwrap().clone()).unwrap_or_default()
    }
    async fn texts(&self, chan: &str) -> Vec<String> {
        self.messages(chan).await.iter().map(|m| m["content"].as_str().unwrap().into()).collect()
    }
    async fn say(&self, chan: &str, t: &str) -> Value {
        self.call("sendMessage", json!({ "channelId": chan, "content": t, "filePaths": [] })).await
    }
    async fn unlock(&self, pw: &str) -> Result<(), String> {
        self.run("unlock", json!({ "password": pw })).await.map(drop)
    }
    fn data(&self) -> std::path::PathBuf {
        self.dir.path().join("data")
    }
    /// Le contenu du disque contient-il ce texte ?
    fn on_disk(&self, needle: &[u8]) -> bool {
        fn walk(d: &Path, n: &[u8]) -> bool {
            std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| if e.path().is_dir() { walk(&e.path(), n) } else { std::fs::read(e.path()).is_ok_and(|b| b.windows(n.len()).any(|w| w == n)) })
        }
        walk(self.dir.path(), needle)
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
    let rel = |x: &Pc, id: String| {
        let app = x.app.clone();
        async move { app.dispatch("getUser", json!({ "userId": id })).await.map(|u| u["relationship"].clone()).unwrap_or(Value::Null) }
    };
    until("demande", || async { rel(a, b.id.clone()).await == "pending_in" }).await;
    a.call("acceptFriendRequest", json!({ "userId": b.id, "wordsConfirmed": true })).await;
    until("amis", || async { rel(b, a.id.clone()).await == "friend" }).await;
    a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().into()
}

async fn talking() -> (Pc, Pc, String) {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "secret d'alice").await;
    b.say(&dm, "secret de bob").await;
    until("échangés", || async { a.texts(&dm).await.len() == 2 && b.texts(&dm).await.len() == 2 }).await;
    (a, b, dm)
}

// ---------------------------------------------------------------- contrainte

#[tokio::test(flavor = "multi_thread")]
async fn duress_password_erases_here_and_at_friends_then_opens_an_empty_account() {
    let (a, b, dm) = talking().await;
    let size = || std::fs::metadata(guard::alt_path(&a.data())).unwrap().len();
    let before = size();
    let set = |cur: &str, p: &str| json!({ "current": cur, "duress": p, "username": "lea", "displayName": "Léa" });
    assert_eq!(a.run("setDuressPassword", set(PW, PW)).await.unwrap_err(), "same_password");
    assert_eq!(a.run("setDuressPassword", set("faux mot", FORCED)).await.unwrap_err(), "wrong_password");
    a.call("setDuressPassword", set(PW, FORCED)).await;
    assert_eq!(size(), before, "la taille du fichier trahit la fonction");
    assert_eq!(a.run("changePassword", json!({ "current": PW, "next": FORCED })).await.unwrap_err(), "same_password");
    a.say(&dm, "écrit après le réglage").await;
    until("reçu", || async { b.texts(&dm).await.len() == 3 }).await;
    a.call("lock", json!({})).await;

    // Le vrai mot de passe marche toujours, et ne change rien.
    a.unlock(PW).await.unwrap();
    assert_eq!(a.texts(&dm).await.len(), 3);
    a.call("lock", json!({})).await;

    a.unlock(FORCED).await.unwrap();
    let me = a.call("getMe", json!({})).await;
    assert_ne!(me["userId"], a.id.as_str());
    assert_eq!((me["username"].as_str(), me["displayName"].as_str()), (Some("lea"), Some("Léa")));
    assert!(a.call("listUsers", json!({})).await.as_array().unwrap().is_empty() && a.call("listDms", json!({})).await.as_array().unwrap().is_empty());
    until("effacé chez bob", || async { b.texts(&dm).await == ["secret de bob"] }).await;
    a.call("lock", json!({})).await;
    assert_eq!(a.unlock(PW).await.unwrap_err(), "wrong_password");
    a.unlock(FORCED).await.unwrap();
}

/// Sans mot de passe de contrainte, le fichier existe quand même et ne s'ouvre avec rien.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_shows_whether_a_duress_password_exists() {
    let a = Pc::new("alice").await;
    assert!(guard::alt_path(&a.data()).exists());
    assert_eq!(a.call("getProtection", json!({})).await["duress"], false);
    a.call("lock", json!({})).await;
    assert_eq!(a.unlock(FORCED).await.unwrap_err(), "wrong_password");
}

// ---------------------------------------------------------------- erreurs de mot de passe

#[tokio::test(flavor = "multi_thread")]
async fn wrong_passwords_wait_and_ghost_mode_erases_after_ten() {
    let a = Pc::new("alice").await;
    a.call("lock", json!({})).await;
    for _ in 0..4 {
        assert_eq!(a.unlock("faux mot de passe").await.unwrap_err(), "wrong_password");
    }
    assert_eq!(a.unlock(PW).await.unwrap_err(), "retry_later", "même le bon attend");
    assert!(a.call("getAppState", json!({})).await["retryAt"].is_number());
    let attempts = guard::attempts_path(&a.data());
    let skip = |count| std::fs::write(&attempts, serde_json::to_vec(&Attempts { count, retry_at: 0 }).unwrap()).unwrap();
    // Dix erreurs en temps normal : rien n'est perdu.
    skip(20);
    assert_eq!(a.unlock("faux mot de passe").await.unwrap_err(), "wrong_password");
    skip(0);
    a.unlock(PW).await.unwrap();
    assert!(!attempts.exists());
    // En mode fantôme (sans Tor ici), la dixième efface.
    a.call("updateSettings", json!({ "patch": { "wipeAfterErrors": true } })).await;
    a.call("lock", json!({})).await;
    skip(8);
    assert_eq!(a.unlock("faux mot de passe").await.unwrap_err(), "wrong_password");
    skip(9);
    assert_eq!(a.unlock("faux mot de passe").await.unwrap_err(), "wiped");
    assert_eq!(a.call("getAppState", json!({})).await["phase"], "no_vault");
    assert!(!a.data().exists());
}

// ---------------------------------------------------------------- clé USB

#[tokio::test(flavor = "multi_thread")]
async fn usb_key_is_needed_and_removing_it_locks() {
    let a = Pc::new("alice").await;
    let (stick, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let drive = |d: &tempfile::TempDir| Drive { path: d.path().to_str().unwrap().into(), label: "CLE".into(), free_mb: 100 };
    let path = drive(&stick).path;
    assert!(a.run("enableUsbKey", json!({ "password": PW, "drive": path })).await.is_err(), "clé pas branchée");
    a.app.set_drives(vec![drive(&stick)]);
    assert_eq!(a.call("listUsbDrives", json!({})).await[0]["label"], "CLE");
    assert_eq!(a.run("enableUsbKey", json!({ "password": "faux mot", "drive": path })).await.unwrap_err(), "wrong_password");
    a.call("enableUsbKey", json!({ "password": PW, "drive": path })).await;
    // Le changement de mot de passe garde la clé.
    a.call("changePassword", json!({ "current": PW, "next": "nouveau mot de passe" })).await;
    assert!(!a.app.set_drives(vec![drive(&stick), drive(&other)]), "ajouter une autre clé ne verrouille pas");
    assert!(a.app.set_drives(vec![drive(&other)]), "la retirer doit verrouiller");
    a.call("lock", json!({})).await;
    a.app.set_drives(vec![]);
    assert_eq!(a.call("getAppState", json!({})).await["usbKey"], "missing");
    assert_eq!(a.unlock("nouveau mot de passe").await.unwrap_err(), "usb_missing");
    a.app.set_drives(vec![drive(&stick)]);
    assert_eq!(a.call("getAppState", json!({})).await["usbKey"], "present");
    assert_eq!(a.unlock(PW).await.unwrap_err(), "wrong_password");
    a.unlock("nouveau mot de passe").await.unwrap();
    a.call("disableUsbKey", json!({ "password": "nouveau mot de passe" })).await;
    a.app.set_drives(vec![]);
    a.call("lock", json!({})).await;
    a.unlock("nouveau mot de passe").await.unwrap();
}

/// Sous la contrainte, on n'a pas forcément sa clé sur soi.
#[tokio::test(flavor = "multi_thread")]
async fn duress_password_works_without_the_usb_key() {
    let a = Pc::new("alice").await;
    let stick = tempfile::tempdir().unwrap();
    let path = stick.path().to_str().unwrap().to_string();
    a.app.set_drives(vec![Drive { path: path.clone(), label: String::new(), free_mb: 1 }]);
    a.call("setDuressPassword", json!({ "current": PW, "duress": FORCED, "username": "lea", "displayName": "Léa" })).await;
    a.call("enableUsbKey", json!({ "password": PW, "drive": path })).await;
    a.call("lock", json!({})).await;
    a.app.set_drives(vec![]);
    a.unlock(FORCED).await.unwrap();
    assert_eq!(a.call("getMe", json!({})).await["username"], "lea");
}

// ---------------------------------------------------------------- lecture unique

#[tokio::test(flavor = "multi_thread")]
async fn a_message_can_be_read_only_once_and_leaves_both_sides() {
    let (a, b, dm) = talking().await;
    let img = a.dir.path().join("photo.png");
    image::RgbaImage::from_pixel(64, 64, image::Rgba([9, 99, 199, 255])).save(&img).unwrap();
    let m = a.call("sendMessage", json!({ "channelId": dm, "content": "code 4871", "filePaths": [img], "once": true })).await;
    let id = m["id"].as_str().unwrap().to_string();
    assert_eq!((m["once"].as_str(), m["content"].as_str(), m["attachments"].as_array().unwrap().len()), (Some("sealed"), Some(""), 0), "même l'auteur ne le revoit pas");
    let find = |p: &Pc, id: String| {
        let (app, dm) = (p.app.clone(), dm.clone());
        async move { app.dispatch("listMessages", json!({ "channelId": dm, "limit": 100 })).await.unwrap()["messages"].as_array().unwrap().iter().find(|m| m["id"] == id.as_str()).cloned() }
    };
    until("arrivé", || async { find(&b, id.clone()).await.is_some() }).await;
    let sealed = find(&b, id.clone()).await.unwrap();
    assert_eq!((sealed["once"].as_str(), sealed["content"].as_str()), (Some("sealed"), Some("")));
    let hits = b.call("searchMessages", json!({ "text": "4871", "scope": {} })).await;
    assert!(hits.as_array().unwrap().is_empty(), "la recherche le révèle");
    let args = json!({ "channelId": dm, "messageId": id });
    assert!(a.run("openOnce", args.clone()).await.is_err(), "l'auteur l'ouvre");
    assert!(a.run("editMessage", json!({ "channelId": dm, "messageId": id, "content": "x" })).await.is_err());

    let mut open = Value::Null;
    for _ in 0..200 {
        if let Ok(v) = b.run("openOnce", args.clone()).await {
            open = v;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!((open["content"].as_str(), open["attachments"].as_array().unwrap().len()), (Some("code 4871"), 1));
    let url = open["attachments"][0]["preview"]["url"].as_str().unwrap().replace("http://declined.localhost", "");
    let app = b.app.clone();
    let u = url.clone();
    assert!(tokio::task::spawn_blocking(move || app.read_blob(&u, None).is_ok()).await.unwrap(), "l'image doit s'afficher");
    assert!(b.run("openOnce", args.clone()).await.is_err(), "deuxième lecture");
    b.call("closeOnce", args.clone()).await;
    let app = b.app.clone();
    assert!(tokio::task::spawn_blocking(move || app.read_blob(&url, None).is_err()).await.unwrap(), "l'image reste après la fermeture");
    assert_eq!(find(&b, id.clone()).await.unwrap()["once"], "opened");
    until("effacé chez l'auteur", || async { find(&a, id.clone()).await.is_some_and(|m| m["once"] == "opened") }).await;
    assert!(!std::fs::read_dir(b.data().join("blobs")).unwrap().flatten().any(|_| true), "fichier encore sur le disque");

    // Après un redémarrage, il ne revient pas par la synchronisation.
    b.call("lock", json!({})).await;
    b.unlock(PW).await.unwrap();
    b.say(&dm, "suite").await;
    until("resynchronisé", || async { a.texts(&dm).await.contains(&"suite".to_string()) }).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(find(&b, id.clone()).await.is_none_or(|m| m["once"] == "opened"));
    assert!(b.run("openOnce", args).await.is_err());
}

// ---------------------------------------------------------------- conversations cachées

#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_conversation_betrays_nothing() {
    let (a, b, dm) = talking().await;
    let has = |v: Value| v.as_array().unwrap().iter().any(|d| d["id"] == dm.as_str());
    assert!(a.run("hideConversation", json!({ "id": dm, "hidden": true })).await.is_err(), "sans code");
    a.call("setHiddenCode", json!({ "current": null, "code": "1789" })).await;
    a.call("hideConversation", json!({ "id": dm, "hidden": true })).await;
    assert!(has(a.call("listDms", json!({})).await), "visible tant que c'est ouvert");
    a.call("closeHidden", json!({})).await;
    assert!(!has(a.call("listDms", json!({})).await));

    let mut events = a.app.subscribe();
    let sent = b.say(&dm, "tu es là ?").await;
    until("reçu quand même", || async { b.messages(&dm).await.iter().any(|m| m["id"] == sent["id"] && m["delivery"] != "sending") }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    while let Ok(e) = events.try_recv() {
        let shows = matches!(e, CoreEvent::MessageCreated { .. } | CoreEvent::MessageUpdated { .. } | CoreEvent::DmUpdated { .. } | CoreEvent::Notify { .. } | CoreEvent::Typing { .. });
        assert!(!shows, "trahie par {e:?}");
    }
    assert!(a.call("searchMessages", json!({ "text": "secret", "scope": {} })).await.as_array().unwrap().is_empty());
    // Depuis la liste d'amis, elle a l'air neuve.
    let d = a.call("openDm", json!({ "userId": b.id })).await;
    assert_eq!((d["hidden"].as_bool(), d["unread"].as_bool()), (Some(false), Some(false)));
    assert!(a.texts(&dm).await.is_empty());
    assert_eq!(a.run("openHidden", json!({ "code": "0000" })).await.unwrap_err(), "wrong_code");

    a.call("openHidden", json!({ "code": "1789" })).await;
    assert_eq!(a.texts(&dm).await.len(), 3, "rien n'est perdu");
    // Se referme au verrouillage.
    a.call("lock", json!({})).await;
    a.unlock(PW).await.unwrap();
    assert!(!has(a.call("listDms", json!({})).await));
    // Sans aucun code, la réponse est la même : impossible de savoir s'il en existe un.
    assert_eq!(b.run("openHidden", json!({ "code": "0000" })).await.unwrap_err(), "wrong_code");
}

// ---------------------------------------------------------------- réglages

#[tokio::test(flavor = "multi_thread")]
async fn ghost_mode_gives_back_the_previous_settings() {
    let a = Pc::new("alice").await;
    a.app.set_tor_proxy(Some("http://127.0.0.1:9".into()));
    a.call("updateSettings", json!({ "patch": { "autoLockMinutes": 42, "sendTyping": false, "ghostMode": true } })).await;
    assert_eq!(a.call("getSettings", json!({})).await["ghostMode"], false, "ghostMode ne passe que par sa commande");
    let on = a.call("setGhostMode", json!({ "on": true })).await;
    assert_eq!((on["ghostMode"].as_bool(), on["torEnabled"].as_bool(), on["autoLockMinutes"].as_u64()), (Some(true), Some(true), Some(5)));
    a.call("updateSettings", json!({ "patch": { "autoLockMinutes": 3 } })).await;
    let off = a.call("setGhostMode", json!({ "on": false })).await;
    assert_eq!((off["ghostMode"].as_bool(), off["torEnabled"].as_bool(), off["autoLockMinutes"].as_u64(), off["sendTyping"].as_bool()), (Some(false), Some(false), Some(42), Some(false)));
    let c = a.call("applyPreset", json!({ "preset": "comfort" })).await;
    assert_eq!((c["autoLockMinutes"].as_u64(), c["decoyLevel"].as_u64()), (Some(30), Some(1)));
}

/// Avec le retard et les faux messages au maximum, un message arrive quand même vite.
#[tokio::test(flavor = "multi_thread")]
async fn delayed_messages_stay_quick_and_expire() {
    let (a, b, dm) = talking().await;
    a.call("updateSettings", json!({ "patch": { "delayMessages": true, "decoyLevel": 5, "myMessagesExpire": 86400 } })).await;
    let (mut worst, mut slow) = (Duration::ZERO, 0u8);
    for i in 0..5 {
        let t = Instant::now();
        let m = a.say(&dm, &format!("n{i}")).await;
        // Un disque très occupé peut retenir une écriture ; le retard voulu, lui, les toucherait toutes.
        slow += (t.elapsed() > Duration::from_millis(300)) as u8;
        assert!(slow <= 1, "l'affichage chez moi attend");
        let left = m["expiresAt"].as_i64().unwrap() - m["createdAt"].as_i64().unwrap();
        assert_eq!(left, 86_400_000);
        until("arrivé", || async { b.texts(&dm).await.contains(&format!("n{i}")) }).await;
        worst = worst.max(t.elapsed());
    }
    println!("pire délai : {worst:?}");
    assert!(worst < Duration::from_secs(4), "{worst:?}");
    // La durée la plus courte gagne.
    a.call("setDmEphemeral", json!({ "dmId": dm, "seconds": 60 })).await;
    let m = a.say(&dm, "court").await;
    assert_eq!(m["expiresAt"].as_i64().unwrap() - m["createdAt"].as_i64().unwrap(), 60_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_readable_stays_on_disk() {
    let (a, b, _) = talking().await;
    for p in [&a, &b] {
        assert!(!p.on_disk("secret d'alice".as_bytes()) && !p.on_disk(b"secret de bob"));
    }
}

// ---------------------------------------------------------------- identités séparées

struct Relay {
    _run: declined_relay::server::RunningRelay,
    _dir: tempfile::TempDir,
    ticket: String,
}

async fn relay() -> Relay {
    use declined_relay::server::{self, Config, MailboxService, ManualClock};
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config::local_test(dir.path().to_path_buf());
    c.limits.relay_client_rx_kib_per_second = 0;
    let run = server::start(c, Arc::new(ManualClock::new(1_900_000_000)), true).await.unwrap();
    let code = MailboxService::create_pairing_code(run.service.data_dir(), 1_900_000_000, 15).unwrap();
    let ticket = format!("{}{}#{}#{code}", declined_relay::common::TICKET_PREFIX, run.public_url, run.endpoint.id().to_z32());
    Relay { _run: run, _dir: dir, ticket }
}

/// Bob connaît Alice. Elle entre sur son serveur sous une autre identité : il ne voit qu'une inconnue,
/// elle ne voit qu'une seule elle-même.
#[tokio::test(flavor = "multi_thread")]
async fn a_separate_identity_cannot_be_linked_and_feels_like_one_person() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    b.call("addRelay", json!({ "ticket": r.ticket, "label": "" })).await;
    let dm = befriend(&a, &b).await;
    let server = b.call("createServer", json!({ "name": "Club", "template": "none" })).await;
    let sid = server["id"].clone();
    let chan = server["channels"].as_array().unwrap().iter().find(|c| c["kind"] == "text").unwrap()["id"].as_str().unwrap().to_string();
    let invite = || async { b.call("createServerInvite", json!({ "serverId": sid, "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone() };
    let other = json!({ "username": "zoe", "displayName": "Zoé" });

    let plain = a.call("previewInvite", json!({ "code": invite().await, "separateIdentity": null })).await["verificationWords"].clone();
    let code = invite().await;
    let p = a.call("previewInvite", json!({ "code": code, "separateIdentity": other })).await;
    assert_eq!(p["server"]["id"], sid);
    assert_ne!(p["verificationWords"], plain, "les mots doivent être ceux de l'identité séparée");
    let s = a.call("joinServer", json!({ "code": code, "wordsConfirmed": true, "separateIdentity": other })).await;
    assert_eq!((s["id"].clone(), s["separateIdentity"].as_bool()), (sid.clone(), Some(true)));

    // Chez Alice : une seule personne, elle.
    let mine = |s: &Value| s["members"].as_array().unwrap().iter().find(|m| m["userId"] == a.id.as_str()).cloned();
    assert_eq!(mine(&s).unwrap()["nickname"], "Zoé");
    assert!(a.call("listServers", json!({})).await.as_array().unwrap().iter().any(|x| x["id"] == sid));
    let m = a.say(&chan, "bonjour, je suis nouvelle").await;
    assert_eq!(m["authorId"], a.id.as_str());

    // Chez Bob : une inconnue, sans rapport avec son amie.
    until("arrivé", || async { b.texts(&chan).await.len() == 1 }).await;
    let author = b.messages(&chan).await[0]["authorId"].as_str().unwrap().to_string();
    assert_ne!(author, a.id);
    let zoe = b.call("getUser", json!({ "userId": author })).await;
    assert_eq!((zoe["displayName"].as_str(), zoe["relationship"].as_str()), (Some("Zoé"), Some("none")));
    let everything = b.call("listServers", json!({})).await.to_string();
    assert!(!everything.contains(&a.id), "le vrai identifiant apparaît chez Bob");
    {
        let e = b.app.engine().unwrap();
        let st = e.st.lock().await;
        let (z, al) = (&st.contacts[&author], &st.contacts[&a.id]);
        assert_ne!(z.node, al.node, "même appareil réseau");
        assert!(z.card.direct.is_empty(), "adresse IP donnée : {:?}", z.card.direct);
    }

    // Les événements arrivent traduits, et les deux conversations ne se mélangent pas.
    let mut raw = a.app.subscribe_raw();
    b.call("sendMessage", json!({ "channelId": chan, "content": format!("salut <@{author}>"), "filePaths": [] })).await;
    until("réponse", || async { a.texts(&chan).await.len() == 2 }).await;
    let ev = loop {
        let e = tokio::time::timeout(Duration::from_secs(5), raw.recv()).await.unwrap().unwrap();
        if e["type"] == "message.created" { break e; }
    };
    assert!(ev["message"]["content"].as_str().unwrap().contains(&a.id) && !ev.to_string().contains(&author), "{ev}");
    a.say(&dm, "c'est alice").await;
    until("mp", || async { b.texts(&dm).await == ["c'est alice"] }).await;

    // Tout survit à un redémarrage, et à une sauvegarde.
    a.call("lock", json!({})).await;
    a.unlock(PW).await.unwrap();
    assert_eq!(a.texts(&chan).await.len(), 2);
    let file = a.dir.path().join("secours.declined-backup");
    a.call("exportBackup", json!({ "path": file, "backupPassword": "autre mot de passe", "includeMessages": true })).await;
    let dir = tempfile::tempdir().unwrap();
    let n = App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap();
    n.dispatch("importBackup", json!({ "path": file, "backupPassword": "autre mot de passe", "newPassword": PW })).await.unwrap();
    assert!(n.dispatch("listServers", json!({})).await.unwrap().as_array().unwrap().iter().any(|x| x["id"] == sid));
    n.dispatch("lock", json!({})).await.unwrap();

    // Quitter le serveur efface l'identité.
    a.call("leaveServer", json!({ "serverId": sid })).await;
    assert_eq!(std::fs::read_dir(a.data().join("personas")).unwrap().count(), 0);
}

/// La contrainte efface aussi ce qu'on a écrit sous une identité séparée.
#[tokio::test(flavor = "multi_thread")]
async fn duress_also_erases_separate_identities() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    b.call("addRelay", json!({ "ticket": r.ticket, "label": "" })).await;
    let server = b.call("createServer", json!({ "name": "Club", "template": "none" })).await;
    let chan = server["channels"].as_array().unwrap().iter().find(|c| c["kind"] == "text").unwrap()["id"].as_str().unwrap().to_string();
    let code = b.call("createServerInvite", json!({ "serverId": server["id"], "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    a.call("joinServer", json!({ "code": code, "wordsConfirmed": true, "separateIdentity": { "username": "zoe", "displayName": "Zoé" } })).await;
    a.say(&chan, "sous un autre nom").await;
    until("arrivé", || async { b.texts(&chan).await.len() == 1 }).await;
    a.call("setDuressPassword", json!({ "current": PW, "duress": FORCED, "username": "lea", "displayName": "Léa" })).await;
    a.call("lock", json!({})).await;
    a.unlock(FORCED).await.unwrap();
    until("effacé chez bob", || async { b.texts(&chan).await.is_empty() }).await;
}
