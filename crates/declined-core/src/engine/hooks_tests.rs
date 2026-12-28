//! Webhooks de bout en bout : une requête HTTP écrite à la main d'un côté, le message chez l'ami de l'autre.

use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::tests::{until, Pc};

struct Bench {
    a: Pc,
    b: Pc,
    server: String,
    chan: String,
    hook: String,
    /// Adresse complète, et `127.0.0.1:port`.
    path: String,
    host: String,
}

fn split(url: &str) -> (String, String) {
    let rest = url.strip_prefix("http://").unwrap();
    let i = rest.find('/').unwrap();
    (rest[..i].into(), rest[i..].into())
}

async fn bench() -> Bench {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("updateSettings", json!({ "patch": { "webhookPort": 0 } })).await;
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let server = s["id"].as_str().unwrap().to_string();
    super::tests::join(&a, &b, &server).await;
    let chan = super::tests::text_channel(&s, "text");
    let made = a.call("createWebhook", json!({ "serverId": server, "channelId": chan, "name": "Clips" })).await;
    let hook = made["id"].as_str().unwrap().to_string();
    let url = a.call("webhookAddress", json!({ "serverId": server, "webhookId": hook })).await;
    let (host, path) = split(url.as_str().unwrap());
    Bench { a, b, server, chan, hook, path, host }
}

/// Envoie ces octets tels quels ; rend (code, corps).
async fn raw(host: &str, bytes: &[u8]) -> (u16, Value) {
    let mut t = TcpStream::connect(host).await.unwrap();
    let _ = t.write_all(bytes).await; // refusé avant la fin : la réponse est déjà là
    let mut out = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(20), t.read_to_end(&mut out)).await.expect("réponse");
    let text = String::from_utf8_lossy(&out);
    let code = text.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    (code, text.split_once("\r\n\r\n").and_then(|(_, b)| serde_json::from_str(b).ok()).unwrap_or(Value::Null))
}

impl Bench {
    async fn ask(&self, method: &str, more: &str, head: &str, body: &[u8]) -> (u16, Value) {
        let h = format!("{method} {}{more} HTTP/1.1\r\nHost: {}\r\n{head}Content-Length: {}\r\n\r\n", self.path, self.host, body.len());
        raw(&self.host, &[h.as_bytes(), body].concat()).await
    }
    async fn json(&self, v: Value) -> (u16, Value) {
        self.ask("POST", "?wait=true", "Content-Type: application/json\r\n", v.to_string().as_bytes()).await
    }
}

/// Exactement ce que Rewind envoie (docs/WEBHOOKS-ET-BOTS.md §6).
fn rewind(content: &str, file: &str, mime: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    let b = "----rewind1766923200000";
    let mut out = format!("--{b}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{}\r\n--{b}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"{file}\"\r\nContent-Type: {mime}\r\n\r\n", json!({ "content": content, "username": "Rewind" })).into_bytes();
    out.extend_from_slice(bytes);
    out.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
    (format!("Content-Type: multipart/form-data; boundary={b}\r\n"), out)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clip_from_rewind_reaches_a_friend() {
    let t = bench().await;
    // Trois blocs et des poussières : le découpage chiffré est mis à l'épreuve.
    let mut clip = b"\0\0\0\x18ftypisom\0\0\x02\0isommp41".to_vec();
    clip.extend((0..3_300_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
    let (head, body) = rewind("Quel clip", "clip.mp4", "video/mp4", &clip);
    let (code, r) = t.ask("POST", "?wait=true", &head, &body).await;
    assert_eq!(code, 200, "{r}");
    assert!(r["attachments"][0]["url"].is_string() && r["id"].is_string());

    until("le clip chez l'ami", || async { t.b.messages(&t.chan).await.iter().any(|m| m["attachments"][0]["state"] == "available") }).await;
    let m = t.b.messages(&t.chan).await.pop().unwrap();
    assert_eq!((m["content"].as_str(), m["webhook"]["name"].as_str(), m["authorId"].as_str()), (Some("Quel clip"), Some("Rewind"), Some(t.a.id.as_str())));
    assert_eq!((m["attachments"][0]["name"].as_str(), m["attachments"][0]["mime"].as_str(), m["attachments"][0]["size"].as_u64()), (Some("clip.mp4"), Some("video/mp4"), Some(clip.len() as u64)));
    // Rien ne reste de l'arrivée sur le disque, et le clair n'y est nulle part.
    let needle = &clip[1_000_000..1_000_064];
    for f in walk(t.a.dir.path()) {
        assert!(!f.file_name().unwrap().to_string_lossy().starts_with(super::files::INCOMING), "{f:?}");
        let b = std::fs::read(&f).unwrap_or_default();
        assert!(!b.windows(needle.len()).any(|w| w == needle), "en clair dans {f:?}");
    }
}

fn walk(d: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(d).into_iter().flatten().flatten().flat_map(|e| if e.path().is_dir() { walk(&e.path()) } else { vec![e.path()] }).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn texts_edits_and_deletes_like_discord() {
    let t = bench().await;
    let (code, r) = t.json(json!({ "content": "salut", "embeds": [{ "title": "Build", "description": "ok" }] })).await;
    assert_eq!((code, r["content"].as_str()), (200, Some("salut")));
    let id = r["id"].as_str().unwrap().to_string();
    until("reçu", || async { t.b.messages(&t.chan).await.iter().any(|m| m["id"] == id.as_str() && m["webhook"]["name"] == "Clips" && m["rich"]["embeds"][0]["title"] == "Build") }).await;
    // Sans `wait`, comme Discord : rien en retour.
    assert_eq!(t.ask("POST", "", "Content-Type: application/json\r\n", b"{\"content\":\"b\"}").await, (204, Value::Null));

    let at = format!("/messages/{id}");
    assert_eq!(t.ask("PATCH", &at, "Content-Type: application/json\r\n", b"{\"content\":\"mieux\"}").await.0, 200);
    until("modifié", || async { t.b.texts(&t.chan).await.contains(&"mieux".to_string()) }).await;
    // Le lien ne touche pas à ce que la personne a écrit elle-même.
    let own = t.a.say(&t.chan, "de moi").await;
    tokio::time::sleep(Duration::from_secs(2)).await; // laisse le débit se refaire
    for m in ["PATCH", "DELETE", "GET"] {
        assert_eq!(t.ask(m, &format!("/messages/{own}"), "Content-Type: application/json\r\n", b"{\"content\":\"x\"}").await.0, 404, "{m}");
    }
    tokio::time::sleep(Duration::from_secs(1)).await; // laisse le débit se refaire
    assert_eq!(t.ask("DELETE", &at, "", b"").await.0, 204);
    until("supprimé", || async { !t.b.texts(&t.chan).await.contains(&"mieux".to_string()) }).await;
    // Pas de suppression du webhook par le lien.
    assert_eq!(t.ask("DELETE", "", "", b"").await.0, 405);
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_browsers_and_monsters_are_refused() {
    let t = bench().await;
    let ok = b"{\"content\":\"pirate\"}";
    // Une page web, avec le bon lien.
    for h in ["Origin: https://mechant.fr\r\n", "Origin: null\r\n", "Sec-Fetch-Site: cross-site\r\n"] {
        assert_eq!(t.ask("POST", "", &format!("Content-Type: application/json\r\n{h}"), ok).await.0, 403, "{h}");
    }
    // Un nom de domaine détourné vers 127.0.0.1.
    let port = t.host.split(':').nth(1).unwrap();
    for host in [format!("mechant.fr:{port}"), "127.0.0.1".into(), String::new()] {
        let h = format!("POST {} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n", t.path, ok.len());
        assert_eq!(raw(&t.host, &[h.as_bytes(), ok].concat()).await.0, 403, "{host}");
    }
    // Longueur annoncée énorme : refusé sans lire. JSON trop gros, cassé, ou pas un objet.
    let h = format!("POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: 99999999999\r\n\r\n", t.path, t.host);
    assert_eq!(raw(&t.host, h.as_bytes()).await.0, 413, "longueur annoncée");
    assert_eq!(t.json(json!("x".repeat(400_000))).await.0, 413, "JSON trop gros");
    assert_eq!(t.ask("POST", "", "Content-Type: application/json\r\n", b"{\"content\":").await.0, 400);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(t.json(json!([1])).await.0, 400);
    assert_eq!(t.json(json!({ "content": "x".repeat(4001) })).await.0, 400);
    assert_eq!(t.json(json!({ "content": "   " })).await.0, 400);
    // En-têtes géants.
    let h = format!("POST {} HTTP/1.1\r\nHost: {}\r\nX: {}\r\n\r\n", t.path, t.host, "a".repeat(40_000));
    assert!(matches!(raw(&t.host, h.as_bytes()).await.0, 0 | 400 | 431));
    // Un formulaire coupé au milieu d'un fichier ne poste rien et ne laisse rien.
    let (head, body) = rewind("coupé", "x.mp4", "video/mp4", &[1; 2_000_000]);
    let h = format!("POST {} HTTP/1.1\r\nHost: {}\r\n{head}Content-Length: {}\r\n\r\n", t.path, t.host, body.len());
    let mut s = TcpStream::connect(&t.host).await.unwrap();
    s.write_all(&[h.as_bytes(), &body[..1_500_000]].concat()).await.unwrap();
    drop(s);
    until("arrivée effacée", || async { !walk(t.a.dir.path()).iter().any(|f| f.file_name().unwrap().to_string_lossy().starts_with(super::files::INCOMING)) }).await;

    // Un faux lien : même réponse que l'identifiant ou le jeton soit faux, puis de moins en moins vite.
    let fake = |p: &str| format!("GET {p} HTTP/1.1\r\nHost: {}\r\n\r\n", t.host);
    let (good, token) = t.path.rsplit_once('/').unwrap();
    let other = if token.starts_with('A') { "B" } else { "A" };
    let bad_token = format!("{good}/{other}{}", &token[1..]);
    let bad_id = t.path.replace(&t.hook, &format!("w{}", "0".repeat(32)));
    let (x, y) = (raw(&t.host, fake(&bad_token).as_bytes()).await, raw(&t.host, fake(&bad_id).as_bytes()).await);
    assert_eq!((x.0, &x), (404, &y));
    let mut slowed = false;
    for _ in 0..20 {
        slowed |= raw(&t.host, fake(&bad_token).as_bytes()).await.0 == 429;
    }
    assert!(slowed, "une rafale de faux liens est freinée");
    assert!(!t.a.texts(&t.chan).await.iter().any(|m| m == "pirate" || m == "coupé"));

    // Et le débit d'un vrai lien.
    let mut codes = Vec::new();
    for i in 0..9 {
        codes.push(t.json(json!({ "content": format!("n{i}") })).await);
    }
    let slow = codes.iter().find(|(c, _)| *c == 429).expect("limite");
    assert!(slow.1["retry_after"].as_f64().unwrap() > 0.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_webhook_stops_when_it_should() {
    let t = bench().await;
    assert_eq!(t.json(json!({ "content": "avant" })).await.0, 200);
    // Bob n'est pas administrateur : il ne voit ni la liste ni le lien, et ne peut rien créer.
    let seen = t.b.call("listServers", json!({})).await;
    assert_eq!(seen[0]["webhooks"], json!([]));
    assert!(t.b.try_call("createWebhook", json!({ "serverId": t.server, "channelId": t.chan, "name": "Pirate" })).await.is_err());
    assert!(t.b.try_call("webhookAddress", json!({ "serverId": t.server, "webhookId": t.hook })).await.is_err());

    // Nouveau lien : l'ancien ne marche plus.
    let new = t.a.call("renewWebhookAddress", json!({ "serverId": t.server, "webhookId": t.hook })).await;
    assert_eq!(t.json(json!({ "content": "ancien lien" })).await.0, 404);
    let (host, path) = split(new.as_str().unwrap());
    let t = Bench { host, path, ..t };
    assert_eq!(t.json(json!({ "content": "nouveau lien" })).await.0, 200);
    // `@everyone` ne prévient personne si le webhook n'est pas réglé pour.
    assert_eq!(t.json(json!({ "content": "@everyone" })).await.0, 200);
    until("reçu", || async { t.b.messages(&t.chan).await.iter().any(|m| m["content"] == "@everyone" && m["mentionEveryone"] == false) }).await;

    // Mode fantôme, puis verrouillage : plus rien n'entre.
    t.a.call("setGhostMode", json!({ "on": true })).await;
    assert!(TcpStream::connect(&t.host).await.is_err(), "le port est fermé");
    t.a.call("setGhostMode", json!({ "on": false })).await;
    let url = t.a.call("webhookAddress", json!({ "serverId": t.server, "webhookId": t.hook })).await;
    let (host, path) = split(url.as_str().unwrap());
    let t = Bench { host, path, ..t };
    assert_eq!(t.json(json!({ "content": "de retour" })).await.0, 200);
    t.a.call("deleteWebhook", json!({ "serverId": t.server, "webhookId": t.hook })).await;
    assert_eq!(t.json(json!({ "content": "trop tard" })).await.0, 404);
    t.a.call("lock", json!({})).await;
    assert_eq!(t.json(json!({ "content": "verrouillé" })).await.0, 503);
}

/// Une petite image, prête à être choisie comme photo.
fn picture(dir: &std::path::Path, red: u8) -> String {
    let p = dir.join(format!("photo{red}.png"));
    image::RgbImage::from_pixel(64, 64, image::Rgb([red, 40, 90])).save(&p).unwrap();
    p.to_string_lossy().into_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_webhook_in_a_private_conversation() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("updateSettings", json!({ "patch": { "webhookPort": 0 } })).await;
    let dm = super::tests::befriend(&a, &b).await;
    let photo = picture(a.dir.path(), 200);
    let hook = a.call("createWebhook", json!({ "dmId": dm, "name": "Clips", "avatarPath": photo })).await["id"].as_str().unwrap().to_string();
    let url = a.call("webhookAddress", json!({ "dmId": dm, "webhookId": hook })).await;
    let (host, path) = split(url.as_str().unwrap());
    let t = Bench { a, b, server: String::new(), chan: dm.clone(), hook: hook.clone(), path, host };

    // Le clip, tel que Rewind l'envoie, et la photo que l'ami n'avait jamais vue.
    let (head, body) = rewind("Regarde", "clip.mp4", "video/mp4", &[b"\0\0\0\x18ftypisom\0\0\x02\0isommp41".as_slice(), &[9; 5000]].concat());
    assert_eq!(t.ask("POST", "?wait=true", &head, &body).await.0, 200);
    until("clip et photo", || async { t.b.messages(&dm).await.iter().any(|m| m["attachments"][0]["state"] == "available" && m["webhook"]["avatar"]["url"].is_string()) }).await;
    let m = t.b.messages(&dm).await.pop().unwrap();
    assert_eq!((m["webhook"]["name"].as_str(), m["authorId"].as_str(), m["content"].as_str()), (Some("Rewind"), Some(t.a.id.as_str()), Some("Regarde")));

    // Bob ne voit pas mes webhooks, et rien ne le laisse en obtenir l'adresse.
    assert_eq!(t.b.call("listWebhooks", json!({ "dmId": dm })).await, json!([]));
    assert!(t.b.try_call("webhookAddress", json!({ "dmId": dm, "webhookId": hook })).await.is_err());
    assert_eq!(t.a.call("listWebhooks", json!({ "dmId": dm })).await[0]["name"], "Clips");

    // Réglé sans toucher à la photo, puis supprimé.
    t.a.call("updateWebhook", json!({ "dmId": dm, "webhookId": hook, "name": "Clips CS2" })).await;
    let w = t.a.call("listWebhooks", json!({ "dmId": dm })).await;
    assert!(w[0]["name"] == "Clips CS2" && w[0]["avatar"].is_object());
    assert_eq!(t.json(json!({ "content": "sans nom" })).await.0, 200);
    until("nom du webhook", || async { t.b.messages(&dm).await.iter().any(|m| m["webhook"]["name"] == "Clips CS2") }).await;
    // Dix au plus.
    for i in 0..9 {
        t.a.call("createWebhook", json!({ "dmId": dm, "name": format!("n{i}") })).await;
    }
    assert!(t.a.try_call("createWebhook", json!({ "dmId": dm, "name": "de trop" })).await.is_err());

    // Personne bloquée : le lien ne contourne rien.
    t.a.call("blockUser", json!({ "userId": t.b.id })).await;
    assert_eq!(t.json(json!({ "content": "bloqué" })).await.0, 403);
    t.a.call("unblockUser", json!({ "userId": t.b.id })).await;
    t.a.call("deleteWebhook", json!({ "dmId": dm, "webhookId": hook })).await;
    assert_eq!(t.json(json!({ "content": "supprimé" })).await.0, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn changing_faces_do_not_fill_the_disk() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("updateSettings", json!({ "patch": { "webhookPort": 0 } })).await;
    let dm = super::tests::befriend(&a, &b).await;
    let hook = a.call("createWebhook", json!({ "dmId": dm, "name": "Clips" })).await["id"].clone();
    let url = a.call("webhookAddress", json!({ "dmId": dm, "webhookId": hook })).await;
    let (host, path) = split(url.as_str().unwrap());
    let t = Bench { a, b, server: String::new(), chan: dm.clone(), hook: String::new(), path, host };
    for i in 0..12 {
        let photo = picture(t.a.dir.path(), 10 + i * 20);
        t.a.call("updateWebhook", json!({ "dmId": dm, "webhookId": hook, "name": "Clips", "avatarPath": photo })).await;
        assert_eq!(t.json(json!({ "content": format!("photo {i}") })).await.0, 200);
        until("photo reçue", || async { t.b.messages(&dm).await.iter().any(|m| m["content"] == format!("photo {i}") && m["webhook"]["avatar"].is_object()) }).await;
        tokio::time::sleep(Duration::from_millis(420)).await;
    }
    let kept = t.b.messages(&dm).await.iter().filter(|m| m["webhook"]["avatar"].is_object()).count();
    assert_eq!(kept, 8, "les plus anciennes photos s'en vont");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_webhook_in_a_group_stops_when_i_leave() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("updateSettings", json!({ "patch": { "webhookPort": 0 } })).await;
    super::tests::befriend(&a, &b).await;
    let g = a.call("createGroupDm", json!({ "userIds": [b.id], "name": "Équipe" })).await["id"].as_str().unwrap().to_string();
    until("groupe reçu", || async { b.call("listDms", json!({})).await.as_array().unwrap().iter().any(|d| d["id"] == g.as_str()) }).await;
    let hook = a.call("createWebhook", json!({ "dmId": g, "name": "Clips" })).await["id"].clone();
    let url = a.call("webhookAddress", json!({ "dmId": g, "webhookId": hook })).await;
    let (host, path) = split(url.as_str().unwrap());
    let t = Bench { a, b, server: String::new(), chan: g.clone(), hook: String::new(), path, host };
    assert_eq!(t.json(json!({ "content": "au groupe" })).await.0, 200);
    until("reçu", || async { t.b.messages(&g).await.iter().any(|m| m["content"] == "au groupe" && m["webhook"]["name"] == "Clips") }).await;
    t.a.call("leaveGroupDm", json!({ "dmId": g })).await;
    let code = t.json(json!({ "content": "après mon départ" })).await.0;
    assert!(matches!(code, 403 | 404), "{code}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friends_video_comes_alone_but_not_another_big_file() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = super::tests::befriend(&a, &b).await;
    let mut names = Vec::new();
    for n in ["clip.mp4", "jeu.bin"] {
        let p = a.dir.path().join(n);
        let mut body = if n.ends_with("mp4") { b"\0\0\0\x18ftypisom\0\0\x02\0isommp41".to_vec() } else { b"rien".to_vec() };
        body.resize(27 << 20, 7);
        std::fs::write(&p, body).unwrap();
        names.push(p.to_string_lossy().into_owned());
    }
    a.call("sendMessage", json!({ "channelId": dm, "content": "", "filePaths": names })).await;
    until("la vidéo arrive toute seule", || async { b.messages(&dm).await.iter().any(|m| m["attachments"][0]["state"] == "available") }).await;
    let m = b.messages(&dm).await.pop().unwrap();
    assert_eq!((m["attachments"][1]["state"].as_str(), m["attachments"][1]["held"].as_bool()), (Some("waiting_peer"), Some(true)));
}

/// Une passerelle (un bot allumé ailleurs) porte le webhook : le PC d'Alice peut être éteint, et un service en ligne
/// peut l'appeler par son nom public.
#[tokio::test(flavor = "multi_thread")]
async fn a_gateway_carries_webhooks_for_the_server() {
    let (a, b, gate) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("passerelle").await);
    gate.app.serve_bot().await.unwrap();
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let (server, chan) = (s["id"].as_str().unwrap().to_string(), super::tests::text_channel(&s, "text"));
    super::tests::join(&a, &b, &server).await;
    let inv = a.call("createBotInvite", json!({ "serverId": server, "permissions": ["SEND_MESSAGES", "ATTACH_FILES"] })).await;
    gate.call("joinServer", json!({ "code": inv["code"], "wordsConfirmed": true })).await;
    until("tous se connaissent", || async { a.call("listServers", json!({})).await[0]["bots"].as_array().unwrap().len() == 1 && a.user(&gate.id).await["status"] == "online" && b.user(&gate.id).await["status"] == "online" }).await;
    // Un membre ordinaire n'est pas une passerelle.
    assert!(a.try_call("createWebhook", json!({ "serverId": server, "channelId": chan, "name": "GitHub", "carrierId": b.id })).await.is_err());
    let made = a.call("createWebhook", json!({ "serverId": server, "channelId": chan, "name": "GitHub", "carrierId": gate.id })).await;
    let hook = made["id"].as_str().unwrap().to_string();
    until("déclaré partout", || async { let v = b.app.engine().unwrap(); let st = v.st.lock().await; st.spaces[&server].log.state().hooks.contains_key(&hook) }).await;
    until("connu de la passerelle", || async { gate.app.engine().unwrap().st.lock().await.spaces[&server].log.state().hooks.contains_key(&hook) }).await;
    assert!(a.try_call("webhookAddress", json!({ "serverId": server, "webhookId": hook })).await.is_err(), "Alice ne connaît pas ce lien");

    let e = gate.app.engine().unwrap();
    let engines: crate::hook_http::Engines = { let e = e.clone(); std::sync::Arc::new(move || vec![e.clone()]) };
    let (port, _task) = crate::hook_http::listen_as(0, vec!["hooks.exemple.fr".into()], engines).await.unwrap();
    let ask = |who: &Pc, renew: bool| {
        let (app, data) = (who.app.clone(), json!({ "channelId": chan, "botId": gate.id, "data": { "kind": "webhook", "webhookId": hook, "renew": renew } }));
        async move { app.dispatch("askBot", data).await.unwrap() }
    };
    let answer = |who: &Pc, id: &Value| who.seen(|e| e["type"] == "bot.answer" && e["interactionId"] == *id).pop().map(|e| e["answer"].clone());
    // Tant qu'elle n'est pas ouverte, puis pour qui ne gère pas le serveur : refusé.
    let i = ask(&a, false).await;
    until("refus", || async { answer(&a, &i).is_some_and(|x| x["type"] == "error") }).await;
    e.st.lock().await.bots.gateway = Some("https://hooks.exemple.fr".into());
    let i = ask(&b, false).await;
    until("refus à Bob", || async { answer(&b, &i).is_some_and(|x| x["type"] == "error") }).await;
    let i = ask(&a, false).await;
    until("adresse", || async { answer(&a, &i).is_some_and(|x| x["type"] == "address") }).await;
    let url = answer(&a, &i).unwrap()["url"].as_str().unwrap().to_string();
    let path = url.strip_prefix("https://hooks.exemple.fr").unwrap().to_string();
    let i = ask(&a, false).await;
    until("la même", || async { answer(&a, &i).is_some_and(|x| x["url"] == url.as_str()) }).await;

    let local = format!("127.0.0.1:{port}");
    let send = |host: &str, path: String, head: &str, body: String| {
        let req = format!("POST {path} HTTP/1.1\r\nHost: {host}\r\n{head}Content-Length: {}\r\n\r\n{body}", body.len());
        let local = local.clone();
        async move { raw(&local, req.as_bytes()).await }
    };
    a.call("lock", json!({})).await; // le PC d'Alice est éteint
    let js = "Content-Type: application/json\r\n";
    assert_eq!(send("hooks.exemple.fr", path.clone(), js, json!({ "content": "de loin" }).to_string()).await.0, 204);
    let push = json!({ "ref": "refs/heads/main", "compare": "https://github.com/a/b/compare/1", "commits": [{ "id": "abcdef012", "url": "https://github.com/a/b/commit/abcdef012", "message": "Répare tout", "author": { "name": "Zoé" } }], "repository": { "full_name": "a/b" }, "sender": { "login": "zoe" } });
    assert_eq!(send("hooks.exemple.fr", format!("{path}/github"), "Content-Type: application/json\r\nX-GitHub-Event: push\r\n", push.to_string()).await.0, 204);
    assert_eq!(send("hooks.exemple.fr", format!("{path}/github"), "Content-Type: application/json\r\nX-GitHub-Event: ping\r\n", "{}".into()).await.0, 204);
    assert_eq!(send("hooks.exemple.fr", format!("{path}/slack"), "Content-Type: application/x-www-form-urlencoded\r\n", "payload=%7B%22text%22%3A%22slack%22%7D".into()).await.0, 204);
    // Un autre nom, ou une page web : non.
    assert_eq!(send("pirate.fr", path.clone(), js, "{}".into()).await.0, 403);
    assert_eq!(send("hooks.exemple.fr", path.clone(), &format!("{js}Origin: https://pirate.fr\r\n"), "{}".into()).await.0, 403);
    until("trois messages chez Bob", || async { b.messages(&chan).await.len() == 3 }).await;
    let l = b.messages(&chan).await;
    assert!(l.iter().all(|m| m["authorId"] == gate.id.as_str() && m["webhook"].is_object()), "{l:?}");
    assert!(l.iter().any(|m| m["webhook"]["name"] == "GitHub" && m["content"] == "de loin"));
    assert!(l.iter().any(|m| m["rich"]["embeds"][0]["title"] == "1 commit sur main"), "{l:?}");
}
