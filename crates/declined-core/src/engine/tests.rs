//! Plusieurs PC simulés dans un même processus : vrais coffres, vraies clés, vrai réseau local.
//! Chaque test passe par les mêmes commandes que l'interface.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use declined_crypto::vault::KdfParams;
use declined_proto::wire::BuildProof;
use declined_relay::server::{self, Config, MailboxService, ManualClock, RunningRelay};
use serde_json::{json, Value};

use crate::app::App;
use crate::model::CoreEvent;

pub(super) const PW: &str = "un mot de passe";

pub(super) struct Pc {
    pub(super) app: Arc<App>,
    pub(super) dir: tempfile::TempDir,
    pub(super) id: String,
    events: Arc<Mutex<Vec<Value>>>,
}

impl Pc {
    pub(super) async fn bare() -> Pc {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap());
        let events = Arc::new(Mutex::new(Vec::new()));
        let (mut rx, ev) = (app.subscribe(), events.clone());
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(e) => ev.lock().unwrap().push(serde_json::to_value::<CoreEvent>(e).unwrap()),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    Err(_) => {}
                }
            }
        });
        Pc { app, dir, id: String::new(), events }
    }

    pub(super) async fn new(name: &str) -> Pc {
        Pc::bare().await.named(name).await
    }

    /// Tout son trafic passe par ce proxy local, comme avec Tor.
    pub(super) async fn behind(name: &str, proxy: &str) -> Pc {
        let p = Pc::bare().await;
        p.app.set_tor_proxy(Some(proxy.into()));
        p.named(name).await
    }

    async fn named(mut self, name: &str) -> Pc {
        let p = &mut self;
        let me = p.call("createIdentity", json!({ "username": name, "displayName": name.to_uppercase(), "password": PW })).await;
        p.id = me["userId"].as_str().unwrap().into();
        self
    }

    pub(super) async fn try_call(&self, m: &str, a: Value) -> Result<Value, String> {
        self.app.dispatch(m, a).await.map_err(|e| e.0)
    }

    pub(super) async fn call(&self, m: &str, a: Value) -> Value {
        self.try_call(m, a).await.unwrap_or_else(|e| panic!("{m} : {e}"))
    }

    /// Tout ce qui s'affiche, messages de service compris.
    async fn shown(&self, chan: &str) -> Vec<Value> {
        self.call("listMessages", json!({ "channelId": chan, "limit": 100, "notices": true })).await["messages"].as_array().unwrap().clone()
    }

    pub(super) async fn messages(&self, chan: &str) -> Vec<Value> {
        match self.try_call("listMessages", json!({ "channelId": chan, "limit": 100 })).await {
            Ok(v) => v["messages"].as_array().unwrap().clone(),
            Err(_) => Vec::new(),
        }
    }

    /// Un salon d'un serveur, tel que l'interface le reçoit.
    async fn channel(&self, id: &str) -> Value {
        let all = self.call("listServers", json!({})).await;
        all.as_array().unwrap().iter().flat_map(|s| s["channels"].as_array().unwrap().clone()).find(|c| c["id"] == id).unwrap_or(Value::Null)
    }

    pub(super) async fn texts(&self, chan: &str) -> Vec<String> {
        self.messages(chan).await.iter().map(|m| m["content"].as_str().unwrap().into()).collect()
    }

    pub(super) async fn say(&self, chan: &str, text: &str) -> String {
        self.call("sendMessage", json!({ "channelId": chan, "content": text, "filePaths": [] })).await["id"].as_str().unwrap().into()
    }

    pub(super) async fn user(&self, id: &str) -> Value {
        self.try_call("getUser", json!({ "userId": id })).await.unwrap_or(Value::Null)
    }

    /// Oublie les événements déjà vus.
    pub(super) fn clear(&self) {
        self.events.lock().unwrap().clear();
    }

    pub(super) fn seen(&self, f: impl Fn(&Value) -> bool) -> Vec<Value> {
        self.events.lock().unwrap().iter().filter(|e| f(e)).cloned().collect()
    }

    pub(super) fn saw(&self, f: impl Fn(&Value) -> bool) -> bool {
        self.events.lock().unwrap().iter().any(f)
    }
}

pub(super) async fn until<F: Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
    let t = Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(40), "délai dépassé : {what}");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

pub(super) async fn befriend(a: &Pc, b: &Pc) -> String {
    let inv = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await;
    let code = inv["code"].clone();
    let p = b.call("previewInvite", json!({ "code": code })).await;
    assert_eq!(p["inviter"]["userId"], a.id.as_str());
    let words = p["verificationWords"].clone();
    assert_eq!(words.as_array().unwrap().len(), 10);
    b.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    until("demande reçue", || async { a.user(&b.id).await["relationship"] == "pending_in" }).await;
    assert_eq!(a.call("getVerificationWords", json!({ "userId": b.id })).await, words, "mêmes mots des deux côtés");
    a.call("acceptFriendRequest", json!({ "userId": b.id, "wordsConfirmed": true })).await;
    until("amis", || async { b.user(&a.id).await["relationship"] == "friend" && a.user(&b.id).await["relationship"] == "friend" }).await;
    a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().into()
}

pub(super) async fn join(owner: &Pc, who: &Pc, server: &str) {
    let inv = owner.call("createServerInvite", json!({ "serverId": server, "maxUses": 1, "expiresInSeconds": 600 })).await;
    let p = who.call("previewInvite", json!({ "code": inv["code"] })).await;
    assert_eq!(p["server"]["id"], server);
    let s = who.call("joinServer", json!({ "code": inv["code"], "wordsConfirmed": true })).await;
    assert_eq!(s["id"], server);
}

pub(super) fn text_channel(s: &Value, kind: &str) -> String {
    s["channels"].as_array().unwrap().iter().find(|c| c["kind"] == kind).unwrap()["id"].as_str().unwrap().into()
}

#[tokio::test(flavor = "multi_thread")]
async fn friends_and_private_messages() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    // Sans comparer les mots, rien ne part.
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": null })).await["code"].clone();
    assert!(b.try_call("sendFriendRequest", json!({ "code": code })).await.is_err());

    let dm = befriend(&a, &b).await;
    assert_eq!(b.user(&a.id).await["displayName"], "ALICE");
    let m1 = a.say(&dm, "salut bob").await;
    until("reçu", || async { b.texts(&dm).await == ["salut bob"] }).await;
    until("accusé", || async { a.messages(&dm).await[0]["delivery"] == "delivered" }).await;
    assert_eq!(b.call("listDms", json!({})).await[0]["unread"], true);

    b.call("markRead", json!({ "channelId": dm, "messageId": m1 })).await;
    until("lu", || async { a.messages(&dm).await[0]["delivery"] == "read" }).await;
    b.call("addReaction", json!({ "channelId": dm, "messageId": m1, "emoji": { "unicode": "❤️", "name": "heart" } })).await;
    until("réaction", || async { a.messages(&dm).await[0]["reactions"][0]["count"] == 1 }).await;
    a.call("editMessage", json!({ "channelId": dm, "messageId": m1, "content": "salut Bob !" })).await;
    until("modifié", || async { b.texts(&dm).await == ["salut Bob !"] }).await;

    // Bob ne peut ni modifier ni supprimer le message d'Alice.
    assert!(b.try_call("editMessage", json!({ "channelId": dm, "messageId": m1, "content": "x" })).await.is_err());
    assert!(b.try_call("deleteMessage", json!({ "channelId": dm, "messageId": m1 })).await.is_err());

    b.call("setTyping", json!({ "channelId": dm })).await;
    until("saisie", || async { a.saw(|e| e["type"] == "typing" && e["userId"] == b.id.as_str()) }).await;

    let r = b.call("sendMessage", json!({ "channelId": dm, "content": "ça va ?", "replyTo": m1, "filePaths": [] })).await;
    assert_eq!(r["replyTo"]["excerpt"], "salut Bob !");
    until("réponse", || async { a.texts(&dm).await.len() == 2 }).await;
    a.call("deleteMessage", json!({ "channelId": dm, "messageId": m1 })).await;
    until("supprimé", || async { b.texts(&dm).await == ["ça va ?"] }).await;

    // Le code à usage unique ne ressert pas, et l'interface le sait.
    let c = Pc::new("carol").await;
    let used = a.call("listFriendInvites", json!({})).await.as_array().unwrap().iter().find(|i| i["uses"] == 1).unwrap()["code"].clone();
    assert_eq!(c.call("previewInvite", json!({ "code": used })).await["alreadyUsed"], true);
    assert_eq!(c.try_call("sendFriendRequest", json!({ "code": used, "wordsConfirmed": true })).await.unwrap_err(), "invite_used");
}

#[tokio::test(flavor = "multi_thread")]
async fn lock_unlock_and_offline_sync() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "un").await;
    until("reçu", || async { b.texts(&dm).await.len() == 1 }).await;

    b.call("lock", json!({})).await;
    assert_eq!(b.call("getAppState", json!({})).await["phase"], "locked");
    assert!(b.try_call("listDms", json!({})).await.is_err());
    a.say(&dm, "deux, pendant que tu dors").await;
    assert_eq!(b.try_call("unlock", json!({ "password": "mauvais mot" })).await.unwrap_err(), "wrong_password");
    b.call("unlock", json!({ "password": PW })).await;
    until("rattrapé", || async { b.texts(&dm).await == ["un", "deux, pendant que tu dors"] }).await;

    b.call("changePassword", json!({ "current": PW, "next": "nouveau mot de passe" })).await;
    b.call("lock", json!({})).await;
    assert!(b.try_call("unlock", json!({ "password": PW })).await.is_err());
    b.call("unlock", json!({ "password": "nouveau mot de passe" })).await;
    assert_eq!(b.texts(&dm).await.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn server_roles_history_and_kick() {
    let (a, b, c) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("carol").await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "gaming" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    let gen_ = text_channel(&s, "text");
    a.say(&gen_, "avant vous").await;
    join(&a, &b, &sid).await;
    until("historique", || async { b.texts(&gen_).await == ["avant vous"] }).await;
    b.say(&gen_, "coucou").await;
    until("alice lit bob", || async { a.texts(&gen_).await.len() == 2 }).await;

    // Bob s'en va ; Carol arrive et reçoit par Alice les messages signés de Bob.
    b.call("lock", json!({})).await;
    join(&a, &c, &sid).await;
    until("carol a tout", || async { c.texts(&gen_).await == ["avant vous", "coucou"] }).await;
    assert_eq!(c.messages(&gen_).await[1]["authorId"], b.id.as_str());

    b.call("unlock", json!({ "password": PW })).await;
    c.say(&gen_, "salut bob").await;
    until("bob lit carol", || async { b.texts(&gen_).await.len() == 3 }).await;

    // Droits : Bob n'est pas modérateur, puis le devient.
    assert!(b.try_call("kickMember", json!({ "serverId": sid, "userId": c.id })).await.is_err());
    assert!(b.try_call("createChannel", json!({ "serverId": sid, "name": "x", "kind": "text", "categoryId": null, "private": false })).await.is_err());
    let r = a.call("createRole", json!({ "serverId": sid, "name": "Modo" })).await;
    let perms = json!(["VIEW_CHANNEL", "SEND_MESSAGES", "KICK_MEMBERS", "MANAGE_MESSAGES", "READ_HISTORY"]);
    a.call("updateRole", json!({ "serverId": sid, "roleId": r["id"], "permissions": perms, "color": "#3b6ef5", "hoist": true })).await;
    a.call("setMemberRoles", json!({ "serverId": sid, "userId": b.id, "roleIds": [r["id"]] })).await;

    // Salon privé : seule Alice le voit.
    let p = a.call("createChannel", json!({ "serverId": sid, "name": "Secret Défense", "kind": "text", "categoryId": null, "private": true })).await;
    assert_eq!(p["name"], "secret-défense");
    let priv_ = p["id"].as_str().unwrap().to_string();
    a.say(&priv_, "personne ne voit ça").await;

    until("bob modo", || async { b.try_call("kickMember", json!({ "serverId": sid, "userId": c.id })).await.is_ok() }).await;
    until("carol sort", || async { c.call("listServers", json!({})).await.as_array().unwrap().is_empty() }).await;
    until("alice sait", || async { a.call("listServers", json!({})).await[0]["members"].as_array().unwrap().len() == 2 }).await;
    a.say(&gen_, "entre nous").await;
    until("bob lit", || async { b.texts(&gen_).await.last().unwrap() == "entre nous" }).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(c.texts(&gen_).await.is_empty(), "une personne expulsée ne garde ni ne reçoit rien");
    assert!(b.texts(&priv_).await.is_empty());
    let chans = b.call("listServers", json!({})).await[0]["channels"].clone();
    assert!(chans.as_array().unwrap().iter().all(|c| c["id"] != priv_.as_str()));
    // Les messages de Carol restent dans l'historique des autres.
    assert!(a.texts(&gen_).await.contains(&"salut bob".to_string()));

    // Fil, épingle, recherche.
    let m = a.messages(&gen_).await[0]["id"].clone();
    let t = a.call("createThread", json!({ "channelId": gen_, "messageId": m, "name": "On en parle" })).await;
    let tid = t["id"].as_str().unwrap().to_string();
    a.say(&tid, "dans le fil").await;
    until("fil", || async { b.texts(&tid).await == ["dans le fil"] }).await;
    a.call("pinMessage", json!({ "channelId": gen_, "messageId": m })).await;
    until("épingle", || async { b.call("listPins", json!({ "channelId": gen_ })).await.as_array().unwrap().len() == 1 }).await;
    let hits = b.call("searchMessages", json!({ "text": "ENTRE", "scope": { "serverId": sid } })).await;
    assert_eq!(hits.as_array().unwrap().len(), 1);
}

/// Expulsée par quelqu'un dont elle n'a pas encore appris les droits : elle l'apprend quand même et le serveur
/// disparaît, même si la personne qui a donné ces droits n'est plus là pour le lui dire.
#[tokio::test(flavor = "multi_thread")]
async fn a_kick_that_outruns_its_reason_still_lands() {
    let (a, b, c) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("carol").await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "gaming" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    join(&a, &b, &sid).await;
    join(&a, &c, &sid).await;
    until("tous là", || async { b.call("listServers", json!({})).await[0]["members"].as_array().unwrap().len() == 3 }).await;
    until("bob et carol reliés", || async { b.app.engine().unwrap().st.lock().await.contacts.get(&c.id).is_some_and(|x| x.online) }).await;
    let r = a.call("createRole", json!({ "serverId": sid, "name": "Modo" })).await;
    until("rôle connu", || async { c.call("listServers", json!({})).await[0]["roles"].to_string().contains("Modo") }).await;
    {
        // Alice nomme Bob, mais ce message ne part jamais vers Carol.
        let e = a.app.engine().unwrap();
        let mut st = e.st.lock().await;
        st.server_op(&sid, crate::server_state::ServerOpKind::UpdateRole { id: r["id"].as_str().unwrap().into(), name: None, color: None, hoist: None, mentionable: None, permissions: Some(crate::model::Permission::everyone_defaults() | crate::model::Permission::KickMembers.bit()) }).unwrap();
        st.server_op(&sid, crate::server_state::ServerOpKind::SetMemberRoles { user: b.id.clone(), roles: vec![r["id"].as_str().unwrap().into()] }).unwrap();
        st.outbox.remove(&c.id);
    }
    until("bob peut", || async { b.try_call("kickMember", json!({ "serverId": sid, "userId": c.id })).await.is_ok() }).await;
    a.call("lock", json!({})).await;
    until("carol sort", || async { c.call("listServers", json!({})).await.as_array().unwrap().is_empty() }).await;
}

/// Les préférences lues avant le mot de passe : scellées sous Windows, prudentes si elles sont perdues ou illisibles.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn preferences_before_the_password_say_nothing_and_fail_safe() {
    let mut a = Pc::new("alice").await;
    let seal = |on: bool, b: &[u8]| Some(b.iter().map(|x| x ^ 0x5a).chain(on.then_some(7)).take(b.len() + on as usize - !on as usize).collect::<Vec<u8>>());
    *a.app.sealer.lock().unwrap() = Some(Arc::new(seal));
    a.call("updateSettings", json!({ "patch": { "torEnabled": true, "panicHotkey": "Ctrl+Alt+Shift+P" } })).await;
    let file = a.dir.path().join("prefs.json");
    let raw = std::fs::read(&file).unwrap();
    assert!(!raw.windows(3).any(|w| w == b"tor" || w == b"Alt"), "rien de lisible");
    a.call("lock", json!({})).await;
    let reopen = async |dir: &std::path::Path| App::open_with(dir.into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap();
    let b = reopen(a.dir.path()).await;
    assert!(!b.auto_update(), "pas encore descellées : rien ne sort");
    *b.sealer.lock().unwrap() = Some(Arc::new(seal));
    b.unseal_prefs();
    assert!(b.wants_tor() && b.auto_update(), "les vrais choix reviennent");
    drop(b);
    for bad in [Some(&b"{abime"[..]), None] {
        match bad { Some(x) => std::fs::write(&file, x).unwrap(), None => std::fs::remove_file(&file).unwrap() }
        assert!(!reopen(a.dir.path()).await.auto_update(), "perdues : aucune recherche avant l'ouverture");
    }
    a.id.clear();
}

#[tokio::test(flavor = "multi_thread")]
async fn group_dm_files_and_ephemeral() {
    let (a, b, c) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("carol").await);
    befriend(&a, &b).await;
    befriend(&a, &c).await;
    let g = a.call("createGroupDm", json!({ "userIds": [b.id, c.id], "name": "Trio" })).await;
    let gid = g["id"].as_str().unwrap().to_string();
    until("groupe chez les deux", || async {
        b.call("listDms", json!({})).await.as_array().unwrap().iter().any(|d| d["id"] == gid.as_str())
            && c.call("listDms", json!({})).await.as_array().unwrap().iter().any(|d| d["id"] == gid.as_str())
    })
    .await;
    // Bob et Carol ne sont pas amis : ils se parlent quand même dans le groupe.
    b.say(&gid, "yo").await;
    until("carol lit bob", || async { c.texts(&gid).await == ["yo"] }).await;

    // Fichier de 3 Mo, deux blocs et demi.
    let data: Vec<u8> = (0..3_000_001u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    let f = a.dir.path().join("clip.mp4");
    std::fs::write(&f, &data).unwrap();
    let m = a.call("sendMessage", json!({ "channelId": gid, "content": "", "filePaths": [f.to_str().unwrap()] })).await;
    let att = m["attachments"][0]["id"].as_str().unwrap().to_string();
    until("fichier reçu", || async { b.messages(&gid).await.last().is_some_and(|m| m["attachments"][0]["state"] == "available") }).await;
    let out = b.dir.path().join("recu.mp4");
    b.call("saveAttachment", json!({ "attachmentId": att, "path": out.to_str().unwrap() })).await;
    #[cfg(windows)]
    assert!(std::fs::read_to_string(format!("{}:Zone.Identifier", out.display())).unwrap().contains("ZoneId=3"), "Windows doit savoir que ce fichier vient d'ailleurs");
    assert_eq!(std::fs::read(&out).unwrap(), data);
    let app = b.app.clone();
    let id = att.clone();
    let part = tokio::task::spawn_blocking(move || app.read_blob(&format!("/f/{id}"), Some("bytes=1048570-1048585")).unwrap()).await.unwrap();
    assert_eq!((part.start, part.total, &part.data[..]), (1_048_570, 3_000_001, &data[1_048_570..1_048_586]));

    // Éphémère : cinq secondes, chez tout le monde.
    c.call("setDmEphemeral", json!({ "dmId": gid, "seconds": 5 })).await;
    until("réglage partagé", || async { a.call("listDms", json!({})).await.as_array().unwrap().iter().any(|d| d["ephemeralSeconds"] == 5) }).await;
    a.say(&gid, "s'autodétruit").await;
    until("reçu", || async { b.texts(&gid).await.contains(&"s'autodétruit".to_string()) }).await;
    until("disparu", || async { !b.texts(&gid).await.contains(&"s'autodétruit".to_string()) && !a.texts(&gid).await.contains(&"s'autodétruit".to_string()) }).await;
    assert!(b.saw(|e| e["type"] == "message.deleted") || b.texts(&gid).await.len() == 2);

    // Le créateur part : le groupe continue.
    a.call("leaveGroupDm", json!({ "dmId": gid })).await;
    until("parti", || async { b.call("listDms", json!({})).await.as_array().unwrap().iter().any(|d| d["id"] == gid.as_str() && d["memberIds"].as_array().unwrap().len() == 2) }).await;
    b.say(&gid, "encore là ?").await;
    until("oui", || async { c.texts(&gid).await.contains(&"encore là ?".to_string()) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn panic_erases_everywhere() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "secret d'alice").await;
    b.say(&dm, "message de bob").await;
    until("échangés", || async { a.texts(&dm).await.len() == 2 && b.texts(&dm).await.len() == 2 }).await;
    a.call("panic", json!({})).await;
    assert_eq!(a.call("getAppState", json!({})).await["phase"], "no_vault");
    assert!(!a.dir.path().join("data").exists());
    until("effacé chez bob", || async { b.texts(&dm).await == ["message de bob"] }).await;
    let u = b.user(&a.id).await;
    assert_eq!((u["relationship"].as_str(), u["displayName"].as_str()), (Some("none"), Some("Compte effacé")));
    // On peut repartir de zéro sur ce PC.
    a.call("createIdentity", json!({ "username": "neuve", "displayName": "Neuve", "password": PW })).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn backup_restores_identity_and_friends() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "à garder").await;
    until("reçu", || async { b.texts(&dm).await.len() == 1 }).await;
    b.say(&dm, "aussi").await;
    until("échangés", || async { a.texts(&dm).await.len() == 2 }).await;
    let png = a.dir.path().join("cadre.png");
    image::RgbaImage::from_pixel(32, 32, image::Rgba([200, 30, 30, 255])).save(&png).unwrap();
    a.call("importDecoration", json!({ "kind": "avatar_frame", "name": "Rouge", "path": png.to_str().unwrap() })).await;
    let ogg = concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/ui/src/assets/sounds/message.ogg");
    a.call("setCueSound", json!({ "cue": "ring_in", "name": "Ma sonnerie", "path": ogg })).await;
    assert!(a.try_call("setCueSound", json!({ "cue": "inconnu", "name": "x", "path": ogg })).await.is_err());
    assert!(a.try_call("setCueSound", json!({ "cue": "message", "name": "x", "path": png.to_str().unwrap() })).await.is_err());
    let a_cues = a.call("listCueSounds", json!({})).await;
    assert_eq!(a_cues.as_array().unwrap().len(), 1);
    // Mes sons et le style de mon profil (1.0.5) partent aussi dans le fichier de secours.
    a.call("addMySound", json!({ "name": "Klaxon", "emoji": null, "volume": 70, "path": concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/ui/src/assets/soundboard/goutte.ogg") })).await;
    a.call("updateProfile", json!({ "style": { "theme": ["#102030", "#405060"], "nameLook": { "font": 2, "effect": 0, "colors": ["#ffcc00"] } } })).await;
    assert!(a.try_call("updateProfile", json!({ "style": { "theme": ["url(x)", "#405060"] } })).await.is_err());
    let a_sounds = a.call("listMySounds", json!({})).await;
    let a_style = a.call("getMe", json!({})).await["style"].clone();
    assert_eq!(a_style["nameLook"]["colors"], json!(["#ffcc00"]));
    let file = b.dir.path().join("secours.declined-backup");
    a.call("exportBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "includeMessages": true })).await;
    assert!(!std::fs::read(&file).unwrap().windows(9).any(|w| w == "à garder".as_bytes()));
    let a_decorations = a.call("listDecorations", json!({})).await;
    assert_eq!(a_decorations.as_array().unwrap().len(), 1);
    a.call("lock", json!({})).await;

    let n = Pc::bare().await;
    assert_eq!(n.try_call("importBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "faux mot de passe", "newPassword": PW })).await.unwrap_err(), "wrong_password");
    let me = n.call("importBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "newPassword": PW })).await;
    assert_eq!(me["userId"], a.id.as_str());
    assert_eq!(n.texts(&dm).await, ["à garder", "aussi"]);
    assert_eq!(n.call("listDecorations", json!({})).await, a_decorations);
    assert_eq!(n.call("listCueSounds", json!({})).await, a_cues);
    assert_eq!(n.call("listMySounds", json!({})).await, a_sounds);
    assert_eq!(n.call("getMe", json!({})).await["style"], a_style);
    n.call("resetCueSound", json!({ "cue": "ring_in" })).await;
    assert_eq!(n.call("listCueSounds", json!({})).await, json!([]));
    // L'appareil a changé : Bob est prévenu et la conversation attend qu'il revérifie.
    until("alerte", || async { b.user(&a.id).await["keyChanged"] == true }).await;
    assert!(b.try_call("sendMessage", json!({ "channelId": dm, "content": "?", "filePaths": [] })).await.is_err());
    b.call("reverifyUser", json!({ "userId": a.id, "wordsConfirmed": true })).await;
    b.say(&dm, "re").await;
    until("reçu après restauration", || async { n.texts(&dm).await.len() == 3 }).await;
    n.say(&dm, "me revoilà").await;
    until("et dans l'autre sens", || async { b.texts(&dm).await.len() == 4 }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn voice_frames_reach_the_other_side_only_while_present() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    until("ça sonne", || async { b.saw(|e| e["type"] == "call.incoming" && e["fromUserId"] == a.id.as_str()) }).await;
    let heard = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let h = heard.clone();
    b.app.engine().unwrap().hub.lock().unwrap().sink = Some(Arc::new(move |f| h.lock().unwrap().push(f)));
    let call = b.call("acceptCall", json!({ "dmId": dm })).await;
    assert_eq!(call["participants"].as_array().unwrap().len(), 2);
    let rt = tokio::runtime::Handle::current();
    let ea = a.app.engine().unwrap();
    let frame = [&[0u8, 0][..], &[1; 8], b"son"].concat();
    let video = [&[1u8, 1][..], &[2; 8], &vec![7u8; 120_000]].concat();
    until("son et image", || async {
        ea.hub.lock().unwrap().send(&frame, &rt);
        ea.hub.lock().unwrap().send(&video, &rt);
        let v = heard.lock().unwrap();
        v.iter().any(|f| f[32..] == frame[..] && hex::encode(&f[..32]) == a.id) && v.iter().any(|f| f[32..] == video[..])
    })
    .await;
    a.call("setSelfMute", json!({ "muted": true })).await;
    until("micro coupé affiché", || async { b.call("getVoiceStates", json!({})).await[&dm].as_array().is_some_and(|v| v.iter().any(|s| s["selfMute"] == true)) }).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    heard.lock().unwrap().clear();
    ea.hub.lock().unwrap().send(&frame, &rt);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(heard.lock().unwrap().is_empty(), "micro coupé : rien ne part");
    b.call("leaveVoice", json!({})).await;
    a.call("leaveVoice", json!({})).await;
    until("journal d'appel", || async { b.messages(&dm).await.iter().any(|m| m["kind"] == "call" && m["callInfo"]["durationMs"].is_number()) }).await;
}

// ---------------------------------------------------------------- avec un relais

pub(super) struct Relay {
    pub(super) run: RunningRelay,
    _dir: tempfile::TempDir,
}

const T0: u64 = 1_900_000_000;

pub(super) async fn relay() -> Relay {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config::local_test(dir.path().to_path_buf());
    c.limits.relay_client_rx_kib_per_second = 0;
    let run = server::start(c, Arc::new(ManualClock::new(T0)), true).await.unwrap();
    Relay { run, _dir: dir }
}

impl Relay {
    pub(super) fn ticket(&self) -> String {
        let code = MailboxService::create_pairing_code(self.run.service.data_dir(), T0, 15).unwrap();
        format!("{}{}#{}#{}", declined_relay::common::TICKET_PREFIX, self.run.public_url, self.run.endpoint.id().to_z32(), code)
    }
}

/// Ouverture sans mot de passe : il faut le vrai pour l'activer, un changement de mot de passe la suit, et une
/// clé que Windows ne sait plus lire ramène l'écran habituel.
#[tokio::test(flavor = "multi_thread")]
async fn opening_without_a_password() {
    let a = Pc::new("alice").await;
    let broken = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let b = broken.clone();
    *a.app.sealer.lock().unwrap() = Some(std::sync::Arc::new(move |_, d| (!b.load(std::sync::atomic::Ordering::Relaxed)).then(|| d.iter().map(|x| x ^ 0x5a).collect())));
    let asks = || async { a.call("getAppState", json!({})).await["asksPassword"] == true };
    let auto = || async { a.app.dispatch("autoUnlock", json!({})).await };
    assert!(asks().await);
    a.call("lock", json!({})).await;
    assert!(auto().await.is_err(), "pas activé");
    a.call("unlock", json!({ "password": PW })).await;
    assert!(a.app.dispatch("setAskPassword", json!({ "ask": false, "password": "un autre mot" })).await.is_err());
    assert!(asks().await);
    a.call("setAskPassword", json!({ "ask": false, "password": PW })).await;
    a.call("lock", json!({})).await;
    auto().await.unwrap();
    assert_eq!(a.call("getMe", json!({})).await["username"], "alice");
    let next = "encore un mot de passe";
    a.call("changePassword", json!({ "current": PW, "next": next })).await;
    a.call("lock", json!({})).await;
    auto().await.unwrap();
    // Windows ne lit plus la clé : mot de passe demandé, rien n'est perdu.
    a.call("lock", json!({})).await;
    broken.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(auto().await.is_err());
    a.call("unlock", json!({ "password": next })).await;
    a.call("setAskPassword", json!({ "ask": true, "password": "" })).await;
    assert!(asks().await);
    // Le mode fantôme redemande toujours le mot de passe.
    broken.store(false, std::sync::atomic::Ordering::Relaxed);
    a.call("setAskPassword", json!({ "ask": false, "password": next })).await;
    a.call("setGhostMode", json!({ "on": true })).await;
    assert!(asks().await);
}

/// Une ligne expirée, puis une bonne, sans relancer l'appli : la deuxième doit marcher (elle était refusée,
/// la liaison gardait le premier code). Puis le relais redémarre : on y revient avec le vrai jeton.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_pairing_line_replaces_an_expired_one() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let good = r.ticket();
    let old = format!("{}#{}", good.rsplit_once('#').unwrap().0, "ABCD-EFGH-JKMN");
    let t = std::time::Instant::now();
    let why = a.app.dispatch("addRelay", json!({ "ticket": old, "label": "" })).await.unwrap_err().to_string();
    assert!(why.contains("expiré"), "{why}");
    assert!(t.elapsed().as_secs() < 10);
    assert_eq!(a.call("addRelay", json!({ "ticket": good, "label": "HomeLab" })).await["isMine"], true);
    let net = || a.app.engine().unwrap().net();
    until("relié avec le vrai jeton", || async { net().relay_connected() }).await;
    // Une liaison toute neuve n'est acceptée qu'avec un jeton valable, le code ayant servi.
    let url = a.call("getSettings", json!({})).await["relays"][0]["url"].clone();
    assert_eq!(a.call("testRelay", json!({ "url": url })).await["ok"], true);
    // Et on peut se faire un ami aussitôt après.
    befriend(&a, &b).await;
}

/// Changer un réglage ne doit jamais faire disparaître le relais de l'écran, même quand le réseau redémarre.
#[tokio::test(flavor = "multi_thread")]
async fn changing_a_setting_keeps_the_relay_listed() {
    let r = relay().await;
    let a = Pc::new("alice").await;
    let cfg = a.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    for patch in [json!({ "sendTyping": false }), json!({ "relayCalls": true })] {
        let s = a.call("updateSettings", json!({ "patch": patch })).await;
        assert_eq!(s["relays"][0]["url"], cfg["url"], "liste de relais vide après {patch}");
        assert_eq!(s["relays"][0]["isMine"], true);
    }
    assert_eq!(a.call("getSettings", json!({})).await["relays"].as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn overlay_settings_are_bounded_and_hidden_when_locked_or_ghost() {
    let a = Pc::new("alice").await;
    assert!(a.app.allows_overlay());
    let s = a.call("updateSettings", json!({ "patch": { "overlayCorner": "milieu", "overlaySize": "énorme", "overlayOpacity": 9 } })).await;
    assert_eq!(s["overlayCorner"], "top-left");
    assert_eq!(s["overlaySize"], "medium");
    assert_eq!(s["overlayOpacity"], 1.0);
    let s = a.call("updateSettings", json!({ "patch": { "overlayCorner": "bottom-right", "overlayOpacity": 0 } })).await;
    assert_eq!(s["overlayCorner"], "bottom-right");
    assert!((s["overlayOpacity"].as_f64().unwrap() - 0.2).abs() < 1e-6);
    a.call("setGhostMode", json!({ "on": true })).await;
    assert!(!a.app.allows_overlay(), "jamais en mode fantôme");
    a.call("setGhostMode", json!({ "on": false })).await;
    a.app.lock().await.unwrap();
    assert!(!a.app.allows_overlay(), "jamais verrouillée");
}

/// Des réglages écrits avant l'affichage en jeu se relisent avec les valeurs par défaut.
#[test]
fn old_settings_get_the_overlay_defaults() {
    let s: crate::model::Settings = serde_json::from_value(json!({ "theme": "black", "inconnu": 1 })).unwrap();
    assert!(s.overlay_enabled && !s.overlay_speaking_only);
    assert_eq!((s.overlay_corner.as_str(), s.overlay_size.as_str()), ("top-left", "medium"));
}

#[tokio::test(flavor = "multi_thread")]
async fn mailbox_keeps_messages_for_the_absent() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let cfg = a.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    assert_eq!(cfg["isMine"], true);
    let dm = befriend(&a, &b).await;
    // Bob n'avait pas de relais : il adopte celui d'Alice.
    assert_eq!(b.call("getSettings", json!({})).await["relays"].as_array().unwrap().len(), 1);
    until("bob connaît la boîte d'alice", || async {
        let e = b.app.engine().unwrap();
        let st = e.st.lock().await;
        st.contacts[&a.id].rec.mailbox.is_some()
    })
    .await;
    a.app.engine().unwrap().check_mailbox().await.unwrap(); // jetons déclarés
    assert_eq!(a.call("testRelay", json!({ "url": cfg["url"] })).await["ok"], true);

    a.call("lock", json!({})).await;
    let m = b.say(&dm, "tu dors ?").await;
    let img = b.dir.path().join("photo.bin");
    std::fs::write(&img, vec![5u8; 1_500_000]).unwrap();
    b.call("sendMessage", json!({ "channelId": dm, "content": "regarde", "filePaths": [img.to_str().unwrap()] })).await;
    until("déposés", || async { b.messages(&dm).await.iter().all(|x| x["delivery"] == "sent") }).await;
    until("fichier déposé", || async {
        let e = b.app.engine().unwrap();
        let st = e.st.lock().await;
        st.store.list_records::<i64>("file_out").unwrap().is_empty() && st.outbox.values().flatten().all(|i| i.deposited.is_some())
    })
    .await;
    // Le relais ne détient rien de lisible.
    let mut raw = Vec::new();
    for e in walk(r.run.service.data_dir()) {
        raw.extend(std::fs::read(e).unwrap_or_default());
    }
    assert!(!raw.windows(9).any(|w| w == b"tu dors ?"));
    tokio::time::sleep(Duration::from_secs(1)).await;

    // Bob éteint son PC, Alice revient : tout l'attend.
    b.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    until("relevé", || async { a.texts(&dm).await == ["tu dors ?", "regarde"] }).await;
    until("fichier relevé", || async { a.messages(&dm).await[1]["attachments"][0]["state"] == "available" }).await;
    until("effacé du relais", || async {
        let (c, mb) = a.app.engine().unwrap().owner_client().await.unwrap();
        c.status(mb).await.is_ok_and(|s| s.complete_blobs == 0)
    })
    .await;
    b.call("unlock", json!({ "password": PW })).await;
    until("accusé", || async { b.messages(&dm).await.iter().find(|x| x["id"] == m.as_str()).is_some_and(|x| x["delivery"] == "delivered") }).await;
    until("plus rien en attente", || async { b.app.engine().unwrap().st.lock().await.outbox.is_empty() && a.app.engine().unwrap().st.lock().await.outbox.is_empty() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn panic_reaches_the_absent_through_the_mailbox() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    b.call("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
    let dm = befriend(&b, &a).await;
    a.say(&dm, "à oublier").await;
    until("reçu", || async { b.texts(&dm).await.len() == 1 }).await;
    until("boîte connue", || async { a.app.engine().unwrap().st.lock().await.contacts[&b.id].rec.mailbox.is_some() }).await;
    b.app.engine().unwrap().check_mailbox().await.unwrap();
    b.call("lock", json!({})).await;
    let before = walk(r.run.service.data_dir()).len();
    a.call("panic", json!({})).await;
    until("ordre déposé", || async { walk(r.run.service.data_dir()).len() > before }).await;
    b.call("unlock", json!({ "password": PW })).await;
    until("effacé", || async { b.texts(&dm).await.is_empty() }).await;
}

pub(super) fn walk(d: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if e.path().is_dir() { v.extend(walk(&e.path())) } else { v.push(e.path()) }
    }
    v
}

/// Sans relais, deux PC fermés puis rouverts en même temps se retrouvent à leur dernière adresse.
#[tokio::test(flavor = "multi_thread")]
async fn two_pcs_without_a_relay_find_each_other_after_reopening() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    let port = |p: &Pc| p.app.engine().unwrap().net().endpoint().bound_sockets().iter().find(|s| s.is_ipv4()).unwrap().port();
    let before = (port(&a), port(&b));
    a.call("lock", json!({})).await;
    b.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    b.call("unlock", json!({ "password": PW })).await;
    assert_eq!((port(&a), port(&b)), before, "mêmes ports qu'avant");
    a.say(&dm, "de retour").await;
    until("reçu", || async { b.texts(&dm).await == ["de retour"] }).await;
}

/// « Annuler » arrête vraiment le téléchargement, et le reprendre plus tard repart d'où il en était.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_download_stops_and_resumes() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    b.call("updateSettings", json!({ "patch": { "autoDownloadMaxMb": 0 } })).await;
    let big = a.dir.path().join("gros.bin");
    std::fs::write(&big, vec![7u8; 400 << 20]).unwrap();
    a.call("sendMessage", json!({ "channelId": dm, "content": "", "filePaths": [big.to_str().unwrap()] })).await;
    until("annoncé", || async { b.messages(&dm).await.len() == 1 }).await;
    let file = || async { b.messages(&dm).await[0]["attachments"][0].clone() };
    let id = file().await["id"].clone();
    b.call("downloadAttachment", json!({ "attachmentId": id })).await;
    until("commencé", || async { file().await["progress"].as_f64().is_some_and(|p| p > 0.02) }).await;
    b.call("cancelTransfer", json!({ "attachmentId": id })).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let stopped = file().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_ne!(stopped["state"], "available");
    assert_eq!(file().await["progress"], stopped["progress"], "il continuait");
    b.call("downloadAttachment", json!({ "attachmentId": id })).await;
    until("fini", || async { file().await["state"] == "available" }).await;
}

/// Un refus propre à un salon se voit dans les droits de CE salon, et le cœur refuse en français.
#[tokio::test(flavor = "multi_thread")]
async fn channel_exceptions_reach_the_interface() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    let (text, voice) = (text_channel(&s, "text"), text_channel(&s, "voice"));
    join(&a, &b, &sid).await;
    let may = |c: Value, p: &str| c["myPermissions"].as_array().is_some_and(|v| v.iter().any(|x| x == p));
    assert!(may(b.channel(&text).await, "SEND_MESSAGES") && may(b.channel(&voice).await, "CONNECT"));
    for (c, deny) in [(&text, json!(["SEND_MESSAGES", "ADD_REACTIONS"])), (&voice, json!(["CONNECT"]))] {
        a.call("updateChannel", json!({ "channelId": c, "overwrites": [{ "targetId": sid, "targetKind": "role", "allow": [], "deny": deny }] })).await;
    }
    until("refus connus", || async { !may(b.channel(&text).await, "SEND_MESSAGES") && !may(b.channel(&voice).await, "CONNECT") }).await;
    let c = b.channel(&text).await;
    assert!(!may(c.clone(), "ADD_REACTIONS") && may(c, "SEND_IN_THREADS"), "seuls les droits refusés disparaissent");
    assert!(may(a.channel(&text).await, "SEND_MESSAGES"), "la propriétaire garde tout");
    let e = b.try_call("sendMessage", json!({ "channelId": text, "content": "x", "filePaths": [] })).await.unwrap_err();
    assert_eq!(e, "Tu n'as pas la permission d'écrire dans ce salon.");
    assert!(b.try_call("joinVoice", json!({ "channelId": voice })).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_hands_the_server_over_before_leaving() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    join(&a, &b, &sid).await;
    let e = a.try_call("leaveServer", json!({ "serverId": sid })).await.unwrap_err();
    assert!(e.contains("cède-le"), "{e}");
    assert!(b.try_call("transferOwnership", json!({ "serverId": sid, "userId": b.id })).await.is_err(), "un membre ne prend pas le serveur");
    assert!(a.try_call("transferOwnership", json!({ "serverId": sid, "userId": "ab".repeat(32) })).await.is_err(), "ni un inconnu");
    a.call("transferOwnership", json!({ "serverId": sid, "userId": b.id })).await;
    until("bob propriétaire", || async { b.call("listServers", json!({})).await[0]["ownerId"] == b.id.as_str() }).await;
    a.call("leaveServer", json!({ "serverId": sid })).await;
    until("alice partie", || async { b.call("listServers", json!({})).await[0]["members"].as_array().unwrap().len() == 1 }).await;
    assert!(a.saw(|e| e["type"] == "toast" && e["text"].as_str().unwrap().contains("Tu as quitté")));
    b.call("deleteServer", json!({ "serverId": sid })).await;
}

/// Expulsé ou banni : le refus arrive tout de suite, et dit vrai.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_arrival_is_told_at_once() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    let code = a.call("createServerInvite", json!({ "serverId": sid, "maxUses": 0, "expiresInSeconds": 600 })).await["code"].clone();
    let enter = || async {
        b.try_call("previewInvite", json!({ "code": code })).await?;
        b.try_call("joinServer", json!({ "code": code, "wordsConfirmed": true })).await
    };
    enter().await.unwrap();
    a.call("kickMember", json!({ "serverId": sid, "userId": b.id })).await;
    until("expulsé", || async { b.saw(|e| e["type"] == "toast" && e["text"].as_str().unwrap().contains("expulsé")) }).await;
    for (what, want) in [("expulsé", "invite_dead"), ("banni", "invite_banned")] {
        let t = Instant::now();
        assert_eq!(enter().await.unwrap_err(), want);
        // Même sans passer par l'aperçu : le refus de la demande elle-même est écouté.
        assert_eq!(b.try_call("joinServer", json!({ "code": code, "wordsConfirmed": true })).await.unwrap_err(), want);
        assert!(t.elapsed() < Duration::from_secs(6), "{what} : {:?}", t.elapsed());
        if what == "expulsé" {
            let again = a.call("createServerInvite", json!({ "serverId": sid, "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
            b.call("joinServer", json!({ "code": again, "wordsConfirmed": true })).await;
            a.call("banMember", json!({ "serverId": sid, "userId": b.id, "deleteMessagesSeconds": 0 })).await;
            until("banni", || async { b.call("listServers", json!({})).await.as_array().unwrap().is_empty() }).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declined_code_does_not_ask_again() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    assert_eq!(a.try_call("inspectInvite", json!({ "code": code })).await.unwrap_err(), "invite_mine");
    assert_eq!(a.try_call("previewInvite", json!({ "code": code })).await.unwrap_err(), "invite_mine");
    b.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    until("demande reçue", || async { a.user(&b.id).await["relationship"] == "pending_in" }).await;
    a.call("declineFriendRequest", json!({ "userId": b.id })).await;
    until("refus connu", || async { b.user(&a.id).await["relationship"] == "none" }).await;
    assert_eq!(b.try_call("previewInvite", json!({ "code": code })).await.unwrap_err(), "invite_again");
    assert_eq!(b.try_call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await.unwrap_err(), "invite_used");
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    assert!(b.try_call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await.is_err(), "retenu après un redémarrage");
    assert_eq!(a.user(&b.id).await["relationship"], "none");
    assert!(!a.saw(|e| e["type"] == "toast" && e["text"].as_str().unwrap().contains("intercepté")), "fausse alerte");
    // Un nouveau code repart de zéro.
    befriend(&a, &b).await;

    // Bloquer puis débloquer : plus amis, d'un côté comme de l'autre.
    a.call("blockUser", json!({ "userId": b.id })).await;
    a.call("unblockUser", json!({ "userId": b.id })).await;
    until("plus amis", || async { b.user(&a.id).await["relationship"] == "none" && a.user(&b.id).await["relationship"] == "none" }).await;
}

/// « X a rejoint », « X a épinglé », « X a commencé un fil » : à leur place, une seule fois quelle que soit la
/// façon de tourner les pages, et sans jamais compter comme non lus.
#[tokio::test(flavor = "multi_thread")]
async fn service_messages_are_derived_and_never_count() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    let chan = text_channel(&s, "text");
    let mut ids = Vec::new();
    for i in 0..12 {
        ids.push(a.say(&chan, &format!("m{i}")).await);
    }
    join(&a, &b, &sid).await;
    until("historique", || async { b.messages(&chan).await.len() == 12 }).await;
    b.call("markRead", json!({ "channelId": chan, "messageId": ids[11] })).await;
    a.call("pinMessage", json!({ "channelId": chan, "messageId": ids[0] })).await;
    let t = a.call("createThread", json!({ "channelId": chan, "messageId": ids[1], "name": "On en parle" })).await["id"].clone();
    let of = |v: &[Value], k: &str| v.iter().filter(|m| m["kind"] == k).count();
    until("annoncés", || async { let v = b.shown(&chan).await; of(&v, "pin") == 1 && of(&v, "thread_created") == 1 && of(&v, "system") == 1 }).await;
    until("poussés à l'écran", || async { b.saw(|e| e["type"] == "message.created" && e["message"]["kind"] == "pin") && b.saw(|e| e["type"] == "message.created" && e["message"]["threadId"] == t) }).await;
    assert!(a.saw(|e| e["type"] == "message.created" && e["message"]["kind"] == "system" && e["message"]["authorId"] == b.id.as_str()));
    assert_eq!(b.channel(&chan).await["unread"], false, "ne comptent pas comme non lus");
    assert!(!b.saw(|e| e["type"] == "notify"), "ne notifient pas");
    let shown = |v: &[Value]| v.iter().map(|m| m["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let all = shown(&b.shown(&chan).await);
    // Page par page, dans les deux sens, avec n'importe quel premier message comme repère.
    for limit in [1, 3, 5] {
        let mut got = Vec::new();
        let mut before = Value::Null;
        loop {
            let p = b.call("listMessages", json!({ "channelId": chan, "limit": limit, "before": before, "notices": true })).await;
            let v = shown(p["messages"].as_array().unwrap());
            before = json!(v[0]);
            got.splice(0..0, v);
            if p["hasMoreBefore"] == false {
                break;
            }
        }
        assert_eq!(got, all, "vers le passé, {limit} par page");
        let first = b.call("getMessagesAround", json!({ "channelId": chan, "messageId": ids[2], "limit": limit, "notices": true })).await;
        let (mut got, mut more) = (shown(first["messages"].as_array().unwrap()), first["hasMoreAfter"] == true);
        while more {
            let p = b.call("listMessages", json!({ "channelId": chan, "limit": limit, "after": got.last().unwrap(), "notices": true })).await;
            got.extend(shown(p["messages"].as_array().unwrap()));
            more = p["hasMoreAfter"] == true;
        }
        assert_eq!(got, all[all.iter().position(|x| *x == got[0]).unwrap()..], "vers le présent, {limit} par page");
    }
    // Marquer lu depuis un message de service marque le vrai message qui le précède.
    a.say(&chan, "encore").await;
    until("non lu", || async { b.channel(&chan).await["unread"] == true }).await;
    a.call("pinMessage", json!({ "channelId": chan, "messageId": ids[3] })).await;
    until("deuxième épingle", || async { of(&b.shown(&chan).await, "pin") == 2 }).await;
    let last = b.shown(&chan).await.last().unwrap().clone();
    assert_eq!(last["kind"], "pin");
    b.call("markRead", json!({ "channelId": chan, "messageId": last["id"] })).await;
    assert_eq!(b.channel(&chan).await["unread"], false);
    // Le compteur du fil suit chaque message.
    let tid = t.as_str().unwrap();
    b.say(tid, "un").await;
    a.say(tid, "deux").await;
    for p in [&a, &b] {
        until("compteur du fil", || async { p.saw(|e| e["type"] == "thread.updated" && e["thread"]["messageCount"] == 2) }).await;
    }
}

/// Qui arrive après coup reçoit aussi les messages des fils, sans attendre de se reconnecter.
#[tokio::test(flavor = "multi_thread")]
async fn a_newcomer_gets_the_old_threads() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    let chan = text_channel(&s, "text");
    let m = a.say(&chan, "bonjour").await;
    let t = a.call("createThread", json!({ "channelId": chan, "messageId": m, "name": "Fil" })).await["id"].as_str().unwrap().to_string();
    a.say(&t, "un").await;
    a.say(&t, "deux").await;
    join(&a, &b, &sid).await;
    until("messages du fil", || async { b.texts(&t).await == ["un", "deux"] }).await;
    assert_eq!(b.call("listThreads", json!({ "channelId": chan })).await[0]["messageCount"], 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mute_ends_by_itself() {
    let a = Pc::new("alice").await;
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let (sid, chan) = (s["id"].clone(), text_channel(&s, "text"));
    a.call("setChannelMuted", json!({ "channelId": chan, "muted": true, "seconds": 2 })).await;
    a.call("setServerMuted", json!({ "serverId": sid, "muted": true, "seconds": null })).await;
    assert!(a.channel(&chan).await["muted"] == true && a.channel(&chan).await["mutedUntil"].is_i64());
    until("réactivé", || async { a.channel(&chan).await["muted"] == false }).await;
    let server = a.call("listServers", json!({})).await[0].clone();
    assert!(server["muted"] == true && server["mutedUntil"].is_null(), "sans durée, il reste muet");
}

/// L'écran de l'appelant sait si ça sonne, si l'autre refuse, ou s'il est reparti.
#[tokio::test(flavor = "multi_thread")]
async fn a_caller_knows_what_became_of_the_call() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    let last = |p: &Pc| p.events.lock().unwrap().iter().rev().find(|e| e["type"] == "call.updated").map(|e| e["call"].clone()).unwrap();
    let c = a.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    assert!(c["ringing"] == json!([b.id]) && c["answered"] == false);
    until("ça sonne", || async { b.saw(|e| e["type"] == "call.incoming" && e["fromUserId"] == a.id.as_str()) }).await;
    b.call("declineCall", json!({ "dmId": dm })).await;
    until("refusé", || async { last(&a)["declined"] == json!([b.id]) && last(&a)["ringing"] == json!([]) }).await;
    a.call("leaveVoice", json!({})).await;
    a.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    b.call("acceptCall", json!({ "dmId": dm })).await;
    until("décroché", || async { last(&a)["answered"] == true && last(&a)["ringing"] == json!([]) }).await;
    b.call("leaveVoice", json!({})).await;
    until("reparti", || async { last(&a)["participants"].as_array().unwrap().len() == 1 && last(&a)["answered"] == true }).await;
    a.call("leaveVoice", json!({})).await;
}

/// Mesure, à lancer à la main : combien de temps prend l'ajout d'un relais, et s'arrête sur les lenteurs.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "mesure"]
async fn mesure_ajout_de_relais() {
    if let Ok(f) = std::env::var("JOURNAL") {
        let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::new(f)).with_ansi(false).try_init();
    }
    for i in 0..std::env::var("TOURS").ok().and_then(|n| n.parse().ok()).unwrap_or(20) {
        let r = relay().await;
        let a = Pc::new("alice").await;
        let t = std::time::Instant::now();
        let ok = a.app.dispatch("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
        let d = t.elapsed().as_secs_f32();
        if d > 1.5 || ok.is_err() {
            println!("LENT tour {i} : {d:.1} s {}", ok.err().map(|e| e.0).unwrap_or_default());
        }
    }
}

/// Bob a adopté le relais « Tor seulement » de Carol, qui l'a invité (aucune boîte à lui dessus). Mallory, un ami
/// ordinaire, annonce la même .onion avec SON adresse https : Bob ne doit pas la suivre. Si c'est Carol, il la suit.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_giver_of_a_relay_can_move_it() {
    use super::state::{MyMailbox, RelayRec};
    let onion = "a".repeat(56) + ".onion";
    let dir = tempfile::tempdir().unwrap();
    let ck = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
    std::fs::write(dir.path().join("k"), ck.signing_key.serialize_pem()).unwrap();
    std::fs::write(dir.path().join("c"), ck.cert.pem()).unwrap();
    crate::net::TEST_CA.set(iroh::tls::CaTlsConfig::custom_roots([ck.cert.der().clone()])).ok();
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let evil = format!("https://127.0.0.1:{}", tcp.local_addr().unwrap().port());
    let mut c = Config::local_test(dir.path().join("d"));
    c.tls = server::config::TlsMode::Onion;
    c.onion = Some("b".repeat(56) + ".onion");
    c.public_url = Some(evil.clone());
    c.relay_access = server::config::RelayAccess::Open;
    let run = server::start(c, Arc::new(ManualClock::new(T0)), true).await.unwrap();
    let cert = server::door::Certificate::open(&dir.path().join("c"), &dir.path().join("k")).unwrap();
    let (tls, to) = (server::door::acceptor(cert), ([127, 0, 0, 1], run.bound_port).into());
    tokio::spawn(async move {
        while let Ok((s, _)) = tcp.accept().await {
            let tls = tls.clone();
            tokio::spawn(async move { server::door::https(s, &tls, to).await });
        }
    });

    let (m, b, carol) = (Pc::new("mallory").await, Pc::new("bob").await, Pc::new("carol").await);
    befriend(&m, &b).await;
    befriend(&b, &carol).await;
    let old = format!("http://{onion}/#jetonsecret");
    {
        let e = b.app.engine().unwrap();
        let mut st = e.st.lock().await;
        st.relays = vec![RelayRec { desc: old.clone(), label: "Relais d'un ami".into(), mailbox: None }];
        st.store.put("relay_from", &(old.clone(), &carol.id)).unwrap();
        st.refresh_card().unwrap();
    }
    let announce = |who: Arc<App>| {
        let (d, node, to) = (format!("{evil}/#x#{onion}"), *run.endpoint.id().as_bytes(), b.id.clone());
        let code = MailboxService::create_pairing_code(run.service.data_dir(), T0, 15).unwrap();
        async move {
            let e = who.engine().unwrap();
            // Une vraie boîte : l'appli s'aperçoit d'une boîte que le relais ne connaît pas, et cesse de l'annoncer.
            let net = e.net();
            net.add_peer(node, &[d.clone()], &[]).await;
            let at = declined_relay::common::MailboxAddr { relay_url: crate::net::RelayDesc::parse(&d).unwrap().url, node: iroh::EndpointId::from_bytes(&node).unwrap() };
            let c = declined_relay::client::MailboxClient::connect(net.endpoint(), &at).await.unwrap();
            let mailbox = c.pair(Some(&code)).await.unwrap().mailbox;
            let mut st = e.st.lock().await;
            st.relays = vec![RelayRec { desc: d.clone(), label: String::new(), mailbox: Some(MyMailbox { relay: d, node, mailbox, lent: false }) }];
            st.refresh_card().unwrap();
            st.share_mailbox(&to);
            drop(st);
            e.wake.notify_one();
        }
    };
    let bob = &b;
    let moved = |secs: u64| async move {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if !bob.app.engine().unwrap().st.lock().await.relays[0].desc.starts_with("http://") {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        false
    };
    // Sans prêt de boîte : c'est l'adresse du relais qu'on regarde, pas un relais de plus.
    for p in [&m, &carol] {
        p.call("updateSettings", json!({ "patch": { "shareRelay": false } })).await;
    }
    announce(m.app.clone()).await;
    let still = !moved(50).await;
    assert!(still, "un ami quelconque a déplacé mon relais : {:?}", b.app.engine().unwrap().st.lock().await.relays.iter().map(|r| (r.desc.clone(), r.label.clone())).collect::<Vec<_>>());
    announce(carol.app.clone()).await;
    assert!(moved(75).await, "la personne qui me l'a donné doit pouvoir");
}

/// Disque plein : rien n'est affiché comme envoyé, rien n'est accusé, et tout reprend quand il va mieux.
#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_never_loses_or_fakes_a_message() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "un").await;
    until("reçu", || async { b.texts(&dm).await == ["un"] }).await;
    let broken = |pc: Arc<App>, on: bool| async move { pc.engine().unwrap().st.lock().await.store.broken.set(on) };

    broken(a.app.clone(), true).await;
    let err = a.try_call("sendMessage", json!({ "channelId": dm, "content": "perdu ?", "filePaths": [] })).await.unwrap_err();
    assert_eq!(err, super::state::NOT_SAVED);
    assert_eq!(a.texts(&dm).await, ["un"], "il ne doit pas s'afficher");
    broken(a.app.clone(), false).await;

    broken(b.app.clone(), true).await;
    let id = a.say(&dm, "deux").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_ne!(a.messages(&dm).await.iter().find(|m| m["id"] == id.as_str()).unwrap()["delivery"], "delivered", "accusé alors que rien n'est enregistré");
    broken(b.app.clone(), false).await;
    until("repris", || async { b.texts(&dm).await == ["un", "deux"] }).await;
    until("accusé", || async { a.messages(&dm).await.iter().any(|m| m["id"] == id.as_str() && m["delivery"] == "delivered") }).await;

    // La coche est encore juste après un redémarrage.
    b.call("lock", json!({})).await;
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    assert_eq!(a.texts(&dm).await, ["un", "deux"]);
    assert_eq!(a.messages(&dm).await.iter().find(|m| m["id"] == id.as_str()).unwrap()["delivery"], "delivered");
}

/// Un logiciel d'enregistrement ouvert ne se dit qu'aux gens de l'appel, le temps de l'appel.
#[tokio::test(flavor = "multi_thread")]
async fn recording_is_told_only_inside_a_call() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    until("en ligne", || async { b.user(&a.id).await["status"] == "online" }).await;
    let app = a.app.clone();
    tokio::task::spawn_blocking(move || app.set_local_recorders(vec!["OBS".into()])).await.unwrap();
    a.call("setStatus", json!({ "status": "idle" })).await;
    until("statut", || async { b.user(&a.id).await["status"] == "idle" }).await;
    assert_eq!(b.user(&a.id).await["recordingDetected"], false, "hors appel");
    a.call("joinVoice", json!({ "channelId": dm })).await;
    b.call("joinVoice", json!({ "channelId": dm })).await;
    until("prévenu en appel", || async { b.user(&a.id).await["recordingDetected"] == true }).await;
    a.call("leaveVoice", json!({})).await;
    until("plus après", || async { b.user(&a.id).await["recordingDetected"] == false }).await;
}

/// « Cacher mon adresse » tient toujours, relais ou pas : jamais de liaison directe, ni d'adresse dans un code.
#[tokio::test(flavor = "multi_thread")]
async fn hiding_my_address_holds_even_without_a_relay() {
    let a = Pc::new("alice").await;
    let hidden = |app: Arc<App>| async move {
        let e = app.engine().unwrap();
        let st = e.st.lock().await;
        (super::Engine::net_options(&st, &None).hidden, st.direct.len())
    };
    let (h, direct) = hidden(a.app.clone()).await;
    assert!(!h && direct > 0);
    a.call("updateSettings", json!({ "patch": { "relayCalls": true } })).await;
    assert_eq!(hidden(a.app.clone()).await, (true, 0));
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    assert_eq!(hidden(a.app.clone()).await, (true, 0));
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 3600 })).await["code"].as_str().unwrap().to_string();
    assert!(declined_crypto::Invite::decode(&code).unwrap().relays.is_empty(), "aucune adresse de ce PC dans le code");
}

/// Entrée dans un serveur : chacun voit l'autre en ligne, une réponse prévient, et la boîte de réception s'en souvient.
#[tokio::test(flavor = "multi_thread")]
async fn a_newcomer_is_online_and_replies_ping() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let srv = a.call("createServer", json!({ "name": "Bande", "template": "none" })).await;
    let sid = srv["id"].as_str().unwrap().to_string();
    join(&a, &b, &sid).await;
    until("Alice voit Bob en ligne", || async { a.user(&b.id).await["status"] == "online" }).await;
    until("Bob voit Alice en ligne", || async { b.user(&a.id).await["status"] == "online" }).await;
    let chan = a.call("listServers", json!({})).await[0]["channels"].as_array().unwrap().iter().find(|c| c["kind"] == "text").unwrap()["id"].as_str().unwrap().to_string();
    let first = b.say(&chan, "une question").await;
    until("reçue", || async { a.texts(&chan).await.contains(&"une question".to_string()) }).await;
    for (text, ping) in [("sans prévenir", false), ("en prévenant", true)] {
        a.call("sendMessage", json!({ "channelId": chan, "content": text, "filePaths": [], "replyTo": first, "replyMention": ping })).await;
    }
    until("réponses", || async { b.texts(&chan).await.len() >= 3 }).await;
    let seen: Vec<_> = b.messages(&chan).await.into_iter().filter(|m| m["mentionsMe"] == true).map(|m| m["content"].clone()).collect();
    assert_eq!(seen, ["en prévenant"]);
    b.call("lock", json!({})).await;
    b.call("unlock", json!({ "password": PW })).await;
    let inbox = b.call("listMentions", json!({})).await;
    assert_eq!(inbox.as_array().unwrap().len(), 1);
    assert_eq!(inbox[0]["content"], "en prévenant");
}

#[tokio::test(flavor = "multi_thread")]
async fn stickers_mine_and_the_servers() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    let png = a.dir.path().join("chat.png");
    image::RgbaImage::from_pixel(900, 600, image::Rgba([30, 160, 90, 255])).save(&png).unwrap();
    let mine = a.call("addMySticker", json!({ "name": "  Chat  ", "path": png.to_str().unwrap() })).await;
    assert!(a.try_call("addMySticker", json!({ "name": "Encore", "path": png.to_str().unwrap() })).await.is_err(), "doublon");
    assert_eq!(a.call("listMyStickers", json!({})).await[0]["name"], "Chat");
    let app = a.app.clone();
    let url = format!("/k/{}", mine.as_str().unwrap());
    let blob = tokio::task::spawn_blocking(move || app.read_blob(&url, None).unwrap()).await.unwrap();
    assert_eq!(blob.mime, "image/png");

    // Envoyé : un message ordinaire, avec l'image et son nom.
    let m = a.call("sendSticker", json!({ "channelId": dm, "stickerId": mine })).await;
    assert_eq!((m["sticker"]["name"].as_str(), m["content"].as_str(), m["attachments"][0]["width"].as_u64()), (Some("Chat"), Some(""), Some(320)));
    until("reçu", || async { b.messages(&dm).await.last().is_some_and(|m| m["sticker"]["name"] == "Chat" && m["attachments"][0]["state"] == "available") }).await;
    assert_eq!(b.call("listMedia", json!({ "channelId": dm })).await["items"], json!([]), "pas dans l'album");
    let att = b.messages(&dm).await[0]["attachments"][0]["id"].clone();
    b.call("keepSticker", json!({ "attachmentId": att, "name": "Chat d'Alice" })).await;
    assert_eq!(b.call("listMyStickers", json!({})).await[0]["name"], "Chat d'Alice");
    let r = b.call("sendMessage", json!({ "channelId": dm, "content": "ha", "replyTo": m["id"], "filePaths": [] })).await;
    assert_eq!(r["replyTo"]["excerpt"], "Autocollant");

    // Ceux du serveur : même permission que les emojis, et le journal le dit.
    let s = a.call("createServer", json!({ "name": "Atelier", "template": "default" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    let chan = text_channel(&s, "text");
    join(&a, &b, &sid).await;
    assert!(b.try_call("uploadSticker", json!({ "serverId": sid, "name": "Non", "path": "staged:rien" })).await.is_err());
    let small = b.dir.path().join("b.png");
    image::RgbaImage::from_pixel(64, 64, image::Rgba([1, 2, 3, 255])).save(&small).unwrap();
    assert!(b.try_call("uploadSticker", json!({ "serverId": sid, "name": "Non", "path": small.to_str().unwrap() })).await.is_err(), "sans le droit");
    let st = a.call("uploadSticker", json!({ "serverId": sid, "name": "Bien joué !", "path": png.to_str().unwrap() })).await;
    assert_eq!(st["name"], "Bien joué !");
    let server = |v: Value| v.as_array().unwrap().iter().find(|x| x["id"] == sid.as_str()).cloned().unwrap_or(Value::Null);
    until("chez bob", || async {
        let s = server(b.call("listServers", json!({})).await);
        s["stickers"].as_array().is_some_and(|x| x.len() == 1) && s["emojis"].as_array().is_some_and(Vec::is_empty)
    })
    .await;
    until("image arrivée", || async { b.try_call("sendSticker", json!({ "channelId": chan, "stickerId": st["id"], "fromServerId": sid })).await.is_ok() }).await;
    until("posté", || async { a.messages(&chan).await.last().is_some_and(|m| m["sticker"]["name"] == "Bien joué !") }).await;
    let log = a.call("listAuditLog", json!({ "serverId": sid, "offset": 0, "limit": 50 })).await;
    assert!(log["entries"].as_array().unwrap().iter().any(|e| e["action"] == "sticker_create" && e["targetName"] == "Bien joué !"), "{log}");
    a.call("deleteEmoji", json!({ "serverId": sid, "emojiId": st["id"] })).await;
    until("retiré", || async { server(b.call("listServers", json!({})).await)["stickers"].as_array().is_some_and(Vec::is_empty) }).await;

    // Le fichier de secours les emporte.
    let file = b.dir.path().join("secours.declined-backup");
    let had = a.call("listMyStickers", json!({})).await;
    a.call("exportBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "includeMessages": false })).await;
    a.call("lock", json!({})).await;
    let n = Pc::bare().await;
    n.call("importBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "newPassword": PW })).await;
    assert_eq!(n.call("listMyStickers", json!({})).await, had);
    n.call("deleteMySticker", json!({ "id": mine })).await;
    assert_eq!(n.call("listMyStickers", json!({})).await, json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn forum_channels_are_threads_started_by_a_message() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let s = a.call("createServer", json!({ "name": "Atelier", "template": "default" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    join(&a, &b, &sid).await;
    befriend(&a, &b).await;
    let f = a.call("createChannel", json!({ "serverId": sid, "name": "Entraide", "kind": "text", "private": false, "forum": true, "tags": [{ "name": "Aide" }, { "name": " Idée " }] })).await;
    let fid = f["id"].as_str().unwrap().to_string();
    assert_eq!((f["forum"].as_bool(), f["forumTags"][1]["name"].as_str()), (Some(true), Some("Idée")));
    let (aide, idee) = (f["forumTags"][0]["id"].as_u64().unwrap(), f["forumTags"][1]["id"].as_u64().unwrap());
    assert!(a.try_call("createChannel", json!({ "serverId": sid, "name": "x", "kind": "text", "private": false, "forum": true, "tags": [{ "name": "a" }, { "name": "A" }] })).await.is_err());
    until("forum chez bob", || async { b.channel(&fid).await["forum"] == true }).await;

    let post = |title: &str, content: &str, tags: Vec<u64>| json!({ "channelId": fid, "title": title, "content": content, "filePaths": [], "tags": tags });
    for bad in [post("", "x", vec![]), post("Titre", "  ", vec![]), post("Titre", "x", vec![99]), post(&"t".repeat(101), "x", vec![]), post("a\u{202e}b", "x", vec![])] {
        assert!(b.try_call("createForumPost", bad).await.is_err());
    }
    let thread = b.call("createForumPost", post(" Ma question ", "Comment on fait ?", vec![idee])).await;
    let thread = thread.as_str().unwrap().to_string();
    until("sujet chez alice", || async {
        let l = a.call("listForumPosts", json!({ "channelId": fid })).await;
        l.as_array().unwrap().len() == 1 && l[0]["title"] == "Ma question" && l[0]["excerpt"] == "Comment on fait ?" && l[0]["unread"] == true
    })
    .await;
    let l = a.call("listForumPosts", json!({ "channelId": fid })).await;
    assert_eq!((l[0]["threadId"].as_str(), l[0]["authorId"].as_str(), l[0]["replies"].as_u64(), &l[0]["tags"]), (Some(thread.as_str()), Some(b.id.as_str()), Some(0), &json!([idee])));

    // On répond dans le fil, et le premier message s'épingle comme un autre.
    a.say(&thread, "Comme ça.").await;
    a.call("pinMessage", json!({ "channelId": fid, "messageId": l[0]["rootMessageId"] })).await;
    until("réponse", || async {
        let l = b.call("listForumPosts", json!({ "channelId": fid })).await;
        l[0]["replies"] == 1 && l[0]["pinned"] == true && l[0]["unread"] == true
    })
    .await;

    // Étiquettes : un numéro retiré ne ressert pas, et il faut gérer les salons.
    assert!(b.try_call("updateChannel", json!({ "channelId": fid, "tags": [] })).await.is_err());
    let u = a.call("updateChannel", json!({ "channelId": fid, "tags": [{ "id": aide, "name": "Aide !" }, { "id": null, "name": "Autre" }] })).await;
    assert_eq!((u["forumTags"][0]["id"].as_u64(), u["forumTags"][1]["id"].as_u64()), (Some(aide), Some(idee + 1)));
    // Un changement sans étiquettes n'y touche pas.
    let u = a.call("updateChannel", json!({ "channelId": fid, "topic": "Règles" })).await;
    assert_eq!(u["forumTags"].as_array().unwrap().len(), 2);

    // Sans le droit d'écrire ou de créer des fils, pas de sujet.
    a.call("updateChannel", json!({ "channelId": fid, "overwrites": [{ "targetId": sid, "targetKind": "role", "allow": [], "deny": ["CREATE_THREADS"] }] })).await;
    until("droit retiré", || async { !b.channel(&fid).await["myPermissions"].as_array().unwrap().contains(&json!("CREATE_THREADS")) }).await;
    assert!(b.try_call("createForumPost", post("Encore", "x", vec![])).await.is_err());
    // Mode lent entre deux sujets, comme entre deux messages.
    a.call("updateChannel", json!({ "channelId": fid, "overwrites": [], "slowmodeSeconds": 120 })).await;
    until("mode lent", || async { b.channel(&fid).await["slowmodeSeconds"] == 120 && b.channel(&fid).await["myPermissions"].as_array().unwrap().contains(&json!("CREATE_THREADS")) }).await;
    assert!(b.try_call("createForumPost", post("Encore", "x", vec![])).await.unwrap_err().contains("Mode lent"));

    // Une version plus ancienne : un salon texte, ses messages et ses fils.
    assert_eq!(a.channel(&fid).await["kind"], "text");
    assert!(a.texts(&fid).await.contains(&"Comment on fait ?".to_string()));
    assert_eq!(a.call("listThreads", json!({ "channelId": fid })).await[0]["name"], "Ma question");
}

/// Par les commandes de l'interface : fichier choisi puis supprimé, secours sans les messages,
/// restauration, ouverture.
#[tokio::test(flavor = "multi_thread")]
async fn a_capsule_follows_the_backup_and_opens_on_the_new_pc() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    let png = a.dir.path().join("souvenir.png");
    image::RgbaImage::from_pixel(32, 32, image::Rgba([10, 120, 30, 255])).save(&png).unwrap();
    let opens = crate::engine::state::now_ms() + 3_600_000;
    let card = a.call("createCapsule", json!({ "channelId": dm, "content": "ouvre-moi", "filePaths": [png.to_str().unwrap()], "opensAt": opens, "dateLabel": "demain" })).await;
    let card = card["id"].as_str().unwrap().to_string();
    std::fs::remove_file(&png).unwrap();
    assert!(a.try_call("editMessage", json!({ "channelId": dm, "messageId": card, "content": "non" })).await.is_err());
    until("carte reçue", || async { b.messages(&dm).await.len() == 1 }).await;
    assert_eq!(b.call("listMedia", json!({ "channelId": dm })).await["items"], json!([]));

    let file = b.dir.path().join("secours.declined-backup");
    a.call("exportBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "includeMessages": false })).await;
    a.call("lock", json!({})).await;
    let mut n = Pc::bare().await;
    n.id = n.call("importBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "newPassword": PW })).await["userId"].as_str().unwrap().into();
    let shown = n.messages(&dm).await;
    assert_eq!((shown.len(), shown[0]["capsule"]["content"].as_str()), (1, Some("ouvre-moi")));
    until("alerte", || async { b.user(&a.id).await["keyChanged"] == true }).await;
    b.call("reverifyUser", json!({ "userId": a.id, "wordsConfirmed": true })).await;

    let engine = n.app.media_engine().unwrap();
    engine.st.lock().await.open_due_capsules(opens);
    until("contenu et fichier chez bob", || async {
        let m = b.messages(&dm).await;
        m.len() == 2 && m[1]["content"] == "ouvre-moi" && m[1]["attachments"][0]["state"] == "available"
    })
    .await;
    assert_eq!(b.call("listMedia", json!({ "channelId": dm, "limit": 10 })).await["items"][0]["messageId"], b.messages(&dm).await[1]["id"]);
}

/// Éteindre le mode fantôme aboutit toujours : deux appuis de suite, ou un autre ordre pendant que le réseau se
/// refait, donnaient « locked » (plus de moteur pendant la relance) ou écrivaient dans une base vide.
#[tokio::test(flavor = "multi_thread")]
async fn ghost_mode_always_turns_off() {
    let r = relay().await;
    let a = Pc::new("alice").await;
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    drop(r); // relais éteint ; Tor, lui, n'est jamais joignable dans les essais
    a.call("setGhostMode", json!({ "on": true })).await;
    let off = || a.try_call("setGhostMode", json!({ "on": false }));
    let t = std::time::Instant::now();
    let (x, y, z, w) = tokio::join!(
        off(),
        off(),
        a.try_call("getMe", json!({})),
        a.try_call("updateSettings", json!({ "patch": { "sendTyping": false } })),
    );
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    for (what, r) in [("premier appui", x), ("second appui", y), ("getMe", z), ("autre réglage", w)] {
        if let Err(e) = r {
            panic!("{what} : {e}");
        }
    }
    let s = a.call("getSettings", json!({})).await;
    assert_eq!((&s["ghostMode"], &s["torEnabled"], &s["sendTyping"]), (&json!(false), &json!(false), &json!(false)), "{s}");
    a.app.lock().await.unwrap();
    a.app.dispatch("unlock", json!({ "password": PW })).await.unwrap();
    assert_eq!(a.call("getSettings", json!({})).await["ghostMode"], false);
}

/// Un défaut dans le traitement d'un message : jamais « distribué » à tort. Passager, il arrive au nouvel essai. S'il
/// se répète, on y renonce sans bloquer la suite, et la personne qui le reçoit l'apprend.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_breaks_its_reader_is_never_acknowledged() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "un").await;
    until("reçu", || async { b.texts(&dm).await == ["un"] }).await;
    let e = b.app.engine().unwrap();
    for p in [&a, &b] {
        p.call("updateSettings", json!({ "patch": { "decoyEnabled": false, "sendTyping": false } })).await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await; // plus rien d'autre en route
    e.st.lock().await.trip = 1;
    let two = a.say(&dm, "deux").await;
    until("relu", || async { b.texts(&dm).await == ["un", "deux"] }).await;
    until("distribué pour de vrai", || async { a.messages(&dm).await.iter().any(|m| m["id"] == two.as_str() && m["delivery"] == "delivered") }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_always_breaks_is_given_up_honestly() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    a.say(&dm, "un").await;
    until("reçu", || async { b.texts(&dm).await == ["un"] }).await;
    for p in [&a, &b] {
        p.call("updateSettings", json!({ "patch": { "decoyEnabled": false, "sendTyping": false } })).await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    let e = b.app.engine().unwrap();
    e.st.lock().await.trip = 3;
    let bad = a.say(&dm, "maudit").await;
    until("dit à la personne", || async { b.saw(|e| e["type"] == "toast" && e["text"].as_str().is_some_and(|t| t.contains("n'a pas pu être lu"))) }).await;
    a.say(&dm, "après").await;
    until("la suite passe", || async { b.texts(&dm).await.contains(&"après".to_string()) }).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!b.texts(&dm).await.contains(&"maudit".to_string()));
    let m = a.messages(&dm).await;
    assert_ne!(m.iter().find(|m| m["id"] == bad.as_str()).unwrap()["delivery"], "delivered", "accusé alors que rien n'est arrivé");
}

/// Une coupure de courant pendant un dépôt ne le fait pas jeter ; seulement s'il arrête l'appli à chaque fois.
#[tokio::test(flavor = "multi_thread")]
async fn a_deposit_survives_a_power_cut() {
    let a = Pc::new("alice").await;
    let e = a.app.engine().unwrap();
    let st = e.st.lock().await;
    let tries: Vec<bool> = (0..4).map(|_| st.gives_up("aa").unwrap()).collect();
    assert_eq!(tries, [false, false, false, true]);
    assert!(!st.gives_up("bb").unwrap(), "un autre dépôt repart de zéro");
}

/// Annulé, un téléchargement le reste après un redémarrage, et se reprend à la demande.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_download_stays_cancelled_after_a_restart() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    b.call("updateSettings", json!({ "patch": { "autoDownloadMaxMb": 0 } })).await;
    let f = a.dir.path().join("note.bin");
    std::fs::write(&f, vec![7u8; 300_000]).unwrap();
    a.call("sendMessage", json!({ "channelId": dm, "content": "", "filePaths": [f.to_str().unwrap()] })).await;
    until("annoncé", || async { b.messages(&dm).await.len() == 1 }).await;
    let file = || async { b.messages(&dm).await[0]["attachments"][0].clone() };
    let id = file().await["id"].clone();
    b.call("cancelTransfer", json!({ "attachmentId": id })).await;
    b.call("updateSettings", json!({ "patch": { "autoDownloadMaxMb": 25 } })).await;
    b.call("lock", json!({})).await;
    b.call("unlock", json!({ "password": PW })).await;
    until("revenu", || async { b.user(&a.id).await["status"] == "online" }).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    let now = file().await;
    assert_eq!((now["state"].as_str(), now["paused"].as_bool()), (Some("waiting_peer"), Some(true)));
    b.call("downloadAttachment", json!({ "attachmentId": id })).await;
    until("repris", || async { file().await["state"] == "available" }).await;
    assert_eq!(file().await["paused"], false);
}

/// Ma copie a disparu du disque : elle ne passe plus pour disponible, et une autre personne peut me la rendre. Un disque
/// qui refuse d'écrire ne se fait pas passer pour un ami absent.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_file_is_told_and_comes_back_from_a_friend() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    let data: Vec<u8> = (0..1_500_000u32).map(|i| (i % 251) as u8).collect();
    let f = a.dir.path().join("note.bin");
    std::fs::write(&f, &data).unwrap();
    a.call("sendMessage", json!({ "channelId": dm, "content": "", "filePaths": [f.to_str().unwrap()] })).await;
    until("reçu", || async { b.messages(&dm).await.first().is_some_and(|m| m["attachments"][0]["state"] == "available") }).await;
    let file = || async { a.messages(&dm).await[0]["attachments"][0].clone() };
    let id = file().await["id"].as_str().unwrap().to_string();
    let e = a.app.engine().unwrap();
    let blob = crate::store::blob_path(&e.dir, &id);
    std::fs::remove_file(&blob).unwrap();
    let (e2, path) = (e.clone(), format!("f/{id}"));
    let read = move || { let (e, p) = (e2.clone(), path.clone()); tokio::task::spawn_blocking(move || e.read_blob(&p, None).map(|b| b.data).ok()) };
    assert!(read().await.unwrap().is_none());
    assert_eq!(file().await["state"], "failed", "il passait encore pour disponible");
    // Mon disque refuse : c'est dit comme tel.
    std::fs::create_dir(&blob).unwrap();
    assert_eq!(e.download(&id).await.unwrap_err().0, super::state::DISK);
    assert_eq!(file().await["state"], "failed");
    std::fs::remove_dir(&blob).unwrap();
    a.call("downloadAttachment", json!({ "attachmentId": id })).await;
    until("rendu par bob", || async { file().await["state"] == "available" }).await;
    assert_eq!(read().await.unwrap().unwrap(), data);
}

/// Supprimé pendant son téléchargement, un fichier ne revient pas, ni sa trace sur le disque.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_deleted_while_downloading_leaves_nothing() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    b.call("updateSettings", json!({ "patch": { "autoDownloadMaxMb": 0 } })).await;
    let f = a.dir.path().join("gros.bin");
    std::fs::write(&f, vec![7u8; 200 << 20]).unwrap();
    a.call("sendMessage", json!({ "channelId": dm, "content": "", "filePaths": [f.to_str().unwrap()] })).await;
    until("annoncé", || async { b.messages(&dm).await.len() == 1 }).await;
    let m = b.messages(&dm).await[0].clone();
    let id = m["attachments"][0]["id"].as_str().unwrap().to_string();
    b.call("downloadAttachment", json!({ "attachmentId": id })).await;
    until("commencé", || async { b.messages(&dm).await[0]["attachments"][0]["progress"].as_f64().is_some_and(|p| p > 0.05) }).await;
    let e = b.app.engine().unwrap();
    e.st.lock().await.forget_file(&id);
    until("arrêté", || async { !e.downloading.lock().unwrap().contains(&id) }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(e.st.lock().await.file(&id).is_none(), "le fichier est revenu");
    assert!(!crate::store::blob_path(&e.dir, &id).exists(), "ses octets sont restés");
}

/// Le plafond de téléchargements tient même quand tout arrive d'un coup.
#[tokio::test(flavor = "multi_thread")]
async fn downloads_never_exceed_their_limit() {
    let a = Pc::new("alice").await;
    let e = a.app.engine().unwrap();
    let hold = e.st.lock().await; // aucun ne peut avancer
    e.fetch_files((0..10).map(|i| format!("{i:032x}")).collect(), 3);
    assert_eq!(e.downloading.lock().unwrap().len(), 3);
    drop(hold);
    until("places rendues", || async { e.downloading.lock().unwrap().is_empty() }).await;
}

/// Un dépôt refusé, représenté par le relais après une coupure, n'est toujours pas accusé.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_deposit_is_never_acknowledged_later() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "HomeLab" })).await;
    let dm = befriend(&a, &b).await;
    until("bob connaît la boîte d'alice", || async { b.app.engine().unwrap().st.lock().await.contacts[&a.id].rec.mailbox.is_some() }).await;
    let ea = a.app.engine().unwrap();
    ea.check_mailbox().await.unwrap();
    a.call("lock", json!({})).await;
    let m = b.say(&dm, "maudit").await;
    until("déposé", || async { b.messages(&dm).await.iter().any(|x| x["id"] == m.as_str() && x["delivery"] == "sent") }).await;
    let envelope = b.app.engine().unwrap().st.lock().await.outbox.values().flatten().find_map(|i| i.deposited.map(|d| d.0)).unwrap();
    b.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    // Comme si ce dépôt avait déjà été lu et refusé, juste avant une coupure.
    let e = a.app.engine().unwrap();
    e.st.lock().await.store.put_record("envelope", &hex::encode(envelope), &-super::state::now_ms()).unwrap();
    let _ = e.check_mailbox().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let acks = e.st.lock().await.outbox.values().flatten().filter(|i| i.durable).count();
    assert_eq!(acks, 0, "un accusé est parti pour un dépôt refusé");
}

/// Abîmé au milieu : les bords se lisent, le fichier n'est pas bon pour autant.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_damaged_in_the_middle_is_not_called_good() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    let data: Vec<u8> = (0..3_500_000u32).map(|i| (i % 251) as u8).collect();
    let f = a.dir.path().join("note.bin");
    std::fs::write(&f, &data).unwrap();
    a.call("sendMessage", json!({ "channelId": dm, "content": "", "filePaths": [f.to_str().unwrap()] })).await;
    until("reçu", || async { b.messages(&dm).await.first().is_some_and(|m| m["attachments"][0]["state"] == "available") }).await;
    let file = || async { a.messages(&dm).await[0]["attachments"][0].clone() };
    let id = file().await["id"].as_str().unwrap().to_string();
    let e = a.app.engine().unwrap();
    let blob = crate::store::blob_path(&e.dir, &id);
    let mut raw = std::fs::read(&blob).unwrap();
    let mid = raw.len() / 2;
    raw[mid] ^= 1;
    std::fs::write(&blob, raw).unwrap();
    let to = a.dir.path().join("copie.bin");
    assert!(e.save_as(&id, to.to_str().unwrap()).await.is_err());
    assert_eq!(file().await["state"], "failed");
    b.call("lock", json!({})).await; // plus personne pour le rendre
    assert!(e.download(&id).await.is_err(), "les bords ne suffisent pas");
    assert_eq!(file().await["state"], "waiting_peer");
    b.call("unlock", json!({ "password": PW })).await;
    until("bob revenu", || async { a.user(&b.id).await["status"] == "online" }).await;
    a.call("downloadAttachment", json!({ "attachmentId": id })).await;
    until("rendu", || async { file().await["state"] == "available" }).await;
    let (e2, p) = (e.clone(), format!("f/{id}"));
    assert_eq!(tokio::task::spawn_blocking(move || e2.read_blob(&p, None).map(|b| b.data).unwrap_or_default()).await.unwrap(), data);
}

/// Des clics ne dépassent pas la limite non plus, et passent avant le reste ; une annulation immédiate est entendue.
#[tokio::test(flavor = "multi_thread")]
async fn clicked_downloads_wait_their_turn_and_come_first() {
    let a = Pc::new("alice").await;
    let e = a.app.engine().unwrap();
    let ids: Vec<String> = (0..6).map(|i| format!("{i:032x}")).collect();
    let mut st = e.st.lock().await;
    ids.iter().for_each(|i| drop(st.wanted_files.insert(i.clone())));
    st.choose_file(&ids[4], true);
    st.choose_file(&ids[2], true);
    let next = st.next_files();
    assert_eq!((&next[..2], next.len()), (&[ids[4].clone(), ids[2].clone()][..], 6));
    e.fetch_files(next, 2);
    let mut on: Vec<String> = e.downloading.lock().unwrap().iter().cloned().collect();
    on.sort();
    assert_eq!(on, [ids[2].clone(), ids[4].clone()]);
    let _ = e.cancel.send(ids[4].clone());
    st.choose_file(&ids[4], false);
    assert!(!st.next_files().contains(&ids[4]));
    drop(st);
}

/// Vérifier un fichier de secours dit ce qu'il contient et ce qui lui manque, sans rien changer.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_can_be_checked_without_restoring_it() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let f = a.dir.path().join("secours.declined");
    let path = f.to_str().unwrap();
    a.call("exportBackup", json!({ "path": path, "backupPassword": "mot de secours 12", "includeMessages": false })).await;
    let check = |p: &'static str, who: Arc<App>| { let path = path.to_string(); async move { who.dispatch("checkBackup", json!({ "path": path, "backupPassword": p })).await.map_err(|e| e.0) } };
    let r = check("mot de secours 12", a.app.clone()).await.unwrap();
    assert_eq!((r["mine"].as_bool(), r["username"].as_str(), r["friends"].as_u64(), r["newFriends"].as_u64()), (Some(true), Some("alice"), Some(0), Some(0)));
    befriend(&a, &b).await;
    a.call("createServer", json!({ "name": "Nouveau", "template": "custom" })).await;
    let r = check("mot de secours 12", a.app.clone()).await.unwrap();
    assert_eq!((r["newFriends"].as_u64(), r["newServers"].as_u64()), (Some(1), Some(1)), "ajoutés depuis");
    assert_eq!(check("un autre mot 34", a.app.clone()).await.unwrap_err(), "wrong_password");
    assert_eq!(check("mot de secours 12", b.app.clone()).await.unwrap()["mine"], false);
    assert_eq!(a.call("getMe", json!({})).await["username"], "alice");
    std::fs::write(&f, b"pas un fichier de secours").unwrap();
    assert_eq!(check("mot de secours 12", a.app.clone()).await.unwrap_err(), "wrong_password");
}

/// Libérer la place : les fichiers reçus partent, le message reste, mes envois aussi, et le fichier se redemande.
#[tokio::test(flavor = "multi_thread")]
async fn freeing_space_keeps_messages_and_what_i_sent() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    for (who, n) in [(&a, 1_500_000usize), (&b, 700_000)] {
        let f = who.dir.path().join("envoi.bin");
        std::fs::write(&f, vec![3u8; n]).unwrap();
        who.call("sendMessage", json!({ "channelId": dm, "content": "voilà", "filePaths": [f.to_str().unwrap()] })).await;
    }
    let states = || async { b.messages(&dm).await.iter().map(|m| m["attachments"][0]["state"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>() };
    until("arrivés", || async { states().await == ["available", "available"] }).await;
    let u = b.call("getStorage", json!({})).await[0].clone();
    assert_eq!((u["channelId"].as_str(), u["files"].as_u64(), u["freeFiles"].as_u64()), (Some(dm.as_str()), Some(2), Some(1)));
    assert!(u["freeBytes"].as_u64().unwrap() >= 1_500_000 && u["bytes"].as_u64().unwrap() >= 2_200_000);
    let freed = b.call("freeStorage", json!({ "channelId": dm })).await.as_u64().unwrap();
    assert_eq!(freed, u["freeBytes"].as_u64().unwrap());
    let sorted = |mut v: Vec<String>| { v.sort(); v };
    assert_eq!(sorted(states().await), ["available", "waiting_peer"]);
    assert_eq!(b.texts(&dm).await, ["voilà", "voilà"]);
    // Ni tout seul, ni après un redémarrage.
    b.call("lock", json!({})).await;
    b.call("unlock", json!({ "password": PW })).await;
    until("revenu", || async { b.user(&a.id).await["status"] == "online" }).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(sorted(states().await), ["available", "waiting_peer"]);
    let m = b.messages(&dm).await;
    let id = m.iter().map(|m| &m["attachments"][0]).find(|x| x["state"] == "waiting_peer").unwrap()["id"].clone();
    b.call("downloadAttachment", json!({ "attachmentId": id })).await;
    until("redemandé", || async { states().await == ["available", "available"] }).await;
}

/// Une super réaction arrive comme telle, se retire, et tient après un redémarrage.
#[tokio::test(flavor = "multi_thread")]
async fn super_reactions_travel_and_last() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    let m = a.say(&dm, "gagné !").await;
    until("reçu", || async { b.messages(&dm).await.len() == 1 }).await;
    let react = |method: &'static str, burst: bool| { let (dm, m) = (dm.clone(), m.clone()); let b = &b; async move { b.call(method, json!({ "channelId": dm, "messageId": m, "emoji": { "unicode": "🔥", "name": "fire" }, "burst": burst })).await } };
    let seen = || async { let r = a.messages(&dm).await[0]["reactions"][0].clone(); (r["count"].as_u64(), r["superIds"].as_array().map(|v| v.len())) };
    react("addReaction", false).await;
    until("ordinaire", || async { seen().await == (Some(1), Some(0)) }).await;
    react("addReaction", true).await;
    until("super", || async { seen().await == (Some(1), Some(1)) }).await;
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    assert_eq!(seen().await, (Some(1), Some(1)));
    react("removeReaction", false).await;
    until("retirée", || async { a.messages(&dm).await[0]["reactions"].as_array().unwrap().is_empty() }).await;
}
