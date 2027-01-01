//! Point d'entrée de la coque : `dispatch(méthode, arguments)` — les noms sont ceux de
//! backend.ts. Les erreurs sont des chaînes : un code stable ou une phrase à afficher.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use declined_crypto::vault::{backup, duress, KdfParams, Stretched, Vault, VaultHeader};
use declined_crypto::Secret;
use declined_proto::extra::{parse_colour, NameLook, ServerProfile};
use declined_proto::wire::*;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::channel_log::{MsgOpKind, PollSpec, VoiceMeta};
use crate::engine::capsules::CapsuleBackup;
use crate::engine::forum::ForumTagInput;
use crate::engine::own::{AccountBackup, Erase};
use crate::engine::privacy::Backup;
use crate::engine::state::*;
use crate::engine::view::asset_ref;
use crate::engine::{guild::overwrites_to_wire, Engine, Origin, Paths};
use crate::guard::{self, Attempts, Drive, Duress, DuressPackage};
use crate::ids::child;
use crate::model::*;
use crate::personas::Persona;
use crate::server_state::ServerOpKind as Op;
use crate::store::{wipe_dir, Store};

/// Reçoit chaque trame de son ou d'image déchiffrée.
pub type MediaSink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

pub struct BlobStream {
    pub mime: String,
    pub total: u64,
    pub start: u64,
    pub data: Vec<u8>,
}

const PREFS_SEALED: &[u8] = b"declined-prefs-1\n";

pub struct App {
    dir: PathBuf,
    version: String,
    pub(crate) build: BuildProof,
    kdf: KdfParams,
    events: broadcast::Sender<CoreEvent>,
    /// Partagés avec la tâche qui efface tout quand un autre de mes appareils l'ordonne.
    engine: Arc<RwLock<Option<Arc<Engine>>>>,
    vault: Arc<Mutex<Option<Arc<Vault>>>>,
    /// Une seule ouverture, création ou restauration à la fois.
    gate: Arc<tokio::sync::Mutex<()>>,
    /// Un changement de réglage à la fois : chacun part des réglages et du moteur laissés par le précédent.
    settings_gate: tokio::sync::Mutex<()>,
    /// Tenu tant que le réseau se refait : il n'y a alors plus de moteur, les ordres attendent au lieu d'échouer.
    relaunching: tokio::sync::Mutex<()>,
    recorders: Mutex<Vec<String>>,
    remotes: Mutex<Vec<String>>,
    /// Clés USB branchées, suivies par la coque.
    drives: Mutex<Vec<Drive>>,
    /// Clé USB qui a ouvert le coffre : la retirer verrouille.
    usb: Arc<Mutex<Option<Secret<32>>>>,
    /// Réglages utiles avant déverrouillage (thème, raccourci de panique) : rien de personnel.
    pub(crate) prefs: Arc<Mutex<Value>>,
    tor: Mutex<Option<String>>,
    /// Fichiers que l'utilisateur a désignés (la coque active le contrôle).
    pub paths: Arc<Paths>,
    /// Panique demandée : aucune ouverture en cours ne doit aboutir.
    panicking: AtomicBool,
    /// Moteur en train de se verrouiller : la panique doit encore pouvoir s'en servir.
    closing: Arc<Mutex<Option<Arc<Engine>>>>,
    /// Le programme de l'équipe Tor est livré avec cette copie de l'appli. Sans lui, « cacher Tor » reste
    /// sans effet plutôt que de couper toute connexion.
    pub can_hide_tor: AtomicBool,
    pub sealer: Mutex<Option<Sealer>>,
    pub(crate) personas: Arc<RwLock<Vec<Arc<Persona>>>>,
    /// Réception des webhooks, si elle est ouverte : (port demandé, port réel, tâche).
    hooks: tokio::sync::Mutex<Option<(u16, u16, tokio::task::JoinHandle<()>)>>,
    pub(crate) persona_gate: tokio::sync::Mutex<()>,
    /// Événements des identités séparées, déjà traduits.
    pub(crate) raw: broadcast::Sender<Value>,
    /// Destinataire des sons et images reçus.
    sink: Mutex<Option<MediaSink>>,
    /// Téléphone : l'écran de l'appli est verrouillé, le cœur continue de recevoir (voir `phone.rs`).
    pub(crate) veiled: AtomicBool,
    /// La fenêtre est réellement exclue des captures. La coque le dit après l'avoir vérifié.
    pub capture_protected: AtomicBool,
    /// Ce que montre un appareil qui rejoint un compte, et de quoi l'arrêter.
    joining: Mutex<Option<LinkState>>,
    stop_join: tokio::sync::Notify,
}

const HEADER: &str = "vault.header";
/// De quoi ouvrir sans mot de passe, chiffré par Windows pour ce compte et ce PC. Absent par défaut.
const OPEN_KEY: &str = "open.key";

/// Protection de Windows liée au compte : `true` chiffre, `false` déchiffre. Donnée par la coque.
pub type Sealer = Arc<dyn Fn(bool, &[u8]) -> Option<Vec<u8>> + Send + Sync>;

fn get<T: DeserializeOwned>(a: &Value, k: &str) -> Res<T> {
    serde_json::from_value(a.get(k).cloned().unwrap_or(Value::Null)).map_err(|e| Fail(format!("argument {k} : {e}")))
}

/// `None` : champ absent ; `Some(None)` : explicitement vidé.
fn patch<T: DeserializeOwned>(a: &Value, k: &str) -> Res<Option<Option<T>>> {
    if a.get(k).is_none() { Ok(None) } else { Ok(Some(get(a, k)?)) }
}

fn ok<T: serde::Serialize>(v: T) -> Res<Value> {
    Ok(serde_json::to_value(v)?)
}

const MAIN_ONLY: &str = "Ajoute des amis et rejoins des serveurs depuis ton appareil principal : c'est lui que tes amis vérifient avec les mots.";
const DONE: Res<Value> = Ok(Value::Null);

impl App {
    pub async fn open(dir: PathBuf, version: &str, build: BuildProof) -> Res<App> {
        App::open_with(dir, version, build, KdfParams::DEFAULT).await
    }

    pub async fn open_with(dir: PathBuf, version: &str, build: BuildProof, kdf: KdfParams) -> Res<App> {
        let (events, _) = broadcast::channel(4096);
        // Restes d'un effacement ou d'un changement de mot de passe coupés net (panne de courant).
        for left in ["vault.gone", "old.header"] {
            let p = dir.join("data").join(left);
            if p.exists() && (left == "vault.gone" || dir.join("data").join(HEADER).exists()) {
                let _ = crate::store::overwrite_then_remove(&p);
            }
        }
        // Scellées par Windows : `unseal_prefs` les ouvrira. D'ici là, les réglages prudents d'en dessous.
        let prefs = std::fs::read(dir.join("prefs.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| {
            // Perdu ou abîmé alors qu'un compte existe : on ne sait plus si la personne voulait Tor. Rien ne sort avant
            // l'ouverture du coffre, qui a les vrais réglages.
            if dir.join("data").join(HEADER).exists() { json!({ "autoUpdate": false }) } else { json!({}) }
        });
        Ok(App {
            dir,
            version: version.into(),
            build,
            kdf,
            events,
            engine: Arc::default(),
            vault: Arc::default(),
            gate: Arc::default(),
            settings_gate: tokio::sync::Mutex::new(()),
            relaunching: tokio::sync::Mutex::new(()),
            recorders: Mutex::default(),
            remotes: Mutex::default(),
            drives: Mutex::default(),
            usb: Arc::default(),
            prefs: Arc::new(Mutex::new(prefs)),
            tor: Mutex::new(None),
            paths: Arc::default(),
            panicking: AtomicBool::new(false),
            closing: Arc::default(),
            can_hide_tor: AtomicBool::new(false),
            sealer: Mutex::new(None),
            personas: Arc::default(),
            hooks: tokio::sync::Mutex::new(None),
            persona_gate: tokio::sync::Mutex::new(()),
            raw: broadcast::channel(4096).0,
            sink: Mutex::new(None),
            veiled: AtomicBool::new(false),
            capture_protected: AtomicBool::new(cfg!(windows)),
            joining: Mutex::new(None),
            stop_join: tokio::sync::Notify::new(),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.events.subscribe()
    }

    pub fn subscribe_raw(&self) -> broadcast::Receiver<Value> {
        self.raw.subscribe()
    }

    /// Où remettre les sons et images reçus, quelle que soit l'identité en appel.
    pub fn set_media_sink(&self, sink: MediaSink) {
        *self.sink.lock().unwrap() = Some(sink.clone());
        for e in self.engines() {
            e.hub.lock().unwrap().sink = Some(sink.clone());
        }
    }

    /// Moteur en appel, sinon le principal.
    pub fn media_engine(&self) -> Res<Arc<Engine>> {
        self.engines().into_iter().find(|e| !e.hub.lock().unwrap().peers.is_empty()).map_or_else(|| self.engine(), Ok)
    }

    fn data(&self) -> PathBuf {
        self.dir.join("data")
    }

    pub fn engine(&self) -> Res<Arc<Engine>> {
        self.engine.read().unwrap().clone().ok_or("locked".into())
    }

    pub(crate) fn phase(&self) -> AppPhase {
        if self.engine.read().unwrap().is_some() {
            AppPhase::Unlocked
        } else if self.data().join(HEADER).exists() {
            AppPhase::Locked
        } else {
            AppPhase::NoVault
        }
    }

    pub(crate) fn emit_phase(&self) {
        let _ = self.events.send(CoreEvent::AppPhase { phase: self.shown_phase() });
    }

    pub fn panic_hotkey(&self) -> String {
        self.prefs.lock().unwrap()["panicHotkey"].as_str().unwrap_or("Ctrl+Alt+Shift+X").to_string()
    }

    /// Proxy HTTP local menant à Tor, fourni par la coque quand il est prêt.
    pub fn set_tor_proxy(&self, url: Option<String>) {
        *self.tor.lock().unwrap() = url;
    }

    /// L'affichage en jeu peut-il se montrer ? Déverrouillée, et hors du mode fantôme.
    pub fn allows_overlay(&self) -> bool {
        self.phase() == AppPhase::Unlocked && !self.prefs.lock().unwrap()["ghost"].as_bool().unwrap_or(false)
    }

    pub fn wants_tor(&self) -> bool {
        self.prefs.lock().unwrap()["torEnabled"].as_bool().unwrap_or(false)
    }

    /// Fermer la fenêtre ne ferme pas l'appli (jamais en mode fantôme).
    pub fn stays_in_background(&self) -> bool {
        self.phase() == AppPhase::Unlocked && self.prefs.lock().unwrap()["background"].as_bool().unwrap_or(true)
    }

    pub fn wants_autostart(&self) -> bool {
        self.prefs.lock().unwrap()["autostart"].as_bool().unwrap_or(false)
    }

    pub fn hides_tor(&self) -> bool {
        self.can_hide_tor.load(Ordering::Relaxed) && self.prefs.lock().unwrap()["hideTor"].as_bool().unwrap_or(true)
    }

    /// Chercher les mises à jour sans clic (connu avant le mot de passe : on les propose à ce moment).
    pub fn auto_update(&self) -> bool {
        self.phase() != AppPhase::NoVault && self.prefs.lock().unwrap()["autoUpdate"].as_bool().unwrap_or(true)
    }

    pub fn set_local_recorders(&self, found: Vec<String>) {
        {
            let mut r = self.recorders.lock().unwrap();
            if *r == found {
                return;
            }
            *r = found.clone();
        }
        if let Ok(e) = self.engine() {
            let mut st = e.st.blocking_lock();
            st.recorders = found;
            for u in st.call_peers() {
                st.send_presence(&u);
            }
            let status = self.security(&st);
            st.emit(CoreEvent::SecurityUpdated { status });
        }
    }

    /// Touche « appuyer pour parler » à surveiller en ce moment (en appel, réglage activé).
    /// `Err` : l'état est occupé, garder la réponse précédente.
    pub fn talk_key(&self) -> std::result::Result<Option<String>, ()> {
        for e in self.engines() {
            let st = e.st.try_lock().map_err(|_| ())?;
            let s = &st.settings;
            if st.voice.mine.is_some() && s.push_to_talk && !s.push_to_talk_key.is_empty() {
                return Ok(Some(s.push_to_talk_key.clone()));
            }
        }
        Ok(None)
    }

    /// Logiciels de contrôle à distance ouverts.
    pub fn set_remote_control(&self, found: Vec<String>) {
        if std::mem::replace(&mut *self.remotes.lock().unwrap(), found.clone()) == found {
            return;
        }
        if let Ok(e) = self.engine() {
            let st = e.st.blocking_lock();
            st.emit(CoreEvent::SecurityUpdated { status: self.security(&st) });
        }
    }

    /// Clés USB branchées. `true` : celle qui a ouvert le coffre vient d'être retirée, il faut verrouiller.
    pub fn set_drives(&self, drives: Vec<Drive>) -> bool {
        if std::mem::replace(&mut *self.drives.lock().unwrap(), drives.clone()) == drives {
            return false;
        }
        if self.phase() == AppPhase::Locked {
            self.emit_phase(); // l'écran de verrouillage montre si la clé est là
        }
        let usb = self.usb.lock().unwrap();
        self.phase() == AppPhase::Unlocked && usb.as_ref().is_some_and(|k| !guard::usb_keys(&drives).contains(k))
    }

    /// Windows se verrouille ou s'endort : faut-il suivre ?
    pub fn locks_with_windows(&self) -> bool {
        self.phase() == AppPhase::Unlocked && self.prefs.lock().unwrap()["lockWithWindows"].as_bool().unwrap_or(true)
    }

    fn header(&self) -> Res<VaultHeader> {
        Ok(VaultHeader::from_bytes(&std::fs::read(self.data().join(HEADER))?)?)
    }

    fn state(&self) -> AppState {
        let official = declined_crypto::release::embedded_public_key().is_some() && crate::engine::check_build(&self.build);
        let needs = self.header().is_ok_and(|h| h.needs_key);
        let usb_key = if !needs { "none" } else if guard::right_usb_key(&self.data(), &self.drives.lock().unwrap()) { "present" } else { "missing" };
        let retry_at = Some(Attempts::load(&guard::attempts_path(&self.data())).retry_at).filter(|t| *t > now_ms() && self.shown_phase() == AppPhase::Locked);
        AppState { phase: self.shown_phase(), version: self.version.clone(), official, usb_key: usb_key.into(), asks_password: !self.data().join(OPEN_KEY).exists(), retry_at }
    }

    fn security(&self, st: &State) -> SecurityStatus {
        SecurityStatus {
            capture_protection: self.capture_protected.load(Ordering::Relaxed),
            recording_software: self.recorders.lock().unwrap().clone(),
            official: st.official,
            fingerprint: st.fingerprint().to_string(),
            vault_params: format!("Argon2id, {} Mo, {} passes", self.kdf.m_kib / 1024, self.kdf.t),
            last_backup_at: st.last_backup,
            remote_control: self.remotes.lock().unwrap().clone(),
        }
    }

    // ------------------------------------------------------------ coffre

    /// `keep` : pour un compte neuf, cacher son adresse comme avant (Tor, son déguisement, relais).
    async fn launch(&self, vault: Arc<Vault>, origin: Origin, keep: Option<(bool, bool, bool)>) -> Res<()> {
        self.not_panicking()?;
        let (data, build, events) = (self.data(), self.build.clone(), self.events.clone());
        let v = vault.clone();
        let (st, secret) = tokio::task::spawn_blocking(move || {
            let store = Store::open(&data, v)?;
            let (mut st, secret) = State::open(store, origin, build, events)?;
            if let Some(k) = keep {
                (st.settings.tor_enabled, st.settings.hide_tor, st.settings.relay_calls) = k;
                st.store.put("settings", &serde_json::to_string(&st.settings)?)?;
            }
            Ok::<_, Fail>((st, secret))
        })
        .await
        .map_err(|e| Fail(e.to_string()))??;
        self.remember_prefs(&st.settings);
        let tor = if st.settings.tor_enabled {
            // Tor demandé mais pas prêt : on ne se connecte surtout pas en direct.
            Some(self.tor.lock().unwrap().clone().unwrap_or_else(|| "http://127.0.0.1:9".into()))
        } else {
            None
        };
        let eng = Engine::start(self.data(), st, secret, tor, self.paths.clone()).await?;
        let recorders = self.recorders.lock().unwrap().clone();
        eng.st.lock().await.recorders = recorders;
        eng.hub.lock().unwrap().sink = self.sink.lock().unwrap().clone();
        *self.vault.lock().unwrap() = Some(vault.clone());
        *self.engine.write().unwrap() = Some(eng.clone());
        self.open_personas(&eng, &vault).await?;
        self.watch_erase(&eng).await;
        // Port déjà pris : le compte s'ouvre quand même, et la page des webhooks le dit.
        let _ = self.sync_hooks().await;
        self.emit_phase();
        Ok(())
    }

    /// Ouvre ou ferme la réception des webhooks selon les réglages. Rend le port, si elle est ouverte. Verrouillée,
    /// l'appli répond « verrouillé » : aucun compte n'est plus là pour écrire.
    async fn sync_hooks(&self) -> Res<Option<u16>> {
        let want = {
            let e = self.engine()?;
            let st = e.st.lock().await;
            (st.settings.webhooks_local && !st.settings.ghost_mode).then_some(st.settings.webhook_port)
        };
        let mut open = self.hooks.lock().await;
        if let Some((asked, real, task)) = open.as_ref() {
            if Some(*asked) == want && !task.is_finished() {
                return Ok(Some(*real));
            }
        }
        if let Some((_, _, task)) = open.take() {
            task.abort();
            let _ = task.await; // le port est rendu avant d'être redemandé
        }
        let Some(port) = want else { return Ok(None) };
        let (main, apart) = (self.engine.clone(), self.personas.clone());
        let engines: crate::hook_http::Engines = Arc::new(move || {
            let Some(e) = main.read().unwrap().clone() else { return Vec::new() };
            std::iter::once(e).chain(apart.read().unwrap().iter().map(|p| p.engine.clone())).collect()
        });
        let (real, task) = crate::hook_http::listen(port, engines).await.map_err(|_| Fail(format!("Le port {port} est déjà pris sur ce PC. Choisis-en un autre.")))?;
        *open = Some((port, real, task));
        Ok(Some(real))
    }

    /// Appareil retiré, ou panique depuis un autre de mes appareils : tout disparaît d'ici, sans rien demander.
    /// Sur une tâche à part : elle doit aller au bout même si plus personne n'attend.
    async fn watch_erase(&self, eng: &Arc<Engine>) {
        let erased = eng.st.lock().await.erased.clone();
        let (weak, data, dir, events) = (Arc::downgrade(eng), self.data(), self.dir.clone(), self.events.clone());
        let (engine, vault, usb, prefs, personas) = (self.engine.clone(), self.vault.clone(), self.usb.clone(), self.prefs.clone(), self.personas.clone());
        tokio::spawn(async move {
            let why = loop {
                // Le moteur s'arrête (verrouillage) : cette tâche aussi.
                if tokio::time::timeout(std::time::Duration::from_secs(5), erased.notified()).await.is_err() && weak.strong_count() == 0 {
                    return;
                }
                let Some(e) = weak.upgrade() else { return };
                let why = e.st.lock().await.erase;
                if let Some(why) = why {
                    break (e, why);
                }
            };
            let (e, why) = why;
            // Laisse partir l'accusé : l'autre saura que c'est fait.
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            *vault.lock().unwrap() = None;
            *usb.lock().unwrap() = None;
            let mine = engine.write().unwrap().take_if(|x| Arc::ptr_eq(x, &e)).is_some();
            if !mine {
                return; // déjà verrouillé ou effacé ; au prochain déverrouillage, l'ordre reviendra
            }
            // La clé de tout le reste d'abord.
            let header = data.join(HEADER);
            let _ = tokio::task::spawn_blocking(move || {
                let gone = header.with_extension("gone");
                std::fs::rename(&header, &gone).and_then(|_| crate::store::overwrite_then_remove(&gone))
            })
            .await;
            let apart = std::mem::take(&mut *personas.write().unwrap());
            for p in apart {
                let _ = p.engine.clone().panic().await;
            }
            let r = if why == Erase::Panic { e.clone().panic().await } else { e.erase_here().await };
            if let Err(x) = r {
                tracing::error!("effacement : {x}");
            }
            let _ = std::fs::remove_file(dir.join("prefs.json"));
            *prefs.lock().unwrap() = json!({});
            let _ = events.send(CoreEvent::AppPhase { phase: AppPhase::NoVault });
        });
    }

    // ------------------------------------------------------------ rejoindre un compte existant

    fn show_join(&self, s: Option<LinkState>) {
        *self.joining.lock().unwrap() = s.clone();
        let _ = self.events.send(CoreEvent::DeviceLink { link: s });
    }

    /// Cet appareil devient un appareil ajouté du compte montré par le code. Rien n'est écrit avant d'avoir
    /// tout reçu ; si le coffre ne peut pas être créé, l'appareil principal annule de son côté.
    /// Rejoindre ce compte demande Tor (voir `engine::link::needs_tor`).
    pub fn join_needs_tor(&self, code: &str) -> bool {
        crate::engine::link::needs_tor(code)
    }

    async fn join_account(&self, code: String, name: String, password: String) -> Res<()> {
        Self::check_password(&password)?;
        if self.phase() != AppPhase::NoVault {
            return Err("Une identité existe déjà sur cet appareil.".into());
        }
        let tor = self.tor.lock().unwrap().clone();
        let tor = if self.wants_tor() { tor.or_else(|| Some("http://127.0.0.1:9".into())) } else { tor.filter(|_| crate::engine::link::needs_tor(&code)) };
        let r = async {
            let (joined, thanks) = tokio::select! {
                r = crate::engine::link::join(&code, &name, tor, |s| self.show_join(Some(s))) => r?,
                _ = self.stop_join.notified() => return Err("annulé".into()),
            };
            self.create(password, Origin::Linked(Box::new(joined))).await?;
            if let Err(x) = thanks.say().await {
                // Il a peut-être tout reçu, peut-être pas. Lui seul le sait : s'il a annulé, il ordonnera à
                // cet appareil de s'effacer dès qu'ils se parleront.
                tracing::warn!("fin de l'ajout : {x}");
            }
            Ok(())
        }
        .await;
        match &r {
            Ok(()) => self.show_join(None),
            Err(Fail(x)) => self.show_join(Some(LinkState { phase: "failed".into(), name: String::new(), words: Vec::new(), progress: 0.0, error: Some(x.clone()) })),
        }
        r
    }

    fn not_panicking(&self) -> Res<()> {
        if self.panicking.load(Ordering::SeqCst) { Err("effacement en cours".into()) } else { Ok(()) }
    }

    fn check_password(p: &str) -> Res<()> {
        if p.chars().count() < 8 { Err("Le mot de passe doit faire au moins 8 caractères.".into()) } else { Ok(()) }
    }

    async fn create(&self, password: String, origin: Origin) -> Res<()> {
        Self::check_password(&password)?;
        let _g = self.gate.lock().await;
        if self.phase() != AppPhase::NoVault {
            return Err("Une identité existe déjà sur ce PC.".into());
        }
        let data = self.data();
        // Reste d'une création interrompue : sans en-tête, ces données sont illisibles.
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data)?;
        let kdf = self.kdf;
        let (vault, header) = tokio::task::spawn_blocking(move || Vault::create_with_params(&password, kdf)).await.map_err(|e| Fail(e.to_string()))??;
        self.not_panicking()?;
        write_atomic(&data.join(HEADER), &header.to_bytes())?;
        *self.usb.lock().unwrap() = None;
        if let Err(e) = self.launch(Arc::new(vault), origin, None).await {
            let _ = wipe_dir(&data);
            return Err(e);
        }
        self.write_duress(&self.engine()?).await
    }

    async fn unlock(&self, password: String) -> Res<()> {
        if self.is_veiled() {
            if self.lift_veil(&password).await? {
                return Ok(());
            }
            // Mauvais mot de passe : verrouillage complet, puis le chemin ordinaire et ses protections
            // (essais comptés, mot de passe de contrainte).
            self.lock().await?;
        }
        let _g = self.gate.lock().await;
        match self.phase() {
            AppPhase::Unlocked => return Ok(()),
            AppPhase::NoVault => return Err("aucune identité sur ce PC".into()),
            AppPhase::Locked => {}
        }
        let attempts = guard::attempts_path(&self.data());
        // Sans la bonne clé USB, même le bon mot de passe échoue : cet essai ne dit rien, il ne compte pas.
        let possible = !self.header()?.needs_key || guard::right_usb_key(&self.data(), &self.drives.lock().unwrap());
        let before = Attempts::load(&attempts);
        let tried = Attempts::begin(&attempts)?;
        let s = self.stretch(password.clone()).await?;
        match self.try_open(&s) {
            Ok((vault, key)) => {
                let _ = std::fs::remove_file(&attempts);
                *self.usb.lock().unwrap() = key;
                self.launch(Arc::new(vault), Origin::Existing, None).await
            }
            Err(e) => {
                let alt = std::fs::read(guard::alt_path(&self.data())).unwrap_or_default();
                if let Ok(p) = duress::open(&alt, &s) {
                    return self.under_duress(password, postcard::from_bytes(&p)?).await;
                }
                if !possible {
                    before.put_back(&attempts);
                    return Err("usb_missing".into());
                }
                if tried.count >= guard::WIPE_AFTER && self.prefs.lock().unwrap()["wipeAfterErrors"].as_bool() == Some(true) {
                    self.erase_all().await;
                    self.forget_prefs();
                    self.emit_phase();
                    return Err("wiped".into());
                }
                Err(e)
            }
        }
    }

    // ------------------------------------------------------------ ouverture sans mot de passe

    fn seal(&self, on: bool, b: &[u8]) -> Res<Vec<u8>> {
        let f = self.sealer.lock().unwrap().clone().ok_or(Fail::from("Indisponible sur cet appareil."))?;
        f(on, b).ok_or(if cfg!(windows) { "Windows a refusé de protéger la clé." } else { "Le téléphone n'a pas ouvert la clé." }.into())
    }

    fn save_open_key(&self, s: &Stretched) -> Res<()> {
        write_atomic(&self.data().join(OPEN_KEY), &self.seal(true, s.expose())?)
    }

    fn forget_open_key(&self) -> Res<()> {
        match std::fs::remove_file(self.data().join(OPEN_KEY)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// Au lancement, si le mot de passe n'est plus demandé. Une clé USB demandée le reste.
    async fn auto_unlock(&self) -> Res<()> {
        let _g = self.gate.lock().await;
        if self.shown_phase() != AppPhase::Locked {
            return Ok(());
        }
        let raw = std::fs::read(self.data().join(OPEN_KEY)).map_err(|_| Fail::from("wrong_password"))?;
        let mut plain = self.seal(false, &raw)?;
        let s = Stretched::from_slice(&plain).map_err(|_| Fail::from("wrong_password"));
        plain.fill(0);
        std::hint::black_box(&plain);
        let s = s?;
        match self.try_open(&s) {
            Ok(_) if self.is_veiled() => {
                self.unveil();
                Ok(())
            }
            Ok((vault, key)) => {
                *self.usb.lock().unwrap() = key;
                self.launch(Arc::new(vault), Origin::Existing, None).await
            }
            Err(e) => {
                if e.0 == "wrong_password" {
                    let _ = self.forget_open_key();
                }
                Err(e)
            }
        }
    }

    pub(crate) async fn stretch(&self, password: String) -> Res<Stretched> {
        let header = self.header()?;
        Ok(tokio::task::spawn_blocking(move || header.stretch(&password)).await.map_err(|e| Fail(e.to_string()))??)
    }

    /// Ouvre avec le mot de passe et, si le coffre la demande, une des clés USB branchées (rendue).
    pub(crate) fn try_open(&self, s: &Stretched) -> Res<(Vault, Option<Secret<32>>)> {
        let header = self.header()?;
        if !header.needs_key {
            return Vault::unlock_with(&header, s, None).map(|v| (v, None)).map_err(|_| "wrong_password".into());
        }
        let keys = guard::usb_keys(&self.drives.lock().unwrap());
        if keys.is_empty() {
            return Err("usb_missing".into());
        }
        keys.into_iter().find_map(|k| Vault::unlock_with(&header, s, Some(&k)).ok().map(|v| (v, Some(k)))).ok_or("wrong_password".into())
    }

    // ------------------------------------------------------------ mot de passe de contrainte

    /// Prépare ce qu'il faudrait pour tout effacer sans le vrai mot de passe. Refait à chaque
    /// verrouillage : les ordres couvrent ainsi tout ce qui a été écrit.
    pub async fn refresh_duress(&self) -> Res<()> {
        let _g = self.gate.lock().await;
        self.write_duress(&self.engine()?).await
    }

    /// `gate` est déjà pris par l'appelant.
    async fn write_duress(&self, e: &Arc<Engine>) -> Res<()> {
        let all: Vec<_> = std::iter::once(e.clone()).chain(self.personas.read().unwrap().iter().map(|p| p.engine.clone())).collect();
        write_duress_to(&guard::alt_path(&self.data()), &all).await
    }

    /// Mot de passe de contrainte saisi : le vrai compte disparaît ici, l'ordre part chez les amis, et
    /// un compte neuf et vide s'ouvre avec ce mot de passe.
    async fn under_duress(&self, password: String, p: DuressPackage) -> Res<()> {
        // Tor était actif : il le reste. Sinon mon adresse joindrait d'un coup tous mes contacts, en clair.
        let tor = {
            let p = self.prefs.lock().unwrap();
            (p["torEnabled"].as_bool().unwrap_or(false), p["hideTor"].as_bool().unwrap_or(true), p["relayCalls"].as_bool().unwrap_or(false))
        };
        self.erase_all().await;
        self.forget_prefs();
        let (vault, header) = {
            let kdf = self.kdf;
            tokio::task::spawn_blocking(move || Vault::create_with_params(&password, kdf)).await.map_err(|e| Fail(e.to_string()))??
        };
        let data = self.data();
        std::fs::create_dir_all(&data)?;
        write_atomic(&data.join(HEADER), &header.to_bytes())?;
        *self.usb.lock().unwrap() = None;
        self.launch(Arc::new(vault), Origin::New { username: p.username, display_name: p.display_name }, Some(tor)).await?;
        let e = self.engine()?;
        self.write_duress(&e).await?;
        for (secret, orders) in p.accounts {
            tokio::spawn(e.clone().send_orders(secret, orders));
        }
        Ok(())
    }

    /// Ce qui se trouve hors du dossier du coffre. (Le dossier de Tor : la coque s'en charge, une fois les
    /// derniers ordres partis.)
    fn forget_prefs(&self) {
        let _ = std::fs::remove_file(self.dir.join("prefs.json"));
        *self.prefs.lock().unwrap() = json!({});
    }

    /// Efface sans jamais s'arrêter en route. L'en-tête (la seule clé) part le premier : un fichier encore
    /// tenu par un autre programme est de toute façon illisible.
    async fn erase_all(&self) {
        for _ in 0..8 {
            if self.erase(None).await.is_ok() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
        tracing::error!("effacement : des fichiers résistent");
    }

    /// L'ancien en-tête (ouvrable avec l'ancien mot de passe) est écrasé, pas seulement remplacé.
    fn replace_header(&self, new: &[u8]) -> Res<()> {
        let (p, old) = (self.data().join(HEADER), self.data().join("old.header"));
        let _ = std::fs::remove_file(&old);
        let linked = std::fs::hard_link(&p, &old).is_ok();
        write_atomic(&p, new)?;
        // L'ancien n'est détruit qu'une fois le nouveau relu sur le disque.
        VaultHeader::from_bytes(&std::fs::read(&p)?)?;
        if linked {
            crate::store::overwrite_then_remove(&old)?;
        }
        Ok(())
    }

    /// Vérifie le mot de passe actuel et le rend étiré.
    async fn check(&self, password: String) -> Res<Stretched> {
        let s = self.stretch(password).await?;
        self.try_open(&s)?;
        Ok(s)
    }

    pub(crate) fn vault(&self) -> Res<Arc<Vault>> {
        self.vault.lock().unwrap().clone().ok_or("locked".into())
    }

    pub async fn lock(&self) -> Res<()> {
        let g = self.gate.clone().lock_owned().await;
        let eng = self.engine.write().unwrap().take();
        self.veiled.store(false, Ordering::SeqCst);
        *self.closing.lock().unwrap() = eng.clone();
        *self.vault.lock().unwrap() = None;
        *self.usb.lock().unwrap() = None;
        let personas = std::mem::take(&mut *self.personas.write().unwrap());
        self.emit_phase();
        let Some(main) = eng else { return Ok(()) };
        let (closing, alt) = (self.closing.clone(), guard::alt_path(&self.data()));
        // Sur une tâche à part : la coque peut cesser d'attendre (mise en veille), le verrouillage va au bout.
        let done = tokio::spawn(async move {
            let all = std::iter::once(main).chain(personas.iter().map(|p| p.engine.clone())).collect();
            drop(personas);
            let nets = shut(Some(&alt), all).await;
            *closing.lock().unwrap() = None;
            // Les clés ont quitté la mémoire. Le réseau finit de se fermer sans faire attendre personne ; une
            // réouverture, elle, l'attend.
            tokio::spawn(async move {
                nets.join_all().await;
                drop(g);
            });
        });
        done.await.map_err(|e| Fail(e.to_string()))
    }

    /// Bouton panique. Fonctionne aussi verrouillé (l'effacement local, sans prévenir les
    /// autres : sans mot de passe, il n'y a pas de clé pour signer l'ordre).
    pub async fn panic(&self) -> Res<()> {
        self.panicking.store(true, Ordering::SeqCst);
        self.veiled.store(false, Ordering::SeqCst);
        let eng = self.engine.write().unwrap().take().or_else(|| self.closing.lock().unwrap().take());
        *self.vault.lock().unwrap() = None;
        // La clé de tout le reste d'abord : si le PC est débranché l'instant d'après, plus rien ne se lit.
        let header = self.data().join(HEADER);
        let _ = tokio::task::spawn_blocking(move || {
            let gone = header.with_extension("gone");
            std::fs::rename(&header, &gone).and_then(|_| crate::store::overwrite_then_remove(&gone))
        })
        .await;
        let personas = std::mem::take(&mut *self.personas.write().unwrap());
        let mut wiping = tokio::task::JoinSet::new();
        for p in personas {
            wiping.spawn(p.engine.clone().panic());
        }
        wiping.join_all().await;
        let mut r = self.erase(eng).await;
        self.emit_phase();
        {
            // Une ouverture ou un verrouillage était peut-être en cours : on attend sa fin et on
            // efface ce qu'il a pu laisser.
            let _g = self.gate.lock().await;
            let late = self.engine.write().unwrap().take();
            *self.vault.lock().unwrap() = None;
            if late.is_some() || self.data().exists() {
                r = self.erase(late).await;
            }
            self.forget_prefs();
            self.panicking.store(false, Ordering::SeqCst);
        }
        self.emit_phase();
        r
    }

    async fn erase(&self, eng: Option<Arc<Engine>>) -> Res<()> {
        match eng {
            Some(e) => e.panic().await,
            None => {
                let d = self.data();
                tokio::task::spawn_blocking(move || wipe_dir(&d)).await.map_err(|e| Fail(e.to_string()))?.map_err(Fail::from)
            }
        }
    }

    /// Message court à l'écran, venu de la coque.
    pub fn toast(&self, level: &str, text: &str) {
        let _ = self.events.send(CoreEvent::Toast { level: level.into(), text: text.into() });
    }

    /// À appeler dès que la coque a donné de quoi desceller. Scellées ailleurs (autre PC, autre session) : on reste prudent.
    pub fn unseal_prefs(&self) {
        let Ok(b) = std::fs::read(self.dir.join("prefs.json")) else { return };
        let Some(s) = b.strip_prefix(PREFS_SEALED) else { return };
        if let Some(v) = self.seal(false, s).ok().and_then(|p| serde_json::from_slice(&p).ok()) {
            *self.prefs.lock().unwrap() = v;
        }
    }

    fn remember_prefs(&self, s: &Settings) {
        let v = json!({ "theme": s.theme, "fontScale": s.font_scale, "panicHotkey": s.panic_hotkey, "torEnabled": s.tor_enabled, "hideTor": s.hide_tor, "relayCalls": s.relay_calls, "autoUpdate": s.auto_update, "lockWithWindows": s.lock_with_windows, "wipeAfterErrors": s.wipe_after_errors, "background": s.close_to_tray && !s.ghost_mode, "autostart": s.autostart, "ghost": s.ghost_mode, "autoLockMinutes": s.auto_lock_minutes, "vibrations": s.vibrations });
        *self.prefs.lock().unwrap() = v.clone();
        let plain = v.to_string().into_bytes();
        // Ces choix (Tor, mode fantôme, effacement après erreurs) en disent long sur la personne. Windows les scelle pour sa
        // session : le dossier copié ailleurs ne dit rien. Sur Android, le stockage privé de l'appli est déjà chiffré.
        let bytes = if cfg!(windows) { self.seal(true, &plain).map_or(plain, |s| [PREFS_SEALED, &s].concat()) } else { plain };
        if let Err(e) = write_atomic(&self.dir.join("prefs.json"), &bytes) {
            tracing::error!("préférences de l'écran verrouillé : {e}");
        }
    }

    pub fn read_blob(&self, path: &str, range: Option<&str>) -> Res<BlobStream> {
        if self.is_veiled() {
            return Err("locked".into());
        }
        let mut last = Err("locked".into());
        for e in self.engines() {
            last = e.read_blob(path, range);
            if last.is_ok() {
                break;
            }
        }
        last
    }

    /// Contenu collé : gardé en mémoire seulement, jusqu'à l'envoi.
    pub fn stage(&self, name: &str, bytes: Vec<u8>) -> Res<String> {
        let e = self.engine()?;
        let mut s = e.staged.lock().unwrap();
        if s.len() >= 20 {
            s.clear();
        }
        let id = format!("staged:{}", hex::encode(declined_crypto::random_id()));
        s.insert(id.clone(), (name.into(), bytes));
        Ok(id)
    }

    // ------------------------------------------------------------ commandes

    pub async fn dispatch(&self, method: &str, a: Value) -> Res<Value> {
        // Les réglages se changent un par un : un deuxième appui attend que le premier soit allé au bout.
        let _one = match method {
            "updateSettings" | "applyPreset" | "setGhostMode" => Some(self.settings_gate.lock().await),
            _ => None,
        };
        // Réseau en train de se refaire : on attend. Verrouiller et effacer, eux, n'attendent jamais.
        if !matches!(method, "lock" | "panic" | "softLock") {
            drop(self.relaunching.lock().await);
        }
        // Avant déverrouillage.
        match method {
            "getAppState" => {
                return ok(self.state());
            }
            "createIdentity" => {
                self.create(get(&a, "password")?, Origin::New { username: get(&a, "username")?, display_name: get(&a, "displayName")? }).await?;
                return ok(self.engine()?.st.lock().await.view_me());
            }
            "importBackup" => {
                let (path, bp): (String, String) = (get(&a, "path")?, get(&a, "backupPassword")?);
                let new: String = get(&a, "newPassword")?;
                Self::check_password(&new)?;
                self.paths.check(Path::new(&path))?;
                let Opened { backup: mut b, cues, mine, capsules, stickers, account } = open_backup(path, bp).await?;
                let personas = std::mem::take(&mut b.personas);
                self.create(new, Origin::Backup(Box::new(b))).await?;
                self.restore_personas(personas).await?;
                {
                    let e = self.engine()?;
                    let st = e.st.lock().await;
                    for (cue, name, bytes) in cues {
                        let _ = st.set_cue(&cue, &name, &bytes); // un son illisible n'empêche pas de retrouver son compte
                    }
                    for (id, s) in mine.sounds.into_iter().take(crate::engine::sounds::MAX_MY_SOUNDS) {
                        if crate::engine::sounds::is_sound(&s.bytes) && crate::ids::valid_hex(&id, 64) {
                            let _ = st.store.put_record("mysound", &id, &s);
                        }
                    }
                }
                for (e, list) in self.engines().into_iter().zip(capsules) {
                    e.st.lock().await.import_capsules(list)?;
                }
                self.engine()?.st.lock().await.restore_stickers(stickers);
                {
                    let e = self.engine()?;
                    let mut st = e.st.lock().await;
                    let extra = mine.extra.checked();
                    if extra != st.my_extra {
                        st.my_extra = extra;
                        st.refresh_card()?;
                    }
                    if let Some(a) = account {
                        st.restore_account(a)?;
                    }
                }
                return ok(self.engine()?.st.lock().await.view_me());
            }
            "joinAccount" => {
                self.join_account(get(&a, "code")?, get(&a, "deviceName")?, get(&a, "password")?).await?;
                return ok(self.engine()?.st.lock().await.view_me());
            }
            "cancelJoin" => {
                self.stop_join.notify_waiters();
                self.show_join(None);
                return DONE;
            }
            "getDeviceLink" => {
                let mine = self.engine().ok().and_then(|e| e.link_view());
                return ok(mine.or_else(|| self.joining.lock().unwrap().clone()));
            }
            "unlock" => return self.unlock(get(&a, "password")?).await.map(|_| Value::Null),
            "autoUnlock" => return self.auto_unlock().await.map(|_| Value::Null),
            "lock" => return self.lock().await.map(|_| Value::Null),
            "panic" => return self.panic().await.map(|_| Value::Null),
            "softLock" => return self.soft_lock().await.map(|_| Value::Null),
            "getSettings" if self.engine().is_err() || self.is_veiled() => {
                // De quoi afficher l'écran de verrouillage au bon thème.
                let mut v = serde_json::to_value(Settings::default())?;
                if let (Some(o), Some(p)) = (v.as_object_mut(), self.prefs.lock().unwrap().as_object()) {
                    o.extend(p.clone());
                }
                return Ok(v);
            }
            _ => {}
        }
        if self.is_veiled() {
            return Err("locked".into());
        }
        let e = self.engine()?;
        let mut a = a;
        // Le mode fantôme protège aussi contre qui ouvre ce PC : le mot de passe est de nouveau demandé.
        if method == "setGhostMode" && a["on"] == true || method == "applyPreset" && a["preset"] == "ghost" {
            self.forget_open_key()?;
        }
        match method {
            // Tous mes serveurs, identités séparées comprises.
            "getServerFolders" => return self.server_folders(&e, None).await,
            "setServerFolders" => return self.server_folders(&e, Some(get(&a, "folders")?)).await,
            "reorderServers" => a = json!({ "serverIds": self.full_order(get(&a, "serverIds")?).await }),
            _ => {}
        }
        match self.with_personas(&e, method, &a).await? {
            Some(v) => Ok(v),
            None => self.on_engine(e, method, a).await,
        }
    }

    /// Une commande sur un moteur précis (le principal ou une identité séparée).
    pub(crate) async fn on_engine(&self, e: Arc<Engine>, method: &str, a: Value) -> Res<Value> {
        // Opérations longues ou réseau : sans garder l'état verrouillé.
        match method {
            "setAskPassword" => {
                let _g = self.gate.lock().await;
                self.engine()?; // verrouillé pendant l'attente
                if get::<bool>(&a, "ask")? {
                    self.forget_open_key()?;
                } else {
                    let s = self.stretch(get(&a, "password")?).await?;
                    self.try_open(&s)?;
                    self.save_open_key(&s)?;
                }
                return DONE;
            }
            "changePassword" => {
                let _g = self.gate.lock().await;
                self.engine()?; // verrouillé pendant l'attente
                let next: String = get(&a, "next")?;
                Self::check_password(&next)?;
                self.check(get(&a, "current")?).await?;
                let s = self.stretch(next).await?;
                if duress::open(&std::fs::read(guard::alt_path(&self.data())).unwrap_or_default(), &s).is_ok() {
                    return Err("same_password".into());
                }
                let h = self.vault()?.rewrap(&self.header()?, &s, self.usb.lock().unwrap().as_ref())?;
                self.replace_header(&h.to_bytes())?;
                if self.data().join(OPEN_KEY).exists() {
                    self.save_open_key(&s)?;
                }
                return DONE;
            }
            "getProtection" => {
                let st = e.st.lock().await;
                let set = st.store.get::<Duress>("duress")?.is_some_and(|d| d.set);
                return Ok(json!({ "duress": set, "usbKey": self.header()?.needs_key, "hiddenCount": st.hidden.len(), "hiddenOpen": st.hidden_open, "hiddenCode": st.hidden_code.is_some() }));
            }
            "setDuressPassword" => {
                let _g = self.gate.lock().await;
                self.engine()?; // verrouillé pendant l'attente
                self.check(get(&a, "current")?).await?;
                let d = match get::<Option<String>>(&a, "duress")? {
                    None => {
                        let (lock, to) = duress::create(None);
                        Duress::new(lock, to, None)
                    }
                    Some(p) => {
                        Self::check_password(&p)?;
                        let s = self.stretch(p).await?;
                        if self.try_open(&s).is_ok() {
                            return Err("same_password".into());
                        }
                        let profile = Profile { username: get::<String>(&a, "username")?.trim().to_lowercase(), display_name: get::<String>(&a, "displayName")?.trim().into(), ..Default::default() };
                        check_profile(&profile)?;
                        let (lock, to) = duress::create(Some(&s));
                        Duress::new(lock, to, Some((&profile.username, &profile.display_name)))
                    }
                };
                e.st.lock().await.store.put("duress", &d)?;
                self.write_duress(&e).await?;
                return DONE;
            }
            "listUsbDrives" => return ok(self.drives.lock().unwrap().clone()),
            "enableUsbKey" => {
                let _g = self.gate.lock().await;
                self.engine()?; // verrouillé pendant l'attente
                let s = self.check(get(&a, "password")?).await?;
                let path: String = get(&a, "drive")?;
                if !self.drives.lock().unwrap().iter().any(|d| d.path == path) {
                    return Err("Cette clé USB n'est plus branchée.".into());
                }
                let key = Secret::random();
                guard::write_usb_key(Path::new(&path), &key)?;
                let h = self.vault()?.rewrap(&self.header()?, &s, Some(&key))?;
                guard::expect_usb_key(&self.data(), Some(&key))?;
                self.replace_header(&h.to_bytes())?;
                *self.usb.lock().unwrap() = Some(key);
                return DONE;
            }
            "disableUsbKey" => {
                let _g = self.gate.lock().await;
                self.engine()?; // verrouillé pendant l'attente
                let s = self.check(get(&a, "password")?).await?;
                let h = self.vault()?.rewrap(&self.header()?, &s, None)?;
                self.replace_header(&h.to_bytes())?;
                guard::expect_usb_key(&self.data(), None)?;
                if let Some(k) = self.usb.lock().unwrap().take() {
                    guard::remove_usb_key(&self.drives.lock().unwrap(), &k);
                }
                return DONE;
            }
            "applyPreset" => {
                let voice = e.st.lock().await.settings.voice_change.clone();
                let patch = guard::preset_over(&get::<String>(&a, "preset")?, &voice)?;
                return ok(self.update_settings(&e, patch, None).await?);
            }
            "setGhostMode" => {
                let on: bool = get(&a, "on")?;
                let now = serde_json::to_value(&e.st.lock().await.settings)?;
                if now["ghostMode"] == json!(on) {
                    return Ok(now);
                }
                let ghost = guard::preset("ghost")?;
                let patch = if on {
                    // Les réglages d'avant reviendront tels quels.
                    let before: serde_json::Map<String, Value> = ghost.as_object().into_iter().flatten().map(|(k, _)| (k.clone(), now[k].clone())).collect();
                    e.st.lock().await.store.put("before_ghost", &Value::Object(before).to_string())?;
                    guard::preset_over("ghost", now["voiceChange"].as_str().unwrap_or("off"))?
                } else {
                    let before = e.st.lock().await.store.get::<String>("before_ghost")?;
                    before.and_then(|b| serde_json::from_str(&b).ok()).map_or_else(|| guard::preset("balanced"), Ok)?
                };
                return ok(self.update_settings(&e, patch, Some(on)).await?);
            }
            // ---- mes appareils
            "startDeviceLink" => {
                self.check(get(&a, "password")?).await?;
                return ok(e.start_link().await?);
            }
            "confirmDeviceLink" => return e.decide_link(get(&a, "accept")?).map(|_| Value::Null),
            "cancelDeviceLink" => {
                e.cancel_link().await;
                return DONE;
            }
            // Cet appareil quitte le compte : il prévient l'appareil principal, puis efface tout ici.
            "leaveAccount" => {
                self.check(get(&a, "password")?).await?;
                e.leave_account().await?;
                return DONE;
            }
            // Lu en mémoire puis oublié : rien n'est écrit, et ce compte ne change pas.
            "checkBackup" => {
                let (path, pw): (String, String) = (get(&a, "path")?, get(&a, "backupPassword")?);
                self.paths.check(Path::new(&path))?;
                let o = open_backup(path, pw).await?;
                let st = e.st.lock().await;
                let friends = |rel: Relationship| rel == Relationship::Friend;
                let mine = o.backup.identity == st.identity.to_secret_bytes().expose().to_vec();
                let kept: std::collections::HashSet<&String> = o.backup.contacts.iter().map(|(u, _)| u).collect();
                let servers: std::collections::HashSet<&String> = o.backup.spaces.iter().map(|(s, ..)| s).collect();
                return Ok(json!({
                    "mine": mine,
                    "username": o.backup.profile.username,
                    "friends": o.backup.contacts.iter().filter(|(_, c)| friends(c.rel)).count(),
                    "servers": servers.len(),
                    "messages": o.backup.messages.len(),
                    // Ajoutés depuis : absents du fichier.
                    "newFriends": if mine { st.contacts.iter().filter(|(u, c)| friends(c.rec.rel) && !kept.contains(u)).count() } else { 0 },
                    "newServers": if mine { st.spaces.keys().filter(|s| !servers.contains(s)).count() } else { 0 },
                }));
            }
            "getStorage" => {
                let mut all: std::collections::BTreeMap<String, StorageUse> = Default::default();
                for e in self.engines() {
                    e.st.lock().await.storage(&mut all);
                }
                let mut list: Vec<StorageUse> = all.into_values().collect();
                list.sort_by_key(|u| std::cmp::Reverse(u.bytes));
                return ok(list);
            }
            "freeStorage" => {
                let chan: String = get(&a, "channelId")?;
                let mut freed = 0;
                for e in self.engines() {
                    freed += e.st.lock().await.free_storage(&chan);
                }
                return ok(freed);
            }
            "exportBackup" => {
                if !e.st.lock().await.is_main() {
                    return Err("Le fichier de secours se crée sur ton appareil principal : lui seul a la clé qui autorise les autres.".into());
                }
                let (path, pw): (String, String) = (get(&a, "path")?, get(&a, "backupPassword")?);
                Self::check_password(&pw)?;
                self.paths.check(Path::new(&path))?;
                let with = get(&a, "includeMessages").unwrap_or(false);
                let mut budget = crate::engine::capsules::backup_budget();
                let mut capsules = Vec::new();
                let mut left_out = false;
                let mut b = {
                    let st = e.st.lock().await;
                    let (c, l) = st.export_capsules(&mut budget);
                    capsules.push(c);
                    left_out |= l;
                    st.export(e.device_secret, with)?
                };
                let personas = self.personas.read().unwrap().clone();
                for p in personas {
                    let st = p.engine.st.lock().await;
                    let (c, l) = st.export_capsules(&mut budget);
                    capsules.push(c);
                    left_out |= l;
                    b.personas.push(st.export(p.engine.device_secret, with)?);
                }
                let mut plain = postcard::to_allocvec(&b)?;
                {
                    let st = e.st.lock().await;
                    plain.extend(postcard::to_allocvec(&st.cues()?)?);
                    plain.extend(postcard::to_allocvec(&Personal { sounds: st.my_sounds()?, extra: st.my_extra.clone() })?);
                    plain.extend(postcard::to_allocvec(&capsules)?);
                    plain.extend(postcard::to_allocvec(&st.my_stickers()?)?);
                    plain.extend(postcard::to_allocvec(&st.export_account())?);
                    if left_out {
                        st.toast("warning", "Des fichiers de capsules trop gros ne sont pas dans le fichier de secours.");
                    }
                }
                let kdf = self.kdf;
                let sealed = tokio::task::spawn_blocking(move || backup::export_with_params(&plain, &pw, kdf)).await.map_err(|e| Fail(e.to_string()))??;
                let to = Path::new(&path);
                if crate::disk::is_lent(to) { crate::disk::write_lent(to, &sealed)? } else { write_atomic(to, &sealed)? }
                let mut st = e.st.lock().await;
                st.last_backup = Some(now_ms());
                st.store.put("last_backup", &now_ms())?;
                let status = self.security(&st);
                st.emit(CoreEvent::SecurityUpdated { status });
                return DONE;
            }
            // Lu dans le code lui-même : personne n'est encore prévenu.
            "inspectInvite" => {
                let i = declined_crypto::Invite::decode(&get::<String>(&a, "code")?).map_err(|_| Fail::from("invite_invalid"))?;
                for e in self.engines() {
                    if e.st.lock().await.fingerprint() == i.fingerprint {
                        return Err("invite_mine".into());
                    }
                }
                let friend = matches!(i.target, declined_crypto::InviteTarget::Friend);
                // Relais caché : sans Tor, personne ne répondra jamais.
                let tor_only = |r: &String| crate::net::RelayDesc::parse(r).is_some_and(|d| d.tor_only());
                let needs_tor = e.tor_proxy.is_none() && !i.relays.is_empty() && i.relays.iter().all(tor_only);
                return Ok(json!({ "kind": if friend { "friend" } else { "server" }, "needsTor": needs_tor }));
            }
            "previewInvite" | "sendFriendRequest" | "joinServer" if !e.st.lock().await.is_main() => return Err(MAIN_ONLY.into()),
            "previewInvite" => return ok(e.preview_invite(&get::<String>(&a, "code")?).await?),
            "sendFriendRequest" => {
                confirmed(&a)?;
                return ok(e.request_friend(&get::<String>(&a, "code")?).await?);
            }
            "joinServer" => {
                confirmed(&a)?;
                return ok(e.join_server(&get::<String>(&a, "code")?).await?);
            }
            "sendMessage" => {
                let chan: String = get(&a, "channelId")?;
                let paths: Vec<String> = get(&a, "filePaths").unwrap_or_default();
                if paths.len() > crate::channel_log::MAX_ATTACHMENTS {
                    return Err("Dix fichiers au maximum par message.".into());
                }
                let voice = get::<Option<VoiceInfo>>(&a, "voice")?.map(|v| VoiceMeta { duration_ms: v.duration_ms, peaks: v.peaks });
                if voice.is_some() && paths.len() != 1 {
                    return Err("Un message vocal contient un seul enregistrement.".into());
                }
                let (content, reply, once): (String, Option<String>, Option<bool>) = (get(&a, "content")?, get(&a, "replyTo")?, get(&a, "once")?);
                e.st.lock().await.check_slowmode(&chan)?; // avant de chiffrer un gros fichier pour rien
                // Contenu collé : rendu si l'envoi est refusé, pour pouvoir réessayer. (Un vocal est gardé par l'interface.)
                let kept: Vec<_> = if voice.is_some() { Vec::new() } else { e.staged.lock().unwrap().iter().filter(|(k, _)| paths.contains(k)).map(|(k, v)| (k.clone(), v.clone())).collect() };
                let mut ids = Vec::new();
                let r = async {
                    let mut metas = Vec::new();
                    for p in &paths {
                        let (id, mut rec, meta) = match &voice {
                            Some(v) => e.prepare_voice(p, v.clone()).await?,
                            None => e.prepare_file(p).await?,
                        };
                        ids.push(id.clone());
                        let st = e.st.lock().await;
                        (rec.author, rec.chan) = (st.me.clone(), chan.clone());
                        st.store.put_record("file", &id, &rec)?;
                        metas.push(meta);
                    }
                    e.st.lock().await.send_message_as(&chan, &content, reply, metas, once.unwrap_or(false), get(&a, "replyMention").unwrap_or(false))
                }
                .await;
                if r.is_err() {
                    let mut st = e.st.lock().await;
                    ids.iter().for_each(|i| st.forget_file(i));
                    e.staged.lock().unwrap().extend(kept);
                }
                return ok(r?);
            }
            "addMySticker" => {
                let (_, src) = e.take_source(&get::<String>(&a, "path")?)?;
                let bytes = tokio::task::spawn_blocking(move || crate::engine::stickers::load(src)).await.map_err(|e| Fail(e.to_string()))??;
                let name: String = get(&a, "name")?;
                let id = e.st.lock().await.add_my_sticker(&name, bytes)?;
                return Ok(json!(id));
            }
            // Un autocollant reçu rejoint les miens.
            "keepSticker" => {
                let id: String = get(&a, "attachmentId")?;
                let bytes = e.sticker_attachment(&id).await?;
                let name: String = get(&a, "name")?;
                let id = e.st.lock().await.add_my_sticker(&name, bytes)?;
                return Ok(json!(id));
            }
            "uploadSticker" => {
                let (_, src) = e.take_source(&get::<String>(&a, "path")?)?;
                let bytes = tokio::task::spawn_blocking(move || crate::engine::stickers::load(src)).await.map_err(|e| Fail(e.to_string()))??;
                let sid: String = get(&a, "serverId")?;
                let name: String = get(&a, "name")?;
                return ok(e.st.lock().await.add_server_sticker(&sid, &name, &bytes)?);
            }
            "sendSticker" => {
                let chan: String = get(&a, "channelId")?;
                return ok(e.send_sticker(&chan, get(&a, "stickerId")?, get(&a, "fromServerId")?, get(&a, "replyTo")?).await?);
            }
            // Un sujet de forum : le premier message et son fil, d'un seul geste.
            "createForumPost" => {
                let chan: String = get(&a, "channelId")?;
                let paths: Vec<String> = get(&a, "filePaths").unwrap_or_default();
                let (title, content, tags): (String, String, Vec<u8>) = (get(&a, "title")?, get(&a, "content")?, get(&a, "tags")?);
                return ok(e.create_forum_post(&chan, &title, &content, paths, tags).await?);
            }
            "previewVideo" => return ok(e.preview_video(&get::<String>(&a, "path")?)?),
            "createCapsule" => {
                let chan: String = get(&a, "channelId")?;
                let paths: Vec<String> = get(&a, "filePaths").unwrap_or_default();
                let (content, opens_at, date): (String, i64, String) = (get(&a, "content")?, get(&a, "opensAt")?, get(&a, "dateLabel")?);
                e.st.lock().await.check_capsule(&chan, opens_at, paths.len())?; // avant de chiffrer pour rien
                let kept: Vec<_> = e.staged.lock().unwrap().iter().filter(|(k, _)| paths.contains(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
                let mut ids = Vec::new();
                let r = async {
                    let mut metas = Vec::new();
                    for p in &paths {
                        let (id, mut rec, meta) = e.prepare_copy(p).await?;
                        ids.push(id.clone());
                        let st = e.st.lock().await;
                        (rec.author, rec.chan) = (st.me.clone(), chan.clone());
                        st.store.put_record("file", &id, &rec)?;
                        metas.push(meta);
                    }
                    e.st.lock().await.create_capsule(&chan, &content, metas, opens_at, &date)
                }
                .await;
                if r.is_err() {
                    let mut st = e.st.lock().await;
                    ids.iter().for_each(|i| st.forget_file(i));
                    e.staged.lock().unwrap().extend(kept);
                }
                return ok(r?);
            }
            "describeFile" => return ok(e.describe_file(&get::<String>(&a, "path")?).await?),
            "saveAttachment" => {
                e.save_as(&get::<String>(&a, "attachmentId")?, &get::<String>(&a, "path")?).await?;
                return DONE;
            }
            "downloadAttachment" => {
                let id: String = get(&a, "attachmentId")?;
                e.backoff.lock().unwrap().remove(&format!("file:{id}"));
                e.st.lock().await.choose_file(&id, true); // lancé dès qu'une place est libre
                return DONE;
            }
            "cancelTransfer" => {
                let id: String = get(&a, "attachmentId")?;
                e.st.lock().await.choose_file(&id, false);
                let _ = e.cancel.send(id);
                return DONE;
            }
            "getSettings" => {
                let mut s = e.st.lock().await.settings.clone();
                s.relays = e.list_relays().await;
                return ok(s);
            }
            "updateSettings" => {
                let s = self.update_settings(&e, a.get("patch").cloned().unwrap_or_default(), None).await?;
                return ok(s);
            }
            "addRelay" => return ok(e.add_relay(&get::<String>(&a, "ticket")?, &get::<String>(&a, "label").unwrap_or_default()).await?),
            "removeRelay" => return e.remove_relay(&get::<String>(&a, "url")?).await.map(|_| Value::Null),
            "testRelay" => return Ok(e.test_relay(&get::<String>(&a, "url")?).await),
            "getCommunityRelay" => {
                if a["retry"] == true {
                    e.community_again();
                }
                return ok(e.community_view().await);
            }
            "getConnectionState" => return ok(e.connection_state()),
            "getDiagnostics" => return Ok(e.diagnostics().await),
            "getDefaultSettings" => return ok(Settings::default()),
            "updateProfile" => return self.update_profile(&e, &a).await,
            "importDecoration" => {
                let kind: String = get(&a, "kind")?;
                let (w, h) = match kind.as_str() {
                    "avatar_frame" => (320, 320),
                    "nameplate" => (640, 160),
                    "banner" => (1024, 512),
                    "profile_effect" => (680, 1200),
                    _ => return Err("type de décoration".into()),
                };
                let bytes = e.load_asset(&get::<String>(&a, "path")?, w, h).await?;
                let name: String = get::<String>(&a, "name")?.trim().chars().take(40).collect();
                let mut st = e.st.lock().await;
                let id = hex::encode(st.add_asset(&bytes)?);
                st.store.put_record("decoration", &id, &(kind.clone(), name.clone()))?;
                return ok(CustomDecoration { image: asset_ref(blake3::hash(&bytes).as_bytes()), id, kind, name });
            }
            "createServer" => {
                let icon = self.icon(&e, &a, "iconPath", 256, 256).await?.flatten();
                let mut st = e.st.lock().await;
                let id = st.create_server(&get::<String>(&a, "name")?, icon, &get::<String>(&a, "template")?)?;
                return ok(st.view_server(&id));
            }
            "updateServer" => {
                let icon = self.icon(&e, &a, "iconPath", 256, 256).await?;
                let banner = self.icon(&e, &a, "bannerPath", 1024, 512).await?;
                let id: String = get(&a, "serverId")?;
                let mut st = e.st.lock().await;
                st.server_op(&id, Op::UpdateServer {
                    name: get(&a, "name")?,
                    description: get(&a, "description")?,
                    icon_blob: icon.map(|h| h.map(hex::encode)),
                    banner_blob: banner.map(|h| h.map(hex::encode)),
                    allow_unofficial_clients: get(&a, "allowUnofficialClients")?,
                })?;
                return ok(st.view_server(&id));
            }
            // Dans un MP ou un groupe (« dmId »), un webhook n'est connu que de moi.
            "createWebhook" | "updateWebhook" if a["dmId"].is_string() => {
                let dm: String = get(&a, "dmId")?;
                let new = self.icon(&e, &a, "avatarPath", 256, 256).await?;
                let mut st = e.st.lock().await;
                let id = get::<Option<String>>(&a, "webhookId")?;
                if id.is_some() != (method == "updateWebhook") {
                    return Err("webhook".into());
                }
                let old = || st.own_hooks(&dm).into_iter().find(|w| Some(&w.id) == id.as_ref())?.avatar.and_then(|h| hex::decode(h).ok()?.try_into().ok());
                let avatar = new.unwrap_or_else(old);
                let id = st.save_own_hook(&dm, id, &get::<String>(&a, "name")?, avatar)?;
                return Ok(json!({ "id": id }));
            }
            // ---- bots, côté personne
            "createBotInvite" => {
                let node = e.net().node_id();
                let mut st = e.st.lock().await;
                if !st.is_main() {
                    return Err(MAIN_ONLY.into());
                }
                return ok(st.invite_bot(node, &get::<String>(&a, "serverId")?, get(&a, "permissions")?, get(&a, "readChannelIds").unwrap_or_default(), get(&a, "voice").unwrap_or(false), get(&a, "readOwn").unwrap_or(false), get(&a, "readAll").unwrap_or(false))?);
            }
            "setBot" => {
                let sid: String = get(&a, "serverId")?;
                let mut st = e.st.lock().await;
                st.set_bot(&sid, &get::<String>(&a, "userId")?, get(&a, "readChannelIds")?, get(&a, "voice")?, get(&a, "rules")?, get(&a, "readOwn")?, get(&a, "readAll")?)?;
                return ok(st.view_server(&sid));
            }
            "askBot" => {
                let (chan, bot, data): (String, String, Value) = (get(&a, "channelId")?, get(&a, "botId")?, get(&a, "data")?);
                let files = self.seal_files(&e, &chan, get(&a, "filePaths").unwrap_or_default()).await?;
                // « $0 », « $1 »… : les fichiers joints, désignés par leur rang avant d'être chiffrés.
                let data = numbered(data, &files);
                let r = e.st.lock().await.ask_bot(&chan, &bot, data, &files);
                if r.is_err() {
                    let mut st = e.st.lock().await;
                    files.iter().for_each(|f| st.forget_file(&f.id));
                }
                return ok(r?);
            }
            // ---- bots, côté programme (crates/declined-bot)
            "getBotTraces" => return ok(e.st.lock().await.bot_traces(&get::<String>(&a, "botId")?)),
            "botSetCommands" | "botAnswer" | "botSend" | "botEdit" | "botPlay" | "botAudio" | "botStore" if !e.st.lock().await.bots.serving => return Err("Réservé au programme d'un bot.".into()),
            "botSetCommands" => {
                let l = serde_json::from_value(a.get("commands").cloned().unwrap_or_default()).map_err(|x| Fail(format!("Commandes mal écrites : {x}")))?;
                e.st.lock().await.set_commands(l)?;
                return Ok(Value::Null);
            }
            "botAnswer" => {
                let id: String = get(&a, "interactionId")?;
                let paths: Vec<String> = get(&a, "filePaths").unwrap_or_default();
                let mut answer = a.get("answer").cloned().unwrap_or_default();
                let mut files = Vec::new();
                if !paths.is_empty() {
                    if answer["type"] != "message" {
                        return Err("Seul un message porte des fichiers.".into());
                    }
                    let chan = e.st.lock().await.bots.asked_in(&id).ok_or(Fail::from("Cette demande a expiré (15 minutes)."))?;
                    files = self.seal_files(&e, &chan, paths).await?;
                    answer["files"] = json!(true);
                }
                let mut st = e.st.lock().await;
                let r = st.answer_act(&id, answer, &files);
                if r.is_err() {
                    files.iter().for_each(|f| st.forget_file(&f.id));
                }
                return ok(r?);
            }
            // Son joué dans un salon vocal, depuis un fichier Ogg Opus.
            "botPlay" => return ok(e.play(&get::<String>(&a, "channelId")?, &get::<String>(&a, "path")?).await?),
            "botAudio" => return ok(e.audio(&get::<String>(&a, "action")?)?),
            // Petite mémoire du programme, rangée dans le coffre chiffré du bot.
            "botStore" => return ok(e.st.lock().await.bot_store(&get::<String>(&a, "key")?, a.get("value").cloned())?),
            "botSend" => {
                let chan: String = get(&a, "channelId")?;
                let draft = serde_json::from_value(a.clone()).map_err(|x| Fail(format!("Message mal écrit : {x}")))?;
                let files = self.seal_files(&e, &chan, get(&a, "filePaths").unwrap_or_default()).await?;
                let act: Option<String> = get(&a, "interactionId")?;
                let mut st = e.st.lock().await;
                let r = st.send_as_bot(&chan, draft, get(&a, "replyTo")?, files.clone(), act.as_deref());
                if r.is_err() {
                    files.iter().for_each(|f| st.forget_file(&f.id));
                }
                return ok(r?);
            }
            "botEdit" => {
                let draft = serde_json::from_value(a.clone()).map_err(|x| Fail(format!("Message mal écrit : {x}")))?;
                let (chan, msg): (String, String) = (get(&a, "channelId")?, get(&a, "messageId")?);
                let files = match get::<Option<Vec<String>>>(&a, "filePaths")? {
                    Some(l) => Some(self.seal_files(&e, &chan, l).await?),
                    None => None,
                };
                let mut st = e.st.lock().await;
                let r = st.edit_as_bot(&chan, &msg, draft, files.clone());
                if r.is_err() {
                    files.iter().flatten().for_each(|f| st.forget_file(&f.id));
                }
                return ok(r?);
            }
            "listWebhooks" => {
                let dm: String = get(&a, "dmId")?;
                let st = e.st.lock().await;
                return ok(st.own_hooks(&dm).iter().map(crate::engine::view::webhook).collect::<Vec<_>>());
            }
            "createWebhook" | "updateWebhook" => {
                let server: String = get(&a, "serverId")?;
                let new = self.icon(&e, &a, "avatarPath", 256, 256).await?;
                let mut st = e.st.lock().await;
                let id = get::<Option<String>>(&a, "webhookId")?;
                let old = id.as_ref().and_then(|i| st.spaces.get(&server)?.log.state().hooks.get(i)?.avatar.clone()).and_then(|h| hex::decode(h).ok()?.try_into().ok());
                let h = crate::engine::hooks::HookSettings { channel: get(&a, "channelId")?, name: get(&a, "name")?, avatar: new.unwrap_or(old), everyone: get(&a, "everyone").unwrap_or(false), carrier: get(&a, "carrierId")? };
                match &id {
                    Some(i) if method == "updateWebhook" => st.update_hook(&server, i, h)?,
                    None if method == "createWebhook" => {
                        let id = st.create_hook(&server, h)?;
                        return Ok(json!({ "id": id }));
                    }
                    _ => return Err("webhook".into()),
                }
                return Ok(json!({ "id": id }));
            }
            // L'adresse à donner à un logiciel de ce PC. Ouvre la réception si elle était fermée : c'est ce geste, et lui
            // seul, qui l'allume.
            "webhookAddress" | "renewWebhookAddress" => {
                let id: String = get(&a, "webhookId")?;
                let token = {
                    let mut st = e.st.lock().await;
                    if st.settings.ghost_mode {
                        return Err("Le mode fantôme ferme la réception des webhooks.".into());
                    }
                    if method == "renewWebhookAddress" { st.renew_hook(&id)? } else { st.hook_token(&id)? }
                };
                let main = self.engine()?;
                let _g = self.settings_gate.lock().await;
                if !main.st.lock().await.settings.webhooks_local {
                    self.update_settings(&main, json!({ "webhooksLocal": true }), None).await?;
                }
                let port = self.sync_hooks().await?.ok_or(Fail::from("La réception est fermée."))?;
                return Ok(json!(crate::hook_http::address(port, &id, &token)));
            }
            // Mon profil dans un seul serveur (les versions d'avant la 1.0.5 n'en voient que le pseudo).
            "setServerProfile" => {
                let avatar = self.icon(&e, &a, "avatarPath", 320, 320).await?;
                let banner = self.icon(&e, &a, "bannerPath", 1024, 512).await?;
                let id: String = get(&a, "serverId")?;
                let mut st = e.st.lock().await;
                let me = st.me.clone();
                let m = st.spaces.get(&id).filter(|s| !s.log.state().is_group).and_then(|s| s.log.state().members.get(&me)).ok_or(Fail::from("serveur introuvable"))?;
                let nickname = patch::<String>(&a, "nickname")?.unwrap_or_else(|| m.nickname.clone()).map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
                let (old, more) = (m.profile.clone(), declined_proto::extra::MemberMore { commands: m.commands.clone(), going: m.going.iter().cloned().collect(), event: None });
                let bytes = |h: Option<&String>| h.and_then(|h| hex::decode(h).ok()).and_then(|b| b.try_into().ok());
                let mut p = ServerProfile {
                    avatar: avatar.unwrap_or_else(|| bytes(old.as_ref().and_then(|p| p.avatar.as_ref()))),
                    banner: banner.unwrap_or_else(|| bytes(old.as_ref().and_then(|p| p.banner.as_ref()))),
                    bio: old.as_ref().and_then(|p| p.bio.clone()),
                    theme: old.as_ref().and_then(|p| p.theme),
                };
                if let Some(v) = patch::<String>(&a, "bio")? {
                    let v = v.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
                    if v.as_ref().is_some_and(|v| v.chars().count() > 190 || !crate::ids::clean_text(&v.replace('\n', " "))) {
                        return Err("Bio : 190 caractères au plus, sans caractère invisible.".into());
                    }
                    p.bio = v;
                }
                if let Some(v) = patch::<[String; 2]>(&a, "theme")? {
                    p.theme = match v {
                        None => None,
                        Some(t) => Some([parse_colour(&t[0]).ok_or(Fail::from("Couleur invalide."))?, parse_colour(&t[1]).ok_or(Fail::from("Couleur invalide."))?]),
                    };
                }
                st.server_op_with(&id, Op::SetNickname { user: me, nickname }, crate::engine::bots::with_more(&p, more))?;
                return ok(st.view_server(&id));
            }
            "updateGroupDm" => {
                let icon = self.icon(&e, &a, "iconPath", 256, 256).await?;
                let id: String = get(&a, "dmId")?;
                let mut st = e.st.lock().await;
                st.server_op(&id, Op::UpdateServer { name: get(&a, "name")?, description: None, icon_blob: icon.map(|h| h.map(hex::encode)), banner_blob: None, allow_unofficial_clients: None })?;
                return ok(st.view_dm(&id));
            }
            "uploadEmoji" => {
                let bytes = e.load_asset(&get::<String>(&a, "path")?, 128, 128).await?;
                let sid: String = get(&a, "serverId")?;
                let name = emoji_name(&get::<String>(&a, "name")?);
                let mut st = e.st.lock().await;
                let h = st.add_asset(&bytes)?;
                let op = st.server_op(&sid, Op::CreateEmoji { name, blob: hex::encode(h), animated: matches!(crate::engine::images::mime_of(&bytes), Some("image/gif")) })?;
                let id = child('e', &op);
                return ok(st.view_server(&sid).and_then(|s| s.emojis.into_iter().find(|x| x.id == id)));
            }
            "setCueSound" => {
                let (cue, name): (String, String) = (get(&a, "cue")?, get(&a, "name")?);
                let raw = sound_file(&e, &get::<String>(&a, "path")?).await?;
                e.st.lock().await.set_cue(&cue, &name, &raw)?;
                return DONE;
            }
            "addMySound" => {
                let raw = sound_file(&e, &get::<String>(&a, "path")?).await?;
                let bytes = tokio::task::spawn_blocking(move || crate::engine::sounds::clean(&raw)).await.map_err(|e| Fail(e.to_string()))??;
                let name: String = get(&a, "name")?;
                let id = e.st.lock().await.add_my_sound(&name, get(&a, "emoji")?, get(&a, "volume")?, bytes)?;
                return Ok(json!(id));
            }
            "uploadSound" => {
                let raw = sound_file(&e, &get::<String>(&a, "path")?).await?;
                let bytes = tokio::task::spawn_blocking(move || crate::engine::sounds::clean(&raw)).await.map_err(|e| Fail(e.to_string()))??;
                let sid: String = get(&a, "serverId")?;
                let name: String = get::<String>(&a, "name")?.trim().chars().take(32).collect();
                if name.is_empty() {
                    return Err("Donne un nom à ce son.".into());
                }
                let volume = get::<u8>(&a, "volume")?.min(100);
                let emoji = get::<Option<String>>(&a, "emoji")?.filter(|x| !x.is_empty());
                let mut st = e.st.lock().await;
                let h = st.add_asset(&bytes)?;
                let op = match st.server_op(&sid, Op::CreateSound { name, blob: hex::encode(h), emoji, volume }) {
                    Ok(op) => op,
                    Err(x) => {
                        st.drop_unused_asset(&h);
                        return Err(x);
                    }
                };
                let id = child('n', &op);
                return ok(st.view_server(&sid).and_then(|s| s.sounds.into_iter().find(|x| x.id == id)));
            }
            "joinVoice" | "startDmCall" | "acceptCall" => {
                let chan = get::<String>(&a, if method == "joinVoice" { "channelId" } else { "dmId" }).unwrap_or_default();
                e.st.lock().await.bot_may_join(&get::<String>(&a, "channelId").unwrap_or_default())?;
                e.gather(&chan).await?;
                e.open_route().await?
            }
            _ => {}
        }
        let tor = e.tor_proxy.is_some();
        let node = e.net().node_id();
        let mut st = e.st.lock().await;
        let r = self.local(&mut st, method, &a, node, tor);
        // Je veux parler à ces personnes maintenant : on les cherche sans attendre le prochain tour.
        let who = match method {
            "joinVoice" | "startDmCall" | "acceptCall" if r.is_ok() => st.voice.mine.as_ref().map(|m| st.recipients(&m.chan)).unwrap_or_default(),
            "openDm" if r.is_ok() => get::<String>(&a, "userId").into_iter().collect(),
            _ => Vec::new(),
        };
        if !who.is_empty() {
            e.look_for(&who);
        }
        r
    }

    /// Chiffre des fichiers à joindre à un message de cette conversation. Tout ou rien.
    async fn seal_files(&self, e: &Engine, chan: &str, paths: Vec<String>) -> Res<Vec<crate::channel_log::AttachmentMeta>> {
        if paths.len() > crate::channel_log::MAX_ATTACHMENTS {
            return Err("Dix fichiers au maximum par message.".into());
        }
        let mut metas = Vec::new();
        for p in &paths {
            let r = async {
                let (id, mut rec, meta) = e.prepare_file(p).await?;
                let st = e.st.lock().await;
                (rec.author, rec.chan) = (st.me.clone(), chan.into());
                st.store.put_record("file", &id, &rec)?;
                Ok::<_, Fail>(meta)
            }
            .await;
            match r {
                Ok(m) => metas.push(m),
                Err(x) => {
                    let mut st = e.st.lock().await;
                    metas.iter().for_each(|m: &crate::channel_log::AttachmentMeta| st.forget_file(&m.id));
                    return Err(x);
                }
            }
        }
        Ok(metas)
    }

    /// Ce compte est celui d'un bot : il accepte des commandes et annonce les siennes.
    pub async fn serve_bot(&self) -> Res<()> {
        let e = self.engine()?;
        let mut st = e.st.lock().await;
        st.bots.serving = true;
        st.bots.commands = st.store.get::<String>("bot_commands")?.and_then(|j| crate::rich::commands(&j)).unwrap_or_default();
        st.announce_commands();
        Ok(())
    }

    async fn icon(&self, e: &Engine, a: &Value, key: &str, w: u32, h: u32) -> Res<Option<Option<AssetHash>>> {
        Ok(match patch::<String>(a, key)? {
            None => None,
            Some(None) => Some(None),
            Some(Some(p)) => {
                let b = e.load_asset(&p, w, h).await?;
                Some(Some(e.st.lock().await.add_asset(&b)?))
            }
        })
    }

    async fn update_profile(&self, e: &Engine, a: &Value) -> Res<Value> {
        let avatar = self.icon(e, a, "avatarPath", 320, 320).await?;
        let banner = self.icon(e, a, "bannerPath", 1024, 512).await?;
        let mut st = e.st.lock().await;
        let mut p = st.profile.clone();
        if let Some(v) = get::<Option<String>>(a, "displayName")? {
            p.display_name = v.trim().into();
        }
        if let Some(v) = get::<Option<String>>(a, "username")? {
            p.username = v.trim().to_lowercase();
        }
        if let Some(v) = get::<Option<String>>(a, "bio")? {
            p.bio = v.trim().into();
        }
        if let Some(v) = get::<Option<String>>(a, "pronouns")? {
            p.pronouns = v.trim().into();
        }
        if let Some(v) = patch::<String>(a, "bannerColor")? {
            p.banner_color = v.filter(|c| !c.is_empty());
        }
        if let Some(v) = avatar {
            p.avatar = v;
        }
        if let Some(v) = banner {
            p.banner = v;
        }
        if let Some(s) = a.get("style").filter(|s| s.is_object()) {
            let t = &mut p.style;
            for (k, slot) in [
                ("avatarFrame", &mut t.avatar_frame),
                ("profileEffect", &mut t.profile_effect),
                ("nameplate", &mut t.nameplate),
                ("nameStyle", &mut t.name_style),
                ("banner", &mut t.banner),
            ] {
                if let Some(v) = patch::<String>(s, k)? {
                    *slot = v.filter(|v| v.starts_with("builtin:") || v.strip_prefix("custom:").is_some_and(|h| h.len() == 64));
                }
            }
        }
        check_profile(&p)?;
        let mut x = st.my_extra.clone();
        if let Some(s) = a.get("style").filter(|s| s.is_object()) {
            if let Some(v) = patch::<NameLookView>(s, "nameLook")? {
                x.name = match v {
                    None => None,
                    Some(v) => {
                        let colors = v.colors.iter().map(|c| parse_colour(c)).collect::<Option<Vec<_>>>().ok_or(Fail::from("Couleur invalide."))?;
                        let look = NameLook { font: v.font, effect: v.effect, colors };
                        if !look.valid() {
                            return Err("Style de pseudo invalide.".into());
                        }
                        // L'un remplace l'autre.
                        p.style.name_style = None;
                        Some(look)
                    }
                };
            } else if patch::<String>(s, "nameStyle")?.flatten().is_some() {
                x.name = None;
            }
            if let Some(v) = patch::<[String; 2]>(s, "theme")? {
                x.theme = match v {
                    None => None,
                    Some(t) => Some([parse_colour(&t[0]).ok_or(Fail::from("Couleur invalide."))?, parse_colour(&t[1]).ok_or(Fail::from("Couleur invalide."))?]),
                };
            }
        }
        if p != st.profile || x != st.my_extra {
            st.profile = p;
            st.my_extra = x;
            st.refresh_card()?;
        }
        st.emit_me();
        ok(st.view_me())
    }

    /// `ghost` : bascule du mode fantôme (jamais acceptée dans `patch`).
    async fn update_settings(&self, e: &Arc<Engine>, patch: Value, ghost: Option<bool>) -> Res<Settings> {
        let (s, net_changed) = {
            let mut st = e.st.lock().await;
            let old = st.settings.clone();
            let mut cur = serde_json::to_value(&old)?;
            if let (Some(c), Some(p)) = (cur.as_object_mut(), patch.as_object()) {
                for (k, v) in p.iter().filter(|(k, _)| !matches!(k.as_str(), "relays" | "ghostMode")) {
                    c.insert(k.clone(), v.clone());
                }
            }
            let mut s: Settings = serde_json::from_value(cur)?;
            s.ghost_mode = ghost.unwrap_or(old.ghost_mode);
            s.lease_days = s.lease_days.clamp(1, 3650);
            s.decoy_level = s.decoy_level.clamp(1, 5);
            s.my_messages_expire = s.my_messages_expire.filter(|t| *t > 0).map(|t| t.clamp(60, 365 * 86_400));
            s.voice_change = guard::voice_mode(&s.voice_change).into();
            s.auto_lock_minutes = s.auto_lock_minutes.min(24 * 60);
            s.font_scale = s.font_scale.clamp(0.75, 1.75);
            s.input_volume = s.input_volume.clamp(0.0, 2.0);
            s.output_volume = s.output_volume.clamp(0.0, 2.0);
            s.soundboard_volume = s.soundboard_volume.clamp(0.0, 1.0);
            s.entrance_sound = s.entrance_sound.filter(|h| crate::ids::valid_hex(h, 64));
            s.mic_share_device_id = s.mic_share_device_id.filter(|d| !d.is_empty() && d.len() <= 512);
            if s.color_theme.to_string().len() > 2_000 {
                s.color_theme = Value::Null;
            }
            if s.voice_bitrate != 0 {
                s.voice_bitrate = s.voice_bitrate.clamp(16_000, 128_000);
            }
            s.voice_copies = s.voice_copies.min(4);
            s.voice_delay_min = s.voice_delay_min.min(180);
            if !matches!(s.video_codec.as_str(), "auto" | "h264" | "vp9" | "vp8") {
                s.video_codec = "auto".into();
            }
            s.camera_height = [360, 480, 720, 1080].into_iter().min_by_key(|h: &u32| h.abs_diff(s.camera_height)).unwrap_or(720);
            s.camera_fps = s.camera_fps.clamp(10, 60);
            if s.udp_port != 0 {
                s.udp_port = s.udp_port.max(1024);
            }
            // Un essai peut demander « n'importe lequel » (0) ; l'interface, elle, propose un vrai numéro.
            if s.webhook_port != 0 {
                s.webhook_port = s.webhook_port.max(1024);
            }
            if s.mailbox_seconds != 0 {
                s.mailbox_seconds = s.mailbox_seconds.clamp(2, 600);
            }
            s.parallel_downloads = s.parallel_downloads.clamp(1, 10);
            s.offline_file_max_mb = s.offline_file_max_mb.min(1024);
            if !matches!(s.overlay_corner.as_str(), "top-left" | "top-right" | "bottom-left" | "bottom-right") {
                s.overlay_corner = "top-left".into();
            }
            if !matches!(s.overlay_size.as_str(), "small" | "medium" | "large") {
                s.overlay_size = "medium".into();
            }
            s.overlay_opacity = s.overlay_opacity.clamp(0.2, 1.0);
            s.recent_emojis.truncate(27);
            s.recent_emojis.retain(|e| e.len() <= 80);
            st.settings = s.clone();
            st.store.put("settings", &serde_json::to_string(&s)?)?;
            if s.lease_days != old.lease_days {
                st.renew_all_leases();
            }
            if s.share_presence != old.share_presence || s.ghost_mode != old.ghost_mode {
                st.broadcast_presence();
            }
            if s.hide_name_styles != old.hide_name_styles {
                let all: Vec<_> = st.contacts.keys().cloned().collect();
                all.iter().for_each(|u| st.emit_user(u));
            }
            // La liste vit à part des réglages : sans elle, l'écran croirait qu'il n'y a plus de relais.
            let shown = Settings { relays: st.relay_list(), ..s.clone() };
            (shown, s.tor_enabled != old.tor_enabled || s.relay_calls != old.relay_calls || s.udp_port != old.udp_port)
        };
        self.remember_prefs(&s);
        if net_changed {
            self.relaunch().await?;
        }
        self.sync_hooks().await?;
        Ok(s)
    }

    /// Le réseau redémarre entièrement : aucune connexion d'avant ne doit survivre.
    pub async fn relaunch(&self) -> Res<()> {
        let _r = self.relaunching.lock().await;
        let _g = self.gate.lock().await;
        // Verrouillée entre-temps : rien à relancer, les réglages sont déjà rangés.
        let Ok(vault) = self.vault() else { return Ok(()) };
        let old = self.engine.write().unwrap().take();
        *self.closing.lock().unwrap() = old.clone();
        let personas = std::mem::take(&mut *self.personas.write().unwrap());
        let all = old.into_iter().chain(personas.iter().map(|p| p.engine.clone())).collect();
        drop(personas);
        let nets = shut(None, all).await;
        *self.closing.lock().unwrap() = None;
        nets.join_all().await;
        if let Err(x) = self.launch(vault, Origin::Existing, None).await {
            // Plus de moteur : l'appli est verrouillée, et l'écran doit le dire.
            *self.vault.lock().unwrap() = None;
            *self.usb.lock().unwrap() = None;
            self.emit_phase();
            return Err(x);
        }
        Ok(())
    }

    /// Tout ce qui se règle dans l'état, sans attendre.
    fn local(&self, st: &mut State, method: &str, a: &Value, node: [u8; 32], tor: bool) -> Res<Value> {
        let s = |k: &str| get::<String>(a, k);
        match method {
            // ---- moi
            "getMe" => ok(st.view_me()),
            "setStatus" => {
                st.status = get(a, "status")?;
                st.store.put("status", &(st.status, &st.custom))?;
                st.broadcast_presence();
                st.emit_me();
                DONE
            }
            "setCustomStatus" => {
                let c: Option<CustomStatus> = get(a, "customStatus")?;
                st.custom = c.map(|mut c| {
                    c.text = c.text.trim().chars().take(128).collect();
                    c
                });
                st.store.put("status", &(st.status, &st.custom))?;
                st.broadcast_presence();
                st.emit_me();
                DONE
            }
            "getSecurityStatus" => ok(self.security(st)),
            "listDevices" => ok(st.view_devices()),
            "renameDevice" => {
                st.rename_device(&s("name")?)?;
                DONE
            }
            "removeDevice" => {
                let id = hex::decode(s("deviceId")?).ok().and_then(|b| b.try_into().ok()).ok_or(Fail::from("appareil inconnu"))?;
                st.remove_device(&id, true)?;
                DONE
            }
            // ---- mes autocollants
            "listMyStickers" => ok(st.view_my_stickers()?),
            "renameMySticker" => {
                st.rename_my_sticker(&s("id")?, &s("name")?)?;
                DONE
            }
            "deleteMySticker" => {
                st.delete_my_sticker(&s("id")?)?;
                DONE
            }
            // ---- mes sons (locaux : les autres ne les reçoivent que lorsque je les joue)
            "listMySounds" => ok(st
                .my_sounds()?
                .into_iter()
                .map(|(id, s)| MySoundView { url: format!("{}/s/{id}", crate::engine::view::BLOB_BASE), id, name: s.name, emoji: s.emoji, volume: s.volume })
                .collect::<Vec<_>>()),
            "updateMySound" => {
                st.update_my_sound(&s("id")?, get(a, "name")?, patch(a, "emoji")?, get(a, "volume")?)?;
                DONE
            }
            "deleteMySound" => {
                st.delete_my_sound(&s("id")?)?;
                DONE
            }
            "listCueSounds" => {
                use base64::Engine as _;
                ok(st.cues()?.into_iter().map(|(cue, name, b)| CueSound { cue, name, data: base64::engine::general_purpose::STANDARD.encode(b) }).collect::<Vec<_>>())
            }
            "resetCueSound" => {
                st.store.delete_record("cue", &s("cue")?)?;
                DONE
            }
            "listDecorations" => ok(st
                .store
                .list_records::<(String, String)>("decoration")?
                .into_iter()
                .filter_map(|(id, (kind, name))| Some(CustomDecoration { image: asset_ref(&hex::decode(&id).ok()?.try_into().ok()?), id, kind, name }))
                .collect::<Vec<_>>()),
            "deleteDecoration" => {
                let id = s("id")?;
                st.store.delete_record("decoration", &id)?;
                let w = Some(format!("custom:{id}"));
                let t = &mut st.profile.style;
                let mut worn = false;
                for slot in [&mut t.avatar_frame, &mut t.profile_effect, &mut t.nameplate, &mut t.banner] {
                    if *slot == w {
                        *slot = None;
                        worn = true;
                    }
                }
                if worn {
                    st.refresh_card()?;
                    st.emit_me();
                }
                DONE
            }

            // ---- personnes
            "listUsers" => ok(st.contacts.iter().filter(|(_, c)| !c.transient).filter_map(|(u, _)| st.view_user(u)).collect::<Vec<_>>()),
            "getUser" => ok(st.view_user(&s("userId")?).ok_or(Fail::from("personne inconnue"))?),
            // Les nouvelles relations se nouent sur l'appareil principal : les mots de vérification portent sur lui.
            "createFriendInvite" | "createServerInvite" if !st.is_main() => Err(MAIN_ONLY.into()),
            "createFriendInvite" => ok(st.create_invite(node, get(a, "maxUses")?, get(a, "expiresInSeconds")?, None)?),
            "listFriendInvites" | "listServerInvites" => {
                let sid: Option<String> = get(a, "serverId")?;
                let mut v: Vec<_> = st.invites.values().map(|r| st.view_invite(r)).filter(|i| i.server_id == sid && !i.revoked).collect();
                v.sort_by_key(|i| -i.created_at);
                ok(v)
            }
            "createServerInvite" => ok(st.create_invite(node, get(a, "maxUses")?, get(a, "expiresInSeconds")?, Some((s("serverId")?, get(a, "channelId")?)))?),
            "revokeInvite" => {
                let i = declined_crypto::Invite::decode(&s("code")?)?.id();
                if let Some(r) = st.invites.get_mut(&i) {
                    r.revoked = true;
                    let r = r.clone();
                    st.save_invite(&i, &r);
                }
                DONE
            }
            "acceptFriendRequest" => {
                confirmed(a)?;
                let u = s("userId")?;
                if st.contacts.get(&u).is_none_or(|c| c.rec.rel != Relationship::PendingIn) {
                    return Err("Cette demande n'existe plus.".into());
                }
                st.become_friends(&u);
                st.enqueue(&u, &AppPayload::FriendAccept, true, None);
                DONE
            }
            "declineFriendRequest" => {
                let u = s("userId")?;
                st.decline_invites(&u);
                st.enqueue(&u, &AppPayload::FriendDecline, true, None);
                st.set_rel(&u, Relationship::None);
                DONE
            }
            "cancelFriendRequest" | "removeFriend" => {
                let u = s("userId")?;
                st.enqueue(&u, &AppPayload::FriendRemove, true, None);
                st.set_rel(&u, Relationship::None);
                forget_token(st, &u);
                DONE
            }
            "blockUser" => {
                let u = s("userId")?;
                st.set_rel(&u, Relationship::Blocked);
                st.forget_queues(&u);
                let dm = crate::engine::state::dm_id(&st.me, &u);
                st.drop_capsules(|r| r.space == dm);
                forget_token(st, &u);
                DONE
            }
            "unblockUser" => {
                let u = s("userId")?;
                st.set_rel(&u, Relationship::None);
                // Bloquer a mis fin à l'amitié sans que l'autre le sache : elle s'arrête maintenant des deux côtés.
                st.enqueue(&u, &AppPayload::FriendRemove, true, None);
                st.refused.clear();
                if st.contacts.get(&u).is_some_and(|c| c.online) {
                    for n in st.contacts.get(&u).map(|c| c.up.iter().copied().collect::<Vec<_>>()).unwrap_or_default() {
                        st.on_connected(&u, n);
                    }
                }
                DONE
            }
            "setUserNote" => {
                let u = s("userId")?;
                let note: String = s("note")?.chars().take(256).collect();
                if let Some(c) = st.contacts.get_mut(&u) {
                    c.rec.note = note;
                }
                st.save_contact(&u);
                st.emit_user(&u);
                DONE
            }
            "getVerificationWords" => ok(st.words(&s("userId")?)?),
            "reverifyUser" => {
                confirmed(a)?;
                let u = s("userId")?;
                if let Some(c) = st.contacts.get_mut(&u) {
                    c.rec.key_changed = false;
                }
                st.save_contact(&u);
                st.repin(&u);
                st.contact_changed(&u);
                st.mark_verified(&u);
                DONE
            }

            // ---- conversations privées
            "listDms" => {
                let ids: Vec<String> = st.dms.keys().chain(st.spaces.keys().filter(|k| k.starts_with('g'))).filter(|i| !st.is_hidden(i)).cloned().collect();
                let mut v: Vec<_> = ids.iter().filter_map(|i| st.view_dm(i)).collect();
                // Cachée mais rouverte comme neuve : elle reste dans la liste, comme n'importe quelle autre.
                let blank: Vec<_> = st.blank_since.keys().filter(|i| st.is_hidden(i)).filter_map(|i| Some((i.clone(), st.dms.get(i)?.peer.clone()))).collect();
                v.extend(blank.iter().map(|(i, u)| st.blank_dm(i, u)));
                v.sort_by_key(|d| -d.last_message_at.unwrap_or(0));
                ok(v)
            }
            "openDm" => {
                let u = s("userId")?;
                let id = st.open_dm(&u)?;
                if st.is_hidden(&id) {
                    return ok(st.blank_dm(&id, &u));
                }
                st.emit_space(&id);
                ok(st.view_dm(&id))
            }
            "createGroupDm" => {
                let id = st.create_group(get(a, "userIds")?, &get::<Option<String>>(a, "name")?.unwrap_or_default())?;
                ok(st.view_dm(&id))
            }
            "addToGroupDm" => {
                let id = s("dmId")?;
                for u in get::<Vec<String>>(a, "userIds")? {
                    st.can_talk(&u)?;
                    st.server_op(&id, Op::AddMember { user: u.clone(), invite_code_hash: String::new() })?;
                    st.welcome(&u, &id);
                }
                DONE
            }
            "leaveGroupDm" => {
                st.server_op(&s("dmId")?, Op::Leave)?;
                DONE
            }
            "closeDm" => {
                let id = s("dmId")?;
                if let Some(d) = st.dms.get_mut(&id) {
                    d.open = false;
                }
                st.save_dm(&id);
                st.emit(CoreEvent::DmRemoved { dm_id: id });
                DONE
            }
            "acceptMessageRequest" => {
                let id = s("dmId")?;
                if let Some(d) = st.dms.get_mut(&id) {
                    d.request = false;
                }
                st.save_dm(&id);
                st.emit_space(&id);
                DONE
            }
            "declineMessageRequest" => {
                let id = s("dmId")?;
                st.drop_chan(&id);
                st.dms.remove(&id);
                st.store.delete_record("dm", &id)?;
                st.emit(CoreEvent::DmRemoved { dm_id: id });
                DONE
            }
            "setDmEphemeral" => {
                let (id, sec): (String, Option<u64>) = (s("dmId")?, get(a, "seconds")?);
                if st.dms.contains_key(&id) {
                    st.set_dm_ephemeral(&id, sec)?;
                } else {
                    st.server_op(&id, Op::UpdateChannel { id: id.clone(), name: None, topic: None, ephemeral_seconds: Some(sec), slowmode_seconds: None, user_limit: None, overwrites: None })?;
                }
                DONE
            }
            "wipeMyMessages" => {
                st.wipe_mine(&s("spaceId")?)?;
                DONE
            }

            // ---- serveurs
            "listServers" => {
                let mut v: Vec<_> = st.spaces.keys().filter(|k| k.starts_with('s') && !st.is_hidden(k)).filter_map(|i| st.view_server(i)).collect();
                v.sort_by_key(|s| s.position);
                ok(v)
            }
            "deleteServer" => {
                let id = s("serverId")?;
                st.server_op(&id, Op::DeleteServer)?;
                DONE
            }
            "leaveServer" => {
                st.server_op(&s("serverId")?, Op::Leave)?;
                DONE
            }
            "transferOwnership" => {
                st.server_op(&s("serverId")?, Op::TransferOwnership { to: s("userId")? })?;
                DONE
            }
            "setServerMuted" => {
                let id = s("serverId")?;
                st.set_muted(&id, &id, get(a, "muted")?, get(a, "seconds")?);
                DONE
            }
            "setChannelMuted" => {
                let id = s("channelId")?;
                let sid = st.space_of_channel(&id)?;
                st.set_muted(&sid, &id, get(a, "muted")?, get(a, "seconds")?);
                DONE
            }
            "reorderServers" => {
                for (i, id) in get::<Vec<String>>(a, "serverIds")?.iter().enumerate() {
                    if let Some(sp) = st.spaces.get_mut(id) {
                        sp.rec.position = i as i32;
                    }
                    st.save_space(id);
                    st.emit_space(id);
                }
                DONE
            }
            "markServerRead" => {
                let id = s("serverId")?;
                let chans: Vec<_> = st.chans.iter().filter(|(_, r)| r.space == id && r.unread > 0).map(|(c, _)| c.clone()).collect();
                for c in chans {
                    if let Some(m) = st.log(&c).last().map(|m| m.id.clone()) {
                        st.mark_read(&c, &m, false);
                    }
                }
                DONE
            }
            "setNickname" => {
                st.server_op(&s("serverId")?, Op::SetNickname { user: s("userId")?, nickname: get(a, "nickname")? })?;
                DONE
            }

            // ---- salons
            "createChannel" => {
                let sid = s("serverId")?;
                let forum = get::<Option<bool>>(a, "forum")?.unwrap_or(false);
                let tail = if forum { declined_proto::extra::tail(&st.forum_extra(None, get::<Option<Vec<ForumTagInput>>>(a, "tags")?.unwrap_or_default())?) } else { Vec::new() };
                let op = st.server_op_with(&sid, Op::CreateChannel { name: s("name")?, kind: get(a, "kind")?, category_id: get(a, "categoryId")?, private: get(a, "private")? }, tail)?;
                ok(channel(st, &sid, &child('c', &op)))
            }
            "updateChannel" => {
                let id = s("channelId")?;
                let sid = st.space_of_channel(&id)?;
                let mut ow = get::<Option<Vec<PermissionOverwrite>>>(a, "overwrites")?.map(|v| overwrites_to_wire(&v));
                if let Some(private) = get::<Option<bool>>(a, "private")? {
                    let mut v = match ow.take() {
                        Some(v) => v,
                        None => st.spaces[&sid].log.state().channels[&id].overwrites.clone(),
                    };
                    set_private(&mut v, &sid, &st.me, private);
                    ow = Some(v);
                }
                let tail = match get::<Option<Vec<ForumTagInput>>>(a, "tags")? {
                    Some(tags) => declined_proto::extra::tail(&st.forum_extra(Some(&id), tags)?),
                    None => Vec::new(),
                };
                st.server_op_with(&sid, Op::UpdateChannel {
                    id: id.clone(),
                    name: get(a, "name")?,
                    topic: get(a, "topic")?,
                    ephemeral_seconds: patch(a, "ephemeralSeconds")?,
                    slowmode_seconds: get(a, "slowmodeSeconds")?,
                    user_limit: get(a, "userLimit")?,
                    overwrites: ow,
                }, tail)?;
                ok(channel(st, &sid, &id))
            }
            "deleteChannel" => {
                let id = s("channelId")?;
                let sid = st.space_of_channel(&id)?;
                st.server_op(&sid, Op::DeleteChannel { id })?;
                DONE
            }
            "createCategory" => {
                let sid = s("serverId")?;
                let id = child('k', &st.server_op(&sid, Op::CreateCategory { name: s("name")? })?);
                ok(st.view_server(&sid).and_then(|x| x.categories.into_iter().find(|c| c.id == id)))
            }
            "updateCategory" => {
                let id = s("categoryId")?;
                if let Some(name) = get::<Option<String>>(a, "name")? {
                    let sid = st.space_of_category(&id)?;
                    st.server_op(&sid, Op::UpdateCategory { id, name })?;
                }
                DONE
            }
            "deleteCategory" => {
                let id = s("categoryId")?;
                let sid = st.space_of_category(&id)?;
                st.server_op(&sid, Op::DeleteCategory { id })?;
                DONE
            }
            "moveCategory" => {
                let id = s("categoryId")?;
                let sid = st.space_of_category(&id)?;
                let state = st.spaces[&sid].log.state();
                let mut all: Vec<_> = state.categories.values().filter(|c| c.id != id).map(|c| (c.position, c.id.clone())).collect();
                all.sort();
                all.insert((get::<i32>(a, "position")?.max(0) as usize).min(all.len()), (0, id.clone()));
                let moves: Vec<_> = all
                    .into_iter()
                    .enumerate()
                    .filter(|(i, (_, c))| state.categories[c].position != *i as i32)
                    .map(|(i, (_, c))| Op::MoveCategory { id: c, position: i as i32 })
                    .collect();
                for m in moves {
                    st.server_op(&sid, m)?;
                }
                DONE
            }
            "moveChannel" => {
                let id = s("channelId")?;
                let sid = st.space_of_channel(&id)?;
                let (cat, pos): (Option<String>, i32) = (get(a, "categoryId")?, get(a, "position")?);
                // Les positions du salon d'arrivée sont renumérotées pour rester sans doublon.
                let state = st.spaces[&sid].log.state();
                let mut sib: Vec<_> = state.channels.values().filter(|c| c.category_id == cat && c.id != id).map(|c| (c.position, c.id.clone())).collect();
                sib.sort();
                let at = (pos.max(0) as usize).min(sib.len());
                sib.insert(at, (0, id.clone()));
                let moves: Vec<_> = sib
                    .into_iter()
                    .enumerate()
                    .filter(|(i, (_, c))| *c == id || state.channels[c].position != *i as i32)
                    .map(|(i, (_, c))| Op::MoveChannel { id: c, category_id: cat.clone(), position: i as i32 })
                    .collect();
                for m in moves {
                    st.server_op(&sid, m)?;
                }
                DONE
            }
            "setCategoryCollapsed" => {
                let id = s("categoryId")?;
                let on: bool = get(a, "collapsed")?;
                let sid = st.space_of_category(&id)?;
                if let Some(sp) = st.spaces.get_mut(&sid) {
                    if on { sp.rec.collapsed.insert(id) } else { sp.rec.collapsed.remove(&id) };
                }
                st.save_space(&sid);
                st.emit_space(&sid);
                DONE
            }

            // ---- rôles et modération
            "createRole" => {
                let sid = s("serverId")?;
                let id = child('r', &st.server_op(&sid, Op::CreateRole { name: s("name")? })?);
                ok(role(st, &sid, &id))
            }
            "updateRole" => {
                let (sid, id) = (s("serverId")?, s("roleId")?);
                let mut color: Option<Option<String>> = patch(a, "color")?;
                // Dégradé : la seconde couleur voyage à la suite. La changer seule reprend la première.
                let extra = match patch::<String>(a, "color2")? {
                    None => Vec::new(),
                    Some(c2) => {
                        if color.is_none() {
                            let sp = st.spaces.get(&sid).ok_or(Fail::from("serveur introuvable"))?;
                            color = Some(sp.log.state().roles.iter().find(|r| r.id == id).and_then(|r| r.color.clone()));
                        }
                        let color2 = c2.as_deref().filter(|c| !c.is_empty()).map(|c| declined_proto::extra::parse_colour(c).ok_or(Fail::from("Couleur invalide."))).transpose()?;
                        declined_proto::extra::tail(&declined_proto::extra::RoleExtra { color2 })
                    }
                };
                let kind = Op::UpdateRole {
                    id: id.clone(),
                    name: get(a, "name")?,
                    color,
                    hoist: get(a, "hoist")?,
                    mentionable: get(a, "mentionable")?,
                    permissions: get::<Option<Vec<Permission>>>(a, "permissions")?.map(|p| perms_from_slice(&p)),
                };
                st.server_op_with(&sid, kind, extra)?;
                ok(role(st, &sid, &id))
            }
            "deleteRole" => {
                st.server_op(&s("serverId")?, Op::DeleteRole { id: s("roleId")? })?;
                DONE
            }
            "reorderRoles" => {
                let sid = s("serverId")?;
                let ids: Vec<String> = get::<Vec<String>>(a, "roleIds")?.into_iter().filter(|r| *r != sid).collect();
                st.server_op(&sid, Op::ReorderRoles { ids })?;
                DONE
            }
            "setMemberRoles" => {
                let sid = s("serverId")?;
                let roles = get::<Vec<String>>(a, "roleIds")?.into_iter().filter(|r| *r != sid).collect();
                st.server_op(&sid, Op::SetMemberRoles { user: s("userId")?, roles })?;
                DONE
            }
            "kickMember" => {
                st.bot_purge()?;
                st.server_op(&s("serverId")?, Op::Kick { user: s("userId")?, reason: get::<Option<String>>(a, "reason")?.unwrap_or_default() })?;
                DONE
            }
            "banMember" => {
                st.bot_purge()?;
                let (sid, u) = (s("serverId")?, s("userId")?);
                let since = now_ms() - get::<i64>(a, "deleteMessagesSeconds").unwrap_or(0) * 1000;
                st.server_op(&sid, Op::Ban { user: u.clone(), reason: get::<Option<String>>(a, "reason")?.unwrap_or_default() })?;
                // Suppression de ses messages récents, salon par salon.
                let chans: Vec<_> = st.chans.iter().filter(|(_, r)| r.space == sid).map(|(c, _)| c.clone()).collect();
                for c in chans {
                    let ids: Vec<_> = st.log(&c).messages().filter(|m| m.author == u && m.at > since).map(|m| m.id.clone()).collect();
                    for msg in ids {
                        let _ = st.publish(&c, MsgOpKind::Delete { msg, of: Some(u.clone()) });
                    }
                }
                DONE
            }
            "unbanMember" => {
                st.server_op(&s("serverId")?, Op::Unban { user: s("userId")? })?;
                DONE
            }
            "timeoutMember" => {
                st.timeout_member(&s("serverId")?, &s("userId")?, get(a, "seconds")?)?;
                DONE
            }
            "listAuditLog" => {
                let (user, action, before) = (get::<Option<String>>(a, "userId")?, get::<Option<String>>(a, "action")?, get::<Option<String>>(a, "before")?);
                ok(st.audit_log(&s("serverId")?, user.as_deref(), action.as_deref(), before.as_deref(), get(a, "limit")?)?)
            }
            "listBans" => {
                let sid = s("serverId")?;
                let sp = st.spaces.get(&sid).ok_or(Fail::from("serveur introuvable"))?;
                ok(sp.log.state().bans.iter().map(|(u, b)| Ban { server_id: sid.clone(), user_id: u.clone(), reason: b.reason.clone(), banned_at: b.at, banned_by: b.by.clone() }).collect::<Vec<_>>())
            }
            "renameEmoji" => {
                st.server_op(&s("serverId")?, Op::RenameEmoji { id: s("emojiId")?, name: emoji_name(&s("name")?) })?;
                DONE
            }
            "deleteEmoji" => {
                st.server_op(&s("serverId")?, Op::DeleteEmoji { id: s("emojiId")? })?;
                DONE
            }
            "deleteWebhook" => {
                match get::<Option<String>>(a, "dmId")? {
                    Some(dm) => st.remove_own_hook(&dm, &s("webhookId")?)?,
                    None => st.remove_hook(&s("serverId")?, &s("webhookId")?)?,
                }
                DONE
            }
            "deleteSound" => {
                st.server_op(&s("serverId")?, Op::DeleteSound { id: s("soundId")? })?;
                DONE
            }

            // ---- messages
            "listMessages" | "getMessagesAround" => {
                let chan = s("channelId")?;
                if !st.grants(&st.me, &chan).has(Permission::ViewChannel) {
                    return Err("Cette conversation n'est plus accessible.".into());
                }
                if st.is_hidden(&chan) {
                    let Some(since) = st.blank_since.get(&chan).copied() else { return ok(MessagePage { messages: Vec::new(), has_more_before: false, has_more_after: false }) };
                    let ids = st.log(&chan).messages().filter(|m| m.at >= since).map(|m| m.id.clone()).collect();
                    return ok(st.view_page(&chan, ids, false, false));
                }
                let limit = get::<usize>(a, "limit")?.clamp(1, 200);
                let now = st.safe_now();
                // Repère perdu (message supprimé) : une erreur, surtout pas une autre page.
                let mark = |st: &mut State, k: &str, next| get::<Option<String>>(a, k)?.map(|m| st.page_mark(&chan, &m, next)).transpose();
                let (before, after) = (mark(st, "before", true)?, mark(st, "after", false)?);
                let (start, end) = (after.as_ref().map(|m| m.1), before.as_ref().map(|m| m.1));
                let (before, after) = (before.and_then(|m| m.0), after.and_then(|m| m.0));
                let log = st.log(&chan);
                let (v, before, after) = if method == "getMessagesAround" {
                    log.around(&s("messageId")?, limit, now)
                } else if let Some(id) = after {
                    let (v, more) = log.page_after(&id, limit, now);
                    (v, true, more)
                } else {
                    let (v, more) = log.page(before.as_deref(), limit, now);
                    (v, more, before.is_some())
                };
                let ids = v.into_iter().map(|m| m.id.clone()).collect();
                let mut page = st.view_page(&chan, ids, before, after);
                if get::<Option<bool>>(a, "notices")? == Some(true) {
                    st.add_notices(&chan, &mut page, start, end);
                }
                ok(page)
            }
            "cancelCapsule" => {
                st.cancel_capsule(&s("channelId")?, &s("messageId")?)?;
                DONE
            }
            "listMedia" => {
                let limit = get::<Option<usize>>(a, "limit")?.unwrap_or(30);
                ok(st.list_media(&s("channelId")?, get::<Option<String>>(a, "before")?.as_deref(), limit)?)
            }
            "editMessage" => {
                let (chan, msg, content) = (s("channelId")?, s("messageId")?, s("content")?);
                let m = st.log(&chan).get(&msg).cloned().ok_or(Fail::from("message introuvable"))?;
                if m.author != st.me {
                    return Err("Seul l'auteur peut modifier un message.".into());
                }
                if m.once {
                    return Err("Un message à lecture unique ne se modifie pas.".into());
                }
                if m.capsule.is_some() {
                    return Err("Une capsule ne se modifie pas. Tu peux l'annuler.".into());
                }
                if m.poll.is_some() || m.attachments.iter().any(|a| a.voice.is_some()) {
                    return Err("Un sondage ou un message vocal ne se modifie pas.".into());
                }
                if content.trim().is_empty() && m.attachments.is_empty() {
                    return Err("Un message ne peut pas être vide.".into());
                }
                st.publish(&chan, MsgOpKind::Edit { msg: msg.clone(), content: content.trim_end().into(), expires: m.expires_at })?;
                ok(st.view_message(&chan, &msg))
            }
            "deleteMessage" => {
                let (chan, msg) = (s("channelId")?, s("messageId")?);
                let author = st.log(&chan).get(&msg).map(|m| m.author.clone()).ok_or(Fail::from("message introuvable"))?;
                if author != st.me && !st.grants(&st.me, &chan).has(Permission::ManageMessages) {
                    return Err("Tu n'as pas la permission de supprimer ce message.".into());
                }
                st.publish(&chan, MsgOpKind::Delete { msg, of: (author != st.me).then_some(author) })?;
                DONE
            }
            "sendPoll" => {
                let hours: Option<i64> = get(a, "durationHours")?;
                if hours.is_some_and(|h| !(1..=14 * 24).contains(&h)) {
                    return Err("Un sondage dure entre une heure et quatorze jours.".into());
                }
                let spec = PollSpec { question: s("question")?, options: get(a, "options")?, multi: get(a, "multi")?, ends_at: hours.map(|h| now_ms() + h * 3_600_000) };
                ok(st.send_poll(&s("channelId")?, spec)?)
            }
            "closePoll" => {
                let (chan, msg) = (s("channelId")?, s("messageId")?);
                let m = st.log(&chan).get(&msg).cloned().filter(|m| m.poll.is_some()).ok_or(Fail::from("Ce sondage n'existe plus."))?;
                if m.author != st.me && !st.grants(&st.me, &chan).has(Permission::ManageMessages) {
                    return Err("Seul son auteur ou la modération clôt un sondage.".into());
                }
                let extra = declined_proto::extra::PostExtra { close: true, ..Default::default() };
                st.publish_with(&chan, MsgOpKind::Vote { msg, choices: Vec::new() }, extra, |_, _| Ok(())).map(|_| Value::Null)
            }
            "votePoll" => st.vote(&s("channelId")?, &s("messageId")?, get(a, "choices")?).map(|_| Value::Null),
            "clearReactions" => {
                let (chan, msg) = (s("channelId")?, s("messageId")?);
                if !st.grants(&st.me, &chan).has(Permission::ManageMessages) {
                    return Err("Il faut pouvoir gérer les messages pour retirer les réactions des autres.".into());
                }
                let only: Option<EmojiRef> = get(a, "emoji")?;
                let all = st.log(&chan).get(&msg).ok_or(Fail::from("message introuvable"))?.reactions.clone();
                for (emoji, people, _) in all.into_iter().filter(|r| only.as_ref().is_none_or(|e| crate::channel_log::emoji_key(e) == crate::channel_log::emoji_key(&r.0))) {
                    for u in people {
                        let extra = declined_proto::extra::PostExtra { of: Some(u).filter(|u| *u != st.me), ..Default::default() };
                        st.publish_with(&chan, MsgOpKind::Unreact { msg: msg.clone(), emoji: emoji.clone() }, extra, |_, _| Ok(()))?;
                    }
                }
                DONE
            }
            "createEvent" | "updateEvent" => {
                let (sid, e): (String, declined_proto::extra::Event) = (
                    s("serverId")?,
                    declined_proto::extra::Event { name: s("name")?, text: get::<Option<String>>(a, "text")?.unwrap_or_default(), channel: get(a, "channelId")?, place: get::<Option<String>>(a, "place")?.unwrap_or_default(), start: get(a, "startsAt")?, end: get(a, "endsAt")? },
                );
                let id = if method == "updateEvent" { Some(s("eventId")?) } else { None };
                let id = st.save_event(&sid, id, e)?;
                ok(st.view_server(&sid).and_then(|v| v.events.into_iter().find(|x| x.id == id)))
            }
            "deleteEvent" => {
                st.remove_event(&s("serverId")?, &s("eventId")?)?;
                DONE
            }
            "joinEvent" => {
                st.join_event(&s("serverId")?, &s("eventId")?, get(a, "going")?)?;
                DONE
            }
            "addReaction" | "removeReaction" | "pinMessage" | "unpinMessage" => {
                let (chan, msg) = (s("channelId")?, s("messageId")?);
                let kind = match method {
                    "addReaction" => MsgOpKind::React { msg, emoji: get(a, "emoji")? },
                    "removeReaction" => {
                        // `userId` : la réaction d'un autre, pour qui gère les messages.
                        let of = get::<Option<String>>(a, "userId")?.filter(|u| *u != st.me);
                        if of.is_some() && !st.grants(&st.me, &chan).has(Permission::ManageMessages) {
                            return Err("Il faut pouvoir gérer les messages pour retirer la réaction d'un autre.".into());
                        }
                        let extra = declined_proto::extra::PostExtra { of, ..Default::default() };
                        return st.publish_with(&chan, MsgOpKind::Unreact { msg, emoji: get(a, "emoji")? }, extra, |_, _| Ok(())).map(|_| Value::Null);
                    }
                    "pinMessage" => MsgOpKind::Pin { msg },
                    _ => MsgOpKind::Unpin { msg },
                };
                let burst = method == "addReaction" && get::<Option<bool>>(a, "burst")?.unwrap_or(false);
                let extra = declined_proto::extra::PostExtra { tags: if burst { vec![crate::channel_log::SUPER] } else { Vec::new() }, ..Default::default() };
                st.publish_with(&chan, kind, extra, |_, _| Ok(()))?;
                DONE
            }
            "listPins" => {
                let chan = s("channelId")?;
                if st.is_hidden(&chan) {
                    return Ok(json!([]));
                }
                let mut ids: Vec<_> = st.log(&chan).pinned().into_iter().map(|m| m.id.clone()).collect();
                ids.reverse();
                ok(st.view_page(&chan, ids, false, false).messages)
            }
            // ---- lecture unique et conversations cachées
            "openOnce" => ok(st.open_once(&s("channelId")?, &s("messageId")?)?),
            "closeOnce" => {
                st.close_once(&s("messageId")?);
                DONE
            }
            "setHiddenCode" => {
                let (current, code): (Option<String>, Option<String>) = (get(a, "current")?, get(a, "code")?);
                st.set_hidden_code(current.as_deref(), code.as_deref())?;
                DONE
            }
            "hideConversation" => {
                if let Some(c) = get::<Option<String>>(a, "code")? {
                    st.use_hidden_code(&c)?;
                }
                st.hide_conversation(&s("id")?, get(a, "hidden")?)?;
                DONE
            }
            "openHidden" => {
                st.open_hidden(&s("code")?)?;
                DONE
            }
            "closeHidden" => {
                st.close_hidden();
                DONE
            }
            "listMentions" => ok(st.recent_mentions()),
            "searchMessages" => ok(st.search(&serde_json::from_value(a.clone())?)?),
            "markRead" => {
                st.mark_read(&s("channelId")?, &s("messageId")?, true);
                DONE
            }
            "markUnread" => {
                st.mark_unread(&s("channelId")?, &s("messageId")?)?;
                DONE
            }
            "setTyping" => {
                if st.settings.send_typing {
                    let chan = s("channelId")?;
                    let scope = st.scope(&chan)?;
                    for u in st.recipients(&chan) {
                        st.enqueue(&u, &AppPayload::Typing { scope: scope.clone() }, false, None);
                    }
                }
                DONE
            }
            // La file d'envoi réessaie toute seule : « renvoyer » force un essai immédiat.
            "resendMessage" => {
                let all: Vec<_> = st.outbox.keys().cloned().collect();
                st.dirty.extend(all);
                st.wake.notify_one();
                DONE
            }

            // ---- forums
            "listForumPosts" => ok(st.forum_posts(&s("channelId")?)?),
            // ---- fils
            "createThread" => {
                let op = st.publish(&s("channelId")?, MsgOpKind::CreateThread { root: get(a, "messageId")?, name: s("name")? })?;
                ok(st.view_thread(&child('t', &op)))
            }
            "listThreads" => {
                let chan = s("channelId")?;
                let ids: Vec<_> = st.chans.iter().filter(|(_, r)| r.parent.as_deref() == Some(&chan)).map(|(c, _)| c.clone()).collect();
                let mut v: Vec<_> = ids.iter().filter_map(|i| st.view_thread(i)).collect();
                v.sort_by_key(|t| -t.last_message_at.unwrap_or(t.created_at));
                ok(v)
            }
            "updateThread" => {
                let id = s("threadId")?;
                let parent = st.chans.get(&id).and_then(|r| r.parent.clone()).ok_or(Fail::from("fil introuvable"))?;
                let t = st.log(&parent).threads.get(&id).cloned().ok_or(Fail::from("fil introuvable"))?;
                if t.owner != st.me && !st.grants(&st.me, &parent).has(Permission::ManageThreads) {
                    return Err("Tu n'as pas la permission de modifier ce fil.".into());
                }
                st.publish(&parent, MsgOpKind::UpdateThread { thread_id: id.clone(), name: get(a, "name")?, archived: get(a, "archived")? })?;
                ok(st.view_thread(&id))
            }
            "deleteThread" => {
                let id = s("threadId")?;
                let parent = st.chans.get(&id).and_then(|r| r.parent.clone()).ok_or(Fail::from("fil introuvable"))?;
                let t = st.log(&parent).threads.get(&id).cloned().ok_or(Fail::from("fil introuvable"))?;
                if t.owner != st.me && !st.grants(&st.me, &parent).has(Permission::ManageThreads) {
                    return Err("Tu n'as pas la permission de supprimer ce fil.".into());
                }
                let extra = declined_proto::extra::PostExtra { gone: true, ..Default::default() };
                st.publish_with(&parent, MsgOpKind::UpdateThread { thread_id: id, name: None, archived: Some(true) }, extra, |_, _| Ok(())).map(|_| Value::Null)
            }
            "joinThread" | "leaveThread" => {
                let id = s("threadId")?;
                if let Some(r) = st.chans.get_mut(&id) {
                    r.joined = method == "joinThread";
                }
                st.save_chan(&id);
                st.emit_thread(&id);
                DONE
            }

            // ---- fichiers
            "attachmentName" => ok(st.file(&s("attachmentId")?).map(|f| f.name).unwrap_or_else(|| "fichier".into())),

            // ---- vocal
            "joinVoice" => ok(st.voice_join(&s("channelId")?, false, false, tor)?),
            "startDmCall" => ok(st.voice_join(&s("dmId")?, true, get(a, "video")?, tor)?),
            "acceptCall" => ok(st.voice_join(&s("dmId")?, false, false, tor)?),
            "declineCall" => {
                st.voice_decline(&s("dmId")?)?;
                DONE
            }
            "leaveVoice" => {
                st.voice_leave();
                DONE
            }
            "setSelfMute" => {
                let v = get(a, "muted")?;
                st.voice_set(|p| p.mute = v).map(|_| Value::Null)
            }
            "setSelfDeaf" => {
                let v = get(a, "deafened")?;
                st.voice_set(|p| p.deaf = v).map(|_| Value::Null)
            }
            "setVideo" => {
                let v = get(a, "enabled")?;
                st.voice_set(|p| p.video = v).map(|_| Value::Null)
            }
            "setScreenShare" => {
                let v = get(a, "enabled")?;
                st.voice_set(|p| p.streaming = v).map(|_| Value::Null)
            }
            "playSound" => st.play_sound(&s("soundId")?).map(|_| Value::Null),
            "micAsk" => st.mic_ask(&s("userId")?).map(|_| Value::Null),
            "micAnswer" => st.mic_answer(&s("userId")?, get(a, "accept")?).map(|_| Value::Null),
            "micPass" => st.mic_pass(&s("userId")?, get(a, "on")?).map(|_| Value::Null),
            "filmOpen" => st.film_open(&s("messageId")?, &s("attachmentId")?).map(|_| Value::Null),
            "filmState" => st.film_state(&s("attachmentId")?, get(a, "playing")?, get(a, "positionMs")?).map(|_| Value::Null),
            "filmReady" => st.film_ready(&s("attachmentId")?, get(a, "percent")?).map(|_| Value::Null),
            "filmJoin" => st.film_join(&s("attachmentId")?, get(a, "join")?).map(|_| Value::Null),
            "setWhisper" => {
                let to: Vec<String> = get(a, "userIds")?;
                st.set_whisper(to).map(|_| Value::Null)
            }
            "getVoiceStates" => ok(st.voice.rooms.keys().map(|c| (c.clone(), st.view_voice(c))).collect::<std::collections::BTreeMap<_, _>>()),
            "serverMuteMember" => {
                let m = VoiceMsg::ServerMute { user: s("userId")?, muted: get(a, "muted")? };
                st.voice_moderate(&s("channelId")?, &s("userId")?, m).map(|_| Value::Null)
            }
            "moveMember" => st.voice_move(&s("channelId")?, &s("userId")?, &s("toChannelId")?).map(|_| Value::Null),
            "disconnectMember" => {
                let m = VoiceMsg::Disconnect { user: s("userId")? };
                st.voice_moderate(&s("channelId")?, &s("userId")?, m).map(|_| Value::Null)
            }
            other => Err(Fail(format!("commande inconnue : {other}"))),
        }
    }
}

/// Les mots de vérification sont obligatoires : l'interface doit dire qu'ils ont été comparés.
fn confirmed(a: &Value) -> Res<()> {
    if a["wordsConfirmed"].as_bool() == Some(true) { Ok(()) } else { Err("Compare d'abord les mots de vérification.".into()) }
}

fn forget_token(st: &mut State, uid: &str) {
    if !st.everyone().iter().any(|u| u == uid) {
        st.forget_tokens(uid);
    }
}

fn channel(st: &State, sid: &str, id: &str) -> Option<Channel> {
    st.view_server(sid)?.channels.into_iter().find(|c| c.id == id)
}

fn role(st: &State, sid: &str, id: &str) -> Option<Role> {
    st.view_server(sid)?.roles.into_iter().find(|r| r.id == id)
}

/// Bascule « salon privé » : @everyone ne voit plus, moi si.
fn set_private(v: &mut Vec<crate::server_state::WireOverwrite>, sid: &str, me: &str, private: bool) {
    use crate::server_state::WireOverwrite;
    let view = Permission::ViewChannel.bit();
    if !v.iter().any(|o| o.is_role && o.target == sid) {
        v.push(WireOverwrite { target: sid.into(), is_role: true, allow: 0, deny: 0 });
    }
    let e = v.iter_mut().find(|o| o.is_role && o.target == sid).expect("ajouté");
    if private {
        e.deny |= view;
        e.allow &= !view;
        if !v.iter().any(|o| !o.is_role && o.target == me) {
            v.push(WireOverwrite { target: me.into(), is_role: false, allow: view, deny: 0 });
        }
    } else {
        e.deny &= !view;
    }
    v.retain(|o| o.allow != 0 || o.deny != 0);
}

/// Contenu d'un fichier de secours, déchiffré.
struct Opened {
    backup: Backup,
    cues: Vec<(String, String, Vec<u8>)>,
    mine: Personal,
    capsules: Vec<Vec<CapsuleBackup>>,
    stickers: Vec<(String, crate::engine::stickers::MySticker)>,
    account: Option<AccountBackup>,
}

async fn open_backup(path: String, password: String) -> Res<Opened> {
    tokio::task::spawn_blocking(move || {
        let raw = crate::disk::read(Path::new(&path)).map_err(|_| Fail::from("Fichier illisible."))?;
        let plain = backup::import(&raw, &password).map_err(|_| Fail::from("wrong_password"))?;
        let (backup, rest): (Backup, &[u8]) = postcard::take_from_bytes(&plain).map_err(|_| Fail::from("Ce fichier de secours vient d'une version trop différente."))?;
        // À la suite depuis la 1.0.4 : absents d'un fichier plus ancien.
        let (cues, rest) = postcard::take_from_bytes(rest).unwrap_or((Vec::new(), &[]));
        // Puis, depuis la 1.0.5, mes sons et le style de mon profil.
        let (mine, rest) = postcard::take_from_bytes(rest).unwrap_or((Personal::default(), &[]));
        // Puis, depuis la 1.0.6, les capsules : le compte principal, puis chaque identité.
        let (capsules, rest) = postcard::take_from_bytes(rest).unwrap_or((Vec::new(), &[]));
        // Puis mes autocollants.
        let (stickers, rest) = postcard::take_from_bytes(rest).unwrap_or((Vec::new(), &[]));
        // Puis, depuis la 1.1.0, la racine du compte, s'il a (ou a eu) plusieurs appareils.
        let account = postcard::from_bytes(rest).unwrap_or_default();
        Ok(Opened { backup, cues, mine, capsules, stickers, account })
    })
    .await
    .map_err(|e| Fail(e.to_string()))?
}

/// Contenu d'un petit fichier son choisi dans l'appli.
/// Ajouté à la suite du fichier de secours depuis la 1.0.5 (ignoré avant).
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Personal {
    sounds: Vec<(String, crate::engine::sounds::MySound)>,
    extra: declined_proto::extra::CardExtra,
}

async fn sound_file(e: &Engine, path: &str) -> Res<Vec<u8>> {
    let (_, src) = e.take_source(path)?;
    tokio::task::spawn_blocking(move || match src {
        Err(b) => Ok(b),
        Ok(p) if crate::disk::len(&p)? > 8 << 20 => Err("Ce son est trop lourd.".into()),
        Ok(p) => Ok(crate::disk::read(&p)?),
    })
    .await
    .map_err(|e| Fail(e.to_string()))?
}

fn emoji_name(n: &str) -> String {
    n.trim().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(32).collect()
}

/// Arrête des moteurs : quand elle rend la main, ils n'ont plus ni base ouverte ni raison de rester en
/// mémoire. Rend la fermeture de leurs réseaux, à attendre à part. `alt` : prépare d'abord la contrainte.
async fn shut(alt: Option<&Path>, all: Vec<Arc<Engine>>) -> tokio::task::JoinSet<()> {
    let mut quiet = tokio::task::JoinSet::new();
    for e in &all {
        let e = e.clone();
        quiet.spawn(async move { e.quiet().await });
    }
    quiet.join_all().await;
    if let Some(p) = alt {
        if let Err(x) = write_duress_to(p, &all).await {
            tracing::warn!("contrainte : {x}");
        }
    }
    let mut nets = tokio::task::JoinSet::new();
    for e in all {
        nets.spawn(e.close_net().await);
        match Store::memory() {
            Ok(empty) => e.st.lock().await.store = empty,
            Err(x) => tracing::error!("fermeture : {x}"),
        }
    }
    nets
}

/// Fichier de la contrainte. Le moteur principal en premier. Le même travail est fait que la fonction serve
/// ou non : ni la taille ni la durée ne le disent.
async fn write_duress_to(p: &Path, all: &[Arc<Engine>]) -> Res<()> {
    let mut signing = tokio::task::JoinSet::new();
    for e in all {
        let e = e.clone();
        signing.spawn(async move { (e.device_secret, e.st.lock().await.duress_orders()) });
    }
    let accounts = signing.join_all().await;
    let d = {
        let st = all.first().ok_or(Fail::from("locked"))?.st.lock().await;
        match st.store.get::<Duress>("duress")? {
            Some(d) => d,
            None => {
                let (lock, to) = duress::create(None);
                let d = Duress::new(lock, to, None);
                st.store.put("duress", &d)?;
                d
            }
        }
    };
    let (username, display_name) = d.names();
    let mut package = postcard::to_allocvec(&DuressPackage { accounts, username, display_name })?;
    if !d.set {
        package.fill(0);
    }
    let p = p.to_path_buf();
    tokio::task::spawn_blocking(move || write_atomic(&p, &[d.lock, duress::seal(&d.to, &package)?].concat())).await.map_err(|e| Fail(e.to_string()))?
}

/// Écrit à côté, relit, puis remplace : jamais de fichier à moitié écrit. Un fichier à la fois, et un nom
/// provisoire propre à chacun : l'en-tête du coffre ne peut pas être confondu avec un autre.
fn write_atomic(p: &Path, b: &[u8]) -> Res<()> {
    use std::io::Write;
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut name = p.file_name().ok_or(Fail::from("chemin"))?.to_os_string();
    name.push(".tmp");
    let tmp = p.with_file_name(name);
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(b)?;
    f.sync_all()?;
    drop(f);
    if std::fs::read(&tmp)? != b {
        let _ = std::fs::remove_file(&tmp);
        return Err("Le disque n'enregistre pas correctement.".into());
    }
    std::fs::rename(&tmp, p)?;
    Ok(())
}

/// Remplace « $0 », « $1 »… par l'identifiant du fichier joint de ce rang.
fn numbered(v: Value, files: &[crate::channel_log::AttachmentMeta]) -> Value {
    match v {
        Value::String(s) => match s.strip_prefix('$').and_then(|n| n.parse::<usize>().ok()).and_then(|i| files.get(i)) {
            Some(f) => json!(f.id),
            None => Value::String(s),
        },
        Value::Array(l) => l.into_iter().map(|x| numbered(x, files)).collect(),
        Value::Object(m) => m.into_iter().map(|(k, x)| (k, numbered(x, files))).collect(),
        v => v,
    }
}
