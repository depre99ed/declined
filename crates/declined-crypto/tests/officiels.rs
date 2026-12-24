//! Cas pièges publics du projet Wycheproof (C2SP), sur les briques exactes que l'appli utilise.
//!
//! Les fichiers ne sont pas dans le dépôt. Pour rejouer :
//! `git clone --depth 1 https://github.com/C2SP/wycheproof`, puis
//! `DECLINED_WYCHEPROOF=…/wycheproof/testvectors_v1 cargo test --release -p declined-crypto --test officiels -- --ignored --nocapture`

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, XChaCha20Poly1305};
use ml_dsa::{MlDsa87, SignatureEncoding};
use serde_json::Value;

fn hx(v: &Value) -> Vec<u8> {
    hex::decode(v.as_str().unwrap_or_default()).unwrap()
}

/// Passe chaque cas ; `check` rend `None` pour un cas que notre usage ne connaît pas (autre taille de clé…).
fn run(file: &str, check: impl Fn(&Value, &Value) -> Option<bool>) {
    let dir = std::env::var("DECLINED_WYCHEPROOF").expect("DECLINED_WYCHEPROOF : dossier testvectors_v1");
    let d: Value = serde_json::from_slice(&std::fs::read(format!("{dir}/{file}.json")).unwrap()).unwrap();
    let (mut ok, mut skipped, mut bad) = (0, 0, Vec::new());
    for g in d["testGroups"].as_array().unwrap() {
        for t in g["tests"].as_array().unwrap() {
            match check(g, t) {
                None => skipped += 1,
                Some(true) => ok += 1,
                Some(false) => bad.push(format!("{} {} ({})", t["tcId"], t["comment"], t["result"])),
            }
        }
    }
    eprintln!("{file} : {ok} justes, {} faux, {skipped} sans objet", bad.len());
    assert!(bad.is_empty() && ok > 50, "{bad:#?}");
}

fn aead<C: KeyInit + Aead>(nonce: usize) -> impl Fn(&Value, &Value) -> Option<bool> {
    move |_, t| {
        let (key, iv) = (hx(&t["key"]), hx(&t["iv"]));
        if key.len() != 32 || iv.len() != nonce || hx(&t["tag"]).len() != 16 {
            return None;
        }
        let c = C::new_from_slice(&key).unwrap();
        let n = iv.as_slice().try_into().unwrap();
        let (aad, msg, ct) = (hx(&t["aad"]), hx(&t["msg"]), [hx(&t["ct"]), hx(&t["tag"])].concat());
        let open = c.decrypt(n, Payload { msg: &ct, aad: &aad });
        Some(if t["result"] == "valid" { open.is_ok_and(|p| p == msg) && c.encrypt(n, Payload { msg: &msg, aad: &aad }).unwrap() == ct } else { open.is_err() })
    }
}

#[test]
#[ignore = "fichiers à télécharger"]
fn frames_chacha20_poly1305() {
    run("chacha20_poly1305_test", aead::<ChaCha20Poly1305>(12));
}

#[test]
#[ignore = "fichiers à télécharger"]
fn messages_and_disk_xchacha20_poly1305() {
    run("xchacha20_poly1305_test", aead::<XChaCha20Poly1305>(24));
}

#[test]
#[ignore = "fichiers à télécharger"]
fn key_exchange_x25519() {
    run("x25519_test", |_, t| {
        let (sk, pk): ([u8; 32], [u8; 32]) = (hx(&t["private"]).try_into().ok()?, hx(&t["public"]).try_into().ok()?);
        let s = x25519_dalek::StaticSecret::from(sk).diffie_hellman(&x25519_dalek::PublicKey::from(pk));
        let zero = hx(&t["shared"]).iter().all(|b| *b == 0);
        // Un secret nul (clé publique piégée) est refusé par l'appli, comme dans `kem.rs`.
        Some(s.as_bytes()[..] == hx(&t["shared"])[..] && s.was_contributory() != zero)
    });
}

#[test]
#[ignore = "fichiers à télécharger"]
fn signatures_ed25519() {
    run("ed25519_test", |g, t| {
        let pk: [u8; 32] = hx(&g["publicKey"]["pk"]).try_into().ok()?;
        let good = ed25519_dalek::VerifyingKey::from_bytes(&pk).is_ok_and(|k| ed25519_dalek::Signature::from_slice(&hx(&t["sig"])).is_ok_and(|s| k.verify_strict(&hx(&t["msg"]), &s).is_ok()));
        // « acceptable » : clé publique fabriquée exprès par son propriétaire, le standard permet les deux réponses.
        (t["result"] != "acceptable").then(|| good == (t["result"] == "valid"))
    });
}

#[test]
#[ignore = "fichiers à télécharger"]
fn key_derivation_hkdf_sha512() {
    run("hkdf_sha512_test", |_, t| {
        let mut out = vec![0; t["size"].as_u64()? as usize];
        let r = hkdf::Hkdf::<sha2::Sha512>::new(Some(&hx(&t["salt"])), &hx(&t["ikm"])).expand(&hx(&t["info"]), &mut out);
        Some(if t["result"] == "valid" { r.is_ok() && out == hx(&t["okm"]) } else { r.is_err() })
    });
}

#[test]
#[ignore = "fichiers à télécharger"]
fn post_quantum_signatures_mldsa87() {
    run("mldsa_87_sign_seed_test", |g, t| {
        // Certains cas donnent l'empreinte interne à la place du message : notre code signe toujours un message.
        t.get("msg")?;
        let seed: [u8; 32] = hx(&g["privateSeed"]).try_into().ok()?;
        let sk = ml_dsa::SigningKey::<MlDsa87>::from_seed(&seed.into());
        // Signature tirée au hasard : on ne peut pas la refaire à l'identique, seulement la vérifier.
        if t["comment"].as_str().is_some_and(|c| c.contains("randomized")) {
            let sig = ml_dsa::Signature::<MlDsa87>::try_from(hx(&t["sig"]).as_slice()).ok()?;
            return Some(sk.expanded_key().verifying_key().verify_with_context(&hx(&t["msg"]), &hx(&t["ctx"]), &sig));
        }
        let sig = sk.expanded_key().sign_deterministic(&hx(&t["msg"]), &hx(&t["ctx"]));
        Some(if t["result"] == "valid" { sig.is_ok_and(|s| s.to_bytes()[..] == hx(&t["sig"])[..]) } else { sig.is_err() })
    });
}
