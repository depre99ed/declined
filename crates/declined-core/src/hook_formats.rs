//! Ce qu'écrivent GitHub et les outils faits pour Slack, traduit en message de webhook. Fonctions pures : tout ce qui
//! entre est écrit par des inconnus, et ressort coupé et contrôlé par `hook_http::payload`.

use serde_json::{json, Value};

const GREEN: u32 = 0x2da44e;
const RED: u32 = 0xcf222e;
const PURPLE: u32 = 0x8250df;
const GREY: u32 = 0x6e7781;
const BLUE: u32 = 0x3b6ef5;

fn s<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or("")
}

fn cut(t: &str, max: usize) -> String {
    let t = t.trim();
    if t.chars().count() <= max { t.into() } else { t.chars().take(max - 1).chain(['…']).collect() }
}

/// Première ligne d'un message de commit, sans mise en forme cachée.
fn line(t: &str, max: usize) -> String {
    cut(&t.lines().next().unwrap_or("").replace(['`', '[', ']'], ""), max)
}

/// `payload=…` d'un formulaire d'adresse.
pub fn form_payload(b: &[u8]) -> Option<Vec<u8>> {
    let raw = b.split(|c| *c == b'&').find_map(|p| p.strip_prefix(b"payload="))?;
    let (mut out, mut i) = (Vec::with_capacity(raw.len()), 0);
    while i < raw.len() {
        match raw[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let h = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(h, 16).ok()?);
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    Some(out)
}

/// `None` : rien à raconter.
pub fn github(event: &str, v: &Value) -> Option<Value> {
    let (repo, who, action) = (s(v, "/repository/full_name"), s(v, "/sender/login"), s(v, "/action"));
    let what = |kind: &str| format!("{kind} n° {} : {}", v.pointer(&format!("/{}/number", if kind == "Ticket" { "issue" } else { "pull_request" })).and_then(Value::as_u64).unwrap_or(0), line(s(v, if kind == "Ticket" { "/issue/title" } else { "/pull_request/title" }), 180));
    let done = match action {
        "opened" => "ouvert",
        "closed" => "fermé",
        "reopened" => "rouvert",
        _ => "",
    };
    let (title, url, text, color) = match event {
        "push" => {
            let commits = v["commits"].as_array().map_or(&[][..], Vec::as_slice);
            let branch = s(v, "/ref").trim_start_matches("refs/heads/").trim_start_matches("refs/tags/");
            if v["deleted"] == true || commits.is_empty() {
                return None;
            }
            let mut l: Vec<String> = commits.iter().rev().take(10).map(|c| format!("[`{}`]({}) {} · {}", s(c, "/id").chars().take(7).collect::<String>(), s(c, "/url"), line(s(c, "/message"), 100), line(s(c, "/author/name"), 40))).collect();
            if commits.len() > 10 {
                l.push(format!("… et {} autres", commits.len() - 10));
            }
            (format!("{} commit{} sur {}", commits.len(), if commits.len() > 1 { "s" } else { "" }, cut(branch, 80)), s(v, "/compare"), l.join("\n"), BLUE)
        }
        "issues" if !done.is_empty() => (format!("{} · {done}", what("Ticket")), s(v, "/issue/html_url"), if action == "opened" { cut(s(v, "/issue/body"), 500) } else { String::new() }, if action == "closed" { PURPLE } else { GREEN }),
        "pull_request" if !done.is_empty() => {
            let merged = v.pointer("/pull_request/merged") == Some(&json!(true));
            (format!("{} · {}", what("Demande"), if merged { "fusionnée" } else { ["ouverte", "fermée", "rouverte"][["opened", "closed", "reopened"].iter().position(|a| *a == action)?] }), s(v, "/pull_request/html_url"), if action == "opened" { cut(s(v, "/pull_request/body"), 500) } else { String::new() }, if merged { PURPLE } else if action == "closed" { RED } else { GREEN })
        }
        "issue_comment" | "commit_comment" | "pull_request_review_comment" if action == "created" || action.is_empty() => (format!("Commentaire : {}", line(s(v, "/issue/title"), 180)), s(v, "/comment/html_url"), cut(s(v, "/comment/body"), 500), GREY),
        "release" if action == "published" => (format!("Version publiée : {}", line([s(v, "/release/name"), s(v, "/release/tag_name")].into_iter().find(|n| !n.is_empty()).unwrap_or(""), 180)), s(v, "/release/html_url"), cut(s(v, "/release/body"), 1500), GREEN),
        "star" if action == "created" => ("Nouvelle étoile".into(), s(v, "/repository/html_url"), String::new(), BLUE),
        "fork" => ("Nouvelle copie du dépôt".into(), s(v, "/forkee/html_url"), String::new(), BLUE),
        "create" | "delete" if s(v, "/ref_type") != "repository" => (format!("{} {} : {}", if s(v, "/ref_type") == "tag" { "Étiquette" } else { "Branche" }, if event == "create" { "créée" } else { "supprimée" }, cut(s(v, "/ref"), 120)), s(v, "/repository/html_url"), String::new(), if event == "create" { GREEN } else { RED }),
        "workflow_run" if action == "completed" => {
            let end = s(v, "/workflow_run/conclusion");
            // Seuls les échecs dérangent.
            if matches!(end, "success" | "skipped" | "neutral" | "cancelled") {
                return None;
            }
            (format!("Échec : {}", line(s(v, "/workflow_run/name"), 120)), s(v, "/workflow_run/html_url"), line(s(v, "/workflow_run/head_commit/message"), 200), RED)
        }
        _ => return None,
    };
    let url = if url.starts_with("https://") { json!(url) } else { Value::Null };
    let author = json!({ "name": cut(&[repo, who].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "), 200) });
    Some(json!({ "username": "GitHub", "embeds": [{ "title": title, "url": url, "description": text, "color": color, "author": author }] }))
}

/// `text` et `attachments`, ce qu'emploient la plupart des outils.
pub fn slack(v: &Value) -> Value {
    // « <https://x|texte> » → « [texte](https://x) »
    let plain = |t: &str| {
        let mut out = String::new();
        for (i, part) in t.split('<').enumerate() {
            match part.split_once('>') {
                Some((link, rest)) if i > 0 && link.starts_with("http") => {
                    match link.split_once('|') {
                        Some((u, l)) => out.push_str(&format!("[{}]({u})", l.replace([']', '['], ""))),
                        None => out.push_str(link),
                    }
                    out.push_str(rest);
                }
                _ => {
                    if i > 0 {
                        out.push('<');
                    }
                    out.push_str(part);
                }
            }
        }
        out.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    };
    let embeds: Vec<Value> = v["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .take(10)
        .map(|a| {
            let color = match s(a, "/color") {
                "good" => GREEN,
                "warning" => 0xb47a24,
                "danger" => RED,
                c => u32::from_str_radix(c.trim_start_matches('#'), 16).ok().filter(|c| *c <= 0xffffff).unwrap_or(GREY),
            };
            let fields: Vec<Value> = a["fields"].as_array().into_iter().flatten().take(25).map(|f| json!({ "name": cut(s(f, "/title"), 256), "value": cut(&plain(s(f, "/value")), 1024), "inline": f["short"] == true })).collect();
            json!({ "title": cut(s(a, "/title"), 256), "url": a["title_link"], "description": cut(&plain([s(a, "/text"), s(a, "/fallback")].into_iter().find(|t| !t.is_empty()).unwrap_or("")), 4000), "color": color, "fields": fields })
        })
        .collect();
    json!({ "content": cut(&plain(s(v, "/text")), 4000), "username": v["username"], "embeds": embeds, "allowed_mentions": { "parse": [] } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_events_become_one_embed() {
        let commits: Vec<Value> = (0..12).map(|n| json!({ "id": "abcdef0123456", "url": "https://github.com/a/b/commit/1", "message": format!("Point {n}\n\nsuite [x](y)"), "author": { "name": "Zoé" } })).collect();
        let e = github("push", &json!({ "ref": "refs/heads/main", "compare": "https://github.com/a/b/compare/1", "commits": commits, "repository": { "full_name": "a/b" }, "sender": { "login": "zoe" } })).unwrap();
        let d = e["embeds"][0]["description"].as_str().unwrap();
        assert!(e["embeds"][0]["title"] == "12 commits sur main" && d.contains("Point 11 · Zoé") && d.ends_with("… et 2 autres") && !d.contains("suite"), "{e}");
        let pr = json!({ "action": "closed", "pull_request": { "number": 7, "title": "Répare", "merged": true, "html_url": "javascript:x" } });
        let e = github("pull_request", &pr).unwrap();
        assert!(e["embeds"][0]["title"].as_str().unwrap().ends_with("fusionnée") && e["embeds"][0]["url"].is_null());
        for (n, v) in [("ping", json!({})), ("push", json!({ "deleted": true })), ("issues", json!({ "action": "labeled" })), ("workflow_run", json!({ "action": "completed", "workflow_run": { "conclusion": "success" } })), ("n'importe quoi", json!([1]))] {
            assert!(github(n, &v).is_none(), "{n}");
        }
    }

    #[test]
    fn slack_and_forms() {
        let v = slack(&json!({ "text": "Voir <https://a.b/c|la page> &amp; <https://d.e>", "attachments": [{ "color": "danger", "title": "Panne", "fields": [{ "title": "Où", "value": "ici", "short": true }] }] }));
        assert_eq!(v["content"], "Voir [la page](https://a.b/c) & https://d.e");
        assert_eq!((v["embeds"][0]["color"].as_u64(), v["embeds"][0]["fields"][0]["inline"].as_bool()), (Some(RED as u64), Some(true)));
        assert_eq!(form_payload(b"x=1&payload=%7B%22a%22%3A+1%7D").unwrap(), b"{\"a\": 1}");
        assert!(form_payload(b"payload=%7").is_none() && form_payload(b"rien").is_none());
    }
}
