//! Dossiers de la colonne des serveurs : rangés dans le coffre de ce PC, jamais envoyés.
//!
//! Un serveur caché garde sa place dans ce qui est rangé, mais rien de ce qui sort d'ici ne le laisse
//! deviner : ni son identifiant, ni un dossier qui n'aurait plus qu'un seul serveur à montrer.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::app::App;
use crate::engine::state::*;
use crate::engine::Engine;
use crate::ids;
use crate::model::ServerFolder;

const MAX_FOLDERS: usize = 100;

type Ids = BTreeSet<String>;

/// Ajoute à `new` ceux de `old` qui n'y sont pas, chacun après celui qui le précédait.
fn weave(old: &[String], mut new: Vec<String>) -> Vec<String> {
    let mut before: Option<&String> = None;
    for id in old {
        if !new.contains(id) {
            let at = before.and_then(|b| new.iter().position(|x| x == b)).map_or(0, |i| i + 1);
            new.insert(at, id.clone());
        }
        before = Some(id);
    }
    new
}

/// Ce que l'interface peut voir.
fn visible(all: &[ServerFolder], known: &Ids, hidden: &Ids) -> Vec<ServerFolder> {
    let keep = |f: &ServerFolder| f.server_ids.iter().filter(|s| known.contains(*s) && !hidden.contains(*s)).cloned().collect::<Vec<_>>();
    all.iter().map(|f| ServerFolder { server_ids: keep(f), ..f.clone() }).filter(|f| f.server_ids.len() >= 2).collect()
}

/// Range ce que l'interface demande, sans perdre la place des serveurs qu'elle ne voit pas.
fn merge(old: &[ServerFolder], new: Vec<ServerFolder>, known: &Ids, hidden: &Ids) -> Res<Vec<ServerFolder>> {
    let shown: Ids = visible(old, known, hidden).into_iter().map(|f| f.id).collect();
    let (mut taken, mut names) = (Ids::new(), Ids::new());
    let mut out = Vec::new();
    for mut f in new.into_iter().take(MAX_FOLDERS) {
        f.name = f.name.trim().to_string();
        let ok = (1..=64).contains(&f.id.len())
            && f.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && f.name.chars().count() <= 32
            && ids::clean_text(&f.name)
            && f.color.as_ref().is_none_or(|c| c.len() == 7 && c.starts_with('#') && ids::valid_hex(&c[1..].to_lowercase(), 6));
        if !ok {
            return Err("Nom de dossier refusé : 32 caractères au plus.".into());
        }
        if !names.insert(f.id.clone()) {
            continue;
        }
        f.server_ids.retain(|s| known.contains(s) && !hidden.contains(s) && taken.insert(s.clone()));
        out.push(f);
    }
    for f in old {
        let away = |s: &String| known.contains(s) && hidden.contains(s);
        if let Some(n) = out.iter_mut().find(|n| n.id == f.id) {
            // Ceux que l'interface a elle-même retirés ne reviennent pas.
            let order: Vec<String> = f.server_ids.iter().filter(|s| away(s) || n.server_ids.contains(s)).cloned().collect();
            n.server_ids = weave(&order, std::mem::take(&mut n.server_ids));
        } else if f.server_ids.iter().any(away) {
            // Dossier invisible en ce moment : l'interface ne pouvait pas en parler. S'il était visible,
            // elle vient de le défaire, et seuls les cachés y restent.
            let latent = !shown.contains(&f.id);
            let left = f.server_ids.iter().filter(|s| away(s) || latent && known.contains(*s) && !taken.contains(*s)).cloned().collect();
            out.push(ServerFolder { server_ids: left, ..f.clone() });
        }
    }
    out.retain(|f| f.server_ids.len() >= 2 || f.server_ids.iter().any(|s| hidden.contains(s)));
    Ok(out)
}

impl App {
    /// Serveurs de toutes mes identités, dans l'ordre de la colonne.
    async fn all_servers(&self) -> Vec<String> {
        let mut v: Vec<(i32, String)> = Vec::new();
        for e in self.engines() {
            let st = e.st.lock().await;
            v.extend(st.spaces.iter().filter(|(k, _)| k.starts_with('s')).map(|(k, s)| (s.rec.position, k.clone())));
        }
        v.sort_by_key(|x| x.0);
        v.into_iter().map(|x| x.1).collect()
    }

    /// L'ordre demandé par l'interface, avec les serveurs qu'elle ne voit pas remis à leur place.
    pub(crate) async fn full_order(&self, asked: Vec<String>) -> Vec<String> {
        let all = self.all_servers().await;
        let known: Vec<String> = asked.into_iter().filter(|s| all.contains(s)).collect();
        weave(&all, known)
    }

    pub(crate) async fn server_folders(&self, main: &Arc<Engine>, set: Option<Vec<ServerFolder>>) -> Res<Value> {
        let known: Ids = self.all_servers().await.into_iter().collect();
        let st = main.st.lock().await;
        let hidden = if st.hidden_open { Ids::new() } else { st.hidden.clone() };
        let old: Vec<ServerFolder> = st.store.get("folders")?.unwrap_or_default();
        match set {
            None => Ok(json!(visible(&old, &known, &hidden))),
            Some(new) => {
                st.store.put("folders", &merge(&old, new, &known, &hidden)?)?;
                Ok(Value::Null)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(v: &[&str]) -> Ids {
        v.iter().map(|s| s.to_string()).collect()
    }
    fn list(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    fn folder(id: &str, s: &[&str]) -> ServerFolder {
        ServerFolder { id: id.into(), name: String::new(), color: None, server_ids: list(s), open: false }
    }

    #[test]
    fn hidden_servers_keep_their_place() {
        assert_eq!(weave(&list(&["a", "h", "b"]), list(&["b", "a"])), list(&["b", "a", "h"]));
        assert_eq!(weave(&list(&["h", "a", "i", "b"]), list(&["a", "b"])), list(&["h", "a", "i", "b"]));
    }

    #[test]
    fn a_hidden_server_never_shows_and_comes_back() {
        let known = set(&["a", "b", "c", "h"]);
        let (hid, none) = (set(&["h"]), Ids::new());
        let two = vec![folder("f", &["a", "h"])];
        assert!(visible(&two, &known, &hid).is_empty(), "un dossier d'un seul serveur trahirait l'autre");
        // L'interface ne voit pas ce dossier : ne pas en parler ne le défait pas.
        let kept = merge(&two, vec![folder("g", &["b", "c"])], &known, &hid).unwrap();
        assert_eq!(visible(&kept, &known, &none).iter().find(|f| f.id == "f").unwrap().server_ids, list(&["a", "h"]));
        // Son autre serveur part ailleurs : il n'est pas à deux endroits.
        let moved = merge(&two, vec![folder("g", &["a", "b"])], &known, &hid).unwrap();
        assert_eq!(visible(&moved, &known, &none).iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["g"]);

        let three = vec![folder("f", &["a", "h", "b"])];
        assert_eq!(visible(&three, &known, &hid)[0].server_ids, list(&["a", "b"]));
        let swapped = merge(&three, vec![folder("f", &["b", "a"])], &known, &hid).unwrap();
        assert_eq!(swapped[0].server_ids, list(&["b", "a", "h"]));
        // Dossier défait pendant ce temps : il ne revient pas avec un seul serveur.
        let gone = merge(&three, vec![], &known, &hid).unwrap();
        assert!(visible(&gone, &known, &none).is_empty() && visible(&gone, &known, &hid).is_empty());
    }

    #[test]
    fn bad_input_is_cleaned_or_refused() {
        let known = set(&["a", "b", "c"]);
        let r = merge(&[], vec![folder("f", &["a", "x", "b"]), folder("g", &["b", "c"])], &known, &Ids::new()).unwrap();
        assert_eq!(r, vec![folder("f", &["a", "b"])], "un serveur n'est que dans un dossier");
        let long = ServerFolder { name: "x".repeat(33), ..folder("f", &["a", "b"]) };
        assert!(merge(&[], vec![long], &known, &Ids::new()).is_err());
        let color = ServerFolder { color: Some("#éééx".into()), ..folder("f", &["a", "b"]) };
        assert!(merge(&[], vec![color], &known, &Ids::new()).is_err());
    }
}
