//! Coque Android : ce que `lib.rs` demande à Windows sur PC, demandé ici à Android. Mêmes noms de modules et de
//! commandes des deux côtés. Tout ce qui touche au système est en Kotlin (`gen/android`), derrière `pont`.

mod pont;
mod life;
pub mod phone;

use life::{frame_out, prepare, told};
pub use life::{data_dir, libs_dir, open_core, page_open, page_wants, page_wants_raw, runtime, after};
pub use pont::media as frame_in;

pub mod background {
    /// Millisecondes depuis le dernier geste dans l'appli.
    #[tauri::command]
    pub fn idle_ms() -> u32 {
        super::pont::ask("inactif", serde_json::Value::Null).and_then(|s| s.parse().ok()).unwrap_or(0)
    }

    /// Relancer l'appli au démarrage du téléphone.
    pub fn sync_autostart(want: bool) -> bool {
        super::pont::ask("demarrage", serde_json::json!({ "oui": want }));
        true
    }
}

pub mod capture {
    //! La capture de Windows n'existe pas ici : un téléphone partage son écran par `phone_screen` (Ecran.kt).
    use tauri::ipc::{Channel, InvokeResponseBody};

    #[tauri::command]
    pub fn capture_sources() -> Vec<()> {
        Vec::new()
    }

    #[tauri::command]
    #[allow(clippy::too_many_arguments, unused_variables)]
    pub fn capture_start(take: u32, id: String, width: u32, height: u32, fps: u32, audio: bool, frames: Channel<()>, samples: Channel<InvokeResponseBody>) -> Result<bool, String> {
        Err("Sur un téléphone, le partage passe par Android.".into())
    }

    #[tauri::command]
    #[allow(unused_variables)]
    pub fn capture_quality(width: u32, height: u32, fps: u32) {}

    #[tauri::command]
    #[allow(unused_variables)]
    pub fn capture_stop(take: u32) {}
}

pub mod clipboard {
    use std::path::PathBuf;

    use serde_json::json;

    /// Android ne donne pas de fichiers à coller : la page reçoit elle-même les images.
    pub fn files() -> Vec<PathBuf> {
        Vec::new()
    }

    /// `guard` : marqué sensible (Android ne l'affiche pas), effacé au bout d'une minute.
    pub fn copy(text: &str, guard: bool) -> Result<(), String> {
        super::pont::ask("copier", json!({ "texte": text, "garde": guard })).map(drop).ok_or("Copie impossible.".into())
    }

    pub fn clear_ours() {
        super::pont::ask("vider_copie", json!({}));
    }
}

pub mod dialogs {
    use std::path::PathBuf;

    use serde_json::json;

    pub fn owner(_: &tauri::WebviewWindow) -> Result<isize, String> {
        Ok(0)
    }

    pub async fn open(_: isize, multiple: bool, images: bool) -> Vec<PathBuf> {
        let v = super::pont::ask_later("choisir", json!({ "plusieurs": multiple, "images": images })).await.unwrap_or_default();
        v.as_array().into_iter().flatten().filter_map(|p| p.as_str().map(PathBuf::from)).collect()
    }

    pub async fn save(_: isize, name: String) -> Option<PathBuf> {
        super::pont::ask_later("enregistrer", json!({ "nom": name })).await?.as_str().map(PathBuf::from)
    }
}

pub mod firewall {
    pub fn status() -> &'static str {
        "allowed"
    }

    pub fn allow() -> Result<bool, String> {
        Ok(true)
    }
}

pub mod overlay {
    //! Pas d'affichage en jeu sur un téléphone.
    #[tauri::command]
    #[allow(unused_variables)]
    pub fn overlay_update(content: Option<serde_json::Value>) -> serde_json::Value {
        serde_json::json!({ "missing": [] })
    }

    #[tauri::command]
    #[allow(unused_variables)]
    pub fn overlay_avatar(url: String) {}

    pub fn clear() {}
}

pub mod rest {
    /// La page dort d'elle-même dès que l'appli n'est plus devant (`MainActivity.onStop`).
    #[tauri::command]
    #[allow(unused_variables)]
    pub fn rest(on: bool) {}
}

pub mod sealer {
    //! Ouverture par empreinte ou sans mot de passe : la clé du coffre est scellée par une clé du matériel
    //! d'Android, qui n'en sort jamais. Le premier octet dit laquelle : celle qui exige une empreinte, ou non.
    use std::sync::atomic::{AtomicU8, Ordering};

    /// 1 : empreinte, 0 : sans. Choisi juste avant de sceller (`phone_open_mode`), puis repris du fichier en place :
    /// changer de mot de passe scelle de nouveau sans rien demander.
    pub static WANTED: AtomicU8 = AtomicU8::new(KEEP);
    const KEEP: u8 = 2;

    pub fn seal(on: bool, data: &[u8]) -> Option<Vec<u8>> {
        // La fenêtre d'empreinte attend la personne : ce fil laisse son travail aux autres.
        tokio::task::block_in_place(|| {
            if on {
                let f = match WANTED.swap(KEEP, Ordering::Relaxed) {
                    KEEP => super::life::open_key().is_none_or(|k| k != 0),
                    w => w == 1,
                };
                let b = super::pont::vault(true, f, data)?;
                Some([&[f as u8][..], &b].concat())
            } else {
                let (f, b) = data.split_first().filter(|(f, _)| **f <= 1)?;
                if *f == 1 && !super::life::finger_enough() {
                    return None;
                }
                super::pont::vault(false, *f == 1, b)
            }
        })
    }
}

pub fn open_url(url: &str) -> Result<(), String> {
    pont::ask("ouvrir_lien", serde_json::json!({ "url": url })).filter(|r| r == "ok").map(drop).ok_or("Aucun navigateur n'a pu ouvrir ce lien.".into())
}

/// Icône de l'écran d'accueil : la change si `name` n'est pas vide, et rend celle qui est choisie.
pub fn ask_icon(name: &str) -> Option<String> {
    pont::ask("icone", serde_json::json!({ "nom": name }))
}

pub fn clear_notifications(_: &tauri::AppHandle) {
    pont::ask("effacer_notifications", serde_json::json!({}));
}

/// Réglage posé par un câble pour les essais (`setprop debug.declined.<nom> …`). Absent de la version publiée.
#[cfg(debug_assertions)]
pub fn test_setting(name: &str) -> Option<String> {
    let o = std::process::Command::new("getprop").arg(format!("debug.declined.{name}")).output().ok()?;
    Some(String::from_utf8(o.stdout).ok()?.trim().to_string()).filter(|s| !s.is_empty())
}

/// APK vérifié : Android demande à la personne avant de l'installer, et refuse un autre certificat.
pub async fn install_apk(path: &std::path::Path) -> Result<(), String> {
    let r = pont::ask_later("installer", serde_json::json!({ "chemin": path })).await;
    match r.as_ref().and_then(|v| v.as_str()) {
        Some("ok") => Ok(()),
        Some(why) => Err(why.into()),
        None => Err("Installation annulée.".into()),
    }
}
