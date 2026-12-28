//! Fait tourner un bot Declined.
//!
//!     declined-bot accueil --dossier mon-bot --nom "Accueil" [--rejoindre LIGNE] [--relais LIGNE]
//!     declined-bot run     --dossier mon-bot --nom "Mon bot"
//!
//! `run` est ce que lancent les kits (JavaScript, Python) : une ligne JSON par demande sur l'entrée standard,
//! `{"id":1,"method":"sendMessage","params":{…}}`, une ligne par réponse, `{"id":1,"result":…}` ou `{"id":1,"error":"…"}`,
//! et les événements au milieu, `{"event":"message","data":{…}}`. **Aucun port n'est ouvert** : seul le programme qui l'a
//! lancé peut lui parler. Le journal va sur la sortie d'erreur.

mod accueil;
mod audio;
mod host;
mod passerelle;
mod timers;

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

use host::Host;
use serde_json::{json, Value};

const HELP: &str = "declined-bot : fait tourner un bot Declined

  declined-bot accueil --dossier DOSSIER --nom NOM   bienvenue et choix de rôles, prêt à l'emploi
  declined-bot webhooks --dossier DOSSIER --nom NOM  passerelle : reçoit des webhooks sur cette machine
  declined-bot run     --dossier DOSSIER --nom NOM   pour ton propre programme (kits JavaScript et Python)

  --rejoindre LIGNE   entre dans un serveur, avec la ligne donnée par « Ajouter un bot »
  --port N            (webhooks) port local, 47321 sans rien dire
  --adresse HTTPS     (webhooks) nom public, si un tunnel ou un serveur web mène ici
  --relais LIGNE      utilise ton relais (ligne d'appairage), si le bot est derrière une box

Le dossier contient le compte du bot : garde-le, et ne le donne à personne.
Documentation : https://github.com/depre99ed/declined/blob/main/docs/BOTS.md";

/// Une demande plus longue n'est pas lue.
const MAX_LINE: usize = 1 << 20;

fn say(v: &Value) {
    let mut out = std::io::stdout().lock();
    // Le programme est parti : `main` s'arrête quand son entrée se ferme.
    let _ = writeln!(out, "{v}").and_then(|_| out.flush());
}

fn main() {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into())).with_writer(std::io::stderr).try_init();
    // La pile d'une signature post-quantique est grande, y compris sur le premier fil.
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(2).thread_stack_size(16 << 20).build().expect("moteur");
    let done = rt.block_on(async { tokio::spawn(run()).await });
    match done {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("Arrêt inattendu : {e}");
            std::process::exit(2);
        }
    }
}

fn waits(v: &Value) -> bool {
    let files = v["params"].as_object().is_some_and(|p| p.keys().any(|k| k.to_lowercase().contains("path")));
    files || matches!(v["method"].as_str(), Some("openDm" | "join" | "joinVoice" | "addRelay"))
}

async fn answer(host: Arc<Host>, v: Value) {
    let r = host.call(v["method"].as_str().unwrap_or(""), v["params"].clone()).await;
    say(&match r {
        Ok(x) => json!({ "id": v["id"], "result": x }),
        Err(e) => json!({ "id": v["id"], "error": e }),
    });
}

async fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>().into_iter();
    let mode = args.next().unwrap_or_default();
    if mode == "--version" {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if !matches!(mode.as_str(), "run" | "accueil" | "webhooks") {
        println!("{HELP}");
        return Ok(());
    }
    let (mut dir, mut name, mut join, mut relay, mut port, mut address) = (PathBuf::from("bot"), None, None, None, 47321u16, None);
    while let Some(a) = args.next() {
        let mut v = || args.next().ok_or(format!("{a} attend une valeur."));
        match a.as_str() {
            "--dossier" | "--dir" => dir = v()?.into(),
            "--nom" | "--name" => name = Some(v()?),
            "--rejoindre" | "--join" => join = Some(v()?),
            "--relais" | "--relay" => relay = Some(v()?),
            "--port" => port = v()?.parse().map_err(|_| "Un port est un nombre de 1024 à 65535.")?,
            "--adresse" | "--address" => address = Some(v()?),
            _ => return Err(format!("Option inconnue : {a}\n\n{HELP}")),
        }
    }
    let name = name.unwrap_or(match mode.as_str() { "accueil" => "Accueil".into(), "webhooks" => "Passerelle".into(), _ => "Bot".into() });
    let host = Arc::new(Host::open(&dir, &name).await?);
    let mut events = host.events().await;
    if let Some(t) = relay {
        host.call("addRelay", json!({ "ticket": t, "label": "Relais du bot" })).await?;
    }
    let join = async {
        match join {
            Some(code) => host.call("join", json!({ "code": code })).await.map(|s| eprintln!("Entré dans « {} ».", s["name"].as_str().unwrap_or(""))),
            None => Ok(()),
        }
    };

    if mode == "webhooks" {
        passerelle::open(&host, port, address.as_deref()).await?;
        host.call("setCommands", json!({ "commands": passerelle::commands() })).await?;
        join.await?;
        while let Some((e, d)) = events.recv().await {
            passerelle::on(&host, e, &d).await;
        }
        return Ok(());
    }
    if mode == "accueil" {
        host.call("setCommands", json!({ "commands": accueil::commands() })).await?;
        join.await?;
        let mut bot = accueil::Accueil::load(&host);
        eprintln!("Le bot d'accueil tourne. Ctrl+C pour l'arrêter.");
        while let Some((e, d)) = events.recv().await {
            bot.on(&host, e, d).await;
        }
        return Ok(());
    }

    tokio::spawn(async move {
        while let Some((e, d)) = events.recv().await {
            say(&json!({ "event": e, "data": d }));
        }
    });
    join.await?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(256);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        loop {
            let mut l = Vec::new();
            match std::io::Read::take(&mut input, MAX_LINE as u64 + 1).read_until(b'\n', &mut l) {
                Ok(0) | Err(_) => return,
                Ok(_) if l.len() > MAX_LINE => {
                    say(&json!({ "id": null, "error": "Ligne trop longue (1 Mio au plus)." }));
                    // La suite de cette ligne n'est pas une demande.
                    while !l.ends_with(b"\n") {
                        l.clear();
                        if !matches!(std::io::Read::take(&mut input, MAX_LINE as u64).read_until(b'\n', &mut l), Ok(1..)) {
                            return;
                        }
                    }
                }
                Ok(_) => {
                    if tx.blocking_send(String::from_utf8_lossy(&l).into_owned()).is_err() {
                        return;
                    }
                }
            }
        }
    });
    // Le programme qui nous a lancés s'arrête : le bot aussi.
    while let Some(l) = rx.recv().await {
        if l.trim().is_empty() {
            continue;
        }
        let v: Value = match serde_json::from_str(&l) {
            Ok(v) => v,
            Err(e) => {
                say(&json!({ "id": null, "error": format!("Ce n'est pas du JSON : {e}") }));
                continue;
            }
        };
        // Dans l'ordre où le programme les écrit, sauf ce qui attend un fichier ou une personne : cela ne bloque pas la suite.
        if waits(&v) {
            tokio::spawn(answer(host.clone(), v));
        } else {
            answer(host.clone(), v).await;
        }
    }
    let _ = host.app.lock().await;
    Ok(())
}
