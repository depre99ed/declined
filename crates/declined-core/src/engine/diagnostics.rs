//! Menu « Avancé » : ce que l'appli fait en ce moment, montré à la personne qui s'en sert. Rien n'est gardé ni envoyé.

use serde_json::{json, Value};

use super::state::*;
use super::Engine;
use crate::model::*;

fn weigh(dir: &std::path::Path) -> u64 {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| if e.path().is_dir() { weigh(&e.path()) } else { e.metadata().map_or(0, |m| m.len()) }).sum()
}

impl Engine {
    pub async fn diagnostics(&self) -> Value {
        let net = self.net();
        let st = self.st.lock().await;
        let mut people: Vec<_> = st
            .contacts
            .iter()
            .filter(|(u, c)| !c.transient && (c.online || c.rec.rel == Relationship::Friend) && !st.is_hidden(&dm_id(&st.me, u)))
            .map(|(u, c)| {
                let path = c.nodes().find_map(|n| net.path_to(&n));
                let q = Some(st.outbox.iter().filter(|(k, _)| super::devices::uid_of(k) == u).flat_map(|(_, q)| q).collect::<Vec<_>>());
                json!({
                    "userId": u,
                    "online": c.online,
                    "path": path.as_ref().map(|p| p.0),
                    "address": path.as_ref().map(|p| p.1.clone()),
                    "rttMs": path.and_then(|p| p.2),
                    "waiting": q.as_ref().map_or(0, |q| q.iter().filter(|i| i.deposited.is_none()).count()),
                    "deposited": q.as_ref().map_or(0, |q| q.iter().filter(|i| i.deposited.is_some()).count()),
                    "mailbox": c.rec.mailbox.is_some(),
                })
            })
            .collect();
        people.sort_by_key(|p| !p["online"].as_bool().unwrap_or(false));
        let sockets: Vec<String> = net.endpoint().bound_sockets().iter().map(|s| s.to_string()).collect();
        let database: u64 = ["declined.db", "declined.db-wal"].iter().map(|f| std::fs::metadata(self.dir.join(f)).map_or(0, |m| m.len())).sum();
        json!({
            "deviceId": hex::encode(net.node_id()),
            "fingerprint": st.me,
            "sockets": sockets,
            "localAddresses": net.local_addrs().iter().map(|a| a.to_string()).collect::<Vec<_>>(),
            "homeRelays": net.home_relays().iter().map(|r| r.to_string()).collect::<Vec<_>>(),
            "hidden": net.is_hidden(),
            "tor": net.is_tor(),
            "state": self.connection_state(),
            "uptimeSeconds": self.started.elapsed().as_secs(),
            "databaseBytes": database,
            "filesBytes": weigh(&self.dir.join("blobs")),
            "people": people,
        })
    }
}
