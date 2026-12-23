//! Journal du menu « Avancé » : éteint par défaut, gardé en mémoire seulement, effacé quand on l'éteint, au
//! verrouillage et à la fermeture. Rien n'est écrit sur le disque ni envoyé.

use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use tracing::field::{Field, Visit};
use tracing::{span, Event, Level, Metadata, Subscriber};

const KEEP: usize = 1_000;
static ON: AtomicBool = AtomicBool::new(false);
static LINES: Mutex<VecDeque<Line>> = Mutex::new(VecDeque::new());

#[derive(Clone, serde::Serialize)]
pub struct Line {
    at: u64,
    level: &'static str,
    from: String,
    text: String,
}

struct Text(String);
impl Visit for Text {
    fn record_debug(&mut self, f: &Field, v: &dyn std::fmt::Debug) {
        let _ = if f.name() == "message" { write!(self.0, "{v:?}") } else { write!(self.0, " {}={v:?}", f.name()) };
    }
}

struct Journal;
impl Subscriber for Journal {
    fn enabled(&self, m: &Metadata<'_>) -> bool {
        let max = if m.target().starts_with("declined") { Level::DEBUG } else { Level::WARN };
        ON.load(Ordering::Relaxed) && *m.level() <= max
    }
    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn event(&self, e: &Event<'_>) {
        let mut t = Text(String::new());
        e.record(&mut t);
        t.0.truncate((0..=400).rev().find(|i| t.0.is_char_boundary(*i)).unwrap_or(0));
        let m = e.metadata();
        let line = Line { at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64), level: m.level().as_str(), from: m.target().to_string(), text: t.0 };
        if let Ok(mut l) = LINES.lock() {
            if l.len() >= KEEP {
                l.pop_front();
            }
            l.push_back(line);
        }
    }
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

pub fn install() {
    let _ = tracing::subscriber::set_global_default(Journal);
}

pub fn clear() {
    if let Ok(mut l) = LINES.lock() {
        l.clear();
    }
}

/// Allume ou éteint le journal, puis rend ce qu'il contient. `on` absent : lecture seule.
#[tauri::command]
pub fn journal(on: Option<bool>) -> (bool, Vec<Line>) {
    if let Some(on) = on {
        ON.store(on, Ordering::Relaxed);
        tracing::callsite::rebuild_interest_cache();
        if !on {
            clear();
        }
    }
    (ON.load(Ordering::Relaxed), LINES.lock().map(|l| l.iter().cloned().collect()).unwrap_or_default())
}
