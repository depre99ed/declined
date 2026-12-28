//! Minuteries d'un bot : elles survivent à un redémarrage, et une échéance passée pendant l'arrêt est rattrapée une fois.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use declined_core::app::App;
use serde_json::{json, Value};
use tokio::sync::{mpsc::UnboundedSender, Mutex};

/// Clé réservée dans la mémoire chiffrée du bot.
const KEY: &str = "declined:timers";
const MAX: usize = 1_000;

pub struct Timers(Mutex<BTreeMap<String, Value>>);

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

async fn save(app: &App, l: &BTreeMap<String, Value>) -> Result<(), String> {
    app.dispatch("botStore", json!({ "key": KEY, "value": l })).await.map(|_| ()).map_err(|e| e.0)
}

impl Timers {
    pub async fn load(app: &App) -> Timers {
        let v = app.dispatch("botStore", json!({ "key": KEY })).await.unwrap_or_default();
        Timers(Mutex::new(serde_json::from_value(v).unwrap_or_default()))
    }

    pub async fn call(&self, app: &App, method: &str, p: Value) -> Result<Value, String> {
        let mut l = self.0.lock().await;
        let id = p["id"].as_str().unwrap_or("").to_string();
        match method {
            "listTimers" => return Ok(json!(l.values().collect::<Vec<_>>())),
            "deleteTimer" => {
                let gone = l.remove(&id).is_some();
                save(app, &l).await?;
                return Ok(json!(gone));
            }
            _ => {}
        }
        if id.is_empty() || id.len() > 200 {
            return Err("Donne un identifiant à cette minuterie (200 octets au plus).".into());
        }
        let every = p["everyMs"].as_i64();
        if every.is_some_and(|e| e < 10_000) {
            return Err("Une minuterie se répète toutes les 10 secondes au plus vite.".into());
        }
        let at = p["at"].as_i64().or_else(|| p["inMs"].as_i64().map(|d| now().saturating_add(d.max(0)))).or(every.map(|e| now().saturating_add(e))).ok_or("Dis quand : at (date en ms), inMs ou everyMs.")?;
        if !l.contains_key(&id) && l.len() >= MAX {
            return Err("Mille minuteries au plus.".into());
        }
        let t = json!({ "id": id, "at": at, "everyMs": every, "data": p["data"] });
        let old = l.insert(id.clone(), t.clone());
        if let Err(e) = save(app, &l).await {
            match old {
                Some(o) => l.insert(id, o),
                None => l.remove(&id),
            };
            return Err(e);
        }
        Ok(t)
    }

    pub fn run(self: Arc<Self>, app: Arc<App>, tx: UnboundedSender<(&'static str, Value)>) {
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let mut l = self.0.lock().await;
                let due: Vec<Value> = l.values().filter(|t| t["at"].as_i64().unwrap_or(0) <= now()).cloned().collect();
                if due.is_empty() {
                    continue;
                }
                for t in &due {
                    let id = t["id"].as_str().unwrap_or("").to_string();
                    match t["everyMs"].as_i64().filter(|e| *e > 0) {
                        Some(e) => {
                            // La prochaine échéance à venir : dix heures d'arrêt ne font pas dix heures de rafale.
                            let at = t["at"].as_i64().unwrap_or(0);
                            l.get_mut(&id).map(|x| x["at"] = json!(at + ((now() - at) / e + 1) * e));
                        }
                        None => drop(l.remove(&id)),
                    }
                }
                if let Err(e) = save(&app, &l).await {
                    let _ = tx.send(("error", json!({ "message": format!("Minuteries non enregistrées : {e}") })));
                }
                drop(l);
                for t in due {
                    if tx.send(("timer", json!({ "id": t["id"], "data": t["data"], "at": t["at"] }))).is_err() {
                        return;
                    }
                }
            }
        });
    }
}
