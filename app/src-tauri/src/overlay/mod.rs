//! Affichage en jeu : un petit cadre qui montre qui parle, par-dessus les autres fenêtres.
//!
//! Aucune injection : c'est une fenêtre Windows à nous, au premier plan, que la souris traverse, qui ne
//! prend jamais le focus et reste hors des captures. Dessinée ici (pas de deuxième page web), sur son
//! propre fil ; si ce fil s'arrête, Windows détruit sa fenêtre.
//!
//! L'interface dit qui est dans l'appel ; `plan` décide seul s'il faut le montrer.

mod draw;
mod window;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use declined_core::app::App;
use serde::{Deserialize, Serialize};

/// Personnes montrées au plus.
pub const MAX_SHOWN: usize = 8;
/// Un aperçu ne reste jamais, même si l'interface ne dit plus rien.
const PREVIEW_MAX: Duration = Duration::from_secs(8);
/// Lettres gardées d'un nom : il vient du réseau.
const NAME_MAX: usize = 32;
/// Côté des avatars gardés en mémoire.
pub const AVATAR: u32 = 96;
const AVATARS_MAX: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Person {
    pub name: String,
    /// « #rrggbb » : le fond de l'initiale quand il n'y a pas de photo.
    pub color: String,
    /// Adresse `declined` de la photo.
    pub avatar: Option<String>,
    pub muted: bool,
    pub deaf: bool,
    pub speaking: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Content {
    pub enabled: bool,
    pub preview: bool,
    pub people: Vec<Person>,
    pub corner: String,
    pub size: String,
    pub speaking_only: bool,
    pub opacity: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct World {
    /// Déverrouillée et hors du mode fantôme.
    pub allowed: bool,
    /// Declined est la fenêtre active.
    pub app_focused: bool,
    /// Depuis quand ce contenu est là.
    pub age: Duration,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub people: Vec<Person>,
    pub right: bool,
    pub bottom: bool,
    /// Taille choisie (1 = moyenne), hors mise à l'échelle de Windows.
    pub scale: f32,
    pub alpha: u8,
}

/// Que montrer, maintenant ? `None` : aucune fenêtre.
pub fn plan(content: Option<&Content>, world: &World) -> Option<Scene> {
    let c = content?;
    if !world.allowed {
        return None;
    }
    if c.preview {
        if world.age > PREVIEW_MAX {
            return None;
        }
    } else if !c.enabled || world.app_focused {
        return None;
    }
    let wanted: Vec<&Person> = c.people.iter().filter(|p| !c.speaking_only || p.speaking).collect();
    // Plus de monde que de places : ceux qui parlent d'abord, sans changer l'ordre à l'écran.
    let mut keep = vec![false; wanted.len()];
    let order = (0..wanted.len()).filter(|&i| wanted[i].speaking).chain((0..wanted.len()).filter(|&i| !wanted[i].speaking));
    order.take(MAX_SHOWN).for_each(|i| keep[i] = true);
    let people: Vec<Person> = wanted.into_iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| Person { name: clean_name(&p.name), ..p.clone() }).collect();
    if people.is_empty() {
        return None;
    }
    let opacity = if c.opacity.is_finite() { c.opacity.clamp(0.2, 1.0) } else { 1.0 };
    Some(Scene {
        people,
        right: c.corner.ends_with("-right"),
        bottom: c.corner.starts_with("bottom"),
        scale: match c.size.as_str() {
            "small" => 0.85,
            "large" => 1.25,
            _ => 1.0,
        },
        alpha: (opacity * 255.0).round() as u8,
    })
}

/// Sur une ligne, sans caractère invisible qui retourne le texte, et court.
fn clean_name(name: &str) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let s: String = name.chars().filter(|&c| !hidden(c)).skip_while(|c| c.is_whitespace()).take(NAME_MAX).collect();
    let s = s.trim_end();
    if s.is_empty() {
        "?".into()
    } else {
        s.into()
    }
}

/// Photo réduite : `AVATAR` × `AVATAR`, RVBA.
pub struct Avatar(pub Vec<u8>);

/// Décode une photo reçue (contenu du réseau : tailles bornées).
fn decode_avatar(bytes: &[u8]) -> Option<Avatar> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(4096), Some(4096), Some(64 << 20));
    reader.limits(limits);
    let img = reader.decode().ok()?;
    Some(Avatar(img.resize_to_fill(AVATAR, AVATAR, image::imageops::FilterType::Triangle).to_rgba8().into_raw()))
}

#[derive(Default)]
struct Shared {
    content: Option<(Arc<Content>, Instant)>,
    /// Par adresse. `None` : illisible, on ne la redemande pas.
    avatars: HashMap<String, Option<Arc<Avatar>>>,
    /// Avance à chaque photo ajoutée : il faut redessiner.
    revision: u64,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn shared<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut g: MutexGuard<Option<Shared>> = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Shared::default))
}

/// Démarre le fil de l'affichage. Il dort tant qu'il n'y a rien à montrer.
pub fn start(app: Arc<App>) {
    window::start(move || app.allows_overlay());
}

/// Verrouillage, panique, effacement, fin d'appel : plus de fenêtre, plus de noms ni de photos en mémoire.
pub fn clear() {
    shared(|s| {
        s.content = None;
        s.avatars.clear();
    });
    window::wake();
}

#[derive(Debug, Serialize)]
pub struct Reply {
    /// Photos à envoyer avec `overlay_avatar`.
    missing: Vec<String>,
}

#[tauri::command]
pub fn overlay_update(content: Option<Content>) -> Reply {
    let missing = shared(|s| {
        let content = content.map(|mut c| {
            c.people.truncate(64);
            c
        });
        let missing = content.iter().flat_map(|c| &c.people).filter_map(|p| p.avatar.clone()).filter(|u| !s.avatars.contains_key(u)).take(MAX_SHOWN * 2).collect();
        s.content = content.map(|c| (Arc::new(c), Instant::now()));
        missing
    });
    window::wake();
    Reply { missing }
}

/// Chemin d'une photo du coffre dans son adresse ; rien d'autre n'est lu.
fn asset_path(url: &str) -> Option<String> {
    let u: tauri::Url = url.parse().ok()?;
    let ours = u.scheme() == "declined" || u.host_str() == Some("declined.localhost");
    (ours && u.path().starts_with("/a/") && url.len() <= 200).then(|| u.path().to_string())
}

#[tauri::command]
pub async fn overlay_avatar(state: tauri::State<'_, crate::CoreState>, url: String) -> Result<(), String> {
    let Some(path) = asset_path(&url) else { return Err("adresse".into()) };
    let app = state.app.clone();
    let avatar = tauri::async_runtime::spawn_blocking(move || app.read_blob(&path, None).ok().and_then(|b| decode_avatar(&b.data))).await.map_err(|e| e.to_string())?;
    shared(|s| {
        if s.avatars.len() >= AVATARS_MAX {
            s.avatars.clear();
        }
        s.avatars.insert(url, avatar.map(Arc::new));
        s.revision += 1;
    });
    window::wake();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, speaking: bool) -> Person {
        Person { name: name.into(), speaking, ..Default::default() }
    }

    fn content(people: Vec<Person>) -> Content {
        Content { enabled: true, people, corner: "top-left".into(), size: "medium".into(), opacity: 0.9, ..Default::default() }
    }

    const AWAY: World = World { allowed: true, app_focused: false, age: Duration::ZERO };

    #[test]
    fn shown_only_in_a_call_away_from_the_app() {
        let c = content(vec![person("Alice", false)]);
        assert!(plan(Some(&c), &AWAY).is_some());
        assert!(plan(None, &AWAY).is_none(), "pas d'appel");
        assert!(plan(Some(&c), &World { app_focused: true, ..AWAY }).is_none(), "Declined devant");
        assert!(plan(Some(&c), &World { allowed: false, ..AWAY }).is_none(), "verrouillée ou fantôme");
        assert!(plan(Some(&Content { enabled: false, ..c.clone() }), &AWAY).is_none(), "désactivé");
        assert!(plan(Some(&content(vec![])), &AWAY).is_none(), "personne");
    }

    #[test]
    fn preview_ignores_focus_but_never_lock_and_expires() {
        let c = Content { preview: true, enabled: false, ..content(vec![person("Alice", true)]) };
        let here = World { app_focused: true, ..AWAY };
        assert!(plan(Some(&c), &here).is_some());
        assert!(plan(Some(&c), &World { allowed: false, ..here }).is_none());
        assert!(plan(Some(&c), &World { age: Duration::from_secs(9), ..here }).is_none());
    }

    #[test]
    fn speaking_only_and_eight_at_most() {
        let mut people: Vec<Person> = (0..12).map(|i| person(&format!("p{i}"), false)).collect();
        people[10].speaking = true;
        let shown = plan(Some(&content(people.clone())), &AWAY).unwrap().people;
        let names: Vec<&str> = shown.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["p0", "p1", "p2", "p3", "p4", "p5", "p6", "p10"], "qui parle garde sa place, l'ordre aussi");
        let only = Content { speaking_only: true, ..content(people.clone()) };
        assert_eq!(plan(Some(&only), &AWAY).unwrap().people.len(), 1);
        people[10].speaking = false;
        assert!(plan(Some(&Content { speaking_only: true, ..content(people) }), &AWAY).is_none(), "personne ne parle : rien");
    }

    #[test]
    fn hostile_input_is_bounded() {
        let nasty = format!("  \u{202e}Bob\n\r\u{0}\u{2066}{}", "x".repeat(10_000));
        let c = Content { opacity: f32::NAN, size: "géante".into(), corner: "ailleurs".into(), ..content(vec![person(&nasty, false), person("\u{200b}\u{feff} ", false)]) };
        let s = plan(Some(&c), &AWAY).unwrap();
        assert!(s.people[0].name.starts_with("Bobxxx") && s.people[0].name.chars().count() == NAME_MAX);
        assert_eq!(s.people[1].name, "?");
        assert_eq!((s.alpha, s.scale, s.right, s.bottom), (255, 1.0, false, false));
    }

    #[test]
    fn only_vault_pictures_are_read() {
        assert_eq!(asset_path("http://declined.localhost/a/00ff#anim").as_deref(), Some("/a/00ff"));
        for bad in ["http://example.com/a/1", "file:///c:/a/1", "http://declined.localhost/f/1", "data:image/png;base64,AA", "", "/a/1"] {
            assert!(asset_path(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn broken_pictures_are_refused() {
        assert!(decode_avatar(b"pas une image").is_none());
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(300, 120, image::Rgba([1, 2, 3, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert_eq!(decode_avatar(&png).unwrap().0.len(), (AVATAR * AVATAR * 4) as usize);
    }
}
