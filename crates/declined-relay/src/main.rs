//! `declined-relay` : relais iroh auto-hébergé + boîte aux lettres chiffrée.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use declined_relay::common::{PairingTicket, PublicRelay};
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
    /// Relais ouvert aux inconnus, par Tor seulement : l'ouvrir, le refermer, voir où il en est (sans redémarrer).
    Public {
        #[arg(value_enum, default_value = "status")]
        quoi: PublicCmd,
    },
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

#[derive(clap::ValueEnum, Clone, Copy, Debug)]
enum PublicCmd {
    On,
    Off,
    Status,
}

const PUBLIC_REFUSED: &str = "les inconnus ont besoin de leur propre adresse Tor (`onion` et `socket` dans la partie [public] de la configuration). Pour l'installer : ./installer.sh --ouvert-a-tous oui";

fn mio(b: u64) -> String {
    format!("{:.1} Mio", b as f64 / 1048576.0)
}

/// Counters of the public service. The running relay writes them every 20 seconds.
fn public_status(cfg: &Config) {
    let open = service::public_switch(&cfg.data_dir).unwrap_or(cfg.public.enabled) && cfg.can_be_public();
    println!("Service public : {}", if open { "OUVERT à tous, par Tor" } else { "fermé" });
    let p = &cfg.public;
    let Some(c) = service::public_counters(&cfg.data_dir) else {
        if open {
            println!("Pas encore de compteurs : le relais est arrêté, ou vient de s'ouvrir.");
        }
        return;
    };
    let age = SystemClock.now().saturating_sub(c.at);
    if open && age > 120 {
        println!("Attention : compteurs vieux de {} min, le relais est peut-être arrêté.", age / 60);
    }
    println!("Boîtes publiques : {} sur {}", c.mailboxes, p.max_mailboxes);
    println!("Place utilisée : {} sur {} ({} dépôts)", mio(c.bytes), mio(p.disk_mib * 1024 * 1024), c.blobs);
    println!("Liaisons : {} sur {}, dont {} en train de demander une boîte", c.connections, p.connections, c.waiting_room);
    println!("Débit : {} Kio/s au plus{}", p.total_kib_per_second, if c.friends_busy { ", ralenti en ce moment pour tes amis" } else { "" });
    println!("Difficulté : {} (au calme : {})", c.work_bits, p.work_bits);
    println!("Depuis le démarrage : {} boîtes ouvertes ; refus : {} faute de boîte libre, {} calculs faux, {} faute de place", c.opened, c.refused_full, c.refused_work, c.refused_places);
    if c.disk_short {
        println!("Attention : le disque n'a plus que la place promise à tes amis. Les dépôts publics sont refusés.");
    }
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
                if service::public_switch(&cfg.data_dir).unwrap_or(cfg.public.enabled) || service::public_counters(&cfg.data_dir).is_some() {
                    println!("(Dépôts des boîtes publiques compris.)\n");
                    public_status(&cfg);
                }
            }
            Err(e) => fail(&format!("lecture impossible : {e}")),
        },
        Cmd::Public { quoi } => {
            if let PublicCmd::On | PublicCmd::Off = quoi {
                let on = matches!(quoi, PublicCmd::On);
                if on && !cfg.can_be_public() {
                    fail(PUBLIC_REFUSED);
                }
                service::set_public_switch(&cfg.data_dir, on).unwrap_or_else(|e| fail(&format!("écriture impossible : {e}")));
                println!("{}", if on { "Ouvert à tous. Le relais en marche suit dans les deux secondes." } else { "Fermé. Les inconnus sont déconnectés dans les deux secondes ; leurs messages s'effacent à leur échéance." });
            }
            public_status(&cfg);
            if let (Some(onion), Ok(k)) = (cfg.public.onion.as_ref().filter(|_| cfg.can_be_public()), server::public_secret_key(&cfg)) {
                println!("Ligne à mettre dans l'appli compilée (DECLINED_COMMUNITY_RELAY) :");
                println!("{}", PublicRelay { onion: onion.clone(), mailbox_node: k.public() });
            }
        }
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

/// Visitors of the Unix socket. No fixed number of places here: strangers could take them all. The front sorts them,
/// and shows out the ones who say nothing.
#[cfg(unix)]
async fn door(l: tokio::net::UnixListener, front: server::public::Front) {
    loop {
        match l.accept().await {
            Ok((from, _)) => drop(tokio::spawn(front.clone().serve(from))),
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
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
        // Disk work: a crowd waits its turn rather than starting threads the service may not have.
        .max_blocking_threads(32)
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(&format!("démarrage impossible : {e}")));
    rt.block_on(async move {
        #[cfg(unix)]
        let (socket, strangers, to) = (cfg.onion_socket.clone(), cfg.public.socket.clone(), cfg.onion_bind);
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
            tokio::spawn(door(l, relay.front.clone()));
            if let (Some(pair), Some(dir)) = (pair, p.parent()) {
                public_door(pair, dir, to);
            }
        }
        #[cfg(unix)]
        if let (Some(p), Some(side)) = (strangers, &relay.public) {
            let _ = std::fs::remove_file(&p);
            match tokio::net::UnixListener::bind(&p) {
                Ok(l) => drop(tokio::spawn(door(l, side.front.clone()))),
                // Friends must not lose their relay for this.
                Err(e) => tracing::error!("prise du public {} : {e}. Personne ne peut entrer par là.", p.display()),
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
