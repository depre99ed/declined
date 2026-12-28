//! Réception des webhooks : même forme d'adresse et mêmes réponses que Discord, sur **127.0.0.1 seulement**.
//!
//! Tout ce qui arrive ici est hostile jusqu'à preuve du contraire : un autre programme du PC, ou une page web qui
//! ferait appeler cette adresse par le navigateur. Voir docs/WEBHOOKS-ET-BOTS.md §2.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use data_encoding::BASE64URL_NOPAD;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming as Body;
use hyper::header::{HeaderMap, HeaderValue, CONTENT_LENGTH, CONTENT_TYPE, HOST, ORIGIN, RETRY_AFTER};
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use declined_proto::extra::PostExtra;

use crate::channel_log::{MsgOpKind, MAX_ATTACHMENTS, MAX_CONTENT};
use crate::engine::files::Incoming;
use crate::engine::hooks::{HookPost, HookRefusal};
use crate::engine::Engine;
use crate::hook_formats;
use crate::model::Message;
use crate::rich::{self, Embed, EmbedAuthor, EmbedField, Rich};
use crate::server_state::HookState;

/// Corps JSON, et champ `payload_json`.
const MAX_JSON: usize = 256 << 10;
/// Ce qu'envoie un service comme GitHub : beaucoup de détails, dont on garde quelques lignes.
const MAX_SERVICE: usize = 4 << 20;
/// Un message entier, fichiers compris.
const MAX_BODY: u64 = 2 << 30;
const MAX_CONNECTIONS: usize = 16;
/// Messages qui portent des fichiers, en même temps.
const MAX_UPLOADS: usize = 3;
const HEAD_WAIT: Duration = Duration::from_secs(10);
/// Sans un octet pendant ce temps, on raccroche.
const STALL: Duration = Duration::from_secs(30);
const LINGER: Duration = Duration::from_secs(2);
const REQUEST: Duration = Duration::from_secs(15 * 60);
/// Débit d'un webhook (celui de Discord) : cinq messages, puis un toutes les 400 ms.
const BURST: f64 = 5.0;
const REFILL: f64 = 2.5;
/// Liens faux, tous appelants confondus.
const WRONG_BURST: f64 = 10.0;
const WRONG_REFILL: f64 = 1.0;

/// Comptes ouverts en ce moment ; vide quand l'appli est verrouillée.
pub type Engines = Arc<dyn Fn() -> Vec<Arc<Engine>> + Send + Sync>;

type Reply = Response<Full<Bytes>>;

struct Bucket {
    left: f64,
    at: Instant,
}

impl Bucket {
    fn new(full: f64) -> Bucket {
        Bucket { left: full, at: Instant::now() }
    }
    /// `None` : accordé. Sinon, l'attente.
    fn take(&mut self, full: f64, refill: f64) -> Option<Duration> {
        let now = Instant::now();
        self.left = (self.left + now.duration_since(self.at).as_secs_f64() * refill).min(full);
        self.at = now;
        if self.left >= 1.0 {
            self.left -= 1.0;
            return None;
        }
        Some(Duration::from_secs_f64((1.0 - self.left) / refill))
    }
}

struct Gate {
    port: u16,
    /// Noms publics d'une passerelle : un service en ligne l'appelle à travers un tunnel ou un serveur web.
    hosts: Vec<String>,
    engines: Engines,
    rates: Mutex<HashMap<String, Bucket>>,
    wrong: Mutex<Bucket>,
    uploads: Semaphore,
}

/// Refus, dans la forme que les outils faits pour Discord savent lire. Jamais de jeton dedans.
struct Refused(StatusCode, u32, String, Option<Duration>);

impl Refused {
    fn new(status: StatusCode, code: u32, why: impl Into<String>) -> Refused {
        Refused(status, code, why.into(), None)
    }
    fn unknown() -> Refused {
        Refused::new(StatusCode::NOT_FOUND, 10015, "Webhook inconnu.")
    }
    fn bad(why: impl Into<String>) -> Refused {
        Refused::new(StatusCode::BAD_REQUEST, 50035, why)
    }
    fn big() -> Refused {
        Refused::new(StatusCode::PAYLOAD_TOO_LARGE, 40005, "Trop lourd.")
    }
    fn slow(wait: Duration) -> Refused {
        Refused(StatusCode::TOO_MANY_REQUESTS, 0, "Trop de messages d'un coup.".into(), Some(wait))
    }
}

fn reply(status: StatusCode, body: Option<Value>) -> Reply {
    let mut r = Response::new(Full::new(body.map(|b| Bytes::from(b.to_string())).unwrap_or_default()));
    *r.status_mut() = status;
    r.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    r.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    r.headers_mut().insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    r
}

impl From<Refused> for Reply {
    fn from(Refused(status, code, why, wait): Refused) -> Reply {
        let mut body = json!({ "message": why, "code": code });
        if let Some(w) = wait {
            body["retry_after"] = json!((w.as_secs_f64() * 1000.0).ceil() / 1000.0);
            body["global"] = json!(false);
        }
        let mut r = reply(status, Some(body));
        if let Some(w) = wait {
            r.headers_mut().insert(RETRY_AFTER, HeaderValue::from(w.as_secs() + 1));
        }
        r
    }
}

/// Ouvre la réception. La tâche rendue la ferme quand on l'arrête.
pub async fn listen(port: u16, engines: Engines) -> std::io::Result<(u16, tokio::task::JoinHandle<()>)> {
    listen_as(port, Vec::new(), engines).await
}

/// Même réception, qui accepte aussi d'être appelée par ces noms. Elle n'écoute toujours que sur ce PC.
pub async fn listen_as(port: u16, hosts: Vec<String>, engines: Engines) -> std::io::Result<(u16, tokio::task::JoinHandle<()>)> {
    let l = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await?;
    let port = l.local_addr()?.port();
    let gate = Arc::new(Gate { port, hosts, engines, rates: Mutex::default(), wrong: Mutex::new(Bucket::new(WRONG_BURST)), uploads: Semaphore::new(MAX_UPLOADS) });
    let seats = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let task = tokio::spawn(async move {
        // Les connexions s'arrêtent avec la réception.
        let mut open = tokio::task::JoinSet::new();
        loop {
            while open.try_join_next().is_some() {}
            let Ok(seat) = seats.clone().acquire_owned().await else { return };
            let Ok((tcp, from)) = l.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            if !from.ip().is_loopback() {
                continue;
            }
            let gate = gate.clone();
            open.spawn(async move {
                let _seat = seat;
                let service = hyper::service::service_fn(move |r| {
                    let gate = gate.clone();
                    async move { Ok::<_, Infallible>(gate.answer(r).await) }
                });
                let conn = hyper::server::conn::http1::Builder::new()
                    .timer(hyper_util::rt::TokioTimer::new())
                    .header_read_timeout(HEAD_WAIT)
                    .max_buf_size(16 << 10)
                    .max_headers(48)
                    // Une demande par connexion : une place n'est jamais gardée pour rien.
                    .keep_alive(false)
                    .serve_connection(hyper_util::rt::TokioIo::new(tcp), service);
                let _ = tokio::time::timeout(REQUEST + HEAD_WAIT, conn).await;
            });
        }
    });
    Ok((port, task))
}

/// Ce que demande l'adresse : `/api[/vN]/webhooks/<id>/<jeton>[/messages/<message>]`.
struct Route {
    id: String,
    token: [u8; 32],
    message: Option<String>,
    /// `/github` ou `/slack` à la fin de l'adresse : ce que ces services savent écrire.
    form: Option<Form>,
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Github,
    Slack,
}

fn route(path: &str) -> Option<Route> {
    let mut p = path.strip_prefix("/api/")?.split('/').peekable();
    if p.peek().is_some_and(|v| v.len() <= 3 && v.starts_with('v') && v[1..].bytes().all(|b| b.is_ascii_digit())) {
        p.next();
    }
    if p.next()? != "webhooks" {
        return None;
    }
    let id = p.next()?.to_string();
    let token = BASE64URL_NOPAD.decode(p.next()?.as_bytes()).ok()?.try_into().ok()?;
    let (message, form) = match p.next() {
        None => (None, None),
        Some("messages") => (Some(p.next()?.to_string()), None),
        Some("github") => (None, Some(Form::Github)),
        Some("slack") => (None, Some(Form::Slack)),
        _ => return None,
    };
    p.next().is_none().then_some(Route { id, token, message, form })
}

pub fn address(port: u16, id: &str, token: &[u8; 32]) -> String {
    address_at(&format!("http://127.0.0.1:{port}"), id, token)
}

pub fn address_at(base: &str, id: &str, token: &[u8; 32]) -> String {
    format!("{base}/api/webhooks/{id}/{}", BASE64URL_NOPAD.encode(token))
}

/// Paramètre simple d'une adresse (`wait=true`, `thread_id=…`).
fn query<'a>(q: Option<&'a str>, key: &str) -> Option<&'a str> {
    q?.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v)
}

struct Payload {
    content: String,
    name: Option<String>,
    everyone: bool,
    rich: Option<String>,
}

impl Gate {
    async fn answer(&self, r: Request<Body>) -> Reply {
        match tokio::time::timeout(REQUEST, self.handle(r)).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => e.into(),
            Err(_) => Refused::new(StatusCode::REQUEST_TIMEOUT, 0, "Trop long.").into(),
        }
    }

    /// Une page web ne doit jamais pouvoir viser cette adresse, même avec le bon lien : un navigateur annonce
    /// toujours son origine sur un envoi, et un nom de domaine détourné vers 127.0.0.1 se voit dans `Host`.
    fn from_a_browser(&self, h: &HeaderMap) -> bool {
        let host = h.get(HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
        let local = host == format!("127.0.0.1:{}", self.port) || host == format!("localhost:{}", self.port) || self.hosts.iter().any(|h| h.eq_ignore_ascii_case(host));
        !local || h.contains_key(ORIGIN) || h.keys().any(|k| k.as_str().starts_with("sec-fetch-"))
    }

    async fn handle(&self, r: Request<Body>) -> Result<Reply, Refused> {
        if self.from_a_browser(r.headers()) {
            return Err(Refused::new(StatusCode::FORBIDDEN, 0, "Refusé."));
        }
        let Some(to) = route(r.uri().path()) else { return Err(self.wrong()) };
        let engines = (self.engines)();
        if engines.is_empty() {
            return Err(Refused::new(StatusCode::SERVICE_UNAVAILABLE, 0, "Declined est verrouillé."));
        }
        let mut found = None;
        for e in engines {
            let st = e.st.lock().await;
            if st.settings.ghost_mode {
                return Err(Refused::new(StatusCode::SERVICE_UNAVAILABLE, 0, "Réception fermée."));
            }
            match st.open_hook(&to.id, &to.token) {
                Ok((server, w)) => {
                    drop(st);
                    found = Some((e, server, w));
                    break;
                }
                Err(HookRefusal::Unknown) => {}
                Err(HookRefusal::NotAllowed) => return Err(Refused::new(StatusCode::FORBIDDEN, 50013, "La personne qui porte ce webhook ne peut plus écrire dans ce salon.")),
            }
        }
        let Some((e, server, hook)) = found else { return Err(self.wrong()) };
        if let Some(wait) = self.rate(&to.id) {
            return Err(Refused::slow(wait));
        }
        match (r.method().clone(), &to.message) {
            (Method::GET, None) => Ok(reply(StatusCode::OK, Some(json!({ "id": hook.id, "type": 1, "name": hook.name, "avatar": null, "channel_id": hook.channel, "guild_id": server, "application_id": null })))),
            (Method::POST, None) => self.post(&e, &to, r).await,
            (Method::GET, Some(m)) => {
                let (chan, _) = own_message(&e, &to, &hook, m).await?;
                let v = e.st.lock().await.view_message(&chan, m).ok_or_else(no_message)?;
                Ok(reply(StatusCode::OK, Some(shape(&v, &hook))))
            }
            (Method::PATCH, Some(m)) => {
                let p = payload(read_json(r).await?)?;
                if p.content.trim().is_empty() {
                    return Err(Refused::bad("Un message ne peut pas être vide."));
                }
                let (chan, expires) = own_message(&e, &to, &hook, m).await?;
                let mut st = e.st.lock().await;
                st.publish_with(&chan, MsgOpKind::Edit { msg: m.clone(), content: p.content, expires }, PostExtra { rich: Some(p.rich.unwrap_or("{}".into())), ..Default::default() }, |_, _| Ok(())).map_err(|x| Refused::bad(x.0))?;
                let v = st.view_message(&chan, m).ok_or_else(no_message)?;
                Ok(reply(StatusCode::OK, Some(shape(&v, &hook))))
            }
            (Method::DELETE, Some(m)) => {
                let (chan, _) = own_message(&e, &to, &hook, m).await?;
                e.st.lock().await.publish(&chan, MsgOpKind::Delete { msg: m.clone(), of: None }).map_err(|x| Refused::bad(x.0))?;
                Ok(reply(StatusCode::NO_CONTENT, None))
            }
            // Changer ou supprimer le webhook lui-même : dans l'appli seulement, pas avec le lien.
            _ => Err(Refused::new(StatusCode::METHOD_NOT_ALLOWED, 0, "Cette action se fait dans Declined.")),
        }
    }

    /// Lien faux : même réponse quelle que soit la raison, et de moins en moins vite.
    fn wrong(&self) -> Refused {
        match self.wrong.lock().unwrap().take(WRONG_BURST, WRONG_REFILL) {
            Some(w) => Refused::slow(w),
            None => Refused::unknown(),
        }
    }

    /// Seulement pour un lien juste : la liste ne grandit pas plus que le nombre de webhooks.
    fn rate(&self, id: &str) -> Option<Duration> {
        self.rates.lock().unwrap().entry(id.into()).or_insert_with(|| Bucket::new(BURST)).take(BURST, REFILL)
    }

    async fn post(&self, e: &Arc<Engine>, to: &Route, r: Request<Body>) -> Result<Reply, Refused> {
        let q = r.uri().query().map(str::to_string);
        let wait = query(q.as_deref(), "wait") == Some("true");
        let thread = query(q.as_deref(), "thread_id").filter(|t| !t.is_empty()).map(str::to_string);
        let kind = r.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let (p, files) = if let Some(form) = to.form {
            let event = r.headers().get("x-github-event").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
            let encoded = kind.starts_with("application/x-www-form-urlencoded");
            let v = read_body(r, MAX_SERVICE).await?;
            let v = parse(&if encoded { hook_formats::form_payload(&v).ok_or_else(|| Refused::bad("Champ « payload » absent."))? } else { v })?;
            let v = match form {
                Form::Github => hook_formats::github(&event, &v),
                Form::Slack => Some(hook_formats::slack(&v)),
            };
            // Rien à raconter (un « ping », un événement sans intérêt) : reçu, sans message.
            let Some(v) = v else { return Ok(reply(StatusCode::NO_CONTENT, None)) };
            (payload(v)?, Vec::new())
        } else if kind.starts_with("multipart/form-data") {
            let _turn = self.uploads.try_acquire().map_err(|_| Refused::slow(Duration::from_secs(2)))?;
            read_form(e, &kind, r).await?
        } else if kind.is_empty() || kind.starts_with("application/json") {
            (payload(read_json(r).await?)?, Vec::new())
        } else {
            return Err(Refused::bad("Envoie du JSON ou un formulaire multipart/form-data."));
        };
        if p.content.trim().is_empty() && files.is_empty() {
            return Err(Refused::new(StatusCode::BAD_REQUEST, 50006, "Un message ne peut pas être vide."));
        }
        if p.content.chars().count() > MAX_CONTENT {
            return Err(Refused::bad(format!("{MAX_CONTENT} caractères au maximum.")));
        }

        let (mut ids, mut attachments) = (Vec::new(), Vec::new());
        let sent = async {
            for (name, f) in files {
                let (id, mut rec, meta) = e.prepare_incoming(name, f).await?;
                ids.push(id.clone());
                let st = e.st.lock().await;
                let (_, w) = st.open_hook(&to.id, &to.token).map_err(|_| crate::engine::state::Fail::from("Webhook inconnu."))?;
                (rec.author, rec.chan) = (st.me.clone(), thread.clone().unwrap_or(w.channel));
                st.store.put_record("file", &id, &rec)?;
                attachments.push(meta);
            }
            e.st.lock().await.post_hook(&to.id, &to.token, HookPost { content: p.content, name: p.name, attachments, thread, everyone: p.everyone, rich: p.rich })
        }
        .await;
        match sent {
            Ok(m) => {
                if !wait {
                    return Ok(reply(StatusCode::NO_CONTENT, None));
                }
                let hook = e.st.lock().await.open_hook(&to.id, &to.token).map_err(|_| Refused::unknown())?.1;
                Ok(reply(StatusCode::OK, Some(shape(&m, &hook))))
            }
            Err(x) => {
                let mut st = e.st.lock().await;
                ids.iter().for_each(|i| st.forget_file(i));
                Err(Refused::bad(x.0))
            }
        }
    }
}

fn no_message() -> Refused {
    Refused::new(StatusCode::NOT_FOUND, 10008, "Message inconnu.")
}

/// Un message de CE webhook : le lien ne touche jamais à ce que la personne a écrit elle-même. Rend aussi son échéance.
async fn own_message(e: &Arc<Engine>, to: &Route, hook: &HookState, msg: &str) -> Result<(String, Option<i64>), Refused> {
    if !crate::ids::valid(msg, "m") {
        return Err(no_message());
    }
    let mut st = e.st.lock().await;
    let chan = hook.channel.clone();
    let m = st.log(&chan).get(msg).cloned().ok_or_else(no_message)?;
    if m.author != hook.owner || m.hook.as_ref().is_none_or(|h| h.id != to.id) {
        return Err(no_message());
    }
    Ok((chan, m.expires_at))
}

/// Réponse façon Discord. Aucune adresse de fichier : il n'en existe pas hors de l'appli.
fn shape(m: &Message, hook: &HookState) -> Value {
    json!({
        "id": m.id, "type": 0, "content": m.content, "channel_id": m.channel_id, "webhook_id": hook.id,
        "author": { "id": hook.id, "username": m.webhook.as_ref().map_or(&hook.name, |w| &w.name), "avatar": null, "bot": true },
        "attachments": m.attachments.iter().map(|a| json!({ "id": a.id, "filename": a.name, "size": a.size, "content_type": a.mime, "url": format!("declined:{}", a.id) })).collect::<Vec<_>>(),
        "embeds": [], "mentions": [], "pinned": m.pinned, "tts": false,
    })
}

fn announced(h: &HeaderMap) -> u64 {
    h.get(CONTENT_LENGTH).and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0)
}

/// Trop lourd. Raccrocher net ferait voir une coupure à l'expéditeur, qui n'a pas fini d'écrire, au lieu de la raison :
/// on jette la suite un court moment, sans rien garder.
async fn too_big(mut body: Body) -> Refused {
    let _ = tokio::time::timeout(LINGER, async { while let Some(Ok(_)) = body.frame().await {} }).await;
    Refused::big()
}

async fn read_json(r: Request<Body>) -> Result<Value, Refused> {
    parse(&read_body(r, MAX_JSON).await?)
}

async fn read_body(r: Request<Body>, max: usize) -> Result<Vec<u8>, Refused> {
    let size = announced(r.headers());
    let mut body = r.into_body();
    if size > max as u64 {
        return Err(too_big(body).await);
    }
    match tokio::time::timeout(STALL, Limited::new(&mut body, max).collect()).await {
        Err(_) => Err(Refused::new(StatusCode::REQUEST_TIMEOUT, 0, "Trop long.")),
        Ok(Ok(b)) => Ok(b.to_bytes().to_vec()),
        Ok(Err(e)) if e.is::<http_body_util::LengthLimitError>() => Err(too_big(body).await),
        Ok(Err(_)) => Err(Refused::bad("Envoi interrompu.")),
    }
}

fn parse(b: &[u8]) -> Result<Value, Refused> {
    serde_json::from_slice(b).map_err(|_| Refused::new(StatusCode::BAD_REQUEST, 50109, "Ce n'est pas du JSON valable."))
}

fn payload(v: Value) -> Result<Payload, Refused> {
    let v = v.as_object().ok_or_else(|| Refused::bad("Un objet JSON est attendu."))?;
    let text = |k: &str| v.get(k).and_then(Value::as_str);
    let mut content = text("content").unwrap_or("").to_string();
    let mut rich = Rich { embeds: v.get("embeds").and_then(Value::as_array).into_iter().flatten().take(rich::MAX_EMBEDS).filter_map(embed).collect(), ..Default::default() };
    if content.trim().is_empty() && !rich.is_empty() {
        content = rich.plain();
        rich.fallback = true;
    }
    let rich = rich.write().map_err(Refused::bad)?;
    // Comme Discord : sans `allowed_mentions`, tout le monde est permis ; avec, il faut le demander.
    let allowed = v.get("allowed_mentions").is_none_or(|a| a.get("parse").and_then(Value::as_array).is_some_and(|p| p.iter().any(|x| x == "everyone")));
    let everyone = allowed && (content.contains("@everyone") || content.contains("@here"));
    Ok(Payload { rich, name: text("username").map(str::to_string), content, everyone })
}

/// Un encart de Discord, dans notre forme. Ce qui n'est pas valable est laissé de côté, et une image désignée par une
/// adresse n'est jamais chargée.
fn embed(e: &Value) -> Option<Embed> {
    let text = |v: &Value, k: &str, max: usize| v.get(k).and_then(Value::as_str).map(|s| s.trim().chars().take(max).collect::<String>()).filter(|s| !s.is_empty() && crate::ids::clean_text(&s.replace(['\n', '\t'], " ")));
    let web = |v: &Value| text(v, "url", 512).filter(|u| rich::web_link(u));
    let joined = |k: &str| e.get(k).and_then(|m| text(m, "url", 300)).filter(|u| u.starts_with("attachment://"));
    let out = Embed {
        title: text(e, "title", 256),
        url: web(e),
        description: text(e, "description", 4096),
        color: e.get("color").and_then(Value::as_u64).filter(|c| *c > 0 && *c <= 0xff_ffff).map(|c| format!("#{c:06x}")),
        author: e.get("author").and_then(|a| Some(EmbedAuthor { name: text(a, "name", 256)?, url: web(a) })),
        fields: e.get("fields").and_then(Value::as_array).into_iter().flatten().take(25).filter_map(|f| Some(EmbedField { name: text(f, "name", 256)?, value: text(f, "value", 1024)?, inline: f.get("inline") == Some(&json!(true)) })).collect(),
        footer: e.get("footer").and_then(|f| text(f, "text", 2048)),
        image: joined("image"),
        thumbnail: joined("thumbnail"),
        timestamp: None,
    };
    Rich { embeds: vec![out.clone()], ..Default::default() }.check().ok().map(|_| out)
}

/// Nom d'un fichier annoncé par l'extérieur : jamais un chemin, jamais un caractère qui trompe l'œil.
fn file_name(n: Option<&str>) -> String {
    let n = n.unwrap_or("").rsplit(['/', '\\']).next().unwrap_or("");
    let n: String = n.chars().filter(|c| crate::ids::clean_text(&c.to_string()) && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|')).take(120).collect();
    let n = n.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).to_string();
    if n.is_empty() { "fichier".into() } else { n }
}

async fn read_form(e: &Arc<Engine>, kind: &str, r: Request<Body>) -> Result<(Payload, Vec<(String, Incoming)>), Refused> {
    let cut = || Refused::bad("Formulaire illisible ou interrompu.");
    let boundary = multer::parse_boundary(kind).map_err(|_| cut())?;
    if announced(r.headers()) > MAX_BODY {
        return Err(too_big(r.into_body()).await);
    }
    let limit = multer::SizeLimit::new().whole_stream(MAX_BODY);
    let mut form = multer::Multipart::with_constraints(r.into_body().into_data_stream(), boundary, multer::Constraints::new().size_limit(limit));
    let size = |x: multer::Error| match x {
        multer::Error::StreamSizeExceeded { .. } | multer::Error::FieldSizeExceeded { .. } => Refused::big(),
        _ => Refused::bad("Formulaire illisible ou interrompu."),
    };
    let late = |_| Refused::new(StatusCode::REQUEST_TIMEOUT, 0, "Trop long.");
    let (mut p, mut files, mut parts) = (None, Vec::new(), 0);
    let mut simple = serde_json::Map::new();
    while let Some(mut f) = tokio::time::timeout(STALL, form.next_field()).await.map_err(late)?.map_err(size)? {
        parts += 1;
        if parts > MAX_ATTACHMENTS + 8 {
            return Err(Refused::bad("Trop de parties dans ce formulaire."));
        }
        let name = f.name().unwrap_or("").to_string();
        if f.file_name().is_some() || name == "file" || name.starts_with("files[") {
            if files.len() == MAX_ATTACHMENTS {
                return Err(Refused::bad("Dix fichiers au maximum par message."));
            }
            let title = file_name(f.file_name());
            let mut to = Incoming::new(&e.dir).map_err(|x| Refused::new(StatusCode::INSUFFICIENT_STORAGE, 0, x.0))?;
            while let Some(b) = tokio::time::timeout(STALL, f.chunk()).await.map_err(late)?.map_err(size)? {
                to.write(&b).map_err(|_| Refused::new(StatusCode::INSUFFICIENT_STORAGE, 0, "Plus de place sur le disque."))?;
            }
            to.finish().map_err(|_| Refused::new(StatusCode::INSUFFICIENT_STORAGE, 0, "Plus de place sur le disque."))?;
            if to.size() == 0 {
                return Err(Refused::bad("Fichier vide."));
            }
            files.push((title, to));
            continue;
        }
        let mut b = Vec::new();
        while let Some(c) = tokio::time::timeout(STALL, f.chunk()).await.map_err(late)?.map_err(size)? {
            if b.len() + c.len() > MAX_JSON {
                return Err(Refused::big());
            }
            b.extend_from_slice(&c);
        }
        match name.as_str() {
            "payload_json" => p = Some(payload(parse(&b)?)?),
            "content" | "username" => {
                simple.insert(name, String::from_utf8(b).map_err(|_| cut())?.into());
            }
            _ => {}
        }
    }
    Ok((match p { Some(p) => p, None => payload(Value::Object(simple))? }, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_address_opens_a_route() {
        let t = BASE64URL_NOPAD.encode(&[7; 32]);
        for p in [format!("/api/webhooks/w1/{t}"), format!("/api/v10/webhooks/w1/{t}"), format!("/api/webhooks/w1/{t}/messages/m1")] {
            let r = route(&p).unwrap_or_else(|| panic!("{p}"));
            assert_eq!((r.id.as_str(), r.token), ("w1", [7; 32]));
        }
        for p in ["/", "/api/webhooks", "/api/webhooks/w1", "/api/webhooks/w1/abc", &format!("/api/webhooks/w1/{t}/x"), &format!("/api/webhooks/w1/{t}/messages"), &format!("/api/webhooks/w1/{t}/messages/m/x"), &format!("/api/webhooks/w1/{t}A"), &format!("//api/webhooks/w1/{t}")] {
            assert!(route(p).is_none(), "{p}");
        }
        assert_eq!(address(5, "w1", &[7; 32]), format!("http://127.0.0.1:5/api/webhooks/w1/{t}"));
    }

    #[test]
    fn a_hostile_file_name_is_only_a_name() {
        for (raw, clean) in [("clip.mp4", "clip.mp4"), ("..\\..\\Startup\\x.bat", "x.bat"), ("/etc/passwd", "passwd"), ("C:evil.txt", "Cevil.txt"), ("..", "fichier"), ("", "fichier"), ("a\u{202e}4pm.exe", "a4pm.exe"), ("x.lnk. ", "x.lnk"), (".caché", "caché")] {
            assert_eq!(file_name(Some(raw)), clean, "{raw:?}");
        }
        assert_eq!(file_name(Some(&"x".repeat(5000))).len(), 120);
    }

    #[test]
    fn embeds_are_kept_and_never_a_script_link() {
        let p = payload(json!({ "embeds": [{ "title": "T", "url": "https://x.fr/a", "color": 0x112233, "description": "D", "image": { "url": "https://pisteur/x.png" }, "fields": [{ "name": "N", "value": "V" }] }, { "title": "M", "url": "javascript:alert(1)" }, { "image": { "url": "https://pisteur/x.png" } }] })).ok().unwrap();
        let r = Rich::read(&p.rich.unwrap()).unwrap();
        assert_eq!((r.embeds.len(), r.fallback), (2, true));
        assert_eq!((r.embeds[0].color.as_deref(), r.embeds[0].image.as_ref(), r.embeds[1].url.as_ref()), (Some("#112233"), None, None));
        assert_eq!(p.content, "**T**\nD\n**N** V\n**M**", "ce que lisent les versions plus anciennes");
        assert_eq!(payload(json!({ "content": "a" })).ok().unwrap().rich, None);
        let everyone = |v: Value| payload(v).ok().unwrap().everyone;
        assert!(everyone(json!({ "content": "@everyone" })));
        assert!(!everyone(json!({ "content": "@everyone", "allowed_mentions": { "parse": [] } })));
        assert!(everyone(json!({ "content": "@everyone", "allowed_mentions": { "parse": ["everyone"] } })));
        assert!(!everyone(json!({ "content": "rien" })));
    }
}
