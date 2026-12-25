//! Commandes de l'interface qui n'ont de sens que sur un téléphone.

use std::sync::atomic::Ordering;

use serde_json::{json, Value};

use super::pont;
use crate::Core;

/// Où en sont les autorisations et les réglages du téléphone.
#[tauri::command]
pub async fn phone_state(state: Core<'_>) -> Result<Value, String> {
    let mut v: Value = pont::ask("telephone", json!({})).and_then(|s| serde_json::from_str(&s).ok()).ok_or("Android ne répond pas.")?;
    v["openMode"] = json!(match super::life::open_key() {
        Some(1) => "fingerprint",
        Some(0) => "none",
        _ => "password",
    });
    v["veiled"] = json!(state.app.is_veiled());
    // Répondu ailleurs, ou raccroché, pendant que la personne déverrouillait : on montre la conversation, sans décrocher.
    if let Some(dm) = v["answer"].as_str().map(String::from) {
        if !state.app.still_ringing(&dm).await {
            v["answer"] = Value::Null;
            v["open"] = json!(dm);
        }
    }
    v["fingerprintDue"] = json!(super::life::open_key() == Some(1) && !super::life::finger_enough());
    Ok(v)
}

/// Ce qui pourrait lire l'appli sur ce téléphone, et l'état du téléphone lui-même.
#[tauri::command]
pub async fn phone_watch() -> Value {
    pont::ask("veille", json!({})).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

/// Un geste dans la page : le téléphone le fait sentir.
#[tauri::command]
pub fn phone_haptic(kind: String) {
    pont::ask("vibrer", json!({ "force": kind }));
}

/// Place des barres du système autour de la page.
#[tauri::command]
pub fn phone_insets() -> Value {
    pont::ask("marges", json!({})).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

/// Contenu pris par la page (photo, image collée) : en base64, le pont d'Android ne porte que du texte.
#[tauri::command(async)]
pub fn phone_stage(state: Core<'_>, name: String, data: String) -> Result<String, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "octets attendus")?;
    state.app.stage(&name, bytes).map_err(|e| e.0)
}

/// Photos et vidéos choisies dans le téléphone : leurs chemins.
#[tauri::command]
pub async fn phone_photos(state: Core<'_>) -> Result<Vec<String>, String> {
    let v = pont::ask_later("choisir", json!({ "plusieurs": true, "images": true, "videos": true })).await.unwrap_or_default();
    Ok(v.as_array().into_iter().flatten().filter_map(|p| p.as_str()).filter_map(|p| crate::allow(&state.app, p.into())).collect())
}

/// Photo prise maintenant, en base64. Elle ne reste en clair sur le disque que le temps de la lire.
#[tauri::command]
pub async fn phone_camera() -> Result<Option<String>, String> {
    use base64::Engine;
    let Some(path) = pont::ask_later("photo", json!({})).await.and_then(|v| v.as_str().map(std::path::PathBuf::from)) else { return Ok(None) };
    let bytes = std::fs::read(&path);
    let _ = std::fs::remove_file(&path);
    let bytes = bytes.map_err(|_| "La photo n'a pas pu être lue.")?;
    Ok(Some(base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Ouvre la demande ou la page d'Android qui convient, et attend la réponse de la personne.
#[tauri::command]
pub async fn phone_ask(what: String) -> Result<bool, String> {
    if !matches!(what.as_str(), "notifications" | "battery" | "fullscreen" | "install" | "microphone" | "camera") {
        return Err("demande".into());
    }
    Ok(pont::ask_later("autoriser", json!({ "quoi": what })).await == Some(json!(true)))
}

/// Comment l'appli s'ouvre : mot de passe, empreinte, ou rien. Le mot de passe est redemandé pour changer.
#[tauri::command]
pub async fn phone_open_mode(state: Core<'_>, mode: String, password: String) -> Result<(), String> {
    let app = state.app.clone();
    if mode != "password" && app.is_ghost() {
        return Err("En mode fantôme, seul le mot de passe ouvre Declined : on peut forcer un doigt, pas un mot de passe.".into());
    }
    super::sealer::WANTED.store((mode != "none") as u8, Ordering::Relaxed);
    let closed = mode == "password";
    tokio::spawn(async move { app.dispatch("setAskPassword", json!({ "ask": mode == "password", "password": password })).await }).await.map_err(|e| e.to_string())?.map(drop).map_err(|e| e.0)?;
    super::life::password_given();
    if closed {
        pont::ask("oublier_cle", json!({})); // plus aucune clé d'ouverture dans le téléphone
    }
    Ok(())
}

/// Partage de l'écran : Android demande l'accord, puis la puce vidéo envoie ses images droit au moteur chiffré.
#[tauri::command]
pub async fn phone_screen(plan: Value) -> bool {
    pont::ask_later("ecran", plan).await == Some(json!(true))
}

/// Débit, définition, image clé, spectateurs. `null` : fin du partage.
#[tauri::command]
pub async fn phone_screen_set(plan: Option<Value>) {
    match plan {
        Some(p) => pont::ask("ecran_regler", p),
        None => pont::ask("ecran_arreter", json!({})),
    };
}

/// Sorties possibles du son d'un appel : écouteur, haut-parleur, casque, Bluetooth.
#[tauri::command]
pub async fn phone_routes() -> Value {
    pont::ask("sorties", json!({})).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!([]))
}

#[tauri::command]
pub async fn phone_route(id: i32) -> Result<(), String> {
    pont::ask("sortie", json!({ "numero": id })).filter(|r| r == "ok").map(drop).ok_or("Cette sortie n'est plus disponible.".into())
}
