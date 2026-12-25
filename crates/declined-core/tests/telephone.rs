//! Ce qu'un téléphone demande au cœur : l'écran verrouillé qui laisse arriver les messages, et le repos.

use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_core::model::AppPhase;
use declined_crypto::vault::KdfParams;
use declined_proto::wire::BuildProof;
use serde_json::{json, Value};

const PW: &str = "un mot de passe";

struct Phone {
    app: Arc<App>,
    _dir: tempfile::TempDir,
    id: String,
}

impl Phone {
    async fn new(name: &str) -> Phone {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap());
        let me = app.dispatch("createIdentity", json!({ "username": name, "displayName": name, "password": PW })).await.unwrap();
        Phone { app, _dir: dir, id: me["userId"].as_str().unwrap().into() }
    }
    async fn run(&self, m: &str, a: Value) -> Result<Value, String> {
        self.app.dispatch(m, a).await.map_err(|e| e.0)
    }
    async fn call(&self, m: &str, a: Value) -> Value {
        self.run(m, a).await.unwrap_or_else(|e| panic!("{m} : {e}"))
    }
    async fn phase(&self) -> Value {
        self.call("getAppState", json!({})).await["phase"].clone()
    }
}

async fn until<F: Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(40), "délai dépassé : {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn friends(a: &Phone, b: &Phone) -> String {
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    b.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    let rel = |x: &Phone, id: String| {
        let app = x.app.clone();
        async move { app.dispatch("getUser", json!({ "userId": id })).await.map(|u| u["relationship"].clone()).unwrap_or(Value::Null) }
    };
    until("demande", || async { rel(a, b.id.clone()).await == "pending_in" }).await;
    a.call("acceptFriendRequest", json!({ "userId": b.id, "wordsConfirmed": true })).await;
    until("amis", || async { rel(b, a.id.clone()).await == "friend" }).await;
    a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().into()
}

async fn texts(p: &Phone, dm: &str) -> Vec<String> {
    let m = p.call("listMessages", json!({ "channelId": dm, "limit": 50 })).await;
    m["messages"].as_array().unwrap().iter().map(|m| m["content"].as_str().unwrap().to_string()).collect()
}

fn big(f: impl Future<Output = ()> + Send + 'static) {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(4).thread_stack_size(16 << 20).build().unwrap();
    rt.block_on(async { tokio::spawn(f).await }).unwrap();
}

/// Écran verrouillé : l'interface n'a plus rien, mais le message arrive ; le mot de passe rend tout.
#[test]
fn messages_arrive_behind_the_veil() {
    big(async {
        let (a, b) = (Phone::new("alice").await, Phone::new("bob").await);
        let dm = friends(&a, &b).await;
        b.call("softLock", json!({})).await;
        assert!(b.app.is_veiled() && b.app.phase_now() == AppPhase::Unlocked);
        assert_eq!(b.phase().await, "locked");
        for (m, x) in [("listDms", json!({})), ("getMe", json!({})), ("listMessages", json!({ "channelId": dm, "limit": 5 })), ("exportBackup", json!({ "path": "x", "backupPassword": PW, "includeMessages": true })), ("updateSettings", json!({ "patch": { "autoLockMinutes": 0 } })), ("setAskPassword", json!({ "ask": false, "password": PW }))] {
            assert_eq!(b.run(m, x).await.unwrap_err(), "locked", "{m}");
        }
        assert!(b.app.read_blob("/a/00", None).is_err());
        // Réglages lisibles : seulement ce que montre un écran de verrouillage.
        assert!(b.call("getSettings", json!({})).await["relays"].as_array().unwrap().is_empty());
        a.call("sendMessage", json!({ "channelId": dm, "content": "derrière le voile", "filePaths": [], "once": false })).await;
        let (app, dm2) = (a.app.clone(), dm.clone());
        until("remis", || {
            let (app, dm) = (app.clone(), dm2.clone());
            async move { app.dispatch("listMessages", json!({ "channelId": dm, "limit": 5 })).await.is_ok_and(|m| m["messages"].as_array().unwrap().last().is_some_and(|m| m["delivery"] == "delivered")) }
        })
        .await;
        b.call("unlock", json!({ "password": PW })).await;
        assert!(!b.app.is_veiled());
        assert!(texts(&b, &dm).await.contains(&"derrière le voile".into()));
    });
}

/// Un mauvais mot de passe ferme vraiment le coffre : les protections ordinaires (essais comptés) s'appliquent.
#[test]
fn a_wrong_password_closes_the_vault_for_good() {
    big(async {
        let p = Phone::new("camille").await;
        assert!(p.app.veil());
        assert_eq!(p.run("unlock", json!({ "password": "pas le bon mot" })).await.unwrap_err(), "wrong_password");
        assert!(!p.app.is_veiled() && p.app.phase_now() == AppPhase::Locked);
        p.call("unlock", json!({ "password": PW })).await;
        assert_eq!(p.phase().await, "unlocked");
    });
}

/// Le mot de passe de contrainte marche aussi derrière le voile : tout s'efface, un compte vide s'ouvre.
#[test]
fn duress_works_behind_the_veil() {
    big(async {
        let p = Phone::new("camille").await;
        p.call("setDuressPassword", json!({ "current": PW, "duress": "sous la menace", "username": "vide", "displayName": "Vide" })).await;
        p.call("softLock", json!({})).await;
        p.call("unlock", json!({ "password": "sous la menace" })).await;
        let me = p.call("getMe", json!({})).await;
        assert!(me["userId"] != p.id.as_str() && me["username"] == "vide", "{me}");
        p.call("lock", json!({})).await;
        assert_eq!(p.run("unlock", json!({ "password": PW })).await.unwrap_err(), "wrong_password");
    });
}

/// « Ne pas rester joignable » et le mode fantôme : pas de voile, le coffre se ferme.
#[test]
fn without_background_the_vault_really_closes() {
    big(async {
        let p = Phone::new("camille").await;
        p.call("updateSettings", json!({ "patch": { "closeToTray": false } })).await;
        assert!(!p.app.veil());
        p.call("softLock", json!({})).await;
        assert_eq!(p.app.phase_now(), AppPhase::Locked);
    });
}

/// Au repos, un message arrive toujours par la liaison ouverte ; en sortir ne perd rien.
#[test]
fn a_resting_phone_still_receives() {
    big(async {
        let (a, b) = (Phone::new("alice").await, Phone::new("bob").await);
        let dm = friends(&a, &b).await;
        b.app.set_resting(true);
        for i in 0..3 {
            a.call("sendMessage", json!({ "channelId": dm, "content": format!("repos {i}"), "filePaths": [], "once": false })).await;
        }
        let (b2, dm2) = (b.app.clone(), dm.clone());
        until("arrivés", || {
            let (app, dm) = (b2.clone(), dm2.clone());
            async move { app.dispatch("listMessages", json!({ "channelId": dm, "limit": 9 })).await.is_ok_and(|m| m["messages"].as_array().unwrap().len() >= 3) }
        })
        .await;
        b.app.set_resting(false);
        b.app.network_changed().await;
        b.call("sendMessage", json!({ "channelId": dm, "content": "de retour", "filePaths": [], "once": false })).await;
        until("réponse", || async { texts(&a, &dm).await.contains(&"de retour".into()) }).await;
    });
}

/// L'autre raccroche avant la réponse : la coque l'apprend (événement sans nom) et « Répondre », touché trop tard, ne
/// décroche plus rien.
#[test]
fn a_call_that_stopped_ringing_cannot_be_answered() {
    use declined_core::model::CoreEvent;
    big(async {
        let (a, b) = (Phone::new("alice").await, Phone::new("bob").await);
        let dm = friends(&a, &b).await;
        until("en ligne", || async { a.call("getUser", json!({ "userId": b.id })).await["status"] != "offline" }).await;
        let mut events = b.app.subscribe();
        a.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
        until("sonne", || b.app.still_ringing(&dm)).await;
        a.call("leaveVoice", json!({})).await;
        until("ne sonne plus", || async { !b.app.still_ringing(&dm).await }).await;
        let mut rings = Vec::new();
        while let Ok(e) = events.try_recv() {
            if let CoreEvent::CallIncoming { dm_id, from_user_id } = e {
                assert_eq!(dm_id, dm);
                rings.push(from_user_id);
            }
        }
        assert_eq!(rings, [a.id.clone(), String::new()]);
    });
}

/// L'empreinte suffit pendant trois jours, sur le même allumage, et jamais si le fichier est abîmé ou vient du futur.
#[test]
fn a_fingerprint_is_not_enough_forever() {
    use declined_core::phone::password_is_recent as ok;
    const DAY: u64 = 24 * 3600 * 1000;
    assert!(ok("7 1000", 7, 1000) && ok("7 1000", 7, 1000 + 3 * DAY - 1));
    assert!(!ok("7 1000", 7, 1000 + 3 * DAY) && !ok("7 1000", 7, 1000 + 400 * DAY));
    assert!(!ok("7 1000", 8, 1001), "téléphone redémarré");
    assert!(!ok("7 1000", 7, 999), "heure impossible");
    for bad in ["", "7", "7 ", "x 1000", "7 -5", "7 1000 2", "7 99999999999999999999999"] {
        assert!(!ok(bad, 7, 1000), "{bad}");
    }
}
