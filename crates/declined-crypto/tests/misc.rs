//! Fichiers, appels, coffre, secours, bail, effacement, publication, invitations, mots.

use declined_crypto::call::{FRAME_OVERHEAD, FrameCrypter};
use declined_crypto::file::{SEALED_CHUNK_SIZE, chunk_count, chunk_hash, file_root};
use declined_crypto::vault::VAULT_HEADER_LEN;
use declined_crypto::{
    CHUNK_SIZE, CallKey, CryptoError, DeviceKeyPair, FileDecryptor, FileEncryptor, FileKey, IdentityKeyPair, Invite,
    InviteTarget, KdfParams, LeaseGrant, LeaseKey, LeaseRevocation, Vault, VaultHeader, WipeOrder, WipeScope, backup,
    ct_eq, kdf, random_id, release, secretbox, verification_words,
};

const FAST: KdfParams = KdfParams::MINIMUM;

// ---------------------------------------------------------------- fichiers

fn sample(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 + i / 257) as u8).collect()
}

fn seal_file(enc: &FileEncryptor, data: &[u8]) -> Vec<Vec<u8>> {
    let n = chunk_count(data.len() as u64) as usize;
    (0..n)
        .map(|i| {
            let end = ((i + 1) * CHUNK_SIZE).min(data.len());
            enc.seal_chunk(i as u64, &data[i * CHUNK_SIZE..end], i == n - 1).unwrap()
        })
        .collect()
}

#[test]
fn file_roundtrip_any_order() {
    let key = FileKey::generate();
    let id = random_id();
    let data = sample(2 * CHUNK_SIZE + 12_345);
    let chunks = seal_file(&FileEncryptor::new(&key, id), &data);
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks[0].len(), SEALED_CHUNK_SIZE);

    let dec = FileDecryptor::new(&key, id);
    // reprise : on déchiffre dans le désordre, chaque bloc est autonome
    let mut out = vec![Vec::new(); 3];
    for i in [2usize, 0, 1] {
        out[i] = dec.open_chunk(i as u64, &chunks[i], i == 2).unwrap();
    }
    assert_eq!(out.concat(), data);

    // sceller deux fois le même bloc donne le même résultat (reprise d'envoi)
    let again = FileEncryptor::new(&key, id).seal_chunk(1, &data[CHUNK_SIZE..2 * CHUNK_SIZE], false).unwrap();
    assert_eq!(again, chunks[1]);
}

#[test]
fn file_edge_sizes() {
    let key = FileKey::generate();
    let id = random_id();
    let (enc, dec) = (FileEncryptor::new(&key, id), FileDecryptor::new(&key, id));
    // fichier vide : un seul bloc vide marqué « dernier »
    assert_eq!(chunk_count(0), 1);
    let c = enc.seal_chunk(0, b"", true).unwrap();
    assert_eq!(dec.open_chunk(0, &c, true).unwrap(), b"");
    // taille multiple exact du bloc : le dernier bloc est plein
    assert_eq!(chunk_count(CHUNK_SIZE as u64), 1);
    assert_eq!(chunk_count(CHUNK_SIZE as u64 + 1), 2);
    let full = sample(CHUNK_SIZE);
    let c = enc.seal_chunk(0, &full, true).unwrap();
    assert_eq!(dec.open_chunk(0, &c, true).unwrap(), full);
    // règles de découpage
    assert!(enc.seal_chunk(0, b"court", false).is_err());
    assert!(enc.seal_chunk(1, b"", true).is_err());
    assert!(enc.seal_chunk(0, &sample(CHUNK_SIZE + 1), true).is_err());
}

#[test]
fn file_reorder_truncation_and_tamper_detected() {
    let key = FileKey::generate();
    let id = random_id();
    let data = sample(2 * CHUNK_SIZE + 100);
    let chunks = seal_file(&FileEncryptor::new(&key, id), &data);
    let dec = FileDecryptor::new(&key, id);

    // bloc déplacé
    assert_eq!(dec.open_chunk(0, &chunks[1], false), Err(CryptoError::Decrypt));
    assert_eq!(dec.open_chunk(1, &chunks[0], false), Err(CryptoError::Decrypt));
    // troncature : faire passer le bloc 1 pour le dernier
    assert_eq!(dec.open_chunk(1, &chunks[1], true), Err(CryptoError::Decrypt));
    // rallonge : faire passer le dernier pour un bloc intermédiaire
    assert!(dec.open_chunk(2, &chunks[2], false).is_err());
    // bloc final raccourci
    let cut = &chunks[2][..chunks[2].len() - 1];
    assert!(dec.open_chunk(2, cut, true).is_err());
    // un bit modifié
    let mut bad = chunks[0].clone();
    bad[CHUNK_SIZE / 2] ^= 1;
    assert_eq!(dec.open_chunk(0, &bad, false), Err(CryptoError::Decrypt));
    // autre fichier (même clé, autre identifiant) ou autre clé
    assert!(FileDecryptor::new(&key, random_id()).open_chunk(0, &chunks[0], false).is_err());
    assert!(FileDecryptor::new(&FileKey::generate(), id).open_chunk(0, &chunks[0], false).is_err());

    // empreintes BLAKE3 des blocs chiffrés
    let hashes: Vec<[u8; 32]> = chunks.iter().map(|c| chunk_hash(c)).collect();
    let root = file_root(data.len() as u64, &hashes);
    assert_ne!(chunk_hash(&bad), hashes[0]);
    let mut swapped = hashes.clone();
    swapped.swap(0, 1);
    assert_ne!(file_root(data.len() as u64, &swapped), root);
    assert_ne!(file_root(data.len() as u64, &hashes[..2]), root);
    assert_ne!(file_root(data.len() as u64 - 1, &hashes), root);
    assert_eq!(file_root(data.len() as u64, &hashes), root);

    // la clé de fichier voyage dans un message : aller-retour
    assert_eq!(FileKey::from_bytes(key.expose()).unwrap(), key);
}

/// Vecteur officiel BLAKE3 (entrée vide).
#[test]
fn blake3_known_answer() {
    let h: String = chunk_hash(b"").iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(h, "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262");
}

// ---------------------------------------------------------------- appels

#[test]
fn call_frames_roundtrip() {
    let key = CallKey::generate(0);
    let mut alice = FrameCrypter::new(&key, 1);
    let mut bob = FrameCrypter::new(&key, 2);
    let mut carol = FrameCrypter::new(&key, 3);
    for i in 0..100u32 {
        let frame = vec![i as u8; 160];
        let ct = alice.encrypt_frame(&frame).unwrap();
        assert_eq!(ct.len(), frame.len() + FRAME_OVERHEAD);
        assert_eq!(bob.decrypt_frame(&ct).unwrap(), (1, frame.clone()));
        assert_eq!(carol.decrypt_frame(&ct).unwrap(), (1, frame));
    }
    let ct = bob.encrypt_frame(b"voix de bob").unwrap();
    assert_eq!(alice.decrypt_frame(&ct).unwrap(), (2, b"voix de bob".to_vec()));
    // je ne déchiffre pas mes propres trames (renvoi en miroir)
    assert!(bob.decrypt_frame(&ct).is_err());
}

#[test]
fn call_replay_window_and_tamper() {
    let key = CallKey::generate(0);
    let mut tx = FrameCrypter::new(&key, 1);
    let mut rx = FrameCrypter::new(&key, 2);
    let frames: Vec<Vec<u8>> = (0..3000u32).map(|i| tx.encrypt_frame(&i.to_le_bytes()).unwrap()).collect();

    // désordre dans la fenêtre : accepté une fois, rejeu refusé
    for i in [5usize, 3, 4, 0, 9, 7] {
        assert_eq!(rx.decrypt_frame(&frames[i]).unwrap().1, (i as u32).to_le_bytes());
    }
    for i in [5usize, 3, 0, 9] {
        assert_eq!(rx.decrypt_frame(&frames[i]), Err(CryptoError::Replay));
    }
    // grand saut en avant, puis une trame restée dans la fenêtre (1024), puis une trop vieille
    rx.decrypt_frame(&frames[2000]).unwrap();
    rx.decrypt_frame(&frames[1500]).unwrap();
    assert_eq!(rx.decrypt_frame(&frames[1500]), Err(CryptoError::Replay));
    assert_eq!(rx.decrypt_frame(&frames[2]), Err(CryptoError::Replay));
    assert_eq!(rx.decrypt_frame(&frames[2000 - 1024]), Err(CryptoError::Replay));
    rx.decrypt_frame(&frames[2000 - 1023]).unwrap();

    // modèle de référence : chaque trame est acceptée exactement une fois
    let mut rx2 = FrameCrypter::new(&key, 9);
    let mut seen = std::collections::HashSet::new();
    let mut high = 0usize;
    let mut seed = 99u32;
    for _ in 0..6000 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let jitter = (seed >> 16) as usize % 300;
        let i = (high + 150).saturating_sub(jitter).min(2999);
        let fresh = i + 1024 > high && !seen.contains(&i);
        assert_eq!(rx2.decrypt_frame(&frames[i]).is_ok(), fresh, "trame {i}, max {high}");
        if fresh {
            seen.insert(i);
            high = high.max(i);
        }
    }

    // falsification
    let mut rx3 = FrameCrypter::new(&key, 3);
    let good = &frames[10];
    for pos in 0..good.len() {
        let mut bad = good.clone();
        bad[pos] ^= 0x40;
        assert!(rx3.decrypt_frame(&bad).is_err(), "position {pos}");
    }
    assert!(rx3.decrypt_frame(&good[..FRAME_OVERHEAD - 1]).is_err());
    rx3.decrypt_frame(good).unwrap();
}

#[test]
fn call_rekey_on_join_and_leave() {
    let k0 = CallKey::generate(0);
    let mut alice0 = FrameCrypter::new(&k0, 1);
    let old = alice0.encrypt_frame(b"avant l'arrivee").unwrap();

    // arrivée : clé suivante à sens unique ; le nouveau ne lit pas l'ancienne génération
    let k1 = k0.advance();
    assert_eq!(k1.generation(), 1);
    assert_eq!(k1, k0.advance());
    let mut newcomer = FrameCrypter::new(&k1, 5);
    assert_eq!(newcomer.decrypt_frame(&old), Err(CryptoError::WrongEpoch));
    let mut alice1 = FrameCrypter::new(&k1, 1);
    let f = alice1.encrypt_frame(b"bienvenue").unwrap();
    assert_eq!(newcomer.decrypt_frame(&f).unwrap().1, b"bienvenue");

    // départ : clé aléatoire neuve ; celui qui part (il a k1) ne lit plus
    let k2 = CallKey::generate(2);
    let mut alice2 = FrameCrypter::new(&k2, 1);
    let f2 = alice2.encrypt_frame(b"entre nous").unwrap();
    assert!(newcomer.decrypt_frame(&f2).is_err());
    // même en forçant le même identifiant de clé, la clé de k1 ne déchiffre pas
    let k_guess = k1.advance();
    assert_eq!(k_guess.key_id(), k2.key_id());
    assert_eq!(FrameCrypter::new(&k_guess, 5).decrypt_frame(&f2), Err(CryptoError::Decrypt));

    // dérivation depuis un secret partagé : déterministe, liée à l'appel
    let call = random_id();
    assert_eq!(CallKey::derive(b"secret du salon", &call, 0), CallKey::derive(b"secret du salon", &call, 0));
    assert_ne!(CallKey::derive(b"secret du salon", &call, 0), CallKey::derive(b"secret du salon", &random_id(), 0));
    assert_ne!(CallKey::derive(b"secret du salon", &call, 0), CallKey::derive(b"autre", &call, 0));
}

#[test]
fn call_is_fast_enough() {
    let key = CallKey::generate(0);
    let mut tx = FrameCrypter::new(&key, 1);
    let mut rx = FrameCrypter::new(&key, 2);
    let frame = vec![0x55u8; 1200];
    let start = std::time::Instant::now();
    let n = 4000;
    for _ in 0..n {
        let ct = tx.encrypt_frame(&frame).unwrap();
        rx.decrypt_frame(&ct).unwrap();
    }
    let per_sec = n as f64 / start.elapsed().as_secs_f64();
    println!("trames chiffrées + déchiffrées par seconde (1200 octets) : {per_sec:.0}");
    assert!(per_sec > 2000.0, "trop lent : {per_sec:.0} trames/s");
}

// ---------------------------------------------------------------- coffre

#[test]
fn vault_seal_open_and_binding() {
    let (vault, header) = Vault::create_with_params("correct horse", FAST).unwrap();
    let sealed = vault.seal("messages", b"row-1", b"contenu");
    assert_eq!(sealed.len(), 24 + 7 + 16);
    assert_eq!(vault.open("messages", b"row-1", &sealed).unwrap(), b"contenu");
    // deux scellements du même contenu diffèrent (nonce aléatoire)
    assert_ne!(vault.seal("messages", b"row-1", b"contenu"), sealed);
    // liaison à la table et à la ligne
    assert_eq!(vault.open("contacts", b"row-1", &sealed), Err(CryptoError::Decrypt));
    assert_eq!(vault.open("messages", b"row-2", &sealed), Err(CryptoError::Decrypt));
    // pas de confusion entre (purpose, row) concaténés autrement
    let s = vault.seal("ab", b"c", b"x");
    assert!(vault.open("a", b"bc", &s).is_err());
    // un bit modifié, n'importe où
    for pos in 0..sealed.len() {
        let mut bad = sealed.clone();
        bad[pos] ^= 1;
        assert!(vault.open("messages", b"row-1", &bad).is_err());
    }
    assert!(vault.open("messages", b"row-1", &sealed[..10]).is_err());

    // déverrouillage
    let again = Vault::unlock(&header, "correct horse").unwrap();
    assert_eq!(again.open("messages", b"row-1", &sealed).unwrap(), b"contenu");
    assert_eq!(Vault::unlock(&header, "Correct horse").err(), Some(CryptoError::WrongPassword));
    assert_eq!(Vault::unlock(&header, "").err(), Some(CryptoError::WrongPassword));
    // index aveugle : stable, dépend de l'usage
    assert_eq!(vault.blind_index("contacts", b"abc"), again.blind_index("contacts", b"abc"));
    assert_ne!(vault.blind_index("contacts", b"abc"), vault.blind_index("serveurs", b"abc"));
    // un autre coffre ne lit rien
    let (other, _) = Vault::create_with_params("correct horse", FAST).unwrap();
    assert!(other.open("messages", b"row-1", &sealed).is_err());
}

#[test]
fn vault_header_and_password_change() {
    let (vault, header) = Vault::create_with_params("ancien", FAST).unwrap();
    let sealed = vault.seal("t", b"1", b"donnee");
    let bytes = header.to_bytes();
    assert_eq!(bytes.len(), VAULT_HEADER_LEN);
    assert_eq!(VaultHeader::from_bytes(&bytes).unwrap(), header);
    let via_serde: VaultHeader = postcard::from_bytes(&postcard::to_allocvec(&header).unwrap()).unwrap();
    assert_eq!(via_serde, header);

    // en-tête modifié (paramètres, sel, clé scellée) => refus
    for pos in [0usize, 8, 9, 13, 17, 21, 22, 60, 80, bytes.len() - 1] {
        let mut bad = bytes.clone();
        bad[pos] ^= 1;
        let res = VaultHeader::from_bytes(&bad).and_then(|h| Vault::unlock(&h, "ancien"));
        assert!(res.is_err(), "position {pos}");
    }
    // paramètres hors limites refusés (pas de dégradation ni de déni de service)
    let mut weak = header.clone();
    weak.params = KdfParams { m_kib: 64, t: 1, p: 1 };
    assert!(matches!(Vault::unlock(&weak, "ancien"), Err(CryptoError::InvalidParams(_))));
    assert!(Vault::create_with_params("x", KdfParams { m_kib: u32::MAX, t: 1, p: 1 }).is_err());

    // changement de mot de passe : seules les 48 octets de clé sont rechiffrés
    let new_header = vault.rewrap(&header, &header.stretch("nouveau").unwrap(), None).unwrap();
    assert!(Vault::unlock(&new_header, "ancien").is_err());
    let v2 = Vault::unlock(&new_header, "nouveau").unwrap();
    assert_eq!(v2.open("t", b"1", &sealed).unwrap(), b"donnee");
}

#[test]
fn usb_key_is_required_with_the_password() {
    use declined_crypto::Secret;
    let (vault, header) = Vault::create_with_params("mot de passe", FAST).unwrap();
    let (key, other) = (Secret::<32>::random(), Secret::<32>::random());
    let pw = header.stretch("mot de passe").unwrap();
    let h = vault.rewrap(&header, &pw, Some(&key)).unwrap();
    assert!(h.needs_key && VaultHeader::from_bytes(&h.to_bytes()).unwrap() == h);
    assert!(Vault::unlock_with(&h, &pw, None).is_err());
    assert!(Vault::unlock_with(&h, &pw, Some(&other)).is_err());
    assert!(Vault::unlock_with(&h, &h.stretch("faux").unwrap(), Some(&key)).is_err());
    assert!(Vault::unlock_with(&h, &pw, Some(&key)).is_ok());
    // Effacer le drapeau ne contourne rien.
    let mut b = h.to_bytes();
    b[21] = 0;
    assert!(Vault::unlock(&VaultHeader::from_bytes(&b).unwrap(), "mot de passe").is_err());
    // Et on peut la retirer.
    let h = vault.rewrap(&h, &pw, None).unwrap();
    assert!(Vault::unlock(&h, "mot de passe").is_ok());
}

/// Le mot de passe de contrainte rend le paquet d'effacement, jamais le coffre ; et rien ne montre
/// s'il existe.
#[test]
fn duress_password_never_opens_the_vault() {
    use declined_crypto::duress;
    let (_, header) = Vault::create_with_params("le vrai", FAST).unwrap();
    let (real, forced) = (header.stretch("le vrai").unwrap(), header.stretch("contrainte").unwrap());
    let (lock, to) = duress::create(Some(&forced));
    let file = [lock, duress::seal(&to, b"ordres").unwrap()].concat();
    assert_eq!(duress::open(&file, &forced).unwrap(), b"ordres");
    assert!(duress::open(&file, &real).is_err());
    assert!(Vault::unlock(&header, "contrainte").is_err());
    assert!(duress::same(&header, &real, None) && !duress::same(&header, &forced, None));

    let (lock, to) = duress::create(None);
    let unused = [lock, duress::seal(&to, &vec![7; 900_000]).unwrap()].concat();
    assert_eq!(unused.len(), file.len(), "la taille trahit le contenu");
    assert!(duress::open(&unused, &forced).is_err());
    for pos in [0, 100, 200, 2000, file.len() - 1] {
        let mut bad = file.clone();
        bad[pos] ^= 1;
        assert!(duress::open(&bad, &forced).is_err(), "position {pos}");
    }
    assert!(duress::open(&file[..50], &forced).is_err());
}

/// Paramètres réels (256 Mio, 3 passes, 4 voies) : lent en mode test, donc à
/// lancer exprès : `cargo test --release -- --ignored`.
#[test]
#[ignore = "Argon2id 256 Mio : lancer avec --release -- --ignored"]
fn vault_default_parameters() {
    let start = std::time::Instant::now();
    let (vault, header) = Vault::create("mot de passe").unwrap();
    println!("Argon2id par défaut : {:?}", start.elapsed());
    assert_eq!(header.params, KdfParams::DEFAULT);
    let s = vault.seal("t", b"r", b"d");
    assert_eq!(Vault::unlock(&header, "mot de passe").unwrap().open("t", b"r", &s).unwrap(), b"d");
    let file = backup::export(b"identite", "secours").unwrap();
    assert_eq!(backup::import(&file, "secours").unwrap(), b"identite");
}

#[test]
fn backup_roundtrip_and_tamper() {
    let data = sample(5000);
    let file = backup::export_with_params(&data, "secours", FAST).unwrap();
    assert_eq!(&file[..8], b"DECLBKP1");
    assert_eq!(file.len(), 8 + 1 + 12 + 32 + 24 + data.len() + 16);
    assert_eq!(backup::import(&file, "secours").unwrap(), data);
    assert_eq!(backup::import(&file, "autre"), Err(CryptoError::WrongPassword));
    for pos in [8usize, 9, 14, 18, 22, 40, 60, 100, file.len() - 1] {
        let mut bad = file.clone();
        bad[pos] ^= 1;
        assert!(backup::import(&bad, "secours").is_err(), "position {pos}");
    }
    let mut bad = file.clone();
    bad[0] = b'X';
    assert!(matches!(backup::import(&bad, "secours"), Err(CryptoError::Malformed(_))));
    assert!(backup::import(&file[..40], "secours").is_err());
    // deux exports du même contenu diffèrent (sel et nonce neufs)
    assert_ne!(backup::export_with_params(&data, "secours", FAST).unwrap(), file);
    // le mot de passe du coffre et celui du secours sont indépendants
    let (_, header) = Vault::create_with_params("secours", FAST).unwrap();
    assert!(VaultHeader::from_bytes(&file).is_err());
    assert!(backup::import(&header.to_bytes(), "secours").is_err());
}

// ---------------------------------------------------------------- bail / effacement

const DAY: u64 = 86_400;
const T0: u64 = 1_800_000_000;

#[test]
fn lease_seal_expiry_and_renewal() {
    let alice = IdentityKeyPair::generate();
    let bob = IdentityKeyPair::generate();
    let key = LeaseKey::generate();
    let grant = LeaseGrant::issue(&alice, &bob.fingerprint(), &key, T0, T0 + 30 * DAY).unwrap();
    grant.verify(&alice.public(), T0 + DAY).unwrap();

    // Bob range un message d'Alice sous le bail
    let sealed = grant.seal(b"msg-1", b"message d'Alice", T0 + DAY).unwrap();
    assert_eq!(grant.open(b"msg-1", &sealed, T0 + 29 * DAY).unwrap(), b"message d'Alice");
    assert!(grant.open(b"msg-2", &sealed, T0 + DAY).is_err());

    // échéance : plus rien ne s'ouvre, le bail ne se vérifie plus
    assert_eq!(grant.open(b"msg-1", &sealed, T0 + 30 * DAY), Err(CryptoError::LeaseExpired));
    assert_eq!(grant.seal(b"m", b"x", T0 + 31 * DAY), Err(CryptoError::LeaseExpired));
    assert_eq!(grant.verify(&alice.public(), T0 + 30 * DAY), Err(CryptoError::LeaseExpired));
    assert!(grant.is_expired(T0 + 30 * DAY) && !grant.is_expired(T0 + 30 * DAY - 1));

    // renouvellement : même identifiant, même clé, les anciens messages restent lisibles
    let renewed = grant.renew(&alice, T0 + 20 * DAY, T0 + 50 * DAY).unwrap();
    renewed.verify(&alice.public(), T0 + 40 * DAY).unwrap();
    assert_eq!(renewed.key.id, grant.key.id);
    assert_eq!(renewed.seq, 1);
    assert!(renewed.supersedes(&grant) && !grant.supersedes(&renewed));
    assert_eq!(renewed.open(b"msg-1", &sealed, T0 + 40 * DAY).unwrap(), b"message d'Alice");

    // une fois la clé détruite (bail oublié), une AUTRE clé ne rouvre rien
    let other = LeaseKey::generate();
    assert_eq!(other.open(b"msg-1", &sealed), Err(CryptoError::Decrypt));

    // seul l'émetteur renouvelle ; un bail forgé ou modifié est refusé
    assert!(grant.renew(&bob, T0, T0 + 99 * DAY).is_err());
    let mut longer = grant.clone();
    longer.expires_at = T0 + 999 * DAY;
    assert_eq!(longer.verify(&alice.public(), T0), Err(CryptoError::InvalidSignature));
    let mut swapped = grant.clone();
    swapped.key = other;
    assert!(swapped.verify(&alice.public(), T0).is_err());
    assert_eq!(grant.verify(&bob.public(), T0), Err(CryptoError::FingerprintMismatch));
    let forged = LeaseGrant::issue(&bob, &bob.fingerprint(), &key, T0, T0 + 999 * DAY).unwrap();
    assert!(forged.verify(&alice.public(), T0).is_err());
    assert!(!forged.supersedes(&grant));
    assert!(LeaseGrant::issue(&alice, &bob.fingerprint(), &key, T0, T0).is_err());

    // sérialisation
    let back: LeaseGrant = postcard::from_bytes(&postcard::to_allocvec(&grant).unwrap()).unwrap();
    assert_eq!(back, grant);
    back.verify(&alice.public(), T0).unwrap();
}

#[test]
fn lease_revocation() {
    let alice = IdentityKeyPair::generate();
    let bob = IdentityKeyPair::generate();
    let mallory = IdentityKeyPair::generate();
    let g1 = LeaseGrant::issue(&alice, &bob.fingerprint(), &LeaseKey::generate(), T0, T0 + DAY).unwrap();
    let g2 = LeaseGrant::issue(&alice, &bob.fingerprint(), &LeaseKey::generate(), T0, T0 + DAY).unwrap();
    let g_other = LeaseGrant::issue(&mallory, &bob.fingerprint(), &LeaseKey::generate(), T0, T0 + DAY).unwrap();

    let one = LeaseRevocation::issue(&alice, Some(g1.key.id), T0 + 10);
    one.verify(&alice.public()).unwrap();
    assert!(one.applies_to(&g1) && !one.applies_to(&g2) && !one.applies_to(&g_other));

    let all = LeaseRevocation::issue(&alice, None, T0 + 10);
    all.verify(&alice.public()).unwrap();
    assert!(all.applies_to(&g1) && all.applies_to(&g2) && !all.applies_to(&g_other));

    // Mallory ne peut pas révoquer les baux d'Alice
    let forged = LeaseRevocation::issue(&mallory, Some(g1.key.id), T0);
    assert!(forged.verify(&alice.public()).is_err());
    assert!(!forged.applies_to(&g1));
    // une révocation ciblée ne peut pas être élargie à « tout »
    let mut widened = one.clone();
    widened.lease_id = None;
    assert_eq!(widened.verify(&alice.public()), Err(CryptoError::InvalidSignature));
    let back: LeaseRevocation = postcard::from_bytes(&postcard::to_allocvec(&all).unwrap()).unwrap();
    back.verify(&alice.public()).unwrap();
}

#[test]
fn wipe_order_cannot_be_forged() {
    let alice = IdentityKeyPair::generate();
    let bob = IdentityKeyPair::generate();
    let carol = IdentityKeyPair::generate();
    let mallory = IdentityKeyPair::generate();

    let order = WipeOrder::issue(&alice, None, WipeScope::Everything, T0);
    order.verify(&alice.public(), &bob.fingerprint()).unwrap();
    order.verify(&alice.public(), &carol.fingerprint()).unwrap();

    // ordre forgé par un tiers au nom d'Alice
    let forged = WipeOrder::issue(&mallory, None, WipeScope::Everything, T0);
    assert_eq!(forged.verify(&alice.public(), &bob.fingerprint()), Err(CryptoError::FingerprintMismatch));
    let mut relabelled = forged.clone();
    relabelled.issuer = alice.fingerprint();
    assert_eq!(relabelled.verify(&alice.public(), &bob.fingerprint()), Err(CryptoError::InvalidSignature));

    // ordre ciblé : seul le destinataire l'applique
    let targeted = WipeOrder::issue(&alice, Some(bob.fingerprint()), WipeScope::Conversation([3; 16]), T0);
    targeted.verify(&alice.public(), &bob.fingerprint()).unwrap();
    assert!(targeted.verify(&alice.public(), &carol.fingerprint()).is_err());
    // on ne peut ni élargir la portée, ni repousser la date, ni changer le destinataire
    let mut wider = targeted.clone();
    wider.scope = WipeScope::Everything;
    assert!(wider.verify(&alice.public(), &bob.fingerprint()).is_err());
    let mut later = targeted.clone();
    later.issued_at += 1;
    assert!(later.verify(&alice.public(), &bob.fingerprint()).is_err());
    let mut redirected = targeted.clone();
    redirected.recipient = Some(carol.fingerprint());
    assert!(redirected.verify(&alice.public(), &carol.fingerprint()).is_err());
    let mut everyone = targeted.clone();
    everyone.recipient = None;
    assert!(everyone.verify(&alice.public(), &carol.fingerprint()).is_err());

    // une signature applicative d'Alice n'est pas un ordre d'effacement (contextes séparés) :
    // un ordre sérialisé puis relu reste valide, et deux ordres ont des identifiants distincts
    let back: WipeOrder = postcard::from_bytes(&postcard::to_allocvec(&order).unwrap()).unwrap();
    back.verify(&alice.public(), &bob.fingerprint()).unwrap();
    assert_ne!(WipeOrder::issue(&alice, None, WipeScope::Everything, T0).order_id, order.order_id);
}

// ---------------------------------------------------------------- publication

#[test]
fn release_signing() {
    let (sk, pk) = release::generate_keypair();
    let build = sample(100_000);
    let hash = release::hash_build(&build);
    let mut h = release::BuildHasher::new();
    h.update(&build[..40_000]);
    h.update(&build[40_000..]);
    assert_eq!(h.finalize(), hash);

    let sig = release::sign(&sk, &hash);
    release::verify(&pk, &hash, &sig).unwrap();

    let mut other = build.clone();
    other[500] ^= 1;
    assert!(release::verify(&pk, &release::hash_build(&other), &sig).is_err());
    let (_, pk2) = release::generate_keypair();
    assert!(release::verify(&pk2, &hash, &sig).is_err());

    // clés : aller-retour par fichiers
    let pk_again = release::ReleasePublicKey::from_bytes(&pk.to_bytes()).unwrap();
    assert_eq!(pk_again, pk);
    let sk_again = release::ReleaseSecretKey::from_secret_bytes(sk.to_secret_bytes().expose()).unwrap();
    release::verify(&pk, &hash, &release::sign(&sk_again, &hash)).unwrap();
    let sig_again = declined_crypto::HybridSignature::from_bytes(sig.as_bytes()).unwrap();
    release::verify(&pk, &hash, &sig_again).unwrap();

    // une identité d'utilisateur ne peut pas signer une version (contexte différent)
    let id = IdentityKeyPair::generate();
    let as_release = release::ReleasePublicKey::from_bytes(&id.public().to_bytes()).unwrap();
    assert!(release::verify(&as_release, &hash, &id.sign(&hash)).is_err());

    // tant qu'aucune clé officielle n'est embarquée, la vérification officielle échoue proprement
    if release::embedded_public_key().is_none() {
        assert_eq!(release::verify_official(&hash, &sig), Err(CryptoError::NoReleaseKey));
    }
}

// ---------------------------------------------------------------- invitations

#[test]
fn invite_encode_decode() {
    let alice = IdentityKeyPair::generate();
    let (dev, _) = DeviceKeyPair::generate(&alice, &[4u8; 32]);
    let invite = Invite::new(&alice.public(), *dev.node_id(),
        vec!["https://relais.exemple.duckdns.org".into()],
        T0 + 7 * DAY,
        1,
        InviteTarget::Friend,
    );
    let code = invite.encode();
    println!("code d'invitation ({} caractères) : {code}", code.len());
    assert!(code.starts_with("dcl1"));
    assert!(code.len() < 260);
    assert!(code.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
    assert_eq!(Invite::decode(&code).unwrap(), invite);

    // collé avec des majuscules, des espaces, des retours à la ligne, des tirets
    let messy: String = code
        .to_uppercase()
        .as_bytes()
        .chunks(5)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-\n ");
    assert_eq!(Invite::decode(&messy).unwrap(), invite);

    // toute faute de frappe est détectée
    let bytes = code.as_bytes();
    for pos in 5..bytes.len() {
        let mut bad = bytes.to_vec();
        bad[pos] = if bad[pos] == b'a' { b'b' } else { b'a' };
        assert!(Invite::decode(core::str::from_utf8(&bad).unwrap()).is_err(), "position {pos}");
    }
    assert!(Invite::decode(&code[..code.len() - 1]).is_err());
    assert!(Invite::decode("dcl1").is_err());
    assert!(Invite::decode("bonjour").is_err());
    assert!(Invite::decode(&format!("{code}a")).is_err());

    // serveur, sans relais, sans échéance
    let server = Invite::new(&alice.public(), *dev.node_id(), vec![], 0, 0, InviteTarget::Server([9; 16]));
    assert_eq!(Invite::decode(&server.encode()).unwrap(), server);
    assert!(!server.is_expired(u64::MAX));
    assert!(!invite.is_expired(T0) && invite.is_expired(T0 + 7 * DAY));
    assert_ne!(invite.id(), server.id());
    // trop de relais
    let too_many = Invite::new(&alice.public(), [0; 32], vec!["r".into(); 5], 0, 0, InviteTarget::Friend);
    assert!(too_many.try_encode().is_err());

    // le paquet de clés récupéré doit correspondre à l'empreinte ET à l'appareil du code
    invite.verify_bundle(&dev.prekey_bundle(&alice)).unwrap();
    let mallory = IdentityKeyPair::generate();
    let (mdev, _) = DeviceKeyPair::generate(&mallory, &[4u8; 32]);
    assert_eq!(invite.verify_bundle(&mdev.prekey_bundle(&mallory)), Err(CryptoError::FingerprintMismatch));
    let (dev2, _) = DeviceKeyPair::generate(&alice, &[5u8; 32]);
    assert_eq!(invite.verify_bundle(&dev2.prekey_bundle(&alice)), Err(CryptoError::FingerprintMismatch));
}

#[test]
fn invite_request_proof() {
    let alice = IdentityKeyPair::generate();
    let bob = IdentityKeyPair::generate();
    let mallory = IdentityKeyPair::generate();
    let invite = Invite::new(&alice.public(), [1; 32], vec![], 0, 1, InviteTarget::Friend);
    let decoded = Invite::decode(&invite.encode()).unwrap();

    let proof = decoded.request_proof(&bob.public());
    invite.verify_request(&bob.public(), &proof).unwrap();
    // la preuve de Bob ne sert pas à Mallory (liée à l'identité du demandeur)
    assert!(invite.verify_request(&mallory.public(), &proof).is_err());
    // sans le secret du code, pas de preuve
    let guess = Invite::new(&alice.public(), [1; 32], vec![], 0, 1, InviteTarget::Friend);
    assert!(invite.verify_request(&mallory.public(), &guess.request_proof(&mallory.public())).is_err());
    // un code dont on a changé les conditions (usages) ne donne pas la même preuve
    let mut altered = decoded.clone();
    altered.max_uses = 0;
    assert!(invite.verify_request(&bob.public(), &altered.request_proof(&bob.public())).is_err());
    assert!(invite.verify_request(&bob.public(), &proof[..31]).is_err());
}

// ---------------------------------------------------------------- mots de vérification

#[test]
fn verification_words_are_symmetric_and_stable() {
    let alice = IdentityKeyPair::generate();
    let bob = IdentityKeyPair::generate();
    let carol = IdentityKeyPair::generate();
    let (d_alice, d_bob, d_carol) = ([1u8; 32], [2u8; 32], [3u8; 32]);
    let ab = verification_words((&alice.public(), &d_alice), (&bob.public(), &d_bob));
    assert_eq!(ab.len(), 10);
    assert!(ab.len() * 11 >= 88);
    assert_eq!(verification_words((&bob.public(), &d_bob), (&alice.public(), &d_alice)), ab);
    assert_eq!(verification_words((&alice.public(), &d_alice), (&bob.public(), &d_bob)), ab);
    assert_ne!(verification_words((&alice.public(), &d_alice), (&carol.public(), &d_carol)), ab);
    assert_ne!(verification_words((&carol.public(), &d_carol), (&bob.public(), &d_bob)), ab);
    // Même identité sur un autre appareil : d'autres mots.
    assert_ne!(verification_words((&alice.public(), &d_alice), (&bob.public(), &[9u8; 32])), ab);
    assert!(ab.iter().all(|w| declined_crypto::wordlist::FRENCH.contains(w)));

    // stabilité dans le temps : identités fixes => mots fixes (détecte tout
    // changement involontaire de la dérivation, qui casserait la comparaison
    // entre deux versions de l'appli)
    let a = IdentityKeyPair::from_secret_bytes(&[1u8; 64]).unwrap();
    let b = IdentityKeyPair::from_secret_bytes(&[2u8; 64]).unwrap();
    let (d_a, d_b) = ([1u8; 32], [2u8; 32]);
    let w1 = verification_words((&a.public(), &d_a), (&b.public(), &d_b));
    let w2 = verification_words((&b.public(), &d_b), (&a.public(), &d_a));
    assert_eq!(w1, w2);
    println!("mots de référence : {}", w1.join(" "));
    assert_eq!(w1.join(" "), EXPECTED_WORDS);
}

// La liste BIP39 officielle est en Unicode décomposé (NFKD) : « é » = e + accent combinant.
const EXPECTED_WORDS: &str =
    "imposer luron hibou fe\u{301}odal analyse planer lundi phobie savant tissu";

// ---------------------------------------------------------------- utilitaires

#[test]
fn kdf_secretbox_and_helpers() {
    assert_ne!(random_id(), random_id());
    assert!(ct_eq(b"abc", b"abc") && !ct_eq(b"abc", b"abd") && !ct_eq(b"abc", b"ab"));

    // dérivation : déterministe, séparée par étiquette
    let token = [7u8; 32];
    assert_eq!(kdf::derive("mailbox", &token), kdf::derive("mailbox", &token));
    assert_ne!(kdf::derive("mailbox", &token), kdf::derive("autre", &token));
    assert_ne!(kdf::derive("mailbox", &token), kdf::derive("mailbox", &[8u8; 32]));
    // MAC : dépend de la clé, de l'étiquette et du message ; pas de confusion derive/mac
    let m = kdf::mac(&token, "file-access", b"blob-1");
    assert_eq!(m, kdf::mac(&token, "file-access", b"blob-1"));
    assert_ne!(m, kdf::mac(&token, "file-access", b"blob-2"));
    assert_ne!(m, kdf::mac(&token, "invite", b"blob-1"));
    assert_ne!(m, kdf::mac(&[8u8; 32], "file-access", b"blob-1"));
    assert_ne!(kdf::mac(&token, "x", b""), kdf::derive("x", &token));

    // boîte scellée
    let key = kdf::derive("mailbox", &token);
    let boxed = secretbox::seal(&key, "envelope", b"ad", b"contenu");
    assert_eq!(boxed.len(), 7 + secretbox::OVERHEAD);
    assert_eq!(secretbox::open(&key, "envelope", b"ad", &boxed).unwrap(), b"contenu");
    assert_ne!(secretbox::seal(&key, "envelope", b"ad", b"contenu"), boxed);
    assert_eq!(secretbox::open(&key, "autre", b"ad", &boxed), Err(CryptoError::Decrypt));
    assert_eq!(secretbox::open(&key, "envelope", b"da", &boxed), Err(CryptoError::Decrypt));
    assert_eq!(secretbox::open(&[0u8; 32], "envelope", b"ad", &boxed), Err(CryptoError::Decrypt));
    for pos in 0..boxed.len() {
        let mut bad = boxed.clone();
        bad[pos] ^= 0x80;
        assert!(secretbox::open(&key, "envelope", b"ad", &bad).is_err());
    }
    assert!(secretbox::open(&key, "envelope", b"ad", &boxed[..39]).is_err());
}
