//! Bloquer, ne plus être amis : la liaison s'arrête vraiment, et on peut toujours se retrouver. Et le badge
//! « vérifié » ne ment pas.

use std::time::Duration;

use serde_json::json;

use crate::model::Relationship;
use super::tests::{befriend, join, relay, text_channel, until, Pc, PW};
use declined_proto::{ALPN_FILE, ALPN_MSG};

impl Pc {
    async fn linked(&self, other: &Pc) -> bool {
        let e = self.app.engine().unwrap();
        let st = e.st.lock().await;
        st.contacts.get(&other.id).is_some_and(|c| !c.up.is_empty())
    }

    async fn online(&self, other: &Pc) -> bool {
        self.user(&other.id).await["status"] != "offline"
    }

    /// L'appli de l'autre ne sait pas (ou, trop ancienne, ne tient pas compte) que l'amitié est finie.
    async fn still_believes(&self, other: &Pc) {
        let e = self.app.engine().unwrap();
        e.st.lock().await.contacts.get_mut(&other.id).unwrap().rec.rel = Relationship::Friend;
    }

    async fn verified(&self, other: &Pc) -> bool {
        self.user(&other.id).await["verified"] == true
    }
}

/// Reste vrai pendant toute la durée, vérifié sans arrêt.
async fn holds<F: Future<Output = bool>>(what: &str, secs: u64, f: impl Fn() -> F) {
    let end = std::time::Instant::now() + Duration::from_secs(secs);
    while std::time::Instant::now() < end {
        assert!(f().await, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn blocking_cuts_the_link_and_keeps_it_cut() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    until("reliés", || async { a.linked(&b).await && b.linked(&a).await }).await;
    let file = b.app.engine().unwrap().dial(&a.id, ALPN_FILE).await.unwrap();
    until("liaison de fichiers ouverte", || async { file.close_reason().is_none() }).await;
    a.call("blockUser", json!({ "userId": b.id })).await;
    until("coupés", || async { !a.linked(&b).await && !b.linked(&a).await }).await;
    until("les fichiers aussi", || async { file.close_reason().is_some() }).await;
    b.say(&dm, "tu es là ?").await;
    // Plus long que la recherche régulière des amis (10 s).
    holds("la personne bloquée s'est reliée", 13, || async { !a.linked(&b).await }).await;
    assert!(a.texts(&dm).await.is_empty());
    let retry = b.app.engine().unwrap().dial(&a.id, ALPN_FILE).await;
    if let Ok(c) = retry {
        until("refusée", || async { c.close_reason().is_some() }).await;
    }
    assert!(a.app.engine().unwrap().dial(&b.id, ALPN_FILE).await.is_err(), "ma propre liaison lui montrerait mon adresse");
    // Toujours vrai après un redémarrage.
    a.call("lock", json!({})).await;
    a.call("unlock", json!({ "password": PW })).await;
    holds("reliée après un redémarrage", 12, || async { !a.linked(&b).await }).await;

    // Débloquée : plus amis, et un nouveau code suffit pour se retrouver.
    a.call("unblockUser", json!({ "userId": b.id })).await;
    until("elle l'apprend", || async { b.user(&a.id).await["relationship"] == "none" }).await;
    let dm = befriend(&a, &b).await;
    b.say(&dm, "de retour").await;
    until("reçu", || async { a.texts(&dm).await.contains(&"de retour".to_string()) }).await;
}

/// Par un relais, la personne bloquée ne voit même pas passer une liaison : elle me croit absente.
#[tokio::test(flavor = "multi_thread")]
async fn through_a_relay_a_blocked_person_sees_nothing() {
    let r = relay().await;
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    a.call("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
    b.call("addRelay", json!({ "ticket": r.ticket(), "label": "" })).await;
    for p in [&a, &b] {
        p.call("updateSettings", json!({ "patch": { "relayCalls": true } })).await;
    }
    befriend(&a, &b).await;
    until("reliés", || async { a.linked(&b).await && b.linked(&a).await }).await;
    a.call("blockUser", json!({ "userId": b.id })).await;
    until("coupés", || async { !b.linked(&a).await }).await;
    b.clear();
    let e = b.app.engine().unwrap();
    let node = e.st.lock().await.contacts[&a.id].node;
    assert!(e.net().dial(node, ALPN_MSG).await.is_err(), "ma porte a répondu");
    holds("elle me voit en ligne", 13, || async { !b.online(&a).await && !b.linked(&a).await }).await;
    assert!(!b.saw(|e| e["type"] == "user.updated" && e["user"]["userId"] == a.id.as_str() && e["user"]["status"] != "offline"), "aperçue un instant");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_former_friend_loses_the_link_but_can_come_back() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    // Un vieux code sans limite, donné du temps de l'amitié.
    let old = a.call("createFriendInvite", json!({ "maxUses": 0, "expiresInSeconds": null })).await["code"].clone();
    let dm = befriend(&a, &b).await;
    b.say(&dm, "avant").await;
    until("reçu", || async { a.texts(&dm).await == ["avant"] }).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    a.call("removeFriend", json!({ "userId": b.id })).await;
    until("elle l'apprend", || async { b.user(&a.id).await["relationship"] == "none" }).await;
    until("coupés", || async { !a.linked(&b).await && !b.linked(&a).await }).await;
    assert_eq!(a.texts(&dm).await, ["avant"], "la conversation reste");

    // Son appli, d'une version d'avant, insiste.
    b.still_believes(&a).await;
    b.say(&dm, "encore moi").await;
    holds("l'ancien ami s'est relié", 13, || async { !a.linked(&b).await }).await;
    assert_eq!(a.texts(&dm).await, ["avant"]);
    let tried = tokio::time::timeout(Duration::from_secs(6), b.try_call("previewInvite", json!({ "code": old }))).await;
    assert!(!matches!(tried, Ok(Ok(_))), "le vieux code rouvre la porte");

    // Un code neuf la rouvre.
    b.app.engine().unwrap().st.lock().await.contacts.get_mut(&a.id).unwrap().rec.rel = Relationship::None;
    let dm = befriend(&a, &b).await;
    a.say(&dm, "contente de te revoir").await;
    until("reçu", || async { b.texts(&dm).await.contains(&"contente de te revoir".to_string()) }).await;
}

/// Celui qui a été retiré, ou qui a retiré, ouvre le code neuf de l'autre : sa propre porte ne doit pas se refermer
/// sur la réponse. Rien n'attend d'être envoyé, sinon la porte serait déjà entrouverte.
#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_code_works_whoever_ended_the_friendship() {
    for i_ended_it in [false, true] {
        let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
        befriend(&a, &b).await;
        until("reliés", || async { a.linked(&b).await && b.linked(&a).await }).await;
        let (from, to) = if i_ended_it { (&b, &a) } else { (&a, &b) };
        from.call("removeFriend", json!({ "userId": to.id })).await;
        until("elle l'apprend", || async { to.user(&from.id).await["relationship"] == "none" }).await;
        until("coupés", || async { !a.linked(&b).await && !b.linked(&a).await }).await;
        // Cette fois le code vient de bob : celui qui a ouvert le premier a encore sa porte ouverte dix minutes.
        let dm = befriend(&b, &a).await;
        a.say(&dm, "re").await;
        until("reçu", || async { b.texts(&dm).await.contains(&"re".to_string()) }).await;
    }
}

/// La porte s'ouvre AVANT l'appel, pas une fois la réponse arrivée : sinon elle se ferme sur la liaison en cours, et
/// seule une réponse très rapide passe (une 1.3.1 n'y arrivait jamais).
#[tokio::test(flavor = "multi_thread")]
async fn opening_a_code_lets_its_author_in_before_calling() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    befriend(&a, &b).await;
    b.call("removeFriend", json!({ "userId": a.id })).await;
    until("elle l'apprend", || async { a.user(&b.id).await["relationship"] == "none" }).await;
    let shut = || async {
        let e = a.app.engine().unwrap();
        let st = e.st.lock().await;
        st.parted(&b.id) && !st.barred().is_empty()
    };
    until("porte fermée", shut).await;
    let code = b.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    b.app.engine().unwrap().net().shutdown().await; // plus personne ne répond
    let ask = a.try_call("previewInvite", json!({ "code": code }));
    let look = async {
        until("porte ouverte pendant l'appel", || async { !shut().await }).await;
    };
    tokio::select! {
        _ = look => {}
        _ = ask => panic!("l'appel s'est fini, la porte toujours fermée"),
    }
}

/// Écrire à un ancien ami rouvre la conversation de mon côté.
#[tokio::test(flavor = "multi_thread")]
async fn writing_to_a_former_friend_reopens_my_side() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    b.call("updateSettings", json!({ "patch": { "allowMessageRequests": "everyone" } })).await;
    a.call("removeFriend", json!({ "userId": b.id })).await;
    until("elle l'apprend", || async { b.user(&a.id).await["relationship"] == "none" }).await;
    a.say(&dm, "au fait").await;
    until("dans ses demandes", || async { b.texts(&dm).await == ["au fait"] }).await;
    let find = |l: serde_json::Value| l.as_array().unwrap().iter().find(|d| d["id"] == dm.as_str()).cloned().unwrap();
    assert_eq!(find(b.call("listDms", json!({})).await)["isRequest"], true);
    b.call("acceptMessageRequest", json!({ "dmId": dm })).await;
    b.say(&dm, "oui ?").await;
    until("réponse", || async { a.texts(&dm).await == ["au fait", "oui ?"] }).await;
}

/// « Personne » veut dire personne, même avec un serveur en commun et une conversation qui existe déjà. Supprimer
/// ses propres messages reste possible.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_means_nobody() {
    let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&a, &b).await;
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    join(&a, &b, &sid).await;
    let first = b.say(&dm, "avant").await;
    until("reçu", || async { a.texts(&dm).await == ["avant"] }).await;
    a.call("removeFriend", json!({ "userId": b.id })).await;
    until("elle l'apprend", || async { b.user(&a.id).await["relationship"] == "none" }).await;
    // Réglage d'origine : un membre de mes serveurs peut m'écrire.
    b.say(&dm, "par le serveur").await;
    until("reçu", || async { a.texts(&dm).await == ["avant", "par le serveur"] }).await;
    a.call("updateSettings", json!({ "patch": { "allowMessageRequests": "nobody" } })).await;
    b.say(&dm, "et là ?").await;
    let chan = text_channel(&s, "text");
    b.say(&chan, "bonjour le salon").await;
    until("le serveur marche toujours", || async { a.texts(&chan).await == ["bonjour le salon"] }).await;
    assert_eq!(a.texts(&dm).await, ["avant", "par le serveur"]);
    b.call("deleteMessage", json!({ "channelId": dm, "messageId": first })).await;
    until("effacé quand même", || async { a.texts(&dm).await == ["par le serveur"] }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_people_whose_words_were_compared_are_verified() {
    let (a, b, c) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("chloe").await);
    befriend(&a, &b).await;
    assert!(a.verified(&b).await && b.verified(&a).await);
    let s = a.call("createServer", json!({ "name": "Les potes", "template": "own" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    join(&a, &b, &sid).await;
    join(&a, &c, &sid).await;
    until("tous là", || async { b.user(&c.id).await["displayName"] == "CHLOE" && c.user(&b.id).await["displayName"] == "BOB" }).await;
    assert!(c.verified(&a).await, "c'est la personne qui l'a invitée : ses mots ont été comparés");
    assert!(!b.verified(&c).await && !c.verified(&b).await && !a.verified(&c).await, "membre jamais vérifié");

    assert!(b.try_call("reverifyUser", json!({ "userId": c.id })).await.is_err(), "sans comparer, rien ne change");
    b.call("reverifyUser", json!({ "userId": c.id, "wordsConfirmed": true })).await;
    assert!(b.verified(&c).await && !c.verified(&b).await);
    a.call("removeFriend", json!({ "userId": b.id })).await;
    for p in [&a, &b] {
        p.call("lock", json!({})).await;
        p.call("unlock", json!({ "password": PW })).await;
    }
    assert!(b.verified(&c).await && a.verified(&b).await, "oublié au redémarrage");
    // Clé changée : plus vérifiée tant que les mots n'ont pas été comparés de nouveau.
    b.app.engine().unwrap().st.lock().await.contacts.get_mut(&c.id).unwrap().rec.key_changed = true;
    assert!(!b.verified(&c).await);
    b.call("reverifyUser", json!({ "userId": c.id, "wordsConfirmed": true })).await;
    assert!(b.verified(&c).await);
}
