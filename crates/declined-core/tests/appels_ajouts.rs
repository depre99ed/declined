//! Appels de la 1.0.6 : chuchoter, micro partagé, cinéma. Aucun réseau : on livre à `State::handle` ce que la session
//! aurait authentifié. Le tri de la voix lui-même est essayé dans `voice/media.rs`.

use std::sync::Arc;

use declined_core::channel_log::AttachmentMeta;
use declined_core::engine::{files, state::*, Origin};
use declined_core::model::*;
use declined_core::server_state::ServerOpKind;
use declined_core::store::Store;
use declined_crypto::vault::{KdfParams, Vault};
use declined_proto::wire::*;
use declined_proto::{decode, encode};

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
    fn get(&mut self, from: &str, p: &AppPayload) {
        let via = self.st.main_of(from);
        let _ = self.st.handle(from, via, &encode(p).unwrap());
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

fn join(x: &mut Pc, voice: &str) {
    x.st.voice_join(voice, false, false, false).unwrap();
}

/// Trois (ou quatre) personnes dans le même salon vocal : (PC, serveur, salon).
fn room(names: &[&str]) -> (Vec<Pc>, String, String) {
    let mut pcs: Vec<Pc> = names.iter().map(|n| pc(n)).collect();
    let (sid, voice) = {
        let (first, rest) = pcs.split_at_mut(1);
        let mut others: Vec<&mut Pc> = rest.iter_mut().collect();
        let (sid, _, voice) = server(&mut first[0], &mut others);
        (sid, voice)
    };
    for p in pcs.iter_mut() {
        join(p, &voice);
    }
    flow(&mut pcs);
    (pcs, sid, voice)
}

fn flow(pcs: &mut [Pc]) {
    let mut all: Vec<&mut Pc> = pcs.iter_mut().collect();
    pump(&mut all);
}

fn call(x: &Pc) -> CallSession {
    x.st.view_call().unwrap()
}

/// Qui me chuchote, vu d'ici.
fn whisperers(x: &Pc) -> Vec<String> {
    call(x).participants.iter().filter(|p| p.whispering_to_me).map(|p| p.user_id.clone()).collect()
}

fn events(x: &mut Pc) -> Vec<CoreEvent> {
    std::iter::from_fn(|| x.events.try_recv().ok()).collect()
}

/// Ce que `from` dit à `to` dans l'appel, sous la forme d'un identifiant de son.
fn hidden(to: &mut Pc, from: &str, sid: &str, voice: &str, text: &str) {
    let scope = Scope { space: sid.into(), chan: voice.into() };
    to.get(from, &AppPayload::Voice { scope, msg: VoiceMsg::Sound { id: text.into() } });
}

/// Les messages cachés en attente de partir vers quelqu'un.
fn queued(x: &Pc, to: &str) -> Vec<String> {
    let of = |i: &OutItem| match decode::<AppPayload>(&i.payload) {
        Ok(AppPayload::Voice { msg: VoiceMsg::Sound { id }, .. }) => Some(id),
        _ => None,
    };
    x.st.outbox.get(to).into_iter().flatten().filter_map(of).collect()
}

// ------------------------------------------------------------ chuchoter

#[test]
fn a_whisper_is_told_to_its_target_only() {
    let (mut p, _, _) = room(&["alice", "bob", "carole"]);
    let (a, b, c) = (p[0].id(), p[1].id(), p[2].id());
    p[0].st.set_whisper(vec![b.clone()]).unwrap();
    assert_eq!(queued(&p[0], &b), ["whisper:1"]);
    assert!(queued(&p[0], &c).is_empty(), "les autres ne sont pas prévenus");
    flow(&mut p);
    assert_eq!(call(&p[0]).whisper, [b.clone()]);
    assert_eq!(whisperers(&p[1]), [a.clone()]);
    assert!(whisperers(&p[2]).is_empty());
    // On en ajoute une, puis on arrête.
    p[0].st.set_whisper(vec![b.clone(), c.clone()]).unwrap();
    flow(&mut p);
    assert_eq!(whisperers(&p[2]), [a.clone()]);
    p[0].st.set_whisper(vec![]).unwrap();
    flow(&mut p);
    assert!(call(&p[0]).whisper.is_empty() && whisperers(&p[1]).is_empty() && whisperers(&p[2]).is_empty());
    assert!(!call(&p[0]).participants.iter().any(|s| s.user_id == a && s.self_mute), "arrêter à la main ne coupe pas le micro");
}

#[test]
fn whispering_needs_three_people_and_someone_who_is_there() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let (_, _, voice) = server(&mut a, &mut [&mut b]);
    assert!(a.st.set_whisper(vec![b.id()]).is_err(), "hors appel");
    join(&mut a, &voice);
    join(&mut b, &voice);
    pump(&mut [&mut a, &mut b]);
    let (ia, ib) = (a.id(), b.id());
    assert!(a.st.set_whisper(vec![ib]).is_err(), "à deux");
    assert!(a.st.set_whisper(vec![ia]).is_err(), "à soi");
    assert!(a.st.set_whisper(vec!["ff".repeat(32)]).is_err(), "inconnu");
    assert!(call(&a).whisper.is_empty());
}

#[test]
fn leaving_mid_whisper_mutes_my_microphone() {
    let (mut p, _, _) = room(&["alice", "bob", "carole", "david"]);
    let (a, b, c) = (p[0].id(), p[1].id(), p[2].id());
    p[0].st.set_whisper(vec![b.clone(), c.clone()]).unwrap();
    flow(&mut p);
    events(&mut p[0]);
    // Une des deux s'en va : on continue avec l'autre, sans rien couper.
    p[2].st.voice_leave();
    flow(&mut p);
    assert_eq!(call(&p[0]).whisper, [b.clone()]);
    assert!(!p[0].st.voice.hub.lock().unwrap().muted);
    assert!(!events(&mut p[0]).iter().any(|e| matches!(e, CoreEvent::WhisperStopped { .. })));
    // La dernière s'en va : plus de chuchotement ET micro coupé.
    p[1].st.voice_leave();
    flow(&mut p);
    assert!(call(&p[0]).whisper.is_empty());
    assert!(p[0].st.voice.hub.lock().unwrap().muted);
    assert!(call(&p[0]).participants.iter().any(|s| s.user_id == a && s.self_mute));
    assert!(events(&mut p[0]).iter().any(|e| matches!(e, CoreEvent::WhisperStopped { user_id } if *user_id == b)));
    // Quitter remet tout à zéro, des deux côtés.
    p[0].st.voice_set(|s| s.mute = false).unwrap();
    let chan = call(&p[0]).channel_id;
    join(&mut p[1], &chan);
    join(&mut p[2], &chan);
    flow(&mut p);
    p[0].st.set_whisper(vec![b.clone()]).unwrap();
    flow(&mut p);
    assert_eq!(whisperers(&p[1]), [a]);
    p[0].st.voice_leave();
    flow(&mut p);
    assert!(whisperers(&p[1]).is_empty());
}

#[test]
fn hostile_whisper_marks_are_ignored_and_limited() {
    let (mut p, sid, voice) = room(&["alice", "bob", "carole"]);
    let b = p[1].id();
    for bad in ["whisper:", "whisper:2", "whisper:1:1", "whisper:oui", &format!("whisper:{}", "1".repeat(5_000))] {
        hidden(&mut p[0], &b, &sid, &voice, bad);
    }
    assert!(whisperers(&p[0]).is_empty());
    // De quelqu'un qui n'est pas dans l'appel.
    p[2].st.voice_leave();
    flow(&mut p);
    let c = p[2].id();
    hidden(&mut p[0], &c, &sid, &voice, "whisper:1");
    assert!(whisperers(&p[0]).is_empty());
    // En rafale : quelques changements passent, puis plus rien. Et aucun son n'est joué.
    events(&mut p[0]);
    for i in 0..500 {
        hidden(&mut p[0], &b, &sid, &voice, if i % 2 == 0 { "whisper:1" } else { "whisper:0" });
    }
    let e = events(&mut p[0]);
    let calls = e.iter().filter(|e| matches!(e, CoreEvent::CallUpdated { .. })).count();
    assert!((1..=40).contains(&calls), "{calls}");
    assert!(!e.iter().any(|e| matches!(e, CoreEvent::SoundPlayed { .. })));
}

// ------------------------------------------------------------ micro partagé

fn state_of(x: &Pc, uid: &str) -> String {
    call(x).mic.borrow.iter().find(|r| r.user_id == uid).map_or(String::new(), |r| r.state.clone())
}

#[test]
fn a_voice_is_passed_on_only_with_consent_and_until_it_is_withdrawn() {
    let (mut p, _, _) = room(&["alice", "bob", "carole"]);
    let (a, b, c) = (p[0].id(), p[1].id(), p[2].id());
    assert!(p[1].st.mic_pass(&a, true).is_err(), "sans avoir demandé");
    p[1].st.mic_ask(&a).unwrap();
    assert_eq!(queued(&p[1], &a), ["mic:ask"]);
    assert!(queued(&p[1], &c).is_empty());
    flow(&mut p);
    assert_eq!(call(&p[0]).mic.asks, [b.clone()]);
    assert_eq!(state_of(&p[1], &a), "waiting");
    assert!(p[1].st.mic_pass(&a, true).is_err(), "pas encore répondu");
    p[0].st.mic_answer(&b, true).unwrap();
    flow(&mut p);
    assert_eq!((state_of(&p[1], &a).as_str(), call(&p[0]).mic.lent), ("yes", vec![b.clone()]));
    assert!(call(&p[1]).mic.passing.is_empty() && call(&p[0]).mic.used.is_empty(), "l'accord seul ne fait rien passer");
    p[1].st.mic_pass(&a, true).unwrap();
    flow(&mut p);
    assert_eq!((call(&p[1]).mic.passing, call(&p[0]).mic.used), (vec![a.clone()], vec![b.clone()]));
    p[1].st.mic_pass(&a, false).unwrap();
    flow(&mut p);
    assert!(call(&p[1]).mic.passing.is_empty() && call(&p[0]).mic.used.is_empty());
    // Retrait en plein passage : coupé aussitôt, et plus question de redemander dans cet appel.
    p[1].st.mic_pass(&a, true).unwrap();
    flow(&mut p);
    p[0].st.mic_answer(&b, false).unwrap();
    assert!(call(&p[0]).mic.used.is_empty());
    flow(&mut p);
    assert!(call(&p[1]).mic.passing.is_empty());
    assert_eq!(state_of(&p[1], &a), "no");
    assert!(p[1].st.mic_pass(&a, true).is_err() && p[1].st.mic_ask(&a).is_err());
    assert!(p[0].st.mic_answer(&b, true).is_err(), "un refus ne se reprend pas par une vieille fenêtre");
    assert!(call(&p[2]).mic.asks.is_empty() && call(&p[2]).mic.used.is_empty(), "la troisième personne n'en sait rien");
}

#[test]
fn refusal_departure_and_a_new_call_all_withdraw_the_consent() {
    let (mut p, _, voice) = room(&["alice", "bob"]);
    let (a, b) = (p[0].id(), p[1].id());
    p[1].st.mic_ask(&a).unwrap();
    flow(&mut p);
    p[0].st.mic_answer(&b, false).unwrap();
    flow(&mut p);
    assert_eq!(state_of(&p[1], &a), "no");
    assert!(call(&p[0]).mic.asks.is_empty() && call(&p[0]).mic.lent.is_empty());
    // Partir et revenir : tout est à redemander.
    p[0].st.voice_leave();
    flow(&mut p);
    assert!(call(&p[1]).mic.borrow.is_empty());
    join(&mut p[0], &voice);
    flow(&mut p);
    p[1].st.mic_ask(&a).unwrap();
    flow(&mut p);
    p[0].st.mic_answer(&b, true).unwrap();
    flow(&mut p);
    p[1].st.mic_pass(&a, true).unwrap();
    flow(&mut p);
    p[1].st.voice_leave();
    flow(&mut p);
    let m = call(&p[0]).mic;
    assert!(m.lent.is_empty() && m.used.is_empty() && m.asks.is_empty());
    join(&mut p[1], &voice);
    flow(&mut p);
    assert!(call(&p[1]).mic.passing.is_empty() && state_of(&p[1], &a).is_empty());
    assert!(p[1].st.mic_pass(&a, true).is_err());
}

#[test]
fn hostile_mic_messages_change_nothing() {
    let (mut p, sid, voice) = room(&["alice", "bob", "carole"]);
    let (a, b, c) = (p[0].id(), p[1].id(), p[2].id());
    events(&mut p[0]);
    events(&mut p[1]);
    // Personne n'a rien demandé ni permis : un « oui » ou un « ça passe » tombent dans le vide.
    for t in ["mic:yes", "mic:no", "mic:on", "mic:off", "mic:", "mic:ask:1", "mic:YES", &format!("mic:{}", "a".repeat(9_000))] {
        hidden(&mut p[0], &b, &sid, &voice, t);
    }
    let m = call(&p[0]).mic;
    assert!(m.asks.is_empty() && m.lent.is_empty() && m.used.is_empty() && m.borrow.is_empty() && m.passing.is_empty());
    assert!(!events(&mut p[0]).iter().any(|e| matches!(e, CoreEvent::CallUpdated { .. } | CoreEvent::SoundPlayed { .. })));
    // Le « oui » d'une autre personne que celle que j'ai sollicitée ne compte pas.
    p[1].st.mic_ask(&a).unwrap();
    hidden(&mut p[1], &c, &sid, &voice, "mic:yes");
    assert!(p[1].st.mic_pass(&a, true).is_err() && p[1].st.mic_pass(&c, true).is_err());
    // En rafale, des demandes répétées ne relancent ni la fenêtre ni des réponses sans fin.
    for _ in 0..500 {
        hidden(&mut p[0], &b, &sid, &voice, "mic:ask");
    }
    assert_eq!(events(&mut p[0]).iter().filter(|e| matches!(e, CoreEvent::CallUpdated { .. })).count(), 1);
    p[0].st.mic_answer(&b, false).unwrap();
    for _ in 0..500 {
        hidden(&mut p[0], &b, &sid, &voice, "mic:ask");
    }
    assert!(call(&p[0]).mic.asks.is_empty() && queued(&p[0], &b).len() <= 25);
    // Hors de l'appel.
    p[2].st.voice_leave();
    flow(&mut p);
    hidden(&mut p[0], &c, &sid, &voice, "mic:ask");
    assert!(call(&p[0]).mic.asks.is_empty());
    assert!(p[0].st.mic_ask(&c).is_err() && p[0].st.mic_answer(&c, true).is_err());
}

#[test]
fn a_whispered_voice_is_never_passed_on() {
    let (mut p, _, _) = room(&["alice", "bob", "carole"]);
    let (a, b) = (p[0].id(), p[1].id());
    p[1].st.mic_ask(&a).unwrap();
    flow(&mut p);
    p[0].st.mic_answer(&b, true).unwrap();
    flow(&mut p);
    p[1].st.mic_pass(&a, true).unwrap();
    flow(&mut p);
    p[0].st.set_whisper(vec![b.clone()]).unwrap();
    flow(&mut p);
    assert!(call(&p[1]).mic.passing.is_empty(), "elle me chuchote : sa voix reste ici");
    p[0].st.set_whisper(vec![]).unwrap();
    flow(&mut p);
    assert_eq!(call(&p[1]).mic.passing, [a]);
}

// ------------------------------------------------------------ cinéma

/// Une vidéo (ou autre chose) envoyée dans le salon par `x` : (message, fichier).
fn post(x: &mut Pc, chan: &str, key: u8, mime: &str) -> (String, String) {
    let key = [key; 32];
    let id = files::id_for(&x.id(), &key);
    let a = AttachmentMeta { id: id.clone(), name: "film.mp4".into(), size: 5_000, mime: mime.into(), width: None, height: None, duration_ms: None, root: [0; 32], file_key: key, thumbnail: None, voice: None };
    (x.st.send_message(chan, "", None, vec![a]).unwrap().id, id)
}

fn film(x: &Pc) -> Option<FilmView> {
    call(x).film
}

/// (lecture, position arrondie à la seconde, numéro, par qui)
fn state(x: &Pc) -> (bool, u64, u32, String) {
    let f = film(x).unwrap();
    (f.playing, (f.position_ms + 100) / 1000, f.order, f.by)
}

#[test]
fn everyone_plays_the_same_film_and_the_last_order_wins() {
    let (mut p, _, voice) = room(&["alice", "bob", "carole"]);
    let (a, b) = (p[0].id(), p[1].id());
    let (msg, att) = post(&mut p[0], &voice, 1, "video/mp4");
    flow(&mut p);
    p[0].st.film_open(&msg, &att).unwrap();
    flow(&mut p);
    for x in &p {
        let f = film(x).unwrap();
        assert!(f.joined && !f.playing && f.order == 1 && f.attachment_id == att && f.message_id == msg);
    }
    p[1].st.film_ready(&att, 40).unwrap();
    p[0].st.film_ready(&att, 100).unwrap();
    flow(&mut p);
    let mut seen: Vec<(String, u8)> = film(&p[2]).unwrap().viewers.iter().map(|v| (v.user_id.clone(), v.percent)).collect();
    seen.sort_by_key(|v| v.1);
    assert_eq!(seen.iter().map(|v| v.1).collect::<Vec<_>>(), [0, 40, 100]);
    // Tout le monde peut commander.
    p[1].st.film_state(&att, true, 60_000).unwrap();
    flow(&mut p);
    for x in &p {
        assert_eq!(state(x), (true, 60, 2, b.clone()));
    }
    // Deux ordres au même instant : les trois tombent d'accord, quel que soit l'ordre d'arrivée.
    p[0].st.film_state(&att, false, 10_000).unwrap();
    p[1].st.film_state(&att, true, 30_000).unwrap();
    flow(&mut p);
    let won = if a > b { (false, 10, 3, a.clone()) } else { (true, 30, 3, b.clone()) };
    for x in &p {
        assert_eq!(state(x), won);
    }
}

#[test]
fn film_orders_out_of_order_or_hostile_change_nothing() {
    let (mut p, sid, voice) = room(&["alice", "bob", "carole"]);
    let b = p[1].id();
    let (msg, att) = post(&mut p[0], &voice, 1, "video/mp4");
    flow(&mut p);
    p[0].st.film_open(&msg, &att).unwrap();
    flow(&mut p);
    let say = |p: &mut Vec<Pc>, t: String| hidden(&mut p[2], &b, &sid, &voice, &t);
    say(&mut p, format!("film:s:{att}:9:l:50000"));
    assert_eq!(state(&p[2]), (true, 50, 9, b.clone()));
    // Un ordre en retard, un numéro délirant, des champs abîmés, un autre fichier : ignorés.
    let other = "0".repeat(32);
    for bad in [
        format!("film:s:{att}:8:p:1000"),
        format!("film:s:{att}:4000000000:p:1000"),
        format!("film:s:{att}:900000:p:1000"),
        format!("film:s:{att}:10:p:999999999999"),
        format!("film:s:{att}:10:x:1000"),
        format!("film:s:{att}:-1:p:1000"),
        format!("film:s:{att}:10:p"),
        format!("film:s:{other}:10:p:1000"),
        format!("film:o:{msg}:{att}:0"),
        format!("film:o:pas-un-message:{other}:10"),
        format!("film:o:{msg}:../../x:10"),
        format!("film:o:{msg}:{other}:999999"),
        format!("film:o:{msg}:{other}:8"),
        format!("film:r:{att}:200"),
        format!("film:q:{other}"),
        "film:".into(),
        format!("film:s:{}", "9".repeat(4_000)),
    ] {
        say(&mut p, bad.clone());
        assert_eq!(state(&p[2]), (true, 50, 9, b.clone()), "{bad}");
        assert_eq!(film(&p[2]).unwrap().attachment_id, att, "{bad}");
    }
    // Un rappel du même ordre recale la position sans compter pour un nouvel ordre.
    say(&mut p, format!("film:s:{att}:9:l:55000"));
    assert_eq!(state(&p[2]), (true, 55, 9, b.clone()));
    // Un état qui devance son film (autre chemin) n'en crée pas.
    p[2].st.film_join(&att, false).unwrap();
    p[2].st.voice_leave();
    let c = voice.clone();
    join(&mut p[2], &c);
    say(&mut p, format!("film:s:{att}:9:l:55000"));
    assert!(film(&p[2]).is_none());
    // Les commandes aussi sont vérifiées.
    let (text_msg, doc) = post(&mut p[0], &voice, 2, "application/pdf");
    assert!(p[0].st.film_open(&text_msg, &doc).is_err(), "pas une vidéo");
    assert!(p[0].st.film_open(&msg, &other).is_err() && p[0].st.film_open("m00000000000000000000000000000000", &att).is_err());
    assert!(p[0].st.film_state(&other, true, 0).is_err() && p[0].st.film_ready(&other, 5).is_err());
    p[0].st.voice_leave();
    assert!(p[0].st.film_open(&msg, &att).is_err(), "hors appel");
}

#[test]
fn leaving_a_film_and_arriving_late() {
    let (mut p, _, voice) = room(&["alice", "bob", "carole"]);
    let (a, c) = (p[0].id(), p[2].id());
    p[2].st.voice_leave();
    flow(&mut p);
    let (msg, att) = post(&mut p[0], &voice, 1, "video/mp4");
    flow(&mut p);
    p[0].st.film_open(&msg, &att).unwrap();
    p[0].st.film_state(&att, true, 90_000).unwrap();
    flow(&mut p);
    // Carole arrive en cours de route : elle reçoit le film et sa position.
    join(&mut p[2], &voice);
    flow(&mut p);
    let (playing, at, order, by) = state(&p[2]);
    assert_eq!((playing, at, order, by), (true, 90, 2, a.clone()));
    assert!(film(&p[2]).unwrap().joined);
    assert_eq!(film(&p[2]).unwrap().viewers.len(), 3);
    // Elle quitte : les autres continuent, et elle peut revenir.
    p[2].st.film_join(&att, false).unwrap();
    flow(&mut p);
    assert!(!film(&p[2]).unwrap().joined && p[2].st.film_state(&att, false, 0).is_err());
    assert!(film(&p[0]).unwrap().viewers.iter().all(|v| v.user_id != c));
    p[2].st.film_join(&att, true).unwrap();
    flow(&mut p);
    assert_eq!(film(&p[0]).unwrap().viewers.len(), 3);
    // Des départs de l'appel retirent de la liste ; quand plus personne ne regarde, le film s'arrête partout.
    p[0].st.voice_leave();
    flow(&mut p);
    assert_eq!(film(&p[1]).unwrap().viewers.len(), 2);
    p[1].st.film_join(&att, false).unwrap();
    flow(&mut p);
    p[2].st.film_join(&att, false).unwrap();
    flow(&mut p);
    assert!(film(&p[1]).is_none() && film(&p[2]).is_none());
}
