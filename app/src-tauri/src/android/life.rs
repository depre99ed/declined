//! Vie de l'appli sur un téléphone. Le cœur appartient au processus, pas à la fenêtre : il continue quand la
//! fenêtre est détruite et que seul le service tient l'appli, et peut démarrer sans elle.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use declined_core::app::App;
use declined_core::model::{AppPhase, CoreEvent};
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;

use super::pont;

struct Dirs {
    data: PathBuf,
    libs: PathBuf,
}

static DIRS: OnceLock<Dirs> = OnceLock::new();
static CORE: Mutex<Option<Arc<App>>> = Mutex::new(None);
/// L'appli est à l'écran.
static FRONT: AtomicBool = AtomicBool::new(false);
static IN_CALL: AtomicBool = AtomicBool::new(false);
/// Le coffre se ferme et le processus s'arrêtera ensuite.
static CLOSING: AtomicBool = AtomicBool::new(false);
/// Des événements n'ont pas été donnés à la page endormie : elle relira tout à son retour.
static MISSED: AtomicBool = AtomicBool::new(false);
/// Pour prévenir la page de son retour.
static HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();

pub fn prepare(data: PathBuf, libs: PathBuf) {
    let _ = DIRS.set(Dirs { data, libs });
    declined_core::disk::set_opener(Box::new(pont::document));
    declined_core::disk::set_decoder(Box::new(pont::image));
}

/// Dossier privé de l'appli, exclu des sauvegardes de Google et du transfert vers un autre téléphone.
pub fn data_dir() -> PathBuf {
    DIRS.get().map(|d| d.data.clone()).expect("préparé au lancement du processus")
}

/// Comment l'appli s'ouvre : 1 par empreinte, 0 sans rien demander, absent par mot de passe.
pub fn open_key() -> Option<u8> {
    std::fs::read(data_dir().join("data").join("open.key")).ok()?.first().copied()
}

/// Programmes livrés avec l'appli : le seul dossier d'où Android laisse lancer un programme.
pub fn libs_dir() -> PathBuf {
    DIRS.get().map(|d| d.libs.clone()).unwrap_or_default()
}

/// Le moteur asynchrone, commun au service et à la fenêtre.
pub fn runtime() -> tokio::runtime::Handle {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        crate::journal::install();
        let rt = crate::build_runtime();
        tauri::async_runtime::set(rt.handle().clone());
        rt
    })
    .handle()
    .clone()
}

pub fn core() -> Option<Arc<App>> {
    CORE.lock().unwrap().clone()
}

/// Le cœur, ouvert une seule fois par processus.
pub fn open_core() -> Result<Arc<App>, String> {
    let rt = runtime();
    let mut slot = CORE.lock().unwrap();
    if let Some(c) = &*slot {
        return Ok(c.clone());
    }
    let c = rt.block_on(App::open(data_dir(), env!("CARGO_PKG_VERSION"), crate::build_proof())).map_err(|e| e.0)?;
    let c = Arc::new(c);
    c.paths.strict.store(true, Relaxed);
    *c.sealer.lock().unwrap() = Some(Arc::new(super::sealer::seal));
    *slot = Some(c.clone());
    drop(slot);
    rt.spawn(watch(c.clone()));
    let (mut raw, me) = (c.subscribe_raw(), c.clone());
    rt.spawn(async move {
        loop {
            match raw.recv().await {
                Ok(v) if v["type"] == "notify" => {
                    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
                    notify(&me, text("title"), text("body"), text("channelId")).await;
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
    Ok(c)
}

/// Tauri recopie tout ce que le processus écrit (`println!`, message d'une panique) dans le journal d'Android,
/// lisible par un câble. Dans la version publiée, cela part au néant.
fn silence() {
    if cfg!(debug_assertions) {
        return;
    }
    // SAFETY: remplace les sorties 1 et 2 du processus, que rien d'autre n'utilise.
    unsafe {
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        if null >= 0 {
            libc::dup2(null, 1);
            libc::dup2(null, 2);
            libc::close(null);
        }
    }
}

/// La fenêtre est ouverte : la page peut être prévenue.
pub fn page_open(h: &tauri::AppHandle) {
    silence();
    let _ = HANDLE.set(h.clone());
    if let Some(c) = core() {
        protection(&c);
    }
    pont::ask("veiller", json!({}));
}

/// Appli quittée : elle se verrouille au bout du délai choisi. Le sommeil profond arrête cette attente ; le retour à
/// l'écran, lui, compare les heures (voir « devant »).
fn lock_later(core: Arc<App>) {
    static TURN: AtomicU32 = AtomicU32::new(0);
    let turn = TURN.fetch_add(1, Relaxed) + 1;
    let Some(d) = core.auto_lock_after() else { return };
    runtime().spawn(async move {
        tokio::time::sleep(d).await;
        while IN_CALL.load(Relaxed) {
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        if turn == TURN.load(Relaxed) && !FRONT.load(Relaxed) {
            let _ = core.soft_lock().await;
        }
    });
}

fn protection(core: &App) {
    core.capture_protected.store(pont::ask("protegee", json!({})).as_deref() == Some("true"), Relaxed);
}

/// Une page endormie ne reçoit que ce qui change son écran. Le reste s'accumulerait pour rien. Derrière l'écran verrouillé
/// de l'appli, même au premier plan, rien de lisible n'entre dans la mémoire de la page : elle relira tout à l'ouverture.
pub fn page_wants(e: &CoreEvent) -> bool {
    let wants = if veiled() {
        matches!(e, CoreEvent::AppPhase { .. }) || matches!(e, CoreEvent::CallIncoming { from_user_id, .. } if from_user_id.is_empty())
    } else {
        FRONT.load(Relaxed) || IN_CALL.load(Relaxed) || matches!(e, CoreEvent::AppPhase { .. } | CoreEvent::CallUpdated { .. } | CoreEvent::CallIncoming { .. })
    };
    if !wants {
        MISSED.store(true, Relaxed);
    }
    wants
}

fn veiled() -> bool {
    core().is_some_and(|c| c.is_veiled())
}

pub fn page_wants_raw() -> bool {
    let wants = !veiled() && (FRONT.load(Relaxed) || IN_CALL.load(Relaxed));
    if !wants {
        MISSED.store(true, Relaxed);
    }
    wants
}

async fn notify(core: &App, title: String, body: String, channel: String) {
    if !FRONT.load(Relaxed) || core.is_veiled() {
        let vibre = core.may_vibrate(true).await;
        pont::ask("notifier", json!({ "titre": title, "texte": body, "salon": channel, "vibre": vibre }));
    }
}

async fn ring(core: &App, dm: &str, from: &str) {
    let name = core.caller_name(from).await;
    let vibre = core.may_vibrate(false).await;
    pont::ask("sonnerie", json!({ "salon": dm, "nom": name, "devant": FRONT.load(Relaxed) && !core.is_veiled(), "vibre": vibre }));
}

/// Ce que le téléphone doit savoir de l'état du cœur.
async fn watch(core: Arc<App>) {
    let mut events = core.subscribe();
    tell_service(&core);
    loop {
        match events.recv().await {
            Ok(CoreEvent::Notify { title, body, channel_id }) => notify(&core, title, body, channel_id).await,
            Ok(CoreEvent::AppPhase { phase }) => {
                tell_service(&core);
                // Tout effacé, d'ici ou depuis un autre de mes appareils, fenêtre ouverte ou non.
                if phase == AppPhase::NoVault {
                    pont::ask("oublier", json!({}));
                    crate::tor::retire_from(data_dir(), core.clone());
                }
            }
            Ok(CoreEvent::CallIncoming { dm_id, from_user_id }) => {
                if from_user_id.is_empty() {
                    pont::ask("sonnerie_fin", json!({ "salon": dm_id }));
                } else {
                    ring(&core, &dm_id, &from_user_id).await;
                }
            }
            Ok(CoreEvent::CallUpdated { call }) => call_changed(call.is_some()),
            Ok(_) => {}
            // En retard : l'état final seul compte.
            // La fin d'un appel a pu se perdre : sans elle, le téléphone garderait son service et resterait éveillé.
            Err(RecvError::Lagged(_)) => {
                tell_service(&core);
                if core.phase_now() == AppPhase::NoVault {
                    pont::ask("oublier", json!({}));
                }
                let (on, rings) = core.calls_now().await;
                call_changed(on);
                if rings.is_empty() {
                    pont::ask("sonnerie_fin", json!({}));
                }
                for (dm, uid) in rings {
                    ring(&core, &dm, &uid).await;
                }
            }
            Err(RecvError::Closed) => return,
        }
    }
}

/// Service permanent : seulement si l'appli est ouverte (sinon elle ne peut rien recevoir) et que le réglage le veut.
static WAKING: AtomicBool = AtomicBool::new(false);

pub fn tell_service(core: &App) {
    // Relancée par Android sans fenêtre : le coffre n'est pas encore ouvert, et dire « non » arrêterait le service que
    // rien ne pourrait relancer depuis l'arrière-plan.
    if CLOSING.load(Relaxed) || WAKING.load(Relaxed) {
        return;
    }
    pont::ask("service", json!({ "oui": core.stays_in_background(), "ouverte": core.engine().is_ok() }));
}

pub fn call_changed(on: bool) {
    if IN_CALL.swap(on, Relaxed) != on {
        pont::ask("appel", json!({ "oui": on }));
        quiet_down();
    }
}

/// Écran éteint ou autre appli devant : réseau au ralenti, sauf en appel.
fn quiet_down() {
    if let Some(c) = core() {
        c.set_resting(!FRONT.load(Relaxed) && !IN_CALL.load(Relaxed));
    }
}

/// Trame encodée par la page : chiffrée puis envoyée.
pub fn frame_out(bytes: &[u8]) {
    let Some(eng) = core().and_then(|c| c.media_engine().ok()) else { return };
    if let Ok(mut hub) = eng.hub.lock() {
        hub.send(bytes, &runtime());
    }
}

fn since_boot() -> Option<(u64, u64)> {
    let s = pont::ask("depuis", json!({}))?;
    let (boot, ms) = s.split_once(' ')?;
    Some((boot.parse().ok()?, ms.parse().ok()?))
}

fn given_at() -> PathBuf {
    data_dir().join("data").join("open.when")
}

/// Le bon mot de passe vient d'être tapé.
pub fn password_given() {
    if let (Some((boot, ms)), true) = (since_boot(), open_key() == Some(1)) {
        let _ = std::fs::write(given_at(), format!("{boot} {ms}"));
    }
}

/// Une empreinte suffit-elle en ce moment ? Tout doute répond non.
pub fn finger_enough() -> bool {
    let (Ok(saved), Some((boot, now))) = (std::fs::read_to_string(given_at()), since_boot()) else { return false };
    declined_core::phone::password_is_recent(&saved, boot, now)
}

/// `stale` : la page a manqué des événements, elle doit tout relire.
fn ask_page(stale: bool) {
    use tauri::Emitter;
    if let Some(h) = HANDLE.get() {
        let _ = h.emit("phone-request", json!({ "stale": stale }));
    }
}

/// Après une commande de la page : ce qu'Android doit savoir.
pub fn after(app: &App, method: &str, done: bool, wiped: bool) {
    if method == "unlock" && done {
        password_given();
    }
    match method {
        "declineCall" => drop(pont::ask("sonnerie_fin", json!({}))),
        "unlock" | "autoUnlock" | "createIdentity" | "joinAccount" | "importBackup" | "updateSettings" | "applyPreset" | "setGhostMode" | "panic" | "lock" => {
            tell_service(app);
            app.set_resting(!FRONT.load(Relaxed));
        }
        _ => {}
    }
    if wiped {
        pont::ask("oublier", json!({}));
    } else if matches!(method, "unlock" | "applyPreset" | "setGhostMode") && done && open_key().is_none() {
        // Le mode fantôme coupe l'empreinte : sa clé part aussi. Pareil après le mot de passe de contrainte : ni clé ni notification ne doit dire qu'un autre compte existait.
        // Rien d'autre : une ouverture ordinaire passe par ici.
        pont::ask("oublier_cle", json!({}));
    }
}

/// Ce que dit Kotlin.
pub fn told(what: &str, arg: Value) {
    match what {
        "devant" => {
            let on = arg["oui"] == true;
            FRONT.store(on, Relaxed);
            if IN_CALL.load(Relaxed) {
                // Plus personne ne regarde l'écran : la page cesse de recevoir les vidéos des autres.
                use tauri::Emitter;
                if let Some(h) = HANDLE.get() {
                    let _ = h.emit("phone-front", on);
                }
            }
            let Some(core) = core() else { return };
            protection(&core);
            let away = Duration::from_millis(arg["absence"].as_u64().unwrap_or(0));
            if on && !IN_CALL.load(Relaxed) && core.auto_lock_after().is_some_and(|d| away >= d) && !core.veil() {
                let c = core.clone();
                runtime().spawn(async move { c.lock().await });
            }
            quiet_down();
            if !on {
                lock_later(core.clone());
            }
            if on && MISSED.swap(false, Relaxed) && core.engine().is_ok() && !core.is_veiled() {
                ask_page(true);
            }
        }
        // Écran éteint (si le réglage le veut), ou tuile « Verrouiller Declined » : le coffre se ferme et le processus
        // s'arrête, sa mémoire avec lui. Pas pendant un appel, sauf demande de la personne.
        "ecran_verrouille" | "tout_fermer" => {
            let asked = what == "tout_fermer";
            if let Some(c) = core().filter(|c| c.engine().is_ok() && (asked || c.locks_with_windows() && !IN_CALL.load(Relaxed))) {
                // Le service reste jusqu'au bout : sans lui, Android gèle l'appli avant que les clés soient parties.
                let dies = asked || !FRONT.load(Relaxed);
                CLOSING.store(dies, Relaxed);
                pont::ask("eveil", json!({}));
                runtime().spawn(async move {
                    let _ = tokio::time::timeout(Duration::from_secs(8), c.lock()).await;
                    pont::ask("vider_copie", json!({}));
                    pont::ask("effacer_notifications", json!({}));
                    if dies {
                        pont::ask("mourir", json!({}));
                    }
                });
            }
        }
        "reseau" => {
            if let Some(c) = core() {
                runtime().spawn(async move { c.network_changed().await });
            }
        }
        "compteur" => {
            let on = arg["oui"] == true;
            if let Some(c) = core() {
                runtime().spawn(async move { c.set_metered(on).await });
            }
        }
        "reveil" => {
            if let Some(c) = core() {
                runtime().spawn(async move { c.wake_up().await });
            }
        }
        // Une notification touchée pendant que l'appli est ouverte : la page lit ce qu'on lui demande.
        "demande" => ask_page(false),
        // Services d'accessibilité inconnus, ou écran filmé : mêmes alertes que sous Windows.
        "controle" | "enregistre" => {
            let found: Vec<String> = arg["noms"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(Into::into)).collect();
            let remote = what == "controle";
            if let Some(c) = core() {
                runtime().spawn_blocking(move || if remote { c.set_remote_control(found) } else { c.set_local_recorders(found) });
            }
        }
        "refuser" => {
            let dm = arg["salon"].clone();
            if let Some(c) = core() {
                runtime().spawn(async move { c.decline_from_shell(dm.as_str().unwrap_or_default()).await });
            }
        }
        // Fenêtre balayée pendant un appel : la page qui portait le micro n'existe plus.
        // Un appel téléphonique, ou une autre appli d'appel, prend le son : micro et voix en pause, puis rendus.
        "son_pris" => {
            use tauri::Emitter;
            if let Some(h) = HANDLE.get() {
                let _ = h.emit("phone-hold", arg["oui"] == true);
            }
        }
        "ecran_fini" => {
            use tauri::Emitter;
            if let Some(h) = HANDLE.get() {
                let _ = h.emit("phone-screen-end", ());
            }
        }
        "raccrocher" => {
            if let Some(c) = core() {
                runtime().spawn(async move { c.hang_up_from_shell().await });
            }
        }
        "verrouiller" => {
            if let Some(c) = core() {
                runtime().spawn(async move { c.lock().await });
            }
        }
        // Service relancé par Android, ou téléphone redémarré.
        "sans_fenetre" => {
            runtime().spawn(async move {
                WAKING.store(true, Relaxed);
                let Ok(c) = tokio::task::spawn_blocking(open_core).await.unwrap_or(Err(String::new())) else {
                    // Rien ne s'ouvre (disque plein, base abîmée) : ne pas laisser croire que l'appli est joignable.
                    WAKING.store(false, Relaxed);
                    pont::ask("service", json!({ "oui": false, "ouverte": false }));
                    pont::ask("a_ouvrir", json!({}));
                    return;
                };
                if c.wants_tor() {
                    let _ = crate::tor::start_quiet(&c, c.hides_tor());
                }
                // Une empreinte ne se demande pas sans fenêtre : seule l'ouverture sans mot de passe aboutit.
                let free = open_key() == Some(0);
                let opened = free && c.dispatch("autoUnlock", json!({})).await.is_ok();
                c.set_resting(true);
                WAKING.store(false, Relaxed);
                tell_service(&c);
                if !opened && c.phase_now() == AppPhase::Locked {
                    pont::ask("a_ouvrir", json!({}));
                }
            });
        }
        _ => {}
    }
}
