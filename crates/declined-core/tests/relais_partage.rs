//! Le relais d'une personne sert de boîte aux lettres à tout son entourage, sans manipulation.

use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_crypto::vault::KdfParams;
use declined_proto::wire::BuildProof;
use serde_json::{json, Value};

const PW: &str = "un mot de passe";

struct Pc {
    app: Arc<App>,
    _dir: tempfile::TempDir,
    id: String,
}

impl Pc {
    async fn new(name: &str) -> Pc {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap());
        let mut p = Pc { app, _dir: dir, id: String::new() };
        p.id = p.call("createIdentity", json!({ "username": name, "displayName": name, "password": PW })).await["userId"].as_str().unwrap().into();
        p
    }
    async fn call(&self, m: &str, a: Value) -> Value {
        self.app.dispatch(m, a).await.unwrap_or_else(|e| panic!("{m} : {}", e.0))
    }
    async fn texts(&self, chan: &str) -> Vec<String> {
        let Ok(v) = self.app.dispatch("listMessages", json!({ "channelId": chan, "limit": 100 })).await else { return Vec::new() };
        v["messages"].as_array().unwrap().iter().map(|m| m["content"].as_str().unwrap().into()).collect()
    }
    async fn say(&self, chan: &str, t: &str) {
        self.call("sendMessage", json!({ "channelId": chan, "content": t, "filePaths": [] })).await;
    }
    async fn has_mailbox(&self) -> bool {
        self.app.engine().unwrap().st.lock().await.relays.iter().any(|r| r.mailbox.is_some())
    }
}

async fn soon<F: Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(60), "délai dépassé : {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn befriend(a: &Pc, b: &Pc) -> String {
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    b.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    let rel = |x: &Pc, id: String| {
        let app = x.app.clone();
        async move { app.dispatch("getUser", json!({ "userId": id })).await.map(|u| u["relationship"].clone()).unwrap_or(Value::Null) }
    };
    soon("demande", || async { rel(a, b.id.clone()).await == "pending_in" }).await;
    a.call("acceptFriendRequest", json!({ "userId": b.id, "wordsConfirmed": true })).await;
    soon("amis", || async { rel(b, a.id.clone()).await == "friend" }).await;
    a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().into()
}

#[tokio::test(flavor = "multi_thread")]
async fn friends_get_a_mailbox_and_never_need_to_be_online_together() {
    use declined_relay::server::{self, Config, MailboxService, ManualClock};
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config::local_test(dir.path().to_path_buf());
    c.limits.relay_client_rx_kib_per_second = 0;
    let run = server::start(c, Arc::new(ManualClock::new(1_900_000_000)), true).await.unwrap();
    let code = MailboxService::create_pairing_code(run.service.data_dir(), 1_900_000_000, 15).unwrap();
    let ticket = format!("{}{}#{}#{code}", declined_relay::common::TICKET_PREFIX, run.public_url, run.endpoint.id().to_z32());

    let (a, b, c) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("chloe").await);
    a.call("addRelay", json!({ "ticket": ticket, "label": "" })).await;
    let ab = befriend(&a, &b).await;
    soon("Bob a sa boîte", || b.has_mailbox()).await;
    // Bob, invité, ne peut pas prêter à son tour ce qui n'est pas à lui.
    let bc = befriend(&b, &c).await;
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert!(!c.has_mailbox().await, "un invité a pu inviter");

    // Alice écrit à Bob, absent, puis éteint son PC. Bob lit sans qu'Alice soit revenue.
    soon("Alice connaît la boîte de Bob", || async { a.app.engine().unwrap().st.lock().await.contacts[&b.id].rec.mailbox.is_some() }).await;
    b.call("lock", json!({})).await;
    a.say(&ab, "à lire demain").await;
    soon("déposé", || async { a.app.engine().unwrap().st.lock().await.outbox.get(&b.id).is_none_or(|q| q.iter().all(|i| !i.durable || i.deposited.is_some())) }).await;
    a.call("lock", json!({})).await;
    b.call("unlock", json!({ "password": PW })).await;
    soon("lu", || async { b.texts(&ab).await == ["à lire demain"] }).await;
    // La conversation entre Bob et Chloé continue par ailleurs.
    c.say(&bc, "salut bob").await;
    soon("chloé", || async { b.texts(&bc).await == ["salut bob"] }).await;

    // Amitié terminée : la boîte prêtée est reprise, et l'appli de Bob s'en remet.
    a.call("unlock", json!({ "password": PW })).await;
    a.call("removeFriend", json!({ "userId": b.id })).await;
    soon("boîte reprise", || async { run.service.mailbox_count() == 1 }).await;
    soon("Bob l'a compris", || async { !b.has_mailbox().await }).await;
}
