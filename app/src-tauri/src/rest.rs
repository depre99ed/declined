//! Se faire petit quand personne ne regarde l'appli : le moteur d'affichage rend ses caches et libère la mémoire
//! vive. Rien ne s'arrête, messages et notifications arrivent toujours.

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL};
use windows::core::Interface;

#[tauri::command]
pub fn rest(window: WebviewWindow, on: bool) {
    let _ = window.with_webview(move |v| {
        // SAFETY: sur le fil de l'interface, comme WebView2 l'exige. Une vieille version sans ce réglage est ignorée.
        unsafe {
            let level = if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
            let _ = v.controller().CoreWebView2().and_then(|w| w.cast::<ICoreWebView2_19>()).and_then(|w| w.SetMemoryUsageTargetLevel(level));
        }
    });
}
