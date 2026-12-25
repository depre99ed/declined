//! Client Tor intégré (Arti) derrière un proxy local. Ne connaît rien de Tauri : le banc d'essai s'en
//! sert aussi.
//!
//! Le proxy ouvre son port tout de suite et le garde. Une demande reçue avant que Tor soit prêt attend ;
//! rien ne part jamais en direct, même si Tor échoue, s'arrête ou change de réglage.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use declined_core::net::proxy::{self, Target};
use arti_client::config::pt::TransportConfigBuilder;
use arti_client::config::{BoolOrAuto, BridgeConfigBuilder, TorClientConfigBuilder};
use arti_client::{BootstrapBehavior, DataStream, ErrorKind, HasKind, IsolationToken, StreamPrefs, TorClient};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, BufReader};
use tokio::net::TcpListener;
use tokio::process::{Child, Command};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};
use tor_rtcompat::PreferredRuntime;

type Client = Arc<TorClient<PreferredRuntime>>;

/// Combien de temps une demande attend que Tor soit prêt.
const WAIT_READY: Duration = Duration::from_secs(120);
const BOOTSTRAP: Duration = Duration::from_secs(90);
/// Déguisements acceptés. Un pont sans déguisement se reconnaît comme du Tor : refusé.
const DISGUISES: [&str; 4] = ["obfs4", "webtunnel", "snowflake", "meek_lite"];

#[derive(Clone)]
pub enum Step {
    Off,
    Connecting,
    Ready(Client),
    Failed(String),
}

#[derive(Clone)]
pub struct Dirs {
    /// État et cache de Tor, liste des ponts.
    pub data: PathBuf,
    /// Dossier où chercher `lyrebird.exe` (à côté de l'appli).
    pub program: PathBuf,
}

pub struct Proxy {
    pub url: String,
    step: watch::Sender<Step>,
    /// Réglage « cacher Tor » en cours, et la tâche qui tient Tor allumé.
    job: Mutex<Option<(bool, JoinHandle<()>)>>,
}

impl Proxy {
    pub fn open(rt: &Handle) -> io::Result<Arc<Proxy>> {
        let l = std::net::TcpListener::bind("127.0.0.1:0")?;
        l.set_nonblocking(true)?;
        let url = format!("http://{}", l.local_addr()?);
        let l = {
            let _in = rt.enter();
            TcpListener::from_std(l)?
        };
        let p = Arc::new(Proxy { url, step: watch::Sender::new(Step::Off), job: Mutex::new(None) });
        let (step, circuits) = (p.step.clone(), Arc::new(Circuits::default()));
        rt.spawn(async move {
            loop {
                let Ok((s, _)) = l.accept().await else {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                };
                let _ = s.set_nodelay(true);
                let (step, circuits) = (step.subscribe(), circuits.clone());
                tokio::spawn(proxy::serve(s, move |t| dial(step, circuits, t)));
            }
        });
        Ok(p)
    }

    pub fn step(&self) -> watch::Receiver<Step> {
        self.step.subscribe()
    }

    /// Allume Tor sans attendre. Déjà allumé avec le même réglage : rien à faire.
    pub fn run(&self, rt: &Handle, dirs: Dirs, hide: bool) {
        let mut job = self.job.lock().unwrap();
        if job.as_ref().is_some_and(|(h, j)| *h == hide && !j.is_finished()) {
            return;
        }
        if let Some((_, old)) = job.take() {
            old.abort();
        }
        self.step.send_replace(Step::Connecting);
        *job = Some((hide, rt.spawn(keep_running(self.step.clone(), dirs, hide))));
    }

    /// Ponts changés : si Tor passe par eux, il repart avec les nouveaux.
    pub fn bridges_changed(&self, rt: &Handle, dirs: Dirs) {
        if self.job.lock().unwrap().as_ref().is_some_and(|(hide, _)| *hide) {
            self.stop();
            self.run(rt, dirs, true);
        }
    }

    /// Coupe tout : circuits, liaisons en cours, programme de déguisement.
    pub fn stop(&self) {
        if let Some((_, j)) = self.job.lock().unwrap().take() {
            j.abort();
        }
        self.step.send_replace(Step::Off);
    }
}

// ---------------------------------------------------------------- liaisons

/// Un circuit par (identité, destination) : réutilisé pour se reconnecter vite, jamais partagé entre
/// mon appareil et mes dépôts, ni entre deux relais. Plusieurs jetons pendant qu'on cherche encore un bon
/// circuit, un seul ensuite.
#[derive(Default)]
struct Circuits(Mutex<HashMap<(String, String), (Vec<IsolationToken>, Instant)>>, Mutex<HashMap<String, Instant>>);

/// Une `.onion` qui vient d'échouer : le secours part tout de suite pendant ce temps.
const ONION_DOUBT: Duration = Duration::from_secs(600);

/// Un premier circuit vers une `.onion` prend 2 à 4 s, mais parfois 30 s ou plus quand un des relais
/// traversés ne répond pas. Plutôt que d'attendre, on en essaie un autre en parallèle.
const HEDGE: Duration = Duration::from_millis(2500);
const MAX_RACE: usize = 4;
const INSIST: Duration = Duration::from_secs(20);

impl Circuits {
    /// Le prochain circuit à essayer : un déjà commencé par une autre demande, sinon un neuf.
    fn next(&self, key: &(String, String), tried: &[IsolationToken]) -> IsolationToken {
        let mut m = self.0.lock().unwrap();
        m.retain(|_, (_, used)| used.elapsed() < Duration::from_secs(3600));
        let (tokens, used) = m.entry(key.clone()).or_insert_with(|| (Vec::new(), Instant::now()));
        *used = Instant::now();
        tokens.iter().find(|t| !tried.contains(t)).copied().unwrap_or_else(|| {
            let t = IsolationToken::new();
            tokens.push(t);
            t
        })
    }

    fn onion_failing(&self, onion: &str) -> bool {
        self.1.lock().unwrap().get(onion).is_some_and(|t| t.elapsed() < ONION_DOUBT)
    }

    fn note_onion(&self, onion: &str, works: bool) {
        let mut m = self.1.lock().unwrap();
        if works { m.remove(onion) } else { m.insert(onion.into(), Instant::now()) };
    }

    fn keep(&self, key: &(String, String), good: IsolationToken) {
        self.0.lock().unwrap().insert(key.clone(), (vec![good], Instant::now()));
    }
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

/// iroh abandonne une liaison vers un relais au bout de 10 s : le secours doit avoir le temps d'aboutir.
const BACKUP_AFTER: Duration = Duration::from_secs(5);

/// Une demande vers un relais. Si sa `.onion` tarde et que c'est un des miens, son adresse ordinaire est
/// essayée aussi, toujours à travers Tor, avec un certificat vérifié : mon adresse IP reste cachée.
async fn dial(step: watch::Receiver<Step>, circuits: Arc<Circuits>, t: Target) -> io::Result<Box<dyn Stream>> {
    let backup = declined_core::net::backup_of(&t.host).filter(|_| t.port == 80);
    let main = reach(step.clone(), circuits.clone(), t.clone());
    let Some((host, port)) = backup else { return Ok(Box::new(main.await?)) };
    let spare = async {
        let mut ready = step.clone();
        // Le temps que Tor démarre ne compte pas contre la `.onion`.
        ready.wait_for(|s| !matches!(s, Step::Connecting | Step::Failed(_))).await.map_err(io::Error::other)?;
        if !circuits.onion_failing(&t.host) {
            tokio::time::sleep(BACKUP_AFTER).await;
        }
        let s = reach(step, circuits.clone(), Target { user: t.user.clone(), host: host.clone(), port }).await?;
        tls(&host, s).await
    };
    tokio::pin!(main, spare);
    let won = |onion: bool| circuits.note_onion(&t.host, onion);
    tokio::select! {
        r = &mut main => match r {
            Ok(s) => { won(true); Ok(Box::new(s)) }
            Err(_) => { let s = spare.await?; won(false); Ok(Box::new(s)) }
        },
        r = &mut spare => match r {
            Ok(s) => { won(false); tracing::info!("relais joint par son adresse ordinaire, à travers Tor"); Ok(Box::new(s)) }
            Err(_) => { let s = main.await?; won(true); Ok(Box::new(s)) }
        },
    }
}

async fn tls<S: AsyncRead + AsyncWrite + Unpin>(host: &str, s: S) -> io::Result<tokio_rustls::client::TlsStream<S>> {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let mut cfg = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(io::Error::other)?;
    tokio_rustls::TlsConnector::from(Arc::new(cfg)).connect(name, s).await
}

async fn reach(mut step: watch::Receiver<Step>, circuits: Arc<Circuits>, t: Target) -> io::Result<DataStream> {
    let ready = async { step.wait_for(|s| matches!(s, Step::Ready(_) | Step::Off)).await.map(|s| s.clone()) };
    let Ok(Ok(Step::Ready(tor))) = tokio::time::timeout(WAIT_READY, ready).await else {
        return Err(io::Error::other("Tor n'est pas prêt"));
    };
    let (key, asked) = ((t.user, t.host.clone()), Instant::now());
    let (mut race, mut tried) = (JoinSet::new(), Vec::new());
    loop {
        if tried.len() < MAX_RACE {
            let token = circuits.next(&key, &tried);
            tried.push(token);
            let (tor, host) = (tor.clone(), t.host.clone());
            race.spawn(async move {
                let mut p = StreamPrefs::new();
                // « optimistic » : les premiers octets partent sans attendre l'accord de la sortie, un aller-retour de moins.
                p.set_isolation(token).optimistic();
                (token, tor.connect_with_prefs((host.as_str(), t.port), &p).await)
            });
        }
        let wait = if tried.len() < MAX_RACE { HEDGE } else { WAIT_READY };
        match tokio::time::timeout(wait, race.join_next()).await {
            Ok(Some(Ok((token, Ok(s))))) => {
                circuits.keep(&key, token);
                tracing::debug!("liaison par Tor en {:.1} s ({} circuits essayés)", asked.elapsed().as_secs_f32(), tried.len());
                return Ok(s);
            }
            // Juste après son démarrage, Arti refuse encore les `.onion` pendant une fraction de seconde.
            Ok(Some(Ok((token, Err(e))))) if e.kind() == ErrorKind::BootstrapRequired && asked.elapsed() < WAIT_READY => {
                tokio::time::sleep(Duration::from_millis(200)).await;
                tried.retain(|t| *t != token);
            }
            Ok(Some(Ok((token, Err(e))))) => {
                tracing::debug!("circuit perdu après {:.1} s : {}", asked.elapsed().as_secs_f32(), whole(&e));
                // Un refus immédiat veut souvent dire « pas encore » (fiche d'un pont en route) : on insiste un peu.
                if asked.elapsed() < INSIST {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    tried.retain(|t| *t != token);
                }
            }
            Ok(None) => return Err(io::Error::other("destination injoignable par Tor")),
            _ => {}
        }
        if tried.len() >= MAX_RACE && race.is_empty() {
            return Err(io::Error::other("destination injoignable par Tor"));
        }
    }
}

// ---------------------------------------------------------------- tenir Tor allumé

/// Tor vit dans son propre moteur : l'abandonner ferme d'un coup toutes ses connexions.
struct Engine(Option<Runtime>);

impl Engine {
    fn new() -> io::Result<Engine> {
        Ok(Engine(Some(tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("tor").enable_all().build()?)))
    }
    fn spawn<T: Send + 'static>(&self, f: impl Future<Output = T> + Send + 'static) -> JoinHandle<T> {
        self.0.as_ref().expect("présent jusqu'à la fin").spawn(f)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        if let Some(rt) = self.0.take() {
            rt.shutdown_background();
        }
    }
}

async fn keep_running(step: watch::Sender<Step>, dirs: Dirs, hide: bool) {
    let mut wait = 5;
    loop {
        let started = match Engine::new() {
            Ok(e) => {
                let r = e.spawn(connect(dirs.clone(), hide)).await.unwrap_or_else(|_| Err("Tor s'est arrêté de façon inattendue.".into()));
                r.map(|x| (e, x))
            }
            Err(x) => Err(x.to_string()),
        };
        match started {
            Ok((engine, (tor, disguise))) => {
                wait = 5;
                step.send_replace(Step::Ready(tor.clone()));
                let _ = engine.spawn(until_broken(tor, disguise)).await;
                step.send_replace(Step::Connecting);
            }
            Err(why) => {
                tracing::warn!("Tor : {why}");
                step.send_replace(Step::Failed(why));
                tokio::time::sleep(Duration::from_secs(wait)).await;
                wait = (wait * 2).min(60);
            }
        }
    }
}

async fn connect(dirs: Dirs, hide: bool) -> Result<(Client, Option<Child>), String> {
    // Avec et sans ponts, Tor garde des points d'entrée différents : l'un ne doit pas trahir l'autre.
    let state = dirs.data.join(if hide { "etat-ponts" } else { "etat" });
    let mut cfg = TorClientConfigBuilder::from_directories(&state, dirs.data.join("cache"));
    let mut disguise = None;
    if hide {
        let all = read_bridges(&dirs.data)?;
        let (child, methods) = start_lyrebird(&dirs.program, &state, &all).await?;
        let lines = pick_bridges(all, &methods, &state.join("ponts-choisis.txt")).await;
        if lines.is_empty() {
            return Err(NO_BRIDGE.into());
        }
        let b = cfg.bridges();
        // « true » : si aucun pont ne marche, Tor échoue. Il ne se connecte jamais en clair à la place.
        b.enabled(BoolOrAuto::Explicit(true));
        for l in lines.iter().filter(|l| methods.iter().any(|(m, _)| *m == transport(l))) {
            b.bridges().push(l.parse::<BridgeConfigBuilder>().map_err(|e| format!("Pont illisible : {e}"))?);
        }
        for (name, addr) in methods {
            let mut t = TransportConfigBuilder::default();
            t.protocols(vec![name.parse().map_err(|_| "Déguisement inconnu.".to_string())?]).proxy_addr(addr);
            b.transports().push(t);
        }
        disguise = Some(child);
    }
    let cfg = cfg.build().map_err(|e| format!("Réglages de Tor refusés : {}", whole(&e)))?;
    let tor = TorClient::builder()
        .config(cfg)
        .bootstrap_behavior(BootstrapBehavior::Manual)
        // L'instance d'avant met un instant à rendre ses fichiers.
        .local_resource_timeout(Duration::from_secs(5)) // le maximum accepté
        .create_unbootstrapped_async()
        .await
        .map_err(|e| format!("Tor ne démarre pas : {}", whole(&e)))?;
    match tokio::time::timeout(BOOTSTRAP, tor.bootstrap()).await {
        Ok(Ok(())) => Ok((tor, disguise)),
        _ if hide => Err(NO_BRIDGE.into()),
        _ => Err("Tor ne répond pas : ce réseau le bloque peut-être. Rien n'est parti en direct.".into()),
    }
}

const NO_BRIDGE: &str = "Aucun de tes ponts Tor ne répond. Rien n'est parti en clair ni en direct. Demande d'autres ponts, ou coupe « Cacher l'usage de Tor ».";

/// Une erreur avec toutes ses causes : la première phrase d'Arti ne dit souvent rien d'utile.
fn whole(e: &dyn std::error::Error) -> String {
    std::iter::successors(Some(e), |e| e.source()).map(|e| e.to_string()).collect::<Vec<_>>().join(" : ")
}

/// Rend la main quand il faut repartir de zéro : PC sorti de veille, déguisement arrêté, réseau perdu.
async fn until_broken(tor: Client, mut disguise: Option<Child>) {
    const TICK: Duration = Duration::from_secs(5);
    let (mut last, mut ok) = (SystemTime::now(), Instant::now());
    loop {
        tokio::time::sleep(TICK).await;
        // Après une veille, les circuits sont morts sans le savoir : les refaire prend quelques secondes,
        // attendre qu'ils expirent prendrait des minutes.
        if last.elapsed().is_ok_and(|d| d > TICK * 6) {
            return;
        }
        last = SystemTime::now();
        if disguise.as_mut().is_some_and(|c| !matches!(c.try_wait(), Ok(None))) {
            return;
        }
        if tor.bootstrap_status().ready_for_traffic() {
            ok = Instant::now();
        } else if ok.elapsed() > Duration::from_secs(60) {
            return;
        }
    }
}

// ---------------------------------------------------------------- ponts

pub fn bridges_file(data: &Path) -> PathBuf {
    data.join("ponts.txt")
}

pub fn lyrebird(program: &Path) -> PathBuf {
    // Android n'installe et ne laisse lancer que ce qui porte un nom de bibliothèque.
    program.join(if cfg!(windows) { "lyrebird.exe" } else if cfg!(target_os = "android") { "liblyrebird.so" } else { "lyrebird" })
}

fn transport(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or_default()
}

/// Lignes de ponts valables. Un seul pont sans déguisement et tout est refusé : il trahirait Tor.
pub fn parse_bridges(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for l in text.lines().map(|l| l.trim().trim_start_matches("Bridge ").trim()).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if !DISGUISES.contains(&transport(l)) {
            return Err(format!("Ce pont n'est pas déguisé, il serait reconnu comme du Tor : « {} ». Il faut une ligne obfs4, webtunnel ou snowflake.", l.chars().take(40).collect::<String>()));
        }
        l.parse::<BridgeConfigBuilder>().map_err(|_| format!("Ligne de pont illisible : « {} ».", l.chars().take(40).collect::<String>()))?;
        out.push(l.to_string());
    }
    Ok(out)
}

/// Ponts publics du navigateur Tor : ils marchent sans rien configurer et cachent Tor à un fournisseur
/// d'accès ordinaire. Un État qui tient la liste à jour peut les reconnaître : des ponts personnels
/// sont plus sûrs.
const BUILT_IN: &str = include_str!("ponts.txt");

/// Mes ponts, sinon ceux livrés avec l'appli.
fn read_bridges(data: &Path) -> Result<Vec<String>, String> {
    let mine = parse_bridges(&std::fs::read_to_string(bridges_file(data)).unwrap_or_default())?;
    if mine.is_empty() { parse_bridges(BUILT_IN) } else { Ok(mine) }
}

/// Arti ne garde la fiche que de deux ponts à la fois, et un pont sans fiche ne sert à rien. Il renvoie en
/// fin de liste celui dont il vient d'apprendre l'identité : avec plus de deux ponts dont un en panne, il
/// oublie ceux qui marchent et peut rester bloqué des minutes en se disant prêt.
const BRIDGES_USED: usize = 2;

/// Deux ponts qui répondent vraiment, ceux de la dernière fois d'abord : changer sans cesse de pont
/// montrerait le même PC à plus de monde.
async fn pick_bridges(mut all: Vec<String>, methods: &[(String, std::net::SocketAddr)], memory: &Path) -> Vec<String> {
    use std::hash::{BuildHasher, RandomState};
    all.retain(|l| methods.iter().any(|(m, _)| m == transport(l)));
    if all.len() <= BRIDGES_USED {
        return all;
    }
    let last = std::fs::read_to_string(memory).unwrap_or_default();
    let dice = RandomState::new();
    all.sort_by_cached_key(|l| (!last.lines().any(|x| x == l), dice.hash_one(l)));
    let (mut tests, mut good) = (JoinSet::new(), Vec::new());
    let mut next = all.into_iter();
    let mut end = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(l) = next.next() {
            let via = methods.iter().find(|(m, _)| m == transport(&l)).expect("trié plus haut").1;
            tests.spawn(async move { matches!(tokio::time::timeout(Duration::from_secs(12), knock(via, &l)).await, Ok(Ok(()))).then_some(l) });
        }
        let pause = if next.len() > 0 { Duration::from_millis(1200) } else { end.saturating_duration_since(Instant::now()) };
        match tokio::time::timeout(pause, tests.join_next()).await {
            Ok(Some(Ok(Some(l)))) => {
                good.push(l);
                // Un seul suffit si le deuxième se fait attendre.
                end = end.min(Instant::now() + Duration::from_secs(4));
            }
            Ok(None) if next.len() == 0 => break,
            _ => {}
        }
        if good.len() >= BRIDGES_USED || Instant::now() >= end {
            break;
        }
    }
    let _ = std::fs::write(memory, good.join("\n"));
    good
}

/// Va jusqu'au bout de la poignée de main du déguisement : un port ouvert ne prouve rien. Le programme de
/// déguisement reçoit les réglages du pont comme un nom d'utilisateur SOCKS (pt-spec, « Per-connection arguments »).
async fn knock(via: std::net::SocketAddr, line: &str) -> io::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let bad = || io::Error::other("pont muet");
    let to: std::net::SocketAddr = line.split_whitespace().nth(1).and_then(|a| a.parse().ok()).ok_or_else(bad)?;
    let args = line.split_whitespace().skip(2).filter(|w| w.contains('=')).map(|w| w.replace('\\', "\\\\").replace(';', "\\;")).collect::<Vec<_>>().join(";");
    let (user, pass) = args.as_bytes().split_at(args.len().min(255));
    let pass = if pass.is_empty() { &[0][..] } else { pass };
    let mut s = tokio::net::TcpStream::connect(via).await?;
    let mut r = [0; 2];
    if user.is_empty() {
        s.write_all(&[5, 1, 0]).await?;
        s.read_exact(&mut r).await?;
    } else {
        s.write_all(&[5, 1, 2]).await?;
        s.read_exact(&mut r).await?;
        let auth = [&[1, user.len() as u8][..], user, &[u8::try_from(pass.len()).map_err(|_| bad())?], pass].concat();
        s.write_all(&auth).await?;
        s.read_exact(&mut r).await?;
        if r[1] != 0 {
            return Err(bad());
        }
    }
    let mut ask = vec![5, 1, 0];
    match to.ip() {
        std::net::IpAddr::V4(a) => { ask.push(1); ask.extend(a.octets()) }
        std::net::IpAddr::V6(a) => { ask.push(4); ask.extend(a.octets()) }
    }
    ask.extend(to.port().to_be_bytes());
    s.write_all(&ask).await?;
    s.read_exact(&mut r).await?;
    if r[1] == 0 { Ok(()) } else { Err(bad()) }
}

/// Lance le programme de déguisement de l'équipe Tor et lit les ports locaux qu'il a ouverts
/// (<https://spec.torproject.org/pt-spec/ipc.html>). Pas le lancement fourni par Arti : il ouvrirait une
/// fenêtre noire sous Windows.
async fn start_lyrebird(program: &Path, state: &Path, lines: &[String]) -> Result<(Child, Vec<(String, std::net::SocketAddr)>), String> {
    let exe = lyrebird(program);
    if !exe.exists() {
        return Err("Pour cacher l'usage de Tor, il manque le programme « lyrebird » de l'équipe Tor. Rien n'est parti sur le réseau.".into());
    }
    let dir = state.join("deguisement");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut wanted: Vec<&str> = lines.iter().map(|l| transport(l)).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let mut c = Command::new(exe);
    c.env("TOR_PT_MANAGED_TRANSPORT_VER", "1")
        .env("TOR_PT_STATE_LOCATION", &dir)
        .env("TOR_PT_EXIT_ON_STDIN_CLOSE", "1")
        .env("TOR_PT_CLIENT_TRANSPORTS", wanted.join(","))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = c.spawn().map_err(|e| format!("« lyrebird » ne se lance pas ({e}). Rien n'est parti sur le réseau."))?;
    let out = BufReader::new(child.stdout.take().ok_or("sortie de lyrebird")?);
    let methods = tokio::time::timeout(Duration::from_secs(20), read_methods(out)).await.unwrap_or_default();
    if methods.is_empty() {
        return Err("« lyrebird » n'a pu préparer aucun déguisement. Rien n'est parti sur le réseau.".into());
    }
    Ok((child, methods))
}

async fn read_methods(out: impl AsyncBufRead + Unpin) -> Vec<(String, std::net::SocketAddr)> {
    let (mut lines, mut found) = (out.lines(), Vec::new());
    while let Ok(Some(l)) = lines.next_line().await {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w[..] {
            // Une adresse hors de ce PC serait une fuite.
            ["CMETHOD", name, "socks5", addr, ..] => found.extend(addr.parse().ok().filter(|a: &std::net::SocketAddr| a.ip().is_loopback()).map(|a| (name.to_string(), a))),
            ["CMETHODS", "DONE"] => return found,
            ["VERSION-ERROR" | "ENV-ERROR" | "PROXY-ERROR", ..] => return Vec::new(),
            _ => {}
        }
    }
    Vec::new() // arrêté avant la fin
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBFS4: &str = "obfs4 192.0.2.55:38114 316E643333645F6D79216558614D3931657A5F5F cert=YXJlIGZyZXF1ZW50bHkgZnVsbCBvZiBsaXR0bGUgbWVzc2FnZXMgeW91IGNhbiBmaW5kLg iat-mode=0";

    fn dirs(name: &str) -> Dirs {
        let d = std::env::temp_dir().join(format!("declined-tor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dirs { data: d.clone(), program: d }
    }

    #[test]
    fn built_in_bridges_are_valid() {
        assert_eq!(parse_bridges(BUILT_IN).unwrap().len(), 7);
    }

    #[test]
    fn only_disguised_bridges() {
        assert_eq!(parse_bridges(&format!("# mes ponts\n\nBridge {OBFS4}\n")).unwrap(), [OBFS4]);
        assert!(parse_bridges("192.0.2.55:38114 316E643333645F6D79216558614D3931657A5F5F").is_err());
        assert!(parse_bridges("obfs4 n'importe quoi").is_err());
    }

    /// Vrai réseau Tor et vrai relais : `.onion` inventée, l'adresse ordinaire prend le relais à travers Tor.
    /// `DECLINED_SECOURS=nom.exemple.org cargo test … -- --ignored`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn a_dead_onion_falls_back_through_tor() {
        let host = std::env::var("DECLINED_SECOURS").unwrap();
        let onion = "a".repeat(56) + ".onion";
        let d = dirs("secours");
        let p = Proxy::open(&Handle::current()).unwrap();
        p.run(&Handle::current(), d.clone(), false);
        tokio::time::timeout(Duration::from_secs(90), p.step().wait_for(|s| matches!(s, Step::Ready(_)))).await.unwrap().unwrap();
        let ask = || async {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let t = Instant::now();
            let mut c = tokio::net::TcpStream::connect(p.url.trim_start_matches("http://")).await.unwrap();
            c.write_all(format!("CONNECT {onion}:80 HTTP/1.1\r\n\r\n").as_bytes()).await.unwrap();
            let mut r = [0; 19];
            c.read_exact(&mut r).await.unwrap();
            assert!(r.starts_with(b"HTTP/1.1 200"), "{}", String::from_utf8_lossy(&r));
            // Comme iroh : HTTP simple, avec la `.onion` comme nom.
            c.write_all(format!("GET /ping HTTP/1.1\r\nHost: {onion}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
            let mut r = [0; 12];
            c.read_exact(&mut r).await.unwrap();
            (String::from_utf8_lossy(&r).to_string(), t.elapsed().as_secs_f32())
        };
        declined_core::net::set_backups([declined_core::net::RelayDesc::parse(&format!("https://{host}/##{onion}")).unwrap()].into_iter());
        let (first, again) = (ask().await, ask().await);
        eprintln!("premier : {first:?}, ensuite : {again:?}");
        assert!(first.0.starts_with("HTTP/1.1 ") && again.1 < first.1);
        p.stop();
        let _ = std::fs::remove_dir_all(&d.data);
    }

    /// Faux déguisement : répond à certains ponts, laisse les autres muets.
    #[tokio::test]
    async fn only_two_working_bridges_are_used() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let via = l.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                tokio::spawn(async move {
                    let mut b = [0; 600];
                    s.read_exact(&mut b[..3]).await.unwrap();
                    s.write_all(&[5, 2]).await.unwrap();
                    s.read_exact(&mut b[..2]).await.unwrap();
                    let n = b[1] as usize;
                    s.read_exact(&mut b[..n]).await.unwrap();
                    assert_eq!(&b[..n], b"cert=abc;iat-mode=0");
                    s.read_exact(&mut b[..2]).await.unwrap();
                    s.write_all(&[1, 0]).await.unwrap();
                    s.read_exact(&mut b[..10]).await.unwrap();
                    match b[7] {
                        1..=2 => tokio::time::sleep(Duration::from_secs(60)).await, // muet
                        3 => s.write_all(&[5, 1]).await.unwrap(),                    // refusé
                        _ => s.write_all(&[5, 0]).await.unwrap(),
                    }
                });
            }
        });
        let d = dirs("choix");
        let memory = d.data.join("choisis.txt");
        let all = |n: u8| (1..=n).map(|i| format!("obfs4 192.0.2.{i}:443 316E643333645F6D79216558614D3931657A5F5F cert=abc iat-mode=0")).collect::<Vec<_>>();
        let m = [("obfs4".to_string(), via)];
        let good = pick_bridges(all(6), &m, &memory).await;
        assert_eq!(good.len(), 2, "{good:?}");
        assert!(good.iter().all(|g| all(6)[3..].contains(g)));
        // La fois d'après, les mêmes.
        let mut again = pick_bridges(all(6), &m, &memory).await;
        let mut good = good;
        (again.sort(), good.sort());
        assert_eq!(again, good);
        // Un seul bon pont suffit, aucun est un échec, deux ou moins ne sont pas testés.
        assert_eq!(pick_bridges(all(4), &m, &memory).await, all(4)[3..]);
        assert!(pick_bridges(all(3), &m, &memory).await.is_empty());
        assert_eq!(pick_bridges(all(2), &m, &memory).await.len(), 2);
        let _ = std::fs::remove_dir_all(&d.data);
    }

    #[tokio::test]
    async fn lyrebird_answers() {
        let ok = "VERSION 1\nCMETHOD obfs4 socks5 127.0.0.1:4100\nCMETHOD-ERROR snowflake non\nCMETHOD webtunnel socks5 192.0.2.1:9\nCMETHODS DONE\n";
        assert_eq!(read_methods(ok.as_bytes()).await, [("obfs4".to_string(), "127.0.0.1:4100".parse().unwrap())]);
        assert!(read_methods("VERSION-ERROR no-version\n".as_bytes()).await.is_empty());
        assert!(read_methods("VERSION 1\nCMETHOD obfs4 socks5 127.0.0.1:4100\n".as_bytes()).await.is_empty());
    }

    #[test]
    fn built_in_bridges_are_disguised() {
        assert!(!parse_bridges(BUILT_IN).unwrap().is_empty());
    }

    /// « Cacher Tor » avec un mauvais pont ou sans programme : échec clair, et aucun client Tor n'est créé (il aurait
    /// contacté des nœuds publics). Le proxy refuse au lieu de passer en direct.
    #[tokio::test(flavor = "multi_thread")]
    async fn hidden_tor_never_falls_back() {
        let d = dirs("ponts");
        let p = Proxy::open(&Handle::current()).unwrap();
        for (bridges, expected) in [("192.0.2.55:38114 316E643333645F6D79216558614D3931657A5F5F", "déguisé"), ("", "lyrebird"), (OBFS4, "lyrebird")] {
            std::fs::write(bridges_file(&d.data), bridges).unwrap();
            p.stop();
            p.run(&Handle::current(), d.clone(), true);
            let s = p.step().wait_for(|s| !matches!(s, Step::Connecting)).await.unwrap().clone();
            let Step::Failed(why) = s else { panic!("devait échouer") };
            assert!(why.contains(expected), "{why}");
            assert!(!d.data.join("cache").exists(), "aucun client Tor ne devait démarrer");
        }
        p.stop();
        // Une vraie cible locale : si le proxy passait en direct, elle recevrait une connexion.
        let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = tokio::net::TcpStream::connect(p.url.trim_start_matches("http://")).await.unwrap();
        let ask = format!("CONNECT {} HTTP/1.1\r\n\r\n", target.local_addr().unwrap());
        tokio::io::AsyncWriteExt::write_all(&mut c, ask.as_bytes()).await.unwrap();
        let mut r = [0; 12];
        tokio::io::AsyncReadExt::read_exact(&mut c, &mut r).await.unwrap();
        assert_eq!(&r, b"HTTP/1.1 502");
        assert!(tokio::time::timeout(Duration::from_millis(300), target.accept()).await.is_err());
        let _ = std::fs::remove_dir_all(&d.data);
    }
}
