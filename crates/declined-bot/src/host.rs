//! Le compte d'un bot et ce que son programme peut lui demander.
//!
//! La liste `CALLS` est fermée : une commande du cœur absente d'ici n'existe pas pour un bot (mot de passe, sauvegarde,
//! panique, invitations, appels…). Les droits dans un serveur, eux, sont vérifiés par le cœur, comme pour tout membre.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::audio;
use crate::timers::Timers;
use declined_core::app::App;
use declined_core::model::CoreEvent;
use declined_proto::wire::BuildProof;
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

/// (nom pour le programme, commande du cœur).
const CALLS: &[(&str, &str)] = &[
    ("getMe", "getMe"),
    ("setProfile", "updateProfile"),
    ("setStatus", "setStatus"),
    ("setActivity", "setCustomStatus"),
    ("setCommands", "botSetCommands"),
    // demandes
    ("respond", "botAnswer"),
    // messages
    ("sendMessage", "botSend"),
    ("editMessage", "botEdit"),
    ("deleteMessage", "deleteMessage"),
    ("listMessages", "listMessages"),
    ("addReaction", "addReaction"),
    ("removeReaction", "removeReaction"),
    ("clearReactions", "clearReactions"),
    ("pinMessage", "pinMessage"),
    ("unpinMessage", "unpinMessage"),
    ("typing", "setTyping"),
    ("saveAttachment", "saveAttachment"),
    ("createThread", "createThread"),
    ("updateThread", "updateThread"),
    ("listThreads", "listThreads"),
    ("deleteThread", "deleteThread"),
    ("listPins", "listPins"),
    ("searchMessages", "searchMessages"),
    ("sendPoll", "sendPoll"),
    ("closePoll", "closePoll"),
    ("sendSticker", "sendSticker"),
    ("createForumPost", "createForumPost"),
    // personnes et messages privés
    ("getUser", "getUser"),
    ("openDm", "openDm"),
    // serveurs
    ("listServers", "listServers"),
    ("leaveServer", "leaveServer"),
    ("createChannel", "createChannel"),
    ("updateChannel", "updateChannel"),
    ("deleteChannel", "deleteChannel"),
    ("moveChannel", "moveChannel"),
    ("createCategory", "createCategory"),
    ("updateCategory", "updateCategory"),
    ("deleteCategory", "deleteCategory"),
    ("moveCategory", "moveCategory"),
    ("createRole", "createRole"),
    ("updateRole", "updateRole"),
    ("deleteRole", "deleteRole"),
    ("reorderRoles", "reorderRoles"),
    ("setMemberRoles", "setMemberRoles"),
    ("setNickname", "setNickname"),
    ("kickMember", "kickMember"),
    ("timeoutMember", "timeoutMember"),
    ("banMember", "banMember"),
    ("unbanMember", "unbanMember"),
    ("listBans", "listBans"),
    ("listAuditLog", "listAuditLog"),
    ("addEmoji", "uploadEmoji"),
    ("renameEmoji", "renameEmoji"),
    ("deleteEmoji", "deleteEmoji"),
    ("addSticker", "uploadSticker"),
    ("addSound", "uploadSound"),
    ("deleteSound", "deleteSound"),
    // vocal : parler, jamais écouter
    ("joinVoice", "joinVoice"),
    ("leaveVoice", "leaveVoice"),
    ("playSound", "playSound"),
    ("audio", "botAudio"),
    ("getVoiceStates", "getVoiceStates"),
    ("muteMember", "serverMuteMember"),
    ("disconnectMember", "disconnectMember"),
    ("moveMember", "moveMember"),
    // rendez-vous du serveur
    ("createEvent", "createEvent"),
    ("updateEvent", "updateEvent"),
    ("deleteEvent", "deleteEvent"),
    ("joinEvent", "joinEvent"),
    // mémoire chiffrée du programme
    ("store", "botStore"),
    ("addRelay", "addRelay"),
];

pub struct Host {
    pub app: Arc<App>,
    pub dir: PathBuf,
    me: String,
    timers: Arc<Timers>,
}

fn proof() -> BuildProof {
    let mut p = BuildProof { version: env!("CARGO_PKG_VERSION").into(), ..Default::default() };
    if let Ok(exe) = std::env::current_exe() {
        p.build_hash = std::fs::read(&exe).map(|b| declined_crypto::release::hash_build(&b)).unwrap_or_default();
        p.release_signature = std::fs::read(exe.with_file_name("declined-bot.sig")).unwrap_or_default();
    }
    p
}

/// Mot de passe du coffre : donné par l'environnement, sinon tiré au hasard et rangé à côté, lisible du seul compte.
fn password(dir: &Path) -> Result<String, String> {
    if let Ok(p) = std::env::var("DECLINED_BOT_PASSWORD") {
        return Ok(p);
    }
    let f = dir.join("cle-du-coffre");
    if let Ok(p) = std::fs::read_to_string(&f) {
        return Ok(p.trim().into());
    }
    let hex: String = declined_crypto::random_id().iter().chain(&declined_crypto::random_id()).map(|b| format!("{b:02x}")).collect();
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut w = o.open(&f).map_err(|e| format!("{} : {e}", f.display()))?;
    std::io::Write::write_all(&mut w, hex.as_bytes()).map_err(|e| e.to_string())?;
    Ok(hex)
}

impl Host {
    /// Ouvre le compte rangé dans ce dossier, ou le crée.
    pub async fn open(dir: &Path, name: &str) -> Result<Host, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{} : {e}", dir.display()))?;
        let app = App::open(dir.join("compte"), env!("CARGO_PKG_VERSION"), proof()).await.map_err(|e| e.0)?;
        let pw = password(dir)?;
        let call = |m: &'static str, a: Value| app.dispatch(m, a);
        let state = call("getAppState", json!({})).await.map_err(|e| e.0)?;
        if state["phase"] == "no_vault" {
            let user: String = name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.')).take(32).collect();
            let user = if user.len() < 2 { "bot".into() } else { user };
            call("createIdentity", json!({ "username": user, "displayName": name, "password": pw })).await.map_err(|e| e.0)?;
        } else {
            call("unlock", json!({ "password": pw })).await.map_err(|e| format!("Coffre du bot : {}", e.0))?;
        }
        // Un bot reste ouvert, répond à tous, et n'envoie ni frappe automatique ni faux trafic inutile à son hébergeur.
        call("updateSettings", json!({ "patch": { "autoLockMinutes": 0, "allowMessageRequests": "everyone", "sendReadReceipts": false, "autoDownloadMaxMb": 0, "autoVideoMaxMb": 0 } })).await.map_err(|e| e.0)?;
        app.serve_bot().await.map_err(|e| e.0)?;
        let me = app.dispatch("getMe", json!({})).await.map_err(|e| e.0)?["userId"].as_str().unwrap_or("").to_string();
        let timers = Arc::new(Timers::load(&app).await);
        Ok(Host { app: Arc::new(app), dir: dir.into(), me, timers })
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        let params = if params.is_null() { json!({}) } else { params };
        match method {
            // Un bot n'entre que dans un serveur, avec la ligne qu'un administrateur lui a faite.
            "join" => {
                let p = self.app.dispatch("previewInvite", json!({ "code": params["code"] })).await.map_err(|e| e.0)?;
                if p["server"].is_null() {
                    return Err("Cette ligne n'invite pas un bot dans un serveur.".into());
                }
                self.app.dispatch("joinServer", json!({ "code": params["code"], "wordsConfirmed": true })).await.map_err(|e| e.0)
            }
            // Les clés « declined: » sont au programme hôte (minuteries).
            "store" if params["key"].as_str().is_some_and(|k| k.starts_with("declined:")) => Err("Ce début de clé est réservé.".into()),
            "store" if params["key"] == "" && params.get("value").is_none() => {
                let v = self.app.dispatch("botStore", json!({ "key": "" })).await.map_err(|e| e.0)?;
                Ok(json!(list(&v).iter().filter(|k| !k.as_str().unwrap_or("").starts_with("declined:")).collect::<Vec<_>>()))
            }
            // Quelqu'un qui vient d'entrer : son serveur le connaît avant que ses clés n'arrivent. On les attend.
            "openDm" => {
                let user = params["userId"].as_str().unwrap_or("").to_string();
                for _ in 0..150 {
                    let e = self.app.engine().map_err(|e| e.0)?;
                    let coming = {
                        let st = e.st.lock().await;
                        !st.contacts.contains_key(&user) && st.spaces.values().any(|s| s.log.state().is_member(&user))
                    };
                    if !coming {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }
                self.app.dispatch("openDm", params).await.map_err(|e| e.0)
            }
            // Attend que le fichier soit arrivé : le programme n'a pas à le surveiller.
            "saveAttachment" => {
                let id = params["attachmentId"].as_str().unwrap_or("").to_string();
                let end = tokio::time::Instant::now() + std::time::Duration::from_secs(600);
                let mut asked = false;
                loop {
                    let e = self.app.engine().map_err(|e| e.0)?;
                    let (known, ready) = {
                        let st = e.st.lock().await;
                        (st.file(&id).is_some(), st.ready(&id).is_some())
                    };
                    if ready || !known {
                        return self.app.dispatch("saveAttachment", params).await.map_err(|e| e.0);
                    }
                    if !asked {
                        asked = true;
                        self.app.dispatch("downloadAttachment", json!({ "attachmentId": id })).await.map_err(|e| e.0)?;
                    }
                    if tokio::time::Instant::now() > end {
                        return Err("Ce fichier n'est pas arrivé en dix minutes : la personne qui l'a envoyé n'est plus joignable.".into());
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }
            }
            // Un seul message, parmi ceux que le bot a reçus.
            "getMessage" => {
                let id = params["messageId"].clone();
                let page = self.app.dispatch("getMessagesAround", json!({ "channelId": params["channelId"], "messageId": id, "limit": 1 })).await.map_err(|e| e.0)?;
                list(&page["messages"]).iter().find(|m| m["id"] == id).cloned().ok_or("Message introuvable, ou jamais reçu.".into())
            }
            // Avatar, icône, emoji ou autocollant (`image.id`, `avatar.id`), écrit dans un fichier.
            "saveImage" => {
                let (id, path) = (params["id"].as_str().unwrap_or("").to_string(), PathBuf::from(params["path"].as_str().unwrap_or("")));
                if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("Image inconnue.".into());
                }
                let app = self.app.clone();
                tokio::task::spawn_blocking(move || {
                    let b = app.read_blob(&format!("a/{id}"), None).map_err(|_| "Cette image n'est pas encore arrivée.".to_string())?;
                    std::fs::write(&path, b.data).map_err(|e| format!("{} : {e}", path.display()))
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "deleteMessages" => {
                let ids: Vec<&str> = list(&params["messageIds"]).iter().filter_map(Value::as_str).collect();
                if ids.is_empty() || ids.len() > 100 {
                    return Err("De 1 à 100 messages à la fois.".into());
                }
                for id in &ids {
                    self.app.dispatch("deleteMessage", json!({ "channelId": params["channelId"], "messageId": id })).await.map_err(|e| e.0)?;
                }
                Ok(json!(ids.len()))
            }
            "play" | "playVideo" => {
                let (chan, path) = (params["channelId"].as_str().unwrap_or("").to_string(), PathBuf::from(params["path"].as_str().unwrap_or("")));
                let volume = params["volume"].as_f64().unwrap_or(1.0);
                let (sound, video) = if method == "play" {
                    (audio::opus(&path, volume, &self.dir).await?, None)
                } else {
                    let (s, v) = audio::video(&path, volume, params["height"].as_u64().unwrap_or(720) as u32, &self.dir).await?;
                    (s, Some(v))
                };
                if !self.app.dispatch("getVoiceStates", json!({})).await.map_err(|e| e.0)?[&chan].as_array().is_some_and(|l| l.iter().any(|s| s["userId"] == self.me.as_str())) {
                    self.app.dispatch("joinVoice", json!({ "channelId": chan })).await.map_err(|e| e.0)?;
                }
                let e = self.app.engine().map_err(|e| e.0)?;
                match video {
                    None => e.play(&chan, &sound.path()).await,
                    Some(v) => e.play_video(&chan, &sound.path(), v).await,
                }
                .map_err(|e| e.0)
            }
            "setTimer" | "deleteTimer" | "listTimers" => self.timers.call(&self.app, method, params).await,
            _ => {
                let (_, core) = CALLS.iter().find(|(n, _)| *n == method).ok_or_else(|| format!("« {method} » n'existe pas. Voir la liste dans docs/BOTS.md."))?;
                self.app.dispatch(core, params).await.map_err(|e| e.0)
            }
        }
    }

    pub async fn servers(&self) -> Vec<Value> {
        self.app.dispatch("listServers", json!({})).await.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
    }

    /// Ce qui arrive au bot, sous des noms simples. Le premier est toujours `ready`.
    pub async fn events(&self) -> UnboundedReceiver<(&'static str, Value)> {
        let (tx, out) = unbounded_channel();
        let mut rx = self.app.subscribe();
        let me = self.app.dispatch("getMe", json!({})).await.unwrap_or_default();
        let servers = self.servers().await;
        let mut seen = Seen { me: me["userId"].as_str().unwrap_or("").into(), ..Default::default() };
        for s in &servers {
            seen.server(s.clone());
        }
        let _ = tx.send(("ready", json!({ "me": me, "servers": servers })));
        self.timers.clone().run(self.app.clone(), tx.clone());
        let app = self.app.clone();
        tokio::spawn(async move {
            loop {
                let ev = match rx.recv().await {
                    Ok(e) => e,
                    // Trop d'événements d'un coup : l'état des serveurs est relu, rien d'autre n'est perdu en silence.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        let _ = tx.send(("error", json!({ "message": format!("{n} événements perdus : le bot est trop lent.") })));
                        for s in app.dispatch("listServers", json!({})).await.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default() {
                            seen.server(s).into_iter().for_each(|e| drop(tx.send(e)));
                        }
                        continue;
                    }
                    Err(_) => return,
                };
                for mut e in seen.translate(ev) {
                    if e.0.starts_with("message") && e.1["authorId"].is_string() {
                        place(&app, &mut e.1).await;
                    }
                    if tx.send(e).is_err() {
                        return;
                    }
                }
            }
        });
        out
    }
}

/// Où ce message a été écrit, et par qui : le programme n'a pas à le retrouver.
async fn place(app: &App, m: &mut Value) {
    let Ok(e) = app.engine() else { return };
    let st = e.st.lock().await;
    let (chan, author) = (m["channelId"].as_str().unwrap_or(""), m["authorId"].as_str().unwrap_or(""));
    let at = st.locate(chan).filter(|(space, _)| space.starts_with('s'));
    let bot = st.is_bot(author);
    m["parentChannelId"] = json!(at.as_ref().filter(|(_, parent)| parent != chan).map(|a| &a.1));
    m["serverId"] = json!(at.map(|a| a.0));
    m["authorIsBot"] = json!(bot);
}

/// Dernier état connu, pour dire ce qui a changé plutôt que de tout renvoyer.
#[derive(Default)]
pub struct Seen {
    me: String,
    servers: BTreeMap<String, Value>,
    /// Réactions des messages récents : (emoji, personne).
    reactions: BTreeMap<String, BTreeSet<(String, String)>>,
    /// Sondages récents : (numéro de la réponse, personne).
    votes: BTreeMap<String, BTreeSet<(u64, String)>>,
    /// Salon vocal → personne → son état.
    voices: BTreeMap<String, BTreeMap<String, Value>>,
    users: BTreeMap<String, Value>,
    /// Messages récents : épinglé ou non.
    pins: BTreeMap<String, bool>,
}

type Out = Vec<(&'static str, Value)>;

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn reactions(m: &Value) -> BTreeSet<(String, String)> {
    list(&m["reactions"]).iter().flat_map(|r| list(&r["userIds"]).iter().map(|u| (r["emoji"].to_string(), u.as_str().unwrap_or("").to_string()))).collect()
}

fn votes(m: &Value) -> BTreeSet<(u64, String)> {
    list(&m["poll"]["options"]).iter().enumerate().flat_map(|(n, o)| list(&o["voterIds"]).iter().map(move |u| (n as u64, u.as_str().unwrap_or("").to_string()))).collect()
}

/// Ce qui, dans un salon, change à chaque message lu ou écrit.
const NOISE: &[&str] = &["unread", "mentionCount", "muted", "mutedUntil", "lastReadMessageId", "myPermissions"];

/// Salons ou rôles apparus, changés, disparus. `noise` : ce qui bouge à chaque message.
fn changes(old: &Value, new: &Value, server: &str, noise: &[&str], names: [&'static str; 3], key: &str) -> Out {
    let by_id = |v: &Value| {
        list(v)
            .iter()
            .map(|c| {
                let mut c = c.clone();
                noise.iter().for_each(|k| drop(c.as_object_mut().and_then(|o| o.remove(*k))));
                (c["id"].as_str().unwrap_or("").to_string(), c)
            })
            .collect::<BTreeMap<_, _>>()
    };
    let (a, b) = (by_id(old), by_id(new));
    let mut out = Vec::new();
    for (id, c) in &b {
        match a.get(id) {
            None => out.push((names[0], json!({ "serverId": server, key: c }))),
            Some(o) if o != c => out.push((names[1], json!({ "serverId": server, key: c, "before": o }))),
            _ => {}
        }
    }
    out.extend(a.iter().filter(|(id, _)| !b.contains_key(*id)).map(|(_, c)| (names[2], json!({ "serverId": server, key: c }))));
    out
}

impl Seen {
    fn translate(&mut self, ev: CoreEvent) -> Out {
        match ev {
            CoreEvent::BotInteraction { interaction } => vec![("interaction", interaction)],
            CoreEvent::MessageCreated { message } => {
                let m = json!(message);
                self.keep(&m);
                if message.author_id == self.me { Vec::new() } else { vec![("message", m)] }
            }
            CoreEvent::MessageUpdated { message } => {
                let m = json!(message);
                let mut out = self.reacted(&m);
                out.extend(self.voted(&m));
                if let Some(old) = self.pins.get(message.id.as_str()).filter(|p| **p != message.pinned) {
                    out.push((if *old { "messageUnpin" } else { "messagePin" }, json!({ "channelId": message.channel_id, "messageId": message.id })));
                }
                if message.edited_at.is_some() && message.author_id != self.me && out.is_empty() {
                    out.push(("messageUpdate", m.clone()));
                }
                self.keep(&m);
                out
            }
            CoreEvent::MessageDeleted { channel_id, message_id } => {
                self.reactions.remove(&message_id);
                vec![("messageDelete", json!({ "channelId": channel_id, "messageId": message_id }))]
            }
            CoreEvent::ServerUpdated { server } => self.server(json!(server)),
            CoreEvent::ServerRemoved { server_id } => {
                self.servers.remove(&server_id);
                vec![("serverLeave", json!({ "serverId": server_id }))]
            }
            CoreEvent::ThreadRemoved { thread_id, parent_channel_id } => vec![("threadDelete", json!({ "threadId": thread_id, "channelId": parent_channel_id }))],
            CoreEvent::ThreadUpdated { thread } => vec![("threadUpdate", json!(thread))],
            CoreEvent::TransferProgress { attachment_id, state, .. } if json!(state) == "available" => vec![("attachment", json!({ "attachmentId": attachment_id }))],
            CoreEvent::Typing { channel_id, user_id, until } if user_id != self.me => vec![("typing", json!({ "channelId": channel_id, "userId": user_id, "until": until }))],
            CoreEvent::VoiceUpdated { channel_id, states } => self.voice(channel_id, json!(states)),
            CoreEvent::BotAudioEnd { id, channel_id, finished } => vec![("audioEnd", json!({ "id": id, "channelId": channel_id, "finished": finished }))],
            CoreEvent::UserUpdated { user } => {
                let u = json!(user);
                let now = json!({ "userId": u["userId"], "displayName": u["displayName"], "status": u["status"], "avatar": u["avatar"]["id"] });
                let id = user.user_id.clone();
                match self.users.insert(id.clone(), now.clone()) {
                    old if old.as_ref() != Some(&now) && id != self.me => vec![("userUpdate", now)],
                    _ => Vec::new(),
                }
            }
            CoreEvent::Connection { state } => vec![("connection", json!({ "state": state }))],
            _ => Vec::new(),
        }
    }

    fn keep(&mut self, m: &Value) {
        if self.reactions.len() > 5_000 {
            self.reactions.pop_first();
        }
        if self.pins.len() > 5_000 {
            self.pins.pop_first();
        }
        self.pins.insert(m["id"].as_str().unwrap_or("").into(), m["pinned"] == true);
        self.reactions.insert(m["id"].as_str().unwrap_or("").into(), reactions(m));
    }

    fn reacted(&self, m: &Value) -> Out {
        let Some(old) = self.reactions.get(m["id"].as_str().unwrap_or("")) else { return Vec::new() };
        let new = reactions(m);
        let say = |(e, u): &(String, String)| json!({ "channelId": m["channelId"], "messageId": m["id"], "userId": u, "emoji": serde_json::from_str::<Value>(e).unwrap_or_default() });
        let added = new.difference(old).filter(|r| r.1 != self.me).map(|r| ("reactionAdd", say(r)));
        let gone = old.difference(&new).filter(|r| r.1 != self.me).map(|r| ("reactionRemove", say(r)));
        added.chain(gone).collect()
    }

    fn voted(&mut self, m: &Value) -> Out {
        if m["poll"].is_null() {
            return Vec::new();
        }
        if self.votes.len() > 1_000 {
            self.votes.pop_first();
        }
        let new = votes(m);
        let old = self.votes.insert(m["id"].as_str().unwrap_or("").into(), new.clone()).unwrap_or_default();
        let say = |(n, u): &(u64, String)| json!({ "channelId": m["channelId"], "messageId": m["id"], "userId": u, "choice": n, "label": m["poll"]["options"][*n as usize]["text"] });
        new.difference(&old).map(|v| ("pollVoteAdd", say(v))).chain(old.difference(&new).map(|v| ("pollVoteRemove", say(v)))).collect()
    }

    fn voice(&mut self, chan: String, states: Value) -> Out {
        let new: BTreeMap<String, Value> = list(&states).iter().map(|s| (s["userId"].as_str().unwrap_or("").to_string(), s.clone())).collect();
        let old = self.voices.insert(chan.clone(), new.clone()).unwrap_or_default();
        let mut out = Vec::new();
        for (u, s) in new.iter().filter(|(u, _)| **u != self.me) {
            match old.get(u) {
                None => out.push(("voiceJoin", json!({ "channelId": chan, "userId": u, "state": s }))),
                Some(o) if o != s => out.push(("voiceUpdate", json!({ "channelId": chan, "userId": u, "state": s, "before": o }))),
                _ => {}
            }
        }
        out.extend(old.keys().filter(|u| **u != self.me && !new.contains_key(*u)).map(|u| ("voiceLeave", json!({ "channelId": chan, "userId": u }))));
        out
    }

    fn server(&mut self, s: Value) -> Out {
        let id = s["id"].as_str().unwrap_or("").to_string();
        let old = self.servers.insert(id.clone(), s.clone());
        let Some(old) = old else { return vec![("serverJoin", s)] };
        let members = |v: &Value| list(&v["members"]).iter().map(|m| (m["userId"].as_str().unwrap_or("").to_string(), m.clone())).collect::<BTreeMap<_, _>>();
        let (a, b) = (members(&old), members(&s));
        let mut out = Vec::new();
        for (u, m) in &b {
            match a.get(u) {
                None => out.push(("memberJoin", json!({ "serverId": id, "member": m }))),
                Some(o) if o["roleIds"] != m["roleIds"] || o["nickname"] != m["nickname"] || o["timeoutUntil"] != m["timeoutUntil"] => out.push(("memberUpdate", json!({ "serverId": id, "member": m, "before": o }))),
                _ => {}
            }
        }
        out.extend(a.keys().filter(|u| !b.contains_key(*u)).map(|u| ("memberLeave", json!({ "serverId": id, "userId": u }))));
        out.extend(changes(&old["channels"], &s["channels"], &id, NOISE, ["channelCreate", "channelUpdate", "channelDelete"], "channel"));
        out.extend(changes(&old["events"], &s["events"], &id, &["goingIds"], ["eventCreate", "eventUpdate", "eventDelete"], "event"));
        let going = |v: &Value| list(&v["events"]).iter().flat_map(|e| list(&e["goingIds"]).iter().map(|u| (e["id"].to_string(), u.to_string()))).collect::<BTreeSet<_>>();
        let (g0, g1) = (going(&old), going(&s));
        let say = |(e, u): &(String, String)| json!({ "serverId": id, "eventId": e.trim_matches('"'), "userId": u.trim_matches('"') });
        out.extend(g1.difference(&g0).map(|x| ("eventJoin", say(x))));
        out.extend(g0.difference(&g1).filter(|x| list(&s["events"]).iter().any(|e| e["id"].to_string() == x.0)).map(|x| ("eventQuit", say(x))));
        out.extend(changes(&old["roles"], &s["roles"], &id, &[], ["roleCreate", "roleUpdate", "roleDelete"], "role"));
        // D'abord l'état entier, pour que le programme soit à jour quand il apprend le détail. Ce qui bouge à chaque
        // message n'en fait pas partie.
        let rest = |v: &Value| ["name", "description", "ownerId", "icon", "banner", "bots", "emojis", "stickers", "sounds", "categories"].map(|k| v[k].clone());
        if rest(&old) != rest(&s) || out.iter().any(|(n, _)| n.starts_with("channel") || n.starts_with("role") || n.starts_with("event")) {
            out.insert(0, ("serverUpdate", s));
        }
        out
    }
}
