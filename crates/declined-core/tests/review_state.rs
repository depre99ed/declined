//! Revue de sécurité indépendante : chaque test affirme la propriété ATTENDUE. Un échec = le
//! défaut existe. Aucun réseau : on livre les charges déjà authentifiées à `State::handle`
//! (l'identité de l'émetteur est celle que la session aurait prouvée).

use std::sync::Arc;

use declined_core::channel_log::{AttachmentMeta, MsgOp, MsgOpKind};
use declined_core::engine::state::*;
use declined_core::engine::{chat, images, Origin};
use declined_core::ids;
use declined_core::model::*;
use declined_core::server_state::{ServerLog, ServerOp, ServerOpKind, WireOverwrite};
use declined_core::store::Store;
use declined_crypto::vault::{KdfParams, Vault};
use declined_crypto::{PrekeyBundle, WipeOrder, WipeScope};
use declined_proto::wire::*;
use declined_proto::{decode, encode};

struct Pc {
    st: State,
    dir: tempfile::TempDir,
    vault: Arc<Vault>,
}

fn pc(name: &str) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(Vault::create_with_params("mot de passe", KdfParams::MINIMUM).unwrap().0);
    let st = open(dir.path(), &vault, Origin::New { username: name.into(), display_name: name.to_uppercase() });
    Pc { st, dir, vault }
}

fn undated(b: &[u8]) -> AppPayload {
    match decode(b).unwrap() {
        AppPayload::Dated { what, .. } => decode(&what).unwrap(),
        p => p,
    }
}

fn open(dir: &std::path::Path, vault: &Arc<Vault>, o: Origin) -> State {
    let (ev, _) = tokio::sync::broadcast::channel(4096);
    State::open(Store::open(dir, vault.clone()).unwrap(), o, BuildProof::default(), ev).unwrap().0
}

/// L'appareil au bout de la session : celui que nomme la carte quand on se présente, sinon celui qu'on connaît.
fn device_of(st: &State, from: &str, bytes: &[u8]) -> [u8; 32] {
    match decode::<AppPayload>(bytes) {
        Ok(AppPayload::Hello { card, .. }) => decode::<Card>(&card.body).ok().and_then(|c| PrekeyBundle::from_bytes(&c.bundle).ok()).map_or([0; 32], |b| b.cert.node_id),
        _ => st.main_of(from),
    }
}

impl Pc {
    fn id(&self) -> String {
        self.st.me.clone()
    }
    fn node(&self) -> [u8; 32] {
        *self.st.device.node_id()
    }
    fn reopen(self) -> Pc {
        let Pc { st, dir, vault } = self;
        drop(st);
        let st = open(dir.path(), &vault, Origin::Existing);
        Pc { st, dir, vault }
    }
    fn get(&mut self, from: &str, p: &AppPayload) {
        let bytes = encode(p).unwrap();
        let via = device_of(&self.st, from, &bytes);
        let _ = self.st.handle(from, via, &bytes);
    }
    fn queued(&self, uid: &str) -> Vec<AppPayload> {
        self.st.outbox.get(uid).map(|q| q.iter().filter(|i| i.deposited.is_none()).map(|i| undated(&i.payload)).collect()).unwrap_or_default()
    }
    fn texts(&mut self, chan: &str) -> Vec<String> {
        self.st.log(chan).messages().map(|m| m.content.clone()).collect()
    }
    fn sign(&self, prefix: &[u8], body: Vec<u8>) -> Signed {
        let m = [prefix, &body[..]].concat();
        let sig = self.st.identity.sign_with_context("declined/op/1", &m).as_bytes().to_vec();
        Signed { body, sig }
    }
    fn msg_op(&self, scope: &Scope, op: &MsgOp) -> Signed {
        let mut p = Vec::new();
        for s in [&scope.space, &scope.chan] {
            p.extend_from_slice(&(s.len() as u32).to_le_bytes());
            p.extend_from_slice(s.as_bytes());
        }
        self.sign(&p, encode(op).unwrap())
    }
    /// Opération de serveur fabriquée à la main : parents et horloge libres.
    fn srv_raw(&self, space: &str, parents: Vec<String>, lamport: u64, kind: ServerOpKind) -> Signed {
        let mut p = (space.len() as u32).to_le_bytes().to_vec();
        p.extend_from_slice(space.as_bytes());
        p.extend_from_slice(b"/journal/");
        let op = ServerOp { id: String::new(), lamport, parents, salt: declined_crypto::random_id(), author: self.id(), at: now_ms(), kind, extra: Vec::new() };
        self.sign(&p, encode(&op).unwrap())
    }
    /// Opération bien formée, écrite comme si `seen` était tout ce que je connaissais
    /// (un ancien journal = opération antidatée).
    fn srv_op(&self, space: &str, seen: &ServerLog, kind: ServerOpKind) -> Signed {
        self.srv_raw(space, seen.heads(), seen.next_lamport(), kind)
    }
    fn slog(&self, space: &str) -> ServerLog {
        self.st.spaces[space].log.clone()
    }
    fn has_space(&self, space: &str) -> bool {
        self.st.spaces.contains_key(space)
    }
    fn signed_card(&self, dev: &declined_crypto::DeviceKeyPair) -> Signed {
        let mut card: Card = decode(&self.st.my_card.body).unwrap();
        card.revision += 10;
        card.bundle = dev.prekey_bundle(&self.st.identity).to_bytes();
        let body = encode(&card).unwrap();
        let sig = self.st.identity.sign_with_context("declined/card/1", &body).as_bytes().to_vec();
        Signed { body, sig }
    }
}

fn holds(b: &[u8], needle: &str) -> bool {
    b.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn post(author: &str, lamport: u64, srv: u64, at: i64, text: &str, ttl: Option<u64>, attachments: Vec<AttachmentMeta>) -> MsgOp {
    MsgOp {
        id: String::new(),
        salt: declined_crypto::random_id(),
        lamport,
        author: author.into(),
        at,
        srv,
        kind: MsgOpKind::Post { content: text.into(), reply_to: None, attachments, mention_everyone: false, mentions: vec![], call: None, ttl, once: false, poll: None },
        extra: Default::default(),
    }
}

fn other_op(author: &str, lamport: u64, at: i64, kind: MsgOpKind) -> MsgOp {
    MsgOp { id: String::new(), salt: declined_crypto::random_id(), lamport, author: author.into(), at, srv: 0, kind, extra: Default::default() }
}

fn file_meta(author: &str, size: u64) -> AttachmentMeta {
    AttachmentMeta { id: declined_core::engine::files::id_for(author, &[1; 32]), name: "x".into(), size, mime: "a/b".into(), width: None, height: None, duration_ms: None, root: [0; 32], file_key: [1; 32], thumbnail: None, voice: None }
}

/// Identifiant qu'aura ce message chez tout le monde.
fn mid(scope: &Scope, op: &MsgOp) -> String {
    chat::decode_msg_op(scope, &encode(op).unwrap()).unwrap().id
}

fn sid_of(space: &str, s: &Signed) -> String {
    State::decode_server_op(space, s).unwrap().id
}

fn today() -> u32 {
    (now_ms() / 86_400_000) as u32
}

fn role_op(id: &str, perms: u64) -> ServerOpKind {
    ServerOpKind::UpdateRole { id: id.into(), name: None, color: None, hoist: None, mentionable: None, permissions: Some(perms) }
}

fn new_role(name: &str) -> ServerOpKind {
    ServerOpKind::CreateRole { name: name.into() }
}

fn new_channel(private: bool) -> ServerOpKind {
    ServerOpKind::CreateChannel { name: "direction".into(), kind: ChannelKind::Text, category_id: None, private }
}

fn add(user: &str) -> ServerOpKind {
    ServerOpKind::AddMember { user: user.into(), invite_code_hash: String::new() }
}

/// Tout ce qui est en file part et est traité, jusqu'au calme. Rend le nombre de messages.
fn pump(pcs: &mut [&mut Pc]) -> usize {
    let mut n = 0;
    for _ in 0..200 {
        let mut mail = Vec::new();
        let ids: Vec<String> = pcs.iter().map(|p| p.id()).collect();
        for p in pcs.iter_mut() {
            let from = p.id();
            for (to, q) in p.st.outbox.clone() {
                if ids.contains(&to) {
                    for i in q.into_iter().filter(|i| i.deposited.is_none()) {
                        p.st.sent(&to, i.seq, true);
                        mail.push((from.clone(), to.clone(), i.payload));
                    }
                }
            }
        }
        if mail.is_empty() {
            return n;
        }
        for (from, to, b) in mail {
            n += 1;
            let p = pcs.iter_mut().find(|p| p.id() == to).unwrap();
            let via = device_of(&p.st, &from, &b);
            let _ = p.st.handle(&from, via, &b);
        }
    }
    n
}

fn meet(a: &mut Pc, b: &mut Pc) {
    let (ca, cb) = (a.st.my_card.clone(), b.st.my_card.clone());
    a.st.learn_card(&cb, None, false, None).unwrap();
    b.st.learn_card(&ca, None, false, None).unwrap();
    // Les deux se voient (sans quoi rien de « sur le moment » n'est mis en file).
    let (ia, ib) = (a.id(), b.id());
    a.st.contacts.get_mut(&ib).unwrap().set_online(true);
    b.st.contacts.get_mut(&ia).unwrap().set_online(true);
}

fn friends(a: &mut Pc, b: &mut Pc) -> String {
    meet(a, b);
    let (ia, ib) = (a.id(), b.id());
    a.st.become_friends(&ib);
    b.st.become_friends(&ia);
    pump(&mut [a, b]);
    dm_id(&ia, &ib)
}

/// Un serveur d'`owner` avec les autres dedans. Rend (serveur, salon texte).
fn server(owner: &mut Pc, others: &mut [&mut Pc]) -> (String, String) {
    let sid = owner.st.create_server("Les potes", None, "").unwrap();
    for i in 0..others.len() {
        meet(owner, others[i]);
        for j in 0..i {
            let (x, y) = others.split_at_mut(i);
            meet(x[j], y[0]);
        }
    }
    for o in others.iter_mut() {
        let u = o.id();
        o.st.joining.insert(sid.clone(), owner.id());
        owner.st.server_op(&sid, add(&u)).unwrap();
        owner.st.welcome(&u, &sid);
    }
    let mut all: Vec<&mut Pc> = vec![owner];
    all.extend(others.iter_mut().map(|o| &mut **o));
    pump(&mut all);
    let chan = all[0].st.spaces[&sid].log.state().channels.values().find(|c| c.kind == ChannelKind::Text).unwrap().id.clone();
    for p in &all {
        assert!(p.st.spaces[&sid].log.state().is_member(&p.id()), "mise en place");
    }
    (sid, chan)
}

// =============================================================== confidentialité

/// Mallory (simple contact) demande à Alice son historique avec Bob en présentant comme preuve
/// de droit LEUR conversation à elles.
#[test]
fn c1_sync_have_does_not_leak_other_conversations() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let ab = friends(&mut a, &mut b);
    let am = friends(&mut a, &mut m);
    a.st.send_message(&ab, "secret pour bob", None, vec![]).unwrap();
    let mid = m.id();
    for space in [&am, &ab] {
        let scope = Scope { space: space.clone(), chan: ab.clone() };
        a.get(&mid, &AppPayload::SyncDigest { scope: scope.clone(), digest: vec![] });
        a.get(&mid, &AppPayload::SyncHave { scope, days: vec![(today(), vec![])] });
    }
    let leaked = a.queued(&mid).iter().any(|p| matches!(p, AppPayload::DmOps { ops, .. } if ops.iter().any(|o| holds(o, "secret pour bob"))));
    assert!(!leaked, "Alice envoie à Mallory ses messages destinés à Bob");
    // Même les identifiants des messages ne sortent pas.
    assert!(!a.queued(&mid).iter().any(|p| matches!(p, AppPayload::SyncHave { scope, .. } if scope.chan == ab)));
}

/// L'identifiant d'un fil n'est plus transmis : Mallory ne peut plus lui donner celui du futur
/// MP Alice-Bob. On vérifie que tout ce qu'elle peut encore envoyer est sans effet.
#[test]
fn c2_thread_id_cannot_hijack_a_private_conversation() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    let dm = dm_id(&a.id(), &b.id()); // calculable par n'importe qui
    let scope = Scope { space: sid.clone(), chan };
    let op = other_op(&m.id(), 5, now_ms(), MsgOpKind::CreateThread { root: None, name: "x".into() });
    let own = ids::child('t', &mid(&scope, &op));
    let s = m.msg_op(&scope, &op);
    a.get(&m.id(), &AppPayload::Ops { scope: scope.clone(), ops: vec![s] });
    assert!(a.st.chans.contains_key(&own) && own != dm, "le fil a bien été créé, sous son propre identifiant");
    let up = m.msg_op(&scope, &other_op(&m.id(), 6, now_ms(), MsgOpKind::UpdateThread { thread_id: dm.clone(), name: Some("y".into()), archived: None }));
    let direct = Scope { space: sid, chan: dm.clone() };
    let d = m.msg_op(&direct, &post(&m.id(), 7, 0, now_ms(), "x", None, vec![]));
    a.get(&m.id(), &AppPayload::Ops { scope, ops: vec![up] });
    a.get(&m.id(), &AppPayload::Ops { scope: direct, ops: vec![d] });
    a.st.outbox.clear();
    assert_eq!(a.st.open_dm(&b.id()).unwrap(), dm);
    a.st.send_message(&dm, "entre nous deux", None, vec![]).unwrap();
    assert!(a.queued(&b.id()).iter().any(|p| matches!(p, AppPayload::DmOps { .. })));
    assert!(!a.queued(&m.id()).iter().any(|p| matches!(p, AppPayload::Ops { .. } | AppPayload::DmOps { .. })), "le MP part à Mallory");
}

/// Même attaque sur un salon privé tout neuf du même serveur.
#[test]
fn c3_thread_id_cannot_open_a_private_channel() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    let priv_ = ids::child('c', &a.st.server_op(&sid, new_channel(true)).unwrap());
    pump(&mut [&mut a, &mut b, &mut m]);
    assert!(m.slog(&sid).state().channels.contains_key(&priv_), "Mallory connaît l'identifiant");
    let scope = Scope { space: sid.clone(), chan };
    let hidden = Scope { space: sid, chan: priv_.clone() };
    let t = m.msg_op(&scope, &other_op(&m.id(), 5, now_ms(), MsgOpKind::CreateThread { root: None, name: "x".into() }));
    a.get(&m.id(), &AppPayload::Ops { scope, ops: vec![t] });
    let t = m.msg_op(&hidden, &other_op(&m.id(), 5, now_ms(), MsgOpKind::CreateThread { root: None, name: "x".into() }));
    a.get(&m.id(), &AppPayload::Ops { scope: hidden, ops: vec![t] });
    a.st.outbox.clear();
    a.st.send_message(&priv_, "salaires", None, vec![]).unwrap();
    assert!(!a.queued(&m.id()).iter().any(|p| matches!(p, AppPayload::Ops { .. })), "le salon privé est lu par Mallory");
    assert!(a.texts(&priv_) == ["salaires"]);
}

/// Mallory possède un autre serveur (où Alice est aussi) et y crée un salon de même identifiant :
/// elle rejoue l'opération d'Alice telle quelle, puis la re-signe.
#[test]
fn c4_channel_ids_do_not_collide_across_servers() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _) = server(&mut a, &mut [&mut b, &mut m]);
    let evil = m.st.create_space(ServerOpKind::CreateServer { name: "Sympa".into() }).unwrap();
    a.st.joining.insert(evil.clone(), m.id()); // Alice a accepté l'invitation
    let aid = a.id();
    m.st.server_op(&evil, add(&aid)).unwrap();
    m.st.welcome(&aid, &evil);
    let op = a.st.server_op(&sid, new_channel(true)).unwrap();
    let priv_ = ids::child('c', &op);
    pump(&mut [&mut a, &mut b, &mut m]);
    assert!(a.has_space(&evil), "mise en place");
    let theirs = m.st.server_ops_signed(&sid).into_iter().find(|s| sid_of(&sid, s) == op).unwrap();
    let mut p = (evil.len() as u32).to_le_bytes().to_vec();
    p.extend_from_slice(evil.as_bytes());
    p.extend_from_slice(b"/journal/");
    let resigned = m.sign(&p, theirs.body.clone());
    let copy = m.srv_op(&evil, &m.slog(&evil), new_channel(false));
    a.get(&m.id(), &AppPayload::ServerOps { server: evil.clone(), ops: vec![theirs, resigned, copy] });
    assert!(!a.slog(&evil).state().channels.contains_key(&priv_));
    a.st.outbox.clear();
    a.st.send_message(&priv_, "salaires", None, vec![]).unwrap();
    assert!(!a.queued(&m.id()).iter().any(|p| matches!(p, AppPayload::Ops { .. })), "le salon privé du serveur 1 part dans le serveur de Mallory");
}

/// Mallory revendique l'appareil d'Alice. Le certificat exige maintenant la signature de la clé
/// réseau d'Alice : tout ce que Mallory peut assembler est refusé. (Le cas où elle recalcule
/// aussi sa propre signature d'identité est prouvé dans declined-crypto,
/// `a_device_cannot_be_claimed_by_someone_else` : l'API publique ne permet pas de l'écrire ici.)
#[test]
fn c5_node_id_cannot_be_claimed_by_someone_else() {
    for alice_known in [true, false] {
        let (mut a, mut b, m) = (pc("alice"), pc("bob"), pc("mallory"));
        if alice_known {
            friends(&mut a, &mut b);
        }
        let forge = |b: declined_crypto::PrekeyBundle| {
            let mut card: Card = decode(&m.st.my_card.body).unwrap();
            card.revision += 10;
            card.bundle = b.to_bytes();
            let body = encode(&card).unwrap();
            let sig = m.st.identity.sign_with_context("declined/card/1", &body).as_bytes().to_vec();
            Signed { body, sig }
        };
        let theirs = a.st.device.prekey_bundle(&a.st.identity);
        let mine = m.st.device.prekey_bundle(&m.st.identity);
        // (a) mon certificat, avec l'appareil d'Alice ; (b) plus son accord ; (c) son certificat entier.
        let mut x = mine.clone();
        x.cert.node_id = theirs.cert.node_id;
        let mut y = x.clone();
        y.cert.node_sig = theirs.cert.node_sig;
        let mut z = mine.clone();
        z.cert = theirs.cert.clone();
        for f in [x, y, z] {
            assert!(b.st.learn_card(&forge(f), None, false, None).is_err(), "carte volant l'appareil d'Alice acceptée");
        }
        assert_ne!(b.st.by_node.get(&a.node()), Some(&m.id()), "l'appareil d'Alice est attribué à Mallory");
        meet(&mut a, &mut b);
        assert_eq!(b.st.by_node.get(&a.node()), Some(&a.id()));
        let (node, ct) = b.st.encrypt_for(&a.id(), b"pour alice seulement").unwrap();
        assert_eq!(node, a.node());
        assert_eq!(a.st.decrypt_from(b.node(), &ct).unwrap().1, b"pour alice seulement");
    }
}

/// Identité d'un ami volée (sauvegarde) : le nouvel appareil ne doit rien recevoir ni rien
/// faire accepter avant revérification des mots.
#[test]
fn c6_changed_device_gets_no_history_before_reverification() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    a.st.send_message(&dm, "avant le vol", None, vec![]).unwrap();
    a.st.outbox.clear();
    let (dev, _) = declined_crypto::DeviceKeyPair::generate(&b.st.identity, &[9; 32]);
    let bid = b.id();
    a.get(&bid, &AppPayload::Hello { card: b.signed_card(&dev), build: BuildProof::default() });
    assert!(a.st.contacts[&bid].rec.key_changed);
    let scope = Scope { space: dm.clone(), chan: dm.clone() };
    a.get(&bid, &AppPayload::SyncHave { scope: scope.clone(), days: vec![(today(), vec![])] });
    assert!(!a.queued(&bid).iter().any(|p| matches!(p, AppPayload::DmOps { .. })), "l'historique part vers l'appareil non vérifié");
    let op = encode(&post(&bid, 9, 0, now_ms(), "c'est bien moi", None, vec![])).unwrap();
    a.get(&bid, &AppPayload::DmOps { scope, ops: vec![op] });
    assert_eq!(a.texts(&dm), ["avant le vol"], "message du voleur accepté");
    assert!(a.st.send_message(&dm, "tu es là ?", None, vec![]).is_err());
}

/// Un modérateur sans accès supprime et recrée un salon privé dans un seul envoi.
#[test]
fn c7_recreating_a_private_channel_does_not_publish_its_history() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _) = server(&mut a, &mut [&mut b, &mut m]);
    give_role(&mut a, &sid, &m.id(), &[Permission::ViewChannel, Permission::ReadHistory, Permission::ManageChannels]);
    let op = a.st.server_op(&sid, new_channel(true)).unwrap();
    let c = ids::child('c', &op);
    pump(&mut [&mut a, &mut b, &mut m]);
    a.st.send_message(&c, "salaires", None, vec![]).unwrap();
    assert!(!a.st.grants(&m.id(), &c).has(Permission::ViewChannel));
    let l = m.slog(&sid);
    let del = m.srv_op(&sid, &l, ServerOpKind::DeleteChannel { id: c.clone() });
    // Le vrai acte de création d'Alice rejoué après coup, et un salon neuf de même nom.
    let old = m.st.server_ops_signed(&sid).into_iter().find(|s| sid_of(&sid, s) == op).unwrap();
    let new = m.srv_raw(&sid, vec![sid_of(&sid, &del)], l.next_lamport() + 1, new_channel(false));
    let made = ids::child('c', &sid_of(&sid, &new));
    a.get(&m.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![del, old, new] });
    assert!(!a.slog(&sid).state().channels.contains_key(&made), "la suite d'une suppression refusée est acceptée");
    // Le même salon, cette fois rattaché au vrai journal : permis, mais il reste vide.
    let new = m.srv_op(&sid, &l, new_channel(false));
    let made = ids::child('c', &sid_of(&sid, &new));
    a.get(&m.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![new] });
    assert!(a.slog(&sid).state().channels.contains_key(&made), "mise en place");
    assert!(a.slog(&sid).state().channels.contains_key(&c), "un salon invisible pour Mallory a été détruit par elle");
    a.st.outbox.clear();
    for chan in [&c, &made] {
        a.get(&m.id(), &AppPayload::SyncHave { scope: Scope { space: sid.clone(), chan: chan.clone() }, days: vec![(today(), vec![])] });
    }
    assert!(!a.queued(&m.id()).iter().any(|p| matches!(p, AppPayload::Ops { .. })), "l'ancien contenu privé est livré au modérateur");
}

#[test]
fn c8_dm_ops_cannot_write_into_other_conversations() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b]);
    let ab = friends(&mut a, &mut b);
    let am = friends(&mut a, &mut m); // Mallory n'est PAS dans le serveur
    for (space, c) in [(&am, &ab), (&am, &chan), (&ab, &ab), (&sid, &chan)] {
        let op = post(&m.id(), 1, 0, now_ms(), "intrus", None, vec![]);
        let scope = Scope { space: space.clone(), chan: c.clone() };
        a.get(&m.id(), &AppPayload::DmOps { scope: scope.clone(), ops: vec![encode(&op).unwrap()] });
        let s = m.msg_op(&scope, &op);
        a.get(&m.id(), &AppPayload::Ops { scope, ops: vec![s] });
    }
    assert!(a.texts(&ab).is_empty(), "message de Mallory affiché dans le MP Alice-Bob");
    assert!(a.texts(&chan).is_empty(), "message de Mallory affiché dans un serveur dont elle n'est pas membre");
}

/// c2 sans serveur commun : un simple contact prépare le futur MP Alice-Bob dans le sien.
#[test]
fn c9_a_contact_cannot_hijack_a_future_dm() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let am = friends(&mut a, &mut m);
    let ab = dm_id(&a.id(), &b.id());
    let th = other_op(&m.id(), 5, now_ms(), MsgOpKind::CreateThread { root: None, name: "x".into() });
    let msg = post(&m.id(), 6, 0, now_ms(), "x", None, vec![]);
    for (space, chan) in [(&am, &am), (&am, &ab), (&ab, &ab)] {
        let ops = vec![encode(&th).unwrap(), encode(&msg).unwrap()];
        a.get(&m.id(), &AppPayload::DmOps { scope: Scope { space: space.clone(), chan: chan.clone() }, ops });
    }
    assert!(!a.st.chans.contains_key(&ab) && !a.st.dms.contains_key(&ab));
    friends(&mut a, &mut b); // Alice devient amie avec Bob APRÈS
    a.st.outbox.clear();
    a.st.send_message(&ab, "entre nous deux", None, vec![]).unwrap();
    let got = |p: &Pc, u: &str| p.queued(u).iter().any(|p| matches!(p, AppPayload::DmOps { ops, .. } if ops.iter().any(|o| holds(o, "entre nous deux"))));
    assert!(got(&a, &b.id()) && !got(&a, &m.id()));
}

// =============================================================== journal de serveur

/// Donne à `user` un nouveau rôle avec ces droits ; rend l'identifiant du rôle.
fn give_role(owner: &mut Pc, sid: &str, user: &str, perms: &[Permission]) -> String {
    let r = ids::child('r', &owner.st.server_op(sid, new_role("x")).unwrap());
    owner.st.server_op(sid, role_op(&r, perms_from_slice(perms))).unwrap();
    let mut roles: Vec<String> = owner.st.spaces[sid].log.state().members[user].roles.iter().cloned().collect();
    roles.push(r.clone());
    owner.st.server_op(sid, ServerOpKind::SetMemberRoles { user: user.into(), roles }).unwrap();
    r
}

/// Un second acte de création, par une contact non membre puis par une membre.
#[test]
fn s1_genesis_cannot_be_replaced() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b]);
    a.st.send_message(&chan, "des mois d'historique", None, vec![]).unwrap();
    meet(&mut a, &mut m);
    let evil = m.srv_raw(&sid, vec![], 1, ServerOpKind::CreateServer { name: "à moi".into() });
    a.get(&m.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![evil.clone()] });
    let mid = m.id();
    a.st.server_op(&sid, add(&mid)).unwrap();
    a.get(&mid, &AppPayload::ServerOps { server: sid.clone(), ops: vec![evil] });
    assert_eq!(a.slog(&sid).state().owner, a.id());
    assert_eq!(a.texts(&chan), ["des mois d'historique"]);
    // Et un arrivant ne se laisse pas donner une fausse origine pour ce serveur.
    b.st.drop_space(&sid);
    b.st.joining.insert(sid.clone(), mid.clone());
    let g = m.srv_raw(&sid, vec![], 1, ServerOpKind::CreateServer { name: "Les potes".into() });
    let j = m.srv_raw(&sid, vec![ids::derive('o', "serveur", &[sid.as_bytes(), &g.body])], 2, add(&b.id()));
    meet(&mut b, &mut m);
    b.get(&mid, &AppPayload::ServerOps { server: sid.clone(), ops: vec![g, j] });
    assert!(!b.has_space(&sid), "faux serveur accepté sous l'identifiant du vrai");
}

/// Une admin expulsée antidate des opérations : son complice devient admin.
#[test]
fn s2_a_kicked_admin_cannot_rewrite_the_past() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _) = server(&mut a, &mut [&mut b, &mut m]);
    give_role(&mut a, &sid, &m.id(), &[Permission::Administrator]);
    let lo = ids::child('r', &a.st.server_op(&sid, new_role("bas")).unwrap());
    let admin = a.slog(&sid);
    a.st.server_op(&sid, ServerOpKind::CreateCategory { name: "divers".into() }).unwrap();
    a.st.server_op(&sid, ServerOpKind::Kick { user: m.id(), reason: String::new() }).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    let x = m.srv_op(&sid, &admin, role_op(&lo, Permission::Administrator.bit()));
    let y = m.srv_raw(&sid, vec![sid_of(&sid, &x)], admin.next_lamport() + 1, ServerOpKind::SetMemberRoles { user: b.id(), roles: vec![lo] });
    a.get(&b.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![x, y] });
    let s = a.slog(&sid);
    assert!(!s.state().has(&b.id(), Permission::Administrator), "l'expulsée vient de nommer un administrateur");
    assert!(!s.state().is_member(&m.id()));
    assert_eq!(s.state().categories.len(), 3, "le reste n'a pas bougé");
}

/// Horloge à u64::MAX, et propriétaire toujours capable d'agir ensuite.
#[test]
fn s3_lamport_cannot_be_exhausted() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _) = server(&mut a, &mut [&mut b, &mut m]);
    let l = a.slog(&sid);
    for lam in [u64::MAX, u64::MAX - 1, l.next_lamport() + 1, 0] {
        let op = m.srv_raw(&sid, l.heads(), lam, ServerOpKind::SetNickname { user: m.id(), nickname: Some("x".into()) });
        a.get(&m.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![op] });
    }
    assert_eq!(a.slog(&sid).ops().len(), l.ops().len());
    a.st.server_op(&sid, ServerOpKind::Kick { user: m.id(), reason: String::new() }).unwrap();
    assert!(!a.slog(&sid).state().is_member(&m.id()));
}

#[test]
fn s3b_dm_lamport_cannot_be_exhausted() {
    let (mut a, mut m) = (pc("alice"), pc("mallory"));
    let dm = friends(&mut a, &mut m);
    let mine = a.st.send_message(&dm, "à moi", None, vec![]).unwrap().id;
    let op = post(&m.id(), u64::MAX, 0, now_ms(), "coucou", None, vec![]);
    a.get(&m.id(), &AppPayload::DmOps { scope: Scope { space: dm.clone(), chan: dm.clone() }, ops: vec![encode(&op).unwrap()] });
    assert!(a.st.log(&dm).max_lamport < u64::MAX / 2, "Alice ne pourra plus modifier ni supprimer ses propres messages");
    a.st.publish(&dm, MsgOpKind::Delete { msg: mine, of: None }).unwrap();
    assert!(a.texts(&dm).is_empty());
}

/// Bannie, Mallory fait relayer par un membre un message neuf daté « d'avant » (`srv`).
#[test]
fn s4_expelled_member_cannot_post_with_past_rights() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    let before = a.slog(&sid).state().max_lamport;
    a.st.server_op(&sid, ServerOpKind::Ban { user: m.id(), reason: String::new() }).unwrap();
    let scope = Scope { space: sid, chan: chan.clone() };
    let s = m.msg_op(&scope, &post(&m.id(), 50, before, now_ms(), "je poste encore", None, vec![]));
    a.get(&b.id(), &AppPayload::Ops { scope, ops: vec![s] });
    assert!(a.texts(&chan).is_empty(), "message neuf d'une bannie accepté");
}

/// Un membre avec « gérer les salons » et « gérer les rôles » s'accorde plus que ce qu'il a.
#[test]
fn s5_overwrites_cannot_grant_more_than_the_author_has() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    give_role(&mut a, &sid, &m.id(), &[Permission::ViewChannel, Permission::ManageChannels, Permission::ManageRoles]);
    assert!(!a.st.grants(&m.id(), &chan).has(Permission::ManageMessages));
    for allow in [u64::MAX, Permission::ManageMessages.bit(), 1 << 60] {
        let ow = vec![WireOverwrite { target: m.id(), is_role: false, allow, deny: 0 }];
        let k = ServerOpKind::UpdateChannel { id: chan.clone(), name: None, topic: None, ephemeral_seconds: None, slowmode_seconds: None, user_limit: None, overwrites: Some(ow) };
        let op = m.srv_op(&sid, &a.slog(&sid), k);
        a.get(&m.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![op] });
    }
    assert!(!a.st.grants(&m.id(), &chan).has(Permission::ManageMessages), "Mallory s'est donné « gérer les messages »");
}

// =============================================================== plantages et déni de service

/// Identifiants tordus partout où un pair peut en mettre : `State::receive` rattrape les
/// paniques, donc on passe par `handle`, sans filet.
#[test]
fn d1_hostile_identifiers_do_not_panic() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    friends(&mut a, &mut m);
    let mid = m.id();
    for bad in ["", "é", "s", "sé", &format!("é{}", "0".repeat(31)), &format!("s{}é", "0".repeat(30)), &"z".repeat(100_000)] {
        for scope in [Scope { space: bad.into(), chan: String::new() }, Scope { space: bad.into(), chan: bad.into() }, Scope { space: sid.clone(), chan: bad.into() }, Scope { space: bad.into(), chan: chan.clone() }] {
            a.get(&mid, &AppPayload::Typing { scope: scope.clone() });
            a.get(&mid, &AppPayload::Read { scope: scope.clone(), msg: bad.into() });
            a.get(&mid, &AppPayload::SyncDigest { scope: scope.clone(), digest: vec![(u32::MAX, u32::MAX, [255; 8])] });
            a.get(&mid, &AppPayload::SyncHave { scope: scope.clone(), days: vec![(u32::MAX, vec![bad.into()])] });
            a.get(&mid, &AppPayload::Ops { scope: scope.clone(), ops: vec![Signed { body: vec![255; 9], sig: vec![] }] });
            a.get(&mid, &AppPayload::DmOps { scope: scope.clone(), ops: vec![vec![255; 9], vec![]] });
            a.get(&mid, &AppPayload::Voice { scope, msg: VoiceMsg::Key { key: vec![1, 2, 3] } });
        }
        a.get(&mid, &AppPayload::ServerOps { server: bad.into(), ops: vec![] });
        a.get(&mid, &AppPayload::Cards { server: bad.into(), cards: vec![Signed { body: vec![], sig: vec![] }] });
        a.get(&mid, &AppPayload::CardRequest { server: sid.clone(), users: vec![bad.into()] });
        a.get(&mid, &AppPayload::FileInMailbox { file: bad.into(), blob: [0; 16], size: u64::MAX });
    }
    for at in [i64::MIN, -1, i64::MAX] {
        for ttl in [Some(u64::MAX), None] {
            let scope = Scope { space: sid.clone(), chan: chan.clone() };
            let s = m.msg_op(&scope, &post(&mid, 1, u64::MAX, at, "x", ttl, vec![file_meta(&mid, u64::MAX)]));
            a.get(&mid, &AppPayload::Ops { scope, ops: vec![s] });
        }
    }
    a.st.housekeeping();
}

/// `scope.space` forgé : salon rendu muet, puis panique sur l'ordre d'effacement (ancien d2b).
#[test]
fn d2_forged_scope_space_does_not_poison_a_channel() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    let am = friends(&mut a, &mut m);
    for space in [String::new(), am, format!("s{}", "0".repeat(32))] {
        let scope = Scope { space, chan: chan.clone() };
        let s = m.msg_op(&scope, &post(&m.id(), 1, 0, now_ms(), "x", None, vec![]));
        a.get(&m.id(), &AppPayload::Ops { scope, ops: vec![s] });
    }
    assert_eq!(a.st.locate(&chan).map(|l| l.0), Some(sid.clone()), "le salon n'appartient plus à son serveur");
    let w = WipeOrder::issue(&m.st.identity, None, WipeScope::Conversation([7; 16]), now_ms() as u64 / 1000);
    a.get(&m.id(), &AppPayload::Wipe(encode(&w).unwrap()));
    let mut a = a.reopen();
    assert_eq!(a.st.locate(&chan).map(|l| l.0), Some(sid));
    assert!(a.texts(&chan).is_empty());
}

/// Une opération d'un non-membre connu d'Alice mais pas de Bob : demande de carte sans fin.
#[test]
fn d3_unknown_author_does_not_loop_forever() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _) = server(&mut a, &mut [&mut b]);
    meet(&mut a, &mut m);
    let op = m.srv_op(&sid, &a.slog(&sid), ServerOpKind::Leave);
    // Relayée par Bob (membre) pour passer le premier contrôle.
    a.get(&b.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![op] });
    assert_eq!(a.slog(&sid).ops().len(), b.slog(&sid).ops().len(), "l'opération d'une étrangère est entrée");
    let have: Vec<String> = b.slog(&sid).op_ids().into_iter().collect();
    a.get(&b.id(), &AppPayload::SyncHave { scope: Scope { space: sid, chan: String::new() }, days: vec![(0, have)] });
    let n = pump(&mut [&mut a, &mut b]);
    assert!(n < 50, "{n} messages échangés sans jamais s'arrêter");
}

/// Des opérations énormes ne sont pas gardées, et le journal part en trames envoyables.
#[test]
fn d4_huge_ops_cannot_make_the_log_unsendable() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _) = server(&mut a, &mut [&mut b, &mut m]);
    let n = a.slog(&sid).ops().len();
    for len in [5 << 20, 60_000] {
        let op = m.srv_op(&sid, &a.slog(&sid), ServerOpKind::SetNickname { user: m.id(), nickname: Some("x".repeat(len)) });
        a.get(&m.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![op] });
    }
    assert_eq!(a.slog(&sid).ops().len(), n);
    a.st.outbox.clear();
    let bid = b.id();
    a.st.welcome(&bid, &sid);
    let max = a.st.outbox[&bid].iter().map(|i| i.payload.len()).max().unwrap();
    assert!(max <= MAX_PAYLOAD, "trame de {max} octets");
}

/// Des centaines d'inconnus de passage ne bloquent pas l'invité légitime.
#[test]
fn d5_strangers_do_not_block_invitations_forever() {
    let mut a = pc("alice");
    let card = |i: u32| {
        let id = declined_crypto::IdentityKeyPair::generate();
        let mut n = [1u8; 32];
        n[..4].copy_from_slice(&i.to_le_bytes());
        let (dev, _) = declined_crypto::DeviceKeyPair::generate(&id, &n);
        let c = Card { revision: 1, profile: Profile { username: "zz".into(), display_name: "z".into(), ..Default::default() }, bundle: dev.prekey_bundle(&id).to_bytes(), relays: vec![], direct: vec![] };
        let body = encode(&c).unwrap();
        let sig = id.sign_with_context("declined/card/1", &body).as_bytes().to_vec();
        (id.fingerprint().to_hex(), Signed { body, sig })
    };
    for i in 0..300 {
        let (u, c) = card(i);
        a.get(&u, &AppPayload::Hello { card: c, build: BuildProof::default() });
    }
    assert!(a.st.contacts.len() <= 256, "{}", a.st.contacts.len());
    let (u, c) = card(9999);
    a.get(&u, &AppPayload::Hello { card: c, build: BuildProof::default() });
    assert!(a.st.contacts.contains_key(&u), "l'invité légitime est refusé");
}

/// Fichier énorme : jamais téléchargé sans clic, même avec `FileInMailbox`.
#[test]
fn d6_auto_download_limit_cannot_be_bypassed() {
    let (mut a, mut m) = (pc("alice"), pc("mallory"));
    let dm = friends(&mut a, &mut m);
    let f = file_meta(&m.id(), 1 << 40);
    let id = f.id.clone();
    let op = post(&m.id(), 1, 0, now_ms(), "", None, vec![f]);
    a.get(&m.id(), &AppPayload::DmOps { scope: Scope { space: dm.clone(), chan: dm }, ops: vec![encode(&op).unwrap()] });
    assert!(a.st.file(&id).is_some() && !a.st.wanted_files.contains(&id));
    for size in [1, u64::MAX] {
        a.get(&m.id(), &AppPayload::FileInMailbox { file: id.clone(), blob: [0; 16], size });
    }
    assert!(!a.st.wanted_files.contains(&id), "1 Tio téléchargé tout seul");
}

// =============================================================== sessions

/// Deux sessions vivantes (ouvertures croisées) : un message en retard sur l'une reste lisible.
#[test]
fn e1_message_of_another_session_is_not_swallowed_as_replay() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    meet(&mut a, &mut b);
    let (ia, ib, na, nb) = (a.id(), b.id(), a.node(), b.node());
    let x1 = a.st.encrypt_for(&ib, b"a1").unwrap().1;
    let y1 = b.st.encrypt_for(&ia, b"b1").unwrap().1;
    b.st.decrypt_from(na, &x1).unwrap();
    a.st.decrypt_from(nb, &y1).unwrap();
    let late = b.st.encrypt_for(&ia, b"en retard").unwrap().1;
    for _ in 0..6 {
        let c = a.st.encrypt_for(&ib, b"ping").unwrap().1;
        b.st.decrypt_from(na, &c).unwrap();
        let c = b.st.encrypt_for(&ia, b"pong").unwrap().1;
        a.st.decrypt_from(nb, &c).unwrap();
    }
    assert_eq!(a.st.decrypt_from(nb, &late).unwrap().1, b"en retard");
    assert!(a.st.decrypt_from(nb, &late).is_err(), "rejeu");
}

/// Une réparation (session neuve) ne rend pas illisible ce qui est en route, et un message
/// vraiment illisible est signalé.
#[test]
fn e2_undecryptable_message_asks_for_a_new_session() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    meet(&mut a, &mut b);
    let (ia, ib, na, nb) = (a.id(), b.id(), a.node(), b.node());
    let talk = |a: &mut Pc, b: &mut Pc, n: usize| {
        for _ in 0..n {
            let c = a.st.encrypt_for(&ib, b"x").unwrap().1;
            b.st.decrypt_from(na, &c).unwrap();
            let c = b.st.encrypt_for(&ia, b"y").unwrap().1;
            a.st.decrypt_from(nb, &c).unwrap();
        }
    };
    talk(&mut a, &mut b, 1);
    let old = b.st.encrypt_for(&ia, b"en route").unwrap().1;
    a.st.open_session(&ib).unwrap(); // réparation automatique après un dépôt illisible
    talk(&mut a, &mut b, 4);
    assert_eq!(a.st.decrypt_from(nb, &old).unwrap().1, b"en route");
    // Session vraiment perdue : erreur, donc NeedSession, donc renvoi.
    let old = b.st.encrypt_for(&ia, b"perdu ?").unwrap().1;
    a.st.sessions.insert(nb, SessionBox::default());
    assert!(a.st.decrypt_from(nb, &old).is_err(), "message illisible mais acquitté");
}

// =============================================================== effacement

/// « Effacer mes messages » dans un serveur : un troisième membre les ramène.
#[test]
fn w1_conversation_wipe_is_not_undone_by_sync() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut c]);
    a.st.send_message(&chan, "à oublier", None, vec![]).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    assert_eq!((b.texts(&chan).len(), c.texts(&chan).len()), (1, 1));
    a.st.wipe_mine(&sid).unwrap();
    pump(&mut [&mut a, &mut b]); // Carol est absente
    assert!(b.texts(&chan).is_empty());
    let mut b = b.reopen(); // la mémoire de l'effacement doit survivre à un redémarrage
    let scope = Scope { space: sid, chan: chan.clone() };
    c.get(&b.id(), &AppPayload::SyncHave { scope, days: vec![(today(), vec![])] });
    assert!(c.queued(&b.id()).iter().any(|p| matches!(p, AppPayload::Ops { .. })), "mise en place");
    pump(&mut [&mut b, &mut c]);
    assert!(b.texts(&chan).is_empty(), "le message effacé est revenu chez Bob");
}

/// Après un ordre d'effacement, la ligne ne doit plus être dans aucun fichier SQLite.
#[test]
fn w2_wiped_rows_leave_the_database_files() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let id = a.st.send_message(&dm, "à détruire", None, vec![]).unwrap().id;
    pump(&mut [&mut a, &mut b]);
    let row = {
        let c = rusqlite::Connection::open(b.dir.path().join("declined.db")).unwrap();
        c.query_row("SELECT v FROM channel_ops WHERE op_id = ?1", [&id], |r| r.get::<_, Vec<u8>>(0)).unwrap()
    };
    let w = WipeOrder::issue(&a.st.identity, None, WipeScope::Everything, now_ms() as u64 / 1000);
    let bid = b.id();
    let (_, ct) = a.st.encrypt_for(&bid, &encode(&AppPayload::Wipe(encode(&w).unwrap())).unwrap()).unwrap();
    b.st.receive(a.node(), &ct).unwrap();
    assert!(b.texts(&dm).is_empty());
    let needle = &row[row.len() - 48..];
    for f in ["declined.db", "declined.db-wal"] {
        let bytes = std::fs::read(b.dir.path().join(f)).unwrap_or_default();
        assert!(!bytes.windows(48).any(|w| w == needle), "la ligne effacée est toujours dans {f}");
    }
}

/// Message éphémère jamais remis : son texte reste dans la file d'envoi, sur le disque.
#[test]
fn w3_expired_message_leaves_the_outbox() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    a.st.set_dm_ephemeral(&dm, Some(5)).unwrap();
    let id = a.st.send_message(&dm, "cinq secondes", None, vec![]).unwrap().id;
    a.st.clock = now_ms() + 60_000; // une minute plus tard
    a.st.housekeeping();
    assert!(a.st.log(&dm).get(&id).is_none());
    let a = a.reopen();
    let still = a.queued(&b.id()).iter().any(|p| matches!(p, AppPayload::DmOps { ops, .. } if ops.iter().any(|o| holds(o, "cinq secondes"))));
    assert!(!still, "le texte expiré est encore dans la file d'envoi, sur le disque");
}

/// Modification d'un éphémère reçue après son expiration.
#[test]
fn w5_edit_of_an_expired_message_is_not_stored() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let scope = Scope { space: dm.clone(), chan: dm.clone() };
    let at = now_ms() - 60_000;
    let p = post(&a.id(), 1, 0, at, "secret v1", Some(5), vec![]);
    let e = other_op(&a.id(), 2, now_ms() - 58_000, MsgOpKind::Edit { msg: mid(&scope, &p), content: "secret v2".into(), expires: Some(at + 5_000) });
    b.get(&a.id(), &AppPayload::DmOps { scope, ops: vec![encode(&p).unwrap(), encode(&e).unwrap()] });
    b.st.housekeeping();
    let kept = b.st.store.load_channel_ops(&dm).unwrap().iter().filter_map(|r| b.st.open_op(r)).any(|s| holds(&s.body, "secret v"));
    assert!(!kept, "le texte modifié d'un message expiré est rangé pour toute la durée du bail");
}

/// Mallory joint un « fichier » portant l'identifiant de celui de Bob, puis supprime SON message.
#[test]
fn w6_deleting_my_message_does_not_delete_someone_elses_file() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (id, scope) = bobs_file(&mut a, &mut b, &mut m);
    let p = post(&m.id(), 2, 0, now_ms(), "", None, vec![AttachmentMeta { id: id.clone(), ..file_meta(&m.id(), 10) }]);
    let raw = encode(&p).unwrap();
    assert!(chat::decode_msg_op(&scope, &raw).is_err(), "Mallory annonce un fichier sous le numéro de celui de Bob");
    // Elle l'envoie quand même, puis supprime « son » message.
    let d = other_op(&m.id(), 3, now_ms(), MsgOpKind::Delete { msg: ids::derive('m', "message", &[scope.space.as_bytes(), scope.chan.as_bytes(), &raw]), of: None });
    let ops = vec![m.msg_op(&scope, &p), m.msg_op(&scope, &d)];
    a.get(&m.id(), &AppPayload::Ops { scope, ops });
    assert!(a.st.file(&id).is_some() && a.st.store.blob_path(&id).exists(), "le fichier de Bob a été détruit chez Alice par Mallory");
}

/// Un fichier de Bob, reçu par Alice dans un serveur où est aussi Mallory.
fn bobs_file(a: &mut Pc, b: &mut Pc, m: &mut Pc) -> (String, Scope) {
    let (sid, chan) = server(a, &mut [b, m]);
    let id = file_meta(&b.id(), 10).id;
    let scope = Scope { space: sid, chan };
    let s = b.msg_op(&scope, &post(&b.id(), 1, 0, now_ms(), "", None, vec![file_meta(&b.id(), 10)]));
    a.get(&b.id(), &AppPayload::Ops { scope: scope.clone(), ops: vec![s] });
    std::fs::write(a.st.store.blob_path(&id), b"contenu chiffre").unwrap();
    assert!(a.st.file(&id).is_some());
    (id, scope)
}

/// NOUVEAU (variante de w6 non couverte) : même chose avec un ordre d'effacement, une fin de bail
/// ou la disparition d'un salon, qui passent par `forget_file` sans vérifier à qui est le fichier.
#[test]
fn w6b_wiping_my_messages_does_not_delete_someone_elses_file() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (id, scope) = bobs_file(&mut a, &mut b, &mut m);
    let s = m.msg_op(&scope, &post(&m.id(), 2, 0, now_ms() - 2000, "", None, vec![AttachmentMeta { id: id.clone(), ..file_meta(&m.id(), 10) }]));
    a.get(&m.id(), &AppPayload::Ops { scope: scope.clone(), ops: vec![s] });
    let w = WipeOrder::issue(&m.st.identity, None, WipeScope::Conversation(ids::raw(&scope.space).unwrap()), now_ms() as u64 / 1000);
    a.get(&m.id(), &AppPayload::Wipe(encode(&w).unwrap()));
    assert!(a.st.file(&id).is_some() && a.st.store.blob_path(&id).exists(), "le fichier de Bob a été détruit chez Alice par l'effacement de Mallory");
}

fn encoded(img: image::DynamicImage, f: image::ImageFormat) -> Vec<u8> {
    let mut v = std::io::Cursor::new(Vec::new());
    img.write_to(&mut v, f).unwrap();
    v.into_inner()
}

/// Mallory porte l'avatar d'Alice puis « efface son compte » : l'image d'Alice disparaît.
#[test]
fn w7_wipe_does_not_remove_other_peoples_images() {
    let (mut a, mut m) = (pc("alice"), pc("mallory"));
    let png = encoded(image::DynamicImage::new_rgb8(4, 4), image::ImageFormat::Png);
    let h = a.st.add_asset(&png).unwrap();
    a.st.profile.avatar = Some(h);
    a.st.refresh_card().unwrap();
    m.st.profile.avatar = Some(h);
    m.st.refresh_card().unwrap();
    friends(&mut a, &mut m);
    let w = WipeOrder::issue(&m.st.identity, None, WipeScope::Everything, now_ms() as u64 / 1000);
    a.get(&m.id(), &AppPayload::Wipe(encode(&w).unwrap()));
    assert!(a.st.assets.contains(&h), "l'avatar d'Alice a été effacé de son propre PC");
}

// =============================================================== images

const GPS: &str = "GPS 48.8584 N 2.2945 E";

fn jpeg() -> Vec<u8> {
    encoded(image::DynamicImage::new_rgb8(8, 8), image::ImageFormat::Jpeg)
}

/// Rien de `GPS` ne sort : soit c'est retiré, soit l'envoi est refusé.
fn clean(b: &[u8]) -> bool {
    images::strip(b).map_or(true, |v| !holds(&v, GPS))
}

#[test]
fn i1_jpeg_trailing_data_is_removed() {
    let mut j = jpeg();
    j.extend_from_slice(b"\xff\xd8\xff\xe1\x00\x20Exif\0\0");
    j.extend_from_slice(GPS.as_bytes());
    assert!(clean(&j));
    let s = images::strip(&jpeg()).unwrap();
    assert!(image::load_from_memory(&s).is_ok(), "une image saine doit rester lisible");
}

#[test]
fn i2_strip_fails_closed() {
    let j = jpeg();
    let mut x = j[..2].to_vec();
    x.extend_from_slice(b"\xff\xe1");
    x.extend_from_slice(&((2 + 6 + GPS.len()) as u16).to_be_bytes());
    x.extend_from_slice(b"Exif\0\0");
    x.extend_from_slice(GPS.as_bytes());
    x.push(0); // octet parasite
    x.extend_from_slice(&j[2..]);
    assert!(clean(&x), "position GPS envoyée en silence");
}

#[test]
fn i3_gif_png_webp_comments_are_removed() {
    let mut g = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff".to_vec();
    g.extend_from_slice(&[0x21, 0xfe, GPS.len() as u8]);
    g.extend_from_slice(GPS.as_bytes());
    g.push(0);
    g.extend_from_slice(b"\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b");
    assert!(clean(&g));
    assert!(images::strip(&g).is_ok(), "GIF valable refusé");
    g.extend_from_slice(GPS.as_bytes());
    assert!(clean(&g), "après la fin du GIF");
    // PNG : bloc eXIf, bloc inconnu, et données après IEND.
    let p = encoded(image::DynamicImage::new_rgb8(4, 4), image::ImageFormat::Png);
    for kind in [b"eXIf", b"tEXt", b"abCd"] {
        let mut x = p[..33].to_vec();
        x.extend_from_slice(&(GPS.len() as u32).to_be_bytes());
        x.extend_from_slice(kind);
        x.extend_from_slice(GPS.as_bytes());
        x.extend_from_slice(&[0; 4]);
        x.extend_from_slice(&p[33..]);
        assert!(clean(&x), "bloc {}", String::from_utf8_lossy(kind));
    }
    let mut x = p.clone();
    x.extend_from_slice(GPS.as_bytes());
    assert!(clean(&x), "après la fin du PNG");
    // WebP : blocs EXIF, XMP et inconnu.
    let w = encoded(image::DynamicImage::new_rgb8(4, 4), image::ImageFormat::WebP);
    for kind in [b"EXIF", b"XMP ", b"zzzz"] {
        let mut x = w.clone();
        x.extend_from_slice(kind);
        x.extend_from_slice(&(GPS.len() as u32).to_le_bytes());
        x.extend_from_slice(GPS.as_bytes());
        let n = (x.len() - 8) as u32;
        x[4..8].copy_from_slice(&n.to_le_bytes());
        assert!(clean(&x), "bloc {}", String::from_utf8_lossy(kind));
    }
}

/// Fichiers tronqués ou mutilés : jamais de panique.
#[test]
fn i4_malformed_images_do_not_panic() {
    let _ = images::strip(&[0xff, 0xd8, 0xff, 0xe1, 0, 0, 0, 0, 0, 0]);
    let img = image::DynamicImage::new_rgb8(4, 4);
    for f in [image::ImageFormat::Jpeg, image::ImageFormat::Png, image::ImageFormat::Gif, image::ImageFormat::WebP] {
        let b = encoded(img.clone(), f);
        for n in 0..b.len() {
            let _ = images::strip(&b[..n]);
            for v in [0u8, 0x7f, 0xff] {
                let mut x = b.clone();
                x[n] = v;
                let _ = images::strip(&x);
                let _ = images::check_asset(&x);
            }
        }
    }
}

/// Petite image, dimensions géantes : acceptée puis décodée par la WebView.
#[test]
fn i5_received_assets_have_bounded_dimensions() {
    let (mut a, mut m) = (pc("alice"), pc("mallory"));
    let png = {
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        let mut v = Vec::new();
        image::DynamicImage::new_luma8(20_000, 20_000).write_with_encoder(PngEncoder::new_with_quality(&mut v, CompressionType::Best, FilterType::NoFilter)).unwrap();
        v
    };
    assert!(png.len() < images::MAX_ASSET, "{} octets", png.len());
    let h = *blake3::hash(&png).as_bytes();
    m.st.profile.avatar = Some(h);
    m.st.refresh_card().unwrap();
    friends(&mut a, &mut m);
    a.get(&m.id(), &AppPayload::Asset(png));
    assert!(!a.st.assets.contains(&h), "image de 400 millions de pixels acceptée comme avatar");
}

// =============================================================== témoins (doivent réussir)

#[test]
fn ok1_messages_reach_the_right_people_only() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    a.st.send_message(&chan, "bonjour tous", None, vec![]).unwrap();
    let priv_ = ids::child('c', &a.st.server_op(&sid, new_channel(true)).unwrap());
    a.st.send_message(&priv_, "salaires", None, vec![]).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    assert_eq!((b.texts(&chan), m.texts(&chan)), (vec!["bonjour tous".to_string()], vec!["bonjour tous".to_string()]));
    assert!(m.texts(&priv_).is_empty() && b.texts(&priv_).is_empty());
    a.get(&m.id(), &AppPayload::SyncHave { scope: Scope { space: sid, chan: priv_ }, days: vec![(today(), vec![])] });
    assert!(!a.queued(&m.id()).iter().any(|p| matches!(p, AppPayload::Ops { .. })));
    let ab = friends(&mut a, &mut b);
    a.st.send_message(&ab, "mp", None, vec![]).unwrap();
    assert!(!a.queued(&m.id()).iter().any(|p| matches!(p, AppPayload::Ops { .. } | AppPayload::DmOps { .. })));
    pump(&mut [&mut a, &mut b, &mut m]);
    assert_eq!(b.texts(&ab), ["mp"]);
}

#[test]
fn ok2_replays_and_forgeries_are_refused() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    let other = ids::child('c', &a.st.server_op(&sid, new_channel(false)).unwrap());
    pump(&mut [&mut a, &mut b, &mut m]);
    let here = Scope { space: sid.clone(), chan: chan.clone() };
    let there = Scope { space: sid.clone(), chan: other.clone() };
    let s = b.msg_op(&here, &post(&b.id(), 1, 0, now_ms(), "vrai", None, vec![]));
    a.get(&m.id(), &AppPayload::Ops { scope: there.clone(), ops: vec![s] });
    let s = m.msg_op(&there, &post(&b.id(), 1, 0, now_ms(), "faux", None, vec![]));
    a.get(&m.id(), &AppPayload::Ops { scope: there, ops: vec![s] });
    assert!(a.texts(&other).is_empty());
    let p = post(&b.id(), 1, 0, now_ms(), "vrai", None, vec![]);
    let s = b.msg_op(&here, &p);
    a.get(&b.id(), &AppPayload::Ops { scope: here.clone(), ops: vec![s] });
    let id = mid(&here, &p);
    let e = m.msg_op(&here, &other_op(&m.id(), 9, now_ms(), MsgOpKind::Edit { msg: id.clone(), content: "pirate".into(), expires: None }));
    let d = m.msg_op(&here, &other_op(&m.id(), 10, now_ms(), MsgOpKind::Delete { msg: id, of: None }));
    a.get(&m.id(), &AppPayload::Ops { scope: here.clone(), ops: vec![e, d] });
    assert_eq!(a.texts(&chan), ["vrai"]);
    // Ordre d'effacement de Bob présenté par Mallory ; puis vieil ordre rejoué.
    let w = WipeOrder::issue(&b.st.identity, None, WipeScope::Everything, now_ms() as u64 / 1000 + 5);
    a.get(&m.id(), &AppPayload::Wipe(encode(&w).unwrap()));
    assert_eq!(a.texts(&chan), ["vrai"]);
    let w = WipeOrder::issue(&b.st.identity, None, WipeScope::Everything, now_ms() as u64 / 1000 - 3600);
    a.get(&b.id(), &AppPayload::Wipe(encode(&w).unwrap()));
    assert_eq!(a.texts(&chan), ["vrai"]);
    // Expulsée, Mallory ne poste plus en direct, même en antidatant `srv`.
    let old = a.slog(&sid).state().max_lamport;
    a.st.server_op(&sid, ServerOpKind::Kick { user: m.id(), reason: String::new() }).unwrap();
    let s = m.msg_op(&here, &post(&m.id(), 11, old, now_ms(), "encore", None, vec![]));
    a.get(&m.id(), &AppPayload::Ops { scope: here, ops: vec![s] });
    assert_eq!(a.texts(&chan), ["vrai"]);
    // Une simple membre n'expulse personne.
    let op = b.srv_op(&sid, &a.slog(&sid), ServerOpKind::Kick { user: a.id(), reason: String::new() });
    a.get(&b.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![op] });
    assert!(a.slog(&sid).state().is_member(&a.id()));
}

#[test]
fn ok3_strangers_and_replayed_handshakes() {
    let (mut a, mut b, m) = (pc("alice"), pc("bob"), pc("mallory"));
    a.get(&m.id(), &AppPayload::Hello { card: m.st.my_card.clone(), build: BuildProof::default() });
    let dm = dm_id(&a.id(), &m.id());
    a.get(&m.id(), &AppPayload::DmOps { scope: Scope { space: dm.clone(), chan: dm.clone() }, ops: vec![encode(&post(&m.id(), 1, 0, now_ms(), "x", None, vec![])).unwrap()] });
    assert!(!a.st.dms.contains_key(&dm));
    meet(&mut a, &mut b);
    let ct = a.st.encrypt_for(&b.id(), b"un").unwrap().1;
    assert_eq!(b.st.decrypt_from(a.node(), &ct).unwrap().1, b"un");
    assert!(b.st.decrypt_from(a.node(), &ct).is_err(), "rejeu");
    b.st.sessions.get_mut(&a.node()).unwrap().list.clear();
    assert!(b.st.decrypt_from(a.node(), &ct).is_err(), "rejeu de poignée de main");
    let ct2 = a.st.encrypt_for(&b.id(), b"deux").unwrap().1;
    assert!(b.st.decrypt_from(m.node(), &ct2).is_err(), "mauvais appareil");
}

#[test]
fn ok4_plain_exif_is_removed_and_small_assets_are_accepted() {
    let j = jpeg();
    let mut x = j[..2].to_vec();
    x.extend_from_slice(b"\xff\xe1");
    x.extend_from_slice(&((2 + 6 + GPS.len()) as u16).to_be_bytes());
    x.extend_from_slice(b"Exif\0\0");
    x.extend_from_slice(GPS.as_bytes());
    x.extend_from_slice(&j[2..]);
    assert!(holds(&x, GPS) && !holds(&images::strip(&x).unwrap(), GPS));
    let (mut a, mut m) = (pc("alice"), pc("mallory"));
    let png = encoded(image::DynamicImage::new_luma8(8, 8), image::ImageFormat::Png);
    let h = *blake3::hash(&png).as_bytes();
    m.st.profile.avatar = Some(h);
    m.st.refresh_card().unwrap();
    friends(&mut a, &mut m);
    a.get(&m.id(), &AppPayload::Asset(png));
    assert!(a.st.assets.contains(&h));
}

// =============================================================== DEUXIÈME PASSE
// Défauts nouveaux ou restants. Même convention : l'échec prouve le défaut.

/// Journaux seuls (aucune signature : elle est vérifiée au-dessus) : opération écrite par `who`
/// comme s'il ne connaissait que `seen`.
fn lop(seen: &ServerLog, id: &str, who: &str, kind: ServerOpKind) -> ServerOp {
    ServerOp { id: id.into(), lamport: seen.next_lamport(), parents: seen.heads(), salt: [0; 16], author: who.into(), at: 1_000, kind, extra: Vec::new() }
}

fn put(l: &mut ServerLog, id: &str, who: &str, kind: ServerOpKind) {
    let op = lop(l, id, who, kind);
    assert_eq!(l.extend(vec![op]).len(), 1, "{id}");
}

/// Serveur d'« o » avec ces membres.
fn small(members: &[&str]) -> ServerLog {
    let mut l = ServerLog::new("s");
    l.extend(vec![ServerOp { id: "g".into(), lamport: 1, parents: vec![], salt: [0; 16], author: "o".into(), at: 1, kind: ServerOpKind::CreateServer { name: "S".into() }, extra: Vec::new() }]);
    for m in members {
        put(&mut l, &format!("add-{m}"), "o", add(m));
    }
    l
}

fn roles(user: &str, r: &[&str]) -> ServerOpKind {
    ServerOpKind::SetMemberRoles { user: user.into(), roles: r.iter().map(|x| x.to_string()).collect() }
}

fn cat(n: &str) -> ServerOpKind {
    ServerOpKind::CreateCategory { name: n.into() }
}

fn nick(user: &str, n: &str) -> ServerOpKind {
    ServerOpKind::SetNickname { user: user.into(), nickname: Some(n.into()) }
}

/// Échange tout jusqu'à ce que plus rien ne passe.
fn exchange(logs: &mut [ServerLog]) {
    loop {
        let mut moved = false;
        for i in 0..logs.len() {
            for j in 0..logs.len() {
                let new: Vec<ServerOp> = logs[i].ops().iter().filter(|o| !logs[j].contains(&o.id)).cloned().collect();
                moved |= !new.is_empty() && !logs[j].extend(new).is_empty();
            }
        }
        if !moved {
            return;
        }
    }
}

/// Expulsée, l'ex-admin antidate « je donne les droits à mon complice » PUIS « je pars ».
/// Au rejeu elle n'est plus membre quand vient l'expulsion : celle-ci échoue, donc n'annule rien.
#[test]
fn n30_backdated_leave_does_not_disarm_the_kick() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _) = server(&mut a, &mut [&mut b, &mut m]);
    give_role(&mut a, &sid, &m.id(), &[Permission::Administrator]);
    let lo = ids::child('r', &a.st.server_op(&sid, new_role("bas")).unwrap());
    let old = a.slog(&sid);
    for i in 0..4 {
        a.st.server_op(&sid, cat(&format!("divers {i}"))).unwrap();
    }
    a.st.server_op(&sid, ServerOpKind::Kick { user: m.id(), reason: String::new() }).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    let l = old.next_lamport();
    let x = m.srv_raw(&sid, old.heads(), l, role_op(&lo, Permission::Administrator.bit()));
    let y = m.srv_raw(&sid, vec![sid_of(&sid, &x)], l + 1, ServerOpKind::SetMemberRoles { user: b.id(), roles: vec![lo] });
    let z = m.srv_raw(&sid, vec![sid_of(&sid, &y)], l + 2, ServerOpKind::Leave);
    a.get(&b.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![x, y, z] });
    assert!(!a.slog(&sid).state().has(&b.id(), Permission::Administrator), "APRÈS son expulsion, Mallory a nommé son complice administrateur");
}

/// Même tour contre un simple retrait de rôle. (a) elle part avant ; (b) elle supprime avant un
/// petit rôle cité par la décision, qui devient invalide en entier : Mallory RESTE administratrice.
#[test]
fn n31_a_demotion_cannot_be_disarmed_afterwards() {
    let mut bad = Vec::new();
    for case in ["départ", "rôle supprimé"] {
        let mut l = small(&["m", "x"]);
        for r in ["ra", "rb", "rc"] {
            put(&mut l, r, "o", new_role(r));
        }
        let [ra, rb, rc] = ["ra", "rb", "rc"].map(|i| ids::child('r', i));
        put(&mut l, "p", "o", role_op(&ra, Permission::Administrator.bit()));
        put(&mut l, "g1", "o", roles("m", &[&ra, &rc]));
        let mut old = l.clone();
        for i in 0..5 {
            put(&mut l, &format!("k{i}"), "o", cat("divers"));
        }
        put(&mut l, "retrait", "o", roles("m", &[&rc])); // plus admin, garde le petit rôle
        assert!(!l.state().has("m", Permission::ManageRoles));
        let v = match case {
            "départ" => vec![("e1", role_op(&rb, Permission::Administrator.bit())), ("e2", roles("x", &[&rb])), ("e3", ServerOpKind::Leave)],
            _ => vec![("e1", ServerOpKind::DeleteRole { id: rc.clone() })],
        };
        let mut evil = Vec::new();
        for (id, k) in v {
            let op = lop(&old, id, "m", k);
            old.extend(vec![op.clone()]);
            evil.push(op);
        }
        l.extend(evil);
        if ["m", "x"].iter().any(|u| l.state().has(u, Permission::Administrator)) {
            bad.push(case);
        }
    }
    assert!(bad.is_empty(), "retrait de droits désarmé après coup par : {bad:?}");
}

/// Témoin : un bannissement, lui, résiste (il s'applique même à quelqu'un de déjà parti).
#[test]
fn ok5_a_ban_survives_a_backdated_leave() {
    let mut l = small(&["m", "x"]);
    put(&mut l, "ra", "o", new_role("Admin"));
    let ra = ids::child('r', "ra");
    put(&mut l, "p", "o", role_op(&ra, Permission::Administrator.bit()));
    put(&mut l, "g1", "o", roles("m", &[&ra]));
    let mut old = l.clone();
    for i in 0..5 {
        put(&mut l, &format!("k{i}"), "o", cat("divers"));
    }
    put(&mut l, "ban", "o", ServerOpKind::Ban { user: "m".into(), reason: String::new() });
    let mut evil = Vec::new();
    for (id, k) in [("e0", new_role("Bas")), ("e1", add("intrus")), ("e2", ServerOpKind::Leave)] {
        let op = lop(&old, id, "m", k);
        old.extend(vec![op.clone()]);
        evil.push(op);
    }
    l.extend(evil);
    assert!(!l.state().is_member("intrus") && !l.state().is_member("m") && l.state().roles.len() == 1);
}

/// L'ancien propriétaire reprend le serveur qu'il a cédé.
#[test]
fn n26_a_transfer_of_ownership_is_final() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let (sid, _) = server(&mut a, &mut [&mut b]);
    let old = a.slog(&sid);
    a.st.server_op(&sid, cat("divers")).unwrap();
    a.st.server_op(&sid, ServerOpKind::TransferOwnership { to: b.id() }).unwrap();
    pump(&mut [&mut a, &mut b]);
    b.st.server_op(&sid, cat("chez bob")).unwrap();
    assert_eq!(b.slog(&sid).state().owner, b.id());
    let op = a.srv_op(&sid, &old, ServerOpKind::TransferOwnership { to: a.id() }); // « à moi-même », antidaté
    b.get(&a.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![op] });
    assert_eq!(b.slog(&sid).state().owner, b.id(), "Alice a repris le serveur, chez Bob aussi");
}

/// … ou le supprime chez tout le monde.
#[test]
fn n26b_a_former_owner_cannot_delete_the_server() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let (sid, chan) = server(&mut a, &mut [&mut b]);
    let old = a.slog(&sid);
    a.st.server_op(&sid, cat("divers")).unwrap();
    a.st.server_op(&sid, ServerOpKind::TransferOwnership { to: b.id() }).unwrap();
    pump(&mut [&mut a, &mut b]);
    b.st.send_message(&chan, "des années d'histoire", None, vec![]).unwrap();
    let op = a.srv_op(&sid, &old, ServerOpKind::DeleteServer);
    b.get(&a.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![op] });
    assert!(b.has_space(&sid), "serveur et historique effacés chez Bob par l'ancienne propriétaire");
}

/// Un modérateur (gérer les rôles) vide, en l'antidatant, un rôle décoratif porté par la
/// propriétaire : tout ce qu'elle a fait depuis est annulé.
#[test]
fn n1_a_moderator_cannot_annul_what_the_owner_did() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, _) = server(&mut a, &mut [&mut b, &mut m]);
    give_role(&mut a, &sid, &m.id(), &[Permission::ViewChannel, Permission::ManageRoles]);
    let aid = a.id();
    let deco = give_role(&mut a, &sid, &aid, &[Permission::ViewChannel, Permission::AttachFiles]);
    let old = a.slog(&sid);
    let c = ids::child('c', &a.st.server_op(&sid, new_channel(false)).unwrap());
    a.st.send_message(&c, "le travail de la propriétaire", None, vec![]).unwrap();
    pump(&mut [&mut a, &mut b, &mut m]);
    let op = m.srv_op(&sid, &old, role_op(&deco, 0));
    a.get(&m.id(), &AppPayload::ServerOps { server: sid.clone(), ops: vec![op] });
    assert!(a.slog(&sid).state().channels.contains_key(&c), "le salon de la propriétaire a disparu");
    assert_eq!(a.texts(&c), ["le travail de la propriétaire"]);
}

/// Un modérateur antidate une expulsion : tous ceux que la personne avait invités depuis partent.
#[test]
fn n2_a_backdated_kick_does_not_erase_past_work() {
    let mut l = small(&["b", "m"]);
    put(&mut l, "r", "o", new_role("Modo"));
    let r = ids::child('r', "r");
    put(&mut l, "p", "o", role_op(&r, Permission::KickMembers.bit()));
    put(&mut l, "g1", "o", roles("m", &[&r]));
    let old = l.clone();
    for u in ["c", "d", "e"] {
        put(&mut l, &format!("inv-{u}"), "b", add(u));
        put(&mut l, &format!("n-{u}"), u, nick(u, "moi"));
    }
    assert_eq!(l.state().members.len(), 6);
    // Choix : sans aucun autre témoin que Bob et ses invités, l'expulsion l'emporte (sinon une
    // personne bannie ferait entrer n'importe qui après coup). Un tiers suffit à les garder.
    put(&mut l, "vie", "o", cat("la vie continue"));
    l.extend(vec![lop(&old, "kick", "m", ServerOpKind::Kick { user: "b".into(), reason: String::new() })]);
    assert!(["c", "d", "e"].iter().all(|u| l.state().is_member(u)), "membres restants : {:?}", l.state().members.keys());
}

/// Mallory ajoute Zoé, d'autres écrivent à la suite ; en même temps la propriétaire expulse
/// Mallory. Les deux moitiés du serveur ne se rejoignent plus jamais.
#[test]
fn n3_replicas_always_converge() {
    let base = small(&["b", "m"]);
    let (mut o, mut b) = (base.clone(), base.clone());
    put(&mut b, "add-z", "m", add("z"));
    put(&mut b, "nz", "z", nick("z", "Zoé"));
    put(&mut b, "nb", "b", nick("b", "Bob"));
    put(&mut o, "kick", "o", ServerOpKind::Kick { user: "m".into(), reason: String::new() });
    let mut v = [o, b];
    exchange(&mut v);
    // Bob, innocent, continue de vivre sur le serveur.
    let op = lop(&v[1], "nb2", "b", nick("b", "Bobby"));
    v[1].extend(vec![op]);
    exchange(&mut v);
    assert_eq!(v[0].op_ids(), v[1].op_ids(), "journaux différents pour toujours ; surnom de Bob : {:?} / {:?}", v[0].state().members["b"].nickname, v[1].state().members["b"].nickname);
}

/// Hasard : quatre membres agissent, se synchronisent à moitié, puis complètement.
#[test]
fn n3b_random_histories_converge() {
    let (mut split, mut drift, runs) = (Vec::new(), Vec::new(), 400u64);
    for seed in 1..=runs {
        let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut rnd = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as usize % n
        };
        let mut base = small(&["a", "b", "c"]);
        put(&mut base, "r1", "o", new_role("Admin"));
        put(&mut base, "r2", "o", new_role("Modo"));
        let r: Vec<String> = ["r1", "r2"].iter().map(|i| ids::child('r', i)).collect();
        put(&mut base, "p1", "o", role_op(&r[0], Permission::Administrator.bit()));
        put(&mut base, "p2", "o", role_op(&r[1], perms_from_slice(&[Permission::ManageRoles, Permission::KickMembers, Permission::CreateInvite])));
        put(&mut base, "ga", "o", roles("a", &[&r[0]]));
        put(&mut base, "gb", "o", roles("b", &[&r[1]]));
        let who = ["o", "a", "b", "c", "z"];
        let mut v = vec![base; 4];
        for n in 0..14 {
            let i = rnd(4);
            let (w, t) = (who[rnd(5)], who[rnd(5)]);
            let k = match rnd(8) {
                0 => ServerOpKind::Kick { user: t.into(), reason: String::new() },
                1 => add(t),
                2 => roles(t, &[]),
                3 => roles(t, &[&r[rnd(2)]]),
                4 => role_op(&r[rnd(2)], Permission::CreateInvite.bit()),
                5 => nick(w, "x"),
                6 => cat("c"),
                _ => ServerOpKind::Leave,
            };
            let op = lop(&v[i], &format!("x{n:02}"), w, k);
            if v[i].check(&op).is_ok() {
                v[i].extend(vec![op]); // une appli honnête n'écrit que ce qui est permis
            }
            if rnd(3) == 0 {
                let j = rnd(4);
                let ops = v[i].ops().to_vec();
                v[j].extend(ops);
            }
        }
        exchange(&mut v);
        if v.iter().any(|l| l.op_ids() != v[0].op_ids()) {
            split.push(seed);
        } else if v.iter().any(|l| l.state() != v[0].state()) {
            drift.push(seed);
        }
    }
    assert!(split.is_empty() && drift.is_empty(), "sur {runs} histoires : {} journaux séparés à jamais (ex. {:?}), {} états différents avec le même journal", split.len(), split.first(), drift.len());
}

/// Coût du retrait de droits : une expulsée dépose n opérations antidatées à la suite.
#[test]
fn n4_removal_cost_is_not_quadratic() {
    let time = |n: usize| {
        let mut l = small(&["m"]);
        put(&mut l, "r", "o", new_role("Admin"));
        let r = ids::child('r', "r");
        put(&mut l, "p", "o", role_op(&r, Permission::Administrator.bit()));
        put(&mut l, "g2", "o", roles("m", &[&r]));
        let old = l.clone();
        put(&mut l, "kick", "o", ServerOpKind::Kick { user: "m".into(), reason: String::new() });
        let mut parent = old.heads();
        let ops: Vec<ServerOp> = (0..n)
            .map(|i| {
                let id = format!("o{i:032x}");
                ServerOp { id: id.clone(), lamport: old.next_lamport() + i as u64, parents: std::mem::replace(&mut parent, vec![id]), salt: [0; 16], author: "m".into(), at: 1, kind: cat("x"), extra: Vec::new() }
            })
            .collect();
        let t = std::time::Instant::now();
        l.extend(ops);
        t.elapsed().as_secs_f64()
    };
    let (t1, t2) = (time(1000), time(4000));
    println!("1000 opérations : {t1:.2} s ; 4000 : {t2:.2} s");
    if !cfg!(debug_assertions) {
        println!("version optimisée, 6400 opérations : {:.1} s", time(6400));
    }
    assert!(t2 / t1 < 8.0, "4 fois plus d'opérations coûtent {:.0} fois plus ({t2:.1} s pour 4000)", t2 / t1);
}

/// Une simple membre remplit le journal (surnoms) : la propriétaire ne peut plus rien faire.
#[test]
fn n5_one_member_cannot_fill_the_log() {
    let mut l = small(&["m"]);
    let (h, base) = (l.heads(), l.next_lamport());
    let ops = (0..20_000).map(|i| ServerOp { id: format!("o{i:032x}"), lamport: base, parents: h.clone(), salt: [0; 16], author: "m".into(), at: 1, kind: nick("m", "x"), extra: Vec::new() }).collect();
    let t = std::time::Instant::now();
    l.extend(ops);
    println!("20 000 surnoms : {:.1} s", t.elapsed().as_secs_f64());
    let op = lop(&l, "kick", "o", ServerOpKind::Kick { user: "m".into(), reason: String::new() });
    let t = std::time::Instant::now();
    let added = l.extend(vec![op]).len();
    println!("une opération de plus : {:.2} s", t.elapsed().as_secs_f64());
    assert!(added == 1 && !l.state().is_member("m"), "journal plein : la propriétaire ne peut même plus expulser Mallory");
}

/// Retirer un droit à @everyone n'est pas traité comme un retrait : on antidate autour.
#[test]
fn n6_removing_a_right_from_everyone_cannot_be_backdated_around() {
    let mut l = small(&["m"]);
    let old = l.clone();
    let p = Permission::everyone_defaults() & !Permission::CreateInvite.bit();
    put(&mut l, "ferme", "o", role_op("s", p));
    assert!(!l.state().has("m", Permission::CreateInvite));
    l.extend(vec![lop(&old, "inv", "m", add("intrus"))]);
    assert!(!l.state().is_member("intrus"), "invitation antidatée acceptée après la fermeture");
}

/// Mallory crée plus de 32 têtes : la propriétaire ne cite plus que celles-là, et sa prochaine
/// décision « ne connaît pas » le travail récent des autres.
#[test]
fn n7_flooding_heads_does_not_hide_known_work() {
    let mut l = small(&["b", "m"]);
    put(&mut l, "r", "o", new_role("Modo"));
    let r = ids::child('r', "r");
    put(&mut l, "p", "o", role_op(&r, Permission::ManageChannels.bit()));
    put(&mut l, "g1", "o", roles("b", &[&r]));
    let old = l.clone();
    put(&mut l, "travail", "b", cat("créée par Bob, connue de tous"));
    let k = l.state().categories.len();
    let flood = (0..40).map(|i| ServerOp { id: format!("z{i:02}"), ..lop(&old, "", "m", nick("m", "x")) }).collect();
    l.extend(flood);
    // Bien après, la propriétaire retire son rôle à Bob (rien à lui reprocher).
    put(&mut l, "fin", "o", roles("b", &[]));
    assert_eq!(l.state().categories.len(), k, "le travail de Bob, antérieur et connu, a été annulé");
}

/// Bob a contribué puis utilisé « Panique ». Plus personne ne peut rejoindre le serveur.
#[test]
fn n8_a_server_stays_joinable_after_a_member_panics() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (sid, chan) = server(&mut a, &mut [&mut b]);
    let k = nick(&b.id(), "Bobby");
    b.st.server_op(&sid, k).unwrap();
    pump(&mut [&mut a, &mut b]);
    a.st.send_message(&chan, "bienvenue", None, vec![]).unwrap();
    let w = WipeOrder::issue(&b.st.identity, None, WipeScope::Everything, now_ms() as u64 / 1000);
    a.get(&b.id(), &AppPayload::Wipe(encode(&w).unwrap()));
    a.st.outbox.clear();
    meet(&mut a, &mut c);
    let cid = c.id();
    c.st.joining.insert(sid.clone(), a.id());
    a.st.server_op(&sid, add(&cid)).unwrap();
    a.st.welcome(&cid, &sid);
    pump(&mut [&mut a, &mut c]);
    assert!(c.has_space(&sid), "Carol n'entre pas : elle ne peut pas vérifier l'opération de Bob");
    assert_eq!(c.texts(&chan), ["bienvenue"]);
}

/// Expulsé pendant son absence, Bob croise d'abord un autre membre.
#[test]
fn n9_an_expelled_member_learns_it_from_anyone() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (sid, _) = server(&mut a, &mut [&mut b, &mut c]);
    a.st.server_op(&sid, cat("pendant son absence")).unwrap();
    let u = b.id();
    a.st.server_op(&sid, ServerOpKind::Kick { user: u, reason: String::new() }).unwrap();
    pump(&mut [&mut a, &mut c]);
    let cid = c.id();
    b.st.offer_sync(&cid);
    assert!(!b.queued(&cid).is_empty(), "mise en place");
    pump(&mut [&mut b, &mut c]);
    assert!(!b.has_space(&sid), "Bob garde le serveur et son historique : la preuve envoyée s'appuie sur des opérations qu'il n'a pas");
}

/// Un ami annonce des dizaines de groupes dont je ne fais pas partie.
#[test]
fn n10_arriving_spaces_are_bounded() {
    let (mut a, mut m) = (pc("alice"), pc("mallory"));
    friends(&mut a, &mut m);
    for _ in 0..60 {
        let g = m.st.create_space(ServerOpKind::CreateGroup { name: "x".into(), members: vec!["ab".repeat(32)] }).unwrap();
        let ops = m.st.server_ops_signed(&g);
        a.get(&m.id(), &AppPayload::ServerOps { server: g, ops });
    }
    a.st.housekeeping();
    assert!(a.st.arriving.len() <= 16, "{} journaux gardés en mémoire (64 Mo permis chacun), jamais oubliés", a.st.arriving.len());
}

/// Quatre relais dans mes réglages : ma propre carte devient irrecevable pour tous.
#[test]
fn n12_my_own_card_is_always_acceptable() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    friends(&mut a, &mut b);
    for i in 0..4 {
        a.st.relays.push(RelayRec { desc: format!("https://r{i}.example.org/#jeton"), label: "x".into(), mailbox: None });
    }
    a.st.refresh_card().unwrap();
    let r = b.st.learn_card(&a.st.my_card.clone(), None, false, None);
    assert!(r.is_ok(), "carte d'Alice refusée partout : {r:?}");
}

/// L'écart d'horloge toléré est relatif : des messages disparus entre-temps rendent la suite
/// inacceptable pour les nouveaux venus (et pour un appareil restauré).
#[test]
fn n13_newcomers_receive_history_after_a_lamport_jump() {
    let (mut a, mut m, mut c) = (pc("alice"), pc("mallory"), pc("carol"));
    let (sid, chan) = server(&mut a, &mut [&mut m]);
    let scope = Scope { space: sid.clone(), chan: chan.clone() };
    for l in [9_000, 18_000] {
        let s = m.msg_op(&scope, &post(&m.id(), l, 0, now_ms() - 2_000, "x", None, vec![]));
        a.get(&m.id(), &AppPayload::Ops { scope: scope.clone(), ops: vec![s] });
    }
    assert_eq!(a.texts(&chan).len(), 2, "mise en place");
    a.st.send_message(&chan, "message normal d'Alice", None, vec![]).unwrap();
    let w = WipeOrder::issue(&m.st.identity, None, WipeScope::Conversation(ids::raw(&sid).unwrap()), now_ms() as u64 / 1000 - 1);
    a.get(&m.id(), &AppPayload::Wipe(encode(&w).unwrap()));
    assert_eq!(a.texts(&chan), ["message normal d'Alice"], "mise en place");
    a.st.outbox.clear();
    let cid = c.id();
    meet(&mut a, &mut c);
    meet(&mut c, &mut m);
    c.st.joining.insert(sid.clone(), a.id());
    a.st.server_op(&sid, add(&cid)).unwrap();
    a.st.welcome(&cid, &sid);
    pump(&mut [&mut a, &mut c]);
    assert!(c.has_space(&sid), "mise en place");
    a.st.send_message(&chan, "bienvenue Carol", None, vec![]).unwrap();
    pump(&mut [&mut a, &mut c]);
    assert_eq!(c.texts(&chan), ["message normal d'Alice", "bienvenue Carol"], "Carol ne verra jamais rien dans ce salon");
}

/// Absente plus longtemps que le bail de Bob : ce que Bob lui a écrit PENDANT l'absence est jeté.
#[test]
fn n14_messages_sent_during_a_long_absence_survive_the_lease_expiry() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    b.st.send_message(&dm, "ancien", None, vec![]).unwrap();
    pump(&mut [&mut a, &mut b]);
    assert_eq!(a.texts(&dm), ["ancien"]);
    // Alice est absente ; Bob lui écrit (ça attend dans la file ou la boîte aux lettres).
    std::thread::sleep(std::time::Duration::from_millis(20));
    b.st.send_message(&dm, "écrit pendant ton absence", None, vec![]).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    // Elle revient après l'échéance du dernier bail reçu ; le ménage passe avant le courrier.
    for l in a.st.leases.values_mut() {
        l.expires_at = now_ms() - 1;
    }
    a.st.housekeeping();
    assert!(a.texts(&dm).is_empty(), "l'ancien message part avec son bail : normal");
    pump(&mut [&mut a, &mut b]);
    assert_eq!(a.texts(&dm), ["écrit pendant ton absence"], "message récent jeté ET acquitté : perdu pour toujours");
}

/// Message d'une personne partie, connu d'un seul simple membre : refusé, et renvoyé sans fin.
#[test]
fn n15_refused_history_is_not_resent_forever() {
    let (mut a, mut b, mut c, mut d) = (pc("alice"), pc("bob"), pc("carol"), pc("dan"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut c, &mut d]);
    c.st.send_message(&chan, "adieu", None, vec![]).unwrap();
    pump(&mut [&mut b, &mut c]); // seul Bob le reçoit
    c.st.outbox.clear();
    c.st.server_op(&sid, ServerOpKind::Leave).unwrap();
    pump(&mut [&mut a, &mut b, &mut c, &mut d]);
    assert_eq!(b.texts(&chan), ["adieu"], "mise en place");
    let mut sent = Vec::new();
    for _ in 0..3 {
        let did = d.id();
        b.st.offer_sync(&did);
        pump(&mut [&mut b]);
        // Un tour de comparaison, à la main, pour compter les renvois.
        for p in b.queued(&did) {
            d.get(&b.id(), &p);
        }
        b.st.outbox.clear();
        let bid = b.id();
        for p in d.queued(&bid) {
            b.get(&did, &p);
        }
        d.st.outbox.clear();
        sent.push(b.queued(&did).iter().filter(|p| matches!(p, AppPayload::Ops { .. })).count());
        for p in b.queued(&did) {
            d.get(&bid, &p);
        }
        b.st.outbox.clear();
    }
    assert!(d.texts(&chan) == ["adieu"] || sent[1..] == [0, 0], "Dan n'a jamais le message ({:?}) mais Bob le renvoie à chaque connexion : {sent:?}", d.texts(&chan));
}

/// Un lot de rattrapage contient deux messages ; en effacer un retire aussi l'autre de la file.
#[test]
fn n16_deleting_one_message_keeps_the_others_queued() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let m1 = a.st.send_message(&dm, "à supprimer", None, vec![]).unwrap().id;
    a.st.send_message(&dm, "à garder", None, vec![]).unwrap();
    a.st.outbox.clear(); // perdus en route ; Bob compare et les redemande
    a.get(&b.id(), &AppPayload::SyncHave { scope: Scope { space: dm.clone(), chan: dm.clone() }, days: vec![(today(), vec![])] });
    let has = |a: &Pc, t: &str| a.queued(&b.id()).iter().any(|p| matches!(p, AppPayload::DmOps { ops, .. } if ops.iter().any(|o| holds(o, t))));
    assert!(has(&a, "à garder") && has(&a, "à supprimer"), "mise en place");
    a.st.publish(&dm, MsgOpKind::Delete { msg: m1, of: None }).unwrap();
    assert!(!has(&a, "à supprimer"));
    assert!(has(&a, "à garder"), "l'autre message n'attend plus Bob : il ne le recevra pas par la boîte aux lettres");
}

/// Un vieux « je te retire de mes amis », jamais accusé, est renvoyé après une réconciliation.
#[test]
fn n17_requeue_does_not_replay_stale_commands() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    friends(&mut a, &mut b);
    let (aid, bid) = (a.id(), b.id());
    a.st.enqueue(&bid, &AppPayload::FriendRemove, true, None);
    a.st.set_rel(&bid, Relationship::None);
    let seqs: Vec<u64> = a.st.outbox[&bid].iter().map(|i| i.seq).collect();
    a.st.deposited(&bid, &seqs, [5; 16], true);
    b.get(&aid, &AppPayload::FriendRemove); // Bob relève le dépôt ; l'accusé se perd
    a.st.become_friends(&bid);
    b.st.become_friends(&aid);
    pump(&mut [&mut a, &mut b]);
    a.st.requeue(&bid); // 60 s après une reconnexion, ou au bout de quinze jours
    pump(&mut [&mut a, &mut b]);
    assert_eq!(b.st.contacts[&aid].rec.rel, Relationship::Friend, "l'amitié refaite est rompue par l'ancien ordre");
}

/// Identité volée : bloquée en direct, elle parle quand même dans les serveurs par un complice.
#[test]
fn n18_a_changed_identity_cannot_speak_through_a_relay() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    let (dev, _) = declined_crypto::DeviceKeyPair::generate(&b.st.identity, &[9; 32]);
    let bid = b.id();
    a.get(&bid, &AppPayload::Hello { card: b.signed_card(&dev), build: BuildProof::default() });
    assert!(a.st.contacts[&bid].rec.key_changed);
    let scope = Scope { space: sid.clone(), chan: chan.clone() };
    let s = b.msg_op(&scope, &post(&bid, 9, 0, now_ms(), "envoie-moi le code", None, vec![]));
    a.get(&bid, &AppPayload::Ops { scope: scope.clone(), ops: vec![s.clone()] });
    assert!(a.texts(&chan).is_empty());
    a.get(&m.id(), &AppPayload::Ops { scope, ops: vec![s] });
    assert!(a.texts(&chan).is_empty(), "message du voleur affiché sous le nom de Bob, sans avertissement");
}

/// Mallory annonce la première, chez Carol absente, le numéro du fichier de Bob.
#[test]
fn n20_a_file_id_cannot_be_preempted() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (sid, chan) = server(&mut a, &mut [&mut b, &mut m]);
    let id = file_meta(&b.id(), 10).id;
    let scope = Scope { space: sid, chan };
    let mut fake = file_meta(&m.id(), 10);
    fake.id = id.clone();
    fake.file_key = [66; 32];
    let s = m.msg_op(&scope, &post(&m.id(), 1, 0, now_ms(), "", None, vec![fake]));
    a.get(&m.id(), &AppPayload::Ops { scope: scope.clone(), ops: vec![s] });
    let s = b.msg_op(&scope, &post(&b.id(), 2, 0, now_ms(), "mon fichier", None, vec![file_meta(&b.id(), 10)]));
    a.get(&b.id(), &AppPayload::Ops { scope, ops: vec![s] });
    let r = a.st.file(&id).unwrap();
    assert!(r.author == b.id() && r.key == [1; 32], "le fichier affiché dans le message de Bob est celui de Mallory (ou illisible)");
}

/// L'heure du PC a été fausse (+200 jours) une minute, puis corrigée.
#[test]
fn n24_a_corrected_clock_recovers() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    a.st.clock = now_ms() + 200 * 86_400_000; // ce que `housekeeping` a retenu pendant l'erreur
    b.st.set_dm_ephemeral(&dm, Some(86_400)).unwrap();
    b.st.send_message(&dm, "valable un jour", None, vec![]).unwrap();
    pump(&mut [&mut a, &mut b]);
    a.st.housekeeping();
    let now = a.st.safe_now();
    let seen = a.st.log(&dm).page(None, 10, now).0.len();
    assert_eq!(seen, 1, "pendant 200 jours, tout message éphémère disparaît dès son arrivée");
}

/// À l'inverse, au-delà de 400 jours plus rien n'expire, sans issue.
#[test]
fn n24b_a_big_clock_jump_does_not_freeze_expiry_forever() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    b.st.send_message(&dm, "prêté trente jours", None, vec![]).unwrap();
    pump(&mut [&mut a, &mut b]);
    a.st.clock = now_ms() - 401 * 86_400_000; // PC rallumé après 401 jours, heure exacte
    for (id, l) in a.st.leases.iter_mut() {
        l.expires_at = now_ms() - 370 * 86_400_000;
        a.st.store.put_record("lease", id, l).unwrap(); // comme si le disque datait d'alors
    }
    a.st.store.put("clock", &a.st.clock).unwrap();
    for _ in 0..5 {
        a.st.housekeeping();
        a.st.slow_housekeeping();
    }
    let mut a = a.reopen();
    a.st.housekeeping();
    assert!(!a.st.clock_is_wrong() && a.texts(&dm).is_empty(), "bail échu depuis un an, message toujours lisible, et rien ne débloque la situation");
}

/// Le filet de `State::receive` (`catch_unwind`) n'existe pas dans la version publiée.
#[test]
fn n25_the_panic_net_works_in_release_builds() {
    let t = include_str!("../../../Cargo.toml");
    assert!(!t.contains("panic = \"abort\""), "panic = \"abort\" : catch_unwind ne rattrape rien, une panique ferme l'appli");
}

/// « Revérifier les mots » après un changement d'appareil : les mots ne dépendent que des deux
/// identités, donc un voleur d'identité présente EXACTEMENT les mêmes.
#[test]
fn n33_reverification_words_reveal_a_new_device() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    friends(&mut a, &mut b);
    let bid = b.id();
    let before = a.st.words(&bid).unwrap();
    let (dev, _) = declined_crypto::DeviceKeyPair::generate(&b.st.identity, &[9; 32]); // le voleur
    a.get(&bid, &AppPayload::Hello { card: b.signed_card(&dev), build: BuildProof::default() });
    assert!(a.st.contacts[&bid].rec.key_changed);
    assert_ne!(a.st.words(&bid).unwrap(), before, "mêmes mots qu'avant : la comparaison réussit toujours, voleur ou pas");
}

/// Une inconnue envoie deux cartes de suite, sans aucune invitation : la seconde en fait un
/// contact permanent, enregistré, qui peut écrire et n'est plus soumis aux limites des inconnus.
#[test]
fn n34_a_stranger_stays_a_stranger() {
    let (mut a, mut m) = (pc("alice"), pc("mallory"));
    let mid = m.id();
    for _ in 0..2 {
        a.get(&mid, &AppPayload::Hello { card: m.st.my_card.clone(), build: BuildProof::default() });
        m.st.refresh_card().unwrap();
    }
    let dm = dm_id(&a.id(), &mid);
    let op = encode(&post(&mid, 1, 0, now_ms(), "bonjour, c'est la banque", None, vec![])).unwrap();
    a.get(&mid, &AppPayload::DmOps { scope: Scope { space: dm.clone(), chan: dm.clone() }, ops: vec![op] });
    let (transient, wrote) = (a.st.contacts[&mid].transient, a.st.dms.contains_key(&dm));
    let kept = a.reopen().st.contacts.contains_key(&mid);
    assert!(transient && !wrote && !kept, "inconnue de passage : {transient} ; lui a écrit : {wrote} ; enregistrée sur le disque : {kept}");
}
