//! Bot prêt à l'emploi : message de bienvenue et choix de rôles par boutons. Rien à programmer.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{json, Value};

use crate::host::Host;

pub fn commands() -> Value {
    json!([
        { "name": "accueil", "description": "Message de bienvenue", "permissions": ["MANAGE_SERVER"], "dm": false, "options": [
            { "type": "subcommand", "name": "activer", "description": "Accueille chaque nouveau membre", "options": [
                { "type": "channel", "name": "salon", "description": "Où écrire", "required": true },
                { "type": "string", "name": "message", "description": "{membre} et {serveur} sont remplacés", "maxLength": 1000 } ] },
            { "type": "subcommand", "name": "essai", "description": "Montre le message à toi seul" },
            { "type": "subcommand", "name": "arrêter", "description": "N'accueille plus personne" } ] },
        { "name": "roles", "description": "Laisse chacun choisir ses rôles avec des boutons", "permissions": ["MANAGE_SERVER"], "dm": false, "options": [
            { "type": "role", "name": "role1", "description": "Un rôle à proposer", "required": true },
            { "type": "role", "name": "role2", "description": "Un autre" },
            { "type": "role", "name": "role3", "description": "Un autre" },
            { "type": "role", "name": "role4", "description": "Un autre" },
            { "type": "role", "name": "role5", "description": "Un autre" },
            { "type": "string", "name": "titre", "description": "Au-dessus des boutons", "maxLength": 200 } ] }
    ])
}

const DEFAULT: &str = "Bienvenue {membre} sur **{serveur}** !";

/// Serveur → (salon, message).
type Config = BTreeMap<String, (String, String)>;

pub struct Accueil {
    file: PathBuf,
    config: Config,
}

fn words(t: &str, user: &str, server: &str) -> String {
    // Le nom du serveur est écrit par des personnes : il ne devient ni mention ni mise en forme.
    let plain: String = server.chars().filter(|c| !"*_~`|<>[]()@#".contains(*c)).collect();
    t.replace("{membre}", &format!("<@{user}>")).replace("{serveur}", &plain)
}

impl Accueil {
    pub fn load(host: &Host) -> Accueil {
        let file = host.dir.join("accueil.json");
        let config = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Accueil { file, config }
    }

    fn save(&self) -> Result<(), String> {
        let new = self.file.with_extension("nouveau");
        std::fs::write(&new, serde_json::to_vec_pretty(&self.config).map_err(|e| e.to_string())?).and_then(|_| std::fs::rename(&new, &self.file)).map_err(|e| format!("Réglage non enregistré : {e}"))
    }

    pub async fn on(&mut self, host: &Host, event: &str, d: Value) {
        match event {
            "memberJoin" => {
                let (server, user) = (d["serverId"].as_str().unwrap_or(""), d["member"]["userId"].as_str().unwrap_or(""));
                let Some((chan, text)) = self.config.get(server) else { return };
                let servers = host.servers().await;
                let Some(s) = servers.iter().find(|s| s["id"] == server) else { return };
                if s["bots"].as_array().is_some_and(|b| b.iter().any(|b| b["userId"] == user)) {
                    return;
                }
                if let Err(e) = host.call("sendMessage", json!({ "channelId": chan, "content": words(text, user, s["name"].as_str().unwrap_or("")) })).await {
                    eprintln!("Accueil : {e}");
                }
            }
            "interaction" => {
                let id = d["id"].clone();
                let answer = match self.interaction(host, &d).await {
                    Ok(Some(text)) => json!({ "type": "message", "content": text }),
                    Ok(None) => return,
                    Err(e) => json!({ "type": "message", "content": format!("Impossible : {e}") }),
                };
                if let Err(e) = host.call("respond", json!({ "interactionId": id, "answer": answer })).await {
                    eprintln!("Réponse : {e}");
                }
            }
            _ => {}
        }
    }

    async fn interaction(&mut self, host: &Host, d: &Value) -> Result<Option<String>, String> {
        let server = d["serverId"].as_str().unwrap_or("").to_string();
        let servers = host.servers().await;
        let s = servers.iter().find(|s| s["id"] == server.as_str()).ok_or("serveur inconnu.")?;
        let name = s["name"].as_str().unwrap_or("");
        let user = d["userId"].as_str().unwrap_or("");
        match (d["type"].as_str().unwrap_or(""), d["command"].as_str().unwrap_or(""), d["path"][0].as_str().unwrap_or("")) {
            ("command", "accueil", "activer") => {
                let text = d["options"]["message"].as_str().unwrap_or(DEFAULT).to_string();
                self.config.insert(server, (d["options"]["salon"].as_str().unwrap_or("").into(), text.clone()));
                self.save()?;
                Ok(Some(format!("C'est réglé. Un nouveau membre lira :\n{}", words(&text, user, name))))
            }
            ("command", "accueil", "essai") => Ok(Some(self.config.get(&server).map_or("L'accueil est arrêté.".into(), |(_, t)| words(t, user, name)))),
            ("command", "accueil", _) => {
                self.config.remove(&server);
                self.save()?;
                Ok(Some("Je n'accueille plus personne ici.".into()))
            }
            ("command", "roles", _) => {
                let mut buttons = Vec::new();
                for i in 1..=5 {
                    let Some(r) = d["options"][format!("role{i}")].as_str() else { continue };
                    let role = s["roles"].as_array().into_iter().flatten().find(|x| x["id"] == r).filter(|_| r != server).ok_or("@everyone ne se choisit pas.")?;
                    if buttons.iter().all(|b: &Value| b["id"] != format!("role:{r}")) {
                        buttons.push(json!({ "type": "button", "id": format!("role:{r}"), "label": role["name"].as_str().unwrap_or("rôle").chars().take(80).collect::<String>() }));
                    }
                }
                let title = d["options"]["titre"].as_str().unwrap_or("Choisis tes rôles");
                host.call("sendMessage", json!({ "channelId": d["channelId"], "interactionId": d["id"], "components": [{ "type": "container", "components": [{ "type": "text", "content": title }, { "type": "row", "components": buttons }] }] })).await?;
                Ok(None)
            }
            ("component", ..) => {
                let role = d["componentId"].as_str().and_then(|c| c.strip_prefix("role:")).ok_or("bouton inconnu.")?;
                let label = s["roles"].as_array().into_iter().flatten().find(|x| x["id"] == role).and_then(|r| r["name"].as_str()).ok_or("ce rôle n'existe plus.")?;
                let member = s["members"].as_array().into_iter().flatten().find(|m| m["userId"] == user).ok_or("tu n'es plus membre.")?;
                let mut roles: Vec<&str> = member["roleIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let had = roles.contains(&role);
                if had { roles.retain(|r| *r != role) } else { roles.push(role) }
                host.call("setMemberRoles", json!({ "serverId": server, "userId": user, "roleIds": roles })).await.map_err(|_| "je n'ai pas le droit de donner ce rôle. Un administrateur doit me donner « Gérer les rôles » et placer mon rôle au-dessus de celui-ci.".to_string())?;
                Ok(Some(if had { format!("Rôle **{label}** retiré.") } else { format!("Rôle **{label}** ajouté.") }))
            }
            _ => Err("commande inconnue.".into()),
        }
    }
}
