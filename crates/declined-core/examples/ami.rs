//! Un deuxième compte sans fenêtre, pour essayer l'appli d'un téléphone (ou d'un autre PC) contre un vrai cœur.
//!
//!     cargo run -p declined-core --example ami -- <dossier> <version annoncée>
//!
//! Une ligne JSON par demande sur l'entrée : `["méthode", {arguments}]`, plus `["echo", true]` (renvoie à l'autre
//! tout ce qu'il envoie dans un appel, voix et image) et `["trames"]` (ce qui a été reçu, par genre). Une ligne par
//! réponse, `{"ok": …}` ou `{"err": …}` ; les événements s'y mêlent sous `{"ev": …}`. N'écoute que sur ce PC.

use std::io::BufRead;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

use declined_core::app::App;
use declined_crypto::vault::KdfParams;
use declined_proto::wire::BuildProof;
use serde_json::{json, Value};

fn say(v: Value) {
    println!("{v}");
}

fn main() {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "error".into())).with_writer(std::io::stderr).try_init();
    // Comme la coque : la pile d'une signature post-quantique est grande, y compris sur le premier fil.
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(2).thread_stack_size(16 << 20).build().expect("moteur");
    rt.block_on(async { tokio::spawn(run()).await }).expect("arrêt net");
}

async fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().expect("dossier").clone();
    let version = args.get(1).cloned().unwrap_or("1.1.0".into());
    let app = Arc::new(App::open_with(dir.into(), &version, BuildProof { version: version.clone(), ..Default::default() }, KdfParams::MINIMUM).await.unwrap_or_else(|e| panic!("{}", e.0)));
    let (echo, seen): (Arc<AtomicBool>, Arc<[AtomicU64; 8]>) = Default::default();
    let (a, e, s, rt) = (app.clone(), echo.clone(), seen.clone(), tokio::runtime::Handle::current());
    app.set_media_sink(Arc::new(move |f: Vec<u8>| {
        let Some(kind) = f.get(32).copied().filter(|k| *k < 8 && f[..32] != [0; 32]) else { return };
        s[kind as usize].fetch_add(1, Relaxed);
        // Les images et le son reçus, tels quels : [longueur u32][trame].
        if let (Ok(p), 2 | 3) = (std::env::var("AMI_FILM"), kind) {
            use std::io::Write;
            if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = o.write_all(&[&(f.len() as u32 - 32).to_be_bytes()[..], &f[32..]].concat());
            }
        }
        if e.load(Relaxed) && kind <= 1 {
            // Pas depuis ici : le verrou de l'appel est tenu.
            let (a, h) = (a.clone(), rt.clone());
            rt.spawn_blocking(move || {
                if let Ok(eng) = a.media_engine() {
                    eng.hub.lock().unwrap().send(&f[32..], &h);
                }
            });
        }
    }));
    let mut events = app.subscribe();
    tokio::spawn(async move {
        while let Ok(ev) = events.recv().await {
            say(json!({ "ev": ev }));
        }
    });
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    std::thread::spawn(move || std::io::stdin().lock().lines().map_while(Result::ok).for_each(|l| drop(tx.send(l))));
    while let Some(l) = rx.recv().await {
        let v: Value = match serde_json::from_str(&l) {
            Ok(v) => v,
            Err(x) => {
                say(json!({ "err": x.to_string() }));
                continue;
            }
        };
        let r = match v[0].as_str().unwrap_or_default() {
            "echo" => {
                echo.store(v[1] == true, Relaxed);
                Ok(Value::Null)
            }
            // Un ordre de spectateur : [9][0][date][ordre][identité].
            "ordre" => app.media_engine().map_err(|e| e.0).map(|eng| {
                let who = hex::decode(v[2].as_str().unwrap_or("")).unwrap_or_default();
                let f = [&[9u8, 0][..], &[0; 8], &[v[1].as_u64().unwrap_or(0) as u8], &who].concat();
                eng.hub.lock().unwrap().send(&f, &tokio::runtime::Handle::current());
                Value::Null
            }),
            "trames" => Ok(json!(seen.iter().map(|n| n.load(Relaxed)).collect::<Vec<_>>())),
            m => app.dispatch(m, v.get(1).cloned().unwrap_or(json!({}))).await.map_err(|e| e.0),
        };
        say(r.map_or_else(|e| json!({ "err": e }), |v| json!({ "ok": v })));
    }
    let _ = app.lock().await;
}
