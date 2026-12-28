//! Coque de l'appli : fenêtre, protections, pont vers le cœur. Sous Windows, les modules ci-dessous ; sur
//! Android, leurs équivalents dans `android/`, sous les mêmes noms.
//!
//! - Fenêtre exclue des captures (WDA_EXCLUDEFROMCAPTURE via `contentProtected`).
//! - Raccourci global de panique (immédiat, sans confirmation — décision de l'utilisateur).
//! - Surveillance des logiciels d'enregistrement connus (on prévient, on ne coupe pas).
//! - Une seule commande générale, `core`, plus trois ponts d'octets bruts (contenu collé, médias).
//! - Les fichiers déchiffrés sont servis par le protocole local `declined://` (jamais Internet).

#[cfg(target_os = "android")]
mod android;
#[cfg(windows)]
mod background;
mod icon;
mod journal;
#[cfg(windows)]
mod rest;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod dialogs;
#[cfg(windows)]
mod firewall;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod ptt;
#[cfg(windows)]
mod sealer;
mod tor;
mod update;
#[cfg(windows)]
mod watch;

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use declined_core::app::{App, BlobStream};
use declined_core::model::CoreEvent;
use declined_proto::wire::BuildProof;
use serde_json::Value;
use tauri::http::{header, Response, StatusCode};
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::{AppHandle, Emitter, Manager};
#[cfg(target_os = "android")]
use android::{background, capture, clear_notifications, clipboard, dialogs, firewall, overlay, phone, rest};
#[cfg(windows)]
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
#[cfg(windows)]
use tauri_plugin_notification::NotificationExt;
#[cfg(windows)]
use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX};

struct CoreState {
    app: Arc<App>,
    #[cfg(windows)]
    hotkey: Mutex<String>,
    /// Raccourci refusé par Windows, déjà signalé.
    #[cfg(windows)]
    refused: Mutex<String>,
}

type Core<'a> = tauri::State<'a, CoreState>;

#[tauri::command]
async fn core(handle: AppHandle, state: Core<'_>, method: String, args: Value) -> Result<Value, String> {
    if method == "openExternal" {
        return open_external(args["url"].as_str().unwrap_or_default());
    }
    let app = state.app.clone();
    let patch = &args["patch"];
    if method == "updateSettings" && patch["hideTor"] == true {
        if tor::bridges(&handle)["program"] != true {
            return Err("bridges_missing".into()); // copie compilée soi-même, sans le programme de l'équipe Tor
        }
    }
    let wants = patch["torEnabled"] == true || args["on"] == true && method == "setGhostMode" || args["preset"] == "ghost";
    let wants = wants || method == "joinAccount" && args["code"].as_str().is_some_and(|c| app.join_needs_tor(c));
    if wants {
        // Avant le moteur : il ne doit jamais démarrer sans l'adresse du proxy.
        tor::start(&handle, &app, app.hides_tor())?;
    }
    let hid = app.hides_tor();
    // Sur une tâche à part : la pile d'un appel complet (signature post-quantique) est grande.
    let m = method.clone();
    let c = app.clone();
    let r = tokio::spawn(async move { c.dispatch(&m, args).await }).await.map_err(|e| e.to_string())?.map_err(|e| e.0);
    if matches!(method.as_str(), "updateSettings" | "applyPreset" | "setGhostMode" | "unlock" | "autoUnlock" | "importBackup" | "createIdentity" | "panic") {
        #[cfg(windows)]
        register_hotkey(&handle);
        if !background::sync_autostart(app.wants_autostart()) && method == "updateSettings" {
            app.toast("error", "Windows a refusé de changer le lancement au démarrage. Regarde dans le Gestionnaire des tâches, onglet Démarrage.");
        }
        if method == "panic" || r.as_ref().is_err_and(|e| e == "wiped") {
            tor::retire(handle.clone(), app.clone());
        } else if !app.wants_tor() {
            tor::stop();
        } else if app.hides_tor() != hid {
            tor::start(&handle, &app, app.hides_tor())?;
        }
    }
    if method == "joinAccount" && !app.wants_tor() {
        tor::stop(); // il n'a servi qu'à rejoindre, ou l'ajout a échoué
    }
    if method == "joinAccount" && r.is_ok() {
        // Les choix de l'autre appareil arrivent avec le compte. S'il passe par Tor, celui-ci n'a encore ouvert
        // aucune connexion : Tor démarre, puis le réseau repart à travers lui.
        #[cfg(windows)]
        register_hotkey(&handle);
        if app.wants_tor() {
            tor::start(&handle, &app, app.hides_tor())?;
            let c = app.clone();
            tokio::spawn(async move { c.relaunch().await }).await.map_err(|e| e.to_string())?.map_err(|e| e.0)?;
        }
    }
    #[cfg(target_os = "android")]
    android::after(&app, &method, r.is_ok(), method == "panic" || r.as_ref().is_err_and(|e| e == "wiped"));
    if matches!(method.as_str(), "lock" | "panic") {
        leave_no_trace(&handle);
    }
    r
}

/// Contenu collé dans la zone de saisie : octets bruts, gardés en mémoire jusqu'à l'envoi.
#[tauri::command]
fn stage_file(state: Core<'_>, request: Request<'_>) -> Result<String, String> {
    let bytes = raw_bytes(request.body()).ok_or("octets attendus")?;
    let name = request.headers().get("x-name").and_then(|v| v.to_str().ok()).map(percent_decode).unwrap_or_else(|| "image.png".into());
    state.app.stage(&name, bytes.into_owned()).map_err(|e| e.0)
}

/// Fichiers choisis par l'utilisateur : eux seuls peuvent ensuite être lus par le cœur.
#[tauri::command]
async fn pick_files(window: tauri::WebviewWindow, state: Core<'_>, multiple: bool, images: bool) -> Result<Vec<String>, String> {
    let parent = dialogs::owner(&window)?;
    let picked = dialogs::open(parent, multiple, images).await;
    Ok(picked.into_iter().filter_map(|p| allow(&state.app, p)).collect())
}

/// Collage d'un fichier copié dans l'Explorateur : le geste vaut choix, seulement fenêtre au premier plan.
#[tauri::command]
fn clipboard_files(window: tauri::WebviewWindow, state: Core<'_>) -> Vec<String> {
    if !window.is_focused().unwrap_or(false) {
        return Vec::new();
    }
    let found = clipboard::files();
    found.into_iter().filter_map(|p| allow(&state.app, p)).collect()
}

#[tauri::command]
async fn pick_save(window: tauri::WebviewWindow, state: Core<'_>, default_name: String) -> Result<Option<String>, String> {
    let parent = dialogs::owner(&window)?;
    Ok(dialogs::save(parent, default_name).await.and_then(|p| allow(&state.app, p)))
}

fn allow(app: &App, p: PathBuf) -> Option<String> {
    let s = p.to_str()?.to_string();
    app.paths.allow(p);
    Some(s)
}

#[tauri::command]
async fn update_check(handle: AppHandle, state: Core<'_>, manual: bool) -> Result<update::UpdateInfo, String> {
    // Dans sa propre tâche : si elle plante, l'interface reçoit une erreur au lieu d'attendre pour toujours.
    let app = state.app.clone();
    tokio::spawn(async move { update::check(&handle, &app, manual).await }).await.map_err(|_| "La recherche de mise à jour a planté.".to_string())?
}

#[tauri::command]
async fn update_install(handle: AppHandle, state: Core<'_>, progress: Channel<f64>) -> Result<(), String> {
    let app = state.app.clone();
    tokio::spawn(async move { update::install(&handle, &app, progress).await }).await.map_err(|_| "La mise à jour a planté.".to_string())?
}

/// Copie un texte. `guard` : il n'entre ni dans l'historique (Win+V) ni dans le presse-papiers
/// partagé de Windows, et s'efface au bout d'une minute.
#[tauri::command]
fn copy_text(text: String, guard: bool) -> Result<(), String> {
    clipboard::copy(&text, guard)
}

#[tauri::command]
async fn firewall_status() -> &'static str {
    firewall::status()
}

/// Ouvre la demande administrateur de Windows. `false` : elle a été refusée.
#[tauri::command]
async fn firewall_allow() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(firewall::allow).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn tor_status() -> Value {
    serde_json::json!({ "status": tor::status(), "error": tor::error() })
}

#[tauri::command]
fn tor_bridges(handle: AppHandle) -> Value {
    tor::bridges(&handle)
}

#[tauri::command]
fn tor_set_bridges(handle: AppHandle, text: String) -> Result<usize, String> {
    tor::set_bridges(&handle, &text)
}

/// Windows garde les notifications dans un fichier : on retire les nôtres dès qu'elles ne servent plus.
/// Verrouillé, effacé ou fermé : ni nom dans les notifications de Windows, ni texte copié depuis l'appli.
pub(crate) fn leave_no_trace(app: &AppHandle) {
    overlay::clear();
    clear_notifications(app);
    clipboard::clear_ours();
}

#[cfg(windows)]
fn clear_notifications(app: &AppHandle) {
    let id = app.config().identifier.clone();
    std::thread::spawn(move || {
        use windows::UI::Notifications::ToastNotificationManager;
        let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&id.into()));
    });
}

/// Trame audio/vidéo encodée par l'interface : chiffrée puis envoyée en direct.
/// Hors du fil de la fenêtre : une grosse image ne fige ni l'affichage ni la voix.
/// Réponse vide en octets : une réponse JSON illisible, une seule fois, ferait abandonner à Tauri son
/// canal rapide pour toute la session.
#[tauri::command(async)]
fn media_send(state: Core<'_>, request: Request<'_>) -> Result<tauri::ipc::Response, String> {
    let bytes = raw_bytes(request.body()).ok_or("octets attendus")?;
    let eng = state.app.media_engine().map_err(|e| e.0)?;
    let rt = tauri::async_runtime::handle();
    eng.hub.lock().map_err(|e| e.to_string())?.send(&bytes, rt.inner());
    Ok(tauri::ipc::Response::new(Vec::new()))
}

/// Octets d'une commande. Quand Tauri passe en mode de secours, ils arrivent en liste de nombres.
fn raw_bytes(body: &InvokeBody) -> Option<Cow<'_, [u8]>> {
    match body {
        InvokeBody::Raw(b) => Some(Cow::Borrowed(b)),
        InvokeBody::Json(Value::Array(l)) => l.iter().map(|v| v.as_u64().and_then(|n| n.try_into().ok())).collect::<Option<Vec<u8>>>().map(Cow::Owned),
        _ => None,
    }
}

/// Trames reçues, déchiffrées, vers l'interface. Un canal remet ses messages dans l'ordre : les images
/// ont le leur, pour qu'une grosse image ne retienne jamais la voix.
#[tauri::command]
fn media_subscribe(state: Core<'_>, channel: Channel<InvokeResponseBody>, video: Channel<InvokeResponseBody>) -> Result<(), String> {
    // Android : ces canaux passent par du texte, trop lent pour de l'image. La page a le sien (`Page.kt`).
    #[cfg(target_os = "android")]
    let _ = (channel, video);
    #[cfg(target_os = "android")]
    state.app.set_media_sink(Arc::new(|f: Vec<u8>| android::frame_in(&f)));
    #[cfg(windows)]
    state.app.set_media_sink(Arc::new(move |f: Vec<u8>| {
        // 32 octets d'identité, puis le type : 1 = caméra, 2 = écran.
        let to = if matches!(f.get(32), Some(1 | 2)) { &video } else { &channel };
        let _ = to.send(InvokeResponseBody::Raw(f));
    }));
    Ok(())
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ouvre un lien dans le navigateur par défaut. Web uniquement : jamais un fichier ni un
/// protocole d'application, qui pourraient lancer un programme.
fn open_external(url: &str) -> Result<Value, String> {
    let u: tauri::Url = url.parse().map_err(|_| "Lien invalide.".to_string())?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
        return Err("Seuls les liens http et https s'ouvrent.".into());
    }
    #[cfg(windows)]
    tauri_plugin_opener::open_url(u.as_str(), None::<&str>).map_err(|e| e.to_string())?;
    #[cfg(target_os = "android")]
    android::open_url(u.as_str())?;
    Ok(Value::Null)
}

fn serve_blob(app: &Arc<App>, request: &tauri::http::Request<Vec<u8>>) -> Response<Vec<u8>> {
    let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok()).map(str::to_string);
    let r = app.read_blob(request.uri().path(), range.as_deref());
    match r {
        Ok(BlobStream { mime, total, start, data }) => {
            // Demande au-delà de la fin : le dire, plutôt qu'annoncer une plage à l'envers.
            if range.is_some() && data.is_empty() {
                return Response::builder().status(StatusCode::RANGE_NOT_SATISFIABLE).header(header::CONTENT_RANGE, format!("bytes */{total}")).body(Vec::new()).unwrap_or_default();
            }
            let end = start + data.len() as u64;
            let mut b = Response::builder()
                .header(header::CONTENT_TYPE, mime)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CACHE_CONTROL, "no-store")
                .header("X-Content-Type-Options", "nosniff")
                .header("Content-Security-Policy", "default-src 'none'; sandbox");
            if range.is_some() {
                b = b
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_RANGE, format!("bytes {start}-{}/{total}", end.saturating_sub(1)));
            }
            b.body(data).unwrap_or_default()
        }
        Err(_) => Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()).unwrap_or_default(),
    }
}

/// Dossier des données. `DECLINED_DATA` permet de lancer deux instances pour essayer l'appli
/// (compilations de développement seulement).
#[cfg(target_os = "android")]
fn data_dir(_: &AppHandle) -> PathBuf {
    android::data_dir()
}

#[cfg(windows)]
fn data_dir(app: &AppHandle) -> PathBuf {
    if cfg!(debug_assertions) {
        if let Some(d) = std::env::var_os("DECLINED_DATA") {
            return d.into();
        }
    }
    app.path().app_local_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("declined"))
}

/// Ce programme, sur le disque.
#[cfg(windows)]
fn program() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

/// Notre code est une bibliothèque : le « programme » d'Android est le même pour toutes les applis.
#[cfg(target_os = "android")]
fn program() -> std::io::Result<PathBuf> {
    Ok(android::libs_dir().join("libdeclined_app_lib.so"))
}

/// Preuve de version : empreinte de ce binaire et signature livrée à côté (`declined.sig`).
fn build_proof() -> BuildProof {
    let mut p = BuildProof { version: env!("CARGO_PKG_VERSION").into(), ..Default::default() };
    if let Ok(exe) = program() {
        if let Ok(b) = std::fs::read(&exe) {
            p.build_hash = declined_crypto::release::hash_build(&b);
        }
        // Android n'installe que des noms de bibliothèque.
        let sig = if cfg!(target_os = "android") { "libdeclined_sig.so" } else { "declined.sig" };
        p.release_signature = std::fs::read(exe.with_file_name(sig)).unwrap_or_default();
    }
    p
}

/// (Ré)enregistre le raccourci de panique selon le réglage.
#[cfg(windows)]
fn register_hotkey(app: &AppHandle) {
    let state = app.state::<CoreState>();
    let want = state.app.panic_hotkey();
    let mut cur = state.hotkey.lock().unwrap();
    let mut refused = state.refused.lock().unwrap();
    if *cur == want || *refused == want {
        return;
    }
    let sc = app.global_shortcut();
    let on = |app: &AppHandle, _: &tauri_plugin_global_shortcut::Shortcut, ev: tauri_plugin_global_shortcut::ShortcutEvent| {
        if ev.state() == ShortcutState::Pressed {
            let (c, h) = (app.state::<CoreState>().app.clone(), app.clone());
            tauri::async_runtime::spawn(async move {
                let _ = c.panic().await;
                background::sync_autostart(false);
                tor::retire(h.clone(), c.clone());
                leave_no_trace(&h);
            });
        }
    };
    match sc.on_shortcut(want.as_str(), on) {
        Ok(()) => {
            if !cur.is_empty() {
                let _ = sc.unregister(cur.as_str());
            }
            *cur = want;
            refused.clear();
        }
        Err(e) => {
            // Déjà pris par une autre appli, ou illisible : on garde l'ancien et on le dit.
            eprintln!("raccourci {want} : {e}");
            let text = format!("Le raccourci de panique « {want} » est déjà pris par une autre appli. Choisis-en un autre dans les paramètres.");
            *refused = want;
            let _ = app.emit("core-event", CoreEvent::Toast { level: "error".into(), text });
        }
    }
}

/// Les notifications sont l'affaire de `android::life`, qui vit même sans fenêtre.
#[cfg(target_os = "android")]
fn forward(app: &AppHandle, ev: CoreEvent) {
    if !matches!(ev, CoreEvent::Notify { .. }) && android::page_wants(&ev) {
        let _ = app.emit("core-event", &ev);
    }
}

#[cfg(windows)]
fn forward(app: &AppHandle, ev: CoreEvent) {
    if let CoreEvent::Notify { title, body, .. } = &ev {
        let focused = app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
        if !focused && !discreet() {
            // Muette : le son, lui, est joué par l'interface selon les réglages.
            let _ = app.notification().builder().title(title).body(body).silent().show();
        }
        return;
    }
    // Fin d'appel : l'affichage en jeu part, même si l'interface ne répond plus.
    if matches!(ev, CoreEvent::CallUpdated { call: None }) {
        overlay::clear();
    }
    let _ = app.emit("core-event", &ev);
}

/// Aucun compte sur ce PC (jamais créé, ou tout vient d'être effacé) : les fichiers du moteur
/// d'affichage partent aussi. À faire avant la fenêtre, qui les garde ouverts.
#[cfg(windows)]
fn forget_web_data() {
    // Rapports de plantage du moteur d'affichage : des morceaux de mémoire, donc de messages. Ils ne sont
    // plus écrits (voir tauri.conf.json) ; ceux d'avant partent.
    if let Some(d) = std::env::var_os("LOCALAPPDATA") {
        let _ = std::fs::remove_dir_all(PathBuf::from(d).join("app.declined.messenger/EBWebView/Crashpad/reports"));
    }
    let dir = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).map(|d| d.join("app.declined.messenger"));
    if let Some(d) = dir.filter(|d| !cfg!(debug_assertions) && !d.join("data").join("vault.header").exists()) {
        let _ = std::fs::remove_dir_all(d.join("EBWebView"));
        let _ = std::fs::remove_dir_all(d.join("tor"));
    }
}

/// Essais automatisés (compilations de développement) : fenêtre hors de l'écran, qui ne prend ni le clavier ni une
/// place dans la barre des tâches. La personne assise devant ce PC ne doit rien voir.
fn discreet() -> bool {
    cfg!(debug_assertions) && std::env::var_os("DECLINED_DISCRET").is_some()
}

fn context() -> tauri::Context {
    #[allow(unused_mut)]
    let mut c = tauri::generate_context!();
    if discreet() {
        for w in &mut c.config_mut().app.windows {
            (w.focus, w.skip_taskbar, w.visible) = (false, true, false);
        }
    }
    c
}

fn build_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(4).thread_stack_size(16 << 20).build().expect("moteur asynchrone")
}

/// Événements du cœur vers la page.
fn feed_page(handle: &AppHandle, core: &Arc<App>) {
    let mut events = core.subscribe();
    let (h, c) = (handle.clone(), core.clone());
    tauri::async_runtime::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match events.recv().await {
                // Effacé, peut-être depuis un autre appareil : même ménage que pour le bouton d'ici.
                Ok(ev @ CoreEvent::AppPhase { phase: declined_core::model::AppPhase::NoVault }) => {
                    forward(&h, ev);
                    background::sync_autostart(false);
                    tor::retire(h.clone(), c.clone());
                    leave_no_trace(&h);
                }
                Ok(ev) => forward(&h, ev),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
    // Identités séparées : mêmes événements, déjà traduits par le cœur.
    let (mut raw, h) = (core.subscribe_raw(), handle.clone());
    tauri::async_runtime::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match raw.recv().await {
                Ok(v) if v["type"] == "notify" => {
                    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
                    forward(&h, CoreEvent::Notify { title: text("title"), body: text("body"), channel_id: text("channelId") });
                }
                #[cfg(target_os = "android")]
                Ok(_) if !android::page_wants_raw() => {}
                Ok(v) => drop(h.emit("core-event", v)),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
}

#[cfg(target_os = "android")]
#[tauri::mobile_entry_point]
fn run() {
    android::runtime();
    update::clean();
    // Avant la fenêtre : la page se charge sur un autre fil et appelle le cœur dès qu'elle le peut. Ouvert dans `setup`, il
    // arrivait parfois trop tard, et l'appli affichait « Impossible de démarrer ».
    let opened = android::open_core().expect("cœur");
    tauri::Builder::default()
        .manage(CoreState { app: opened.clone() })
        .register_asynchronous_uri_scheme_protocol("declined", serve)
        .setup(move |app| {
            let handle = app.handle().clone();
            android::page_open(&handle);
            feed_page(&handle, &opened);
            opened.can_hide_tor.store(tor::bridges(&handle)["program"] == true, std::sync::atomic::Ordering::Relaxed);
            if opened.wants_tor() {
                tor::start(&handle, &opened, opened.hides_tor())?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![background::idle_ms, rest::rest, journal::journal, core, stage_file, pick_files, clipboard_files, copy_text, pick_save, update_check, update_install, firewall_status, firewall_allow, tor_status, tor_bridges, tor_set_bridges, media_send, media_subscribe, capture::capture_sources, capture::capture_start, capture::capture_quality, capture::capture_stop, overlay::overlay_update, overlay::overlay_avatar, phone::phone_state, phone::phone_insets, phone::phone_watch, phone::phone_stage, phone::phone_photos, phone::phone_camera, phone::phone_ask, phone::phone_open_mode, phone::phone_routes, phone::phone_route, phone::phone_screen, phone::phone_screen_set, phone::phone_haptic, icon::app_icon])
        .build(context())
        .expect("erreur au lancement de l'appli")
        .run(|app, ev| match ev {
            // Fenêtre balayée ou reprise par Android : le cœur et le service continuent.
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            // L'appli est rouverte : une fenêtre neuve sur le même cœur.
            tauri::RunEvent::ActivityRequested { activity_id, .. } => {
                let made = app.config().app.windows.first().map(|c| tauri::WebviewWindowBuilder::from_config(app, c).and_then(|b| b.activity_id(activity_id).build()));
                if let Some(Err(e)) = made {
                    tracing::error!("fenêtre : {e}");
                }
            }
            _ => {}
        });
}

fn serve(ctx: tauri::UriSchemeContext<'_, tauri::Wry>, request: tauri::http::Request<Vec<u8>>, responder: tauri::UriSchemeResponder) {
    let app = ctx.app_handle().state::<CoreState>().app.clone();
    std::thread::spawn(move || responder.respond(serve_blob(&app, &request)));
}

#[cfg(windows)]
pub fn run() {
    journal::install();
    let rt = build_runtime();
    tauri::async_runtime::set(rt.handle().clone());

    // Un plantage ne doit pas envoyer de copie de la mémoire à Microsoft, ni en laisser une sur le disque.
    // SAFETY: réglage du processus, hérité par ceux qu'il lance.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
    forget_web_data();
    let mut b = tauri::Builder::default();
    if !cfg!(debug_assertions) || std::env::var_os("DECLINED_DATA").is_none() {
        b = b.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            background::show(app);
        }));
    }
    b
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol("declined", serve)
        .setup(|app| {
            let handle = app.handle().clone();
            update::clean();
            let core = tauri::async_runtime::block_on(App::open(data_dir(&handle), env!("CARGO_PKG_VERSION"), build_proof())).map_err(|e| e.0)?;
            let core = Arc::new(core);
            // Avant tout le reste : le raccourci de panique, Tor et les mises à jour lisent ces préférences.
            *core.sealer.lock().unwrap() = Some(Arc::new(sealer::seal));
            core.unseal_prefs();
            core.paths.strict.store(true, std::sync::atomic::Ordering::Relaxed);
            #[cfg(debug_assertions)]
            if let Some(p) = std::env::var_os("DECLINED_ALLOW") {
                std::env::split_paths(&p).for_each(|p| core.paths.allow(p)); // essais automatisés : pas de boîte de dialogue à piloter
            }
            app.manage(CoreState { app: core.clone(), hotkey: Mutex::default(), refused: Mutex::default() });

            if let Some(w) = app.get_webview_window("main") {
                // Protégée même si la configuration était modifiée. (Essais automatisés du
                // développement : DECLINED_CAPTURE=1 laisse prendre des captures.)
                let allow = cfg!(debug_assertions) && std::env::var_os("DECLINED_CAPTURE").is_some();
                w.set_content_protected(!allow)?;
                if discreet() {
                    w.set_position(tauri::PhysicalPosition::new(-4000, 0))?;
                    // SAFETY: notre fenêtre. `show` la mettrait au premier plan.
                    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(w.hwnd()?.0 as _, windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE) };
                }
            }

            feed_page(&handle, &core);
            register_hotkey(&handle);
            background::tray(&handle)?;
            icon::restore(&handle);

            ptt::watch(handle.clone(), core.clone());
            // Essais automatisés : rien ne doit apparaître à l'écran de la personne.
            if !discreet() {
                overlay::start(core.clone());
            }

            core.can_hide_tor.store(tor::bridges(&handle)["program"] == true, std::sync::atomic::Ordering::Relaxed);
            watch::start(handle.clone(), core.clone());
            clear_notifications(&handle);
            if core.wants_tor() {
                // Dès l'écran de verrouillage : Tor sera prêt quand le mot de passe sera tapé.
                tor::start(&handle, &core, core.hides_tor())?;
            }
            Ok(())
        })
        .on_window_event(|w, ev| {
            if let tauri::WindowEvent::Focused(true) = ev {
                clear_notifications(w.app_handle());
            }
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = ev {
                if let Some(s) = w.try_state::<CoreState>() {
                    paths.iter().for_each(|p| s.app.paths.allow(p.clone()));
                }
            }
            // Fermer la fenêtre : l'appli reste près de l'horloge et reçoit toujours messages et appels, sauf
            // réglage contraire ou mode fantôme. Sinon elle verrouille proprement avant de s'arrêter.
            if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                let app = w.app_handle();
                if let Some(s) = app.try_state::<CoreState>().filter(|s| s.app.engine().is_ok()) {
                    api.prevent_close();
                    if s.app.stays_in_background() {
                        let _ = w.hide();
                    } else {
                        background::quit(app);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![background::idle_ms, rest::rest, journal::journal, core, stage_file, pick_files, clipboard_files, copy_text, pick_save, update_check, update_install, firewall_status, firewall_allow, tor_status, tor_bridges, tor_set_bridges, media_send, media_subscribe, capture::capture_sources, capture::capture_start, capture::capture_quality, capture::capture_stop, overlay::overlay_update, overlay::overlay_avatar, icon::app_icon])
        .run(context())
        .expect("erreur au lancement de l'appli");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_open() {
        for bad in ["file:///C:/Windows/System32/calc.exe", "ms-settings:", "javascript:alert(1)", "C:\\x.exe", "steam://run/1", ""] {
            assert!(open_external(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn bytes_survive_the_fallback_bridge() {
        assert_eq!(raw_bytes(&InvokeBody::Raw(vec![0, 255])).as_deref(), Some(&[0, 255][..]));
        assert_eq!(raw_bytes(&InvokeBody::Json(serde_json::json!([0, 255]))).as_deref(), Some(&[0, 255][..]));
        assert!(raw_bytes(&InvokeBody::Json(serde_json::json!([256]))).is_none());
        assert!(raw_bytes(&InvokeBody::Json(serde_json::json!({ "a": 1 }))).is_none());
    }

    #[test]
    fn names_are_decoded() {
        assert_eq!(percent_decode("photo%20d%27%C3%A9t%C3%A9.png"), "photo d'été.png");
        assert_eq!(percent_decode("100%"), "100%");
    }
}
