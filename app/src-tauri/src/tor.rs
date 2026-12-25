//! Option Tor, côté appli : démarrage sans attente, état montré à l'interface, ponts.
//! Le travail est dans `tor/client.rs`.

mod client;

use std::sync::{Arc, OnceLock};

use declined_core::app::App;
use declined_core::model::CoreEvent;
use client::{Dirs, Proxy, Step};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

/// Ouvert au premier besoin, puis gardé : son adresse ne change plus jusqu'à la fermeture de l'appli.
static PROXY: OnceLock<Arc<Proxy>> = OnceLock::new();

/// Allume Tor en arrière-plan et rend la main aussitôt. L'adresse du proxy est donnée au cœur tout de
/// suite : ses demandes attendent que Tor soit prêt, rien ne part en direct. À rappeler sans crainte,
/// et à chaque changement de « cacher Tor » (`hide`) : Tor redémarre alors, pas le reste du réseau.
pub fn start(handle: &AppHandle, app: &Arc<App>, hide: bool) -> Result<(), String> {
    static TELLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let p = open(app, dirs(handle), hide)?;
    if !TELLING.swap(true, std::sync::atomic::Ordering::Relaxed) {
        tauri::async_runtime::spawn(tell(handle.clone(), app.clone(), p));
    }
    Ok(())
}

/// Sans fenêtre à prévenir : service relancé par Android.
#[cfg(target_os = "android")]
pub fn start_quiet(app: &Arc<App>, hide: bool) -> Result<(), String> {
    open(app, Dirs { data: crate::android::data_dir().join("tor"), program: crate::android::libs_dir() }, hide).map(drop)
}

fn open(app: &Arc<App>, dirs: Dirs, hide: bool) -> Result<Arc<Proxy>, String> {
    let rt = tauri::async_runtime::handle().inner().clone();
    let p = match PROXY.get() {
        Some(p) => p,
        None => {
            let p = Proxy::open(&rt).map_err(|e| format!("Port local pour Tor impossible : {e}"))?;
            let _ = PROXY.set(p);
            PROXY.get().ok_or("proxy")?
        }
    };
    app.set_tor_proxy(Some(p.url.clone()));
    p.run(&rt, dirs, hide);
    Ok(p.clone())
}

/// Coupe Tor et toutes ses connexions. À appeler après l'arrêt du réseau du cœur.
pub fn stop() {
    if let Some(p) = PROXY.get() {
        p.stop();
    }
}

/// Après un effacement : Tor reste le temps que les ordres partent chez les amis (ils passent par lui), puis
/// s'arrête et ses fichiers disparaissent. Si un nouveau compte l'utilise entre-temps, il reste.
pub fn retire(handle: AppHandle, app: Arc<App>) {
    retire_from(crate::data_dir(&handle), app);
}

/// Même chose sans fenêtre (service d'Android).
pub fn retire_from(data: std::path::PathBuf, app: Arc<App>) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(50));
        if !app.wants_tor() {
            stop();
            std::thread::sleep(std::time::Duration::from_secs(1));
            let _ = std::fs::remove_dir_all(data.join("tor"));
        }
    });
}

/// `off`, `connecting`, `ready` ou `failed`.
pub fn status() -> &'static str {
    PROXY.get().map_or("off", |p| name(&p.step().borrow()))
}

/// Pourquoi Tor a échoué (texte pour l'utilisateur).
pub fn error() -> Option<String> {
    match &*PROXY.get()?.step().borrow() {
        Step::Failed(why) => Some(why.clone()),
        _ => None,
    }
}

fn name(s: &Step) -> &'static str {
    match s {
        Step::Off => "off",
        Step::Connecting => "connecting",
        Step::Ready(_) => "ready",
        Step::Failed(_) => "failed",
    }
}

/// Prévient l'interface à chaque changement, et le cœur quand le réseau revient.
async fn tell(handle: AppHandle, app: Arc<App>, p: Arc<Proxy>) {
    let mut step = p.step();
    let mut shown = String::new();
    loop {
        let s = step.borrow_and_update().clone();
        let error = if let Step::Failed(why) = &s { Some(why.clone()) } else { None };
        let _ = handle.emit("core-event", json!({ "type": "tor.status", "status": name(&s), "error": error }));
        match (&s, error) {
            (Step::Ready(_), _) => {
                shown.clear();
                if let Ok(e) = app.engine() {
                    e.network_ready().await;
                }
            }
            // Une fois par panne, pas à chaque nouvel essai.
            (_, Some(why)) if why != shown => {
                let _ = handle.emit("core-event", CoreEvent::Toast { level: "error".into(), text: why.clone() });
                shown = why;
            }
            _ => {}
        }
        if step.changed().await.is_err() {
            return;
        }
    }
}

fn dirs(handle: &AppHandle) -> Dirs {
    let program = crate::program().ok().and_then(|e| e.parent().map(Into::into)).unwrap_or_default();
    Dirs { data: crate::data_dir(handle).join("tor"), program }
}

/// Ce qu'il faut pour « cacher Tor » : `{program: bool, bridges: string[]}`.
pub fn bridges(handle: &AppHandle) -> Value {
    let d = dirs(handle);
    let lines = std::fs::read_to_string(client::bridges_file(&d.data)).ok().and_then(|t| client::parse_bridges(&t).ok()).unwrap_or_default();
    json!({ "program": client::lyrebird(&d.program).exists(), "bridges": lines })
}

/// Remplace les ponts (une ligne chacun), et s'en sert tout de suite si Tor est déjà caché. Hors du
/// coffre : Tor démarre avant le mot de passe.
pub fn set_bridges(handle: &AppHandle, text: &str) -> Result<usize, String> {
    let d = dirs(handle);
    let lines = client::parse_bridges(text)?;
    std::fs::create_dir_all(&d.data).and_then(|()| std::fs::write(client::bridges_file(&d.data), lines.join("\n"))).map_err(|e| e.to_string())?;
    if let Some(p) = PROXY.get() {
        p.bridges_changed(tauri::async_runtime::handle().inner(), d);
    }
    Ok(lines.len())
}

/// Proxy local, si Tor est allumé (une demande peut attendre qu'il soit prêt).
pub async fn proxy() -> Option<String> {
    PROXY.get().filter(|_| status() != "off").map(|p| p.url.clone())
}

pub async fn ensure(handle: &AppHandle, app: &Arc<App>) -> Result<(), String> {
    start(handle, app, app.hides_tor())
}
