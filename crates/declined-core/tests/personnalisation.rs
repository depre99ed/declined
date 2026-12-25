//! Ajouts de la 1.0.5 : sons personnels, style du pseudo, thème et profil par serveur, rôles en dégradé.
//! Aucun réseau : on livre à `State::handle` ce que la session aurait authentifié. La 1.0.4 est jouée par
//! son propre décodage : les mêmes structures, sans regarder ce qui suit.

use std::sync::Arc;

use declined_core::engine::{sounds, state::*, Origin};
use declined_core::model::*;
use declined_core::server_state::{ServerLog, ServerOp, ServerOpKind};
use declined_core::store::Store;
use declined_crypto::vault::{KdfParams, Vault};
use declined_proto::extra::{self, CardExtra, NameLook, RoleExtra, ServerProfile};
use declined_proto::wire::*;
use declined_proto::{decode, encode};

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

/// (qui, quel son, détails d'un son perso) depuis la dernière fois.
fn heard(x: &mut Pc) -> Vec<(String, String, Option<HeardSound>)> {
    let mut v = Vec::new();
    while let Ok(e) = x.events.try_recv() {
        if let CoreEvent::SoundPlayed { user_id, sound_id, sound, .. } = e {
            v.push((user_id, sound_id, sound));
        }
    }
    v
}

fn add(x: &mut Pc, file: &[u8]) -> String {
    x.st.add_my_sound("Klaxon", Some("📯".into()), 60, sounds::clean(file).unwrap()).unwrap()
}

fn join(x: &mut Pc, voice: &str) {
    x.st.voice_join(voice, false, false, false).unwrap();
}

/// Attend un peu, comme entre deux clics.
fn breathe() {
    std::thread::sleep(std::time::Duration::from_millis(150));
}

#[test]
fn my_sound_is_heard_by_the_call_and_nobody_else_can_fetch_it() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (_, _, voice) = server(&mut a, &mut [&mut b, &mut c]);
    let id = add(&mut a, DROP);
    join(&mut a, &voice);
    join(&mut b, &voice);
    pump(&mut [&mut a, &mut b, &mut c]);
    heard(&mut a);
    heard(&mut b);
    a.st.play_sound(&format!("mine:{id}")).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    for x in [&mut a, &mut b] {
        let h = heard(x);
        assert_eq!(h.len(), 1, "entendu une fois");
        let s = h[0].2.clone().unwrap();
        assert_eq!((h[0].1.clone(), s.volume, s.emoji.as_deref(), s.entry), (format!("mine:{id}"), 60, Some("📯"), false));
        assert!(s.url.ends_with(&format!("/s/{id}")));
    }
    assert_eq!(b.st.sound_bytes(&id), a.st.my_sound(&id).map(|s| s.bytes));
    // Chez bob, en mémoire seulement : rien dans ses images, ni dans ses sons.
    assert!(b.st.my_sounds().unwrap().is_empty() && b.st.store.get_record::<Vec<u8>>("asset", &id).unwrap().is_none());
    // Carole, hors de l'appel, ne peut pas le demander même en connaissant son empreinte.
    let h: [u8; 32] = hex::decode(&id).unwrap().try_into().unwrap();
    assert!(a.st.serve_my_sound(&c.id(), &h).is_none() && a.st.serve_my_sound(&b.id(), &h).is_some());
    let ic = c.id();
    a.get(&ic, &AppPayload::AssetRequest(vec![h]));
    assert!(a.st.outbox.get(&ic).into_iter().flatten().all(|i| !matches!(decode::<AppPayload>(&i.payload), Ok(AppPayload::Asset(_)))));
    // Le rejouer ne le redemande pas.
    breathe();
    a.st.play_sound(&format!("mine:{id}")).unwrap();
    pump(&mut [&mut a, &mut b, &mut c]);
    assert_eq!(heard(&mut b).len(), 1);
}

#[test]
fn hostile_personal_sounds_are_ignored() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let (sid, _, voice) = server(&mut a, &mut [&mut b]);
    let id = add(&mut b, DROP);
    join(&mut a, &voice);
    join(&mut b, &voice);
    pump(&mut [&mut a, &mut b]);
    heard(&mut a);
    let ib = b.id();
    let scope = Scope { space: sid.clone(), chan: voice.clone() };
    let say = |a: &mut Pc, id: &str| a.get(&ib, &AppPayload::Voice { scope: scope.clone(), msg: VoiceMsg::Sound { id: id.into() } });
    let asked = |a: &Pc| a.st.outbox.get(&ib).into_iter().flatten().filter(|i| matches!(decode::<AppPayload>(&i.payload), Ok(AppPayload::AssetRequest(_)))).count();
    for bad in ["mine:", "mine:zz:60", &format!("mine:{id}:200"), &format!("mine:{id}:60:<img>"), &format!("mine:{id}:60:bonjour"), &format!("entry:{id}"), &format!("mine:{}:60", &id[..10])] {
        say(&mut a, bad);
    }
    assert_eq!(asked(&a), 0);
    // Des octets que personne n'a demandés, ou qui ne sont pas un son, n'entrent nulle part.
    let clean = sounds::clean(SPRING).unwrap();
    let h = *blake3::hash(&clean).as_bytes();
    a.get(&ib, &AppPayload::Asset(clean));
    assert!(a.st.sound_bytes(&hex::encode(h)).is_none());
    let junk = vec![7u8; 1000];
    let jh = *blake3::hash(&junk).as_bytes();
    say(&mut a, &format!("mine:{}:60", hex::encode(jh)));
    assert_eq!(asked(&a), 1);
    a.get(&ib, &AppPayload::Asset(junk));
    assert!(a.st.sound_bytes(&hex::encode(jh)).is_none() && heard(&mut a).is_empty());
    // En rafale, un son qu'on n'a pas encore n'est demandé qu'une fois.
    a.st.voice.wanted.clear();
    for _ in 0..5 {
        say(&mut a, &format!("mine:{id}:60"));
    }
    assert_eq!(asked(&a), 2);
    // Micro coupé : muet.
    breathe();
    b.st.voice.mine.as_mut().unwrap().me.mute = true;
    a.st.voice.rooms.get_mut(&voice).unwrap().get_mut(&ib).unwrap().mute = true;
    a.st.voice.wanted.clear();
    say(&mut a, &format!("mine:{id}:60"));
    assert_eq!(asked(&a), 2);
    assert!(b.st.play_sound(&format!("mine:{id}")).is_err());
    // Un son qu'on n'a pas (identité séparée, son supprimé) ne part pas.
    assert!(a.st.play_sound(&format!("mine:{id}")).is_err());
}

#[test]
fn an_entrance_sound_plays_on_arrival_unless_refused() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let (_, _, voice) = server(&mut a, &mut [&mut b]);
    let id = add(&mut b, DROP);
    assert!(b.st.settings.entrance_sound.is_none() && a.st.settings.hear_entry_sounds, "éteint par défaut");
    join(&mut a, &voice);
    pump(&mut [&mut a, &mut b]);
    b.st.settings.entrance_sound = Some(id.clone());
    join(&mut b, &voice);
    pump(&mut [&mut a, &mut b]);
    let h = heard(&mut a);
    assert!(h.len() == 1 && h[0].2.as_ref().unwrap().entry, "{h:?}");
    b.st.voice_leave();
    pump(&mut [&mut a, &mut b]);
    breathe();
    a.st.settings.hear_entry_sounds = false;
    join(&mut b, &voice);
    pump(&mut [&mut a, &mut b]);
    assert!(heard(&mut a).is_empty());
    // Supprimer le son retire le réglage.
    b.st.delete_my_sound(&id).unwrap();
    assert!(b.st.settings.entrance_sound.is_none() && b.st.my_sounds().unwrap().is_empty());
}

#[test]
fn my_sounds_are_named_capped_and_survive_a_restart() {
    let mut a = pc("alice");
    let id = add(&mut a, DROP);
    assert!(a.st.add_my_sound("Deux", None, 100, sounds::clean(DROP).unwrap()).is_err(), "déjà là");
    assert!(a.st.add_my_sound("Brut", None, 100, b"OggS rien".to_vec()).is_err());
    assert!(a.st.add_my_sound(" ", None, 100, sounds::clean(SPRING).unwrap()).is_err());
    assert!(a.st.add_my_sound("x", Some("texte".into()), 100, sounds::clean(SPRING).unwrap()).is_err());
    a.st.update_my_sound(&id, Some("Trompette".into()), Some(None), Some(250)).unwrap();
    let a = a.reopen();
    let s = a.st.my_sound(&id).unwrap();
    assert_eq!((s.name.as_str(), s.emoji, s.volume), ("Trompette", None, 100));
}

#[test]
fn name_look_and_theme_ride_on_the_card() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    friends(&mut a, &mut b);
    let ia = a.id();
    let look = NameLook { font: 5, effect: 1, colors: vec![[255, 0, 0], [0, 128, 255]] };
    a.st.my_extra = CardExtra { name: Some(look), theme: Some([[10, 20, 30], [40, 50, 60]]) };
    a.st.refresh_card().unwrap();
    pump(&mut [&mut a, &mut b]);
    let u = b.st.view_user(&ia).unwrap().style;
    let n = u.name_look.unwrap();
    assert_eq!((n.font, n.effect, n.colors), (5, 1, vec!["#ff0000".to_string(), "#0080ff".to_string()]));
    assert_eq!(u.theme.unwrap(), ["#0a141e".to_string(), "#28323c".to_string()]);
    // La 1.0.4 lit la même carte, signée pareil, sans rien voir de plus.
    let old: Card = decode(&a.st.my_card.body).unwrap();
    assert_eq!(old.profile.username, "alice");
    assert!(a.st.my_card.body.starts_with(&encode(&old).unwrap()) && a.st.my_card.body.len() > encode(&old).unwrap().len());
    // Sans les styles des autres : le pseudo redevient simple, le thème reste.
    b.st.settings.hide_name_styles = true;
    let u = b.st.view_user(&ia).unwrap().style;
    assert!(u.name_look.is_none() && u.name_style.is_none() && u.theme.is_some());
    // Gardé après redémarrage, chez l'une comme chez l'autre.
    let (a, b) = (a.reopen(), b.reopen());
    assert!(a.st.my_extra.name.is_some() && b.st.contacts[&ia].extra.name.is_some());
    // Valeurs hors bornes d'une appli modifiée : ignorées.
    let mut a = a;
    a.st.my_extra = CardExtra { name: Some(NameLook { font: 99, effect: 0, colors: vec![[0; 3]] }), theme: None };
    a.st.refresh_card().unwrap();
    let mut b = b;
    let card = a.st.my_card.clone();
    b.st.learn_card(&card, None, false, None).unwrap();
    assert!(b.st.contacts[&ia].extra.name.is_none());
}

/// Ce que la 1.0.4 comprend d'un journal : les mêmes opérations, sans ce qui les suit.
fn as_1_0_4(x: &Pc, sid: &str) -> (ServerLog, usize) {
    let signed = x.st.server_ops_signed(sid);
    let ops: Vec<ServerOp> = signed
        .iter()
        .map(|s| {
            let mut op: ServerOp = decode(&s.body).expect("lisible par la 1.0.4");
            op.id = declined_core::ids::derive('o', "serveur", &[sid.as_bytes(), &s.body]);
            op
        })
        .collect();
    let mut log = ServerLog::new(sid);
    log.extend(ops);
    (log, signed.len())
}

#[test]
fn server_profile_and_gradient_never_split_a_server_from_1_0_4() {
    let (mut a, mut b) = (pc("alice"), pc("bob"));
    let (sid, _, _) = server(&mut a, &mut [&mut b]);
    let ib = b.id();
    let role = declined_core::ids::child('r', &a.st.server_op(&sid, ServerOpKind::CreateRole { name: "Or".into() }).unwrap());
    let color = |c: &str| ServerOpKind::UpdateRole { id: role.clone(), name: None, color: Some(Some(c.into())), hoist: None, mentionable: None, permissions: None };
    a.st.server_op_with(&sid, color("#ff0000"), extra::tail(&RoleExtra { color2: Some([0, 0, 255]) })).unwrap();
    pump(&mut [&mut a, &mut b]);
    let profile = ServerProfile { avatar: None, banner: None, bio: Some("ici seulement".into()), theme: Some([[1, 2, 3], [4, 5, 6]]) };
    b.st.server_op_with(&sid, ServerOpKind::SetNickname { user: ib.clone(), nickname: Some("Bobby".into()) }, extra::tail(&profile)).unwrap();
    // D'autres opérations s'appuient ensuite sur celles-là.
    a.st.server_op(&sid, ServerOpKind::CreateCategory { name: "Après".into() }).unwrap();
    pump(&mut [&mut a, &mut b]);
    for x in [&a, &b] {
        let s = x.st.view_server(&sid).unwrap();
        let m = s.members.iter().find(|m| m.user_id == ib).unwrap();
        assert_eq!((m.nickname.as_deref(), m.bio.as_deref()), (Some("Bobby"), Some("ici seulement")));
        assert_eq!(m.theme.clone().unwrap()[0], "#010203");
        let r = s.roles.iter().find(|r| r.id == role).unwrap();
        assert_eq!((r.color.as_deref(), r.color2.as_deref()), (Some("#ff0000"), Some("#0000ff")));
    }
    // Chez la 1.0.4 : toutes les opérations entrent, mêmes identifiants, mêmes salons, couleur unie.
    let (old, total) = as_1_0_4(&a, &sid);
    assert_eq!(old.ops().len(), total);
    let new = a.st.spaces[&sid].log.state();
    assert_eq!(old.op_ids(), a.st.spaces[&sid].log.op_ids());
    assert_eq!(old.state().categories, new.categories);
    assert_eq!(old.state().members[&ib].nickname.as_deref(), Some("Bobby"));
    assert!(old.state().members[&ib].profile.is_none() && old.state().roles.iter().all(|r| r.color2.is_none()));
    // Le propriétaire change le pseudo de Bob, avec un profil glissé à la suite : seul le pseudo passe.
    let forged = ServerProfile { bio: Some("écrit par un autre".into()), ..Default::default() };
    a.st.server_op_with(&sid, ServerOpKind::SetNickname { user: ib.clone(), nickname: Some("Rob".into()) }, extra::tail(&forged)).unwrap();
    pump(&mut [&mut a, &mut b]);
    let p = b.st.spaces[&sid].log.state().members[&ib].profile.clone().unwrap();
    assert_eq!(p.bio.as_deref(), Some("ici seulement"));
    // Une ancienne version change la couleur : le dégradé s'en va au lieu de mélanger.
    a.st.server_op(&sid, color("#00ff00")).unwrap();
    assert!(a.st.spaces[&sid].log.state().roles[0].color2.is_none());
    // Et tout revient après redémarrage.
    let b = b.reopen();
    assert!(b.st.spaces[&sid].log.state().members[&ib].profile.is_some());
}

/// Un ami resté en 1.0.4 n'entend pas mes sons perso : on me le dit, mais jamais à tort.
#[test]
fn i_am_told_who_cannot_hear_my_sounds() {
    let (mut a, mut b, mut c) = (pc("alice"), pc("bob"), pc("carol"));
    let (_, _, voice) = server(&mut a, &mut [&mut b, &mut c]);
    let id = add(&mut a, DROP);
    for x in [&mut a, &mut b, &mut c] {
        join(x, &voice);
    }
    pump(&mut [&mut a, &mut b, &mut c]);
    let (ib, ic) = (b.id(), c.id());
    for u in [&ib, &ic] {
        a.st.contacts.get_mut(u).unwrap().rec.version = "1.0.4".into();
    }
    let warned = |a: &mut Pc| {
        let mut v = Vec::new();
        while let Ok(e) = a.events.try_recv() {
            if let CoreEvent::Toast { text, .. } = e {
                v.push(text);
            }
        }
        v
    };
    warned(&mut a);
    a.st.play_sound(&format!("mine:{id}")).unwrap();
    // Carole se dit en 1.0.4 mais demande le son : elle vient de se mettre à jour.
    let h: [u8; 32] = hex::decode(&id).unwrap().try_into().unwrap();
    a.get(&ic, &AppPayload::AssetRequest(vec![h]));
    a.st.housekeeping();
    assert!(warned(&mut a).is_empty(), "trop tôt pour le savoir");
    for _ in 0..2 {
        a.st.voice.mine.as_mut().unwrap().played = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(20));
        a.st.housekeeping();
    }
    let w = warned(&mut a);
    assert!(w.len() == 1 && w[0].contains("BOB") | w[0].contains("bob") && !w[0].to_lowercase().contains("carol"), "{w:?}");
}
