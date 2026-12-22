//! « Appuyer pour parler » : lit l'état d'UNE touche choisie, seulement pendant un appel et si
//! le réglage est activé. Rien n'est intercepté : le jeu au premier plan reçoit la touche aussi.

use std::sync::Arc;
use std::time::Duration;

use declined_core::app::App;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Nom d'une touche (voir lib/util/keys.ts) → code virtuel Windows.
fn vk(name: &str) -> Option<i32> {
    let b = name.as_bytes();
    if b.len() == 1 && b[0].is_ascii_alphanumeric() {
        return Some(b[0].to_ascii_uppercase() as i32);
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<i32>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some(0x6f + n);
    }
    if let Some(n) = name.strip_prefix("Numpad") {
        return Some(match n {
            "Multiply" => 0x6a,
            "Add" => 0x6b,
            "Subtract" => 0x6d,
            "Decimal" => 0x6e,
            "Divide" => 0x6f,
            "Enter" => 0x0d,
            d => 0x60 + d.parse::<i32>().ok().filter(|d| (0..=9).contains(d))?,
        });
    }
    Some(match name {
        "Ctrl" => 0x11,
        "Alt" => 0x12,
        "Shift" => 0x10,
        "Super" => 0x5b,
        "Space" => 0x20,
        "Enter" => 0x0d,
        "Tab" => 0x09,
        "Backspace" => 0x08,
        "Delete" => 0x2e,
        "Insert" => 0x2d,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "Up" => 0x26,
        "Down" => 0x28,
        "Left" => 0x25,
        "Right" => 0x27,
        "CapsLock" => 0x14,
        "Backquote" => 0xde,
        "Minus" => 0xdb,
        "Equal" => 0xbb,
        "IntlBackslash" => 0xe2,
        _ => return None,
    })
}

fn combo(keys: &str) -> Vec<i32> {
    let v: Vec<_> = keys.split('+').map(vk).collect();
    if v.iter().any(Option::is_none) { Vec::new() } else { v.into_iter().flatten().collect() }
}

pub fn watch(app: AppHandle, core: Arc<App>) {
    std::thread::spawn(move || {
        let (mut keys, mut down, mut n) = (Vec::new(), false, 0u32);
        loop {
            if n % 25 == 0 {
                if let Ok(k) = core.talk_key() {
                    keys = k.map(|k| combo(&k)).unwrap_or_default();
                }
            }
            n = n.wrapping_add(1);
            // SAFETY: simple lecture de l'état d'une touche, sans pointeur.
            let now = !keys.is_empty() && keys.iter().all(|k| unsafe { GetAsyncKeyState(*k) } < 0);
            if now != down {
                down = now;
                let _ = app.emit("ptt", down);
            }
            // Hors appel : un coup d'œil toutes les demi-secondes, donc aucun coût.
            std::thread::sleep(Duration::from_millis(if keys.is_empty() { 500 } else { 15 }));
            if keys.is_empty() {
                n = 0;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        assert_eq!(combo("Ctrl+Alt+A"), vec![0x11, 0x12, 0x41]);
        assert_eq!(combo("F13"), vec![0x7c]);
        assert_eq!(combo("Numpad4"), vec![0x64]);
        assert!(combo("Ctrl+???").is_empty());
    }
}
