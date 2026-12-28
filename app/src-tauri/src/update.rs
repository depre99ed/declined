//! Mises à jour, comme dans Rewind : l'appli cherche, prévient, et n'installe qu'à la demande.
//!
//! - Une seule adresse, fixée à la compilation (`DECLINED_UPDATE_URL`), sans aucun identifiant.
//! - Rien n'est cru avant la vérification de la signature hybride de l'éditeur, qui couvre la
//!   version, l'adresse, la taille, l'empreinte de l'installeur et les nouveautés affichées.
//! - Une version égale ou plus ancienne est refusée (pas de retour vers une faille corrigée).
//! - Avec l'option Tor, la recherche et le téléchargement passent par Tor.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use declined_core::app::App;
use declined_crypto::release::{self, BuildHasher, ReleasePublicKey};
use declined_crypto::HybridSignature;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::AppHandle;
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

const MAX_MANIFEST: usize = 256 << 10;
const MAX_INSTALLER: u64 = 500 << 20;
const NO_CHANNEL: &str = "Cette copie de l'appli n'a pas de canal de mise à jour.";

/// Fichier `latest.json` publié avec chaque version (écrit par `release_tool manifest`).
#[derive(Clone, Deserialize)]
struct Manifest {
    version: String,
    url: String,
    size: u64,
    hash: String,
    #[serde(default)]
    notes: String,
    signature: String,
    /// L'appli Android de la même version. Ignoré par les PC, y compris ceux d'avant la 1.1.0.
    #[serde(default)]
    android: Option<Package>,
}

/// Le paquet d'un autre système : mêmes version et nouveautés, sa propre signature.
#[derive(Clone, Deserialize)]
struct Package {
    url: String,
    size: u64,
    hash: String,
    signature: String,
}

/// Ce que signe l'éditeur pour ce système : l'annonce d'un paquet ne peut pas servir à un autre.
const SYSTEM: &str = if cfg!(target_os = "android") { "+android" } else { "" };

impl Manifest {
    /// L'annonce de ce système. `None` : cette version n'existe pas pour lui.
    fn mine(self, android: bool) -> Option<Manifest> {
        if !android {
            return Some(self);
        }
        let p = self.android?;
        Some(Manifest { version: self.version, url: p.url, size: p.size, hash: p.hash, notes: self.notes, signature: p.signature, android: None })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    configured: bool,
    current: String,
    /// Version plus récente, s'il y en a une.
    version: Option<String>,
    notes: String,
    size: u64,
}

/// Dernière version trouvée et vérifiée.
static FOUND: Mutex<Option<Manifest>> = Mutex::const_new(None);

fn endpoint() -> Option<String> {
    #[cfg(all(debug_assertions, target_os = "android"))]
    if let Some(u) = crate::android::test_setting("maj") {
        return Some(u);
    }
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("DECLINED_UPDATE_URL") {
        return Some(u);
    }
    option_env!("DECLINED_UPDATE_URL").filter(|u| !u.is_empty()).map(str::to_string)
}

fn key() -> Option<ReleasePublicKey> {
    #[cfg(all(debug_assertions, target_os = "android"))]
    if let Ok(b) = std::fs::read(crate::android::data_dir().join("cle-essai.pub")) {
        return ReleasePublicKey::from_bytes(&b).ok();
    }
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("DECLINED_UPDATE_KEY") {
        return ReleasePublicKey::from_bytes(&std::fs::read(p).ok()?).ok();
    }
    release::embedded_public_key()
}

/// Client web sans rien de reconnaissable. `Ok(None)` : Tor est demandé mais pas encore prêt.
async fn client(handle: &AppHandle, app: &Arc<App>, manual: bool) -> Result<Option<reqwest::Client>, String> {
    let mut b = builder();
    if app.wants_tor() {
        if manual {
            crate::tor::ensure(handle, app).await?;
        }
        let Some(p) = crate::tor::proxy().await else { return Ok(None) };
        b = b.proxy(reqwest::Proxy::all(p).map_err(|e| e.to_string())?);
    }
    b.build().map(Some).map_err(|e| e.to_string())
}

// Le transport n'a rien de secret ici (fichiers publics) : l'authenticité vient de la signature hybride.
#[allow(deprecated)]
fn builder() -> reqwest::ClientBuilder {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let b = reqwest::Client::builder();
    // Sur Android, le client irait lire les autorités du téléphone par du code Java qui n'est pas là, et planterait sans
    // un mot : jusqu'à la 1.1.1, aucune recherche n'aboutissait. Les autorités de Mozilla sont dans l'appli.
    #[cfg(any(target_os = "android", test))]
    let b = b.tls_backend_preconfigured(own_roots());
    b
        .https_only(!cfg!(debug_assertions))
        .user_agent("Declined")
        .referer(false)
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
}

#[cfg(any(target_os = "android", test))]
fn own_roots() -> rustls::ClientConfig {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth()
}

/// `Ok(None)` : cette annonce ne concerne pas ce système.
async fn fetch(http: &reqwest::Client, url: &str, key: &ReleasePublicKey) -> Result<Option<Manifest>, String> {
    let unreachable = |_| "Recherche impossible : le serveur des mises à jour ne répond pas.".to_string();
    let mut r = http.get(url).timeout(Duration::from_secs(60)).send().await.map_err(unreachable)?.error_for_status().map_err(unreachable)?;
    let mut body = Vec::new();
    while let Some(c) = r.chunk().await.map_err(unreachable)? {
        body.extend_from_slice(&c);
        if body.len() > MAX_MANIFEST {
            return Err("Réponse trop grande du serveur des mises à jour.".into());
        }
    }
    let m: Manifest = serde_json::from_slice(&body).map_err(|_| "Réponse illisible du serveur des mises à jour.".to_string())?;
    let Some(m) = m.mine(!SYSTEM.is_empty()) else { return Ok(None) };
    verify(&m, key, SYSTEM).ok_or("La mise à jour proposée n'est pas signée par les auteurs de l'appli : refusée.")?;
    Ok(Some(m))
}

fn verify(m: &Manifest, key: &ReleasePublicKey, system: &str) -> Option<()> {
    let hash = hash_of(m)?;
    let sig = HybridSignature::from_bytes(&unhex(&m.signature)?).ok()?;
    let digest = release::update_digest(&format!("{}{system}", m.version), &m.url, m.size, &hash, &m.notes);
    release::verify_update(key, &digest, &sig).ok()?;
    (m.size > 0 && m.size <= MAX_INSTALLER).then_some(())
}

fn hash_of(m: &Manifest) -> Option<[u8; 32]> {
    unhex(&m.hash)?.try_into().ok()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

fn newer(candidate: &str, current: &str) -> bool {
    matches!((semver::Version::parse(candidate), semver::Version::parse(current)), (Ok(a), Ok(b)) if a > b)
}

/// `manual` : demandé par un clic. Sinon, le réglage décide.
pub async fn check(handle: &AppHandle, app: &Arc<App>, manual: bool) -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let mut info = UpdateInfo { configured: false, current, version: None, notes: String::new(), size: 0 };
    let (Some(url), Some(key)) = (endpoint(), key()) else { return Ok(info) };
    info.configured = true;
    if !manual && !app.auto_update() {
        return Ok(info);
    }
    let Some(http) = client(handle, app, manual).await? else { return Ok(info) };
    let Some(m) = fetch(&http, &url, &key).await? else { return Ok(info) };
    if newer(&m.version, &info.current) {
        (info.version, info.notes, info.size) = (Some(m.version.clone()), m.notes.clone(), m.size);
        *FOUND.lock().await = Some(m);
    }
    Ok(info)
}

fn dir() -> PathBuf {
    #[cfg(target_os = "android")]
    return crate::android::data_dir().join("mise-a-jour");
    #[cfg(windows)]
    std::env::temp_dir().join("declined-mise-a-jour")
}

/// Au lancement : l'installeur de la mise à jour précédente ne sert plus.
pub fn clean() {
    let _ = std::fs::remove_dir_all(dir());
}

async fn download(http: &reqwest::Client, m: &Manifest, dir: &Path, progress: impl Fn(f64)) -> Result<PathBuf, String> {
    let r = fetch_file(http, m, dir, progress).await;
    if r.is_err() {
        let _ = tokio::fs::remove_file(dir.join("installeur.part")).await;
    }
    r
}

async fn fetch_file(http: &reqwest::Client, m: &Manifest, dir: &Path, progress: impl Fn(f64)) -> Result<PathBuf, String> {
    const TRIES: u32 = 5;
    let cut = "Téléchargement interrompu. Réessaie dans un instant.";
    let disk = |e: std::io::Error| format!("Écriture impossible : {e}");
    tokio::fs::create_dir_all(dir).await.map_err(disk)?;
    let part = dir.join("installeur.part");
    let mut f = tokio::fs::File::create(&part).await.map_err(disk)?;
    let (mut h, mut got) = (BuildHasher::new(), 0u64);
    // Une coupure (Wi-Fi, Tor) ne fait pas tout recommencer : on reprend là où on en était. Le tout est vérifié à la fin.
    let (mut fails, mut rounds) = (0, 0);
    'whole: while got < m.size {
        if fails > 0 {
            if fails >= TRIES || rounds > 60 {
                return Err(cut.into());
            }
            tokio::time::sleep(if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(1 << fails.min(3)) }).await;
        }
        (fails, rounds) = (fails + 1, rounds + 1);
        let mut ask = http.get(&m.url);
        if got > 0 {
            ask = ask.header(reqwest::header::RANGE, format!("bytes={got}-"));
        }
        let Ok(mut r) = ask.send().await else { continue };
        if !r.status().is_success() {
            if r.status().is_client_error() {
                return Err(cut.into());
            }
            continue;
        }
        if got > 0 && r.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            // Ce serveur ne sait pas reprendre : depuis le début.
            f = tokio::fs::File::create(&part).await.map_err(disk)?;
            (h, got) = (BuildHasher::new(), 0);
        }
        while let Ok(Some(c)) = r.chunk().await {
            got += c.len() as u64;
            if got > m.size {
                break 'whole;
            }
            h.update(&c);
            f.write_all(&c).await.map_err(disk)?;
            progress(got as f64 / m.size as f64);
            fails = 1; // ça avance : seules des coupures sans rien recevoir épuisent les essais
        }
    }
    f.sync_all().await.map_err(disk)?;
    drop(f);
    if got != m.size || Some(h.finalize()) != hash_of(m) {
        return Err("Le fichier reçu n'est pas celui qui a été signé : refusé.".into());
    }
    let exe = dir.join(if cfg!(target_os = "android") { "Declined.apk" } else { "Declined-installeur.exe" });
    tokio::fs::rename(&part, &exe).await.map_err(disk)?;
    Ok(exe)
}

/// Télécharge, vérifie, verrouille proprement l'appli puis laisse l'installeur la remplacer et la relancer.
pub async fn install(handle: &AppHandle, app: &Arc<App>, progress: Channel<f64>) -> Result<(), String> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    struct Free;
    impl Drop for Free {
        fn drop(&mut self) {
            BUSY.store(false, Ordering::Release);
        }
    }
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("La mise à jour est déjà en cours.".into());
    }
    let _free = Free;
    let m = FOUND.lock().await.clone().ok_or(NO_CHANNEL)?;
    let http = client(handle, app, true).await?.ok_or("Tor n'est pas prêt.")?;
    let exe = download(&http, &m, &dir(), |v| drop(progress.send(v))).await?;
    // Android arrête lui-même l'appli s'il installe ; la personne peut encore refuser, et l'appli reste ouverte.
    if cfg!(windows) && app.engine().is_ok() {
        // L'installeur arrête l'appli : seulement une fois le coffre vraiment fermé.
        match tokio::time::timeout(Duration::from_secs(20), app.lock()).await {
            Ok(Ok(())) => {}
            _ => return Err("Declined n'a pas pu se fermer proprement. Ferme l'appli, rouvre-la, puis relance la mise à jour.".into()),
        }
    }
    #[cfg(target_os = "android")]
    {
        let _ = handle;
        let r = crate::android::install_apk(&exe).await;
        clean();
        return r;
    }
    // Installeur NSIS de Tauri : fenêtre de progression seulement, puis relance de l'appli.
    #[cfg(windows)]
    std::process::Command::new(exe).args(["/P", "/R", "/UPDATE"]).spawn().map_err(|e| format!("Installation impossible : {e}"))?;
    #[cfg(windows)]
    handle.exit(0);
    #[cfg(windows)]
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    async fn serve(files: Vec<(String, Vec<u8>)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut b = [0; 2048];
                let n = s.read(&mut b).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&b[..n]).into_owned();
                let path = head.split(' ').nth(1).unwrap_or_default().to_string();
                let body = files.iter().find(|(p, _)| *p == path).map(|(_, d)| d.clone()).unwrap_or_default();
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await;
                let _ = s.write_all(&body).await;
            }
        });
        base
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[tokio::test]
    async fn only_signed_and_intact_updates_pass() {
        let (sk, pk) = release::generate_keypair();
        let exe = vec![7u8; 300_000];
        let files = serve(vec![("/bon.exe".into(), exe.clone()), ("/faux.exe".into(), vec![8u8; 300_000]), ("/long.exe".into(), vec![7u8; 300_001])]).await;
        let make = |file: &str| {
            let (url, hash, notes) = (format!("{files}{file}"), release::hash_build(&exe), "- Appels plus nets");
            let sig = release::sign_update(&sk, &release::update_digest("9.0.0", &url, exe.len() as u64, &hash, notes));
            serde_json::json!({ "version": "9.0.0", "url": url, "size": exe.len(), "hash": hex(&hash), "notes": notes, "signature": hex(sig.as_bytes()) })
        };
        let good = make("/bon.exe");
        let mut pages = vec![("/ok".to_string(), good.to_string().into_bytes()), ("/gros".into(), vec![b' '; MAX_MANIFEST + 1])];
        for (k, v) in [
            ("version", serde_json::json!("9.0.1")),
            ("url", serde_json::json!("http://ailleurs/x.exe")),
            ("notes", serde_json::json!("autre")),
            ("size", serde_json::json!(5)),
            ("hash", serde_json::json!(hex(&[0; 32]))),
        ] {
            let mut m = good.clone();
            m[k] = v;
            pages.push((format!("/{k}"), m.to_string().into_bytes()));
        }
        let web = serve(pages).await;
        let http = builder().build().unwrap();
        let m = fetch(&http, &format!("{web}/ok"), &pk).await.unwrap().unwrap();
        for bad in ["/version", "/url", "/notes", "/size", "/hash", "/gros", "/absent"] {
            assert!(fetch(&http, &format!("{web}{bad}"), &pk).await.is_err(), "{bad}");
        }
        assert!(fetch(&http, &format!("{web}/ok"), &release::generate_keypair().1).await.is_err(), "autre clé");

        let d = std::env::temp_dir().join(format!("declined-test-maj-{}", std::process::id()));
        let got = download(&http, &m, &d, |_| {}).await.unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), exe);
        for file in ["/faux.exe", "/long.exe", "/absent.exe"] {
            let m: Manifest = serde_json::from_value(make(file)).unwrap();
            assert!(download(&http, &m, &d, |_| {}).await.is_err(), "{file}");
            assert!(!d.join("installeur.part").exists());
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Coupé trois fois en route : le fichier arrive quand même, entier, sans tout reprendre.
    #[tokio::test]
    async fn a_cut_download_resumes_where_it_stopped() {
        let exe: Arc<Vec<u8>> = Arc::new((0..400_000u32).map(|i| (i * 7 % 251) as u8).collect());
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/x.exe", l.local_addr().unwrap());
        let sent = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (body, count) = (exe.clone(), sent.clone());
        tokio::spawn(async move {
            for n in 0.. {
                let Ok((mut s, _)) = l.accept().await else { return };
                let mut b = [0; 2048];
                let k = s.read(&mut b).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&b[..k]).to_lowercase();
                let from: usize = head.split("range: bytes=").nth(1).and_then(|r| r.split('-').next()?.parse().ok()).unwrap_or(0);
                let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                let _ = s.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len() - from).as_bytes()).await;
                let end = if n < 3 { (from + 100_000).min(body.len()) } else { body.len() };
                count.fetch_add(end - from, Ordering::Relaxed);
                let _ = s.write_all(&body[from..end]).await;
            }
        });
        let m = Manifest { version: "9.0.0".into(), url: base, size: exe.len() as u64, hash: hex(&release::hash_build(&exe)), notes: String::new(), signature: String::new(), android: None };
        let d = std::env::temp_dir().join(format!("declined-test-reprise-{}", std::process::id()));
        let got = download(&builder().build().unwrap(), &m, &d, |_| {}).await.unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), *exe);
        assert!(sent.load(Ordering::Relaxed) < exe.len() * 3 / 2, "presque rien n'est envoyé deux fois");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Le même fichier d'annonce sert aux deux systèmes : chacun ne croit que sa partie.
    #[test]
    fn each_system_only_trusts_its_own_package() {
        let (sk, pk) = release::generate_keypair();
        let hash = [3u8; 32];
        let sign = |v: &str, url: &str| hex(release::sign_update(&sk, &release::update_digest(v, url, 10, &hash, "n")).as_bytes());
        let make = |win: String, apk: String| serde_json::json!({ "version": "9.0.0", "url": "https://x/a.exe", "size": 10, "hash": hex(&hash), "notes": "n", "signature": win,
            "android": { "url": "https://x/a.apk", "size": 10, "hash": hex(&hash), "signature": apk } });
        let read = |v: serde_json::Value| serde_json::from_value::<Manifest>(v).unwrap();
        let good = make(sign("9.0.0", "https://x/a.exe"), sign("9.0.0+android", "https://x/a.apk"));
        let (win, apk) = (read(good.clone()).mine(false).unwrap(), read(good.clone()).mine(true).unwrap());
        assert_eq!((win.url.as_str(), apk.url.as_str()), ("https://x/a.exe", "https://x/a.apk"));
        assert!(verify(&win, &pk, "").is_some() && verify(&apk, &pk, "+android").is_some());
        assert!(verify(&win, &pk, "+android").is_none() && verify(&apk, &pk, "").is_none());
        // La signature du PC recopiée dans la partie Android, et l'inverse.
        let bad = read(make(sign("9.0.0+android", "https://x/a.exe"), sign("9.0.0", "https://x/a.apk")));
        assert!(verify(&bad.clone().mine(false).unwrap(), &pk, "").is_none() && verify(&bad.mine(true).unwrap(), &pk, "+android").is_none());
        let mut old = good;
        old.as_object_mut().unwrap().remove("android");
        assert!(read(old).mine(true).is_none());
    }

    /// Le vrai site, avec le client d'Android. À lancer à la main : `cargo test -- --ignored vrai`.
    #[tokio::test]
    #[ignore]
    async fn vrai_site_avec_nos_autorites() {
        let r = builder().build().unwrap().get("https://github.com/depre99ed/declined/releases/latest/download/latest.json").send().await.unwrap();
        assert!(r.status().is_success() && r.text().await.unwrap().contains("\"android\""));
    }

    #[test]
    fn never_goes_back() {
        assert!(newer("0.10.0", "0.9.3"));
        for old in ["0.9.3", "0.9.2", "0.9.3-beta", "n'importe quoi", ""] {
            assert!(!newer(old, "0.9.3"), "{old}");
        }
    }
}
