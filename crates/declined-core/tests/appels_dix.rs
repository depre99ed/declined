//! Dix personnes dans le même salon vocal, qui parlent toutes en même temps.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_crypto::vault::KdfParams;
use declined_proto::wire::BuildProof;
use declined_relay::server::{self, Config, MailboxService, ManualClock, RunningRelay};
use serde_json::{json, Value};

const PW: &str = "un mot de passe";
const T0: u64 = 1_900_000_000;

struct Pc {
    app: Arc<App>,
    _dir: tempfile::TempDir,
    id: String,
    /// Trames de voix reçues : (de qui, numéro, instant).
    heard: Arc<Mutex<Vec<(Vec<u8>, u16, Instant)>>>,
}

impl Pc {
    async fn new(name: &str) -> Pc {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap());
        let heard: Arc<Mutex<Vec<(Vec<u8>, u16, Instant)>>> = Arc::default();
        let h = heard.clone();
        app.set_media_sink(Arc::new(move |f: Vec<u8>| {
            if f.get(32) == Some(&0) && f.len() > 44 {
                h.lock().unwrap().push((f[..32].to_vec(), u16::from_be_bytes([f[42], f[43]]), Instant::now()));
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
    fn speak(&self, seq: u16) {
        let mut f = vec![0u8; 10];
        f.extend_from_slice(&seq.to_be_bytes());
        f.extend_from_slice(&[0, 90, 0, 0, 120]);
        f.resize(10 + 249, 7);
        self.app.engine().unwrap().hub.lock().unwrap().send(&f, &tokio::runtime::Handle::current());
    }
}

async fn until<F: Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(60), "délai dépassé : {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}


struct Relay {
    run: RunningRelay,
    _dir: tempfile::TempDir,
}

async fn relay() -> Relay {
    let dir = tempfile::tempdir().unwrap();
    let c = Config::local_test(dir.path().to_path_buf());
    let run = server::start(c, Arc::new(ManualClock::new(T0)), true).await.unwrap();
    Relay { run, _dir: dir }
}

/// Dans le salon, vu par `p`.
async fn inside(p: &Pc, voice: &str) -> usize {
    p.call("getVoiceStates", json!({})).await[voice].as_array().map_or(0, Vec::len)
}

/// Tout le monde parle `secs` secondes ; rend la plus mauvaise écoute (part des trames reçues) et le pire trou.
async fn everyone_talks(all: &[&Pc], secs: u64) -> (f64, u128, String) {
    for p in all {
        p.heard.lock().unwrap().clear();
    }
    let n = secs * 50;
    let mut tick = tokio::time::interval(Duration::from_millis(20));
    for seq in 0..n {
        tick.tick().await;
        all.iter().for_each(|p| p.speak(seq as u16));
    }
    tokio::time::sleep(Duration::from_millis(800)).await;
    let (mut worst, mut gap, mut who) = (1.0f64, 0, String::new());
    for (i, p) in all.iter().enumerate() {
        let mut from: HashMap<Vec<u8>, Vec<(u16, Instant)>> = HashMap::new();
        for (u, s, t) in p.heard.lock().unwrap().iter() {
            from.entry(u.clone()).or_default().push((*s, *t));
        }
        for (j, q) in all.iter().enumerate().filter(|(j, _)| *j != i) {
            let got = from.get(&hex::decode(&q.id).unwrap()).cloned().unwrap_or_default();
            let part = got.iter().map(|g| g.0).collect::<HashSet<_>>().len() as f64 / n as f64;
            if part < worst {
                (worst, who) = (part, format!("{j} entendu par {i}"));
            }
            gap = gap.max(got.windows(2).map(|w| w[1].1.saturating_duration_since(w[0].1).as_millis()).max().unwrap_or(u128::MAX));
        }
    }
    (worst, gap, who)
}

async fn ten(with_relay: bool) {
    let r = if with_relay { Some(relay().await) } else { None };
    let mut all = Vec::new();
    for i in 0..10 {
        all.push(Pc::new(&format!("personne{i}")).await);
    }
    if let Some(r) = &r {
        let code = MailboxService::create_pairing_code(r.run.service.data_dir(), T0, 15).unwrap();
        let ticket = format!("{}{}#{}#{}", declined_relay::common::TICKET_PREFIX, r.run.public_url, r.run.endpoint.id().to_z32(), code);
        all[0].call("addRelay", json!({ "ticket": ticket, "label": "relais" })).await;
    }
    let s = all[0].call("createServer", json!({ "name": "Les dix", "template": "gaming" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    let voice = s["channels"].as_array().unwrap().iter().find(|c| c["kind"] == "voice").unwrap()["id"].as_str().unwrap().to_string();
    for p in &all[1..] {
        let inv = all[0].call("createServerInvite", json!({ "serverId": sid, "maxUses": 1, "expiresInSeconds": 600 })).await;
        p.call("previewInvite", json!({ "code": inv["code"] })).await;
        p.call("joinServer", json!({ "code": inv["code"], "wordsConfirmed": true })).await;
    }
    until("dix membres partout", || async {
        for p in &all {
            if p.call("listServers", json!({})).await[0]["members"].as_array().unwrap().len() != 10 {
                return false;
            }
        }
        true
    })
    .await;
    // Tous d'un coup, comme au début d'une soirée.
    let t = Instant::now();
    futures(all.iter().map(|p| p.call("joinVoice", json!({ "channelId": voice })))).await;
    until("dix dans le salon, reliés deux à deux", || async {
        for p in &all {
            let e = p.app.engine().unwrap();
            let linked = e.hub.lock().unwrap().peers.values().filter(|x| x.conn.as_ref().is_some_and(|c| c.close_reason().is_none())).count();
            if inside(p, &voice).await != 10 || linked != 9 {
                return false;
            }
        }
        true
    })
    .await;
    eprintln!("relais {with_relay} : dix reliés deux à deux en {:.1} s", t.elapsed().as_secs_f32());
    let every: Vec<&Pc> = all.iter().collect();
    everyone_talks(&every, 1).await;
    let (worst, gap, who) = everyone_talks(&every, 8).await;
    eprintln!("à dix : pire écoute {:.1} % ({who}), pire trou {gap} ms", worst * 100.0);
    assert!(worst > 0.97 && gap < 400);
    // Trois partent, un revient : clés renouvelées, les autres s'entendent toujours, les partis plus du tout.
    for p in &all[7..] {
        p.call("leaveVoice", json!({})).await;
    }
    all[7].call("joinVoice", json!({ "channelId": voice })).await;
    let rest: Vec<&Pc> = all[..8].iter().collect();
    until("huit restent", || async {
        for p in &rest {
            let linked = p.app.engine().unwrap().hub.lock().unwrap().peers.values().filter(|x| x.conn.as_ref().is_some_and(|c| c.close_reason().is_none())).count();
            if inside(p, &voice).await != 8 || linked != 7 {
                return false;
            }
        }
        true
    })
    .await;
    all[8..].iter().for_each(|p| p.heard.lock().unwrap().clear());
    everyone_talks(&rest, 1).await;
    let (worst, gap, who) = everyone_talks(&rest, 5).await;
    eprintln!("à huit, après des départs : pire écoute {:.1} % ({who}), pire trou {gap} ms", worst * 100.0);
    assert!(worst > 0.97 && gap < 400);
    assert!(all[8..].iter().all(|p| p.heard.lock().unwrap().is_empty()), "une personne partie entend encore");
}

async fn futures<T>(it: impl Iterator<Item = impl Future<Output = T>>) {
    let mut v: Vec<_> = it.map(Box::pin).collect();
    std::future::poll_fn(|cx| {
        v.retain_mut(|f| f.as_mut().poll(cx).is_pending());
        if v.is_empty() { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ten_people_hear_each_other() {
    ten(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ten_people_who_met_through_a_relay_hear_each_other() {
    ten(true).await;
}
