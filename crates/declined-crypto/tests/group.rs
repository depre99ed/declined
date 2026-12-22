//! Groupes : clés d'émetteur, authentification par membre, époques.

use declined_crypto::group::{GROUP_TAG_LEN, MAX_GROUP_SKIP};
use declined_crypto::{CryptoError, GroupReceiver, GroupSender, IdentityKeyPair, SenderKeyDistribution};

const GROUP: [u8; 16] = [7u8; 16];

struct Member {
    id: IdentityKeyPair,
}

fn members(n: usize) -> Vec<Member> {
    (0..n).map(|_| Member { id: IdentityKeyPair::generate() }).collect()
}

/// L'émetteur `m[0]` distribue sa clé à tous les autres.
fn setup(m: &[Member], epoch: u64) -> (GroupSender, Vec<GroupReceiver>) {
    let mut sender = GroupSender::new(GROUP, epoch, &m[0].id);
    let receivers = m[1..]
        .iter()
        .map(|r| {
            let d = sender.distribution_for(&m[0].id, &r.id.public()).unwrap();
            GroupReceiver::from_distribution(&d, &m[0].id.public(), &r.id.fingerprint()).unwrap()
        })
        .collect();
    (sender, receivers)
}

#[test]
fn roundtrip_for_every_member() {
    let m = members(5);
    let (mut s, mut r) = setup(&m, 1);
    assert_eq!(s.recipients().len(), 4);
    for i in 0..10u32 {
        let msg = format!("message {i}");
        let ct = s.encrypt(msg.as_bytes(), b"salon").unwrap();
        // en-tête 37 + compteur 1 + 4 étiquettes + texte bourré (1024) + étiquette AEAD
        assert_eq!(ct.len(), 37 + 1 + 4 * GROUP_TAG_LEN + 1024 + 16);
        for rx in r.iter_mut() {
            assert_eq!(rx.decrypt(&ct, b"salon").unwrap(), msg.as_bytes());
        }
    }
    assert_eq!(r[0].epoch(), 1);
    assert_eq!(r[0].group_id(), &GROUP);
    assert_eq!(r[0].sender(), &m[0].id.fingerprint());
}

#[test]
fn out_of_order_replay_and_skip_limit() {
    let m = members(2);
    let (mut s, mut r) = setup(&m, 1);
    let rx = &mut r[0];
    let c: Vec<Vec<u8>> = (0..5u8).map(|i| s.encrypt(&[i], b"").unwrap()).collect();
    assert_eq!(rx.decrypt(&c[3], b"").unwrap(), [3]);
    assert_eq!(rx.decrypt(&c[0], b"").unwrap(), [0]);
    assert_eq!(rx.decrypt(&c[4], b"").unwrap(), [4]);
    assert_eq!(rx.decrypt(&c[1], b"").unwrap(), [1]);
    // rejeu : message normal, message arrivé en retard
    assert_eq!(rx.decrypt(&c[4], b""), Err(CryptoError::Replay));
    assert_eq!(rx.decrypt(&c[0], b""), Err(CryptoError::Replay));
    assert_eq!(rx.decrypt(&c[2], b"").unwrap(), [2]);
    assert_eq!(rx.decrypt(&c[2], b""), Err(CryptoError::Replay));

    // trop de messages sautés d'un coup
    let mut last = Vec::new();
    for _ in 0..(MAX_GROUP_SKIP + 2) {
        last = s.encrypt(b"x", b"").unwrap();
    }
    assert_eq!(rx.decrypt(&last, b""), Err(CryptoError::TooManySkipped));
}

#[test]
fn tampering_is_detected() {
    let m = members(3);
    let (mut s, mut r) = setup(&m, 1);
    let ct = s.encrypt(b"texte", b"ad").unwrap();
    for pos in 0..ct.len() {
        // l'étiquette de l'AUTRE destinataire ne me concerne pas : la modifier ne casse rien pour moi
        let mut bad = ct.clone();
        bad[pos] ^= 0x20;
        let other_tag = (38 + GROUP_TAG_LEN..38 + 2 * GROUP_TAG_LEN).contains(&pos);
        assert_eq!(r[0].clone().decrypt(&bad, b"ad").is_ok(), other_tag, "position {pos}");
    }
    assert!(r[0].clone().decrypt(&ct, b"autre ad").is_err());
    assert!(r[0].clone().decrypt(&ct[..ct.len() - 1], b"ad").is_err());
    assert_eq!(r[0].decrypt(&ct, b"ad").unwrap(), b"texte");
    assert_eq!(r[1].decrypt(&ct, b"ad").unwrap(), b"texte");
}

/// Un membre (qui connaît la chaîne de chiffrement d'Alice) ne peut pas
/// fabriquer un message « d'Alice » accepté par un autre membre.
#[test]
fn a_member_cannot_forge_another_members_message() {
    let m = members(3); // 0 = Alice, 1 = Bob, 2 = Mallory
    let mut alice = GroupSender::new(GROUP, 1, &m[0].id);
    let d_bob = alice.distribution_for(&m[0].id, &m[1].id.public()).unwrap();
    let d_mal = alice.distribution_for(&m[0].id, &m[2].id.public()).unwrap();
    let mut bob = GroupReceiver::from_distribution(&d_bob, &m[0].id.public(), &m[1].id.fingerprint()).unwrap();
    let mut mallory = GroupReceiver::from_distribution(&d_mal, &m[0].id.public(), &m[2].id.fingerprint()).unwrap();

    let real = alice.encrypt(b"vrai message", b"").unwrap();
    assert!(mallory.decrypt(&real, b"").is_ok());

    // Tentative 1 : Mallory prend l'état d'émission d'Alice tel qu'elle le
    // connaît (sa propre distribution) et s'en sert comme d'un émetteur. Elle
    // n'a pas la clé d'authentification de Bob : étiquette fausse => refus.
    let mut fake_sender = GroupSender::new(GROUP, 1, &m[2].id);
    let d = fake_sender.distribution_for(&m[2].id, &m[1].id.public()).unwrap();
    // … et Bob n'accepte pas une distribution de Mallory au nom d'Alice
    assert_eq!(
        GroupReceiver::from_distribution(&d, &m[0].id.public(), &m[1].id.fingerprint()).err(),
        Some(CryptoError::FingerprintMismatch)
    );

    // Tentative 2 : Mallory rejoue vers Bob la distribution qu'elle a reçue
    // d'Alice (signature d'Alice valide, mais Mallory en connaît la clé
    // d'authentification). Refus : elle n'est pas adressée à Bob.
    assert_eq!(
        GroupReceiver::from_distribution(&d_mal, &m[0].id.public(), &m[1].id.fingerprint()).err(),
        Some(CryptoError::FingerprintMismatch)
    );

    // Tentative 3 : Mallory modifie le texte chiffré d'un vrai message (elle
    // connaît la clé du message) et recopie l'étiquette de Bob : l'étiquette
    // ne correspond plus au contenu => refus.
    let next = alice.encrypt(b"message suivant", b"").unwrap();
    let mut forged = next.clone();
    let n = forged.len();
    forged[n - 20] ^= 1;
    assert_eq!(bob.clone().decrypt(&forged, b""), Err(CryptoError::Decrypt));
    // Tentative 4 : étiquettes remplacées par celle que Mallory sait calculer (la sienne, dupliquée)
    let mut forged = next.clone();
    let mal_tag: Vec<u8> = forged[38 + GROUP_TAG_LEN..38 + 2 * GROUP_TAG_LEN].to_vec();
    forged[38..38 + GROUP_TAG_LEN].copy_from_slice(&mal_tag);
    assert_eq!(bob.clone().decrypt(&forged, b""), Err(CryptoError::Decrypt));

    assert_eq!(bob.decrypt(&real, b"").unwrap(), b"vrai message");
    assert_eq!(bob.decrypt(&next, b"").unwrap(), b"message suivant");
}

#[test]
fn distribution_must_be_signed_by_the_claimed_sender() {
    let m = members(3);
    let mut alice = GroupSender::new(GROUP, 1, &m[0].id);
    let d = alice.distribution_for(&m[0].id, &m[1].id.public()).unwrap();
    // mauvaise identité d'émetteur
    assert!(GroupReceiver::from_distribution(&d, &m[2].id.public(), &m[1].id.fingerprint()).is_err());
    // Alice ne peut pas distribuer avec l'identité de quelqu'un d'autre
    assert_eq!(
        alice.distribution_for(&m[2].id, &m[1].id.public()).err(),
        Some(CryptoError::FingerprintMismatch)
    );
    // champs publics modifiés => signature invalide
    let mut bad = d.clone();
    bad.epoch = 2;
    assert_eq!(GroupReceiver::from_distribution(&bad, &m[0].id.public(), &m[1].id.fingerprint()).err(), Some(CryptoError::InvalidSignature));
    let mut bad = d.clone();
    bad.iteration = 5;
    assert!(GroupReceiver::from_distribution(&bad, &m[0].id.public(), &m[1].id.fingerprint()).is_err());
    let mut bad = d.clone();
    bad.recipient = m[2].id.fingerprint();
    assert!(GroupReceiver::from_distribution(&bad, &m[0].id.public(), &m[2].id.fingerprint()).is_err());
    // clé secrète modifiée (via la sérialisation) => signature invalide
    let mut bytes = postcard::to_allocvec(&d).unwrap();
    let pos = bytes.len() - 4691 - 40;
    bytes[pos] ^= 1;
    if let Ok(tampered) = postcard::from_bytes::<SenderKeyDistribution>(&bytes) {
        assert!(GroupReceiver::from_distribution(&tampered, &m[0].id.public(), &m[1].id.fingerprint()).is_err());
    }
    // la distribution intacte survit à la sérialisation
    let ok: SenderKeyDistribution = postcard::from_bytes(&postcard::to_allocvec(&d).unwrap()).unwrap();
    GroupReceiver::from_distribution(&ok, &m[0].id.public(), &m[1].id.fingerprint()).unwrap();
}

/// Rotation d'époque : le membre retiré garde l'ancienne clé mais ne lit plus rien.
#[test]
fn epoch_rotation_excludes_removed_member() {
    let m = members(4); // 0 émet ; 3 sera expulsé
    let (mut s1, mut r1) = setup(&m, 1);
    let ct = s1.encrypt(b"avant", b"").unwrap();
    for rx in r1.iter_mut() {
        rx.decrypt(&ct, b"").unwrap();
    }
    let mut removed = r1.pop().unwrap();

    // nouvelle époque, distribuée seulement aux membres restants
    let (mut s2, mut r2) = setup(&m[..3], 2);
    let ct2 = s2.encrypt(b"apres", b"").unwrap();
    for rx in r2.iter_mut() {
        assert_eq!(rx.decrypt(&ct2, b"").unwrap(), b"apres");
    }
    // l'expulsé : mauvaise époque, et même en ignorant l'en-tête il n'a ni la chaîne ni la clé d'authentification
    assert_eq!(removed.decrypt(&ct2, b""), Err(CryptoError::WrongEpoch));
    // les récepteurs de l'époque 2 refusent un message de l'époque 1 (pas de retour en arrière)
    let old = s1.encrypt(b"vieille epoque", b"").unwrap();
    assert_eq!(r2[0].decrypt(&old, b""), Err(CryptoError::WrongEpoch));
    // un message d'un autre groupe est refusé
    let mut other = GroupSender::new([8u8; 16], 2, &m[0].id);
    other.distribution_for(&m[0].id, &m[1].id.public()).unwrap();
    let foreign = other.encrypt(b"x", b"").unwrap();
    assert_eq!(r2[0].decrypt(&foreign, b""), Err(CryptoError::WrongEpoch));
}

/// Un membre qui arrive en cours d'époque ne lit pas les messages d'avant.
#[test]
fn late_joiner_cannot_read_the_past() {
    let m = members(3);
    let mut alice = GroupSender::new(GROUP, 1, &m[0].id);
    let d1 = alice.distribution_for(&m[0].id, &m[1].id.public()).unwrap();
    let mut bob = GroupReceiver::from_distribution(&d1, &m[0].id.public(), &m[1].id.fingerprint()).unwrap();
    let old = alice.encrypt(b"avant l'arrivee", b"").unwrap();
    bob.decrypt(&old, b"").unwrap();

    let d2 = alice.distribution_for(&m[0].id, &m[2].id.public()).unwrap();
    assert_eq!(d2.iteration, 1);
    let mut carol = GroupReceiver::from_distribution(&d2, &m[0].id.public(), &m[2].id.fingerprint()).unwrap();
    assert!(carol.decrypt(&old, b"").is_err());
    let new = alice.encrypt(b"bienvenue", b"").unwrap();
    assert_eq!(carol.decrypt(&new, b"").unwrap(), b"bienvenue");
    assert_eq!(bob.decrypt(&new, b"").unwrap(), b"bienvenue");
}

#[test]
fn state_survives_serialization() {
    let m = members(2);
    let (mut s, mut r) = setup(&m, 9);
    let c1 = s.encrypt(b"un", b"").unwrap();
    r[0].decrypt(&c1, b"").unwrap();
    let mut s2: GroupSender = postcard::from_bytes(&postcard::to_allocvec(&s).unwrap()).unwrap();
    let mut r2: GroupReceiver = postcard::from_bytes(&postcard::to_allocvec(&r[0]).unwrap()).unwrap();
    let c2 = s2.encrypt(b"deux", b"").unwrap();
    assert_eq!(r2.decrypt(&c2, b"").unwrap(), b"deux");
    assert_eq!(r2.decrypt(&c1, b""), Err(CryptoError::Replay));
}
