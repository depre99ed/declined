//! Album de la conversation et capsule temporelle (docs/AJOUTS-1.0.6.md, §3 et §4), entre plusieurs PC
//! sans réseau : on livre à `State::handle` ce que la session aurait authentifié.

use std::sync::Arc;

use declined_core::channel_log::{AttachmentMeta, MsgOp, MsgOpKind};
use declined_core::engine::{chat, files, state::*, Origin};
use declined_core::model::*;
use declined_core::store::Store;
use declined_crypto::vault::{KdfParams, Vault};
use declined_proto::extra::{Capsule, PostExtra};
use declined_proto::wire::*;
use declined_proto::{decode, encode};

const MIN: i64 = 60_000;
const DAY: i64 = 86_400_000;

struct Pc {
    st: State,
    dir: tempfile::TempDir,
    vault: Arc<Vault>,
}

fn open(dir: &std::path::Path, vault: &Arc<Vault>, o: Origin) -> State {
    let (ev, _) = tokio::sync::broadcast::channel(4096);
    State::open(Store::open(dir, vault.clone()).unwrap(), o, BuildProof::default(), ev).unwrap().0
}

fn pc(name: &str) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(Vault::create_with_params("mot de passe", KdfParams::MINIMUM).unwrap().0);
    let st = open(dir.path(), &vault, Origin::New { username: name.into(), display_name: name.to_uppercase() });
    Pc { st, dir, vault }
}

impl Pc {
    fn id(&self) -> String {
        self.st.me.clone()
    }
    fn reopen(self) -> Pc {
        let Pc { st, dir, vault } = self;
        drop(st);
        let st = open(dir.path(), &vault, Origin::Existing);
        Pc { st, dir, vault }
    }
    fn get(&mut self, from: &str, p: &AppPayload) {
        let via = self.st.main_of(from);
        let _ = self.st.handle(from, via, &encode(p).unwrap());
    }
    /// Pièce jointe prête à partir, comme après le chiffrement d'un fichier choisi.
    fn file(&mut self, chan: &str, n: u8, mime: &str, thumb: bool) -> AttachmentMeta {
        let key = [n; 32];
        let id = files::id_for(&self.id(), &key);
        let thumbnail = thumb.then(|| vec![1, 2, 3]);
        let name = format!("f{n}");
        let rec = files::FileRec { name: name.clone(), size: 4, mime: mime.into(), root: [0; 32], key, thumb: thumbnail.clone(), author: self.id(), chan: chan.into(), msg: String::new(), blank: vec![], path: None, hashes: vec![], have: 1, mailbox: None };
        self.st.store.put_record("file", &id, &rec).unwrap();
        std::fs::write(self.st.store.blob_path(&id), b"blob").unwrap();
        AttachmentMeta { id, name, size: 4, mime: mime.into(), width: None, height: None, duration_ms: None, root: [0; 32], file_key: key, thumbnail, voice: None }
    }
    /// Message MP écrit à la main, avec la suite qu'on veut.
    fn forge(&self, scope: &Scope, lamport: u64, kind: MsgOpKind, tail: &[u8]) -> (AppPayload, String) {
        let mut body = encode(&MsgOp { id: String::new(), salt: declined_crypto::random_id(), lamport, author: self.id(), at: now_ms(), srv: 0, kind, extra: Default::default() }).unwrap();
        body.extend_from_slice(tail);
        let id = chat::decode_msg_op(scope, &body).unwrap().id;
        (AppPayload::DmOps { scope: scope.clone(), ops: vec![body] }, id)
    }
    fn messages(&mut self, chan: &str) -> Vec<Message> {
        let ids: Vec<String> = self.st.log(chan).messages().map(|m| m.id.clone()).collect();
        ids.iter().filter_map(|i| self.st.view_message(chan, i)).collect()
    }
    fn media(&mut self, chan: &str, before: Option<&str>, limit: usize) -> MediaPage {
        self.st.list_media(chan, before, limit).unwrap()
    }
    fn names(&mut self, chan: &str) -> Vec<String> {
        self.media(chan, None, 60).items.into_iter().map(|i| i.attachment.name).collect()
    }
    fn capsule(&mut self, chan: &str, text: &str, files: Vec<AttachmentMeta>, delay: i64) -> Res<Message> {
        self.st.create_capsule(chan, text, files, now_ms() + delay, "3 mars 2027 à 18:00")
    }
}

fn pump(pcs: &mut [&mut Pc]) {
    for _ in 0..200 {
        let ids: Vec<String> = pcs.iter().map(|p| p.id()).collect();
        let mut mail = Vec::new();
        for p in pcs.iter_mut() {
            for (to, q) in p.st.outbox.clone() {
                for i in q.into_iter().filter(|i| ids.contains(&to) && i.deposited.is_none()) {
                    p.st.sent(&to, i.seq, true);
                    mail.push((p.id(), to.clone(), i.payload));
                }
            }
        }
        if mail.is_empty() {
            return;
        }
        for (from, to, b) in mail {
            let via = *pcs.iter().find(|p| p.id() == from).unwrap().st.device.node_id();
            let _ = pcs.iter_mut().find(|p| p.id() == to).unwrap().st.handle(&from, via, &b);
        }
    }
}

fn friends(a: &mut Pc, b: &mut Pc) -> String {
    let (ca, cb) = (a.st.my_card.clone(), b.st.my_card.clone());
    a.st.learn_card(&cb, None, false, None).unwrap();
    b.st.learn_card(&ca, None, false, None).unwrap();
    let (ia, ib) = (a.id(), b.id());
    a.st.contacts.get_mut(&ib).unwrap().set_online(true);
    b.st.contacts.get_mut(&ia).unwrap().set_online(true);
    a.st.become_friends(&ib);
    b.st.become_friends(&ia);
    pump(&mut [a, b]);
    b.st.open_dm(&ia).unwrap();
    a.st.open_dm(&ib).unwrap()
}

// ---------------------------------------------------------------- album

#[test]
fn the_album_pages_from_newest_to_oldest_and_leaves_out_what_it_must() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let mut sent = Vec::new();
    for n in 1..=5u8 {
        let f = a.file(&dm, n, if n == 3 { "video/mp4" } else { "image/png" }, n != 3);
        sent.push(a.st.send_message(&dm, "", None, vec![f]).unwrap().id);
        std::thread::sleep(std::time::Duration::from_millis(3)); // à la même milliseconde, l'ordre suit les identifiants
    }
    // Ni son, ni document, ni image d'un type que l'appli n'affiche pas, ni lecture unique.
    for (n, mime) in [(6, "application/pdf"), (7, "audio/ogg"), (8, "image/svg+xml")] {
        let f = a.file(&dm, n, mime, false);
        a.st.send_message(&dm, "", None, vec![f]).unwrap();
    }
    let once = a.file(&dm, 9, "image/png", true);
    a.st.send_message_as(&dm, "", None, vec![once], true, false).unwrap();
    pump(&mut [&mut a, &mut b]);
    assert_eq!(b.names(&dm), ["f5", "f4", "f3", "f2", "f1"]);

    let page = b.media(&dm, None, 2);
    assert_eq!(page.items.iter().map(|i| i.attachment.name.as_str()).collect::<Vec<_>>(), ["f5", "f4"]);
    let t = page.items[0].thumb.clone().unwrap();
    assert!(t.ends_with(&format!("/t/{dm}/{}/{}", sent[4], page.items[0].attachment.id)), "{t}");
    let video = b.media(&dm, None, 60).items.into_iter().find(|i| i.attachment.name == "f3").unwrap();
    assert_eq!(video.thumb, None);
    // Le message qui servait de repère est supprimé entre deux pages : la suite ne change pas.
    let mark = page.next_before.unwrap();
    a.st.publish(&dm, MsgOpKind::Delete { msg: sent[3].clone(), of: None }).unwrap();
    pump(&mut [&mut a, &mut b]);
    let next = b.media(&dm, Some(&mark), 2);
    assert_eq!(next.items.iter().map(|i| i.attachment.name.as_str()).collect::<Vec<_>>(), ["f3", "f2"]);
    let last = b.media(&dm, next.next_before.as_deref(), 2);
    assert_eq!((last.items.len(), last.next_before), (1, None));
    // Effacé : il n'y est plus.
    assert_eq!(b.names(&dm), ["f5", "f3", "f2", "f1"]);
    for bad in ["", "abc", "12:../x", "x:m00000000000000000000000000000000"] {
        assert!(b.st.list_media(&dm, Some(bad), 2).is_err(), "{bad}");
    }
    assert!(b.st.list_media("c00000000000000000000000000000000", None, 2).is_err());

    // Un message à trois images n'est jamais coupé.
    let three: Vec<_> = (20..23).map(|n| a.file(&dm, n, "image/jpeg", true)).collect();
    a.st.send_message(&dm, "", None, three).unwrap();
    assert_eq!(a.media(&dm, None, 2).items.len(), 3);
}

#[test]
fn the_album_hides_expired_blocked_and_hidden_things() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let f = a.file(&dm, 1, "image/png", true);
    a.st.send_message(&dm, "", None, vec![f]).unwrap();
    a.st.set_dm_ephemeral(&dm, Some(60)).unwrap();
    pump(&mut [&mut a, &mut b]);
    std::thread::sleep(std::time::Duration::from_millis(3));
    let f = a.file(&dm, 2, "image/png", true);
    a.st.send_message(&dm, "", None, vec![f]).unwrap();
    pump(&mut [&mut a, &mut b]);
    assert_eq!(b.names(&dm), ["f2", "f1"]);
    b.st.clock = now_ms() + DAY;
    assert_eq!(b.names(&dm), ["f1"]);
    b.st.clock = now_ms();

    let ia = a.id();
    b.st.set_rel(&ia, Relationship::Blocked);
    assert!(b.names(&dm).is_empty());
    b.st.set_rel(&ia, Relationship::Friend);

    b.st.set_hidden_code(None, Some("1234")).unwrap();
    b.st.hide_conversation(&dm, true).unwrap();
    b.st.close_hidden();
    let hidden = b.media(&dm, None, 60);
    assert!(hidden.items.is_empty() && hidden.next_before.is_none());
    // Rouverte « comme neuve » : seulement ce qui s'écrit depuis, comme la liste des messages.
    b.st.blank_dm(&dm, &ia);
    assert!(b.names(&dm).is_empty());
    b.st.open_hidden("1234").unwrap();
    assert_eq!(b.names(&dm), ["f2", "f1"]);
}

// ---------------------------------------------------------------- capsule

#[test]
fn nothing_of_a_capsule_leaves_before_its_date_then_it_opens_once() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let f = a.file(&dm, 1, "image/png", true);
    let file_id = f.id.clone();
    let card = a.capsule(&dm, "le grand secret", vec![f], 10 * MIN).unwrap();
    assert_eq!(card.content, "⏳ Capsule temporelle, à ouvrir le 3 mars 2027 à 18:00");
    let v = card.capsule.clone().unwrap();
    assert_eq!((v.opened, v.content.as_deref(), v.files.len()), (false, Some("le grand secret"), 1));
    assert!(card.attachments.is_empty());

    // Ce qui part : ni le texte, ni le numéro ni la clé du fichier.
    let wire: Vec<u8> = a.st.outbox.values().flatten().flat_map(|i| i.payload.to_vec()).collect();
    for secret in [b"le grand secret".as_slice(), file_id.as_bytes(), &[1u8; 32]] {
        assert!(!wire.windows(secret.len()).any(|w| w == secret));
    }
    // Une version qui ne connaît pas la suite lit un message ordinaire.
    let item = a.st.outbox.values().flatten().find_map(|i| match decode::<AppPayload>(&i.payload) {
        Ok(AppPayload::DmOps { ops, .. }) => Some(ops[0].clone()),
        _ => None,
    });
    let old: MsgOp = decode(&item.unwrap()).unwrap();
    assert!(matches!(old.kind, MsgOpKind::Post { content, .. } if content.starts_with("⏳ Capsule temporelle")));

    pump(&mut [&mut a, &mut b]);
    let seen = b.messages(&dm).remove(0);
    let v = seen.capsule.unwrap();
    assert_eq!((seen.id.as_str(), v.opened, v.content, v.files.len()), (card.id.as_str(), false, None, 0));
    assert!(b.st.file(&file_id).is_none());

    a.st.open_due_capsules(now_ms() + 9 * MIN);
    assert_eq!(a.messages(&dm).len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(3)); // la carte reste devant son contenu
    a.st.open_due_capsules(card.capsule.as_ref().unwrap().opens_at);
    pump(&mut [&mut a, &mut b]);
    for p in [&mut a, &mut b] {
        let m = p.messages(&dm);
        assert_eq!(m.len(), 2);
        assert!(m[0].capsule.as_ref().unwrap().opened && m[0].capsule.as_ref().unwrap().content.is_none());
        assert_eq!((m[1].content.as_str(), m[1].opens.as_deref(), m[1].attachments.len()), ("le grand secret", Some(card.id.as_str()), 1));
        assert_eq!(m[1].reply_to.as_ref().unwrap().message_id, card.id);
    }
    assert!(a.st.capsules.is_empty() && a.st.store.list_records::<i64>("capsule").unwrap().is_empty());
    assert!(a.st.file(&file_id).is_some_and(|r| r.msg == a.messages(&dm)[1].id));
    assert_eq!(b.names(&dm), ["f1"]);
    a.st.open_due_capsules(now_ms() + DAY);
    assert_eq!(a.messages(&dm).len(), 2);
}

#[test]
fn an_opened_card_stays_opened_after_its_content_is_deleted_and_a_restart() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let card = a.capsule(&dm, "puis effacé", vec![], 6 * MIN).unwrap();
    let opens = card.capsule.as_ref().unwrap().opens_at;
    pump(&mut [&mut a, &mut b]);
    std::thread::sleep(std::time::Duration::from_millis(3));
    a.st.open_due_capsules(opens);
    pump(&mut [&mut a, &mut b]);
    let content = a.messages(&dm)[1].id.clone();
    a.st.publish(&dm, MsgOpKind::Delete { msg: content, of: None }).unwrap();
    pump(&mut [&mut a, &mut b]);

    let (mut a, mut b) = (a.reopen(), b.reopen());
    for p in [&mut a, &mut b] {
        let m = p.messages(&dm);
        assert_eq!(m.len(), 1);
        assert!(m[0].capsule.as_ref().unwrap().opened);
    }
    assert!(a.st.cancel_capsule(&dm, &card.id).is_err(), "ouverte, elle ne s'annule plus");

    // La carte supprimée emporte le souvenir.
    a.st.publish(&dm, MsgOpKind::Delete { msg: card.id.clone(), of: None }).unwrap();
    pump(&mut [&mut a, &mut b]);
    for p in [&a, &b] {
        assert!(p.st.store.list_records::<bool>("opened").unwrap().is_empty());
    }
}

#[test]
fn a_capsule_waits_for_the_app_and_survives_a_brutal_stop() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let opens = a.capsule(&dm, "plus tard", vec![], 6 * MIN).unwrap().capsule.unwrap().opens_at;
    let mut a = a.reopen(); // fermée à la date
    assert_eq!(a.st.capsules.len(), 1);

    // Tuée au milieu de la publication : rien de ce bloc n'est sur le disque.
    a.st.store.begin().unwrap();
    a.st.open_due_capsules(opens);
    let mut a = a.reopen();
    assert_eq!((a.st.capsules.len(), a.messages(&dm).len()), (1, 1));
    assert!(a.st.outbox.values().flatten().all(|i| !i.payload.windows(9).any(|w| w == b"plus tard")));

    a.st.open_due_capsules(opens);
    let mut a = a.reopen();
    a.st.open_due_capsules(opens + DAY);
    assert_eq!((a.st.capsules.len(), a.messages(&dm).len()), (0, 2));
    pump(&mut [&mut a, &mut b]);
    assert_eq!(b.messages(&dm).len(), 2);
}

#[test]
fn a_wrong_clock_opens_nothing() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let opens = a.capsule(&dm, "x", vec![], 6 * MIN).unwrap().capsule.unwrap().opens_at;
    a.st.clock = now_ms() - 500 * DAY;
    a.st.open_due_capsules(opens + DAY);
    assert_eq!((a.st.capsules.len(), a.messages(&dm).len()), (1, 1));
    assert!(a.capsule(&dm, "y", vec![], 6 * MIN).is_err());
    a.st.clock = now_ms();
    a.st.open_due_capsules(opens);
    assert_eq!(a.messages(&dm).len(), 2);
}

#[test]
fn cancelled_left_or_blocked_capsules_are_thrown_away_with_their_files() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let gone = |p: &Pc, id: &str| p.st.file(id).is_none() && !p.st.store.blob_path(id).exists() && p.st.capsules.is_empty();

    // Annulée : la carte disparaît des deux côtés.
    let f = a.file(&dm, 1, "image/png", true);
    let id = f.id.clone();
    let card = a.capsule(&dm, "non", vec![f], 6 * MIN).unwrap();
    pump(&mut [&mut a, &mut b]);
    assert!(b.st.cancel_capsule(&dm, &card.id).is_err(), "pas la sienne");
    a.st.cancel_capsule(&dm, &card.id).unwrap();
    pump(&mut [&mut a, &mut b]);
    assert!(a.messages(&dm).is_empty() && b.messages(&dm).is_empty() && gone(&a, &id));
    assert!(a.st.cancel_capsule(&dm, &card.id).is_err());

    // Carte supprimée comme un message ordinaire.
    let f = a.file(&dm, 2, "image/png", true);
    let id = f.id.clone();
    let card = a.capsule(&dm, "non", vec![f], 6 * MIN).unwrap();
    a.st.publish(&dm, MsgOpKind::Delete { msg: card.id, of: None }).unwrap();
    assert!(gone(&a, &id));

    // Personne bloquée avant la date.
    let f = a.file(&dm, 3, "image/png", true);
    let id = f.id.clone();
    a.capsule(&dm, "non", vec![f], 6 * MIN).unwrap();
    let ib = b.id();
    a.st.set_rel(&ib, Relationship::Blocked);
    a.st.open_due_capsules(now_ms() + DAY);
    assert!(gone(&a, &id));
    a.st.set_rel(&ib, Relationship::Friend);

    // Conversation quittée.
    let f = a.file(&dm, 4, "image/png", true);
    let id = f.id.clone();
    a.capsule(&dm, "non", vec![f], 6 * MIN).unwrap();
    a.st.drop_chan(&dm);
    assert!(gone(&a, &id));

    // « Effacer mes messages ».
    a.st.open_dm(&ib).unwrap();
    let f = a.file(&dm, 5, "image/png", true);
    let id = f.id.clone();
    a.capsule(&dm, "non", vec![f], 6 * MIN).unwrap();
    a.st.wipe_mine(&dm).unwrap();
    assert!(gone(&a, &id));
}

#[test]
fn a_capsule_has_limits() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    assert!(a.capsule(&dm, "trop tôt", vec![], 3 * MIN).is_err());
    assert!(a.capsule(&dm, "trop tard", vec![], 1828 * DAY).is_err());
    assert!(a.capsule(&dm, "   ", vec![], 6 * MIN).is_err());
    assert!(a.capsule(&dm, &"x".repeat(4001), vec![], 6 * MIN).is_err());
    assert!(a.capsule(&dm, "cinq ans", vec![], 1826 * DAY).is_ok());
    for i in 1..50 {
        assert!(a.capsule(&dm, "x", vec![], 6 * MIN).is_ok(), "{i}");
    }
    assert!(a.capsule(&dm, "la 51e", vec![], 6 * MIN).is_err());
    assert_eq!(a.st.capsules.len(), 50);
}

#[test]
fn in_an_ephemeral_conversation_the_time_counts_from_the_opening() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    a.st.set_dm_ephemeral(&dm, Some(60)).unwrap();
    pump(&mut [&mut a, &mut b]);
    let card = a.capsule(&dm, "éphémère", vec![], 30 * DAY).unwrap();
    let opens = card.capsule.as_ref().unwrap().opens_at;
    assert_eq!(card.expires_at, Some(opens + 60_000));
    pump(&mut [&mut a, &mut b]);
    assert_eq!(b.messages(&dm)[0].expires_at, Some(opens + 60_000));
    b.st.log(&dm).purge_expired(opens);
    assert_eq!(b.messages(&dm).len(), 1, "la carte reste jusqu'à la date");

    // Appli restée fermée bien après : la carte a fini sa vie, le contenu part quand même.
    a.st.log(&dm).purge_expired(opens + DAY);
    assert!(a.messages(&dm).is_empty() && a.st.capsules.len() == 1);
    a.st.open_due_capsules(opens + DAY);
    let m = a.messages(&dm);
    assert_eq!((m.len(), m[0].content.as_str()), (1, "éphémère"));
    assert!(m[0].expires_at.unwrap() <= now_ms() + 60_000);
}

#[test]
fn hostile_tails_leave_an_ordinary_message_and_only_the_author_opens_a_card() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let scope = Scope { space: dm.clone(), chan: dm.clone() };
    let post = |text: &str, reply: Option<String>| MsgOpKind::Post { content: text.into(), reply_to: reply, attachments: vec![], mention_everyone: false, mentions: vec![], call: None, ttl: None, once: false, poll: None };
    let tail = |e: PostExtra| declined_proto::extra::tail(&e);
    let capsule = |at: i64| Some(Capsule { opens_at: at });

    let bad = [
        tail(PostExtra { capsule: capsule(i64::MAX), ..Default::default() }),
        tail(PostExtra { capsule: capsule(-5), opens: Some("../../x".into()), ..Default::default() }),
        vec![1],
        vec![0xff; 40],
        vec![0, 1, 0xff, 0xff, 0xff, 0x0f],
    ];
    for (i, t) in bad.iter().enumerate() {
        let (p, id) = b.forge(&scope, 100 + i as u64, post("texte", None), t);
        let ib = b.id();
        a.get(&ib, &p);
        let m = a.st.view_message(&dm, &id).expect("lisible");
        assert!(m.capsule.is_none() && m.opens.is_none() && m.content == "texte", "{i}");
    }

    // La carte d'Alice : Bob ne peut pas la faire passer pour ouverte.
    let card = a.capsule(&dm, "à moi", vec![], 6 * MIN).unwrap();
    pump(&mut [&mut a, &mut b]);
    let (p, _) = b.forge(&scope, 500, post("faux contenu", Some(card.id.clone())), &tail(PostExtra { opens: Some(card.id.clone()), ..Default::default() }));
    let ib = b.id();
    a.get(&ib, &p);
    assert!(!a.st.view_message(&dm, &card.id).unwrap().capsule.unwrap().opened);
    // Et ni lui ni personne ne change le texte d'une carte.
    let (p, id) = b.forge(&scope, 600, post("carte de bob", None), &tail(PostExtra { capsule: capsule(now_ms() + DAY), ..Default::default() }));
    a.get(&ib, &p);
    let (p, _) = b.forge(&scope, 601, MsgOpKind::Edit { msg: id.clone(), content: "autre chose".into(), expires: None }, &[]);
    a.get(&ib, &p);
    assert_eq!(a.st.view_message(&dm, &id).unwrap().content, "carte de bob");
}
