//! Ce qui protège l'ouverture du coffre (attente après des erreurs, clé USB, mot de passe de
//! contrainte) et les trois préréglages de confidentialité. Contrat : docs/FANTOME.md.

use std::path::{Path, PathBuf};

use declined_crypto::{KemPublic, Secret};
use declined_proto::wire::MailboxAddress;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::state::{now_ms, Fail, Res};

// ---------------------------------------------------------------- préréglages

/// Réglages d'un préréglage. L'interface a le même tableau pour l'affichage
/// (`lib/privacy/presets.ts`) ; `outils/verifier_contrat.py` vérifie qu'ils disent la même chose.
pub fn preset(name: &str) -> Res<Value> {
    let mut v = match name {
        "comfort" => json!({
            "sendTyping": true, "sendReadReceipts": true, "sharePresence": true, "decoyEnabled": true, "decoyLevel": 1,
            "delayMessages": false, "disguiseFiles": false, "constantCallRate": false, "relayCalls": false, "voiceChange": "off",
            "torEnabled": false, "hideTor": false, "myMessagesExpire": null, "leaseDays": 30, "autoLockMinutes": 30,
            "lockWithWindows": false, "allowMessageRequests": "everyone", "autoDownloadMaxMb": 100, "autoVideoMaxMb": 200,
            "showMessagePreviewInNotifications": true, "discreetNotifications": false, "clipboardGuard": true,
            "remoteControlAlert": false, "wipeAfterErrors": false
        }),
        "balanced" => json!({
            "sendTyping": true, "sendReadReceipts": true, "sharePresence": true, "decoyEnabled": true, "decoyLevel": 3,
            "delayMessages": false, "disguiseFiles": true, "constantCallRate": true, "relayCalls": false, "voiceChange": "off",
            "torEnabled": false, "hideTor": true, "myMessagesExpire": null, "leaseDays": 30, "autoLockMinutes": 10,
            "lockWithWindows": true, "allowMessageRequests": "friends_of_friends", "autoDownloadMaxMb": 25, "autoVideoMaxMb": 200,
            "showMessagePreviewInNotifications": false, "discreetNotifications": false, "clipboardGuard": true,
            "remoteControlAlert": true, "wipeAfterErrors": false
        }),
        "ghost" => json!({
            "sendTyping": false, "sendReadReceipts": false, "sharePresence": false, "decoyEnabled": true, "decoyLevel": 5,
            "delayMessages": true, "disguiseFiles": true, "constantCallRate": true, "relayCalls": true, "voiceChange": "off",
            "torEnabled": true, "hideTor": true, "myMessagesExpire": 86400, "leaseDays": 7, "autoLockMinutes": 5,
            "lockWithWindows": true, "allowMessageRequests": "nobody", "autoDownloadMaxMb": 10, "autoVideoMaxMb": 10,
            "showMessagePreviewInNotifications": false, "discreetNotifications": true, "clipboardGuard": true,
            "remoteControlAlert": true, "wipeAfterErrors": true
        }),
        _ => return Err("préréglage inconnu".into()),
    };
    // Un téléphone dont l'écran s'éteint doit encore recevoir : seul le mode fantôme ferme le coffre avec lui.
    if cfg!(target_os = "android") && name != "ghost" {
        v["lockWithWindows"] = Value::Bool(false);
    }
    // Un téléphone a plus de curieux (historique du clavier, services d'accessibilité), et cette alerte ne gêne pas.
    if cfg!(target_os = "android") {
        v["remoteControlAlert"] = Value::Bool(true);
    }
    Ok(v)
}

/// Voix modifiée enregistrée ou demandée, ramenée à un mode connu. L'ancienne « neutre » devient
/// « Reportage ».
pub fn voice_mode(v: &str) -> &'static str {
    match v {
        "very_low" => "very_low",
        "low" => "low",
        "high" => "high",
        "very_high" => "very_high",
        "report" | "neutral" => "report",
        _ => "off",
    }
}

/// Réglages du préréglage `name` tels qu'ils s'appliquent : le mode fantôme ne coupe pas une voix déjà
/// modifiée, il la passe en « Reportage ».
pub fn preset_over(name: &str, voice_now: &str) -> Res<Value> {
    let mut p = preset(name)?;
    if name == "ghost" && voice_mode(voice_now) != "off" {
        p["voiceChange"] = json!("report");
    }
    Ok(p)
}

// ---------------------------------------------------------------- erreurs de mot de passe

/// Essais ratés de suite. Rangé en clair : c'est un frein contre quelqu'un assis devant ce PC, pas
/// contre une copie du disque (là, seule la force du mot de passe compte).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Attempts {
    pub count: u32,
    pub retry_at: i64,
}

pub const WIPE_AFTER: u32 = 10;

impl Attempts {
    pub fn load(p: &Path) -> Attempts {
        std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Essai qui ne pouvait pas réussir (clé USB absente) : il ne compte pas.
    pub fn put_back(&self, p: &Path) {
        let _ = if self.count == 0 { std::fs::remove_file(p) } else { std::fs::write(p, serde_json::to_vec(self).unwrap_or_default()) };
    }

    /// Compté AVANT l'essai : couper l'appli pendant le calcul ne rend pas l'essai gratuit.
    pub fn begin(p: &Path) -> Res<Attempts> {
        let mut a = Attempts::load(p);
        // Une horloge avancée puis remise à l'heure ne bloque pas l'appli pour des années.
        if (1..=3_600_000).contains(&(a.retry_at - now_ms())) {
            return Err("retry_later".into());
        }
        a.count += 1;
        a.retry_at = now_ms() + wait_after(a.count);
        std::fs::write(p, serde_json::to_vec(&a)?)?;
        Ok(a)
    }
}

/// Trois erreurs sans conséquence, puis de plus en plus long, une heure au plus.
fn wait_after(count: u32) -> i64 {
    1000 * match count {
        0..=3 => 0,
        4 => 5,
        5 => 15,
        6 => 60,
        7 => 300,
        8 | 9 => 900,
        _ => 3600,
    }
}

// ---------------------------------------------------------------- clé USB

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub path: String,
    pub label: String,
    pub free_mb: u64,
}

const KEY_FILE: &str = "declined.cle";
const KEY_MAGIC: &[u8; 8] = b"DECLCLE1";
const MAX_KEYS: usize = 100;

/// Clés présentes sur les clés USB branchées (une clé USB peut servir à plusieurs PC).
pub fn usb_keys(drives: &[Drive]) -> Vec<Secret<32>> {
    drives
        .iter()
        .filter_map(|d| std::fs::read(Path::new(&d.path).join(KEY_FILE)).ok())
        .filter(|b| b.len() <= 8 + 32 * MAX_KEYS && b.starts_with(KEY_MAGIC))
        .flat_map(|b| b[8..].chunks_exact(32).filter_map(|c| Secret::from_slice(c).ok()).collect::<Vec<_>>())
        .collect()
}

pub fn write_usb_key(drive: &Path, key: &Secret<32>) -> Res<()> {
    let p = drive.join(KEY_FILE);
    // Une lecture ratée ne doit pas faire croire que la clé USB est vierge : elle sert peut-être à d'autres PC.
    let mut b = match std::fs::read(&p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => KEY_MAGIC.to_vec(),
        Err(_) => return Err("Lecture impossible sur cette clé USB. Rebranche-la, puis réessaie.".into()),
    };
    if !b.starts_with(KEY_MAGIC) || b.len() % 32 != 8 {
        b = KEY_MAGIC.to_vec();
    }
    if b.len() >= 8 + 32 * MAX_KEYS {
        return Err("Cette clé USB sert déjà à cent PC. Prends-en une autre.".into());
    }
    b.extend_from_slice(key.expose());
    save_keys(&p, &b)
}

/// À côté puis à la place, et relu avant : une clé retirée au mauvais moment garde ses anciennes clés.
fn save_keys(p: &Path, b: &[u8]) -> Res<()> {
    let io = |_| Fail::from("Écriture impossible sur cette clé USB. Vérifie qu'elle n'est ni pleine ni protégée.");
    let tmp = p.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp).map_err(io)?;
    std::io::Write::write_all(&mut f, b).and_then(|_| f.sync_all()).map_err(io)?;
    drop(f);
    if std::fs::read(&tmp).map_err(io)? != b {
        let _ = std::fs::remove_file(&tmp);
        return Err("Cette clé USB n'enregistre pas correctement.".into());
    }
    std::fs::rename(&tmp, p).map_err(io)
}

/// Ce PC n'utilise plus cette clé : elle quitte les clés USB branchées.
pub fn remove_usb_key(drives: &[Drive], key: &Secret<32>) {
    for d in drives {
        let p = Path::new(&d.path).join(KEY_FILE);
        let Ok(b) = std::fs::read(&p) else { continue };
        if !b.starts_with(KEY_MAGIC) || !b[8..].chunks_exact(32).any(|c| c == key.expose()) {
            continue;
        }
        let left: Vec<u8> = b[8..].chunks_exact(32).filter(|c| *c != key.expose()).flatten().copied().collect();
        let _ = if left.is_empty() { std::fs::remove_file(&p).map_err(Fail::from) } else { save_keys(&p, &[KEY_MAGIC.as_slice(), &left].concat()) };
    }
}

fn usb_id(key: &Secret<32>) -> [u8; 32] {
    declined_crypto::kdf::derive("usb-id", key.expose())
}

/// Repère de la clé attendue (empreinte d'un secret de 256 bits : elle n'apprend rien). Permet de dire
/// « ce n'est pas la bonne clé USB » au lieu de « mauvais mot de passe ».
pub fn expect_usb_key(data: &Path, key: Option<&Secret<32>>) -> Res<()> {
    let p = data.join("usb.id");
    match key {
        Some(k) => Ok(std::fs::write(p, usb_id(k))?),
        None => {
            let _ = std::fs::remove_file(p);
            Ok(())
        }
    }
}

pub fn right_usb_key(data: &Path, drives: &[Drive]) -> bool {
    std::fs::read(data.join("usb.id")).is_ok_and(|id| usb_keys(drives).iter().any(|k| usb_id(k).as_slice() == id))
}

// ---------------------------------------------------------------- mot de passe de contrainte

/// Serrure du mot de passe de contrainte, rangée dans le coffre. Existe toujours ; `set` : elle sert.
#[derive(Clone, Serialize, Deserialize)]
pub struct Duress {
    pub lock: Vec<u8>,
    pub to: KemPublic,
    pub set: bool,
    /// Noms du compte à ouvrir, toujours à la même longueur : la taille de cette ligne se voit sur le disque.
    names: Vec<u8>,
}

impl Duress {
    pub fn new(lock: Vec<u8>, to: KemPublic, account: Option<(&str, &str)>) -> Duress {
        let mut names = postcard::to_allocvec(&account.unwrap_or_default()).unwrap_or_default();
        names.resize(512, 0);
        Duress { lock, to, set: account.is_some(), names }
    }
    pub fn names(&self) -> (String, String) {
        postcard::from_bytes(&self.names).unwrap_or_default()
    }
}

/// Ordre d'effacement prêt à partir : (appareil, relais, adresses, boîte aux lettres, message chiffré).
pub type Order = ([u8; 32], Vec<String>, Vec<String>, Option<MailboxAddress>, Vec<u8>);

/// Ce que débloque le mot de passe de contrainte. Aucune clé du coffre, aucun nom, aucun message.
#[derive(Serialize, Deserialize)]
pub struct DuressPackage {
    /// Un par identité : clé réseau de l'appareil, et ses ordres.
    pub accounts: Vec<([u8; 32], Vec<Order>)>,
    pub username: String,
    pub display_name: String,
}

pub fn alt_path(data: &Path) -> PathBuf {
    data.join("vault.alt")
}

pub fn attempts_path(data: &Path) -> PathBuf {
    data.join("essais")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_grows_and_survives_a_restart() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("essais");
        for _ in 0..3 {
            assert!(Attempts::begin(&p).is_ok());
        }
        assert!(Attempts::begin(&p).is_ok()); // le 4e est permis, et fait attendre le suivant
        assert_eq!(Attempts::begin(&p).unwrap_err().0, "retry_later");
        assert_eq!(Attempts::load(&p).count, 4);
        // Horloge remise à l'heure : pas de blocage pour des années.
        std::fs::write(&p, serde_json::to_vec(&Attempts { count: 4, retry_at: now_ms() + 400 * 86_400_000 }).unwrap()).unwrap();
        assert!(Attempts::begin(&p).is_ok());
    }

    #[test]
    fn one_usb_stick_can_hold_several_keys() {
        let d = tempfile::tempdir().unwrap();
        let drives = [Drive { path: d.path().to_str().unwrap().into(), label: String::new(), free_mb: 1 }];
        assert!(usb_keys(&drives).is_empty());
        let (a, b) = (Secret::random(), Secret::random());
        write_usb_key(d.path(), &a).unwrap();
        write_usb_key(d.path(), &b).unwrap();
        let k = usb_keys(&drives);
        assert!(k.len() == 2 && k[0] == a && k[1] == b);
        std::fs::write(d.path().join(KEY_FILE), b"autre chose").unwrap();
        assert!(usb_keys(&drives).is_empty());
    }

    #[test]
    fn voice_modes_stay_readable() {
        assert_eq!(voice_mode("neutral"), "report");
        assert_eq!(voice_mode("low"), "low");
        assert_eq!(voice_mode("n'importe quoi"), "off");
        assert_eq!(preset_over("ghost", "low").unwrap()["voiceChange"], "report");
        assert_eq!(preset_over("ghost", "off").unwrap()["voiceChange"], "off");
        assert_eq!(preset_over("comfort", "report").unwrap()["voiceChange"], "off");
    }

    #[test]
    fn every_preset_sets_the_same_things() {
        let keys = |n: &str| preset(n).unwrap().as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys("comfort"), keys("ghost"));
        assert_eq!(keys("balanced"), keys("ghost"));
        // Le préréglage du milieu est exactement le réglage par défaut.
        let d = serde_json::to_value(crate::model::Settings::default()).unwrap();
        for (k, v) in preset("balanced").unwrap().as_object().unwrap() {
            assert_eq!(&d[k], v, "{k}");
        }
    }
}
