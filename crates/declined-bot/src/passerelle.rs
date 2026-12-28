//! Passerelle de webhooks : ce bot porte des webhooks à la place d'une personne, tant qu'il tourne.
//!
//! - Sur un autre PC, sans rien ouvrir : un logiciel de ce PC-là écrit à `127.0.0.1`, et le message part chiffré.
//! - Avec `--adresse https://…`, un service en ligne (GitHub…) écrit à cette adresse. Un tunnel ou un serveur web
//!   l'amène ici : le programme lui-même n'écoute jamais que sur sa propre machine.
//!
//! Qui fait tourner la passerelle peut lire ce qui y entre, et rien d'autre du serveur.

use serde_json::{json, Value};

use crate::host::Host;

pub fn commands() -> Value {
    json!([{ "name": "passerelle", "description": "État de la passerelle de webhooks", "permissions": ["MANAGE_SERVER"], "dm": false }])
}

/// Début des adresses et nom public, à partir de ce que l'hébergeur a écrit.
pub fn public(address: &str) -> Result<(String, String), String> {
    let base = address.trim().trim_end_matches('/');
    let host = base.strip_prefix("https://").filter(|h| !h.is_empty() && !h.contains(['/', '?', '#', '@', ' '])).ok_or("L'adresse publique commence par https:// et s'arrête au nom du site : https://hooks.exemple.fr")?;
    Ok((base.to_lowercase(), host.to_lowercase()))
}

pub async fn open(host: &Host, port: u16, address: Option<&str>) -> Result<(), String> {
    let (base, hosts) = match address {
        Some(a) => public(a).map(|(b, h)| (b, vec![h]))?,
        None => (format!("http://127.0.0.1:{port}"), Vec::new()),
    };
    let e = host.app.engine().map_err(|e| e.0)?;
    let engines: declined_core::hook_http::Engines = { let e = e.clone(); std::sync::Arc::new(move || vec![e.clone()]) };
    declined_core::hook_http::listen_as(port, hosts, engines).await.map_err(|e| format!("Port {port} : {e}. Choisis-en un autre avec --port."))?;
    e.st.lock().await.bots.gateway = Some(base.clone());
    eprintln!("Passerelle ouverte sur 127.0.0.1:{port}. Adresses données : {base}/…");
    Ok(())
}

pub async fn on(host: &Host, event: &str, d: &Value) {
    if event != "interaction" || d["command"] != "passerelle" {
        return;
    }
    let base = match host.app.engine() {
        Ok(e) => e.st.lock().await.bots.gateway.clone().unwrap_or_default(),
        Err(_) => return,
    };
    let text = format!("Je porte les webhooks de ce serveur tant que je tourne. Mes adresses commencent par {base}. Pour en créer une : *Paramètres du serveur → Webhooks*, et choisis-moi dans « Porté par ».");
    let _ = host.call("respond", json!({ "interactionId": d["id"], "answer": { "type": "message", "content": text } })).await;
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_plain_https_name() {
        assert_eq!(super::public("https://Hooks.Exemple.fr/").unwrap(), ("https://hooks.exemple.fr".into(), "hooks.exemple.fr".into()));
        for bad in ["http://a.fr", "https://", "https://a.fr/x", "https://u@a.fr", "a.fr"] {
            assert!(super::public(bad).is_err(), "{bad}");
        }
    }
}
