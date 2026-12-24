//! Relecture hostile avant la première sortie. Chaque essai décrit ce qui DEVRAIT être vrai et échoue tant
//! que la faille existe. Les failles déjà bouchées sont dans `relecture_fantome.rs`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use declined_core::app::App;
use declined_core::model::{perms_from_slice, CoreEvent, Permission, Relationship};
use declined_core::net::{proxy, RelayDesc};
use declined_core::server_state::{ServerLog, ServerOp, ServerOpKind as Op};
use declined_crypto::vault::KdfParams;
use declined_crypto::{WipeOrder, WipeScope};
use declined_proto::encode;
use declined_proto::wire::*;
use declined_relay::server::{self, Config, MailboxService, ManualClock, RunningRelay};
use serde_json::{json, Value};
use tokio::net::{TcpListener, TcpStream};

const PW: &str = "un mot de passe";
const FORCED: &str = "sous la contrainte";
const T0: u64 = 1_900_000_000;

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
    async fn run(&self, m: &str, a: Value) -> Result<Value, String> {
        self.app.dispatch(m, a).await.map_err(|e| e.0)
    }
    async fn call(&self, m: &str, a: Value) -> Value {
        self.run(m, a).await.unwrap_or_else(|e| panic!("{m} : {e}"))
    }
    async fn texts(&self, chan: &str) -> Vec<String> {
        let Ok(v) = self.run("listMessages", json!({ "channelId": chan, "limit": 100 })).await else { return Vec::new() };
        v["messages"].as_array().unwrap().iter().map(|m| m["content"].as_str().unwrap().into()).collect()
    }
    async fn say(&self, chan: &str, t: &str) {
        self.call("sendMessage", json!({ "channelId": chan, "content": t, "filePaths": [] })).await;
    }
    fn engine(&self) -> Arc<declined_core::engine::Engine> {
        self.app.engine().unwrap()
    }
    /// Relais où se trouve ma boîte aux lettres.
    async fn box_at(&self) -> Option<String> {
        self.engine().st.lock().await.relays.iter().find(|r| r.mailbox.is_some()).map(|r| r.desc.split('#').next().unwrap().to_string())
    }
    /// Envoie ce que mon appli officielle n'enverrait pas.
    async fn forge(&self, to: &str, p: &AppPayload, durable: bool) {
        self.engine().st.lock().await.enqueue(to, p, durable, None);
    }
}

async fn soon<F: Future<Output = bool>>(secs: u64, f: impl Fn() -> F) -> bool {
    let t = Instant::now();
    while !f().await {
        if t.elapsed() > Duration::from_secs(secs) {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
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
    fn url(&self) -> String {
        self.run.public_url.to_string()
    }
}

async fn online(a: &Pc, b: &Pc) {
    for (x, y) in [(a, b), (b, a)] {
        assert!(soon(40, || async { x.engine().st.lock().await.contacts.get(&y.id).is_some_and(|c| c.online) }).await, "préparation : en ligne");
    }
}

fn zoe() -> Value {
    json!({ "username": "zoe", "displayName": "Zoé" })
}

// ---------------------------------------------------------------- adresse IP

/// Alice utilise Tor et a son propre relais. Bob, un ami à l'appli modifiée, annonce pendant l'appel qu'on
/// peut le joindre « par le relais d'Alice, ou par celui-ci » : le sien. L'appli d'Alice ne doit pas y
/// aller sans Tor.
#[tokio::test(flavor = "multi_thread")]
async fn a_friend_cannot_draw_my_address_out_of_tor_during_a_call() {
    let r = relay().await;
    let a = Pc::new("alice").await;
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
    // Entre deux personnes cachées, c'est le plus petit identifiant qui appelle : Bob choisit le sien.
    let mut b = Pc::new("bob").await;
    while b.id < a.id {
        b = Pc::new("bob").await;
    }
    let dm = befriend(&a, &b).await;

    // Le relais de Bob : il note qui vient. Tor, lui, n'y mène pas : tout ce qui arrive est venu en direct.
    let trap = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let trap_port = trap.local_addr().unwrap().port();
    let direct = Arc::new(AtomicUsize::new(0));
    let n = direct.clone();
    tokio::spawn(async move {
        while trap.accept().await.is_ok() {
            n.fetch_add(1, Ordering::SeqCst);
        }
    });
    let tor = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", tor.local_addr().unwrap());
    let through_tor: Arc<Mutex<Vec<u16>>> = Arc::default();
    let log = through_tor.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = tor.accept().await {
            let log = log.clone();
            tokio::spawn(proxy::serve(s, move |t| async move {
                log.lock().unwrap().push(t.port);
                if t.port == trap_port {
                    return Err(std::io::ErrorKind::ConnectionRefused.into());
                }
                TcpStream::connect(("127.0.0.1", t.port)).await
            }));
        }
    });
    a.app.set_tor_proxy(Some(url));
    a.call("updateSettings", json!({ "patch": { "torEnabled": true, "relayCalls": true } })).await;
    online(&a, &b).await;

    a.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    let mine = a.engine().st.lock().await.relays[0].desc.clone();
    assert!(a.engine().st.lock().await.voice.route.as_ref().unwrap().net.is_some(), "préparation : appareil éphémère, sans Tor, vers MON relais");
    let state = |relays: Vec<String>| AppPayload::Voice {
        scope: Scope { space: dm.clone(), chan: dm.clone() },
        msg: VoiceMsg::State {
            joined_at: 1,
            mute: false,
            deaf: false,
            video: false,
            streaming: false,
            via: Some(CallVia { node: *iroh::SecretKey::generate().public().as_bytes(), relays, tor: false }),
        },
    };
    // Témoin : annoncé seul, le relais de Bob n'est cherché qu'à travers Tor.
    let evil = format!("http://127.0.0.1:{trap_port}/");
    b.forge(&a.id, &state(vec![evil.clone()]), false).await;
    assert!(soon(30, || async { through_tor.lock().unwrap().contains(&trap_port) }).await, "témoin : cherché à travers Tor");
    assert_eq!(direct.load(Ordering::SeqCst), 0, "témoin : et seulement à travers Tor");
    b.forge(&a.id, &state(vec![mine, evil]), false).await;
    // Le premier essai de liaison peut durer 35 s avant de laisser la place au suivant.
    let leaked = soon(70, || async { direct.load(Ordering::SeqCst) > 0 }).await;
    assert!(!leaked, "Tor est actif, et le PC d'Alice s'est connecté en direct au relais choisi par Bob");
}

/// « Rien ne la relie au vrai compte : ni identifiant, ni relais, ni adresse » (personas.rs). Aux
/// ouvertures suivantes elle n'a aucune prise UDP ; à la première non plus elle ne doit pas en avoir.
#[tokio::test(flavor = "multi_thread")]
async fn a_separate_identity_hides_its_address_from_the_first_minute() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    b.call("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
    let server = b.call("createServer", json!({ "name": "Club", "template": "gaming", "separateIdentity": null })).await;
    let code = b.call("createServerInvite", json!({ "serverId": server["id"], "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    a.call("joinServer", json!({ "code": code, "wordsConfirmed": true, "separateIdentity": zoe() })).await;
    let hidden = || a.app.engines()[1].net().is_hidden();
    let first = hidden();
    // Ce que Bob en voit : une liaison ouverte par Zoé vers lui trouve-t-elle un chemin direct ?
    let z = a.app.engines()[1].clone();
    let conn = z.dial(&b.id, declined_proto::ALPN_FILE).await;
    let direct = match &conn {
        Ok(c) => soon(8, || async { c.paths().iter().any(|p| p.is_ip()) }).await,
        Err(_) => false,
    };
    drop((conn, z));
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    assert!(hidden(), "témoin : cachée après une relance");
    assert!(first && !direct, "première session : cachée {first}, chemin direct (adresse IP montrée à Bob) {direct}");
}

/// Appels et messages par le relais, sans Tor (`relayCalls`) : les autres ne voient pas mon adresse. Le mot
/// de passe de contrainte ne doit pas la donner à tous mes contacts d'un coup.
#[tokio::test(flavor = "multi_thread")]
async fn duress_orders_do_not_show_an_address_kept_behind_the_relay() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
    a.call("updateSettings", json!({ "patch": { "relayCalls": true } })).await;
    let dm = befriend(&a, &b).await;
    a.say(&dm, "secret").await;
    assert!(soon(30, || async { b.texts(&dm).await.len() == 1 }).await, "préparation");
    assert!(a.engine().net().is_hidden(), "témoin : cachée avant");
    // Le PC de Bob, remplacé par un appareil qui regarde par où on lui parle. Il est sur le même relais, et
    // l'ordre ne donne, comme en vrai, aucune adresse directe : seulement ce relais.
    let desc = a.engine().st.lock().await.relays[0].desc.clone();
    let config = RelayDesc::parse(&desc).unwrap().config(false).unwrap();
    let spy = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .clear_ip_transports()
        .bind_addr((std::net::Ipv4Addr::LOCALHOST, 0))
        .unwrap()
        .secret_key(iroh::SecretKey::generate())
        .alpns(vec![declined_proto::ALPN_MSG.to_vec()])
        .relay_mode(iroh::RelayMode::Custom(iroh::RelayMap::from(config)))
        .net_report_config(declined_relay::common::net_report_config())
        .bind()
        .await
        .unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(10), spy.online()).await;
    let order = (*spy.id().as_bytes(), vec![desc], Vec::new(), None, vec![1, 2, 3]);
    a.call("setDuressPassword", json!({ "current": PW, "duress": FORCED, "username": "lea", "displayName": "Léa" })).await;
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": FORCED })).await;
    let e = a.engine();
    // Même chemin que `under_duress` : le moteur du compte neuf envoie les ordres.
    let sending = tokio::spawn(e.clone().send_orders(rand::random(), vec![order]));
    let conn = tokio::time::timeout(Duration::from_secs(30), async { spy.accept().await.unwrap().await.unwrap() }).await.expect("témoin : l'ordre arrive");
    let seen = soon(10, || async { conn.paths().iter().any(|p| p.is_ip()) }).await;
    sending.abort();
    assert!(!seen, "l'ordre est parti en direct : adresse IP montrée au contact");
}

// ---------------------------------------------------------------- boîtes prêtées

/// Une seule personne, à l'appli modifiée, dit toujours ne pas avoir de boîte : l'hôte lui en offre une
/// nouvelle chaque heure, sans reprendre la précédente. 64 suffisent à fermer le relais à tous.
#[tokio::test(flavor = "multi_thread")]
async fn one_friend_never_holds_more_than_one_lent_box() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
    befriend(&a, &b).await;
    assert!(soon(60, || async { b.box_at().await.is_some() }).await, "préparation : Bob a sa boîte");
    let known = || async { a.engine().st.lock().await.contacts[&b.id].rec.mailbox.is_some() };
    assert!(soon(30, known).await, "préparation");
    assert_eq!(r.run.service.mailbox_count(), 2, "témoin : Alice et Bob");
    for _ in 0..2 {
        {
            // Bob oublie la sienne et le dit à Alice (`Mailbox(None)`).
            let e = b.engine();
            let mut st = e.st.lock().await;
            st.relays.iter_mut().for_each(|r| r.mailbox = None);
            st.share_mailbox(&a.id);
        }
        *b.engine().st.lock().await.contacts.get_mut(&a.id).map(|c| &mut c.rec.my_token).unwrap() = None;
        assert!(soon(30, || async { !known().await }).await, "préparation : Alice le croit");
        // Une heure passe.
        a.engine().st.lock().await.gifts.get_mut(&b.id).unwrap().0 -= 3_700_000;
        assert!(soon(60, || async { b.box_at().await.is_some() }).await || r.run.service.mailbox_count() == 2, "préparation : nouvelle offre");
        assert!(soon(30, known).await, "préparation");
    }
    let n = r.run.service.mailbox_count();
    assert_eq!(n, 2, "Bob occupe {} boîtes sur le relais d'Alice", n - 1);
}

/// L'offre est vérifiée quand elle arrive, pas quand elle sert. Entre les deux, Alice relie son propre
/// relais : sa boîte ne doit pas être remplacée par celle, chez Mallory, qu'elle n'a pas demandée.
#[tokio::test(flavor = "multi_thread")]
async fn a_pending_gift_never_replaces_my_own_relay() {
    let (mine, theirs) = (relay().await, relay().await);
    let (a, m) = (Pc::new("alice").await, Pc::new("mallory").await);
    m.call("addRelay", json!({ "ticket": theirs.ticket(), "label": "" })).await;
    befriend(&m, &a).await;
    // Offre reçue par le réseau, encore en attente.
    let got = soon(60, || async { a.engine().st.lock().await.gift.is_some() || a.box_at().await.is_some() }).await;
    assert!(got && a.box_at().await.is_none(), "préparation : l'offre doit être en attente (relancer l'essai)");
    a.call("addRelay", json!({ "ticket": mine.ticket(), "label": "HomeLab" })).await;
    assert_eq!(a.box_at().await, Some(mine.url()), "témoin : ma boîte est chez moi");
    tokio::time::sleep(Duration::from_secs(15)).await;
    assert_eq!(a.box_at().await, Some(mine.url()), "ma boîte est passée chez Mallory ({})", theirs.url());
}

/// Bob a une boîte prêtée : son accès au relais d'Alice est un jeton à lui seul. S'il crée un serveur sous une
/// identité séparée, la carte de celle-ci ne doit pas porter ce même jeton : deux cartes comparées suffiraient.
#[tokio::test(flavor = "multi_thread")]
async fn a_separate_identity_does_not_carry_my_personal_relay_token() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
    befriend(&a, &b).await;
    assert!(soon(60, || async { b.box_at().await.is_some() }).await, "préparation : Bob a sa boîte");
    b.call("createServer", json!({ "name": "Caché", "template": "none", "separateIdentity": zoe() })).await;
    let token = |e: Arc<declined_core::engine::Engine>| async move {
        let st = e.st.lock().await;
        let card: Card = declined_proto::decode(&st.my_card.body).unwrap();
        card.relays.iter().find_map(|r| RelayDesc::parse(r)?.token)
    };
    let (real, zoe) = (token(b.app.engines()[0].clone()).await, token(b.app.engines()[1].clone()).await);
    let host = token(a.engine()).await;
    assert!(real.is_some() && real != host, "témoin : un jeton par boîte");
    assert_ne!(real, zoe, "les cartes signées de Bob et de Zoé portent le même jeton unique");
}

// ---------------------------------------------------------------- blocage, contrainte, serveur caché

/// Bob est bloqué. Il envoie un ordre « j'efface tout » (accepté même d'une personne bloquée), puis écrit.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_person_cannot_unblock_themselves() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    b.say(&dm, "avant").await;
    assert!(soon(30, || async { a.texts(&dm).await == ["avant"] }).await, "préparation");
    a.call("blockUser", json!({ "userId": b.id })).await;
    b.say(&dm, "bloqué").await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(a.texts(&dm).await, ["avant"], "témoin : le blocage tient");
    let w = {
        let e = b.engine();
        let st = e.st.lock().await;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        encode(&WipeOrder::issue(&st.identity, None, WipeScope::Everything, now)).unwrap()
    };
    b.forge(&a.id, &AppPayload::Wipe(w), true).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    b.say(&dm, "me revoilà").await;
    let back = soon(8, || async { a.texts(&dm).await.contains(&"me revoilà".to_string()) }).await;
    let rel = a.engine().st.lock().await.contacts[&b.id].rec.rel;
    assert!(rel == Relationship::Blocked && !back, "relation : {rel:?} ; son nouveau message est affiché : {back}");
}

/// Ouverte sous la contrainte, puis verrouillée alors que des amis sont absents : les ordres attendent, et
/// gardent le moteur (clés du compte montré, clé réseau du vrai compte) en mémoire pendant des heures.
#[tokio::test(flavor = "multi_thread")]
async fn locking_frees_the_keys_even_after_a_duress_opening() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    befriend(&a, &b).await;
    a.call("setDuressPassword", json!({ "current": PW, "duress": FORCED, "username": "lea", "displayName": "Léa" })).await;
    b.call("lock", json!({})).await;
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": FORCED })).await;
    let w = Arc::downgrade(&a.engine());
    a.call("lock", json!({})).await;
    let freed = soon(20, || async { w.upgrade().is_none() }).await;
    a.call("unlock", json!({ "password": FORCED })).await;
    let w = Arc::downgrade(&a.engine());
    a.call("lock", json!({})).await;
    assert!(soon(20, || async { w.upgrade().is_none() }).await, "témoin : le même compte, sans ordre en attente, est bien libéré");
    assert!(freed, "verrouillé depuis 20 s, le moteur et ses clés sont encore en mémoire");
}

/// Un serveur caché n'est nommé nulle part, pas même quand on en est expulsé.
#[tokio::test(flavor = "multi_thread")]
async fn being_kicked_does_not_name_a_hidden_server() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let s = b.call("createServer", json!({ "name": "Club secret", "template": "none", "separateIdentity": null })).await;
    let code = b.call("createServerInvite", json!({ "serverId": s["id"], "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    a.call("joinServer", json!({ "code": code, "wordsConfirmed": true, "separateIdentity": null })).await;
    a.call("setHiddenCode", json!({ "current": null, "code": "1789" })).await;
    a.call("hideConversation", json!({ "id": s["id"], "hidden": true })).await;
    a.call("closeHidden", json!({})).await;
    assert!(a.call("listServers", json!({})).await.as_array().unwrap().is_empty(), "témoin : caché");
    let mut rx = a.app.subscribe();
    b.call("kickMember", json!({ "serverId": s["id"], "userId": a.id })).await;
    assert!(soon(30, || async { a.engine().st.lock().await.spaces.is_empty() }).await, "préparation : expulsée");
    let mut told = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        match ev {
            CoreEvent::Toast { text, .. } => told.push(text),
            CoreEvent::ServerRemoved { server_id } => told.push(format!("retrait de {server_id}")),
            _ => {}
        }
    }
    assert!(!told.iter().any(|t| t.contains("Club secret")), "affiché à l'écran : {told:?}");
}

// ---------------------------------------------------------------- exclusion temporaire

/// « Ce qui a été écrit avant n'est jamais effacé » (moderation.rs). Une modératrice qui n'a que le droit
/// d'exclure date son exclusion de vingt jours plus tôt : tout ce que Victor a écrit depuis devient
/// irrecevable pour qui ne l'a pas encore (absents, nouveaux venus), même transmis par une personne de
/// confiance. Un effacement de masse, sans le droit ni la trace.
#[test]
fn a_backdated_timeout_does_not_erase_the_past() {
    const DAY: i64 = 86_400_000;
    let now = 1_800_000_000_000i64;
    let refused = |timeout_at: i64| {
        let mut log = ServerLog::new("s1");
        let mut add = |author: &str, at: i64, kind: Op| {
            let n = log.next_lamport();
            let op = ServerOp { id: format!("op{n}"), lamport: n, parents: log.heads(), salt: [0; 16], author: author.into(), at, kind, extra: Vec::new() };
            assert_eq!(log.extend(vec![op]).len(), 1, "opération {n} refusée");
            (format!("op{n}"), log.state().clone())
        };
        let old = now - 60 * DAY;
        add("olga", old, Op::CreateServer { name: "Club".into() });
        for u in ["victor", "mona"] {
            add("olga", old, Op::AddMember { user: u.into(), invite_code_hash: String::new() });
        }
        let role = declined_core::ids::child('r', &add("olga", old, Op::CreateRole { name: "modération".into() }).0);
        let permissions = Some(perms_from_slice(&[Permission::ModerateMembers]));
        add("olga", old, Op::UpdateRole { id: role.clone(), name: None, color: None, hoist: None, mentionable: None, permissions });
        let (_, before) = add("olga", old, Op::SetMemberRoles { user: "mona".into(), roles: vec![role] });
        let (_, after) = add("mona", timeout_at, Op::Timeout { user: "victor".into(), until: Some(now + 7 * DAY) });
        // Un message d'il y a dix jours, écrit quand personne n'était exclu.
        after.during_timeout("victor", now - 10 * DAY, before.max_lamport, true)
    };
    assert!(!refused(now), "témoin : une exclusion datée d'aujourd'hui ne touche pas le passé");
    assert!(!refused(now - 20 * DAY), "exclusion antidatée : le message d'il y a dix jours est refusé partout où il n'est pas encore");
}

/// Témoin de lecture : la description d'un relais se découpe comme les essais le supposent.
#[test]
fn relay_lines_read_back() {
    let d = RelayDesc::parse("http://127.0.0.1:4433/").unwrap();
    assert!(d.token.is_none() && !d.tor_only());
}
