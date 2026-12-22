//! `declined-relay` : relais iroh auto-hébergé + boîte aux lettres chiffrée.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use declined_relay::common::PairingTicket;
use declined_relay::server::{self, Clock, Config, SystemClock, config::TlsMode, service};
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
                    .public_url(cfg.https_bind.port())
                    .parse()
                    .unwrap_or_else(|_| fail("URL publique invalide")),
                // In onion-only mode, the URL above is already the onion address.
                onion: cfg.onion.clone().filter(|_| cfg.tls != TlsMode::Onion),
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
        Cmd::ExampleConfig => unreachable!(),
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
        let (_socket, _to) = (cfg.onion_socket.clone(), cfg.onion_bind);
        let relay = match server::start(cfg, Arc::new(SystemClock), false).await {
            Ok(r) => r,
            Err(e) => fail(&e.to_string()),
        };
        #[cfg(unix)]
        if let Some(p) = _socket {
            let _ = std::fs::remove_file(&p);
            let l = tokio::net::UnixListener::bind(&p)
                .unwrap_or_else(|e| fail(&format!("prise {} : {e}", p.display())));
            tokio::spawn(door(l, _to));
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
