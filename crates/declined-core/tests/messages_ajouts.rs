//! Messages vocaux, sondages et table de sons, entre plusieurs PC (contrat : docs/AJOUTS-V1.md), tentatives
//! de triche comprises. Sauf à la fin, aucun réseau : on livre à `State::handle` ce que la session aurait
//! authentifié.

use std::sync::Arc;
use std::time::Duration;

use declined_core::app::App;
use declined_core::channel_log::{AttachmentMeta, ChannelLog, Grants, MsgOp, MsgOpKind, PollSpec, VoiceMeta};
use declined_core::engine::{chat, files, sounds, state::*, Origin};
use declined_core::model::*;
use declined_core::server_state::{ServerOp, ServerOpKind};
use declined_core::store::Store;
use declined_crypto::vault::{KdfParams, Vault};
use declined_proto::wire::*;
use declined_proto::{decode, encode};
use serde_json::{json, Value};

const HOUR: i64 = 3_600_000;
const MIN: i64 = 60_000;
/// Vrais fichiers Opus de l'appli.
const DROP: &[u8] = include_bytes!("../../../app/ui/src/assets/soundboard/goutte.ogg");
const SPRING: &[u8] = include_bytes!("../../../app/ui/src/assets/soundboard/ressort.ogg");

struct Pc {
    st: State,
    dir: tempfile::TempDir,
    vault: Arc<Vault>,
    events: tokio::sync::broadcast::Receiver<CoreEvent>,
}

fn open(dir: &std::path::Path, vault: &Arc<Vault>, o: Origin) -> (State, tokio::sync::broadcast::Receiver<CoreEvent>) {
    let (ev, rx) = tokio::sync::broadcast::channel(4096);
    (State::open(Store::open(dir, vault.clone()).unwrap(), o, BuildProof::default(), ev).unwrap().0, rx)
}

fn pc(name: &str) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(Vault::create_with_params("mot de passe", KdfParams::MINIMUM).unwrap().0);
    let (st, events) = open(dir.path(), &vault, Origin::New { username: name.into(), display_name: name.to_uppercase() });
    Pc { st, dir, vault, events }
}

impl Pc {
    fn id(&self) -> String {
        self.st.me.clone()
    }
    fn reopen(self) -> Pc {
        let Pc { st, dir, vault, .. } = self;
        drop(st);
        let (st, events) = open(dir.path(), &vault, Origin::Existing);
        Pc { st, dir, vault, events }
    }
    fn get(&mut self, from: &str, p: &AppPayload) {
        let via = self.st.main_of(from);
        let _ = self.st.handle(from, via, &encode(p).unwrap());
    }
    /// Reçu par ma boîte aux lettres, qui l'avait depuis `at`.
    fn get_at(&mut self, at: i64, from: &str, p: &AppPayload) {
        self.st.arrived = Some(at);
        self.get(from, p);
        self.st.arrived = None;
    }
    /// Ce que l'appli officielle refuserait d'écrire : signé avec ma vraie clé, contenu libre.
    fn forge(&self, scope: &Scope, lamport: u64, at: i64, kind: MsgOpKind) -> AppPayload {
        let srv = self.st.spaces.get(&scope.space).map_or(0, |s| s.log.state().max_lamport);
        let body = encode(&MsgOp { id: String::new(), salt: declined_crypto::random_id(), lamport, author: self.id(), at, srv, kind, extra: Default::default() }).unwrap();
        if scope.space.starts_with('d') {
            return AppPayload::DmOps { scope: scope.clone(), ops: vec![body] };
        }
        let mut m = Vec::new();
        for s in [&scope.space, &scope.chan] {
            m.extend_from_slice(&(s.len() as u32).to_le_bytes());
            m.extend_from_slice(s.as_bytes());
        }
        m.extend_from_slice(&body);
        let sig = self.st.identity.sign_with_context("declined/op/1", &m).as_bytes().to_vec();
        AppPayload::Ops { scope: scope.clone(), ops: vec![Signed { body, sig }] }
    }
    /// Réponse → personnes qui l'ont choisie.
    fn tally(&mut self, chan: &str, msg: &str) -> Vec<Vec<String>> {
        let p = self.st.view_message(chan, msg).unwrap().poll.unwrap();
        assert!(p.options.iter().all(|o| o.votes as usize == o.voter_ids.len()));
        p.options.into_iter().map(|o| o.voter_ids).collect()
    }
    /// Sons entendus depuis la dernière fois : (qui, quoi).
    fn heard(&mut self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        while let Ok(e) = self.events.try_recv() {
            if let CoreEvent::SoundPlayed { user_id, sound_id, .. } = e {
                v.push((user_id, sound_id));
            }
        }
        v
    }
}

fn op_id(p: &AppPayload) -> String {
    match p {
        AppPayload::Ops { scope, ops } => chat::decode_msg_op(scope, &ops[0].body).unwrap().id,
        AppPayload::DmOps { scope, ops } => chat::decode_msg_op(scope, &ops[0]).unwrap().id,
        _ => unreachable!(),
    }
}

/// Tout ce qui est en file part et est traité, jusqu'au calme.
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

fn meet(a: &mut Pc, b: &mut Pc) {
    let (ca, cb) = (a.st.my_card.clone(), b.st.my_card.clone());
    a.st.learn_card(&cb, None, false, None).unwrap();
    b.st.learn_card(&ca, None, false, None).unwrap();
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
    b.st.open_dm(&ia).unwrap();
    a.st.open_dm(&ib).unwrap()
}

/// Un serveur d'`owner` avec les autres dedans : (serveur, salon texte, salon vocal).
fn server(owner: &mut Pc, others: &mut [&mut Pc]) -> (String, String, String) {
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
        owner.st.server_op(&sid, ServerOpKind::AddMember { user: u.clone(), invite_code_hash: String::new() }).unwrap();
        owner.st.welcome(&u, &sid);
    }
    let mut all: Vec<&mut Pc> = vec![owner];
    all.extend(others.iter_mut().map(|o| &mut **o));
    pump(&mut all);
    let st = all[0].st.spaces[&sid].log.state();
    let of = |k| st.channels.values().find(|c| c.kind == k).unwrap().id.clone();
    (sid.clone(), of(ChannelKind::Text), of(ChannelKind::Voice))
}

fn spec(ends_at: Option<i64>, multi: bool) -> PollSpec {
    PollSpec { question: "On mange quoi ?".into(), options: vec!["Pizza".into(), "Sushi".into(), "Crêpes".into()], multi, ends_at }
}

fn poll(spec: PollSpec) -> MsgOpKind {
    MsgOpKind::Post { content: String::new(), reply_to: None, attachments: vec![], mention_everyone: false, mentions: vec![], call: None, ttl: None, once: false, poll: Some(spec) }
}

fn vote(msg: &str, choices: &[u8]) -> MsgOpKind {
    MsgOpKind::Vote { msg: msg.into(), choices: choices.to_vec() }
}

/// Un sondage commencé il y a `age` et fini il y a `over` : (opération, message, fin).
fn old_poll(author: &Pc, scope: &Scope, age: i64, over: i64) -> (AppPayload, String, i64) {
    let now = now_ms();
    let p = author.forge(scope, 50, now - age, poll(spec(Some(now - over), false)));
    let id = op_id(&p);
    (p, id, now - over)
}

// ---------------------------------------------------------------- sondages

/// Toutes les permutations des mêmes opérations donnent le même résultat, y compris deux votes d'une même
/// personne écrits sans se connaître (même horloge), et un vote arrivé avant son sondage.
#[test]
fn every_arrival_order_gives_the_same_count() {
    let op = |id: &str, lamport: u64, author: &str, kind| MsgOp { id: id.into(), salt: [0; 16], lamport, author: author.into(), at: 1000 + lamport as i64, srv: 0, kind, extra: Default::default() };
    let ops = [
        op("m", 1, "a", poll(spec(Some(1001 + HOUR), true))),
        op("v1", 2, "b", vote("m", &[0])),
        op("v2", 2, "b", vote("m", &[1, 2])),
        op("v3", 2, "c", vote("m", &[2])),
        op("v4", 3, "c", vote("m", &[])),
        op("v5", 3, "a", vote("m", &[1])),
    ];
    let count = |order: &[usize]| {
        let mut l = ChannelLog::default();
        order.iter().for_each(|i| drop(l.insert(ops[*i].clone(), Grants::dm()).unwrap()));
        l.get("m").unwrap().poll.clone().unwrap().votes
    };
    fn permute(v: &mut Vec<usize>, k: usize, f: &mut impl FnMut(&[usize])) {
        if k == v.len() {
            return f(v);
        }
        for i in k..v.len() {
            v.swap(k, i);
            permute(v, k + 1, f);
            v.swap(k, i);
        }
    }
    let want = count(&[0, 1, 2, 3, 4, 5]);
    assert_eq!(want.get("b"), Some(&vec![1, 2]), "deux votes simultanés : le même gagne partout, un seul compte");
    assert!(!want.contains_key("c") && want.len() == 2);
    let mut n = 0;
    permute(&mut (0..6).collect(), 0, &mut |o| {
        n += 1;
        assert_eq!(count(o), want, "ordre {o:?}");
    });
    assert_eq!(n, 720);
}

#[test]
fn a_poll_lives_in_a_server_and_survives_a_restart() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (_, chan, _) = server(&mut a, &mut [&mut b, &mut c]);
    let m = b.st.send_poll(&chan, spec(Some(now_ms() + HOUR), false)).unwrap();
    let p = m.poll.unwrap();
    assert!(!p.closed && p.mine.is_empty() && p.options.len() == 3);
    pump(&mut [&mut a, &mut b, &mut c]);
    a.st.vote(&chan, &m.id, vec![0]).unwrap();
    c.st.vote(&chan, &m.id, vec![0]).unwrap();
    b.st.vote(&chan, &m.id, vec![2]).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    c.st.vote(&chan, &m.id, vec![1]).unwrap(); // change d'avis
    b.st.vote(&chan, &m.id, vec![]).unwrap(); // retire son vote
    pump(&mut [&mut a, &mut b, &mut c]);
    let want = vec![vec![a.id()], vec![c.id()], vec![]];
    for x in [&mut a, &mut b, &mut c] {
        assert_eq!(x.tally(&chan, &m.id), want);
    }
    assert_eq!(c.st.view_message(&chan, &m.id).unwrap().poll.unwrap().mine, vec![1]);
    assert!(a.st.vote(&chan, &m.id, vec![3]).is_err() && a.st.vote(&chan, &m.id, vec![0, 1]).is_err());
    let mut c = c.reopen();
    assert_eq!(c.tally(&chan, &m.id), want);
    let mut hits = |t: &str| a.st.search(&serde_json::from_value(json!({ "text": t })).unwrap()).unwrap().len();
    assert_eq!((hits("mange"), hits("crêpes"), hits("kebab")), (1, 1, 0));
    // Un sondage ne change pas après coup.
    let scope = b.st.scope(&chan).unwrap();
    let edit = b.forge(&scope, 90, now_ms(), MsgOpKind::Edit { msg: m.id.clone(), content: "autre question".into(), expires: None });
    a.get(&b.id(), &edit);
    assert!(a.st.view_message(&chan, &m.id).unwrap().content.is_empty());
}

/// Mallory vote après la fin en écrivant une date d'avant. Seule, avec un complice, ou en écrivant avant
/// que le sondage n'arrive : rien ne passe.
#[test]
fn a_late_vote_cannot_be_antedated() {
    let (mut a, mut b, mut m) = (pc("alice"), pc("bob"), pc("mallory"));
    let (_, chan, _) = server(&mut a, &mut [&mut b, &mut m]);
    let scope = a.st.scope(&chan).unwrap();
    let (ia, ib, im) = (a.id(), b.id(), m.id());
    let (p, id, end) = old_poll(&a, &scope, 3 * HOUR, HOUR);
    a.get_at(end - 2 * HOUR, &ib, &p);
    b.get_at(end - 2 * HOUR, &ia, &p);
    let late = m.forge(&scope, 51, end - 10 * MIN, vote(&id, &[1]));
    a.get(&im, &late); // en direct
    b.get(&im, &late);
    a.get_at(end + 1, &im, &late); // déposé dans la boîte aux lettres une milliseconde trop tard
    a.get(&ib, &late); // transmis par un complice sans droit particulier
    let none = |x: &mut Pc, id: &str| assert!(x.tally(&chan, id).iter().all(Vec::is_empty));
    none(&mut a, &id);
    none(&mut b, &id);
    // Redémarrer ou recomparer les journaux n'y change rien.
    let mut a = a.reopen();
    a.st.contacts.get_mut(&im).unwrap().set_online(true);
    a.get(&im, &late);
    let via = a.st.main_of(&im);
    a.st.on_connected(&im, via);
    let via = m.st.main_of(&ia);
    m.st.on_connected(&ia, via);
    pump(&mut [&mut a, &mut b, &mut m]);
    none(&mut a, &id);
    none(&mut b, &id);

    // Un vote arrivé avant son sondage garde SA vraie heure d'arrivée, en retard ou non.
    let now = now_ms();
    for (seen, counts) in [(now, 0), (now - 90 * MIN, 1)] {
        let (p, id, end) = old_poll(&a, &scope, 3 * HOUR, HOUR);
        let v = m.forge(&scope, 61, end - 30 * MIN, vote(&id, &[0]));
        b.get_at(seen, &im, &v);
        b.get(&ia, &p);
        assert_eq!(b.tally(&chan, &id)[0].len(), counts);
        // Et il y reste après un redémarrage.
        b = b.reopen();
        assert_eq!(b.tally(&chan, &id)[0].len(), counts);
    }
    // Daté d'après la fin : refusé, même « reçu » avant.
    let (p, id, end) = old_poll(&a, &scope, 2 * HOUR, HOUR);
    b.get(&ia, &p);
    b.get_at(end - 5, &im, &m.forge(&scope, 62, end + 5, vote(&id, &[0])));
    none(&mut b, &id);
}

/// Un vrai vote, reçu en retard par quelqu'un, compte quand même : la boîte aux lettres ou une personne de
/// confiance prouve son heure. Tout le monde finit d'accord.
#[test]
fn an_honest_vote_received_late_still_counts_everywhere() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (_, chan, _) = server(&mut a, &mut [&mut b, &mut c]);
    let scope = a.st.scope(&chan).unwrap();
    let (ia, ib, ic) = (a.id(), b.id(), c.id());
    let (p, id, end) = old_poll(&b, &scope, 3 * HOUR, HOUR);
    a.get_at(end - 2 * HOUR, &ib, &p);
    b.get_at(end - 2 * HOUR, &ia, &p);
    let v = c.forge(&scope, 51, end - 10 * MIN, vote(&id, &[2]));
    // Alice (propriétaire) l'a eu à temps ; Bob, sans boîte aux lettres, le reçoit trop tard.
    a.get_at(end - 9 * MIN, &ic, &v);
    b.get(&ic, &v);
    assert_eq!(a.tally(&chan, &id)[2], vec![ic]);
    assert!(b.tally(&chan, &id)[2].is_empty());
    let via = b.st.main_of(&ia);
    b.st.on_connected(&ia, via);
    let via = a.st.main_of(&ib);
    a.st.on_connected(&ib, via);
    pump(&mut [&mut a, &mut b]);
    assert_eq!(b.tally(&chan, &id), a.tally(&chan, &id));
}

/// Vote écrit hors ligne et jamais parti avant la fin : il ne compte chez personne, pas même chez moi.
#[test]
fn a_vote_nobody_received_in_time_is_dropped_here_too() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let m = b.st.send_poll(&dm, spec(Some(now_ms() + HOUR), false)).unwrap();
    pump(&mut [&mut a, &mut b]);
    a.st.vote(&dm, &m.id, vec![1]).unwrap();
    a.st.drop_unsent_votes(now_ms());
    assert_eq!(a.tally(&dm, &m.id)[1].len(), 1, "le sondage est encore ouvert");
    let mut a = a.reopen();
    a.st.drop_unsent_votes(now_ms() + 2 * HOUR);
    assert!(a.tally(&dm, &m.id)[1].is_empty());
    assert!(!a.st.outbox.values().flatten().any(|i| i.track.as_ref().is_some_and(|t| t.1.starts_with('o'))), "il ne part plus");
    let mut a = a.reopen();
    assert!(a.tally(&dm, &m.id)[1].is_empty());
    // Celui qui est arrivé reste.
    a.st.vote(&dm, &m.id, vec![2]).unwrap();
    pump(&mut [&mut a, &mut b]);
    a.st.drop_unsent_votes(now_ms() + 2 * HOUR);
    assert_eq!(a.tally(&dm, &m.id), b.tally(&dm, &m.id));
    assert_eq!(b.tally(&dm, &m.id)[2], vec![a.id()]);
}

#[test]
fn impossible_votes_and_polls_never_enter() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let scope = a.st.scope(&dm).unwrap();
    let ib = b.id();
    let m = a.st.send_poll(&dm, spec(None, false)).unwrap().id;
    pump(&mut [&mut a, &mut b]);
    b.st.vote(&dm, &m, vec![1]).unwrap();
    pump(&mut [&mut a, &mut b]);
    let bad_votes: [&[u8]; 6] = [&[3], &[255], &[0, 1], &[0, 0], &[0; 11], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]];
    for (i, bad) in bad_votes.iter().enumerate() {
        let v = b.forge(&scope, 60 + i as u64, now_ms(), vote(&m, bad));
        a.get(&ib, &v);
        assert_eq!(a.tally(&dm, &m), vec![vec![], vec![ib.clone()], vec![]], "{bad:?}");
    }
    let now = now_ms();
    let long = |n: usize| "é".repeat(n);
    let with = |f: &dyn Fn(&mut PollSpec)| {
        let mut s = spec(None, false);
        f(&mut s);
        s
    };
    let bad: Vec<PollSpec> = vec![
        with(&|s| s.question = " ".into()),
        with(&|s| s.question = long(301)),
        with(&|s| s.question = "a\u{202e}b".into()),
        with(&|s| s.options.truncate(1)),
        with(&|s| s.options = vec!["x".into(); 11]),
        with(&|s| s.options[1] = String::new()),
        with(&|s| s.options[1] = long(56)),
        with(&|s| s.ends_at = Some(now + 30 * MIN)),
        with(&|s| s.ends_at = Some(now + 15 * 24 * HOUR)),
        with(&|s| s.ends_at = Some(i64::MIN)),
        with(&|s| s.ends_at = Some(i64::MAX)),
    ];
    let before = a.st.log(&dm).messages().count();
    let mut l = 80;
    let mut refused = |kind: MsgOpKind, what: &str| {
        l += 1;
        let p = b.forge(&scope, l, now, kind);
        a.get(&ib, &p);
        assert_eq!(a.st.log(&dm).messages().count(), before, "{what}");
    };
    for (i, s) in bad.into_iter().enumerate() {
        refused(poll(s), &format!("sondage {i}"));
    }
    let twist = |f: &dyn Fn(&mut MsgOpKind)| {
        let mut k = poll(spec(None, false));
        f(&mut k);
        k
    };
    refused(twist(&|k| if let MsgOpKind::Post { content, .. } = k { *content = "avec du texte".into() }), "texte");
    refused(twist(&|k| if let MsgOpKind::Post { once, .. } = k { *once = true }), "lecture unique");
    let good = with(&|s| (s.question, s.options) = (long(300), (0..10).map(|_| long(55)).collect()));
    a.get(&ib, &b.forge(&scope, 200, now, poll(good)));
    assert_eq!(a.st.log(&dm).messages().count(), before + 1, "les limites elles-mêmes sont permises");
    // Pas de sondage : rien à voter.
    let text = a.st.send_message(&dm, "salut", None, vec![]).unwrap().id;
    a.get(&ib, &b.forge(&scope, 201, now, vote(&text, &[0])));
    assert!(a.st.vote(&dm, &text, vec![0]).is_err() && a.st.view_message(&dm, &text).unwrap().poll.is_none());
}

#[test]
fn deleting_and_wiping_take_polls_and_votes_away() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let one = a.st.send_poll(&dm, spec(None, true)).unwrap().id;
    let two = b.st.send_poll(&dm, spec(None, true)).unwrap().id;
    pump(&mut [&mut a, &mut b]);
    for x in [&mut a, &mut b] {
        x.st.vote(&dm, &one, vec![0, 1]).unwrap();
        x.st.vote(&dm, &two, vec![2]).unwrap();
    }
    pump(&mut [&mut a, &mut b]);
    let rows = |x: &Pc| x.st.store.load_channel_ops(&dm).unwrap().len();
    assert_eq!((rows(&a), rows(&b)), (6, 6));
    a.st.publish(&dm, MsgOpKind::Delete { msg: one.clone(), of: None }).unwrap();
    pump(&mut [&mut a, &mut b]);
    // Restent la suppression, le deuxième sondage et ses deux votes.
    assert_eq!((rows(&a), rows(&b)), (4, 4));
    assert!(b.st.log(&dm).get(&two).is_some() && b.st.log(&dm).get(&one).is_none());
    // Bob efface tout ce qu'il a écrit : son sondage et ses votes partent aussi chez Alice.
    b.st.wipe_mine(&dm).unwrap();
    pump(&mut [&mut a, &mut b]);
    assert!(a.st.log(&dm).get(&two).is_none() && !a.st.log(&dm).ops().any(|o| o.author == b.id()));
}

/// Une personne exclue temporairement ne vote pas, ne crée pas de sondage et ne joue pas de son.
#[test]
fn a_timed_out_member_is_silent_here_too() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (sid, chan, voice) = server(&mut a, &mut [&mut b, &mut c]);
    let scope = a.st.scope(&chan).unwrap();
    let m = a.st.send_poll(&chan, spec(None, false)).unwrap().id;
    a.st.voice_join(&voice, false, false, false).unwrap();
    b.st.voice_join(&voice, false, false, false).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    let ib = b.id();
    a.st.timeout_member(&sid, &ib, Some(600)).unwrap();
    a.heard();
    // Bob n'en tient pas compte : appli modifiée.
    a.get(&ib, &b.forge(&scope, 70, now_ms(), vote(&m, &[0])));
    a.get(&ib, &b.forge(&scope, 71, now_ms(), poll(spec(None, false))));
    a.get(&ib, &AppPayload::Voice { scope: Scope { space: sid.clone(), chan: voice.clone() }, msg: VoiceMsg::Sound { id: "builtin:goutte".into() } });
    assert!(a.tally(&chan, &m).iter().all(Vec::is_empty) && a.st.log(&chan).messages().count() == 1 && a.heard().is_empty());
    pump(&mut [&mut a, &mut b, &mut c]);
    assert!(b.st.vote(&chan, &m, vec![0]).is_err() && b.st.send_poll(&chan, spec(None, false)).is_err() && b.st.play_sound("builtin:goutte").is_err());
}

// ---------------------------------------------------------------- vocal

fn voice_post(author: &str, f: impl Fn(&mut AttachmentMeta, &mut VoiceMeta), copies: usize) -> MsgOpKind {
    let attachments = (0..copies)
        .map(|i| {
            let key = [i as u8 + 1; 32];
            let mut a = AttachmentMeta { id: files::id_for(author, &key), name: "message-vocal.ogg".into(), size: 5000, mime: "audio/ogg".into(), width: None, height: None, duration_ms: None, root: [0; 32], file_key: key, thumbnail: None, voice: None };
            let mut v = VoiceMeta { duration_ms: 3000, peaks: vec![9; 64] };
            f(&mut a, &mut v);
            a.voice = Some(v);
            a
        })
        .collect();
    MsgOpKind::Post { content: String::new(), reply_to: None, attachments, mention_everyone: false, mentions: vec![], call: None, ttl: None, once: false, poll: None }
}

#[test]
fn a_malformed_voice_message_never_enters() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let scope = a.st.scope(&dm).unwrap();
    let ib = b.id();
    let mut l = 10;
    let mut count = |k: MsgOpKind| {
        l += 1;
        let p = b.forge(&scope, l, now_ms(), k);
        let n = a.st.log(&dm).messages().count();
        a.get(&ib, &p);
        a.st.log(&dm).messages().count() - n
    };
    assert_eq!(count(voice_post(&ib, |_, _| {}, 1)), 1);
    assert_eq!(count(voice_post(&ib, |_, v| v.peaks = vec![0; 65], 1)), 0, "trop de crêtes");
    assert_eq!(count(voice_post(&ib, |_, v| v.duration_ms = 600_001, 1)), 0, "trop long");
    assert_eq!(count(voice_post(&ib, |_, v| v.duration_ms = 0, 1)), 0);
    assert_eq!(count(voice_post(&ib, |a, _| a.mime = "video/mp4".into(), 1)), 0, "pas du son");
    assert_eq!(count(voice_post(&ib, |a, _| a.size = 1 << 30, 1)), 0, "trop lourd");
    assert_eq!(count(voice_post(&ib, |_, _| {}, 2)), 0, "un seul à la fois");
}

// ---------------------------------------------------------------- table de sons

fn add_sound(x: &mut Pc, sid: &str, file: &[u8]) -> Res<String> {
    let h = x.st.add_asset(&sounds::clean(file)?)?;
    let op = x.st.server_op(sid, ServerOpKind::CreateSound { name: "Plouf".into(), blob: hex::encode(h), emoji: Some("💧".into()), volume: 80 })?;
    Ok(declined_core::ids::child('n', &op))
}

#[test]
fn a_sound_reaches_everyone_and_only_the_right_people_change_the_board() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (sid, _, _) = server(&mut a, &mut [&mut b, &mut c]);
    assert!(add_sound(&mut b, &sid, DROP).is_err(), "Bob n'a pas la permission");
    let id = add_sound(&mut a, &sid, DROP).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    for x in [&mut a, &mut b, &mut c] {
        let s = x.st.view_server(&sid).unwrap().sounds.remove(0);
        assert_eq!((s.id.as_str(), s.name.as_str(), s.volume, s.emoji.as_deref()), (id.as_str(), "Plouf", 80, Some("💧")));
        let blob: Vec<u8> = x.st.store.get_record("asset", &s.audio.expect("reçu").id).unwrap().unwrap();
        assert!(sounds::is_sound(&blob));
    }
    // Absent au moment de l'ajout : il le demande en revenant.
    let ia = a.id();
    a.st.contacts.get_mut(&c.id()).unwrap().set_online(false);
    c.st.contacts.values_mut().for_each(|x| x.set_online(false));
    let two = add_sound(&mut a, &sid, SPRING).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    let audio = |c: &Pc| c.st.view_server(&sid).unwrap().sounds.into_iter().find(|s| s.id == two).unwrap().audio.is_some();
    assert!(!audio(&c));
    let via = a.st.main_of(&c.id());
    a.st.on_connected(&c.id(), via);
    let via = c.st.main_of(&ia);
    c.st.on_connected(&ia, via);
    pump(&mut [&mut a, &mut b, &mut c]);
    assert!(audio(&c));
    for _ in 2..24 {
        add_sound(&mut a, &sid, DROP).unwrap();
    }
    assert!(add_sound(&mut a, &sid, DROP).is_err(), "24 au plus");
    assert!(b.st.server_op(&sid, ServerOpKind::DeleteSound { id: two.clone() }).is_err());
    a.st.server_op(&sid, ServerOpKind::DeleteSound { id: two.clone() }).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    assert_eq!(b.st.view_server(&sid).unwrap().sounds.len(), 23);
    // Retiré partout : la copie aussi.
    let n = b.st.assets.len();
    b.st.slow_housekeeping();
    assert_eq!(b.st.assets.len(), n - 1);
}

/// Ce que Mallory envoie à la place d'un son : refusé, et rien ne tombe.
#[test]
fn a_hostile_sound_is_never_stored() {
    let (mut a, mut m) = (pc("alice"), pc("mallory"));
    let (sid, _, _) = server(&mut m, &mut [&mut a]);
    let im = m.id();
    let good = sounds::clean(DROP).unwrap();
    let long = [good.clone(), vec![0; 600 << 10]].concat();
    for (what, b) in [("brut", DROP.to_vec()), ("trop lourd", long), ("coupé", good[..900].to_vec()), ("n'importe quoi", vec![7; 4000]), ("vide", b"OggS".to_vec())] {
        let h = hex::encode(blake3::hash(&b).as_bytes());
        m.st.server_op(&sid, ServerOpKind::CreateSound { name: "x".into(), blob: h.clone(), emoji: None, volume: 100 }).unwrap();
        pump(&mut [&mut a, &mut m]);
        a.get(&im, &AppPayload::Asset(b));
        assert!(a.st.store.get_record::<Vec<u8>>("asset", &h).unwrap().is_none(), "{what}");
    }
    let n = a.st.view_server(&sid).unwrap().sounds.len();
    assert!(n == 5 && a.st.view_server(&sid).unwrap().sounds.iter().all(|s| s.audio.is_none()));
    // Champs impossibles : l'opération n'existe pas.
    for k in [
        ServerOpKind::CreateSound { name: "é".repeat(33), blob: "0".repeat(64), emoji: None, volume: 1 },
        ServerOpKind::CreateSound { name: "x".into(), blob: "../../secret".into(), emoji: None, volume: 1 },
        ServerOpKind::CreateSound { name: "x".into(), blob: "0".repeat(64), emoji: Some("x".repeat(65)), volume: 1 },
        ServerOpKind::CreateSound { name: "x".into(), blob: "0".repeat(64), emoji: None, volume: 101 },
        ServerOpKind::CreateSound { name: " ".into(), blob: "0".repeat(64), emoji: None, volume: 1 },
    ] {
        assert!(m.st.server_op(&sid, k.clone()).is_err());
        let log = &m.st.spaces[&sid].log;
        let body = encode(&ServerOp { id: String::new(), lamport: log.next_lamport(), parents: log.heads(), salt: [3; 16], author: im.clone(), at: now_ms(), kind: k, extra: Vec::new() }).unwrap();
        let signed = [&(sid.len() as u32).to_le_bytes()[..], sid.as_bytes(), b"/journal/", &body].concat();
        let sig = m.st.identity.sign_with_context("declined/op/1", &signed).as_bytes().to_vec();
        a.get(&im, &AppPayload::ServerOps { server: sid.clone(), ops: vec![Signed { body, sig }] });
        assert_eq!(a.st.view_server(&sid).unwrap().sounds.len(), n);
    }
}

#[test]
fn playing_a_sound_follows_the_rules_of_the_voice() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (sid, _, voice) = server(&mut a, &mut [&mut b, &mut c]);
    let id = add_sound(&mut a, &sid, DROP).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    assert!(a.st.play_sound(&id).is_err(), "pas en appel");
    a.st.voice_join(&voice, false, false, false).unwrap();
    b.st.voice_join(&voice, false, false, false).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    let (ia, ib, ic) = (a.id(), b.id(), c.id());
    a.st.play_sound(&id).unwrap();
    a.st.play_sound("builtin:goutte").unwrap(); // aussitôt après : permis
    pump(&mut [&mut a, &mut b, &mut c]);
    let want = vec![(ia.clone(), id.clone()), (ia.clone(), "builtin:goutte".to_string())];
    assert_eq!((a.heard(), b.heard(), c.heard()), (want.clone(), want, vec![]), "Carol n'est pas dans l'appel");

    let scope = Scope { space: sid.clone(), chan: voice.clone() };
    let play = |id: &str| AppPayload::Voice { scope: scope.clone(), msg: VoiceMsg::Sound { id: id.into() } };
    // Une rafale passe ; un appareil trafiqué qui en envoie mille est arrêté, puis la réserve se remplit.
    b.st.voice.sounds_at.clear();
    let t = std::time::Instant::now();
    for _ in 0..1000 {
        b.get(&ia, &play("builtin:rate"));
    }
    let n = b.heard().len();
    assert!(n >= 20 && n as f32 <= 21.0 + t.elapsed().as_secs_f32() * 10.0, "{n}");
    std::thread::sleep(Duration::from_millis(550));
    for _ in 0..1000 {
        b.get(&ia, &play("builtin:rate"));
    }
    assert!(b.heard().len() >= 5);
    // À l'envoi : quinze d'un coup, et rien ne s'entasse pour une liaison qui ne suit pas.
    a.st.voice.sounds_at.clear();
    for _ in 0..15 {
        a.st.play_sound("builtin:goutte").unwrap();
    }
    assert_eq!(a.heard().len(), 15);
    assert!(a.st.outbox[&ib].len() <= 8, "{}", a.st.outbox[&ib].len());
    pump(&mut [&mut a, &mut b, &mut c]);
    b.heard();
    // Sons inconnus, et quelqu'un qui n'est pas dans l'appel.
    b.st.voice.sounds_at.clear();
    for bad in ["builtin:autre", "", "n0000000000000000000000000000000", "../x", &"n".repeat(5000)] {
        b.get(&ia, &play(bad));
    }
    b.get(&ic, &play("builtin:goutte"));
    assert!(b.heard().is_empty());
    // Micro coupé, ou casque coupé.
    for (mute, deaf) in [(true, false), (false, true)] {
        b.st.voice_set(|p| (p.mute, p.deaf) = (mute, deaf)).unwrap();
        pump(&mut [&mut a, &mut b]);
        assert!(b.st.play_sound("builtin:goutte").is_err());
        a.heard();
        a.st.voice.sounds_at.clear();
        a.get(&ib, &play("builtin:goutte"));
        assert!(a.heard().is_empty());
    }
    b.st.voice_set(|p| (p.mute, p.deaf) = (false, false)).unwrap();
    // Micro coupé par une modératrice.
    a.st.voice_moderate(&voice, &ib, VoiceMsg::ServerMute { user: ib.clone(), muted: true }).unwrap();
    pump(&mut [&mut a, &mut b]);
    assert!(b.st.play_sound("builtin:goutte").is_err());
    a.get(&ib, &play("builtin:goutte"));
    assert!(a.heard().is_empty());
}

#[test]
fn a_private_call_only_has_the_built_in_sounds() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let dm = friends(&mut a, &mut b);
    let (sid, _, _) = server(&mut a, &mut [&mut b]);
    let id = add_sound(&mut a, &sid, DROP).unwrap();
    pump(&mut [&mut a, &mut b]);
    a.st.voice_join(&dm, true, false, false).unwrap();
    b.st.voice_join(&dm, false, false, false).unwrap();
    pump(&mut [&mut a, &mut b]);
    assert!(a.st.play_sound(&id).is_err(), "nommer un son d'un serveur dirait que j'y suis");
    a.st.play_sound("builtin:victoire").unwrap();
    pump(&mut [&mut a, &mut b]);
    assert_eq!(b.heard(), vec![(a.id(), "builtin:victoire".to_string())]);
}

/// Le fichier de secours rend les sondages, les votes et les sons.
#[test]
fn a_backup_brings_everything_back() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let (sid, chan, _) = server(&mut a, &mut [&mut b]);
    let id = add_sound(&mut a, &sid, DROP).unwrap();
    let m = a.st.send_poll(&chan, spec(None, false)).unwrap().id;
    pump(&mut [&mut a, &mut b]);
    b.st.vote(&chan, &m, vec![1]).unwrap();
    a.st.vote(&chan, &m, vec![1]).unwrap();
    pump(&mut [&mut a, &mut b]);
    let want = a.tally(&chan, &m);
    assert_eq!(want[1].len(), 2);
    let saved = a.st.export([9; 32], true).unwrap();
    let saved = decode(&encode(&saved).unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(Vault::create_with_params("autre", KdfParams::MINIMUM).unwrap().0);
    let (st, events) = open(dir.path(), &vault, Origin::Backup(Box::new(saved)));
    let mut back = Pc { st, dir, vault, events };
    assert_eq!(back.tally(&chan, &m), want);
    let s = back.st.view_server(&sid).unwrap().sounds.remove(0);
    assert!(s.id == id && s.audio.is_some());
}

// ---------------------------------------------------------------- par la vraie appli

struct Real {
    app: Arc<App>,
    dir: tempfile::TempDir,
    id: String,
}

impl Real {
    async fn new(name: &str) -> Real {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::open_with(dir.path().into(), "test", BuildProof::default(), KdfParams::MINIMUM).await.unwrap());
        let mut p = Real { app, dir, id: String::new() };
        p.id = p.call("createIdentity", json!({ "username": name, "displayName": name, "password": "un mot de passe" })).await["userId"].as_str().unwrap().into();
        p
    }
    async fn run(&self, m: &str, a: Value) -> Result<Value, String> {
        self.app.dispatch(m, a).await.map_err(|e| e.0)
    }
    async fn call(&self, m: &str, a: Value) -> Value {
        self.run(m, a).await.unwrap_or_else(|e| panic!("{m} : {e}"))
    }
    async fn last(&self, chan: &str) -> Value {
        self.run("listMessages", json!({ "channelId": chan, "limit": 100 })).await.ok().and_then(|v| v["messages"].as_array()?.last().cloned()).unwrap_or_default()
    }
    async fn read(&self, id: &str) -> Vec<u8> {
        let (app, path) = (self.app.clone(), format!("/f/{id}"));
        tokio::task::spawn_blocking(move || app.read_blob(&path, None).map(|b| (b.mime, b.data)).unwrap_or_default()).await.map(|(mime, data)| {
            assert!(data.is_empty() || mime == "audio/ogg");
            data
        }).unwrap()
    }
    fn on_disk(&self, needle: &[u8]) -> bool {
        fn walk(d: &std::path::Path, n: &[u8]) -> bool {
            std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| if e.path().is_dir() { walk(&e.path(), n) } else { std::fs::read(e.path()).is_ok_and(|b| b.windows(n.len()).any(|w| w == n)) })
        }
        walk(self.dir.path(), needle)
    }
}

async fn until<F: Future<Output = bool>>(what: &str, f: impl Fn() -> F) {
    let t = std::time::Instant::now();
    while !f().await {
        assert!(t.elapsed() < Duration::from_secs(40), "délai dépassé : {what}");
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

async fn befriend(a: &Real, b: &Real) -> String {
    let code = a.call("createFriendInvite", json!({ "maxUses": 1, "expiresInSeconds": 600 })).await["code"].clone();
    b.call("sendFriendRequest", json!({ "code": code, "wordsConfirmed": true })).await;
    let rel = |x: &Real, id: String| {
        let app = x.app.clone();
        async move { app.dispatch("getUser", json!({ "userId": id })).await.map(|u| u["relationship"].clone()).unwrap_or(Value::Null) }
    };
    until("demande", || async { rel(a, b.id.clone()).await == "pending_in" }).await;
    a.call("acceptFriendRequest", json!({ "userId": b.id, "wordsConfirmed": true })).await;
    until("amis", || async { rel(b, a.id.clone()).await == "friend" }).await;
    a.call("openDm", json!({ "userId": b.id })).await["id"].as_str().unwrap().into()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_voice_message_travels_and_never_touches_the_disk_in_clear() {
    let (a, b) = (Real::new("alice").await, Real::new("bob").await);
    let dm = befriend(&a, &b).await;
    let send = |paths: Vec<String>, once: bool| json!({ "channelId": dm, "content": "", "filePaths": paths, "once": once, "voice": { "durationMs": 77, "peaks": vec![200; 90] } });
    let stage = |b: &[u8]| a.app.stage("enregistrement.ogg", b.to_vec()).unwrap();
    a.call("sendMessage", send(vec![stage(SPRING)], false)).await;
    let ready = |x: &Value| x["attachments"][0]["state"] == "available" && x["attachments"][0]["voice"].is_object();
    until("reçu", || async { ready(&b.last(&dm).await) }).await;
    let at = b.last(&dm).await["attachments"][0].clone();
    // La durée vient du son lui-même, l'onde est bornée, et le fichier est réécrit sans rien d'autre.
    assert!((1_100..=1_200).contains(&at["voice"]["durationMs"].as_u64().unwrap()), "{at}");
    assert_eq!(at["voice"]["peaks"].as_array().unwrap().len(), 64);
    let id = at["id"].as_str().unwrap();
    let heard = b.read(id).await;
    assert!(heard == a.read(id).await && sounds::is_sound(&heard));
    for x in [&a, &b] {
        assert!(!x.on_disk(b"OpusHead") && !x.on_disk(&heard[400..440]) && !x.on_disk(&SPRING[400..440]));
    }
    // Ni deux fichiers, ni autre chose que du son, et rien ne traîne après un refus.
    let blobs = || std::fs::read_dir(a.dir.path().join("data").join("blobs")).unwrap().count();
    let n = blobs();
    assert!(a.run("sendMessage", send(vec![stage(DROP), stage(DROP)], false)).await.is_err());
    assert!(a.run("sendMessage", send(vec![stage(b"MZ, un programme")], false)).await.is_err());
    assert!(a.run("sendMessage", send(vec![stage(b"OggS\0 coup\xc3\xa9")], false)).await.is_err());
    assert!(a.run("sendMessage", send(vec![], false)).await.is_err());
    assert_eq!(blobs(), n);
    let m = a.last(&dm).await["id"].clone();
    assert!(a.run("editMessage", json!({ "channelId": dm, "messageId": m, "content": "x" })).await.is_err());

    // Lecture unique : scellé, ouvert une fois, puis détruit des deux côtés.
    a.call("sendMessage", send(vec![stage(DROP)], true)).await;
    until("scellé", || async { b.last(&dm).await["once"] == "sealed" }).await;
    let sealed = b.last(&dm).await;
    assert!(sealed["attachments"].as_array().unwrap().is_empty(), "l'interface n'en reçoit rien, pas même l'onde");
    let open = json!({ "channelId": dm, "messageId": sealed["id"] });
    let mut opened = Value::Null;
    for _ in 0..200 {
        // Le fichier peut arriver un instant après le message.
        if let Ok(v) = b.run("openOnce", open.clone()).await {
            opened = v;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(ready(&opened), "{opened}");
    let id = opened["attachments"][0]["id"].as_str().unwrap();
    assert!(!b.read(id).await.is_empty());
    b.call("closeOnce", open.clone()).await;
    assert!(b.read(id).await.is_empty() && b.run("openOnce", open).await.is_err());
    until("effacé chez Alice aussi", || async { a.last(&dm).await["once"] == "opened" && a.read(id).await.is_empty() }).await;
}

/// Un serveur sous une identité séparée : chaque commande atteint le bon compte.
#[tokio::test(flavor = "multi_thread")]
async fn a_separate_identity_has_its_own_board_and_polls() {
    let a = Real::new("alice").await;
    let s = a.call("createServer", json!({ "name": "Secret", "template": "own", "separateIdentity": { "username": "zoe", "displayName": "Zoé" } })).await;
    let (sid, chans) = (s["id"].clone(), s["channels"].as_array().unwrap().clone());
    let of = |k: &str| chans.iter().find(|c| c["kind"] == k).unwrap()["id"].clone();
    let path = a.app.stage("son.ogg", SPRING.to_vec()).unwrap();
    let up = a.call("uploadSound", json!({ "serverId": sid, "name": "  Boing ", "path": path, "emoji": "🌀", "volume": 250 })).await;
    assert_eq!((up["name"].as_str(), up["volume"].as_u64(), up["createdBy"].as_str()), (Some("Boing"), Some(100), Some(a.id.as_str())), "{up}");
    let mut events = a.app.subscribe_raw();
    a.call("joinVoice", json!({ "channelId": of("voice") })).await;
    a.call("playSound", json!({ "soundId": up["id"] })).await;
    let e = loop {
        let e = tokio::time::timeout(Duration::from_secs(10), events.recv()).await.unwrap().unwrap();
        if e["type"] == "voice.sound" {
            break e;
        }
    };
    assert_eq!((&e["userId"], &e["soundId"], &e["channelId"]), (&json!(a.id), &up["id"], &of("voice")));
    let p = a.call("sendPoll", json!({ "channelId": of("text"), "question": " Ça va ? ", "options": ["Oui", " ", "Non"], "multi": false, "durationHours": 1 })).await;
    assert_eq!((p["poll"]["question"].as_str(), p["poll"]["options"].as_array().unwrap().len()), (Some("Ça va ?"), 2));
    a.call("votePoll", json!({ "channelId": of("text"), "messageId": p["id"], "choices": [1] })).await;
    let voted = a.last(of("text").as_str().unwrap()).await;
    assert_eq!((&voted["poll"]["options"][1]["voterIds"], &voted["poll"]["mine"]), (&json!([a.id]), &json!([1])));
    for h in [0, 337] {
        assert!(a.run("sendPoll", json!({ "channelId": of("text"), "question": "?", "options": ["a", "b"], "multi": false, "durationHours": h })).await.is_err());
    }
    a.call("deleteSound", json!({ "serverId": sid, "soundId": up["id"] })).await;
    let servers = a.call("listServers", json!({})).await;
    assert!(servers[0]["sounds"].as_array().unwrap().is_empty());
}

/// Un envoi refusé rend ce qui avait été collé ; un fichier ne se décrit que s'il a été choisi.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_message_gives_its_files_back() {
    let a = Real::new("alice").await;
    let s = a.call("createServer", json!({ "name": "Essai", "template": "own" })).await;
    let chan = s["channels"].as_array().unwrap().iter().find(|c| c["kind"] == "text").unwrap()["id"].clone();
    let path = a.app.stage("note.txt", b"important".to_vec()).unwrap();
    let send = |text: String| json!({ "channelId": chan, "content": text, "filePaths": [path], "once": false });
    let blobs = || std::fs::read_dir(a.dir.path().join("data").join("blobs")).unwrap().count();
    let n = blobs();
    assert!(a.run("sendMessage", send("x".repeat(4001))).await.is_err());
    assert_eq!(blobs(), n, "rien ne traîne après un refus");
    let m = a.call("sendMessage", send("voilà".into())).await;
    assert_eq!(m["attachments"][0]["name"], "note.txt");

    let file = a.dir.path().join("photo.png");
    std::fs::write(&file, include_bytes!("../../../app/src-tauri/icons/icon.png")).unwrap();
    let ask = json!({ "path": file.to_str().unwrap() });
    a.app.paths.strict.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(a.run("describeFile", ask.clone()).await.is_err(), "jamais choisi");
    a.app.paths.allow(file.clone());
    let d = a.call("describeFile", ask).await;
    assert_eq!((d["mime"].as_str(), d["size"].as_u64()), (Some("image/png"), Some(std::fs::metadata(&file).unwrap().len())));
    assert!(d["preview"].as_str().unwrap().starts_with("data:image/"));
}

/// Remonter loin dans l'historique puis redescendre ; chercher sans accents, par morceaux.
#[tokio::test(flavor = "multi_thread")]
async fn history_reads_both_ways_and_search_ignores_accents() {
    let a = Real::new("alice").await;
    let s = a.call("createServer", json!({ "name": "Essai", "template": "own" })).await;
    let chan = s["channels"].as_array().unwrap().iter().find(|c| c["kind"] == "text").unwrap()["id"].clone();
    for i in 0..130 {
        a.call("sendMessage", json!({ "channelId": chan, "content": format!("Été n° {i}"), "filePaths": [], "once": false })).await;
    }
    let ids = |v: &Value| v["messages"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let all = ids(&a.call("listMessages", json!({ "channelId": chan, "limit": 200 })).await);
    assert_eq!(all.len(), 130);
    let around = a.call("getMessagesAround", json!({ "channelId": chan, "messageId": all[40], "limit": 20 })).await;
    assert_eq!((&around["hasMoreBefore"], &around["hasMoreAfter"]), (&json!(true), &json!(true)));
    let mut seen = ids(&around);
    loop {
        let p = a.call("listMessages", json!({ "channelId": chan, "after": seen.last(), "limit": 30 })).await;
        seen.extend(ids(&p));
        if p["hasMoreAfter"] == false {
            break;
        }
    }
    assert_eq!(seen, all[30..]);
    a.call("deleteMessage", json!({ "channelId": chan, "messageId": all[129] })).await;
    assert!(a.run("listMessages", json!({ "channelId": chan, "after": all[129], "limit": 5 })).await.is_err(), "repère supprimé");

    let ask = |before: Option<i64>| json!({ "text": "ETE", "scope": { "serverId": s["id"] }, "before": before });
    let first = a.call("searchMessages", ask(None)).await;
    let first = first.as_array().unwrap();
    assert_eq!(first.len(), 100);
    let rest = a.call("searchMessages", ask(first[99]["createdAt"].as_i64())).await;
    let mut found: Vec<_> = first.iter().chain(rest.as_array().unwrap()).map(|m| m["id"].to_string()).collect();
    found.sort();
    found.dedup();
    assert_eq!(found.len(), 129);
}
