//! L'appli en fond : icône près de l'horloge, démarrage avec Windows, inactivité du PC.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, POINT};
use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::CoreState;

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Verrouille proprement (les derniers messages partent), puis ferme.
pub fn quit(app: &AppHandle) {
    let app = app.clone();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    let core = app.state::<CoreState>().app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = tokio::time::timeout(Duration::from_secs(4), tokio::spawn(async move { core.lock().await })).await;
        crate::leave_no_trace(&app);
        app.exit(0);
    });
}

pub fn tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(app, &[&item("open", "Ouvrir")?, &item("lock", "Verrouiller")?, &PredefinedMenuItem::separator(app)?, &item("quit", "Quitter")?])?;
    TrayIconBuilder::with_id("main")
        .icon(tauri::include_image!("icons/tray.png"))
        .tooltip(&app.package_info().name)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show(app),
            "quit" => quit(app),
            _ => {
                let (core, h) = (app.state::<CoreState>().app.clone(), app.clone());
                tauri::async_runtime::spawn(async move {
                    let _ = core.lock().await;
                    crate::leave_no_trace(&h);
                });
            }
        })
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show(t.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "Declined";

/// Met la clé « Run » de Windows d'accord avec le réglage. N'écrit que si elle doit changer.
/// `false` : Windows a refusé, le réglage affiché ne dit plus la vérité.
pub fn sync_autostart(want: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let (key, name, cmd) = (wide(RUN), wide(VALUE), wide(&format!("\"{}\"", exe.display())));
    let mut now = [0u16; 1024];
    let mut len = std::mem::size_of_val(&now) as u32;
    // SAFETY: chaînes terminées par zéro, tampon de la taille annoncée.
    unsafe {
        let there = RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), now.as_mut_ptr().cast(), &mut len) == ERROR_SUCCESS;
        if want && !(there && now[..len as usize / 2] == cmd[..]) {
            let e = RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, cmd.as_ptr().cast(), (cmd.len() * 2) as u32);
            if e != ERROR_SUCCESS {
                tracing::warn!("démarrage avec Windows refusé (code {e})");
                return false;
            }
        } else if !want && there {
            let e = RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
            if e != ERROR_SUCCESS {
                tracing::warn!("démarrage avec Windows toujours actif (code {e})");
                return false;
            }
        }
    }
    true
}

/// Heure (`GetTickCount`) du dernier geste humain vu par `look_for_someone`.
static LAST_GESTURE: AtomicU32 = AtomicU32::new(0);

/// Quelqu'un est-il devant le PC ? Appelé chaque seconde. Windows ne suffit pas : un programme qui empêche la
/// veille simule une touche de temps en temps, et le verrouillage automatique n'arriverait jamais. Compte donc
/// une souris qui bouge, ou des frappes deux secondes de suite ; jamais ce qui est tapé.
pub fn look_for_someone(seen: &mut (u32, (i32, i32), bool)) {
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: structures initialisées, durée de vie locale.
    unsafe {
        GetLastInputInfo(&mut i);
        GetCursorPos(&mut p);
    }
    let input = i.dwTime != seen.0;
    if (p.x, p.y) != seen.1 || input && seen.2 || LAST_GESTURE.load(Relaxed) == 0 {
        LAST_GESTURE.store(unsafe { GetTickCount() }.max(1), Relaxed);
    }
    *seen = (i.dwTime, (p.x, p.y), input);
}

/// Millisecondes depuis le dernier geste sur le PC, toutes applis confondues.
#[tauri::command]
pub fn idle_ms() -> u32 {
    // SAFETY: simple lecture de l'horloge.
    unsafe { GetTickCount() }.wrapping_sub(LAST_GESTURE.load(Relaxed))
}
