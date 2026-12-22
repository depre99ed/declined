//! `declined-relay` : relais iroh auto-hébergé + boîte aux lettres chiffrée.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use declined_relay::common::PairingTicket;
use declined_relay::server::{self, Clock, Config, SystemClock, service};
use clap::{Parser, Subcommand};

/// Relais Declined (relais iroh + boîte aux lettres chiffrée de bout en bout).
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// Fichier de configuration (TOML).
    #[arg(
        long,
        short,
        env = "DECLINED_RELAY_CONFIG",
        default_value = "/etc/declined-relay/config.toml"
    )]
    config: PathBuf,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Lance le relais (commande par défaut).
    Run,
    /// Crée un code d'appairage à usage unique pour une nouvelle boîte aux lettres.
    Pair {
        /// Durée de validité en minutes (défaut : valeur de la configuration).
        #[arg(long)]
        minutes: Option<u32>,
    },
    /// Affiche un résumé (nombre de boîtes, place utilisée...). Ne modifie rien.
    Status,
    /// Affiche l'identifiant iroh du service boîte aux lettres.
    NodeId,
    /// Vérifie que le relais répond (utilisé par Docker / systemd).
    Healthcheck,
    /// Tient à jour un nom DuckDNS et son certificat Let's Encrypt (à lancer chaque jour, à part du relais)
    Nom {
        /// Le nom, par exemple monrelais.duckdns.org
        #[arg(long)]
        domaine: String,
        /// Fichier qui contient le jeton DuckDNS. Absent ou vide : preuve par le port 443, sans aucun secret
        #[arg(long)]
        jeton: PathBuf,
        /// Dossier où écrire certificat.pem et cle.pem
        #[arg(long)]
        dossier: PathBuf,
        /// Port de cette machine où arrive le port 443 de la box (sert sans jeton)
        #[arg(long, default_value_t = 28443)]
        port: u16,
        /// Certificat d'essai : vérifie toutes les étapes, mais les applis ne l'acceptent pas
        #[arg(long)]
        essai: bool,
    },
    /// Garde les ports publics ouverts par systemd et passe les visiteurs au relais (programme à part, sans rien d'autre)
    Porte {
        /// Dossier des prises du relais
        #[arg(long)]
        vers: PathBuf,
    },
    /// Affiche un fichier de configuration d'exemple commenté.
    ExampleConfig,
}

fn load(path: &std::path::Path) -> Config {
    match Config::load(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Erreur de configuration ({}): {e}", path.display());
            std::process::exit(2);
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let cmd = cli.cmd.unwrap_or(Cmd::Run);
    if let Cmd::ExampleConfig = cmd {
        print!("{}", Config::example());
        return;
    }
    if let Cmd::Nom { domaine, jeton, dossier, port, essai } = cmd {
        let n = server::name::Name { domain: domaine, token: jeton, dir: dossier, port, trial: essai };
        let _ = std::sync::Arc::unwrap_or_clone(iroh_relay::tls::default_provider()).install_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap_or_else(|e| fail(&e.to_string()));
        match rt.block_on(server::name::keep(&n)) {
            Ok(done) => println!("{} : {done}", n.domain),
            Err(e) => fail(&e),
        }
        return;
    }
    if let Cmd::Porte { vers } = cmd {
        #[cfg(unix)]
        {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap_or_else(|e| fail(&e.to_string()));
            rt.block_on(server::gate::run(vers)).unwrap_or_else(|e| fail(&e));
        }
        #[cfg(not(unix))]
        fail(&format!("seulement sous Linux ({})", vers.display()));
        #[cfg(unix)]
        return;
    }
    let cfg = load(&cli.config);
    match cmd {
        Cmd::Run => run(cfg),
        Cmd::Pair { minutes } => {
            let minutes = minutes
                .unwrap_or(cfg.limits.pairing_code_minutes)
                .clamp(1, 24 * 60);
            let node = server::mailbox_secret_key(&cfg)
                .unwrap_or_else(|e| fail(&format!("clé du service illisible : {e}")))
                .public();
            let code = service::MailboxService::create_pairing_code(
                &cfg.data_dir,
                SystemClock.now(),
                minutes,
            )
            .unwrap_or_else(|e| fail(&format!("écriture du code impossible : {e}")));
            let ticket = PairingTicket {
                relay_url: cfg
                    .advertised_url(cfg.https_bind.port())
                    .parse()
                    .unwrap_or_else(|_| fail("URL publique invalide")),
                onion: cfg.advertised_onion(),
                mailbox_node: node,
                code: code.clone(),
            };
            println!("Code d'appairage (valable {minutes} min, une seule fois) : {code}");
            println!();
            println!("À coller dans l'appli (Paramètres > Relais > Appairer) :");
            println!("{ticket}");
        }
        Cmd::Status => match service::summary(&cfg.data_dir) {
            Ok(s) => {
                println!("Boîtes aux lettres : {}", s.mailboxes);
                println!("Appareils propriétaires : {}", s.devices);
                println!("Jetons de dépôt : {}", s.tokens);
                println!(
                    "Dépôts : {} complets, {} en cours, {:.1} Mio sur disque",
                    s.blob_files,
                    s.partial_files,
                    s.blob_bytes as f64 / 1048576.0
                );
                println!("Codes d'appairage en attente : {}", s.pending_pairings);
            }
            Err(e) => fail(&format!("lecture impossible : {e}")),
        },
        Cmd::NodeId => match server::mailbox_secret_key(&cfg) {
            Ok(k) => println!("{}", k.public().to_z32()),
            Err(e) => fail(&format!("clé illisible : {e}")),
        },
        Cmd::Healthcheck => {
            let port = cfg.main_bind().port();
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            match std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
                Ok(_) => println!("ok"),
                Err(e) => fail(&format!("le relais ne répond pas sur {addr} : {e}")),
            }
        }
        Cmd::ExampleConfig | Cmd::Nom { .. } | Cmd::Porte { .. } => unreachable!(),
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("Erreur : {msg}");
    std::process::exit(1);
}

/// Visitors of the Unix socket, passed on to the relay's own loopback port.
#[cfg(unix)]
async fn door(l: tokio::net::UnixListener, to: std::net::SocketAddr) {
    let slots = Arc::new(tokio::sync::Semaphore::new(512));
    loop {
        let Ok(slot) = slots.clone().acquire_owned().await else { return };
        let Ok((mut from, _)) = l.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        tokio::spawn(async move {
            if let Ok(mut relay) = tokio::net::TcpStream::connect(to).await {
                let _ = relay.set_nodelay(true);
                let _ = tokio::io::copy_bidirectional(&mut from, &mut relay).await;
            }
            drop(slot);
        });
    }
}

/// What comes from the Internet through `declined-relay porte`: HTTPS visitors, and those asking for their address.
#[cfg(unix)]
fn public_door((cert, key): (PathBuf, PathBuf), dir: &std::path::Path, to: std::net::SocketAddr) {
    use server::{door, gate};
    let cert = door::Certificate::open(&cert, &key).unwrap_or_else(|e| fail(&e));
    let l = gate::listen(&dir.join(gate::VISITORS)).unwrap_or_else(|e| fail(&format!("prise publique : {e}")));
    let tls = door::acceptor(cert.clone());
    tokio::spawn(async move {
        let slots = Arc::new(tokio::sync::Semaphore::new(2048));
        loop {
            let Ok(slot) = slots.clone().acquire_owned().await else { return };
            let Ok((s, _)) = l.accept().await else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let tls = tls.clone();
            tokio::spawn(async move {
                door::https(s, &tls, to).await;
                drop(slot);
            });
        }
    });
    let through = gate::Through::open(dir).unwrap_or_else(|e| fail(&format!("prise d'aide aux liaisons : {e}")));
    tokio::spawn(async move {
        if let Err(e) = door::addresses(Box::new(through), cert).await {
            tracing::error!("aide aux liaisons directes : {e}");
        }
    });
    tracing::info!("porte publique prête");
}

fn run(cfg: Config) {
    let filter = tracing_subscriber::EnvFilter::try_from_env("DECLINED_RELAY_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(&cfg.log));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .without_time()
        .init();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(&format!("démarrage impossible : {e}")));
    rt.block_on(async move {
        #[cfg(unix)]
        let (socket, to) = (cfg.onion_socket.clone(), cfg.onion_bind);
        #[cfg(unix)]
        let pair = cfg.cert_path.clone().zip(cfg.key_path.clone()).filter(|_| cfg.tls == server::config::TlsMode::Onion);
        let relay = match server::start(cfg, Arc::new(SystemClock), false).await {
            Ok(r) => r,
            Err(e) => fail(&e.to_string()),
        };
        #[cfg(unix)]
        if let Some(p) = socket {
            let _ = std::fs::remove_file(&p);
            let l = tokio::net::UnixListener::bind(&p)
                .unwrap_or_else(|e| fail(&format!("prise {} : {e}", p.display())));
            tokio::spawn(door(l, to));
            if let (Some(pair), Some(dir)) = (pair, p.parent()) {
                public_door(pair, dir, to);
            }
        }
        let ctrl_c = tokio::signal::ctrl_c();
        #[cfg(unix)]
        {
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .unwrap_or_else(|e| fail(&format!("signal : {e}")));
            tokio::select! {
                _ = ctrl_c => {}
                _ = term.recv() => {}
            }
        }
        #[cfg(not(unix))]
        {
            let _ = ctrl_c.await;
        }
        tracing::info!("arrêt demandé");
        relay.shutdown().await;
    });
}
