//! Le relais de la communauté vu de l'appli : un vrai relais en mode « adresse .onion », et un faux Tor local qui
//! note où on lui demande d'aller.

use std::path::PathBuf;

use declined_relay::server::{self, config::TlsMode, service, Config, MailboxService, ManualClock, RunningRelay};
use serde_json::{json, Value};
use tokio::net::{TcpListener, TcpStream};

use super::super::tests::*;
use super::*;
use crate::net::proxy;

/// Relais de la communauté de chaque appli d'essai, d'après son dossier.
pub static LINES: std::sync::Mutex<Vec<(PathBuf, PublicRelay)>> = std::sync::Mutex::new(Vec::new());

struct Town {
    run: RunningRelay,
    onion: String,
    friends: String,
    /// Proxy à donner aux applis, et tout ce qu'elles lui ont demandé.
    tor: String,
    asked: Arc<std::sync::Mutex<Vec<String>>>,
    dir: tempfile::TempDir,
}

impl Town {
    async fn new(letter: &str, open: bool) -> Town {
        let dir = tempfile::tempdir().unwrap();
        // L'adresse des inconnus, et celle des amis, qu'aucun inconnu ne doit apprendre.
        let (onion, friends) = (letter.repeat(56) + ".onion", letter.repeat(55) + "a.onion");
        let mut c = Config::local_test(dir.path().into());
        c.tls = TlsMode::Onion;
        c.onion = Some(friends.clone());
        c.public.enabled = open;
        c.public.onion = Some(onion.clone());
        c.public.bind = Some("127.0.0.1:0".parse().unwrap());
        c.public.work_bits = 1;
        let run = server::start(c, Arc::new(ManualClock::new(1_900_000_000)), true).await.unwrap();
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tor = format!("http://{}", l.local_addr().unwrap());
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (log, ways) = (asked.clone(), [(onion.clone(), run.public.as_ref().unwrap().port.unwrap()), (friends.clone(), run.bound_port)]);
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let (log, ways) = (log.clone(), ways.clone());
                tokio::spawn(proxy::serve(s, move |t| async move {
                    log.lock().unwrap().push(t.host.clone());
                    match ways.iter().find(|(name, _)| *name == t.host) {
                        Some((_, port)) => TcpStream::connect(("127.0.0.1", *port)).await,
                        None => TcpStream::connect((t.host.as_str(), t.port)).await,
                    }
                }));
            }
        });
        Town { run, onion, friends, tor, asked, dir }
    }

    /// Ligne d'appairage de la personne qui héberge.
    fn ticket(&self) -> String {
        let code = MailboxService::create_pairing_code(self.dir.path(), 1_900_000_000, 60).unwrap();
        format!("{}http://{}#{}#{code}", declined_relay::common::TICKET_PREFIX, self.friends, self.run.endpoint.id().to_z32())
    }

    /// Quelqu'un dont l'appli connaît ce relais.
    async fn person(&self, name: &str) -> Pc {
        let p = Pc::behind(name, &self.tor).await;
        self.knows(&p);
        p
    }

    fn knows(&self, p: &Pc) {
        LINES.lock().unwrap().push((p.app.engine().unwrap().dir.clone(), PublicRelay { onion: self.onion.clone(), mailbox_node: self.run.public.as_ref().unwrap().endpoint.id() }));
    }

    fn mailboxes(&self) -> usize {
        self.run.service.report().mailboxes
    }
}

async fn state(p: &Pc) -> Value {
    p.call("getCommunityRelay", json!({})).await
}

async fn is(p: &Pc, s: &str) -> bool {
    state(p).await["state"] == s
}

async fn accept(p: &Pc) {
    p.call("updateSettings", json!({ "patch": { "torEnabled": true, "communityRelay": true } })).await;
    until("boîte obtenue", || is(p, "ready")).await;
}

/// Deux personnes sans aucun relais ni ami : chacune accepte celui de la communauté, elles se parlent, et un message
/// attend celle qui est partie.
#[tokio::test(flavor = "multi_thread")]
async fn two_strangers_talk_with_nothing_to_set_up() {
    let t = Town::new("c", true).await;
    let (a, b) = (t.person("alice").await, t.person("bob").await);
    assert_eq!(state(&a).await, json!({ "available": true, "state": "off", "error": null }));
    accept(&a).await;
    accept(&b).await;
    assert_eq!(t.mailboxes(), 2);
    let r = a.call("getSettings", json!({})).await["relays"].clone();
    assert_eq!((r.as_array().unwrap().len(), &r[0]["community"], &r[0]["label"]), (1, &json!(true), &json!(LABEL)));
    assert_eq!(r[0]["mailbox"]["quotaBytes"], 40 << 20);

    let dm = befriend(&a, &b).await;
    // À sa relève suivante (4 s au plus), `bob` dit au relais qui peut lui laisser quelque chose.
    let eb = b.app.engine().unwrap();
    until("jeton déclaré", || async { !eb.st.lock().await.tokens_dirty }).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    drop(eb);
    b.call("lock", json!({})).await;
    until("absent", || async { a.user(&b.id).await["status"] == "offline" }).await;
    a.call("sendMessage", json!({ "channelId": dm, "content": "à ton retour" })).await;
    // CE message, pas un faux ni une simple mise à jour : tout ce qui attend `bob` est chez le relais.
    let ea = a.app.engine().unwrap();
    until("déposé", || async { ea.st.lock().await.outbox.get(&b.id).is_some_and(|q| q.iter().any(|i| i.track.is_some()) && q.iter().filter(|i| i.durable).all(|i| i.deposited.is_some())) }).await;
    drop(ea);
    a.call("lock", json!({})).await;
    b.call("unlock", json!({ "password": PW })).await;
    until("reçu sans que l'autre soit là", || async { b.messages(&dm).await.iter().any(|m| m["content"] == "à ton retour") }).await;
    // Rien n'est allé ailleurs que vers l'adresse des inconnus : celle des amis n'a jamais été donnée.
    let asked = t.asked.lock().unwrap().clone();
    assert!(!asked.is_empty() && asked.iter().all(|h| *h == t.onion), "{asked:?}");
    for p in [&a, &b] {
        if let Ok(e) = p.app.engine() {
            assert!(e.st.lock().await.relays.iter().all(|r| !r.desc.contains(&t.friends)));
        }
    }
}

/// La personne qui héberge parle à une inconnue : chacune reste de son côté du relais, et elles s'écrivent quand même,
/// présentes ou non. Puis elle lui prête une vraie boîte : la publique est rendue.
#[tokio::test(flavor = "multi_thread")]
async fn the_host_and_a_stranger_meet_across_both_sides() {
    let t = Town::new("g", true).await;
    let (host, b) = (t.person("alice").await, t.person("bob").await);
    host.call("updateSettings", json!({ "patch": { "torEnabled": true, "relayCalls": true, "shareRelay": false } })).await;
    host.call("addRelay", json!({ "ticket": t.ticket(), "label": "Maison" })).await;
    b.call("updateSettings", json!({ "patch": { "relayCalls": true } })).await; // tout par le relais, jamais en direct
    accept(&b).await;
    let dm = befriend(&host, &b).await;
    host.call("sendMessage", json!({ "channelId": dm, "content": "de l'hôte" })).await;
    b.call("sendMessage", json!({ "channelId": dm, "content": "de l'inconnu" })).await;
    let read = |p: &Pc, text: &str| {
        let (app, dm, text) = (p.app.clone(), dm.clone(), text.to_string());
        async move { app.dispatch("listMessages", json!({ "channelId": dm, "limit": 50 })).await.is_ok_and(|v| v.to_string().contains(&text)) }
    };
    until("vers l'inconnu", || read(&b, "de l'hôte")).await;
    until("vers l'hôte", || read(&host, "de l'inconnu")).await;

    // Absent : l'hôte dépose dans la boîte publique, par l'entrée des inconnus.
    let eb = b.app.engine().unwrap();
    until("jeton déclaré", || async { !eb.st.lock().await.tokens_dirty }).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    drop(eb);
    b.call("lock", json!({})).await;
    until("absent", || async { host.user(&b.id).await["status"] == "offline" }).await;
    host.call("sendMessage", json!({ "channelId": dm, "content": "pendant ton absence" })).await;
    let eh = host.app.engine().unwrap();
    until("déposé", || async { eh.st.lock().await.outbox.get(&b.id).is_some_and(|q| q.iter().any(|i| i.track.is_some()) && q.iter().filter(|i| i.durable).all(|i| i.deposited.is_some())) }).await;
    // L'hôte garde sa propre boîte, de son côté, pendant ce temps.
    assert_eq!(host.call("getSettings", json!({})).await["relays"][0]["online"], true);
    b.call("unlock", json!({ "password": PW })).await;
    until("relevé", || read(&b, "pendant ton absence")).await;
    assert_eq!(t.mailboxes(), 1);

    host.call("updateSettings", json!({ "patch": { "shareRelay": true } })).await;
    until("boîte prêtée à la place", || async { t.mailboxes() == 0 && is(&b, "replaced").await }).await;
    host.call("sendMessage", json!({ "channelId": dm, "content": "toujours là" })).await;
    until("encore reliés", || read(&b, "toujours là")).await;
}

/// Un deuxième appareil n'hérite pas de la boîte du premier : on la lui propose, et il en obtient une à lui, avec son
/// propre calcul. Un vrai relais ajouté sur l'appareil principal remplace ensuite les deux.
#[tokio::test(flavor = "multi_thread")]
async fn each_of_my_devices_asks_for_its_own_mailbox() {
    let (t, own) = (Town::new("h", true).await, super::super::tests::relay().await);
    let pc = t.person("alice").await;
    accept(&pc).await;
    let phone = Pc::bare().await;
    phone.app.set_tor_proxy(Some(t.tor.clone()));
    let phone = super::super::devices_tests::link_on(&pc, phone, "Pixel").await;
    t.knows(&phone);
    assert!(is(&phone, "off").await, "proposé, jamais d'office");
    assert_eq!(phone.call("getSettings", json!({})).await["relays"], json!([]));
    assert_eq!(t.mailboxes(), 1);
    accept(&phone).await;
    assert_eq!(t.mailboxes(), 2);
    let box_of = |p: &Pc| {
        let e = p.app.engine().unwrap();
        async move { e.st.lock().await.relays[0].mailbox.as_ref().unwrap().mailbox }
    };
    assert_ne!(box_of(&pc).await, box_of(&phone).await);

    // Le téléphone a refait son réseau : l'un des deux doit garder son adresse le temps de se retrouver.
    let together = |p: &Pc| {
        let (e, t) = (p.app.engine().unwrap(), t.onion.clone());
        async move {
            let st = e.st.lock().await;
            st.other_nodes().iter().all(|n| st.online_nodes.contains(n) && st.dest(&super::super::devices::device_addr(&st.me, n)).is_some_and(|d| d.mailbox.is_some_and(|m| m.relay.contains(&t))))
        }
    };
    until("chacun a la boîte de l'autre", || async { together(&pc).await && together(&phone).await }).await;
    pc.call("addRelay", json!({ "ticket": own.ticket(), "label": "Maison" })).await;
    until("les deux boîtes publiques rendues", || async { t.mailboxes() == 0 && is(&phone, "replaced").await }).await;
}

/// Un relais à soi passe devant, et la boîte publique est rendue. Retiré, celui de la communauté reprend sa place.
#[tokio::test(flavor = "multi_thread")]
async fn a_relay_of_my_own_replaces_it() {
    let (t, own) = (Town::new("d", true).await, super::super::tests::relay().await);
    let a = t.person("alice").await;
    accept(&a).await;
    let mine = a.call("addRelay", json!({ "ticket": own.ticket(), "label": LABEL })).await;
    assert_eq!((&mine["community"], &mine["label"]), (&json!(false), &json!("Mon relais")), "ce nom est réservé");
    until("boîte publique rendue", || async { t.mailboxes() == 0 }).await;
    assert!(is(&a, "replaced").await);
    let relays = a.call("getSettings", json!({})).await["relays"].clone();
    assert_eq!(relays.as_array().unwrap().len(), 1);
    a.call("removeRelay", json!({ "url": mine["url"] })).await;
    until("de nouveau celui de la communauté", || is(&a, "ready")).await;
    // Coupé : la boîte est rendue tout de suite, et plus rien n'est demandé.
    a.call("updateSettings", json!({ "patch": { "communityRelay": false } })).await;
    until("rendue", || async { t.mailboxes() == 0 && a.call("getSettings", json!({})).await["relays"] == json!([]) }).await;
    assert!(is(&a, "off").await);
}

/// Fermé, puis rouvert : l'appli le dit, reste utilisable, et y arrive d'elle-même ensuite.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_relay_is_said_and_nothing_else_breaks() {
    let t = Town::new("e", false).await;
    let (a, b) = (t.person("alice").await, t.person("bob").await);
    a.call("updateSettings", json!({ "patch": { "torEnabled": true, "communityRelay": true } })).await;
    until("refus annoncé", || is(&a, "error")).await;
    assert_eq!(state(&a).await["error"], CLOSED);
    befriend(&b, &a).await; // en direct : rien d'autre n'est cassé
    service::set_public_switch(t.dir.path(), true).unwrap();
    until("rouvert", || async { t.run.service.report().open }).await;
    assert_ne!(a.call("getCommunityRelay", json!({ "retry": true })).await["state"], "error");
    until("obtenue", || is(&a, "ready")).await;
}

/// Sans adresse compilée, sans Tor, ou sous une identité séparée : aucune demande.
#[tokio::test(flavor = "multi_thread")]
async fn it_stays_silent_when_it_should() {
    let t = Town::new("f", true).await;
    let none = Pc::behind("camille", &t.tor).await;
    none.call("updateSettings", json!({ "patch": { "torEnabled": true, "communityRelay": true } })).await;
    assert_eq!(state(&none).await, json!({ "available": false, "state": "off", "error": null }));
    let a = t.person("alice").await;
    a.call("updateSettings", json!({ "patch": { "communityRelay": true } })).await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(is(&a, "tor").await);
    assert_eq!((t.mailboxes(), t.asked.lock().unwrap().len()), (0, 0));

    a.call("updateSettings", json!({ "patch": { "torEnabled": true } })).await;
    until("boîte obtenue", || is(&a, "ready")).await;
    let names = json!({ "username": "autre", "displayName": "Autre" });
    let why = a.app.dispatch("createServer", json!({ "name": "Jardin", "separateIdentity": names })).await.unwrap_err().to_string();
    assert!(why.contains("identités séparées"), "{why}");
    assert_eq!(t.mailboxes(), 1);
}
