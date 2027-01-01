//! Outil de publication (à lancer sur une machine de confiance, hors ligne de préférence).
//!
//! ```text
//! cargo run -p declined-crypto --example release_tool -- keygen <dossier>
//!     écrit <dossier>/release-key.secret (64 octets, À GARDER HORS LIGNE, jamais dans le dépôt)
//!     et    <dossier>/release-key.pub    (2624 octets, à copier dans crates/declined-crypto/release-key.pub)
//! cargo run -p declined-crypto --example release_tool -- sign <release-key.secret> <fichier>
//!     écrit <fichier>.sig (4691 octets)
//! cargo run -p declined-crypto --example release_tool -- verify <release-key.pub> <fichier>
//!     vérifie <fichier>.sig
//! cargo run -p declined-crypto --example release_tool -- manifest <release-key.secret> <installeur> <version> <adresse> <nouveautés.txt> <latest.json>
//!     écrit l'annonce signée que les applis installées iront lire
//! cargo run -p declined-crypto --example release_tool -- android <release-key.secret> <apk> <adresse> <latest.json>
//!     ajoute l'appli Android de la même version à cette annonce
//! ```

use declined_crypto::HybridSignature;
use declined_crypto::release::{ReleasePublicKey, ReleaseSecretKey, generate_keypair, hash_build, sign, sign_update, verify_update, update_digest, verify};
use std::path::Path;
use std::{env, fs, process};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn run(args: &[String]) -> Result<(), String> {
    match args {
        [cmd, dir] if cmd == "keygen" => {
            let dir = Path::new(dir);
            let (secret, public) = (dir.join("release-key.secret"), dir.join("release-key.pub"));
            if secret.exists() || public.exists() {
                return Err("une clé existe déjà dans ce dossier : je ne l'écrase pas".into());
            }
            let (sk, pk) = generate_keypair();
            fs::write(&secret, sk.to_secret_bytes().expose()).map_err(|e| e.to_string())?;
            fs::write(&public, pk.to_bytes()).map_err(|e| e.to_string())?;
            println!("clé secrète  : {} (à garder hors ligne)", secret.display());
            println!("clé publique : {}", public.display());
            println!("empreinte    : {}", hex(&pk.fingerprint()));
            Ok(())
        }
        [cmd, key, file] if cmd == "sign" => {
            let sk = ReleaseSecretKey::from_secret_bytes(&fs::read(key).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let hash = hash_build(&fs::read(file).map_err(|e| e.to_string())?);
            let sig = sign(&sk, &hash);
            verify(&sk.public(), &hash, &sig).map_err(|e| e.to_string())?;
            fs::write(format!("{file}.sig"), sig.as_bytes()).map_err(|e| e.to_string())?;
            println!("empreinte du build : {}", hex(&hash));
            println!("signature          : {file}.sig");
            Ok(())
        }
        [cmd, key, file] if cmd == "verify" => {
            let pk = ReleasePublicKey::from_bytes(&fs::read(key).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let hash = hash_build(&fs::read(file).map_err(|e| e.to_string())?);
            let sig = HybridSignature::from_bytes(&fs::read(format!("{file}.sig")).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            verify(&pk, &hash, &sig).map_err(|e| e.to_string())?;
            println!("signature valide (Ed25519 + ML-DSA-87)");
            Ok(())
        }
        [cmd, key, file, version, url, notes, out] if cmd == "manifest" => {
            let sk = ReleaseSecretKey::from_secret_bytes(&fs::read(key).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let exe = fs::read(file).map_err(|e| e.to_string())?;
            let notes = fs::read_to_string(notes).map_err(|e| e.to_string())?.replace("\r\n", "\n");
            let (notes, hash, size) = (notes.trim(), hash_build(&exe), exe.len() as u64);
            let sig = sign_update(&sk, &update_digest(version, url, size, &hash, notes));
            let m = serde_json::json!({ "version": version, "url": url, "size": size, "hash": hex(&hash), "notes": notes, "signature": hex(sig.as_bytes()) });
            fs::write(out, m.to_string()).map_err(|e| e.to_string())?;
            println!("annonce signée : {out}");
            Ok(())
        }
        // Version et nouveautés sont celles de l'annonce ; « +android » dans ce qui est signé empêche qu'un paquet
        // soit présenté à l'autre système (voir update.rs).
        [cmd, key, file, url, out] if cmd == "android" => {
            let sk = ReleaseSecretKey::from_secret_bytes(&fs::read(key).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let apk = fs::read(file).map_err(|e| e.to_string())?;
            let mut m: serde_json::Value = serde_json::from_slice(&fs::read(out).map_err(|e| format!("{out} : {e} (fais d'abord « manifest »)"))?).map_err(|e| e.to_string())?;
            let (version, notes) = (m["version"].as_str().ok_or("annonce sans version")?, m["notes"].as_str().unwrap_or_default());
            let (hash, size) = (hash_build(&apk), apk.len() as u64);
            let sig = sign_update(&sk, &update_digest(&format!("{version}+android"), url, size, &hash, notes));
            m["android"] = serde_json::json!({ "url": url, "size": size, "hash": hex(&hash), "signature": hex(sig.as_bytes()) });
            fs::write(out, m.to_string()).map_err(|e| e.to_string())?;
            println!("appli Android ajoutée à l'annonce : {out}");
            Ok(())
        }
        // Refait le contrôle de l'appli (update.rs) sur l'annonce et le paquet tels qu'ils sont publiés.
        [cmd, key, file, announce, system] if cmd == "check" => {
            let pk = ReleasePublicKey::from_bytes(&fs::read(key).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let m: serde_json::Value = serde_json::from_slice(&fs::read(announce).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let part = if system == "android" { &m["android"] } else { &m };
            let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
            let data = fs::read(file).map_err(|e| e.to_string())?;
            let (hash, size) = (hash_build(&data), data.len() as u64);
            if part["size"].as_u64() != Some(size) || text(&part["hash"]) != hex(&hash) {
                return Err("le paquet n'est pas celui de l'annonce".into());
            }
            let sig = text(&part["signature"]);
            let raw: Option<Vec<u8>> = (0..sig.len()).step_by(2).map(|i| sig.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect();
            let sig = HybridSignature::from_bytes(&raw.ok_or("signature illisible")?).map_err(|e| e.to_string())?;
            let version = if system == "android" { format!("{}+android", text(&m["version"])) } else { text(&m["version"]) };
            let digest = update_digest(&version, &text(&part["url"]), size, &hash, &text(&m["notes"]));
            verify_update(&pk, &digest, &sig).map_err(|e| e.to_string())?;
            println!("annonce et paquet valides : {version}");
            Ok(())
        }
        _ => Err("usage : release_tool keygen <dossier> | sign <clé secrète> <fichier> | verify <clé publique> <fichier> | manifest <clé secrète> <installeur> <version> <adresse> <nouveautés> <latest.json> | android <clé secrète> <apk> <adresse> <latest.json> | check <clé publique> <paquet> <latest.json> <pc|android>".into()),
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("erreur : {e}");
        process::exit(1);
    }
}
