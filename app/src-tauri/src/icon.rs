//! Icône de l'appli au choix. Sous Windows : la fenêtre, la barre des tâches et la zone près de l'horloge ; le raccourci et
//! l'épingle gardent celle du programme. Sous Android : l'écran d'accueil (Icones.kt).

#[cfg(windows)]
mod desk {
    use tauri::{image::Image, AppHandle, Manager};

    static ALL: &[(&str, Image<'static>, Image<'static>)] = &[
        ("bleu", tauri::include_image!("icons/choix/bleu.png"), tauri::include_image!("icons/choix/bleu-horloge.png")),
        ("blanc", tauri::include_image!("icons/choix/blanc.png"), tauri::include_image!("icons/choix/blanc-horloge.png")),
        ("clair", tauri::include_image!("icons/choix/clair.png"), tauri::include_image!("icons/choix/clair-horloge.png")),
        ("rouge", tauri::include_image!("icons/choix/rouge.png"), tauri::include_image!("icons/choix/rouge-horloge.png")),
        ("vert", tauri::include_image!("icons/choix/vert.png"), tauri::include_image!("icons/choix/vert-horloge.png")),
    ];

    /// À côté du coffre : tout effacer l'efface aussi.
    fn file(app: &AppHandle) -> std::path::PathBuf {
        crate::data_dir(app).join("data").join("icone")
    }

    pub fn current(app: &AppHandle) -> &'static str {
        let saved = std::fs::read_to_string(file(app)).unwrap_or_default();
        ALL.iter().find(|i| i.0 == saved.trim()).map_or("bleu", |i| i.0)
    }

    pub fn show(app: &AppHandle, name: &str) -> Result<(), String> {
        let (_, window, tray) = ALL.iter().find(|i| i.0 == name).ok_or("Icône inconnue.")?;
        for w in app.webview_windows().values() {
            w.set_icon(window.clone()).map_err(|e| e.to_string())?;
        }
        if let Some(t) = app.tray_by_id("main") {
            t.set_icon(Some(tray.clone())).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn save(app: &AppHandle, name: &str) -> Result<(), String> {
        std::fs::write(file(app), name).map_err(|_| "L'icône n'a pas pu être enregistrée sur ce disque.".into())
    }
}

/// Au lancement : l'icône choisie, si ce n'est pas celle du programme.
#[cfg(windows)]
pub fn restore(app: &tauri::AppHandle) {
    let name = desk::current(app);
    if name != "bleu" {
        let _ = desk::show(app, name);
    }
}

/// Change l'icône, ou dit seulement laquelle est choisie (`name` absent).
#[cfg(windows)]
#[tauri::command]
pub async fn app_icon(app: tauri::AppHandle, name: Option<String>) -> Result<String, String> {
    if let Some(n) = &name {
        desk::show(&app, n)?;
        desk::save(&app, n)?;
    }
    Ok(desk::current(&app).into())
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn app_icon(name: Option<String>) -> Result<String, String> {
    crate::android::ask_icon(&name.unwrap_or_default()).ok_or("Android a refusé ce changement.".into())
}
