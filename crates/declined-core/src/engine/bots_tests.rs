//! Bots de bout en bout : Alice tient le serveur, Bob en est membre, Robot est un programme.

use std::time::Duration;

use serde_json::{json, Value};

use super::tests::{until, Pc};

struct Bench {
    a: Pc,
    b: Pc,
    bot: Pc,
    server: String,
    chan: String,
}

const COMMANDS: &str = r#"[
  { "name": "sondage", "description": "Lance un sondage", "options": [
      { "type": "string", "name": "question", "description": "La question", "required": true, "autocomplete": true },
      { "type": "user", "name": "pour", "description": "À qui" },
      { "type": "attachment", "name": "image", "description": "Une image" } ] },
  { "name": "nettoyer", "description": "Réservé aux modérateurs", "permissions": ["MANAGE_MESSAGES"], "dm": false },
  { "kind": "message", "name": "Traduire" }
]"#;

/// Le message privé d'un bot de mon serveur arrive avec les autres, pas dans les demandes. Le bloquer marche toujours.
#[tokio::test(flavor = "multi_thread")]
async fn a_private_message_from_a_bot_of_my_server_is_not_a_request() {
    let t = bench(json!(["SEND_MESSAGES"])).await;
    let dm = t.bot.call("openDm", json!({ "userId": t.b.id })).await["id"].as_str().unwrap().to_string();
    t.bot.say(&dm, "bienvenue").await;
    until("reçu", || async { t.b.texts(&dm).await.iter().any(|x| x == "bienvenue") }).await;
    let find = |l: Value| l.as_array().unwrap().iter().find(|d| d["id"] == dm.as_str()).cloned().unwrap();
    assert_eq!(find(t.b.call("listDms", json!({})).await)["isRequest"], false);
    // Une demande restée d'une version d'avant se range au message suivant.
    t.b.app.engine().unwrap().st.lock().await.dms.get_mut(&dm).unwrap().request = true;
    t.bot.say(&dm, "encore").await;
    until("rangé", || async { find(t.b.call("listDms", json!({})).await)["isRequest"] == false }).await;
    t.b.call("blockUser", json!({ "userId": t.bot.id })).await;
    t.bot.say(&dm, "coucou").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!t.b.texts(&dm).await.iter().any(|x| x == "coucou"));
}

/// Un nouveau morceau remplace l'ancien : chaque fin dit de quel morceau elle parle.
#[tokio::test(flavor = "multi_thread")]
async fn each_end_names_its_own_track() {
    let t = bench(json!(["SEND_MESSAGES", "CONNECT", "SPEAK"])).await;
    let voice = super::tests::text_channel(&t.a.call("listServers", json!({})).await[0], "voice");
    let file = t.bot.dir.path().join("air.ogg");
    std::fs::write(&file, ogg(40)).unwrap();
    set(&t, json!({ "voice": true })).await;
    until("accord connu", || async { t.bot.call("listServers", json!({})).await[0]["bots"][0]["voice"] == true }).await;
    t.bot.call("joinVoice", json!({ "channelId": voice })).await;
    let mut ids = Vec::new();
    for _ in 0..4 {
        ids.push(t.bot.call("botPlay", json!({ "channelId": voice, "path": file.to_string_lossy() })).await["id"].clone());
    }
    let ends = || t.bot.seen(|e| e["type"] == "bot.audioEnd");
    until("quatre fins", || async { ends().len() == 4 }).await;
    for (n, id) in ids.iter().enumerate() {
        let e = ends().into_iter().find(|e| e["id"] == *id).expect("une fin par morceau");
        assert_eq!(e["finished"], n == 3, "seul le dernier va au bout");
    }
}

async fn robot() -> Pc {
    let bot = Pc::new("robot").await;
    bot.app.serve_bot().await.unwrap();
    bot.call("botSetCommands", json!({ "commands": serde_json::from_str::<Value>(COMMANDS).unwrap() })).await;
    bot
}

async fn bench(rights: Value) -> Bench {
    let (a, b, bot) = (Pc::new("alice").await, Pc::new("bob").await, robot().await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let server = s["id"].as_str().unwrap().to_string();
    super::tests::join(&a, &b, &server).await;
    let inv = a.call("createBotInvite", json!({ "serverId": server, "permissions": rights })).await;
    bot.call("joinServer", json!({ "code": inv["code"], "wordsConfirmed": true })).await;
    let t = Bench { a, b, bot, chan: super::tests::text_channel(&s, "text"), server };
    for p in [&t.a, &t.b] {
        until("bot et commandes connus de tous", || async { p.call("listServers", json!({})).await[0]["bots"][0]["commands"].as_array().is_some_and(|c| c.len() == 3) }).await;
    }
    until("Bob et le bot se voient", || async { t.b.user(&t.bot.id).await["status"] == "online" && t.bot.user(&t.b.id).await["status"] == "online" }).await;
    t
}

impl Bench {
    /// Ce que le programme du bot a reçu, dans l'ordre.
    fn asked(&self) -> Vec<Value> {
        self.bot.seen(|e| e["type"] == "bot.interaction").into_iter().map(|e| e["interaction"].clone()).collect()
    }
    async fn next(&self, n: usize) -> Value {
        until("demande chez le bot", || async { self.asked().len() > n }).await;
        self.asked()[n].clone()
    }
    async fn answer(&self, who: &Pc, id: &Value) -> Value {
        let found = || who.seen(|e| e["type"] == "bot.answer" && e["interactionId"] == *id);
        until("réponse du bot", || async { !found().is_empty() }).await;
        found().pop().unwrap()["answer"].clone()
    }
    async fn ask(&self, who: &Pc, data: Value) -> Value {
        who.call("askBot", json!({ "channelId": self.chan, "botId": self.bot.id, "data": data })).await
    }
}

fn slash(name: &str, options: Value) -> Value {
    json!({ "kind": "command", "commandKind": "slash", "name": name, "options": options })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_only_ever_receives_what_is_for_it() {
    let t = bench(json!(["SEND_MESSAGES"])).await;
    let secret = t.b.say(&t.chan, "secret entre nous").await;
    until("Alice lit", || async { t.a.texts(&t.chan).await.contains(&"secret entre nous".into()) }).await;
    t.a.call("addReaction", json!({ "channelId": t.chan, "messageId": secret, "emoji": { "name": "👍", "unicode": "👍" } })).await;
    t.b.call("editMessage", json!({ "channelId": t.chan, "messageId": secret, "content": "secret corrigé" })).await;
    t.b.call("setTyping", json!({ "channelId": t.chan })).await;
    let called = t.b.say(&t.chan, &format!("<@{}> tu es là ?", t.bot.id)).await;
    until("le message qui le cite", || async { t.bot.messages(&t.chan).await.len() == 1 }).await;
    // Ce qui lui était adressé le suit : modifié, puis supprimé.
    t.b.call("editMessage", json!({ "channelId": t.chan, "messageId": called, "content": format!("<@{}> alors ?", t.bot.id) })).await;
    until("modifié chez lui", || async { t.bot.texts(&t.chan).await[0].contains("alors") }).await;
    // Réponse à un de ses messages, sans le citer.
    let own = t.bot.call("botSend", json!({ "channelId": t.chan, "content": "Présent" })).await["id"].clone();
    until("lu par Bob", || async { t.b.texts(&t.chan).await.contains(&"Présent".into()) }).await;
    t.b.call("sendMessage", json!({ "channelId": t.chan, "content": "merci", "filePaths": [], "replyTo": own })).await;
    until("la réponse", || async { t.bot.texts(&t.chan).await.contains(&"merci".into()) }).await;
    t.b.call("deleteMessage", json!({ "channelId": t.chan, "messageId": called })).await;
    until("supprimé chez lui", || async { t.bot.messages(&t.chan).await.len() == 2 }).await;

    // Absent, puis de retour : le rattrapage ne lui donne rien de plus.
    t.bot.call("lock", json!({})).await;
    t.a.say(&t.chan, "pendant son absence").await;
    t.bot.call("unlock", json!({ "password": super::tests::PW })).await;
    t.bot.app.serve_bot().await.unwrap();
    until("revenu", || async { t.a.user(&t.bot.id).await["status"] == "online" && t.b.user(&t.bot.id).await["status"] == "online" }).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(t.bot.texts(&t.chan).await.len(), 2, "rien au rattrapage");
    // Rien n'est même arrivé : ce n'est pas lui qui a trié.
    assert_eq!(t.bot.app.engine().unwrap().st.lock().await.bots.dropped, 0);

    // Un administrateur lui ouvre le salon : il lit la suite, et tout le monde le sait.
    t.a.call("setBot", json!({ "serverId": t.server, "userId": t.bot.id, "readChannelIds": [t.chan] })).await;
    until("Bob le voit", || async { t.b.call("listServers", json!({})).await[0]["bots"][0]["readChannelIds"][0] == t.chan.as_str() }).await;
    t.b.say(&t.chan, "lu par le bot").await;
    until("il lit", || async { t.bot.texts(&t.chan).await.contains(&"lu par le bot".into()) }).await;
    // Bob ne peut pas l'ouvrir ni ajouter de bot lui-même.
    assert!(t.b.try_call("setBot", json!({ "serverId": t.server, "userId": t.bot.id, "readChannelIds": [] })).await.is_err());
    assert!(t.b.try_call("createBotInvite", json!({ "serverId": t.server, "permissions": [] })).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn commands_buttons_menus_and_forms() {
    let t = bench(json!(["SEND_MESSAGES", "ATTACH_FILES"])).await;
    // Suggestions pendant la frappe.
    let id = t.ask(&t.b, json!({ "kind": "autocomplete", "commandKind": "slash", "name": "sondage", "options": { "question": "ra" }, "focused": "question" })).await;
    let i = t.next(0).await;
    assert_eq!((i["type"].as_str(), i["focused"].as_str(), i["userId"].as_str()), (Some("autocomplete"), Some("question"), Some(t.b.id.as_str())));
    t.bot.call("botAnswer", json!({ "interactionId": i["id"], "answer": { "type": "choices", "choices": [{ "name": "Raclette ?", "value": "raclette" }] } })).await;
    assert_eq!(t.answer(&t.b, &id).await["choices"][0]["value"], "raclette");

    // La commande, avec une personne et un fichier.
    let img = t.b.dir.path().join("photo.png");
    image::RgbImage::from_pixel(32, 32, image::Rgb([1, 2, 3])).save(&img).unwrap();
    let id = t.b.call("askBot", json!({ "channelId": t.chan, "botId": t.bot.id, "filePaths": [img.to_string_lossy()], "data": slash("sondage", json!({ "question": "Raclette ?", "pour": t.a.id, "image": "$0" })) })).await;
    let i = t.next(1).await;
    assert_eq!((i["command"].as_str(), i["options"]["question"].as_str(), i["options"]["pour"].as_str(), i["serverId"].as_str()), (Some("sondage"), Some("Raclette ?"), Some(t.a.id.as_str()), Some(t.server.as_str())));
    assert_eq!(i["options"]["image"], i["attachments"][0]["id"]);
    let file = i["attachments"][0]["id"].as_str().unwrap().to_string();
    until("le fichier arrive au bot", || async { t.bot.app.engine().unwrap().st.lock().await.ready(&file).is_some() }).await;

    // Réponse publique, avec encart, bouton et menu : Alice la voit, avec la commande d'origine.
    let m = t.bot.call("botSend", json!({ "channelId": t.chan, "interactionId": i["id"], "embeds": [{ "title": "Raclette ?" }], "components": [
        { "type": "row", "components": [{ "type": "button", "id": "oui", "label": "Oui", "style": "primary" }] },
        { "type": "row", "components": [{ "type": "userSelect", "id": "qui" }] }] })).await;
    assert_eq!(t.answer(&t.b, &id).await["type"], "done");
    until("Alice la voit", || async { t.a.messages(&t.chan).await.iter().any(|x| x["id"] == m["id"] && x["rich"]["reply"]["command"] == "/sondage" && x["rich"]["reply"]["user"] == t.b.id.as_str() && x["rich"]["components"].as_array().unwrap().len() == 2) }).await;

    // Citée dans un encart, elle n'est pas appelée ; dans le texte, si.
    let quiet = t.bot.call("botSend", json!({ "channelId": t.chan, "embeds": [{ "description": format!("<@{}> : 3 points", t.a.id) }] })).await["id"].clone();
    let loud = t.bot.call("botSend", json!({ "channelId": t.chan, "content": format!("<@{}> à toi", t.a.id) })).await["id"].clone();
    for (id, called) in [(quiet, false), (loud, true)] {
        until("mention", || async { t.a.messages(&t.chan).await.iter().any(|x| x["id"] == id && x["mentionsMe"] == called) }).await;
    }

    // Alice clique ; le bot répond à elle seule, puis ouvre un formulaire.
    let id = t.ask(&t.a, json!({ "kind": "component", "messageId": m["id"], "componentId": "oui" })).await;
    let i = t.next(2).await;
    assert_eq!((i["type"].as_str(), i["componentId"].as_str(), i["userId"].as_str()), (Some("component"), Some("oui"), Some(t.a.id.as_str())));
    let shown = t.bot.call("botAnswer", json!({ "interactionId": i["id"], "answer": { "type": "message", "content": "Noté !", "components": [{ "type": "row", "components": [{ "type": "button", "id": "plus", "label": "Un mot ?" }] }] } })).await;
    let r = t.answer(&t.a, &id).await;
    assert_eq!((r["content"].as_str(), &r["id"]), (Some("Noté !"), &shown));
    assert!(!t.b.saw(|e| e["answer"]["content"] == "Noté !") && !t.b.texts(&t.chan).await.contains(&"Noté !".into()), "visible d'elle seule");

    let id = t.ask(&t.a, json!({ "kind": "component", "messageId": shown, "componentId": "plus" })).await;
    let i = t.next(3).await;
    assert_eq!(i["ephemeral"], true);
    t.bot.call("botAnswer", json!({ "interactionId": i["id"], "answer": { "type": "form", "form": { "id": "avis", "title": "Un mot", "components": [{ "type": "label", "label": "Ton mot", "component": { "type": "input", "id": "mot", "max": 10 } }] } } })).await;
    let f = t.answer(&t.a, &id).await;
    // Trop long : refusé avant d'atteindre le programme. Puis juste.
    let id = t.ask(&t.a, json!({ "kind": "form", "form": f["id"], "values": { "mot": "beaucoup trop long" } })).await;
    assert_eq!(t.answer(&t.a, &id).await["type"], "error");
    // Bob ne peut pas remplir le formulaire d'Alice, ni cliquer sur son message privé.
    for data in [json!({ "kind": "form", "form": f["id"], "values": { "mot": "volé" } }), json!({ "kind": "component", "messageId": shown, "componentId": "plus" })] {
        let id = t.ask(&t.b, data).await;
        assert_eq!(t.answer(&t.b, &id).await["type"], "error");
    }
    t.ask(&t.a, json!({ "kind": "form", "form": f["id"], "values": { "mot": "super" } })).await;
    let i = t.next(4).await;
    assert_eq!((i["type"].as_str(), i["formId"].as_str(), i["values"]["mot"].as_str()), (Some("form"), Some("avis"), Some("super")));

    // Le bot change son message : plus de bouton, donc plus de clic possible.
    t.bot.call("botEdit", json!({ "channelId": t.chan, "messageId": m["id"], "content": "Terminé" })).await;
    until("changé chez Bob", || async { t.b.messages(&t.chan).await.iter().any(|x| x["id"] == m["id"] && x["content"] == "Terminé" && x["rich"]["components"].is_null()) }).await;
    let id = t.ask(&t.b, json!({ "kind": "component", "messageId": m["id"], "componentId": "oui" })).await;
    assert_eq!(t.answer(&t.b, &id).await["type"], "error");
    assert_eq!(t.asked().len(), 5, "le programme n'a vu que ce qui était permis");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_cannot_be_abused_nor_abuse() {
    let t = bench(json!(["SEND_MESSAGES"])).await;
    // Droit manquant, option inventée, commande inconnue, personne absente du serveur : rien n'atteint le programme.
    for data in [slash("nettoyer", json!({})), slash("sondage", json!({ "question": "x", "admin": true })), slash("sondage", json!({})), slash("inconnue", json!({})), slash("sondage", json!({ "question": "x", "pour": "ab".repeat(32) })), json!({ "kind": "autre" }), json!([1])] {
        let id = t.ask(&t.b, data.clone()).await;
        assert_eq!(t.answer(&t.b, &id).await["type"], "error", "{data}");
    }
    assert!(t.asked().is_empty());
    // Alice, elle, a le droit.
    tokio::time::sleep(Duration::from_secs(2)).await;
    t.ask(&t.a, slash("nettoyer", json!({}))).await;
    assert_eq!(t.next(0).await["command"], "nettoyer");
    // Rafale : freinée.
    let mut ids = Vec::new();
    for _ in 0..25 {
        ids.push(t.ask(&t.b, slash("sondage", json!({ "question": "x" }))).await);
    }
    until("toutes traitées", || async { t.b.seen(|e| e["type"] == "bot.answer" && e["answer"]["message"].as_str().is_some_and(|m| m.starts_with("Doucement"))).len() >= 5 }).await;
    assert!(t.asked().len() < 20);

    // Un membre ordinaire n'a pas les commandes d'un bot, et ne passe pas pour l'un d'eux.
    assert!(t.b.try_call("botSend", json!({ "channelId": t.chan, "content": "x" })).await.is_err());
    // Un bot : pas d'image d'Internet, ni de message vide, ni de réponse ailleurs, ni sans demande.
    let i = t.asked()[0]["id"].clone();
    for bad in [json!({ "embeds": [{ "image": "https://pisteur/x.png" }] }), json!({}), json!({ "content": "x", "interactionId": "00" })] {
        let mut b = bad.clone();
        b["channelId"] = json!(t.chan);
        assert!(t.bot.try_call("botSend", b).await.is_err(), "{bad}");
    }
    assert!(t.bot.try_call("botAnswer", json!({ "interactionId": i, "answer": { "type": "launch" } })).await.is_err());
    // Il ne gère rien de ce qu'on ne lui a pas donné.
    for (m, a) in [("kickMember", json!({ "serverId": t.server, "userId": t.b.id })), ("createWebhook", json!({ "serverId": t.server, "channelId": t.chan, "name": "x" })), ("createServerInvite", json!({ "serverId": t.server, "maxUses": 1, "expiresInSeconds": 60 }))] {
        assert!(t.bot.try_call(m, a).await.is_err(), "{m}");
    }
    // Et personne ne peut lui donner de quoi prendre le serveur en l'ajoutant.
    for p in ["ADMINISTRATOR", "MANAGE_SERVER", "CREATE_INVITE"] {
        assert!(t.a.try_call("createBotInvite", json!({ "serverId": t.server, "permissions": [p] })).await.is_err(), "{p}");
    }
    // Coupé d'un geste.
    t.a.call("kickMember", json!({ "serverId": t.server, "userId": t.bot.id })).await;
    until("parti chez Bob", || async { t.b.call("listServers", json!({})).await[0]["bots"].as_array().unwrap().is_empty() }).await;
    assert!(t.b.try_call("askBot", json!({ "channelId": t.chan, "botId": t.bot.id, "data": slash("sondage", json!({ "question": "x" })) })).await.is_err());
}

async fn set(t: &Bench, more: Value) {
    let mut a = json!({ "serverId": t.server, "userId": t.bot.id });
    a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    t.a.call("setBot", a).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rules_cooldowns_filters_private_files_and_memory() {
    let t = bench(json!(["SEND_MESSAGES", "ATTACH_FILES", "KICK_MEMBERS"])).await;
    t.bot.call("botSetCommands", json!({ "commands": [
        { "name": "lent", "description": "x", "cooldown": 60 },
        { "name": "trier", "description": "x", "options": [{ "type": "channel", "name": "ou", "description": "x", "channelKinds": ["voice"] }, { "type": "attachment", "name": "doc", "description": "x", "fileTypes": [".pdf", "audio"] }] },
        { "name": "libre", "description": "x" }] })).await;
    until("nouvelles commandes", || async { t.b.call("listServers", json!({})).await[0]["bots"][0]["commands"][0]["name"] == "lent" }).await;
    // Un délai entre deux usages, par personne.
    let i = t.ask(&t.b, slash("lent", json!({}))).await;
    t.bot.call("botAnswer", json!({ "interactionId": t.next(0).await["id"], "answer": { "type": "done" } })).await;
    assert_eq!(t.answer(&t.b, &i).await["type"], "done");
    let i = t.ask(&t.b, slash("lent", json!({}))).await;
    assert!(t.answer(&t.b, &i).await["message"].as_str().unwrap().contains("avant de réutiliser"));
    t.ask(&t.a, slash("lent", json!({}))).await;
    t.next(1).await;
    // Le bon genre de salon et de fichier, seulement.
    let i = t.ask(&t.b, slash("trier", json!({ "ou": t.chan }))).await;
    assert_eq!(t.answer(&t.b, &i).await["type"], "error");
    let img = t.b.dir.path().join("photo.png");
    image::RgbImage::from_pixel(32, 32, image::Rgb([1, 2, 3])).save(&img).unwrap();
    let i = t.b.call("askBot", json!({ "channelId": t.chan, "botId": t.bot.id, "filePaths": [img.to_string_lossy()], "data": slash("trier", json!({ "doc": "$0" })) })).await;
    assert_eq!(t.answer(&t.b, &i).await["type"], "error");
    let pdf = t.b.dir.path().join("Note.PDF");
    std::fs::write(&pdf, b"%PDF-1.4 essai").unwrap();
    t.b.call("askBot", json!({ "channelId": t.chan, "botId": t.bot.id, "filePaths": [pdf.to_string_lossy()], "data": slash("trier", json!({ "doc": "$0" })) })).await;
    let i = t.next(2).await;

    // Réponse que Bob seul voit, avec un fichier : il l'ouvre, le salon n'en sait rien.
    let f = t.bot.dir.path().join("secret.txt");
    std::fs::write(&f, b"pour Bob seulement").unwrap();
    t.bot.call("botAnswer", json!({ "interactionId": i["id"], "filePaths": [f.to_string_lossy()], "answer": { "type": "message" } })).await;
    let got = || t.b.seen(|e| e["type"] == "bot.answer" && e["answer"]["attachments"][0]["name"] == "secret.txt");
    until("fichier privé", || async { !got().is_empty() }).await;
    let id = got()[0]["answer"]["attachments"][0]["id"].as_str().unwrap().to_string();
    until("ouvert par Bob", || async { t.b.app.engine().unwrap().st.lock().await.ready(&id).is_some() }).await;
    assert!(t.a.app.engine().unwrap().st.lock().await.file(&id).is_none());
    assert!(t.bot.try_call("botAnswer", json!({ "interactionId": i["id"], "filePaths": [f.to_string_lossy()], "answer": { "type": "done" } })).await.is_err());
    // Aucun message ne porte ces fichiers : ils s'effacent d'eux-mêmes au bout d'un jour, des deux côtés.
    let sent = i["options"]["doc"].as_str().unwrap().to_string();
    for p in [&t.b, &t.bot] {
        let e = p.app.engine().unwrap();
        let mut st = e.st.lock().await;
        let now = super::state::now_ms();
        st.sweep_brief(now + 3_600_000);
        assert!(st.file(&id).is_some() && st.file(&sent).is_some());
        st.sweep_brief(now + 25 * 3_600_000);
        assert!(st.file(&id).is_none() && st.file(&sent).is_none());
    }

    // Un administrateur réserve une commande, puis la ferme. Lui passe toujours.
    set(&t, json!({ "rules": [{ "command": "libre", "channelIds": ["cailleurs"] }] })).await;
    until("règle connue", || async { t.b.call("listServers", json!({})).await[0]["bots"][0]["rules"].as_array().is_some_and(|r| r.len() == 1) }).await;
    assert!(t.b.try_call("askBot", json!({ "channelId": t.chan, "botId": t.bot.id, "data": slash("libre", json!({})) })).await.is_err());
    t.ask(&t.a, slash("libre", json!({}))).await;
    t.next(3).await;
    assert!(t.b.try_call("setBot", json!({ "serverId": t.server, "userId": t.bot.id, "rules": [] })).await.is_err());
    // Une appli trafiquée qui l'envoie quand même est arrêtée par le bot.
    until("règle chez le bot", || async { t.bot.call("listServers", json!({})).await[0]["bots"][0]["rules"].as_array().is_some_and(|r| r.len() == 1) }).await;
    assert!(!t.bot.app.engine().unwrap().st.lock().await.spaces[&t.server].log.state().may_use(&t.bot.id, "libre", &t.b.id, &t.chan));

    // Bob relit ce qu'il a envoyé à ce bot ; Alice ne voit que ce qu'elle a envoyé, elle.
    let l = t.b.call("getBotTraces", json!({ "botId": t.bot.id })).await;
    assert!(l.as_array().unwrap().iter().any(|x| x["text"].as_str().unwrap().starts_with("/lent")), "{l}");
    assert!(!t.a.call("getBotTraces", json!({ "botId": t.bot.id })).await.to_string().contains("trier"));

    // Mémoire du programme : dans le coffre, et seulement pour un bot.
    t.bot.call("botStore", json!({ "key": "points", "value": { "bob": 3 } })).await;
    assert_eq!(t.bot.call("botStore", json!({ "key": "points" })).await["bob"], 3);
    assert_eq!(t.bot.call("botStore", json!({ "key": "" })).await, json!(["points"]));
    t.bot.call("botStore", json!({ "key": "points", "value": null })).await;
    assert_eq!(t.bot.call("botStore", json!({ "key": "points" })).await, Value::Null);
    assert!(t.b.try_call("botStore", json!({ "key": "x" })).await.is_err());

    // Expulser : cinq fois en dix minutes, pas une de plus, même en visant dans le vide.
    for n in 0..6 {
        let e = t.bot.try_call("kickMember", json!({ "serverId": t.server, "userId": "ab".repeat(32) })).await;
        assert_eq!(e.as_ref().is_err_and(|e| e.contains("cinq personnes")), n == 5, "{e:?}");
    }
}

/// Fichier Ogg Opus de `n` paquets de 20 ms.
fn ogg(n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut page = |kind: u8, seq: u32, pos: u64, packet: &[u8]| {
        out.extend_from_slice(b"OggS\0");
        out.push(kind);
        out.extend_from_slice(&pos.to_le_bytes());
        out.extend_from_slice(&7u32.to_le_bytes());
        out.extend_from_slice(&seq.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&[1, packet.len() as u8]);
        out.extend_from_slice(packet);
    };
    page(2, 0, 0, b"OpusHead\x01\x02\0\0\x80\xbb\0\0\0\0\0");
    page(0, 1, 0, b"OpusTags\0\0\0\0\0\0\0\0");
    for i in 0..n {
        page(if i + 1 == n { 4 } else { 0 }, i as u32 + 2, (i as u64 + 1) * 960, &[0xfc, i as u8, 1, 2, 3]);
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_plays_sound_but_never_hears() {
    use std::sync::{Arc, Mutex};
    let t = bench(json!(["SEND_MESSAGES", "CONNECT", "SPEAK", "VIDEO"])).await;
    let voice = super::tests::text_channel(&t.a.call("listServers", json!({})).await[0], "voice");
    let file = t.bot.dir.path().join("air.ogg");
    std::fs::write(&file, ogg(150)).unwrap();
    t.b.call("joinVoice", json!({ "channelId": voice })).await;
    // Sans l'accord d'un administrateur : ni entrer, ni même savoir qui est là.
    assert!(t.bot.try_call("joinVoice", json!({ "channelId": voice })).await.is_err());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(t.bot.call("getVoiceStates", json!({})).await.as_object().unwrap().is_empty());
    set(&t, json!({ "voice": true })).await;
    until("accord connu", || async { t.bot.call("listServers", json!({})).await[0]["bots"][0]["voice"] == true && t.b.call("listServers", json!({})).await[0]["bots"][0]["voice"] == true }).await;

    let (heard, spied) = (Arc::new(Mutex::new(Vec::<Vec<u8>>::new())), Arc::new(Mutex::new(0usize)));
    let (h, s) = (heard.clone(), spied.clone());
    t.b.app.engine().unwrap().hub.lock().unwrap().sink = Some(Arc::new(move |f| h.lock().unwrap().push(f)));
    t.bot.app.engine().unwrap().hub.lock().unwrap().sink = Some(Arc::new(move |_| *s.lock().unwrap() += 1));
    assert!(t.bot.try_call("botPlay", json!({ "channelId": voice, "path": file.to_string_lossy() })).await.is_err(), "pas encore entré");
    t.bot.call("joinVoice", json!({ "channelId": voice })).await;
    until("Bob voit le bot", || async { t.b.call("getVoiceStates", json!({})).await[&voice].as_array().is_some_and(|v| v.len() == 2) }).await;
    until("liaison des médias", || async { t.b.app.engine().unwrap().hub.lock().unwrap().peers.values().any(|p| p.conn.is_some()) }).await;
    // Bob parle pendant ce temps : rien ne doit partir vers le bot.
    let (eb, rt) = (t.b.app.engine().unwrap(), tokio::runtime::Handle::current());
    let speak = [&[0u8, 0][..], &[1; 8], b"parole de Bob"].concat();
    let r = t.bot.call("botPlay", json!({ "channelId": voice, "path": file.to_string_lossy() })).await;
    assert_eq!(r["durationMs"], 3000);
    let end = || t.bot.seen(|e| e["type"] == "bot.audioEnd");
    until("fin du morceau", || async {
        eb.hub.lock().unwrap().send(&speak, &rt);
        !end().is_empty()
    })
    .await;
    assert_eq!(end()[0]["finished"], true);
    let l = heard.lock().unwrap().clone();
    assert!(l.len() > 100 && l.iter().all(|f| hex::encode(&f[..32]) == t.bot.id && f[32] == 0), "{} trames", l.len());
    assert!(l[5..].iter().all(|f| f.len() == l[5].len()), "toutes de la même taille");
    assert_eq!(*spied.lock().unwrap(), 0);
    // Même si la voix de Bob arrivait jusqu'à lui, il ne pourrait pas la lire. Seuls ses ordres de spectateur le peuvent.
    let voice_of_bob = eb.hub.lock().unwrap().sealed(&speak);
    t.bot.app.engine().unwrap().hub.lock().unwrap().receive(&t.b.id, &voice_of_bob);
    assert_eq!(*spied.lock().unwrap(), 0);

    // Le bot diffuse une vidéo : elle ne part que vers qui la regarde, et il sait qui.
    let film = |n: usize| {
        let (tx, frames) = tokio::sync::mpsc::channel(400);
        for i in 0..n {
            let _ = tx.try_send([&[0u8, 0, 0, 1, 9, 0xf0, 0, 0, 0, 1, if i % 30 == 0 { 0x65 } else { 0x41 }][..], &[i as u8; 900]].concat());
        }
        crate::engine::player::Video { frames, codec: "avc1.4d001f".into(), width: 640, height: 360, fps: 30 }
    };
    let ebot = t.bot.app.engine().unwrap();
    heard.lock().unwrap().clear();
    ebot.play_video(&voice, &file.to_string_lossy(), film(90)).await.unwrap();
    until("partage annoncé", || async { t.b.call("getVoiceStates", json!({})).await[&voice].as_array().is_some_and(|v| v.iter().any(|s| s["streaming"] == true)) }).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(heard.lock().unwrap().is_empty(), "personne ne regarde : rien ne part");
    let watch = |op: u8| [&[9u8, 0][..], &[0; 8], &[op | 2], &hex::decode(&t.bot.id).unwrap()].concat();
    eb.hub.lock().unwrap().send(&watch(0x10), &rt);
    until("image et son du film", || async {
        let v = heard.lock().unwrap();
        v.iter().any(|f| f[32] == 2 && f[33] == 1 && f[42] == 0x11) && v.iter().any(|f| f[32] == 3)
    })
    .await;
    eb.hub.lock().unwrap().send(&watch(0x20), &rt);
    tokio::time::sleep(Duration::from_millis(400)).await;
    heard.lock().unwrap().clear();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(heard.lock().unwrap().is_empty(), "il ne regarde plus : plus rien ne part");
    t.bot.call("botAudio", json!({ "action": "stop" })).await;
    until("partage fini", || async { t.b.call("getVoiceStates", json!({})).await[&voice].as_array().is_some_and(|v| v.iter().all(|s| s["streaming"] == false)) }).await;
    until("fins comptées", || async { end().len() == 2 }).await;

    // Pause, reprise, arrêt ; puis Alice retire l'accord d'entrer.
    t.bot.call("botPlay", json!({ "channelId": voice, "path": file.to_string_lossy() })).await;
    assert_eq!(t.bot.call("botAudio", json!({ "action": "pause" })).await["paused"], true);
    t.bot.call("botAudio", json!({ "action": "stop" })).await;
    until("arrêté", || async { end().len() == 3 }).await;
    assert_eq!((end()[2]["finished"].clone(), t.bot.call("botAudio", json!({ "action": "state" })).await), (json!(false), Value::Null));
}

/// Ce dont un bot de modération a besoin, et ce qu'un membre ordinaire n'obtient pas.
#[tokio::test(flavor = "multi_thread")]
async fn moderation_events_moves_and_channels_of_its_own() {
    let t = bench(json!(["SEND_MESSAGES", "MANAGE_MESSAGES", "MANAGE_CHANNELS", "MOVE_MEMBERS", "MENTION_EVERYONE", "CONNECT"])).await;
    // Réaction d'un autre : retirée par la modération seulement, une par une ou toutes.
    let m = t.a.say(&t.chan, "à noter").await;
    let react = |e: &str| json!({ "channelId": t.chan, "messageId": m, "emoji": { "name": e, "unicode": e } });
    until("lu par Bob", || async { t.b.texts(&t.chan).await.contains(&"à noter".into()) }).await;
    for p in [&t.a, &t.b] {
        for e in ["👍", "🎉"] {
            p.call("addReaction", react(e)).await;
        }
    }
    let count = |p: &Pc| {
        let (id, app) = (m.clone(), p.app.clone());
        let chan = t.chan.clone();
        async move { app.engine().unwrap().st.lock().await.log(&chan).get(&id).unwrap().reactions.iter().map(|r| r.1.len()).sum::<usize>() }
    };
    until("quatre réactions", || async { count(&t.a).await == 4 && count(&t.b).await == 4 }).await;
    let mut other = react("👍");
    other["userId"] = json!(t.a.id);
    assert!(t.b.try_call("removeReaction", other.clone()).await.is_err());
    assert!(t.b.try_call("clearReactions", json!({ "channelId": t.chan, "messageId": m })).await.is_err());
    other["userId"] = json!(t.b.id);
    t.a.call("removeReaction", other).await;
    until("une de moins partout", || async { count(&t.a).await == 3 && count(&t.b).await == 3 }).await;
    t.a.call("clearReactions", json!({ "channelId": t.chan, "messageId": m })).await;
    until("plus aucune", || async { count(&t.b).await == 0 }).await;

    // Un rendez-vous : le bot peut en créer (il gère les salons), Bob non, mais Bob peut y venir.
    let soon = super::state::now_ms() + 3_600_000;
    let event = json!({ "serverId": t.server, "name": "Soirée CS", "text": "Venez !", "channelId": null, "place": "Chez Alice", "startsAt": soon, "endsAt": null });
    assert!(t.b.try_call("createEvent", event.clone()).await.is_err());
    let mut late = event.clone();
    late["endsAt"] = json!(soon - 1);
    assert!(t.bot.try_call("createEvent", late).await.is_err());
    let e = t.bot.call("createEvent", event.clone()).await["id"].clone();
    let seen = |p: &Pc| {
        let app = p.app.clone();
        async move { app.dispatch("listServers", json!({})).await.unwrap()[0]["events"].clone() }
    };
    until("vu par Bob", || async { seen(&t.b).await[0]["name"] == "Soirée CS" }).await;
    t.b.call("joinEvent", json!({ "serverId": t.server, "eventId": e, "going": true })).await;
    until("Alice voit qu'il vient", || async { seen(&t.a).await[0]["goingIds"] == json!([t.b.id]) }).await;
    // Changer de pseudo ou de profil n'oublie ni les commandes du bot, ni l'inscription de Bob.
    t.b.call("setServerProfile", json!({ "serverId": t.server, "nickname": "Bobby" })).await;
    let mut moved = event;
    (moved["eventId"], moved["name"]) = (e.clone(), json!("Soirée CS 2"));
    t.bot.call("updateEvent", moved).await;
    until("changé chez Bob aussi", || async { let v = seen(&t.b).await; v[0]["name"] == "Soirée CS 2" && v[0]["goingIds"] == json!([t.b.id]) }).await;
    until("changé, Bob toujours inscrit", || async { let v = seen(&t.a).await; v[0]["name"] == "Soirée CS 2" && v[0]["goingIds"] == json!([t.b.id]) }).await;
    assert_eq!(t.a.call("listServers", json!({})).await[0]["bots"][0]["commands"].as_array().unwrap().len(), 3);
    // Au début, l'appli de Bob le prévient, une fois. Celle d'Alice, qui n'a rien dit, non.
    for p in [&t.b, &t.a] {
        let eng = p.app.engine().unwrap();
        let mut st = eng.st.lock().await;
        st.remind_events(soon + 1000);
        st.remind_events(soon + 2000);
    }
    let told = |p: &Pc| p.seen(|e| e["type"] == "notify" && e["title"].as_str().is_some_and(|t| t.contains("Soirée CS 2"))).len();
    until("prévenu", || async { told(&t.b) == 1 }).await;
    assert_eq!(told(&t.a), 0);
    t.bot.call("deleteEvent", json!({ "serverId": t.server, "eventId": e })).await;
    until("annulé", || async { seen(&t.b).await.as_array().unwrap().is_empty() }).await;

    // Mention d'un rôle : ses membres sont prévenus, si la personne qui écrit en a le droit.
    let role = t.a.call("createRole", json!({ "serverId": t.server, "name": "Joueurs" })).await["id"].as_str().unwrap().to_string();
    t.a.call("setMemberRoles", json!({ "serverId": t.server, "userId": t.b.id, "roleIds": [role] })).await;
    until("rôle connu", || async { t.b.call("listServers", json!({})).await[0]["members"].as_array().unwrap().iter().any(|m| m["userId"] == t.b.id.as_str() && m["roleIds"].as_array().unwrap().len() == 1) }).await;
    t.a.say(&t.chan, &format!("<@&{role}> on y va")).await;
    until("Bob est cité", || async { t.b.messages(&t.chan).await.iter().any(|m| m["content"].as_str().unwrap().ends_with("on y va") && m["mentionsMe"] == true) }).await;
    t.b.say(&t.chan, &format!("<@&{role}> sans droit")).await;
    until("Alice lit", || async { t.a.messages(&t.chan).await.iter().any(|m| m["content"].as_str().unwrap().ends_with("sans droit") && m["mentionsMe"] == false) }).await;

    // Salons créés par le bot : lus seulement si l'administrateur l'a coché.
    until("le bot connaît ses droits", || async { t.bot.call("listServers", json!({})).await[0]["myPermissions"].as_array().unwrap().contains(&json!("MANAGE_CHANNELS")) }).await;
    let own = t.bot.call("createChannel", json!({ "serverId": t.server, "name": "ticket-1", "kind": "text", "categoryId": null, "private": false })).await["id"].as_str().unwrap().to_string();
    until("salon vu", || async { t.b.call("listServers", json!({})).await[0]["channels"].as_array().unwrap().iter().any(|c| c["id"] == own.as_str()) }).await;
    t.b.say(&own, "avant").await;
    set(&t, json!({ "readOwn": true })).await;
    until("règle connue de Bob", || async { t.b.call("listServers", json!({})).await[0]["bots"][0]["readOwn"] == true }).await;
    t.b.say(&own, "bonjour, un souci").await;
    t.b.say(&t.chan, "entre nous").await;
    until("il lit son salon", || async { t.bot.texts(&own).await.contains(&"bonjour, un souci".into()) }).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!t.bot.texts(&t.chan).await.contains(&"entre nous".into()));
    set(&t, json!({ "readAll": true })).await;
    until("tout ouvert", || async { t.b.call("listServers", json!({})).await[0]["bots"][0]["readAll"] == true }).await;
    t.b.say(&t.chan, "ouvert à tous").await;
    until("il lit tout", || async { t.bot.texts(&t.chan).await.contains(&"ouvert à tous".into()) }).await;

    // Déplacer quelqu'un en vocal : par la modération, jamais par un membre.
    let v1 = super::tests::text_channel(&t.a.call("listServers", json!({})).await[0], "voice");
    let v2 = t.a.call("createChannel", json!({ "serverId": t.server, "name": "Autre", "kind": "voice", "categoryId": null, "private": false })).await["id"].as_str().unwrap().to_string();
    t.b.call("joinVoice", json!({ "channelId": v1 })).await;
    until("Alice le voit", || async { t.a.call("getVoiceStates", json!({})).await[&v1].is_array() }).await;
    until("Bob connaît l'autre salon", || async { t.b.call("listServers", json!({})).await[0]["channels"].as_array().unwrap().iter().any(|c| c["id"] == v2.as_str()) }).await;
    assert!(t.b.try_call("moveMember", json!({ "channelId": v1, "userId": t.a.id, "toChannelId": v2 })).await.is_err());
    assert!(t.a.try_call("moveMember", json!({ "channelId": v1, "userId": t.b.id, "toChannelId": t.chan })).await.is_err());
    t.a.call("moveMember", json!({ "channelId": v1, "userId": t.b.id, "toChannelId": v2 })).await;
    until("son appli l'apprend", || async { t.b.saw(|e| e["type"] == "voice.moved" && e["toChannelId"] == v2.as_str()) }).await;

    // Exclu pendant qu'il est en vocal, puis parti : il n'y reste pas affiché.
    t.a.call("timeoutMember", json!({ "serverId": t.server, "userId": t.b.id, "seconds": 600 })).await;
    until("Bob se sait exclu", || async { t.b.call("listServers", json!({})).await[0]["members"].as_array().unwrap().iter().any(|m| m["userId"] == t.b.id.as_str() && m["timeoutUntil"].is_number()) }).await;
    t.b.call("leaveVoice", json!({})).await;
    until("parti chez Alice", || async { t.a.call("getVoiceStates", json!({})).await[&v1].as_array().is_none_or(|v| v.is_empty()) }).await;
}

/// Sondage clos avant l'heure, fil supprimé, fichier d'un message remplacé.
#[tokio::test(flavor = "multi_thread")]
async fn a_poll_closes_a_thread_goes_and_a_file_is_replaced() {
    let t = bench(json!(["SEND_MESSAGES", "ATTACH_FILES", "CREATE_THREADS", "SEND_IN_THREADS"])).await;
    let poll = |p: &Pc, id: &Value| {
        let (app, id, chan) = (p.app.clone(), id.as_str().unwrap().to_string(), t.chan.clone());
        async move { app.engine().unwrap().st.lock().await.view_message(&chan, &id).and_then(|m| m.poll).map(|p| json!(p)).unwrap_or_default() }
    };
    let id = t.bot.call("sendPoll", json!({ "channelId": t.chan, "question": "Où ?", "options": ["Ici", "Là"], "multi": false, "durationHours": 24 })).await["id"].clone();
    until("Bob voit le sondage", || async { poll(&t.b, &id).await["closed"] == false }).await;
    t.b.call("votePoll", json!({ "channelId": t.chan, "messageId": id, "choices": [1] })).await;
    until("vote compté partout", || async { poll(&t.a, &id).await["options"][1]["votes"] == 1 && poll(&t.bot, &id).await["options"][1]["votes"] == 1 }).await;
    assert!(t.b.try_call("closePoll", json!({ "channelId": t.chan, "messageId": id })).await.is_err());
    t.bot.call("closePoll", json!({ "channelId": t.chan, "messageId": id })).await;
    until("clos partout, votes gardés", || async { let (a, b) = (poll(&t.a, &id).await, poll(&t.b, &id).await); a["closed"] == true && b["closed"] == true && a["options"][1]["votes"] == 1 }).await;
    assert!(t.b.try_call("votePoll", json!({ "channelId": t.chan, "messageId": id, "choices": [0] })).await.is_err());

    // Un fil : son auteur le supprime, ses messages partent avec lui, et il ne revient pas après un redémarrage.
    let root = t.b.say(&t.chan, "sujet").await;
    until("Alice lit", || async { t.a.texts(&t.chan).await.contains(&"sujet".into()) }).await;
    let th = t.b.call("createThread", json!({ "channelId": t.chan, "messageId": root, "name": "Détails" })).await["id"].as_str().unwrap().to_string();
    t.b.say(&th, "dans le fil").await;
    until("Alice lit le fil", || async { t.a.texts(&th).await.contains(&"dans le fil".into()) }).await;
    assert!(t.bot.try_call("deleteThread", json!({ "threadId": th })).await.is_err());
    t.b.call("deleteThread", json!({ "threadId": th })).await;
    until("disparu chez Alice", || async { t.a.saw(|e| e["type"] == "thread.removed" && e["threadId"] == th.as_str()) }).await;
    for p in [&t.a, &t.b] {
        assert!(p.try_call("listMessages", json!({ "channelId": th, "limit": 10 })).await.is_err());
        p.call("lock", json!({})).await;
        p.call("unlock", json!({ "password": super::tests::PW })).await;
        assert!(p.call("listThreads", json!({ "channelId": t.chan })).await.as_array().unwrap().is_empty());
        assert!(p.messages(&t.chan).await.iter().all(|m| m["threadId"].is_null()));
    }
    until("de nouveau reliés", || async { t.a.user(&t.bot.id).await["status"] == "online" && t.b.user(&t.bot.id).await["status"] == "online" }).await;

    // Une image refaite sur place : l'ancienne part du disque, la nouvelle arrive.
    let draw = |n: u8| {
        let f = t.bot.dir.path().join(format!("rang{n}.png"));
        image::RgbImage::from_pixel(32, 32, image::Rgb([n, 2, 3])).save(&f).unwrap();
        f.to_string_lossy().into_owned()
    };
    let m = t.bot.call("botSend", json!({ "channelId": t.chan, "content": "classement", "filePaths": [draw(1)] })).await;
    let (id, old) = (m["id"].clone(), m["attachments"][0]["id"].as_str().unwrap().to_string());
    let has = |p: &Pc, f: &str| {
        let (app, f) = (p.app.clone(), f.to_string());
        async move { app.engine().unwrap().st.lock().await.ready(&f).is_some() }
    };
    until("Bob a la première", || async { has(&t.b, &old).await }).await;
    let m = t.bot.call("botEdit", json!({ "channelId": t.chan, "messageId": id, "content": "classement", "filePaths": [draw(9)] })).await;
    let new = m["attachments"][0]["id"].as_str().unwrap().to_string();
    assert_ne!(old, new);
    until("Bob a la seconde, plus la première", || async { has(&t.b, &new).await && !has(&t.b, &old).await }).await;
    // Modifier sans parler des fichiers les garde ; une liste vide les retire.
    let m = t.bot.call("botEdit", json!({ "channelId": t.chan, "messageId": id, "content": "bis" })).await;
    assert_eq!(m["attachments"][0]["id"], new.as_str());
    t.bot.call("botEdit", json!({ "channelId": t.chan, "messageId": id, "content": "sans image", "filePaths": [] })).await;
    until("retirée", || async { !has(&t.b, &new).await && t.b.messages(&t.chan).await.iter().any(|m| m["content"] == "sans image" && m["attachments"].as_array().unwrap().is_empty()) }).await;
}
