//! Un compte sur plusieurs appareils : vrais coffres, vraies clés, vrai réseau local, mêmes commandes que
//! l'interface. Chaque essai dit quelle attaque ou quel accident il couvre.

use declined_crypto::{DeviceKeyPair, DeviceList, IdentityKeyPair, RootKeyPair};
use declined_proto::account::{AccountExtra, DeviceHello, OwnMsg};
use serde_json::{json, Value};

use super::devices::{account_of, device_addr, uid_of};
use super::tests::*;
use super::*;

/// Ajoute `phone` au compte de `pc`, comme le ferait la personne : code lu, mots comparés, confirmé.
async fn link(pc: &Pc, name: &str) -> Pc {
    link_on(pc, Pc::bare().await, name).await
}

pub(super) async fn link_on(pc: &Pc, mut phone: Pc, name: &str) -> Pc {
    let code = pc.call("startDeviceLink", json!({ "password": PW })).await;
    assert_eq!(code["modules"].as_str().unwrap().len() as u64, code["size"].as_u64().unwrap().pow(2));
    let join = json!({ "code": code["code"], "deviceName": name, "password": PW });
    let (me, ()) = tokio::join!(phone.call("joinAccount", join), async {
        until("mots affichés des deux côtés", || async { phase(pc).await == "confirm" && phase(&phone).await == "confirm" }).await;
        let (a, b) = (state(pc).await, state(&phone).await);
        assert_eq!(a["words"], b["words"]);
        assert_eq!((a["words"].as_array().unwrap().len(), &a["name"]), (3, &json!(name)));
        assert_eq!(pc.devices().await.len(), pc.known().await, "rien n'est ajouté avant la confirmation");
        pc.call("confirmDeviceLink", json!({ "accept": true })).await;
    });
    assert_eq!(me["userId"], pc.id.as_str());
    phone.id = pc.id.clone();
    until("ajout terminé", || async { phase(pc).await == "done" }).await;
    until("reliés entre eux", || async { pc.devices().await.iter().all(|d| d["online"] == true && d["pending"] == false) }).await;
    phone
}

async fn state(p: &Pc) -> Value {
    p.call("getDeviceLink", json!({})).await
}

async fn phase(p: &Pc) -> String {
    state(p).await["phase"].as_str().unwrap_or_default().into()
}

impl Pc {
    async fn devices(&self) -> Vec<Value> {
        self.call("listDevices", json!({})).await.as_array().unwrap().clone()
    }

    async fn known(&self) -> usize {
        let e = self.app.engine().unwrap();
        let st = e.st.lock().await;
        st.account.as_ref().map_or(1, |a| a.list.devices.len())
    }

    async fn state<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let e = self.app.engine().unwrap();
        let mut st = e.st.lock().await;
        f(&mut st)
    }

    async fn node(&self) -> NodeId {
        self.state(|st| *st.device.node_id()).await
    }

    async fn lock(&self) {
        self.call("lock", json!({})).await;
    }

    async fn unlock(&self) {
        self.call("unlock", json!({ "password": PW })).await;
    }

    async fn has(&self, chan: &str, text: &str) -> bool {
        self.texts(chan).await.iter().any(|t| t == text)
    }
}

/// `who` parle directement à cet appareil de son ami.
async fn direct(who: &Pc, friend: &Pc, device: NodeId) -> bool {
    who.state(|st| st.contacts.get(&friend.id).is_some_and(|c| c.up.contains(&device) && (c.node == device || c.peer.device(&device).is_some_and(|d| d.hello.is_some())))).await
}

/// Où en est chacun, quand ils tardent à se trouver.
async fn picture(who: &str, p: &Pc, of: &Pc) -> String {
    let backoff = p.app.engine().unwrap().backoff.lock().unwrap().iter().map(|(k, b)| format!("{}…{} ({})", &k[..4], &k[k.len() - 4..], b.1)).collect::<Vec<_>>();
    p.state(|st| {
        let kind = |b: &[u8]| decode::<AppPayload>(b).map(|p| format!("{p:?}").chars().take(18).collect::<String>()).unwrap_or_default();
        let c = &st.contacts[&of.id];
        let q: Vec<_> = st.outbox.iter().map(|(k, q)| (k[..4].to_string(), k.contains('#'), q.iter().map(|i| kind(&i.payload)).collect::<Vec<_>>())).collect();
        format!("{who} : connaît {}, relié à {}, appareils {:?}, liste {:?}, rencontrés {:?}, files {q:?}, attentes {backoff:?}", c.peer.knows, c.up.len(), c.peer.devices.iter().map(|d| d.hello.is_some()).collect::<Vec<_>>(), c.peer.pin.as_ref().map(|p| p.version), st.account.as_ref().map(|a| (a.since, a.met.len(), a.list.version)))
    })
    .await
}

/// Les deux appareils et l'ami se connaissent tous.
async fn settled(pc: &Pc, phone: &Pc, friend: &Pc) {
    let node = phone.node().await;
    let t = Instant::now();
    while !direct(friend, pc, node).await && t.elapsed() < Duration::from_secs(20) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if t.elapsed() > Duration::from_secs(8) {
        eprintln!("lent ({:?})\n{}\n{}\n{}", t.elapsed(), picture("PC", pc, friend).await, picture("téléphone", phone, friend).await, picture("ami", friend, pc).await);
    }
    until("l'ami parle au téléphone", || async { direct(friend, pc, node).await }).await;
    until("le téléphone le sait", || async { phone.state(|st| st.reaches(&friend.id)).await }).await;
    until("le PC aussi", || async { pc.state(|st| st.account.as_ref().unwrap().others.iter().all(|d| !d.met.is_empty())).await }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_joins_and_everyone_stays_in_step() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    pc.say(&dm, "avant le téléphone").await;
    until("lu par Bob", || async { bob.has(&dm, "avant le téléphone").await }).await;
    bob.say(&dm, "réponse d'avant").await;
    until("échangés", || async { pc.texts(&dm).await.len() == 2 }).await;
    pc.call("setUserNote", json!({ "userId": bob.id, "note": "du lycée" })).await;
    let words = bob.call("getVerificationWords", json!({ "userId": pc.id })).await;

    let phone = link(&pc, "Pixel").await;
    // Tout est là, à part les secrets de l'autre appareil.
    assert_eq!(phone.texts(&dm).await, pc.texts(&dm).await);
    assert_eq!(phone.user(&bob.id).await["note"], "du lycée");
    assert_eq!(phone.user(&bob.id).await["relationship"], "friend");
    settled(&pc, &phone, &bob).await;
    // Les mots ne changent pour personne, et aucune alerte.
    for p in [&pc, &phone] {
        assert_eq!(p.call("getVerificationWords", json!({ "userId": bob.id })).await, words);
    }
    assert_eq!(bob.call("getVerificationWords", json!({ "userId": pc.id })).await, words);
    assert_eq!(bob.user(&pc.id).await["keyChanged"], false);
    assert!(bob.saw(|e| e["type"] == "toast" && e["text"].as_str().is_some_and(|t| t.contains("nouvel appareil"))));

    // Dans tous les sens, une seule fois chacun.
    phone.say(&dm, "du téléphone").await;
    until("bob et le PC l'ont", || async { bob.has(&dm, "du téléphone").await && pc.has(&dm, "du téléphone").await }).await;
    let m = bob.say(&dm, "à tous les deux").await;
    until("les deux l'ont", || async { pc.has(&dm, "à tous les deux").await && phone.has(&dm, "à tous les deux").await }).await;
    // Lu sur l'un, lu sur l'autre, et chez Bob.
    phone.call("markRead", json!({ "channelId": dm, "messageId": m })).await;
    until("lu partout", || async { pc.call("listDms", json!({})).await[0]["unread"] == false }).await;
    pc.call("setUserNote", json!({ "userId": bob.id, "note": "voisin" })).await;
    until("note", || async { phone.user(&bob.id).await["note"] == "voisin" }).await;
    // Le profil changé sur le téléphone passe par la carte de l'appareil principal.
    phone.call("updateProfile", json!({ "displayName": "Alice B." })).await;
    until("profil", || async { bob.user(&pc.id).await["displayName"] == "Alice B." && pc.call("getMe", json!({})).await["displayName"] == "Alice B." }).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    for p in [&pc, &phone, &bob] {
        assert_eq!(p.texts(&dm).await, ["avant le téléphone", "réponse d'avant", "du téléphone", "à tous les deux"]);
    }
    // Un ami rencontré APRÈS l'ajout, et un serveur créé sur le téléphone.
    let carol = Pc::new("carol").await;
    let dc = befriend(&pc, &carol).await;
    settled(&pc, &phone, &carol).await;
    until("la conversation est là aussi", || async { phone.state(|st| st.dms.contains_key(&dc)).await }).await;
    phone.say(&dc, "enchantée").await;
    until("carol", || async { carol.has(&dc, "enchantée").await }).await;
    let s = phone.call("createServer", json!({ "name": "Potes", "template": "friends" })).await;
    until("le serveur arrive sur le PC", || async { pc.call("listServers", json!({})).await.as_array().unwrap().iter().any(|x| x["id"] == s["id"]) }).await;
    assert!(phone.try_call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 60 })).await.is_err());
    assert!(phone.try_call("startDeviceLink", json!({ "password": PW })).await.is_err(), "un appareil ajouté n'en ajoute pas d'autre");
}

/// L'un est éteint pendant que l'autre écrit, dans les deux sens ; l'ami aussi.
#[tokio::test(flavor = "multi_thread")]
async fn messages_cross_while_one_of_them_is_off() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    pc.lock().await;
    phone.say(&dm, "PC éteint").await;
    bob.say(&dm, "vu").await;
    until("sans le PC", || async { bob.has(&dm, "PC éteint").await && phone.has(&dm, "vu").await }).await;
    phone.lock().await;
    pc.unlock().await;
    until("le PC rattrape par Bob", || async { pc.has(&dm, "vu").await }).await;
    pc.say(&dm, "téléphone éteint").await;
    until("bob", || async { bob.has(&dm, "téléphone éteint").await }).await;
    bob.lock().await;
    phone.unlock().await;
    until("entre eux, sans Bob", || async { phone.has(&dm, "téléphone éteint").await && pc.has(&dm, "PC éteint").await }).await;
    // Chacun écrit de son côté pendant que Bob dort : il a tout à son retour, dans le même ordre partout.
    pc.say(&dm, "un").await;
    phone.say(&dm, "deux").await;
    bob.unlock().await;
    until("tout le monde d'accord", || async {
        let t = pc.texts(&dm).await;
        t.len() == 5 && phone.texts(&dm).await == t && bob.texts(&dm).await == t
    })
    .await;
}

/// Un ami resté en 1.0.6 ne lit pas la suite de la carte : un second appareil lui paraîtrait une clé volée. Le
/// téléphone ne le contacte jamais ; l'appareil principal porte ses messages dans les deux sens.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_friend_only_ever_meets_the_main_device() {
    let (pc, old) = (Pc::new("alice").await, Pc::new("bob").await);
    old.state(|st| st.as_1_0_6 = true).await;
    let dm = befriend(&pc, &old).await;
    assert!(old.state(|st| account_of(&st.contacts[&pc.id].rec.card).is_none()).await, "un compte à un seul appareil garde la carte d'avant");
    let phone = link(&pc, "Pixel").await;
    let node = phone.node().await;
    phone.say(&dm, "par le PC").await;
    until("arrivé", || async { old.has(&dm, "par le PC").await }).await;
    let m = old.say(&dm, "réponse").await;
    until("sur le téléphone", || async { phone.has(&dm, "réponse").await }).await;
    until("distribué, vu du téléphone", || async { phone.messages(&dm).await.iter().any(|m| m["content"] == "par le PC" && m["delivery"] == "delivered") }).await;
    phone.call("addReaction", json!({ "channelId": dm, "messageId": m, "emoji": { "unicode": "❤️", "name": "heart" } })).await;
    phone.call("markRead", json!({ "channelId": dm, "messageId": m })).await;
    until("réaction et lecture", || async { old.messages(&dm).await.last().is_some_and(|m| m["reactions"][0]["count"] == 1 && m["delivery"] == "read") }).await;
    // PC éteint : ça attend, et c'est tout.
    pc.lock().await;
    phone.say(&dm, "plus tard").await;
    assert!(phone.try_call("startDmCall", json!({ "dmId": dm, "video": false })).await.is_err(), "un appel ne passe pas par le PC");
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert!(!old.has(&dm, "plus tard").await);
    pc.unlock().await;
    until("au retour du PC", || async { old.has(&dm, "plus tard").await }).await;
    // Il n'a jamais vu le téléphone, et rien ne l'a alerté.
    assert!(old.state(|st| !st.online_nodes.contains(&node) && !st.by_node.contains_key(&node) && !st.contacts[&pc.id].rec.key_changed).await);
    assert!(phone.state(|st| st.contacts[&old.id].up.is_empty() && !st.sessions.contains_key(&st.contacts[&old.id].node)).await);
}

/// Un téléphone retiré : il s'efface, et même s'il insiste (appli modifiée), plus personne ne l'écoute ni ne
/// chiffre pour lui. Avec la clé d'identité seule, il ne peut pas se remettre dans la liste.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_device_is_out_even_if_it_insists() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    let node = phone.node().await;
    // Une copie du téléphone, telle qu'un voleur l'aurait gardée : identité, clé réseau, clés d'appareil.
    let (identity, device, secret) = (phone.state(|st| st.identity.clone()).await, phone.state(|st| st.device.clone()).await, phone.app.engine().unwrap().device_secret);
    assert!(phone.try_call("removeDevice", json!({ "deviceId": hex::encode(pc.node().await) })).await.is_err(), "seul le principal retire");
    pc.call("removeDevice", json!({ "deviceId": hex::encode(node) })).await;
    until("effacé", || async { phone.call("getAppState", json!({})).await["phase"] == "no_vault" && !phone.dir.path().join("data").exists() }).await;
    until("bob ne le connaît plus", || async { bob.state(|st| !st.by_node.contains_key(&node) && st.contacts[&pc.id].peer.devices.is_empty()).await }).await;
    assert_eq!(pc.devices().await.len(), 1);

    let (net, _rx) = Net::start(secret, NetOptions::default()).await.unwrap();
    let bobs = bob.state(|st| (*st.device.node_id(), st.device.prekey_bundle(&st.identity))).await;
    let port = bob.app.engine().unwrap().net().endpoint().bound_sockets().into_iter().find(|s| s.is_ipv4()).unwrap().port();
    net.add_peer(bobs.0, &[], &[format!("127.0.0.1:{port}")]).await;
    let ask = |p: AppPayload| {
        let mut s = declined_crypto::Session::initiate(&identity, &device, &bobs.1).unwrap();
        encode(&PeerRequest::Pairwise(s.encrypt(&encode(&p).unwrap(), PAIR_AD).unwrap())).unwrap()
    };
    let scope = Scope { space: dm.clone(), chan: dm.clone() };
    let real = bob.state(|st| st.contacts[&pc.id].rec.card.clone()).await;
    let pinned = account_of(&real).unwrap();
    // Une nouvelle liste, signée par la seule clé qu'il ait : l'identité, déguisée en racine.
    let fake_root = RootKeyPair::from_secret_bytes(identity.to_secret_bytes().expose()).unwrap();
    let main_cert = DeviceList::from_bytes(&pinned.list).unwrap().devices[0].clone();
    let back_in = DeviceList::issue(&fake_root, &identity.fingerprint(), now_ms() as u64 * 2, vec![main_cert, device.cert().clone()]);
    let card = forge(&identity, &real, u64::MAX - 1, &AccountExtra { root: pinned.root.clone(), list: back_in.to_bytes() });
    let order = declined_crypto::WipeOrder::issue(&identity, None, declined_crypto::WipeScope::Everything, now_ms() as u64 / 1000);
    for p in [
        AppPayload::Typing { scope: scope.clone() },
        AppPayload::DmOps { scope: scope.clone(), ops: vec![] },
        AppPayload::Wipe(encode(&order).unwrap()),
        AppPayload::Hello { card: card.clone(), build: Default::default() },
        AppPayload::Hello { card: real.clone(), build: Default::default() },
        AppPayload::Device(DeviceHello { card: card.clone(), build: Default::default() }),
        AppPayload::ListSeen(u64::MAX),
        AppPayload::Own(encode(&OwnMsg::Leave).unwrap()),
    ] {
        let r = tokio::time::timeout(Duration::from_secs(15), net.request(bobs.0, &ask(p.clone()))).await.unwrap().unwrap();
        let r = decode::<PeerReply>(&r).unwrap();
        // « Hello » est lu (une vraie personne peut changer d'appareil), mais celui-ci est refusé.
        assert!(r == PeerReply::Later || matches!(p, AppPayload::Hello { .. }), "{r:?}");
    }
    bob.state(|st| {
        assert!(!st.by_node.contains_key(&node) && st.contacts[&pc.id].peer.devices.is_empty());
        assert!(!st.sessions.get(&st.contacts[&pc.id].node).unwrap().list.is_empty());
        assert_eq!(st.contacts[&pc.id].rec.rel, Relationship::Friend, "son ordre d'effacement n'a rien fait");
    })
    .await;
    // La vraie Alice et Bob continuent, et rien de neuf n'est chiffré pour l'appareil retiré.
    if bob.user(&pc.id).await["keyChanged"] == true {
        bob.call("reverifyUser", json!({ "userId": pc.id, "wordsConfirmed": true })).await;
    }
    bob.say(&dm, "entre nous").await;
    until("reçu", || async { pc.has(&dm, "entre nous").await }).await;
    assert!(bob.state(|st| !st.outbox.keys().any(|k| k.contains(&hex::encode(node)))).await);
    net.shutdown().await;
}

/// Carte d'Alice réécrite par qui n'a que sa clé d'identité.
fn forge(id: &IdentityKeyPair, real: &Signed, revision: u64, a: &AccountExtra) -> Signed {
    let mut c: Card = decode(&real.body).unwrap();
    c.revision = revision;
    c.profile.display_name = "Fausse Alice".into();
    let body = [encode(&c).unwrap(), declined_proto::extra::tail(&declined_proto::extra::CardExtra::default()), declined_proto::extra::tail(a)].concat();
    let sig = id.sign_with_context(CARD_CONTEXT, &body).as_bytes().to_vec();
    Signed { body, sig }
}

/// Listes forgées, anciennes, d'une autre racine, transmises par un tiers : rien n'ajoute un appareil, et rien
/// n'empêche la vraie liste suivante de passer.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_pinned_root_can_change_the_list() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let identity = pc.state(|st| st.identity.clone()).await;
    let main = pc.node().await;
    let real = bob.state(|st| st.contacts[&pc.id].rec.card.clone()).await;
    let thief_root = RootKeyPair::generate();
    let (_, thief) = DeviceKeyPair::generate(&identity, &[7; 32]);
    let main_cert = pc.state(|st| st.device.cert().clone()).await;
    let list = |root: &RootKeyPair, v: u64| AccountExtra { root: root.public().to_bytes(), list: DeviceList::issue(root, &identity.fingerprint(), v, vec![main_cert.clone(), thief.clone()]).to_bytes() };
    let now = now_ms() as u64;

    // Avant toute racine : une carte parfaite, mais transmise par quelqu'un d'autre, n'épingle rien.
    let early = forge(&identity, &real, now + 1, &list(&thief_root, now));
    bob.state(|st| {
        let _ = st.learn_card(&early, None, true, None);
        assert!(st.contacts[&pc.id].peer.pin.is_none() && !st.by_node.contains_key(&thief.node_id));
        // Présentée par un autre appareil que celui qu'elle nomme : refusée.
        assert!(st.learn_card(&early, Some(&pc.id), false, Some(thief.node_id)).is_err());
    })
    .await;
    pc.call("updateProfile", json!({ "bio": "bonjour" })).await;

    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    let (pin, good) = bob.state(|st| (st.contacts[&pc.id].peer.pin.clone().unwrap(), st.contacts[&pc.id].rec.card.clone())).await;
    let node = phone.node().await;
    bob.state(|st| {
        // Numéro énorme, liste de la vraie racine recopiée : la carte n'est pas crue, la suite passera.
        let freeze = forge(&identity, &good, u64::MAX - 1, &AccountExtra { root: pin.root.clone(), list: pin.list.clone() });
        let _ = st.learn_card(&freeze, None, true, None);
        assert_ne!(st.contacts[&pc.id].card.revision, u64::MAX - 1);
        // La bonne racine annoncée, mais une liste signée par une autre.
        let mut wrong = list(&thief_root, u64::MAX - 1);
        wrong.root = pin.root.clone();
        assert!(st.learn_card(&forge(&identity, &good, u64::MAX - 1, &wrong), None, true, None).is_err());
        // La vraie liste d'avant, rejouée.
        let c = &st.contacts[&pc.id];
        assert_eq!((c.peer.pin.as_ref(), c.rec.key_changed), (Some(&pin), false));
        assert!(!st.by_node.contains_key(&thief.node_id) && st.by_node.contains_key(&node));
        // Une autre racine : alerte, sans rien adopter ni bloquer (sinon le voleur couperait la conversation à volonté).
        assert!(st.learn_card(&forge(&identity, &good, u64::MAX - 1, &list(&thief_root, u64::MAX - 1)), None, true, None).is_err());
        let c = &st.contacts[&pc.id];
        assert_eq!((c.peer.pin.as_ref(), c.rec.key_changed, c.node), (Some(&pin), false, main));
        assert_ne!(c.card.profile.display_name, "Fausse Alice");
    })
    .await;
    // Les mots comparés sont ceux de la vraie Alice : revérifier ne fait pas entrer la fausse racine.
    assert_eq!(bob.call("getVerificationWords", json!({ "userId": pc.id })).await, pc.call("getVerificationWords", json!({ "userId": bob.id })).await);
    bob.call("reverifyUser", json!({ "userId": pc.id, "wordsConfirmed": true })).await;
    bob.state(|st| assert_eq!(st.contacts[&pc.id].peer.pin.as_ref(), Some(&pin))).await;
    // Et la vraie liste suivante est acceptée.
    pc.call("removeDevice", json!({ "deviceId": hex::encode(node) })).await;
    until("retrait appris malgré les faux", || async { bob.state(|st| st.contacts[&pc.id].peer.devices.is_empty()).await }).await;
    // La liste d'avant, avec le téléphone, ne revient pas.
    bob.state(|st| {
        let _ = st.learn_card(&good, None, true, None);
        assert!(st.contacts[&pc.id].peer.devices.is_empty() && !st.by_node.contains_key(&node));
    })
    .await;
    bob.say(&dm, "toujours là").await;
    until("on se parle", || async { pc.has(&dm, "toujours là").await }).await;
}

/// La clé d'identité volée, sans aucun autre appareil au compte : ses messages ne passent pas, même sans se
/// présenter (avant la 1.1.0, ils passaient tant qu'aucune carte ne trahissait le nouvel appareil).
#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_identity_alone_cannot_write() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let identity = pc.state(|st| st.identity.clone()).await;
    let secret = [5; 32];
    let (device, _) = DeviceKeyPair::generate(&identity, &secret);
    let node = *device.node_id();
    bob.state(|st| {
        let bundle = st.device.prekey_bundle(&st.identity);
        let mut s = declined_crypto::Session::initiate(&identity, &device, &bundle).unwrap();
        let p = AppPayload::Typing { scope: Scope { space: dm.clone(), chan: dm.clone() } };
        let ct = s.encrypt(&encode(&p).unwrap(), PAIR_AD).unwrap();
        assert_eq!(st.receive(node, &ct).unwrap_err().0, social::LATER);
        // Au nom de l'appareil principal, dont le certificat est public : sans sa clé réseau, la session est
        // refusée dès l'arrivée.
        let main = st.contacts[&pc.id].node;
        let ct = declined_crypto::Session::initiate(&identity, &device, &bundle).unwrap().encrypt(&encode(&p).unwrap(), PAIR_AD).unwrap();
        assert!(st.receive(main, &ct).is_err());
    })
    .await;
}

/// Refus, mauvais mots, code expiré, code photographié puis utilisé par un autre : rien n'est envoyé.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_leaves_without_the_right_confirmation() {
    let pc = Pc::new("alice").await;
    assert_eq!(pc.try_call("startDeviceLink", json!({ "password": "pas le bon" })).await.unwrap_err(), "wrong_password");
    let code = pc.call("startDeviceLink", json!({ "password": PW })).await["code"].clone();
    let ask = |name: &str| json!({ "code": code, "deviceName": name, "password": PW });
    // Quelqu'un a photographié l'écran et arrive le premier.
    let (thief, phone) = (Pc::bare().await, Pc::bare().await);
    let (r, ()) = tokio::join!(thief.try_call("joinAccount", ask("Pixel")), async {
        until("le voleur attend", || async { phase(&pc).await == "confirm" }).await;
        // Le vrai téléphone trouve le code déjà utilisé et le dit ; il ne montre aucun mot.
        let e = phone.try_call("joinAccount", ask("Pixel")).await.unwrap_err();
        assert!(e.contains("déjà servi"), "{e}");
        assert!(state(&phone).await["words"].as_array().unwrap().is_empty());
        pc.call("confirmDeviceLink", json!({ "accept": false })).await;
    });
    assert_eq!(r.unwrap_err(), link::REFUSED);
    for p in [&thief, &phone] {
        assert_eq!(p.call("getAppState", json!({})).await["phase"], "no_vault");
        assert!(!p.dir.path().join("data").exists());
    }
    assert!(pc.state(|st| st.account.is_none()).await, "aucune racine, aucune liste : comme si rien n'avait eu lieu");
    until("échec affiché", || async { phase(&pc).await == "failed" }).await;
    // Le même code ne ressert pas, ni un code annulé, ni un texte abîmé.
    assert!(phone.try_call("joinAccount", ask("Pixel")).await.is_err());
    let second = pc.call("startDeviceLink", json!({ "password": PW })).await["code"].clone();
    pc.call("cancelDeviceLink", json!({})).await;
    assert!(phone.try_call("joinAccount", json!({ "code": second, "deviceName": "x", "password": PW })).await.is_err());
    assert!(phone.try_call("joinAccount", json!({ "code": &code.as_str().unwrap()[..80], "deviceName": "x", "password": PW })).await.is_err());
    assert_eq!(pc.devices().await.len(), 1);
}

/// Coupure en plein envoi : le nouvel appareil n'a rien, et le principal retire ce qu'il avait préparé.
#[tokio::test(flavor = "multi_thread")]
async fn a_cut_leaves_no_half_account() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    befriend(&pc, &bob).await;
    // De quoi remplir plusieurs morceaux.
    pc.state(|st| (0..120u8).for_each(|i| st.store.put_record("mysticker", &format!("{i:03}"), &stickers::MySticker { name: "x".into(), at: 0, bytes: vec![i; 400_000] }).unwrap())).await;
    let code = pc.call("startDeviceLink", json!({ "password": PW })).await["code"].clone();
    let phone = Pc::bare().await;
    let mut rx = phone.app.subscribe();
    let (r, ()) = tokio::join!(phone.try_call("joinAccount", json!({ "code": code, "deviceName": "Pixel", "password": PW })), async {
        until("mots", || async { phase(&pc).await == "confirm" }).await;
        pc.call("confirmDeviceLink", json!({ "accept": true })).await;
        // Dès le premier morceau reçu, sans attendre une horloge : l'envoi est bien au milieu.
        while !matches!(rx.recv().await, Ok(CoreEvent::DeviceLink { link: Some(l) }) if l.phase == "sending" && l.progress > 0.0) {}
        phone.call("cancelJoin", json!({})).await;
    });
    assert!(r.is_err());
    assert_eq!(phone.call("getAppState", json!({})).await["phase"], "no_vault");
    until("retiré", || async { phase(&pc).await == "failed" && pc.devices().await.len() == 1 }).await;
    // Bob n'a jamais entendu parler de cet appareil.
    assert!(bob.state(|st| st.contacts[&pc.id].peer.devices.is_empty()).await);
    assert!(!bob.saw(|e| e["text"].as_str().is_some_and(|t| t.contains("nouvel appareil"))));
    // Et on peut recommencer.
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
}

/// Ce que reçoit un nouvel appareil : ni racine, ni session, ni jeton, ni clé d'un autre appareil.
#[tokio::test(flavor = "multi_thread")]
async fn secrets_of_the_main_device_never_travel() {
    let r = relay().await;
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    pc.call("addRelay", json!({ "ticket": r.ticket(), "label": "Maison" })).await;
    bob.call("addRelay", json!({ "ticket": r.ticket(), "label": "Maison" })).await;
    let dm = befriend(&pc, &bob).await;
    pc.say(&dm, "bonjour").await;
    until("boîtes connues", || async { pc.state(|st| st.contacts[&bob.id].rec.mailbox.is_some() && st.contacts[&bob.id].rec.my_token.is_some()).await }).await;
    let phone = link(&pc, "Pixel").await;
    let secrets: Vec<Vec<u8>> = pc
        .state(|st| {
            let a = st.account.as_ref().unwrap();
            let c = &st.contacts[&bob.id];
            vec![a.root.as_ref().unwrap().to_secret_bytes().expose()[..32].to_vec(), a.root.as_ref().unwrap().to_secret_bytes().expose()[32..].to_vec(), c.rec.my_token.unwrap().to_vec(), c.rec.mailbox.as_ref().unwrap().secret.to_vec()]
        })
        .await;
    let mine = pc.app.engine().unwrap().device_secret;
    // Tout ce que le téléphone a dans son coffre, en clair.
    let all = phone
        .state(|st| {
            let mut v: Vec<u8> = Vec::new();
            for k in ["identity", "device_secret", "device", "account", "root", "relays", "card", "settings", "gifts"] {
                v.extend(st.store.raw(k).unwrap_or_default());
            }
            for k in ["contact", "peer", "own", "gone", "session", "outbox", "reg", "invite", "persona", "mylease"] {
                v.extend(st.store.raw_records(k).concat());
            }
            v
        })
        .await;
    assert!(all.len() > 10_000);
    for s in secrets.iter().map(Vec::as_slice).chain([&mine[..]]) {
        assert!(!all.windows(s.len()).any(|w| w == s));
    }
    // Aucune session en deux exemplaires : les repères de l'un et de l'autre n'ont rien en commun.
    let tags = |st: &mut State| st.sessions.iter().flat_map(|(n, b)| b.list.iter().map(|s| (*n, s.handshake_id()))).collect::<std::collections::BTreeSet<_>>();
    let (a, b) = (pc.state(tags).await, phone.state(tags).await);
    assert!(!a.is_empty() && !b.is_empty());
    let bobs = bob.node().await;
    let with_bob = |s: &std::collections::BTreeSet<(NodeId, [u8; 16])>| s.iter().filter(|x| x.0 == bobs).cloned().collect::<std::collections::BTreeSet<_>>();
    assert!(with_bob(&a).is_disjoint(&with_bob(&b)));
    // Le téléphone a obtenu sa propre boîte, sur le relais du PC, avec ses propres jetons.
    until("sa boîte", || async { phone.state(|st| st.relays.iter().any(|r| r.mailbox.is_some())).await }).await;
    let boxes = (pc.state(|st| st.relays[0].mailbox.clone().unwrap().mailbox).await, phone.state(|st| st.relays[0].mailbox.clone().unwrap().mailbox).await);
    assert_ne!(boxes.0, boxes.1);
    settled(&pc, &phone, &bob).await;
    until("jetons distincts", || async {
        let n = phone.node().await;
        bob.state(|st| { let c = &st.contacts[&pc.id]; c.peer.device(&n).is_some_and(|d| d.my_token.is_some() && d.my_token != c.rec.my_token && d.mailbox.as_ref().map(|m| m.mailbox_id) == Some(boxes.1)) }).await
    })
    .await;
    // Tout le monde éteint sauf Bob : chaque appareil trouve sa copie dans SA boîte.
    for p in [&pc, &phone, &bob] {
        p.app.engine().unwrap().check_mailbox().await.unwrap();
    }
    pc.lock().await;
    phone.lock().await;
    bob.say(&dm, "pour les deux").await;
    until("déposé pour chacun", || async { bob.state(|st| { let q: Vec<_> = st.outbox.iter().filter(|(k, _)| uid_of(k) == pc.id).collect(); q.len() == 2 && q.iter().all(|(_, q)| q.iter().all(|i| i.deposited.is_some())) }).await }).await;
    bob.lock().await;
    phone.unlock().await;
    until("le téléphone relève", || async { phone.has(&dm, "pour les deux").await }).await;
    phone.lock().await;
    pc.unlock().await;
    until("le PC relève", || async { pc.has(&dm, "pour les deux").await }).await;
}

/// Un téléphone volé garde ses jetons : un dépôt au nom de l'appareil principal est reconnu et ignoré.
#[tokio::test(flavor = "multi_thread")]
async fn a_deposit_speaks_only_for_the_device_that_got_the_token() {
    let r = relay().await;
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    bob.call("addRelay", json!({ "ticket": r.ticket(), "label": "Maison" })).await;
    let dm = befriend(&bob, &pc).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    until("jeton du téléphone", || async { phone.state(|st| st.contacts[&bob.id].rec.mailbox.is_some()).await }).await;
    bob.app.engine().unwrap().check_mailbox().await.unwrap();
    let main = pc.node().await;
    let (mb, items) = phone
        .state(|st| {
            let p = encode(&AppPayload::Typing { scope: Scope { space: dm.clone(), chan: dm.clone() } }).unwrap();
            (st.contacts[&bob.id].rec.mailbox.clone().unwrap(), vec![st.encrypt_for(&bob.id, &p).unwrap().1])
        })
        .await;
    bob.lock().await;
    let boxes = mailbox::Depositors::new(None);
    boxes.deposit(&mb, Envelope { id: [9; 16], wants_ack: true, from_node: main, items, filler: Vec::new() }).await.unwrap();
    bob.unlock().await;
    bob.app.engine().unwrap().check_mailbox().await.unwrap();
    assert!(bob.state(|st| st.store.get_record::<i64>("envelope", &hex::encode([9u8; 16])).unwrap().is_none()).await);
}

/// Ça sonne partout ; répondu sur l'un, l'autre se tait. Reprendre l'appel sur l'autre appareil fait quitter le
/// premier, et l'ami n'entend jamais deux fois la même personne.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_rings_everywhere_and_moves_from_one_device_to_the_other() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    let ringing = |e: &Value| e["type"] == "call.incoming" && e["fromUserId"] == bob.id.as_str();
    let silent = |e: &Value| e["type"] == "call.incoming" && e["fromUserId"] == "";
    bob.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    until("ça sonne sur les deux", || async { pc.saw(ringing) && phone.saw(ringing) }).await;
    phone.call("acceptCall", json!({ "dmId": dm })).await;
    until("le PC se tait", || async { pc.saw(silent) }).await;
    let heard = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let h = heard.clone();
    bob.app.engine().unwrap().hub.lock().unwrap().sink = Some(Arc::new(move |f| h.lock().unwrap().push(f)));
    let rt = tokio::runtime::Handle::current();
    let voice = |who: &str| [&[0u8, 0][..], &[1; 8], who.as_bytes()].concat();
    let hears = |text: &str| heard.lock().unwrap().iter().any(|f| f.ends_with(text.as_bytes()));
    until("la voix du téléphone", || async {
        phone.app.engine().unwrap().hub.lock().unwrap().send(&voice("téléphone"), &rt);
        hears("téléphone")
    })
    .await;
    // Le PC reprend l'appel.
    pc.call("joinVoice", json!({ "channelId": dm })).await;
    until("le téléphone a quitté", || async { phone.state(|st| st.voice.mine.is_none()).await }).await;
    until("la voix du PC", || async {
        pc.app.engine().unwrap().hub.lock().unwrap().send(&voice("ordinateur"), &rt);
        hears("ordinateur")
    })
    .await;
    let main = pc.node().await;
    until("une seule Alice", || async { bob.state(|st| { let r = &st.voice.rooms[&dm]; r.len() == 2 && r[&pc.id].node == main }).await }).await;
    // Le téléphone montre qu'elle y est, sur l'autre appareil.
    until("vu du téléphone", || async { phone.state(|st| st.voice.rooms.get(&dm).is_some_and(|r| r.contains_key(&pc.id))).await }).await;
    pc.call("leaveVoice", json!({})).await;
    bob.call("leaveVoice", json!({})).await;
    until("fini partout", || async { phone.state(|st| st.voice.rooms.is_empty()).await && bob.state(|st| st.voice.rooms.is_empty()).await }).await;
    // Refusé sur l'un, refusé partout.
    pc.clear();
    bob.call("startDmCall", json!({ "dmId": dm, "video": false })).await;
    until("ça sonne encore", || async { pc.saw(ringing) }).await;
    until("sur le téléphone aussi", || async { phone.state(|st| st.voice.ringing.contains_key(&dm)).await }).await;
    pc.call("declineCall", json!({ "dmId": dm })).await;
    until("le téléphone se tait", || async { phone.state(|st| st.voice.ringing.is_empty()).await }).await;
}

/// Panique sur le téléphone : le PC, l'ami, et l'ami resté en 1.0.6 que seul le PC peut prévenir.
#[tokio::test(flavor = "multi_thread")]
async fn a_panic_on_one_device_erases_them_all() {
    let (pc, bob, old) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("carol").await);
    old.state(|st| st.as_1_0_6 = true).await;
    let (db, dc) = (befriend(&pc, &bob).await, befriend(&pc, &old).await);
    pc.say(&db, "secret").await;
    pc.say(&dc, "secret aussi").await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    until("reçus", || async { bob.has(&db, "secret").await && old.has(&dc, "secret aussi").await }).await;
    phone.call("panic", json!({})).await;
    until("le PC aussi", || async { pc.call("getAppState", json!({})).await["phase"] == "no_vault" && !pc.dir.path().join("data").exists() }).await;
    until("chez les amis", || async { bob.texts(&db).await.is_empty() && old.texts(&dc).await.is_empty() }).await;
    assert_eq!(old.user(&pc.id).await["displayName"], "Compte effacé");
}

/// « Effacer mes messages » et une lecture unique valent pour tous mes appareils.
#[tokio::test(flavor = "multi_thread")]
async fn erasing_and_reading_once_count_for_all_my_devices() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    let id = bob.call("sendMessage", json!({ "channelId": dm, "content": "une seule fois", "filePaths": [], "once": true })).await["id"].clone();
    until("arrivé des deux côtés", || async { pc.messages(&dm).await.len() == 1 && phone.messages(&dm).await.len() == 1 }).await;
    let m = phone.call("openOnce", json!({ "channelId": dm, "messageId": id })).await;
    assert_eq!(m["content"], "une seule fois");
    until("fermé sur le PC", || async { pc.messages(&dm).await[0]["once"] == "opened" }).await;
    assert!(pc.try_call("openOnce", json!({ "channelId": dm, "messageId": id })).await.is_err());
    pc.say(&dm, "à oublier").await;
    phone.say(&dm, "à oublier aussi").await;
    until("partout", || async { bob.has(&dm, "à oublier aussi").await && bob.has(&dm, "à oublier").await && phone.has(&dm, "à oublier").await && pc.has(&dm, "à oublier aussi").await }).await;
    phone.call("wipeMyMessages", json!({ "spaceId": dm })).await;
    let none = |t: Vec<String>| !t.iter().any(|x| x.starts_with("à oublier"));
    until("effacés partout", || async { none(pc.texts(&dm).await) && none(phone.texts(&dm).await) && none(bob.texts(&dm).await) }).await;
    // Un message écrit juste après, depuis l'autre appareil, n'est pas pris pour un ancien.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    pc.say(&dm, "on repart").await;
    until("reçu", || async { bob.has(&dm, "on repart").await }).await;
}

/// Perte du PC : le fichier de secours rend l'appareil principal, racine comprise. Un appareil retiré depuis la
/// sauvegarde ne revient pas avec elle, et un téléphone encore là apprend qu'il ne fait plus partie du compte.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_brings_back_the_main_device_and_its_root() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    let file = bob.dir.path().join("secours.declined-backup");
    let ask = json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "includeMessages": true });
    assert!(phone.try_call("exportBackup", ask.clone()).await.is_err(), "il n'aurait pas la racine");
    pc.call("exportBackup", ask).await;
    let (root, node) = (pc.state(|st| st.account.as_ref().unwrap().root_public.clone()).await, phone.node().await);
    pc.lock().await;
    let n = Pc::bare().await;
    n.call("importBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "newPassword": PW })).await;
    n.state(|st| {
        let a = st.account.as_ref().unwrap();
        assert!(a.root.is_some() && a.root_public == root && a.list.devices.len() == 1 && a.others.is_empty());
    })
    .await;
    // Bob est alerté comme avant (nouvelles clés), mais la racine est la même : une fois les mots comparés, tout va.
    until("alerte", || async { bob.user(&pc.id).await["keyChanged"] == true }).await;
    bob.call("reverifyUser", json!({ "userId": pc.id, "wordsConfirmed": true })).await;
    until("le téléphone n'est plus de la liste", || async { bob.state(|st| !st.by_node.contains_key(&node) && st.contacts[&pc.id].peer.pin.as_ref().is_some_and(|p| p.root == root)).await }).await;
    bob.say(&dm, "re").await;
    until("reçu", || async { n.has(&dm, "re").await }).await;
    until("le téléphone le sait", || async { phone.state(|st| st.account.as_ref().unwrap().detached || st.account.as_ref().unwrap().refused).await }).await;
    assert_eq!(phone.call("getAppState", json!({})).await["phase"], "unlocked", "il garde ce qu'il a");
    assert!(phone.devices().await.iter().any(|d| d["this"] == true && d["detached"] == true && d["main"] == false));
}

/// Restauré sur un PC dont l'horloge retarde : ses listes seraient toujours « plus anciennes ». Un ami le lui dit et il
/// repart au-dessus. Un ami malveillant ne peut pas en profiter pour épuiser les numéros.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_lags_behind_catches_up() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    // Bob a vu une liste d'un an en avance.
    let ahead = now_ms() as u64 + 365 * 86_400_000;
    bob.state(|st| st.contacts.get_mut(&pc.id).unwrap().peer.pin.as_mut().unwrap().version = ahead).await;
    pc.call("removeDevice", json!({ "deviceId": hex::encode(phone.node().await) })).await;
    until("retrait accepté quand même", || async { bob.state(|st| st.contacts[&pc.id].peer.devices.is_empty()).await }).await;
    let v = pc.state(|st| st.account.as_ref().unwrap().list.version).await;
    assert!(v > ahead);
    pc.state(|st| {
        let node = st.contacts[&bob.id].node;
        st.handle(&bob.id, node, &encode(&AppPayload::ListSeen(u64::MAX)).unwrap()).unwrap();
        assert_eq!(st.account.as_ref().unwrap().list.version, v);
    })
    .await;
}

/// Un compte qui n'ajoute jamais d'appareil : même carte, mêmes files, aucun message nouveau.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_with_one_device_changes_nothing() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    pc.say(&dm, "salut").await;
    until("reçu", || async { bob.has(&dm, "salut").await }).await;
    for p in [&pc, &bob] {
        p.state(|st| {
            assert!(st.account.is_none() && st.store.raw_records("peer").is_empty() && st.store.raw("account").is_none());
            assert_eq!(decode::<Card>(&st.my_card.body).map(|c| encode(&c).unwrap()).unwrap(), st.my_card.body, "aucun octet à la suite");
            assert!(st.outbox.keys().all(|k| !k.contains('#')));
        })
        .await;
    }
    assert_eq!(pc.devices().await, [json!({ "id": hex::encode(pc.node().await), "name": "", "main": true, "this": true, "online": true, "lastSeen": null, "pending": false, "detached": false })]);
}

/// Deux appareils écrivent en même temps au nom de la même personne, et l'horloge du téléphone est fausse :
/// chaque compteur reste croissant, et le choix fait en dernier gagne.
#[tokio::test(flavor = "multi_thread")]
async fn counters_survive_two_writers_and_a_wrong_clock() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    bob.say(&dm, "salut").await;
    until("reçu partout", || async { phone.has(&dm, "salut").await && pc.has(&dm, "salut").await }).await;
    // Le téléphone avance d'un an.
    let year = 365 * 86_400_000u64;
    phone.state(|st| st.account.as_mut().unwrap().clock += year).await;
    phone.call("setDmEphemeral", json!({ "dmId": dm, "seconds": 3600 })).await;
    let eph = |p: &Pc| { let (p, dm) = (p.app.clone(), dm.clone()); async move { p.dispatch("listDms", json!({})).await.unwrap().as_array().unwrap().iter().find(|d| d["id"] == dm.as_str()).unwrap()["ephemeralSeconds"].clone() } };
    until("réglé partout", || async { eph(&bob).await == 3600 && eph(&pc).await == 3600 }).await;
    // La commande suivante, du PC à la bonne heure, l'emporte quand même : son horloge a rattrapé l'autre.
    until("horloges d'accord", || async { pc.state(|st| st.account.as_ref().unwrap().clock > now_ms() as u64 + year / 2).await }).await;
    pc.call("setDmEphemeral", json!({ "dmId": dm, "seconds": null })).await;
    until("annulé partout", || async { eph(&bob).await.is_null() && eph(&phone).await.is_null() }).await;
    // Un registre daté de plus de dix ans d'avance est refusé : il figerait ce choix pour toujours.
    pc.state(|st| {
        let via = st.other_nodes()[0];
        let before = st.profile.display_name.clone();
        let value = encode(&(Profile { display_name: "Figé".into(), ..st.profile.clone() }, st.my_extra.clone())).unwrap();
        let m = OwnMsg::Regs(vec![declined_proto::account::Reg { key: "profile".into(), at: u64::MAX, value }]);
        st.handle(&st.me.clone(), via, &encode(&AppPayload::Own(encode(&m).unwrap())).unwrap()).unwrap();
        assert_eq!(st.profile.display_name, before);
    })
    .await;
    // Baux : les deux prolongent, le numéro ne recule jamais chez Bob.
    let seq = |p: &Pc| { let e = p.app.engine().unwrap(); let id = bob.id.clone(); async move { e.st.lock().await.my_leases[&id].seq } };
    let before = seq(&pc).await.max(seq(&phone).await);
    for p in [&phone, &pc, &phone] {
        let old = seq(&pc).await.max(seq(&phone).await);
        p.state(|st| {
            let g = st.my_leases.get_mut(&bob.id).unwrap();
            g.issued_at = 0; // comme si une demi-journée avait passé
            st.ensure_lease(&bob.id);
        })
        .await;
        until("même numéro des deux côtés", || async { seq(&pc).await == seq(&phone).await && seq(&pc).await > old }).await;
    }
    let last = seq(&pc).await;
    assert!(last >= before + 3);
    until("bob a le dernier", || async { bob.state(|st| st.leases.values().filter(|l| l.author == pc.id).map(|l| l.seq).max()).await == Some(last + 1) }).await;
}

/// Un appareil ajouté (ou volé) ne peut pas tout : ni donner des ordres réservés au principal, ni faire écrire
/// au nom de quelqu'un d'autre, ni faire porter n'importe quoi aux amis.
#[tokio::test(flavor = "multi_thread")]
async fn an_added_device_has_no_more_power_than_it_should() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    bob.say(&dm, "de bob").await;
    until("reçu", || async { phone.has(&dm, "de bob").await && pc.has(&dm, "de bob").await }).await;
    let theirs = phone.state(|st| { let id = st.log(&dm).messages().next().unwrap().id.clone(); let row = st.store.load_channel_op(&dm, &id).unwrap().unwrap(); st.open_op(&row).unwrap().body }).await;
    pc.state(|st| {
        let (me, via) = (st.me.clone(), st.other_nodes()[0]);
        let list = st.account.as_ref().unwrap().list.clone();
        let scope = Scope { space: dm.clone(), chan: dm.clone() };
        let send = |p: AppPayload| OwnMsg::Sent { payload: encode(&p).unwrap(), to: vec![bob.id.clone()] };
        for m in [
            OwnMsg::Removed { list: list.to_bytes() },
            OwnMsg::Relayed { from: bob.id.clone(), payload: encode(&AppPayload::FriendRemove).unwrap() },
            OwnMsg::Gift("declined-relais:x".into()),
            send(AppPayload::DmOps { scope: scope.clone(), ops: vec![theirs.clone()] }),
            send(AppPayload::Hello { card: st.my_card.clone(), build: Default::default() }),
            send(AppPayload::Mailbox(None)),
            OwnMsg::History(encode(&AppPayload::FriendRemove).unwrap()),
        ] {
            let p = encode(&AppPayload::Own(encode(&m).unwrap())).unwrap();
            assert!(st.handle(&me, via, &p).is_err(), "{m:?}");
        }
        // Un appareil hors de ma liste, avec ma propre clé d'identité.
        let p = encode(&AppPayload::Own(encode(&OwnMsg::Leave).unwrap())).unwrap();
        assert_eq!(st.handle(&me, [3; 32], &p).unwrap_err().0, social::LATER);
        // Un ami qui se fait passer pour un de mes appareils.
        assert!(st.handle(&bob.id, st.contacts[&bob.id].node, &p).is_err());
        assert_eq!(st.account.as_ref().unwrap().list, list);
        assert_eq!(st.contacts[&bob.id].rec.rel, Relationship::Friend);
        assert!(st.erase.is_none() && st.dest(&device_addr(&me, &via)).is_some());
    })
    .await;
}

/// Le téléphone s'en va de lui-même : effacé chez lui, retiré de la liste, les conversations restent ailleurs.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_can_leave_by_itself() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    phone.say(&dm, "je reste chez les autres").await;
    until("reçu", || async { pc.has(&dm, "je reste chez les autres").await && bob.has(&dm, "je reste chez les autres").await }).await;
    assert!(pc.try_call("leaveAccount", json!({ "password": PW })).await.is_err());
    phone.call("leaveAccount", json!({ "password": PW })).await;
    until("effacé", || async { phone.call("getAppState", json!({})).await["phase"] == "no_vault" }).await;
    until("retiré", || async { pc.devices().await.len() == 1 && bob.state(|st| st.contacts[&pc.id].peer.devices.is_empty()).await }).await;
    assert!(pc.has(&dm, "je reste chez les autres").await && bob.has(&dm, "je reste chez les autres").await);
}

/// Dans un serveur : écrit sur le téléphone, signé par la même personne, une seule fois chez tous. Quitté sur
/// l'un, quitté sur l'autre, et il ne revient pas.
#[tokio::test(flavor = "multi_thread")]
async fn servers_follow_on_both_devices() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let s = bob.call("createServer", json!({ "name": "Chez Bob", "template": "gaming" })).await;
    let sid = s["id"].as_str().unwrap().to_string();
    let chan = s["channels"].as_array().unwrap().iter().find(|c| c["kind"] == "text").unwrap()["id"].as_str().unwrap().to_string();
    let inv = bob.call("createServerInvite", json!({ "serverId": sid, "maxUses": 1, "expiresInSeconds": 600 })).await;
    pc.call("joinServer", json!({ "code": inv["code"], "wordsConfirmed": true })).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    phone.say(&chan, "depuis le téléphone").await;
    until("bob et le PC", || async { bob.has(&chan, "depuis le téléphone").await && pc.has(&chan, "depuis le téléphone").await }).await;
    // Deux changements simultanés du même auteur, sur deux appareils.
    tokio::join!(pc.say(&chan, "a"), phone.say(&chan, "b"));
    until("même ordre partout", || async { let t = bob.texts(&chan).await; t.len() == 3 && pc.texts(&chan).await == t && phone.texts(&chan).await == t }).await;
    pc.call("setServerMuted", json!({ "serverId": sid, "muted": true, "seconds": null })).await;
    until("muet aussi", || async { phone.call("listServers", json!({})).await[0]["muted"] == true }).await;
    pc.lock().await;
    phone.call("leaveServer", json!({ "serverId": sid })).await;
    pc.unlock().await;
    until("quitté sur le PC", || async { pc.call("listServers", json!({})).await.as_array().unwrap().is_empty() }).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(phone.call("listServers", json!({})).await.as_array().unwrap().is_empty(), "il ne revient pas par l'autre appareil");
}

/// Un code n'est connu que de l'appareil qui l'a fait : mes autres appareils ne répondent pas « code inconnu » à sa
/// place, et un ami qui a lui aussi deux appareils entre du premier coup.
#[tokio::test(flavor = "multi_thread")]
async fn a_friend_with_a_code_is_not_turned_away_by_my_phone() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    for n in 0..4 {
        let s = pc.call("createServer", json!({ "name": format!("Bande {n}"), "template": "none" })).await;
        let inv = pc.call("createServerInvite", json!({ "serverId": s["id"], "maxUses": 1, "expiresInSeconds": 600 })).await;
        bob.call("previewInvite", json!({ "code": inv["code"] })).await;
        assert_eq!(bob.call("joinServer", json!({ "code": inv["code"], "wordsConfirmed": true })).await["id"], s["id"]);
    }
    // Amitié refaite avec un code neuf.
    pc.call("removeFriend", json!({ "userId": bob.id })).await;
    let code = pc.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    until("plus amis", || async { bob.call("getUser", json!({ "userId": pc.id })).await["relationship"] == "none" }).await;
    bob.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    until("demande arrivée", || async { pc.call("getUser", json!({ "userId": bob.id })).await["relationship"] == "pending_in" }).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(bob.call("getUser", json!({ "userId": pc.id })).await["relationship"], "pending_out", "le téléphone n'a rien refusé");
}

/// Trois appareils : les deux ajoutés se trouvent et restent d'accord même si le principal est éteint.
#[tokio::test(flavor = "multi_thread")]
async fn added_devices_know_each_other() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    let laptop = link(&pc, "Portable").await;
    settled(&pc, &phone, &bob).await;
    settled(&pc, &laptop, &bob).await;
    until("le téléphone voit le portable", || async { phone.devices().await.iter().any(|d| d["name"] == "Portable" && d["online"] == true) }).await;
    pc.lock().await;
    phone.say(&dm, "sans le PC").await;
    until("chez Bob et sur le portable", || async { bob.has(&dm, "sans le PC").await && laptop.has(&dm, "sans le PC").await }).await;
    phone.call("setUserNote", json!({ "userId": bob.id, "note": "par le téléphone" })).await;
    until("note", || async { laptop.user(&bob.id).await["note"] == "par le téléphone" }).await;
    pc.unlock().await;
    until("le PC rattrape", || async { pc.has(&dm, "sans le PC").await && pc.user(&bob.id).await["note"] == "par le téléphone" }).await;
    // Retirer l'un ne touche pas l'autre.
    pc.call("removeDevice", json!({ "deviceId": hex::encode(phone.node().await) })).await;
    until("téléphone effacé", || async { phone.call("getAppState", json!({})).await["phase"] == "no_vault" }).await;
    until("le portable l'oublie", || async { laptop.devices().await.len() == 2 }).await;
    laptop.say(&dm, "encore moi").await;
    until("reçu", || async { bob.has(&dm, "encore moi").await && pc.has(&dm, "encore moi").await }).await;
}

/// Un fichier d'avant l'ajout se prend chez mon autre appareil ; un fichier écrit sur le téléphone arrive aussi à
/// l'ami resté en 1.0.6, servi par le PC.
#[tokio::test(flavor = "multi_thread")]
async fn files_follow_too() {
    let (pc, bob, old) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("carol").await);
    old.state(|st| st.as_1_0_6 = true).await;
    let (db, dc) = (befriend(&pc, &bob).await, befriend(&pc, &old).await);
    let file = |name: &str, seed: u8| {
        let p = pc.dir.path().join(name);
        std::fs::write(&p, (0..1_500_000u32).map(|i| (i % 251) as u8 ^ seed).collect::<Vec<_>>()).unwrap();
        p.to_str().unwrap().to_string()
    };
    let ready = |p: &Pc, chan: &str, n: usize| {
        let (app, chan) = (p.app.clone(), chan.to_string());
        async move {
            let v = app.dispatch("listMessages", json!({ "channelId": chan, "limit": 100 })).await.unwrap_or_default();
            v["messages"].as_array().is_some_and(|m| m.iter().filter(|m| m["attachments"][0]["state"] == "available").count() == n)
        }
    };
    bob.call("sendMessage", json!({ "channelId": db, "content": "", "filePaths": [file("avant.bin", 1)] })).await;
    until("reçu sur le PC", || ready(&pc, &db, 1)).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    bob.lock().await;
    until("pris chez le PC, Bob éteint", || ready(&phone, &db, 1)).await;
    bob.unlock().await;
    let out = phone.dir.path().join("sorti.bin");
    let id = phone.messages(&db).await[0]["attachments"][0]["id"].clone();
    phone.call("saveAttachment", json!({ "attachmentId": id, "path": out.to_str().unwrap() })).await;
    assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(pc.dir.path().join("avant.bin")).unwrap());
    phone.call("sendMessage", json!({ "channelId": dc, "content": "", "filePaths": [file("vieux.bin", 2)] })).await;
    until("chez l'ami en 1.0.6", || ready(&old, &dc, 1)).await;
    phone.call("sendMessage", json!({ "channelId": db, "content": "", "filePaths": [file("neuf.bin", 3)] })).await;
    until("chez Bob et sur le PC", || async { ready(&bob, &db, 2).await && ready(&pc, &db, 2).await }).await;
}

/// Mot de passe de contrainte tapé sur le PC : le téléphone s'efface aussi, et l'ami.
#[tokio::test(flavor = "multi_thread")]
async fn duress_on_the_pc_reaches_the_phone() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    pc.say(&dm, "secret").await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    until("reçu", || async { bob.has(&dm, "secret").await && phone.has(&dm, "secret").await }).await;
    pc.call("setDuressPassword", json!({ "current": PW, "duress": "sous la menace", "username": "vide", "displayName": "Vide" })).await;
    pc.lock().await;
    pc.call("unlock", json!({ "password": "sous la menace" })).await;
    assert_eq!(pc.call("getMe", json!({})).await["displayName"], "Vide");
    assert_eq!(pc.devices().await.len(), 1);
    until("téléphone effacé", || async { phone.call("getAppState", json!({})).await["phase"] == "no_vault" }).await;
    until("chez Bob", || async { bob.texts(&dm).await.is_empty() }).await;
}

/// Bloquer, accepter, retirer : fait sur l'un, vrai sur l'autre, et chez l'ami.
#[tokio::test(flavor = "multi_thread")]
async fn friendships_follow() {
    let (pc, bob, carol) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("carol").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    // Une demande reçue par le PC, acceptée sur le téléphone.
    let code = pc.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    carol.call("previewInvite", json!({ "code": code })).await;
    carol.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    until("vue sur le téléphone", || async { phone.user(&carol.id).await["relationship"] == "pending_in" }).await;
    assert_eq!(phone.call("getVerificationWords", json!({ "userId": carol.id })).await, carol.call("getVerificationWords", json!({ "userId": pc.id })).await);
    phone.call("acceptFriendRequest", json!({ "userId": carol.id, "wordsConfirmed": true })).await;
    until("amis partout", || async { carol.user(&pc.id).await["relationship"] == "friend" && pc.user(&carol.id).await["relationship"] == "friend" }).await;
    // Bloqué sur le téléphone pendant que le PC dort.
    pc.lock().await;
    phone.call("blockUser", json!({ "userId": bob.id })).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    pc.unlock().await;
    until("bloqué sur le PC", || async { pc.user(&bob.id).await["relationship"] == "blocked" }).await;
    bob.say(&dm, "tu m'entends ?").await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!pc.has(&dm, "tu m'entends ?").await && !phone.has(&dm, "tu m'entends ?").await);
}

/// Fichier de secours d'avant la 1.1.0, ou d'avant le premier ajout : pas de racine dedans. Le compte revient, une
/// racine neuve naît au prochain ajout, et l'ami ne l'accepte qu'après avoir comparé les mots.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_from_before_brings_a_new_root_that_the_words_approve() {
    use declined_crypto::backup;
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let file = bob.dir.path().join("vieux.declined-backup");
    pc.call("exportBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "includeMessages": true })).await;
    // Exactement ce qu'écrit la 1.0.6 : tout, sauf le dernier champ (un octet, « pas de compte à plusieurs appareils »).
    let mut plain = backup::import(&std::fs::read(&file).unwrap(), "autre mot de passe").unwrap();
    assert_eq!(plain.pop(), Some(0));
    std::fs::write(&file, backup::export_with_params(&plain, "autre mot de passe", declined_crypto::vault::KdfParams::MINIMUM).unwrap()).unwrap();
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    let first = bob.state(|st| st.contacts[&pc.id].peer.pin.clone().unwrap().root).await;
    pc.lock().await;
    phone.lock().await;

    let mut n = Pc::bare().await;
    n.call("importBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "newPassword": PW })).await;
    n.id = pc.id.clone();
    assert!(n.state(|st| st.account.is_none()).await);
    until("alerte", || async { bob.user(&pc.id).await["keyChanged"] == true }).await;
    let second_phone = link(&n, "Nouveau").await;
    let root = n.state(|st| st.account.as_ref().unwrap().root_public.clone()).await;
    assert_ne!(root, first);
    until("la nouvelle carte est arrivée", || async { bob.state(|st| account_of(&st.contacts[&pc.id].rec.card).is_some_and(|a| a.root == root)).await }).await;
    bob.state(|st| {
        let c = &st.contacts[&pc.id];
        assert!(c.rec.key_changed && c.peer.pin.as_ref().unwrap().root == first, "rien n'est adopté avant les mots");
    })
    .await;
    bob.call("reverifyUser", json!({ "userId": pc.id, "wordsConfirmed": true })).await;
    until("adoptée après les mots", || async { bob.state(|st| st.contacts[&pc.id].peer.pin.as_ref().is_some_and(|p| p.root == root)).await }).await;
    settled(&n, &second_phone, &bob).await;
    second_phone.say(&dm, "nouveau départ").await;
    until("reçu", || async { bob.has(&dm, "nouveau départ").await && n.has(&dm, "nouveau départ").await }).await;
}

// ---------------------------------------------------------------- trouvé par la relecture adverse

/// La racine et la liste d'Alice sont publiques. Le voleur de sa clé d'identité les recopie telles quelles à côté du
/// certificat de SON appareil, se présente lui-même avec un numéro énorme, puis ordonne d'effacer.
#[tokio::test(flavor = "multi_thread")]
async fn the_real_root_beside_a_stolen_certificate_changes_nothing() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    pc.say(&dm, "à garder").await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    until("reçu", || async { bob.has(&dm, "à garder").await }).await;
    let identity = pc.state(|st| st.identity.clone()).await;
    let (own, _) = DeviceKeyPair::generate(&identity, &[9; 32]);
    let listed = phone.state(|st| st.device.clone()).await;
    let main = pc.node().await;
    let order = AppPayload::Wipe(encode(&declined_crypto::WipeOrder::issue(&identity, None, declined_crypto::WipeScope::Everything, now_ms() as u64 / 1000)).unwrap());
    let attack = |device: &DeviceKeyPair, wipe: bool| {
        let (bundle, node) = (device.prekey_bundle(&identity).to_bytes(), *device.node_id());
        let (identity, order, pid, dm) = (identity.clone(), order.clone(), pc.id.clone(), dm.clone());
        move |st: &mut State| {
            let real = st.contacts[&pid].rec.card.clone();
            let mut c: Card = decode(&real.body).unwrap();
            (c.revision, c.bundle) = (u64::MAX, bundle);
            let body = [encode(&c).unwrap(), declined_proto::extra::tail(&declined_proto::extra::CardExtra::default()), declined_proto::extra::tail(&account_of(&real).unwrap())].concat();
            let sig = identity.sign_with_context(CARD_CONTEXT, &body).as_bytes().to_vec();
            let hello = AppPayload::Hello { card: Signed { body, sig }, build: Default::default() };
            assert!(st.handle(&pid, node, &encode(&hello).unwrap()).is_err());
            if wipe {
                assert!(st.handle(&pid, node, &encode(&order).unwrap()).is_err());
            }
            let c = &st.contacts[&pid];
            assert_eq!((c.node, c.rec.key_changed, c.rec.rel), (main, false, Relationship::Friend));
            assert!(c.rec.card == real && st.by_node.get(&main) == Some(&pid) && st.dms.contains_key(&dm));
        }
    };
    // Un appareil à lui ; puis le téléphone, encore dans la liste, qui se prétend principal.
    bob.state(attack(&own, true)).await;
    bob.state(attack(&listed, false)).await;
    assert!(bob.has(&dm, "à garder").await);
    // Le retrait passe toujours, et le téléphone retiré n'a pas plus de chance.
    let node = phone.node().await;
    pc.call("removeDevice", json!({ "deviceId": hex::encode(node) })).await;
    until("retrait appris", || async { bob.state(|st| st.contacts[&pc.id].peer.devices.is_empty()).await }).await;
    bob.state(attack(&listed, true)).await;
    pc.say(&dm, "toujours moi").await;
    until("Alice parle encore", || async { bob.has(&dm, "toujours moi").await && bob.has(&dm, "à garder").await }).await;
}

/// Un ordre d'effacement daté de dans mille ans, signé par un téléphone volé (ou mal réglé) : il efface ce qui
/// existe, mais ne rend pas Alice muette. Et le retrait du téléphone change tous les baux, dont il avait les clés.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_from_the_future_does_not_silence_me() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    pc.say(&dm, "avant").await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    until("reçu", || async { bob.has(&dm, "avant").await }).await;
    let (identity, node) = (pc.state(|st| st.identity.clone()).await, phone.node().await);
    let far = now_ms() as u64 / 1000 + 1000 * 365 * 86_400;
    let order = declined_crypto::WipeOrder::issue(&identity, None, declined_crypto::WipeScope::Conversation(crate::ids::raw(&dm).unwrap()), far);
    let wipe = encode(&AppPayload::Wipe(encode(&order).unwrap())).unwrap();
    bob.state(|st| st.handle(&pc.id, node, &wipe).unwrap()).await;
    let own = encode(&AppPayload::Own(encode(&OwnMsg::Sent { payload: wipe.clone(), to: vec![bob.id.clone()] }).unwrap())).unwrap();
    pc.state(|st| {
        let _ = st.handle(&pc.id, node, &own);
        assert!(st.wiped_until(&dm, &st.me.clone()) < now_ms() + 1_000);
    })
    .await;
    assert!(!bob.has(&dm, "avant").await);
    pc.say(&dm, "je parle encore").await;
    until("reçu malgré l'ordre", || async { bob.has(&dm, "je parle encore").await }).await;

    let key = |p: &Pc| { let (app, id) = (p.app.clone(), bob.id.clone()); async move { app.engine().unwrap().st.lock().await.my_leases[&id].key.id } };
    let before = key(&pc).await;
    pc.call("removeDevice", json!({ "deviceId": hex::encode(node) })).await;
    let after = key(&pc).await;
    assert_ne!(before, after);
    until("bail neuf chez Bob", || async { bob.state(|st| st.leases.contains_key(&hex::encode(after))).await }).await;
    assert!(bob.has(&dm, "je parle encore").await);
}

/// Un correspondant envoie des accusés de liste et des cartes en rafale pendant que mon téléphone est éteint : la
/// file de ce téléphone ne grossit pas. Un inconnu ne me fait pas renuméroter ma liste, un bloqué n'est pas relayé.
#[tokio::test(flavor = "multi_thread")]
async fn a_noisy_friend_does_not_fill_the_disk() {
    let (pc, bob, eve) = (Pc::new("alice").await, Pc::new("bob").await, Pc::new("eve").await);
    let dm = befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    let (bn, key) = (bob.node().await, device_addr(&pc.id, &phone.node().await));
    let (identity, card) = (bob.state(|st| st.identity.clone()).await, bob.state(|st| st.my_card.clone()).await);
    let stranger = eve.state(|st| st.my_card.clone()).await;
    let en = eve.node().await;
    phone.lock().await;
    until("téléphone éteint", || async { pc.devices().await.iter().any(|d| d["online"] == false) }).await;
    pc.state(|st| {
        let since = st.account.as_ref().unwrap().list.version;
        for v in 1..3000u64 {
            st.handle(&bob.id, bn, &encode(&AppPayload::ListSeen(v)).unwrap()).unwrap();
        }
        assert_eq!(st.contacts[&bob.id].peer.knows, since, "un numéro inventé ne fait rien reculer ni avancer");
        let mut c: Card = decode(&card.body).unwrap();
        for i in 0..40 {
            c.revision += 1;
            c.profile.bio = format!("n° {i}");
            let body = encode(&c).unwrap();
            let sig = identity.sign_with_context(CARD_CONTEXT, &body).as_bytes().to_vec();
            st.handle(&bob.id, bn, &encode(&AppPayload::Hello { card: Signed { body, sig }, build: Default::default() }).unwrap()).unwrap();
        }
        let waiting = |st: &State| st.outbox.get(&key).into_iter().flatten().filter(|i| i.refs.iter().any(|r| r.starts_with("contact:"))).count();
        assert!(waiting(st) <= 1, "{}", waiting(st));

        // Une inconnue de passage.
        st.learn_card(&stranger, None, true, Some(en)).unwrap();
        let _ = st.handle(&eve.id, en, &encode(&AppPayload::ListSeen(since + 1_000)).unwrap());
        assert_eq!(st.account.as_ref().unwrap().list.version, since);
    })
    .await;
    pc.call("blockUser", json!({ "userId": bob.id })).await;
    pc.state(|st| {
        let n = st.outbox.get(&key).map_or(0, |q| q.len());
        let p = encode(&AppPayload::DmOps { scope: Scope { space: dm.clone(), chan: dm.clone() }, ops: vec![] }).unwrap();
        st.relay_to_own(&bob.id, &bn, &p);
        assert_eq!(st.outbox.get(&key).map_or(0, |q| q.len()), n);
    })
    .await;
}

/// La liaison tombe au tout dernier mot de l'ajout : le téléphone a tout, le PC l'a déjà retiré sans l'avoir jamais
/// vu se présenter. À sa première connexion, il s'efface.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_added_by_halves_erases_itself() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    let node = phone.node().await;
    phone.lock().await;
    pc.state(|st| {
        for d in &mut st.account.as_mut().unwrap().others {
            (d.hello, d.joined) = (None, false);
        }
        st.remove_device(&node, true).unwrap();
    })
    .await;
    // Même après un redémarrage du PC.
    pc.lock().await;
    pc.unlock().await;
    phone.unlock().await;
    until("effacé", || async { phone.call("getAppState", json!({})).await["phase"] == "no_vault" }).await;
    assert_eq!(pc.devices().await.len(), 1);
}

/// Avant que Bob connaisse la racine, un complice lui transmet une carte signée avec la clé volée, le vrai certificat
/// et un numéro énorme. La vraie carte, présentée par Alice, reprend quand même la place.
#[tokio::test(flavor = "multi_thread")]
async fn a_relayed_card_cannot_freeze_the_real_one() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    let dm = befriend(&pc, &bob).await;
    let identity = pc.state(|st| st.identity.clone()).await;
    bob.state(|st| {
        let mut c: Card = decode(&st.contacts[&pc.id].rec.card.body).unwrap();
        c.revision = u64::MAX;
        c.profile.display_name = "Fausse Alice".into();
        let body = encode(&c).unwrap();
        let sig = identity.sign_with_context(CARD_CONTEXT, &body).as_bytes().to_vec();
        st.learn_card(&Signed { body, sig }, None, true, None).unwrap();
        assert_eq!(st.contacts[&pc.id].card.revision, u64::MAX, "rien ne la distingue encore");
    })
    .await;
    pc.call("updateProfile", json!({ "bio": "la vraie" })).await;
    until("la vraie carte revient", || async { bob.user(&pc.id).await["bio"] == "la vraie" }).await;
    assert_eq!(bob.user(&pc.id).await["displayName"], "ALICE");
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    phone.say(&dm, "coucou").await;
    until("tout marche", || async { bob.has(&dm, "coucou").await }).await;
}

/// Bob restaure son PC. L'appareil qu'Alice avait retiré lui rejoue une ancienne liste, authentique, où il figure.
#[tokio::test(flavor = "multi_thread")]
async fn a_restored_friend_does_not_accept_an_old_list() {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    settled(&pc, &phone, &bob).await;
    let node = phone.node().await;
    let old = bob.state(|st| st.contacts[&pc.id].rec.card.clone()).await;
    // Bob a lui aussi un téléphone : sa sauvegarde garde ce qu'il sait des comptes de ses amis.
    let other = link(&bob, "Tablette").await;
    pc.call("removeDevice", json!({ "deviceId": hex::encode(node) })).await;
    until("retrait appris", || async { bob.state(|st| st.contacts[&pc.id].peer.devices.is_empty()).await }).await;
    let file = pc.dir.path().join("bob.declined-backup");
    bob.call("exportBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "includeMessages": false })).await;
    for p in [&bob, &other, &pc] {
        p.lock().await;
    }
    let n = Pc::bare().await;
    n.call("importBackup", json!({ "path": file.to_str().unwrap(), "backupPassword": "autre mot de passe", "newPassword": PW })).await;
    n.state(|st| {
        let _ = st.learn_card(&old, None, true, None);
        let main = st.contacts[&pc.id].node;
        let _ = st.learn_card(&old, None, true, Some(main));
        assert!(st.contacts[&pc.id].peer.devices.is_empty() && !st.by_node.contains_key(&node));
        assert!(st.contacts[&pc.id].peer.pin.as_ref().unwrap().version > 0);
    })
    .await;
}

/// Demande acceptée sur le téléphone puis premier message, PC éteint, ami resté en 1.0.6 : le PC fait suivre les deux.
#[tokio::test(flavor = "multi_thread")]
async fn accepting_then_writing_from_the_phone_reaches_an_older_friend() {
    let (pc, old) = (Pc::new("alice").await, Pc::new("bob").await);
    old.state(|st| st.as_1_0_6 = true).await;
    let phone = link(&pc, "Pixel").await;
    let code = pc.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    old.call("previewInvite", json!({ "code": code })).await;
    old.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    until("vue sur le téléphone", || async { phone.user(&old.id).await["relationship"] == "pending_in" }).await;
    pc.lock().await;
    phone.call("acceptFriendRequest", json!({ "userId": old.id, "wordsConfirmed": true })).await;
    let dm = phone.call("openDm", json!({ "userId": old.id })).await["id"].as_str().unwrap().to_string();
    phone.say(&dm, "premier mot").await;
    pc.unlock().await;
    until("amis", || async { old.user(&pc.id).await["relationship"] == "friend" }).await;
    until("reçu", || async { old.has(&dm, "premier mot").await && pc.has(&dm, "premier mot").await }).await;
}

/// Une lecture unique déjà ouverte sur le PC ne se rouvre pas sur le téléphone ajouté ensuite.
#[tokio::test(flavor = "multi_thread")]
async fn a_read_once_message_stays_read() {
    let pc = Pc::new("alice").await;
    pc.state(|st| {
        let r = OnceRec { scope: None, at: now_ms(), readers: BTreeSet::new(), files: vec!["secret".into()], opened_at: Some(now_ms()) };
        st.store.put_record("once", "abcd", &r).unwrap();
        st.once.insert("abcd".into(), r);
        let shut = OnceRec { scope: None, at: now_ms(), readers: BTreeSet::new(), files: vec![], opened_at: None };
        st.once.insert("pas-ouverte".into(), shut);
    })
    .await;
    let phone = link(&pc, "Pixel").await;
    phone.state(|st| {
        assert!(st.once["abcd"].opened_at.is_some() && st.once["abcd"].files.is_empty());
        assert!(!st.once.contains_key("pas-ouverte"));
    })
    .await;
}

/// Alice et Bob dans un salon vocal de serveur, et le téléphone d'Alice à côté.
async fn in_a_voice_channel(old_friend: bool) -> (Pc, Pc, Pc, String) {
    let (pc, bob) = (Pc::new("alice").await, Pc::new("bob").await);
    if old_friend {
        bob.state(|st| st.as_1_0_6 = true).await;
    }
    befriend(&pc, &bob).await;
    let phone = link(&pc, "Pixel").await;
    if !old_friend {
        settled(&pc, &phone, &bob).await;
    }
    let s = pc.call("createServer", json!({ "name": "S", "template": "gaming" })).await;
    let chan = super::tests::text_channel(&s, "voice");
    super::tests::join(&pc, &bob, s["id"].as_str().unwrap()).await;
    until("le serveur est partout", || async { phone.state(|st| st.recipients(&chan).contains(&bob.id)).await && bob.state(|st| st.recipients(&chan).contains(&pc.id)).await }).await;
    for p in [&pc, &bob] {
        p.call("joinVoice", json!({ "channelId": chan })).await;
    }
    until("à deux", || async { pc.state(|st| st.voice.rooms[&chan].len() == 2).await }).await;
    until("vu du téléphone", || async { phone.state(|st| st.voice.rooms.get(&chan).is_some_and(|r| r.contains_key(&pc.id))).await }).await;
    (pc, phone, bob, chan)
}

/// « Continuer ici » dès l'ouverture de l'appli : la liaison avec l'ami n'est pas encore refaite, et pourtant les deux
/// se retrouvent.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_just_opened_takes_over_the_call_with_everyone_in_it() {
    let (pc, phone, bob, chan) = in_a_voice_channel(false).await;
    let node = phone.node().await;
    for turn in 0..3 {
        phone.lock().await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        phone.unlock().await;
        until("vu du téléphone", || async { phone.state(|st| st.voice.rooms.get(&chan).is_some_and(|r| r.contains_key(&pc.id))).await }).await;
        eprintln!("tour {turn} : {} dans le salon vu du téléphone", phone.state(|st| st.voice.rooms[&chan].len()).await);
        let t = Instant::now();
        phone.call("joinVoice", json!({ "channelId": chan })).await;
        assert_eq!(phone.state(|st| st.voice.rooms[&chan].len()).await, 2, "Bob est là dès l'arrivée");
        until("le téléphone vu de Bob", || async { bob.state(|st| st.voice.rooms.get(&chan).is_some_and(|r| r.get(&pc.id).is_some_and(|p| p.node == node))).await }).await;
        until("reliés", || async { phone.app.engine().unwrap().hub.lock().unwrap().peers.get(&bob.id).is_some_and(|p| p.conn.is_some()) }).await;
        eprintln!("tour {turn} : ensemble en {:.1} s", t.elapsed().as_secs_f32());
        until("le PC a quitté", || async { pc.state(|st| st.voice.mine.is_none()).await }).await;
        pc.call("joinVoice", json!({ "channelId": chan })).await;
        until("le PC a repris", || async { phone.state(|st| st.voice.mine.is_none()).await && pc.state(|st| st.voice.rooms[&chan].len() == 2).await }).await;
    }
}

/// L'ami a une version qui ne connaît pas ce téléphone : l'appel reste sur le PC, au lieu de continuer tout seul.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_is_not_moved_where_nobody_could_hear_it() {
    let (pc, phone, bob, chan) = in_a_voice_channel(true).await;
    until("le PC l'a dit", || async { phone.state(|st| st.voice.elsewhere.as_ref().is_some_and(|e| e.2.contains(&bob.id))).await }).await;
    let e = phone.try_call("joinVoice", json!({ "channelId": chan })).await.unwrap_err();
    assert!(e.contains("L'appel continue sur ton autre appareil"), "{e}");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(phone.state(|st| st.voice.mine.is_none()).await);
    assert!(pc.state(|st| st.voice.mine.is_some() && st.voice.rooms[&chan].len() == 2).await && bob.state(|st| st.voice.rooms[&chan].len() == 2).await);
}
