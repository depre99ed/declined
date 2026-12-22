//! Sessions entre deux appareils : établissement, ratchet, désordre, rejeu, falsification.

use declined_crypto::session::{HANDSHAKE_OVERHEAD, MAX_SKIP};
use declined_crypto::{CryptoError, DeviceKeyPair, IdentityKeyPair, PrekeyBundle, Session};

struct User {
    id: IdentityKeyPair,
    dev: DeviceKeyPair,
}

fn user(n: u8) -> User {
    let id = IdentityKeyPair::generate();
    let (dev, _) = DeviceKeyPair::generate(&id, &[n; 32]);
    User { id, dev }
}

fn bundle(u: &User) -> PrekeyBundle {
    u.dev.prekey_bundle(&u.id)
}

/// Alice ouvre une session, Bob répond : renvoie les deux sessions synchronisées.
fn pair() -> (User, User, Session, Session) {
    let (a, b) = (user(1), user(2));
    let mut sa = Session::initiate(&a.id, &a.dev, &bundle(&b)).unwrap();
    let first = sa.encrypt(b"salut", b"").unwrap();
    let (sb, pt) = Session::respond(&b.id, &b.dev, &first).unwrap();
    assert_eq!(pt, b"salut");
    (a, b, sa, sb)
}

#[test]
fn handshake_roundtrip_and_peer_identity() {
    let (a, b) = (user(1), user(2));
    let mut sa = Session::initiate(&a.id, &a.dev, &bundle(&b)).unwrap();
    let first = sa.encrypt(b"premier message", b"ad").unwrap();
    assert!(Session::is_handshake_message(&first));
    // taille : poignée de main + en-tête (12) + texte bourré à 1 Kio + étiquette (16)
    assert_eq!(first.len(), HANDSHAKE_OVERHEAD + 12 + 1024 + 16);
    assert_eq!(HANDSHAKE_OVERHEAD, 18_561);

    let (mut sb, pt) = Session::respond_with_ad(&b.id, &b.dev, &first, b"ad").unwrap();
    assert_eq!(pt, b"premier message");
    assert_eq!(sb.peer_identity(), &a.id.public());
    assert_eq!(sb.peer_device().node_id, *a.dev.node_id());
    assert_eq!(sa.peer_identity(), &b.id.public());
    assert_eq!(sa.peer_device().node_id, *b.dev.node_id());
    assert_eq!(sa.handshake_id(), sb.handshake_id());
    assert_eq!(Session::handshake_id_of(&first).unwrap(), sb.handshake_id());
    assert!(sa.is_initiator() && !sb.is_initiator());

    // réponse de Bob, puis conversation dans les deux sens
    let r = sb.encrypt(b"bien recu", b"").unwrap();
    assert!(!Session::is_handshake_message(&r));
    assert_eq!(sa.decrypt(&r, b"").unwrap(), b"bien recu");
    for i in 0..20u32 {
        let m = format!("message {i}");
        let (tx, rx) = if i % 3 == 0 { (&mut sb, &mut sa) } else { (&mut sa, &mut sb) };
        let ct = tx.encrypt(m.as_bytes(), b"x").unwrap();
        assert!(!Session::is_handshake_message(&ct));
        assert_eq!(rx.decrypt(&ct, b"x").unwrap(), m.as_bytes());
    }
}

#[test]
fn empty_and_large_messages() {
    let (_, _, mut sa, mut sb) = pair();
    let c = sa.encrypt(b"", b"").unwrap();
    assert_eq!(sb.decrypt(&c, b"").unwrap(), b"");
    let big = vec![0xA5u8; 300_000];
    let c = sb.encrypt(&big, b"").unwrap();
    assert_eq!(sa.decrypt(&c, b"").unwrap(), big);
    // un texte qui finit par 0x80 / 0x00 survit au bourrage
    for tail in [&[0x80u8][..], &[0x00], &[0x80, 0x00, 0x00], &[1, 0x80]] {
        let c = sa.encrypt(tail, b"").unwrap();
        assert_eq!(sb.decrypt(&c, b"").unwrap(), tail);
    }
}

#[test]
fn length_is_hidden_by_padding() {
    let (_, _, mut sa, mut sb) = pair();
    let first = sa.encrypt(b"", b"").unwrap();
    sb.decrypt(&first, b"").unwrap();
    // Session établie dans les deux sens : la poignée de main n'est plus jointe.
    let back = sb.encrypt(b"", b"").unwrap();
    sa.decrypt(&back, b"").unwrap();
    let l1 = sa.encrypt(b"a", b"").unwrap().len();
    let l2 = sa.encrypt(&[b'a'; 1000], b"").unwrap().len();
    let l3 = sa.encrypt(&[b'a'; 1024], b"").unwrap().len();
    assert_eq!(l1, l2);
    assert_eq!(l3, l1 + 3 * 1024);
    // Un faux message doit avoir exactement cette taille.
    assert_eq!(l1, declined_crypto::session::SHORT_MESSAGE_LEN);
}

#[test]
fn several_first_messages_before_any_reply_in_any_order() {
    let (a, b) = (user(1), user(2));
    let mut sa = Session::initiate(&a.id, &a.dev, &bundle(&b)).unwrap();
    let m: Vec<Vec<u8>> = (0..4).map(|i| sa.encrypt(&[i as u8; 3], b"").unwrap()).collect();
    assert!(m.iter().all(|x| Session::is_handshake_message(x)));
    // Bob reçoit d'abord le TROISIÈME
    let (mut sb, pt) = Session::respond(&b.id, &b.dev, &m[2]).unwrap();
    assert_eq!(pt, [2u8; 3]);
    assert_eq!(sb.skipped_len(), 2);
    assert_eq!(sb.decrypt(&m[0], b"").unwrap(), [0u8; 3]);
    assert_eq!(sb.decrypt(&m[3], b"").unwrap(), [3u8; 3]);
    assert_eq!(sb.decrypt(&m[1], b"").unwrap(), [1u8; 3]);
    assert_eq!(sb.skipped_len(), 0);
    // après la réponse de Bob, Alice n'envoie plus la poignée de main
    let r = sb.encrypt(b"ok", b"").unwrap();
    sa.decrypt(&r, b"").unwrap();
    assert!(!Session::is_handshake_message(&sa.encrypt(b"suite", b"").unwrap()));
}

#[test]
fn out_of_order_across_ratchet_steps() {
    let (_, _, mut sa, mut sb) = pair();
    let a1 = sa.encrypt(b"a1", b"").unwrap();
    let a2 = sa.encrypt(b"a2", b"").unwrap();
    let a3 = sa.encrypt(b"a3", b"").unwrap();
    assert_eq!(sb.decrypt(&a2, b"").unwrap(), b"a2");
    let b1 = sb.encrypt(b"b1", b"").unwrap();
    let b2 = sb.encrypt(b"b2", b"").unwrap();
    assert_eq!(sa.decrypt(&b2, b"").unwrap(), b"b2");
    // Alice passe à une nouvelle époque alors que a1, a3 et b1 sont encore en route
    let a4 = sa.encrypt(b"a4", b"").unwrap();
    assert_eq!(sb.decrypt(&a4, b"").unwrap(), b"a4");
    assert_eq!(sb.decrypt(&a3, b"").unwrap(), b"a3");
    assert_eq!(sb.decrypt(&a1, b"").unwrap(), b"a1");
    assert_eq!(sa.decrypt(&b1, b"").unwrap(), b"b1");
    assert_eq!(sa.skipped_len() + sb.skipped_len(), 0);
}

#[test]
fn replay_is_rejected() {
    let (a, b) = (user(1), user(2));
    let mut sa = Session::initiate(&a.id, &a.dev, &bundle(&b)).unwrap();
    let first = sa.encrypt(b"un", b"").unwrap();
    let (mut sb, _) = Session::respond(&b.id, &b.dev, &first).unwrap();
    // rejeu du premier message dans la session existante
    assert_eq!(sb.decrypt(&first, b""), Err(CryptoError::Replay));

    let m = sa.encrypt(b"deux", b"").unwrap();
    assert_eq!(sb.decrypt(&m, b"").unwrap(), b"deux");
    assert_eq!(sb.decrypt(&m, b""), Err(CryptoError::Replay));

    // message arrivé en retard : accepté une fois, pas deux
    let late = sa.encrypt(b"trois", b"").unwrap();
    let next = sa.encrypt(b"quatre", b"").unwrap();
    sb.decrypt(&next, b"").unwrap();
    sb.decrypt(&late, b"").unwrap();
    assert_eq!(sb.decrypt(&late, b""), Err(CryptoError::Replay));

    // rejeu d'un message d'une époque passée
    let r = sb.encrypt(b"r", b"").unwrap();
    sa.decrypt(&r, b"").unwrap();
    let m2 = sa.encrypt(b"cinq", b"").unwrap();
    sb.decrypt(&m2, b"").unwrap();
    assert_eq!(sb.decrypt(&m, b""), Err(CryptoError::Replay));
    assert_eq!(sa.decrypt(&r, b""), Err(CryptoError::Replay));

    // Le rejeu d'un premier message vers `respond` recrée une session : c'est
    // à l'appelant de le repérer grâce à l'identifiant de poignée de main.
    assert_eq!(Session::handshake_id_of(&first).unwrap(), sb.handshake_id());
}

#[test]
fn any_bit_flip_is_detected_and_state_is_untouched() {
    let (a, b) = (user(1), user(2));
    let mut sa = Session::initiate(&a.id, &a.dev, &bundle(&b)).unwrap();
    let first = sa.encrypt(b"premier", b"").unwrap();
    // premier message : en-tête, pré-clé, deux chiffrés KEM, boîte, ratchet, texte
    let n = first.len();
    for pos in [0, 1, 3, 10, 40, 1700, 3300, 3210, 5000, 12000, n - 90, n - 70, n - 20, n - 1] {
        let mut bad = first.clone();
        bad[pos] ^= 0x10;
        assert!(Session::respond(&b.id, &b.dev, &bad).is_err(), "position {pos}");
    }
    let (mut sb, _) = Session::respond(&b.id, &b.dev, &first).unwrap();

    // message avec pas de ratchet (Bob -> Alice)
    let reply = sb.encrypt(b"reponse", b"").unwrap();
    let n = reply.len();
    for pos in [0, 1, 2, 6, 10, 14, 50, 1000, 1700, 2500, 3213, n - 17, n - 1] {
        let mut bad = reply.clone();
        bad[pos] ^= 0x01;
        assert!(sa.decrypt(&bad, b"").is_err(), "position {pos}");
    }
    // tronqué / rallongé
    assert!(sa.decrypt(&reply[..n - 1], b"").is_err());
    assert!(sa.decrypt(&[reply.clone(), vec![0]].concat(), b"").is_err());
    assert!(sa.decrypt(&[], b"").is_err());
    // mauvaises données associées
    assert_eq!(sa.decrypt(&reply, b"autre"), Err(CryptoError::Decrypt));
    // après toutes ces tentatives, le vrai message passe encore : état intact
    assert_eq!(sa.decrypt(&reply, b"").unwrap(), b"reponse");
}

#[test]
fn wrong_recipient_and_unknown_prekey() {
    let (a, b, c) = (user(1), user(2), user(3));
    let mut sa = Session::initiate(&a.id, &a.dev, &bundle(&b)).unwrap();
    let first = sa.encrypt(b"pour bob", b"").unwrap();
    // Carole ne peut rien en faire
    assert!(Session::respond(&c.id, &c.dev, &first).is_err());
    // la bonne clé d'appareil mais une autre identité : la transcription diffère
    assert!(Session::respond(&c.id, &b.dev, &first).is_err());

    // pré-clé trop ancienne : effacée après 3 rotations
    let mut b2 = user(4);
    let old = bundle(&b2);
    let mut s = Session::initiate(&a.id, &a.dev, &old).unwrap();
    let m = s.encrypt(b"x", b"").unwrap();
    b2.dev.rotate_prekey();
    b2.dev.rotate_prekey();
    assert!(Session::respond(&b2.id, &b2.dev, &m).is_ok(), "encore dans la fenêtre");
    b2.dev.rotate_prekey();
    assert!(matches!(Session::respond(&b2.id, &b2.dev, &m), Err(CryptoError::State(_))));
}

#[test]
fn forged_bundle_is_refused_by_initiator() {
    let (a, b, m) = (user(1), user(2), user(3));
    // Mallory remplace la pré-clé de Bob par la sienne
    let mut evil = bundle(&b);
    evil.prekey = bundle(&m).prekey;
    assert_eq!(Session::initiate(&a.id, &a.dev, &evil).err(), Some(CryptoError::InvalidSignature));
    // Mallory présente son appareil sous l'identité de Bob
    let mut evil = bundle(&b);
    evil.cert = bundle(&m).cert;
    assert!(Session::initiate(&a.id, &a.dev, &evil).is_err());
    // Alice ne peut pas ouvrir de session avec un appareil qui n'est pas certifié par SON identité
    assert!(Session::initiate(&a.id, &m.dev, &bundle(&b)).is_err());
}

#[test]
fn too_many_skipped_messages() {
    let (_, _, mut sa, mut sb) = pair();
    let mut msgs = Vec::new();
    for i in 0..(MAX_SKIP + 2) {
        msgs.push(sa.encrypt(&i.to_le_bytes(), b"").unwrap());
    }
    // saut de MAX_SKIP + 1 : refusé, état intact
    assert_eq!(sb.decrypt(&msgs[MAX_SKIP as usize + 1], b""), Err(CryptoError::TooManySkipped));
    assert_eq!(sb.skipped_len(), 0);
    // saut de MAX_SKIP exactement : accepté
    sb.decrypt(&msgs[MAX_SKIP as usize], b"").unwrap();
    assert_eq!(sb.skipped_len(), MAX_SKIP as usize);
    sb.decrypt(&msgs[7], b"").unwrap();
    assert_eq!(sb.skipped_len(), MAX_SKIP as usize - 1);
    // la réserve reste bornée quoi qu'il arrive
    sb.decrypt(&msgs[MAX_SKIP as usize + 1], b"").unwrap();
    for _ in 0..50 {
        sa.encrypt(b"perdu", b"").unwrap();
    }
    let m = sa.encrypt(b"fin", b"").unwrap();
    sb.decrypt(&m, b"").unwrap();
    assert!(sb.skipped_len() <= MAX_SKIP as usize);
}

#[test]
fn session_survives_serialization() {
    let (_, _, mut sa, mut sb) = pair();
    let m1 = sb.encrypt(b"un", b"").unwrap();
    sa.decrypt(&m1, b"").unwrap();
    let pending = sa.encrypt(b"en route", b"").unwrap();

    let sa_bytes = postcard::to_allocvec(&sa).unwrap();
    let sb_bytes = postcard::to_allocvec(&sb).unwrap();
    let mut sa2: Session = postcard::from_bytes(&sa_bytes).unwrap();
    let mut sb2: Session = postcard::from_bytes(&sb_bytes).unwrap();
    assert_eq!(sb2.decrypt(&pending, b"").unwrap(), b"en route");
    let r = sb2.encrypt(b"retour", b"").unwrap();
    assert_eq!(sa2.decrypt(&r, b"").unwrap(), b"retour");
    assert_eq!(sa2.peer_identity(), sa.peer_identity());
}

/// Réparation après compromission : un voleur qui copie TOUT l'état de Bob
/// perd l'accès dès que Bob et Alice ont échangé un aller-retour (nouvelles
/// clés KEM hybrides que le voleur n'a pas).
#[test]
fn post_compromise_security() {
    let (_, _, mut sa, mut sb) = pair();
    let mut thief = sb.clone();
    // tant que rien de neuf n'est mélangé, le voleur lit
    let m = sa.encrypt(b"encore lisible", b"").unwrap();
    assert!(thief.clone().decrypt(&m, b"").is_ok());
    sb.decrypt(&m, b"").unwrap();
    // Bob envoie (nouvelle clé de ratchet, inconnue du voleur), Alice répond
    let r = sb.encrypt(b"nouvelle cle", b"").unwrap();
    sa.decrypt(&r, b"").unwrap();
    let m2 = sa.encrypt(b"secret retrouve", b"").unwrap();
    thief.decrypt(&m, b"").unwrap();
    assert!(thief.decrypt(&m2, b"").is_err());
    assert_eq!(sb.decrypt(&m2, b"").unwrap(), b"secret retrouve");
}

/// Confidentialité persistante : l'état d'aujourd'hui ne rouvre pas les
/// messages d'hier (clés de messages effacées, clés KEM remplacées).
#[test]
fn forward_secrecy() {
    let (_, _, mut sa, mut sb) = pair();
    let old = sa.encrypt(b"hier", b"").unwrap();
    sb.decrypt(&old, b"").unwrap();
    for _ in 0..3 {
        let r = sb.encrypt(b"r", b"").unwrap();
        sa.decrypt(&r, b"").unwrap();
        let m = sa.encrypt(b"m", b"").unwrap();
        sb.decrypt(&m, b"").unwrap();
    }
    let mut stolen_b = sb.clone();
    let mut stolen_a = sa.clone();
    assert!(stolen_b.decrypt(&old, b"").is_err());
    assert!(stolen_a.decrypt(&old, b"").is_err());
}

#[test]
fn sessions_are_independent() {
    let (a, b) = (user(1), user(2));
    let mut s1 = Session::initiate(&a.id, &a.dev, &bundle(&b)).unwrap();
    let mut s2 = Session::initiate(&a.id, &a.dev, &bundle(&b)).unwrap();
    let f1 = s1.encrypt(b"un", b"").unwrap();
    let f2 = s2.encrypt(b"deux", b"").unwrap();
    assert_ne!(Session::handshake_id_of(&f1).unwrap(), Session::handshake_id_of(&f2).unwrap());
    let (mut r1, _) = Session::respond(&b.id, &b.dev, &f1).unwrap();
    // un message de la session 2 n'entre pas dans la session 1
    assert!(matches!(r1.decrypt(&f2, b""), Err(CryptoError::State(_))));
    let m2 = s2.encrypt(b"x", b"").unwrap();
    assert!(r1.decrypt(&m2, b"").is_err());
    // l'initiateur refuse un message de poignée de main
    assert!(s1.decrypt(&f2, b"").is_err());
}

#[test]
fn long_conversation_with_random_delivery() {
    let (_, _, mut sa, mut sb) = pair();
    let mut seed = 0x1234_5678_u32;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let mut to_b: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut to_a: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut delivered = 0;
    for i in 0..400u32 {
        let pt = i.to_le_bytes().to_vec();
        match rnd() % 4 {
            0 => to_b.push((sa.encrypt(&pt, b"").unwrap(), pt)),
            1 => to_a.push((sb.encrypt(&pt, b"").unwrap(), pt)),
            2 if !to_b.is_empty() => {
                let (ct, pt) = to_b.swap_remove(rnd() as usize % to_b.len());
                assert_eq!(sb.decrypt(&ct, b"").unwrap(), pt);
                delivered += 1;
            }
            3 if !to_a.is_empty() => {
                let (ct, pt) = to_a.swap_remove(rnd() as usize % to_a.len());
                assert_eq!(sa.decrypt(&ct, b"").unwrap(), pt);
                delivered += 1;
            }
            _ => {}
        }
    }
    for (ct, pt) in to_b {
        assert_eq!(sb.decrypt(&ct, b"").unwrap(), pt);
    }
    for (ct, pt) in to_a {
        assert_eq!(sa.decrypt(&ct, b"").unwrap(), pt);
    }
    assert!(delivered > 50);
    assert_eq!(sa.skipped_len() + sb.skipped_len(), 0);
}
