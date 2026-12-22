//! Relecture de sécurité des protections du mode fantôme. Chaque essai décrit ce qui DEVRAIT être vrai et
//! échoue tant que la faille existe.

use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_core::guard::{self, Attempts, Drive};
use declined_crypto::vault::KdfParams;
use declined_proto::encode;
use declined_proto::wire::{BuildProof, PeerRequest, Scope, Signed};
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
    async fn duress(&self, on: Option<&str>) {
        self.call("setDuressPassword", json!({ "current": PW, "duress": on, "username": "lea", "displayName": "Léa" })).await;
    }
}

async fn soon<F: Future<Output = bool>>(secs: u64, f: impl Fn() -> F) -> bool {
    let t = Instant::now();
    while !f().await {
        if t.elapsed() > Duration::from_secs(secs) {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    true
}

async fn befriend(a: &Pc, b: &Pc) -> String {
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    b.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    let rel = |x: &Pc, id: String| {
        let app = x.app.clone();
        async move { app.dispatch("getUser", json!({ "userId": id })).await.map(|u| u["relationship"].clone()).unwrap_or(Value::Null) }
    };
    assert!(soon(40, || async { rel(a, b.id.clone()).await == "pending_in" }).await, "préparation : demande");
    a.call("acceptFriendRequest", json!({ "userId": b.id, "wordsConfirmed": true })).await;
    assert!(soon(40, || async { rel(b, a.id.clone()).await == "friend" }).await, "préparation : amis");
    a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().into()
}

async fn talking() -> (Pc, Pc, String) {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "secret d'alice").await;
    b.say(&dm, "secret de bob").await;
    assert!(soon(40, || async { a.texts(&dm).await.len() == 2 && b.texts(&dm).await.len() == 2 }).await, "préparation : échangés");
    (a, b, dm)
}

fn channel(server: &Value, kind: &str) -> String {
    server["channels"].as_array().unwrap().iter().find(|c| c["kind"] == kind).unwrap()["id"].as_str().unwrap().into()
}

fn zoe() -> Value {
    json!({ "username": "zoe", "displayName": "Zoé" })
}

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

/// Bob tient un serveur ; Alice y entre sous le nom de Zoé. Ils ne se connaissent pas autrement.
async fn separate(preview_first: bool) -> (Relay, Pc, Pc, Value) {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    b.call("addRelay", json!({ "ticket": r.ticket, "label": "" })).await;
    let server = b.call("createServer", json!({ "name": "Club", "template": "gaming", "separateIdentity": null })).await;
    let invite = || async { b.call("createServerInvite", json!({ "serverId": server["id"], "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone() };
    if preview_first {
        // Un AUTRE code : Alice connaît Bob de passage sous son vrai nom.
        a.call("previewInvite", json!({ "code": invite().await, "separateIdentity": null })).await;
    }
    let code = invite().await;
    a.call("joinServer", json!({ "code": code, "wordsConfirmed": true, "separateIdentity": zoe() })).await;
    (r, a, b, server)
}

// ---------------------------------------------------------------- contrainte

/// Une copie du disque, sans aucun mot de passe : la taille d'une ligne de la base dit si la fonction sert.
#[tokio::test(flavor = "multi_thread")]
async fn disk_copy_does_not_tell_whether_a_duress_password_is_set() {
    let a = Pc::new("alice").await;
    let size = || {
        let c = rusqlite::Connection::open(a.data().join("declined.db")).unwrap();
        c.query_row("SELECT length(v) FROM kv WHERE k = 'duress'", [], |r| r.get::<_, i64>(0)).unwrap()
    };
    let unset = size();
    a.duress(Some(FORCED)).await;
    assert_eq!(size(), unset, "la ligne « duress » de la base change de taille");
}

/// Même chose pour les conversations cachées : la ligne « hidden » grandit à chaque conversation.
#[tokio::test(flavor = "multi_thread")]
async fn disk_copy_does_not_count_hidden_conversations() {
    let (a, _b, dm) = talking().await;
    let size = || {
        let c = rusqlite::Connection::open(a.data().join("declined.db")).unwrap();
        c.query_row("SELECT coalesce(sum(length(v)), 0) FROM kv WHERE k = 'hidden'", [], |r| r.get::<_, i64>(0)).unwrap()
    };
    a.call("setHiddenCode", json!({ "current": null, "code": "1789" })).await;
    let none = size();
    a.call("hideConversation", json!({ "id": dm, "hidden": true })).await;
    assert_eq!(size(), none, "la ligne « hidden » de la base dit combien de conversations sont cachées");
}

/// Avec Tor, l'effacement forcé ne doit pas partir en direct vers tous les contacts.
#[tokio::test(flavor = "multi_thread")]
async fn duress_keeps_using_tor() {
    let a = Pc::new("alice").await;
    a.app.set_tor_proxy(Some("http://127.0.0.1:9".into()));
    a.call("updateSettings", json!({ "patch": { "torEnabled": true } })).await;
    assert!(a.app.engine().unwrap().tor_proxy.is_some());
    a.duress(Some(FORCED)).await;
    a.call("lock", json!({})).await;
    a.unlock(FORCED).await.unwrap();
    assert!(a.app.engine().unwrap().tor_proxy.is_some(), "les ordres partent sans Tor : l'adresse IP est donnée à tous les contacts et relais");
}

/// Le verrouillage est coupé par son délai (mise en veille : 1,5 s ; fermeture : 4 s). Rien ne doit rester
/// en mémoire, et la contrainte doit encore marcher ensuite.
#[tokio::test(flavor = "multi_thread")]
async fn a_lock_cut_short_still_frees_the_keys() {
    let a = Pc::new("alice").await;
    let w = Arc::downgrade(&a.app.engine().unwrap());
    let _ = tokio::time::timeout(Duration::from_millis(60), a.app.lock()).await;
    assert_eq!(a.call("getAppState", json!({})).await["phase"], "locked");
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(w.upgrade().is_none(), "l'écran dit « verrouillé », le moteur et ses clés sont encore en mémoire");
}

/// Suite du précédent : la base est restée ouverte, l'effacement s'arrête en route et l'ordre ne part jamais.
#[tokio::test(flavor = "multi_thread")]
async fn duress_works_after_a_lock_cut_short() {
    let (a, b, dm) = talking().await;
    a.duress(Some(FORCED)).await;
    let _ = tokio::time::timeout(Duration::from_millis(60), a.app.lock()).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let r = a.unlock(FORCED).await;
    let erased = soon(10, || async { b.texts(&dm).await == ["secret de bob"] }).await;
    assert!(r.is_ok() && erased, "réponse : {r:?} ; effacé chez Bob : {erased} ; phase : {}", a.call("getAppState", json!({})).await["phase"]);
}

/// Durée réelle d'un verrouillage (délais de la coque : 1,5 s à la mise en veille, 4 s à la fermeture).
#[tokio::test(flavor = "multi_thread")]
async fn locking_fits_in_the_time_given_at_suspend() {
    let (a, _b, _) = talking().await;
    let mut times = Vec::new();
    for n in [0, 3, 6] {
        while a.app.engines().len() < n + 1 {
            a.call("createServer", json!({ "name": "x", "template": "none", "separateIdentity": zoe() })).await;
        }
        let t = Instant::now();
        a.call("lock", json!({})).await;
        times.push((n, t.elapsed()));
        a.unlock(PW).await.unwrap();
    }
    println!("verrouillage (identités séparées, durée) : {times:?}");
    assert!(times.iter().all(|t| t.1 < Duration::from_millis(1500)), "{times:?}");
}

/// Relais injoignable (réseau coupé, HomeLab saisi) : le verrouillage attend les dépôts en cours.
#[tokio::test(flavor = "multi_thread")]
async fn locking_stays_quick_when_the_relay_is_gone() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("addRelay", json!({ "ticket": r.ticket, "label": "" })).await;
    befriend(&a, &b).await;
    b.call("lock", json!({})).await;
    a.call("updateSettings", json!({ "patch": { "decoyLevel": 5 } })).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    let w = Arc::downgrade(&a.app.engine().unwrap());
    drop(r);
    tokio::time::sleep(Duration::from_secs(12)).await;
    let t = Instant::now();
    a.call("lock", json!({})).await;
    let lock = t.elapsed();
    while w.upgrade().is_some() && t.elapsed() < Duration::from_secs(60) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let freed = t.elapsed();
    println!("relais injoignable : verrouillé en {lock:?}, clés libérées en {freed:?}");
    assert!(lock < Duration::from_millis(1500) && freed < Duration::from_secs(2), "verrouillé en {lock:?}, clés libérées en {freed:?}");
}

/// PC saisi, mot de passe donné un mois plus tard : les pré-clés des amis ont tourné chaque semaine.
#[tokio::test(flavor = "multi_thread")]
async fn duress_orders_survive_a_month() {
    assert!(orders_after(2).await, "témoin : deux semaines, l'ordre doit passer");
    assert!(orders_after(3).await, "trois semaines : l'ordre est illisible chez Bob, rien n'est effacé");
}

async fn orders_after(weeks: usize) -> bool {
    let (a, b, dm) = talking().await;
    a.duress(Some(FORCED)).await;
    a.call("lock", json!({})).await;
    {
        let e = b.app.engine().unwrap();
        let mut st = e.st.lock().await;
        for _ in 0..weeks {
            st.device.rotate_prekey();
        }
        let d = &st.device;
        st.store.put("device", d).unwrap();
        st.refresh_card().unwrap();
    }
    a.unlock(FORCED).await.unwrap();
    soon(20, || async { b.texts(&dm).await == ["secret de bob"] }).await
}

/// L'en-tête du coffre et vault.alt passent par le même fichier temporaire (vault.tmp).
#[tokio::test(flavor = "multi_thread")]
async fn header_and_duress_file_never_mix() {
    let a = Pc::new("alice").await;
    let header = a.data().join("vault.header");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (app, s) = (a.app.clone(), stop.clone());
    let refresh = tokio::spawn(async move {
        while !s.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = app.refresh_duress().await;
        }
    });
    let mut bad = None;
    let mut cur = PW.to_string();
    for i in 0..150 {
        let next = format!("mot de passe numéro {i}");
        let r = a.run("changePassword", json!({ "current": cur, "next": next })).await;
        let len = std::fs::metadata(&header).map(|m| m.len()).unwrap_or(0);
        if len != 126 {
            bad = Some((i, len, r));
            break;
        }
        if r.is_ok() {
            cur = next;
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = refresh.await;
    assert!(bad.is_none(), "l'en-tête du coffre est détruit, tout est perdu : {bad:?}");
}

// ---------------------------------------------------------------- clé USB, essais

/// Le BON mot de passe, dix fois, en ayant oublié sa clé USB.
#[tokio::test(flavor = "multi_thread")]
async fn forgetting_the_usb_key_never_erases() {
    let a = Pc::new("alice").await;
    let stick = tempfile::tempdir().unwrap();
    let path = stick.path().to_str().unwrap().to_string();
    a.app.set_drives(vec![Drive { path: path.clone(), label: String::new(), free_mb: 1 }]);
    a.call("enableUsbKey", json!({ "password": PW, "drive": path })).await;
    a.call("updateSettings", json!({ "patch": { "wipeAfterErrors": true } })).await;
    a.call("lock", json!({})).await;
    a.app.set_drives(vec![]);
    std::fs::write(guard::attempts_path(&a.data()), serde_json::to_vec(&Attempts { count: 9, retry_at: 0 }).unwrap()).unwrap();
    assert_eq!(a.unlock(PW).await.unwrap_err(), "usb_missing");
}

/// La 101e clé écrite sur la même clé USB rend les 101 illisibles.
#[test]
fn a_full_usb_key_file_keeps_working() {
    let d = tempfile::tempdir().unwrap();
    let drives = [Drive { path: d.path().to_str().unwrap().into(), label: String::new(), free_mb: 1 }];
    let first = declined_crypto::Secret::random();
    guard::write_usb_key(d.path(), &first).unwrap();
    for _ in 0..100 {
        if guard::write_usb_key(d.path(), &declined_crypto::Secret::random()).is_err() {
            break;
        }
    }
    assert!(guard::usb_keys(&drives).contains(&first), "plus aucune clé lue : coffres fermés pour toujours");
}

// ---------------------------------------------------------------- lecture unique

async fn once(a: &Pc, b: &Pc, dm: &str) -> Value {
    let m = a.call("sendMessage", json!({ "channelId": dm, "content": "code 4871", "filePaths": [], "once": true })).await;
    let id = m["id"].as_str().unwrap().to_string();
    assert!(soon(20, || async { b.messages(dm).await.iter().any(|m| m["id"] == id.as_str()) }).await);
    json!({ "channelId": dm, "messageId": id })
}

/// Sauvegarde faite avant la lecture, restaurée après.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_does_not_allow_a_second_reading() {
    let (a, b, dm) = talking().await;
    let args = once(&a, &b, &dm).await;
    let file = b.dir.path().join("secours.declined-backup");
    b.call("exportBackup", json!({ "path": file, "backupPassword": "autre mot de passe", "includeMessages": true })).await;
    b.call("openOnce", args.clone()).await;
    b.call("closeOnce", args.clone()).await;
    b.call("lock", json!({})).await;
    let dir = tempfile::tempdir().unwrap();
    let n = App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap();
    n.dispatch("importBackup", json!({ "path": file, "backupPassword": "autre mot de passe", "newPassword": PW })).await.unwrap();
    let again = n.dispatch("openOnce", args).await.map(|m| m["content"].clone()).map_err(|e| e.0);
    n.dispatch("lock", json!({})).await.unwrap();
    assert!(again.is_err(), "relu : {again:?}");
}

/// Renvoyé par son auteur une fois le journal sorti de la mémoire (4 minutes sans l'ouvrir) : le contenu
/// se réinstalle sur le disque du lecteur, et la ligne redevient « scellée ».
#[tokio::test(flavor = "multi_thread")]
async fn an_opened_message_cannot_come_back_to_the_disk() {
    let (a, b, dm) = talking().await;
    let args = once(&a, &b, &dm).await;
    let id = args["messageId"].as_str().unwrap();
    let scope = Scope { space: dm.clone(), chan: dm.clone() };
    let e = b.app.engine().unwrap();
    let body = {
        let st = e.st.lock().await;
        let row = st.store.load_channel_op(&dm, id).unwrap().unwrap();
        st.open_op(&row).unwrap().body
    };
    b.call("openOnce", args.clone()).await;
    b.call("closeOnce", args.clone()).await;
    let back = {
        let mut st = e.st.lock().await;
        assert!(st.store.load_channel_op(&dm, id).unwrap().is_none());
        st.logs.clear();
        let _ = st.ingest(&a.id, &scope, &Signed { body, sig: Vec::new() }, &mut Default::default());
        st.store.load_channel_op(&dm, id).unwrap().is_some()
    };
    assert!(!back, "le contenu d'une lecture unique déjà lue est de nouveau sur le disque");
}

// ---------------------------------------------------------------- conversations cachées

/// Quelqu'un devant le PC ouvre un ami depuis la liste et écrit « test ».
#[tokio::test(flavor = "multi_thread")]
async fn writing_in_the_blank_conversation_does_not_betray_it() {
    let (a, b, dm) = talking().await;
    a.call("setHiddenCode", json!({ "current": null, "code": "1789" })).await;
    a.call("hideConversation", json!({ "id": dm, "hidden": true })).await;
    a.call("closeHidden", json!({})).await;
    let d = a.call("openDm", json!({ "userId": b.id })).await;
    let id = d["id"].as_str().unwrap();
    assert!(a.run("sendMessage", json!({ "channelId": id, "content": "test", "filePaths": [] })).await.is_ok());
    assert_eq!(a.texts(id).await, ["test"], "le message envoyé disparaît aussitôt : la conversation est cachée");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restored_backup_keeps_conversations_hidden() {
    let (a, _b, dm) = talking().await;
    a.call("setHiddenCode", json!({ "current": null, "code": "1789" })).await;
    a.call("hideConversation", json!({ "id": dm, "hidden": true })).await;
    let file = a.dir.path().join("secours.declined-backup");
    a.call("exportBackup", json!({ "path": file, "backupPassword": "autre mot de passe", "includeMessages": true })).await;
    a.call("lock", json!({})).await;
    let dir = tempfile::tempdir().unwrap();
    let n = App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap();
    n.dispatch("importBackup", json!({ "path": file, "backupPassword": "autre mot de passe", "newPassword": PW })).await.unwrap();
    let dms = n.dispatch("listDms", json!({})).await.unwrap();
    n.dispatch("lock", json!({})).await.unwrap();
    assert!(!dms.as_array().unwrap().iter().any(|d| d["id"] == dm.as_str()), "visible dès la restauration, sans code");
}

// ---------------------------------------------------------------- identités séparées

/// Le genre d'invitation se lit sans prévenir personne, et un code ouvert sous une identité est refusé sous
/// l'autre : la personne qui invite ne voit jamais les deux.
#[tokio::test(flavor = "multi_thread")]
async fn one_code_never_shows_two_identities() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    b.call("addRelay", json!({ "ticket": r.ticket, "label": "" })).await;
    let server = b.call("createServer", json!({ "name": "Club", "template": "gaming", "separateIdentity": null })).await;
    let code = b.call("createServerInvite", json!({ "serverId": server["id"], "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    assert_eq!(a.call("inspectInvite", json!({ "code": code })).await["kind"], "server");
    let known = || async { b.app.engine().unwrap().st.lock().await.contacts.len() };
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(known().await, 0, "lire le code a prévenu Bob");
    a.call("previewInvite", json!({ "code": code, "separateIdentity": null })).await;
    assert_eq!(known().await, 1, "témoin : l'aperçu, lui, se présente");
    for m in ["previewInvite", "joinServer"] {
        assert!(a.run(m, json!({ "code": code, "wordsConfirmed": true, "separateIdentity": zoe() })).await.unwrap_err().contains("autre identité"));
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(known().await, 1, "Bob a vu arriver une deuxième identité avec le même code");
    // Dans l'autre sens aussi, et après une relance.
    let code = b.call("createServerInvite", json!({ "serverId": server["id"], "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    a.call("previewInvite", json!({ "code": code, "separateIdentity": zoe() })).await;
    a.call("lock", json!({})).await;
    a.unlock(PW).await.unwrap();
    assert!(a.run("previewInvite", json!({ "code": code, "separateIdentity": null })).await.is_err());
    // Un ami s'ajoute toujours avec mon identité habituelle.
    let friend = b.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    assert!(a.run("previewInvite", json!({ "code": friend, "separateIdentity": zoe() })).await.is_err());
}

/// « Message » sur un membre du serveur : la conversation part de l'identité qu'on a sur ce serveur.
#[tokio::test(flavor = "multi_thread")]
async fn messaging_a_member_uses_the_separate_identity() {
    let (_r, a, b, _) = separate(true).await;
    a.call("openDm", json!({ "userId": b.id })).await;
    let e = a.app.engine().unwrap();
    let real = !e.st.lock().await.dms.is_empty();
    assert!(!real, "le MP est ouvert par la VRAIE identité");
}

/// Raccrocher et couper son micro n'indiquent aucun salon : ces commandes partent au compte principal.
#[tokio::test(flavor = "multi_thread")]
async fn hanging_up_leaves_the_call_of_a_separate_identity() {
    let (_r, a, b, server) = separate(false).await;
    let v = channel(&server, "voice");
    b.call("joinVoice", json!({ "channelId": v })).await;
    a.call("joinVoice", json!({ "channelId": v })).await;
    assert!(soon(20, || async { b.call("getVoiceStates", json!({})).await[&v].as_array().is_some_and(|s| s.len() == 2) }).await, "préparation : à deux dans le vocal");
    a.call("setSelfMute", json!({ "muted": true })).await;
    let muted = soon(4, || async { b.call("getVoiceStates", json!({})).await[&v].as_array().unwrap().iter().any(|s| s["userId"] != b.id.as_str() && s["selfMute"] == true) }).await;
    let mut raw = a.app.subscribe_raw();
    a.call("leaveVoice", json!({})).await;
    let left = soon(4, || async { b.call("getVoiceStates", json!({})).await[&v].as_array().is_none_or(|s| s.len() == 1) }).await;
    // Un geste de Bob suffit alors à remettre l'appel à l'écran d'Alice (et l'interface rouvre le micro).
    b.call("setSelfMute", json!({ "muted": true })).await;
    let mut back = false;
    while let Ok(Ok(x)) = tokio::time::timeout(Duration::from_secs(3), raw.recv()).await {
        back |= x["type"] == "call.updated" && !x["call"].is_null();
    }
    let sends_to_old_call = !Arc::ptr_eq(&a.app.media_engine().unwrap(), &a.app.engine().unwrap());
    assert!(muted && left && !back && !sends_to_old_call, "muet vu par Bob : {muted} ; parti : {left} ; appel revenu à l'écran : {back} ; micro encore dirigé vers ce salon : {sends_to_old_call}");
}

#[tokio::test(flavor = "multi_thread")]
async fn revoking_an_invite_works_under_a_separate_identity() {
    let a = Pc::new("alice").await;
    let s = a.call("createServer", json!({ "name": "Caché", "template": "none", "separateIdentity": zoe() })).await;
    let code = a.call("createServerInvite", json!({ "serverId": s["id"], "maxUses": 0, "expiresInSeconds": null })).await["code"].clone();
    a.call("revokeInvite", json!({ "code": code })).await;
    let left = a.call("listServerInvites", json!({ "serverId": s["id"] })).await;
    assert!(left.as_array().unwrap().is_empty(), "l'appli répond « fait », l'invitation reste valable");
}

#[tokio::test(flavor = "multi_thread")]
async fn wiping_my_messages_works_under_a_separate_identity() {
    let (_r, a, b, server) = separate(false).await;
    let chan = channel(&server, "text");
    a.say(&chan, "à effacer").await;
    assert!(soon(20, || async { b.texts(&chan).await.len() == 1 }).await);
    let r = a.run("wipeMyMessages", json!({ "spaceId": server["id"] })).await;
    let gone = soon(6, || async { b.texts(&chan).await.is_empty() }).await;
    if !gone {
        // Témoin : la même commande, qui désigne le serveur sous un nom que l'aiguillage connaît.
        a.call("wipeMyMessages", json!({ "spaceId": server["id"], "serverId": server["id"] })).await;
        assert!(soon(20, || async { b.texts(&chan).await.is_empty() }).await, "témoin");
    }
    assert!(gone, "réponse de l'appli : {r:?} ; le message est toujours chez Bob");
}

#[tokio::test(flavor = "multi_thread")]
async fn hiding_presence_also_hides_separate_identities() {
    let (_r, a, b, _) = separate(false).await;
    let online = || async { b.call("listUsers", json!({})).await.as_array().unwrap().iter().any(|u| u["username"] == "zoe" && u["status"] == "online") };
    // Juste après l'arrivée, la présence s'est perdue (inconnue de passage) : une relance la rétablit.
    a.call("lock", json!({})).await;
    a.unlock(PW).await.unwrap();
    if !soon(30, online).await {
        panic!("préparation : {}", b.call("listUsers", json!({})).await);
    }
    a.call("updateSettings", json!({ "patch": { "sharePresence": false } })).await;
    assert!(soon(5, || async { !online().await }).await, "Zoé reste affichée en ligne");
}

/// Expulsée du serveur, puis relance : ses MP ne doivent pas être détruits sans prévenir.
#[tokio::test(flavor = "multi_thread")]
async fn being_kicked_does_not_destroy_private_messages() {
    let (_r, a, b, server) = separate(false).await;
    let dm = a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().to_string();
    a.say(&dm, "gardé précieusement").await;
    assert!(soon(20, || async { b.texts(&dm).await.len() == 1 }).await, "préparation : MP reçu");
    a.call("lock", json!({})).await;
    a.unlock(PW).await.unwrap();
    assert_eq!(a.texts(&dm).await, ["gardé précieusement"], "témoin : sans expulsion, le MP survit à une relance");
    let z = b.messages(&dm).await[0]["authorId"].clone();
    b.call("kickMember", json!({ "serverId": server["id"], "userId": z })).await;
    assert!(soon(20, || async { !a.call("listServers", json!({})).await.as_array().unwrap().iter().any(|s| s["id"] == server["id"]) }).await, "préparation : expulsée");
    tokio::time::sleep(Duration::from_secs(1)).await;
    a.call("lock", json!({})).await;
    a.unlock(PW).await.unwrap();
    let left = std::fs::read_dir(a.data().join("personas")).unwrap().count();
    assert_eq!((a.texts(&dm).await, left), (vec!["gardé précieusement".to_string()], 1), "l'identité et ses MP ont été effacés du disque");
}

/// Image collée dans un salon où l'on est sous une identité séparée.
#[tokio::test(flavor = "multi_thread")]
async fn pasting_works_under_a_separate_identity() {
    let a = Pc::new("alice").await;
    let s = a.call("createServer", json!({ "name": "Caché", "template": "gaming", "separateIdentity": zoe() })).await;
    let id = a.app.stage("note.bin", vec![1, 2, 3]).unwrap();
    let r = a.run("sendMessage", json!({ "channelId": channel(&s, "text"), "content": "", "filePaths": [id] })).await;
    assert!(r.is_ok(), "{r:?}");
}

// ---------------------------------------------------------------- faux messages, fichiers

/// « Ni le fournisseur d'accès ni le relais ne les distinguent » : vrai pour un MP, faux ailleurs.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_message_has_the_size_of_a_decoy() {
    let (_r, a, b, server) = separate(false).await;
    let chan = channel(&server, "text");
    a.say(&chan, "bonjour").await; // un aller-retour : session établie dans les deux sens
    assert!(soon(20, || async { b.texts(&chan).await.len() == 1 }).await);
    let e = b.app.engine().unwrap();
    let mut st = e.st.lock().await;
    st.outbox.clear();
    st.send_message(&chan, "ok", None, Vec::new()).unwrap();
    let (uid, payload) = st.outbox.iter().find_map(|(u, q)| q.iter().find(|i| i.track.is_some()).map(|i| (u.clone(), i.payload.clone()))).unwrap();
    let ct = st.encrypt_for(&uid, &payload).unwrap().1;
    let real = encode(&PeerRequest::Pairwise(ct)).unwrap().len();
    let decoys = declined_core::engine::decoy::SIZES.map(|n| encode(&PeerRequest::Noise(vec![0; n])).unwrap().len());
    let ack = st.encrypt_for(&uid, b"ok").unwrap().1;
    assert_eq!(encode(&PeerRequest::Pairwise(ack)).unwrap().len(), decoys[0], "témoin : message court en privé");
    let long = st.encrypt_for(&uid, &[7; 3000]).unwrap().1;
    assert_eq!(encode(&PeerRequest::Pairwise(long)).unwrap().len(), decoys[1], "témoin : message long en privé");
    assert_eq!(real, decoys[2], "message « ok » dans un serveur contre faux message");
}
