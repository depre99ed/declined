//! La fenêtre elle-même, sur son fil : créée seulement quand il y a quelque chose à montrer, détruite sinon.

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{GetLastError, HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW, MonitorFromWindow, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, SetEvent, INFINITE};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindowThreadProcessId, MsgWaitForMultipleObjectsEx, PeekMessageW, RegisterClassW, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST, MSG,
    PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::draw::{render, Image, Text};
use super::{plan, shared, Scene, World};

static WAKE: AtomicIsize = AtomicIsize::new(0);

pub fn wake() {
    let e = WAKE.load(Ordering::Acquire);
    if e != 0 {
        // SAFETY: notre évènement, jamais fermé.
        unsafe { SetEvent(e as _) };
    }
}

/// Une fenêtre superposée et l'image qu'elle montre.
struct Overlay {
    hwnd: HWND,
    shown: bool,
}

impl Overlay {
    /// Crée la fenêtre, invisible. `capturable` : essais du développement seulement.
    fn create(capturable: bool) -> Result<Overlay, u32> {
        let class: Vec<u16> = "DeclinedOverlay".encode_utf16().chain([0]).collect();
        // SAFETY: chaînes terminées par zéro ; la procédure de fenêtre est celle de Windows, aucun code à nous
        // n'est rappelé. La fenêtre appartient à ce fil et Windows la détruit avec lui.
        unsafe {
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: instance, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc); // déjà enregistrée : sans effet
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let hwnd = CreateWindowExW(style, class.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
            if hwnd.is_null() {
                return Err(GetLastError());
            }
            let w = Overlay { hwnd, shown: false };
            // Pas de fenêtre qui se laisserait filmer : sans la protection, on ne montre rien.
            if SetWindowDisplayAffinity(hwnd, if capturable { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE }) == 0 {
                return Err(GetLastError());
            }
            Ok(w)
        }
    }

    /// Donne l'image à Windows, à cette place et avec cette opacité.
    fn put(&self, img: &Image, at: POINT, alpha: u8) -> Result<(), u32> {
        // SAFETY: la surface fait exactement `w` × `h` pixels de 4 octets ; tout ce qui est créé ici est libéré
        // ici (Windows garde sa propre copie de l'image).
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: img.w, biHeight: -img.h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() },
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            let surface = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let mut done = Err(GetLastError());
            if !surface.is_null() && !bits.is_null() {
                std::ptr::copy_nonoverlapping(img.px.as_ptr(), bits.cast::<u32>(), img.px.len());
                let old = SelectObject(dc, surface);
                let (size, from) = (SIZE { cx: img.w, cy: img.h }, POINT { x: 0, y: 0 });
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
                done = if UpdateLayeredWindow(self.hwnd, null_mut(), &at, &size, dc, &from, 0, &blend, ULW_ALPHA) != 0 { Ok(()) } else { Err(GetLastError()) };
                SelectObject(dc, old);
                DeleteObject(surface);
            }
            DeleteDC(dc);
            done
        }
    }

    fn show(&mut self) {
        if !self.shown {
            // SAFETY: notre fenêtre ; « sans activer » : le focus reste au jeu.
            unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
            self.shown = true;
        }
    }

    /// Repasse devant les autres fenêtres « toujours devant », sans rien redessiner.
    fn raise(&self) {
        // SAFETY: notre fenêtre.
        unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: détruite sur son fil.
        unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Zone utile et mise à l'échelle de l'écran où se trouve la fenêtre active, et si c'est une des nôtres.
fn foreground() -> (MONITORINFO, f32, bool) {
    // SAFETY: lectures seules ; structures de la taille annoncée.
    unsafe {
        let fg = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(fg, &mut pid);
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        GetMonitorInfoW(monitor, &mut info);
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (info, x as f32 / 96.0, !fg.is_null() && pid == GetCurrentProcessId())
    }
}

fn place(info: &MONITORINFO, dpi: f32, scene: &Scene, img: &Image) -> POINT {
    let m = (16.0 * dpi).round() as i32;
    let r = info.rcWork;
    POINT { x: if scene.right { r.right - img.w - m } else { r.left + m }, y: if scene.bottom { r.bottom - img.h - m } else { r.top + m } }
}

pub fn start(allowed: impl Fn() -> bool + Send + 'static) {
    // SAFETY: un évènement à remise à zéro automatique, gardé toute la vie de l'appli.
    let event = unsafe { CreateEventW(null(), 0, 0, null()) };
    if event.is_null() {
        return;
    }
    WAKE.store(event as isize, Ordering::Release);
    let capturable = cfg!(debug_assertions) && std::env::var_os("DECLINED_CAPTURE").is_some();
    let event = event as isize;
    let _ = std::thread::Builder::new().name("affichage-en-jeu".into()).spawn(move || {
        let Some(text) = Text::new() else { return };
        let mut window: Option<Overlay> = None;
        // Ce qui est à l'écran : de quoi ne rien redessiner quand rien ne change.
        let mut drawn: Option<(Scene, f32, u64, Image)> = None;
        let mut at = POINT { x: 0, y: 0 };
        let mut ticks = 0u32;
        loop {
            let (content, avatars, revision) = shared(|s| (s.content.clone(), s.avatars.clone(), s.revision));
            let now = content.as_ref().and_then(|(c, since)| {
                let (info, dpi, app_focused) = foreground();
                plan(Some(c), &World { allowed: allowed(), app_focused, age: since.elapsed() }).map(|scene| (scene, info, dpi))
            });
            // Rien à montrer : plus de fenêtre. Sans contenu du tout, on dort jusqu'à la prochaine nouvelle.
            let Some((scene, info, dpi)) = now else {
                (window, drawn) = (None, None);
                wait(event, if content.is_some() { 200 } else { INFINITE });
                continue;
            };
            let changed = !matches!(&drawn, Some((s, d, r, _)) if *s == scene && *d == dpi && *r == revision);
            if changed {
                let img = render(&scene, &avatars, dpi, &text);
                drawn = Some((scene, dpi, revision, img));
            }
            if let Some((scene, dpi, _, img)) = &drawn {
                let to = place(&info, *dpi, scene, img);
                if changed || window.is_some() && (to.x != at.x || to.y != at.y) {
                    at = to;
                    if window.is_none() {
                        window = Overlay::create(capturable).inspect_err(|e| tracing::warn!("affichage en jeu refusé par Windows ({e})")).ok();
                    }
                    if let Some(w) = window.as_mut() {
                        match w.put(img, to, scene.alpha) {
                            Ok(()) => w.show(),
                            Err(e) => {
                                tracing::warn!("affichage en jeu : image refusée ({e})");
                                window = None;
                            }
                        }
                    }
                }
            }
            ticks += 1;
            if ticks % 10 == 0 {
                window.iter().for_each(Overlay::raise);
            }
            wait(event, 200);
        }
    });
}

/// Attend une nouvelle ou le délai, en répondant aux messages de Windows.
fn wait(event: isize, ms: u32) {
    let event = event as windows_sys::Win32::Foundation::HANDLE;
    // SAFETY: un seul évènement valide ; boucle de messages ordinaire de ce fil.
    unsafe {
        MsgWaitForMultipleObjectsEx(1, &event, ms, QS_ALLINPUT, 0);
        let mut m: MSG = std::mem::zeroed();
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowDisplayAffinity, GetWindowLongW, IsWindow, IsWindowVisible, GWL_EXSTYLE};

    /// La vraie fenêtre, jamais montrée : Windows accepte l'image, la protection contre les captures et les styles.
    #[test]
    fn the_window_is_accepted_while_staying_hidden() {
        let w = Overlay::create(false).unwrap_or_else(|e| panic!("création refusée : {e}"));
        let img = Image { w: 4, h: 4, px: vec![0x8000_0000; 16] };
        w.put(&img, POINT { x: 0, y: 0 }, 200).unwrap_or_else(|e| panic!("image refusée : {e}"));
        let hwnd = w.hwnd;
        // SAFETY: notre fenêtre de test.
        unsafe {
            let mut affinity = 0;
            assert!(GetWindowDisplayAffinity(hwnd, &mut affinity) != 0 && affinity == WDA_EXCLUDEFROMCAPTURE);
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            for flag in [WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_EX_TOPMOST, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW] {
                assert!(style & flag != 0, "style {flag:#x}");
            }
            assert_eq!(IsWindowVisible(hwnd), 0);
            drop(w);
            assert_eq!(IsWindow(hwnd), 0, "détruite");
        }
    }
}
