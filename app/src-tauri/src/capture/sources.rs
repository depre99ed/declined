//! Ce qu'on peut partager : chaque écran et chaque fenêtre visible, avec son nom, son icône et une vignette.

use base64::Engine as _;
use serde::Serialize;
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::*;

const THUMB: (i32, i32) = (320, 180);
const ICON: i32 = 32;

#[derive(Serialize)]
pub struct Source {
    /// `m:` écran ou `w:` fenêtre, puis son numéro pour Windows.
    pub id: String,
    pub kind: &'static str,
    pub name: String,
    /// Programme propriétaire, sans extension.
    pub app: String,
    pub width: i32,
    pub height: i32,
    pub thumbnail: Option<String>,
    pub icon: Option<String>,
}

/// Ce que l'interface a choisi, retrouvé parmi ce qui existe vraiment à cet instant.
pub enum Target {
    Screen(HMONITOR),
    Window(HWND),
}

pub fn find(id: &str) -> Option<Target> {
    let (kind, n) = id.split_once(':')?;
    let n: isize = n.parse().ok()?;
    match kind {
        "m" => monitors().into_iter().find(|m| m.0 as isize == n).map(Target::Screen),
        "w" => windows().into_iter().find(|w| w.0 as isize == n).map(Target::Window),
        _ => None,
    }
}

/// Nom de l'écran pour Windows (`\\.\DISPLAY1`), qui reste le même quand son numéro change.
pub fn screen_name(t: &Target) -> Option<String> {
    match t {
        Target::Screen(m) => monitor(*m).map(|i| String::from_utf16_lossy(&i.szDevice)),
        Target::Window(_) => None,
    }
}

pub fn screen_named(name: &str) -> Option<Target> {
    monitors().into_iter().find(|m| monitor(*m).is_some_and(|i| String::from_utf16_lossy(&i.szDevice) == name)).map(Target::Screen)
}

/// La même fenêtre, même réduite entre-temps.
pub fn still_there(id: &str) -> Option<Target> {
    let w = HWND(id.strip_prefix("w:")?.parse::<isize>().ok()? as *mut _);
    // SAFETY: simple question à Windows.
    unsafe { IsWindow(Some(w)) }.as_bool().then_some(Target::Window(w))
}

/// Ce qui, en changeant, oblige à reprendre la capture d'un écran : numéro, place, définition, jeu en plein écran exclusif.
pub fn look(t: &Target) -> Option<(isize, [i32; 4], bool)> {
    let Target::Screen(m) = t else { return None };
    let r = monitor(*m)?.monitorInfo.rcMonitor;
    // SAFETY: simple question à Windows.
    let game = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN);
    Some((m.0 as isize, [r.left, r.top, r.right, r.bottom], game))
}

fn monitor(m: HMONITOR) -> Option<MONITORINFOEXW> {
    let mut i = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
    // SAFETY: structure de la taille annoncée.
    unsafe { GetMonitorInfoW(m, (&raw mut i).cast()) }.as_bool().then_some(i)
}

pub fn list() -> Vec<Source> {
    let mut out: Vec<Source> = monitors()
        .into_iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            // SAFETY: structure de la taille annoncée.
            unsafe { GetMonitorInfoW(m, &mut info) }.as_bool().then_some(())?;
            let r = info.rcMonitor;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let main = info.dwFlags & 1 == 1; // MONITORINFOF_PRIMARY
            let name = if main { format!("Écran {} (principal)", i + 1) } else { format!("Écran {}", i + 1) };
            Some(Source { id: format!("m:{}", m.0 as isize), kind: "screen", name, app: String::new(), width: w, height: h, thumbnail: screen_thumb(r), icon: None })
        })
        .collect();
    // Une fenêtre figée ne se dessine pas, et bloquerait celui qui le lui demande : chacune a son fil et son délai.
    let (tx, rx) = std::sync::mpsc::channel();
    let first = out.len();
    for (i, w) in windows().into_iter().enumerate() {
        let r = bounds(w);
        out.push(Source { id: format!("w:{}", w.0 as isize), kind: "window", name: title(w), app: app_name(w), width: r.right - r.left, height: r.bottom - r.top, thumbnail: None, icon: None });
        // SAFETY: simple question à Windows.
        if unsafe { IsHungAppWindow(w) }.as_bool() {
            continue;
        }
        let (tx, h) = (tx.clone(), w.0 as isize);
        std::thread::spawn(move || {
            let w = HWND(h as *mut _);
            let _ = tx.send((first + i, icon(w), window_thumb(w, r)));
        });
    }
    drop(tx);
    let end = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    while let Ok((i, icon, thumb)) = rx.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) {
        (out[i].icon, out[i].thumbnail) = (icon, thumb);
    }
    out
}

fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL {
        // SAFETY: `p` est le vecteur ci-dessous, vivant pendant l'énumération.
        unsafe { (*(p.0 as *mut Vec<HMONITOR>)).push(m) };
        true.into()
    }
    let mut v = Vec::new();
    // SAFETY: voir `each`.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// Fenêtres qu'une personne reconnaîtrait : visibles, titrées, pas réduites, pas les nôtres.
fn windows() -> Vec<HWND> {
    unsafe extern "system" fn each(w: HWND, p: LPARAM) -> BOOL {
        // SAFETY: comme ci-dessus ; `w` est valable pendant l'appel.
        unsafe {
            if shareable(w) {
                (*(p.0 as *mut Vec<HWND>)).push(w);
            }
        }
        true.into()
    }
    let mut v = Vec::new();
    // SAFETY: voir `each`.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

unsafe fn shareable(w: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(w).as_bool() || IsIconic(w).as_bool() || GetWindowTextLengthW(w) == 0 || GetAncestor(w, GA_ROOT) != w {
            return false;
        }
        if GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 || owner(w) == std::process::id() {
            return false;
        }
        let mut cloaked = 0u32; // autre bureau virtuel, ou appli du Store en veille
        let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let r = bounds(w);
        cloaked == 0 && r.right - r.left > 60 && r.bottom - r.top > 60 && title(w) != "Program Manager"
    }
}

fn bounds(w: HWND) -> RECT {
    let mut r = RECT::default();
    // SAFETY: taille annoncée exacte.
    unsafe {
        if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32).is_err() {
            let _ = GetWindowRect(w, &mut r);
        }
    }
    r
}

fn title(w: HWND) -> String {
    let mut b = [0u16; 256];
    // SAFETY: tampon borné.
    let n = unsafe { GetWindowTextW(w, &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}

fn owner(w: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: écrit un entier.
    unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
    pid
}

/// Programme derrière une fenêtre. Celles du Store appartiennent toutes à un même hôte : le vrai est dedans.
pub fn program(w: HWND) -> u32 {
    let pid = owner(w);
    if exe(pid).as_deref() != Some("ApplicationFrameHost") {
        return pid;
    }
    unsafe extern "system" fn each(c: HWND, p: LPARAM) -> BOOL {
        // SAFETY: `p` désigne le couple ci-dessous.
        let found = unsafe { &mut *(p.0 as *mut (u32, u32)) };
        let o = owner(c);
        if o != found.0 {
            found.1 = o;
        }
        (found.1 == 0).into()
    }
    let mut found = (pid, 0u32);
    // SAFETY: voir `each`.
    unsafe {
        let _ = EnumChildWindows(Some(w), Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    if found.1 == 0 { pid } else { found.1 }
}

/// Programme dont il faut capter le son. Une appli bâtie sur WebView2 (Teams, Outlook…) le joue dans un moteur à part,
/// que Windows ne lui rattache pas.
/// None : pas de son à partager. Windows capte un programme ET tout ce qu'il a lancé ; or l'Explorateur a lancé
/// presque tout, Declined compris : partager un dossier enverrait la voix des autres.
pub fn voice(w: HWND) -> Option<u32> {
    let pid = program(w);
    if exe(pid).is_none_or(|n| n.eq_ignore_ascii_case("explorer")) || ancestors(std::process::id()).contains(&pid) {
        return None;
    }
    Some(engine(pid))
}

fn ancestors(mut pid: u32) -> Vec<u32> {
    let parent: std::collections::HashMap<u32, u32> = processes().into_iter().map(|(p, up, _)| (p, up)).collect();
    let mut v = Vec::new();
    while let Some(up) = parent.get(&pid).copied().filter(|u| *u != 0 && !v.contains(u)) {
        v.push(up);
        pid = up;
    }
    v
}

fn engine(pid: u32) -> u32 {
    processes().into_iter().find(|(_, up, name)| *up == pid && name.eq_ignore_ascii_case("msedgewebview2.exe")).map_or(pid, |(p, ..)| p)
}

/// Numéro, numéro du parent et nom de chaque programme.
fn processes() -> Vec<(u32, u32, String)> {
    // SAFETY: structure de la taille annoncée ; poignée refermée.
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Vec::new() };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = Vec::new();
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            found.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

fn exe(pid: u32) -> Option<String> {
    // SAFETY: poignée refermée, tampon borné.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 512], 512u32);
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.ok()?;
        let p = String::from_utf16_lossy(&b[..n as usize]);
        Some(std::path::Path::new(&p).file_stem()?.to_string_lossy().into_owned())
    }
}

fn app_name(w: HWND) -> String {
    exe(program(w)).unwrap_or_default()
}

// ---------------------------------------------------------------- images

/// Dessine dans une image de `w` × `h` et la rend en PNG prêt à afficher.
fn paint(w: i32, h: i32, alpha: bool, draw: impl FnOnce(HDC) -> bool) -> Option<String> {
    let mut px = pixels(w, h, draw)?;
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
        if !alpha {
            p[3] = 255;
        }
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_compression(png::Compression::Fast);
    e.write_header().ok()?.write_image_data(&px).ok()?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
}

/// Pixels bleu-vert-rouge-alpha, ligne du haut d'abord.
fn pixels(w: i32, h: i32, draw: impl FnOnce(HDC) -> bool) -> Option<Vec<u8>> {
    // SAFETY: tout ce qui est créé est libéré ; le tampon rendu par Windows fait w × h × 4 octets.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return None;
        };
        let old = SelectObject(dc, bmp.into());
        let ok = draw(dc);
        let _ = GdiFlush();
        let v = ok.then(|| std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec());
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        v
    }
}

/// Plus grande taille aux proportions de la source qui tient dans la vignette.
fn fit(w: i32, h: i32) -> (i32, i32) {
    let k = (THUMB.0 as f64 / w as f64).min(THUMB.1 as f64 / h as f64).min(1.0);
    (((w as f64 * k) as i32).max(1), ((h as f64 * k) as i32).max(1))
}

fn screen_thumb(r: RECT) -> Option<String> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (tw, th) = fit(w, h);
    paint(tw, th, false, |dc| {
        // SAFETY: le contexte de l'écran est rendu.
        unsafe {
            let screen = GetDC(None);
            SetStretchBltMode(dc, HALFTONE);
            let ok = StretchBlt(dc, 0, 0, tw, th, Some(screen), r.left, r.top, w, h, SRCCOPY).as_bool();
            ReleaseDC(None, screen);
            ok
        }
    })
}

fn window_thumb(win: HWND, seen: RECT) -> Option<String> {
    let mut full = RECT::default();
    // SAFETY: écrit un rectangle.
    unsafe { GetWindowRect(win, &mut full) }.ok()?;
    let (fw, fh) = (full.right - full.left, full.bottom - full.top);
    let (w, h) = (seen.right - seen.left, seen.bottom - seen.top);
    if fw <= 0 || fh <= 0 || fw > 8192 || fh > 8192 {
        return None;
    }
    let (tw, th) = fit(w, h);
    paint(tw, th, false, |dc| {
        // La fenêtre se dessine en entier dans une image à part, puis on réduit ce qui s'en voit.
        // SAFETY: comme dans `pixels`.
        unsafe {
            let screen = GetDC(None);
            let big = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, fw, fh);
            ReleaseDC(None, screen);
            let old = SelectObject(big, bmp.into());
            const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
            let ok = PrintWindow(win, big, FULL_CONTENT).as_bool();
            SetStretchBltMode(dc, HALFTONE);
            let ok = ok && StretchBlt(dc, 0, 0, tw, th, Some(big), seen.left - full.left, seen.top - full.top, w, h, SRCCOPY).as_bool();
            SelectObject(big, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(big);
            ok
        }
    })
}

fn icon(w: HWND) -> Option<String> {
    // SAFETY: une fenêtre figée ne nous bloque pas (délai) ; l'icône appartient à la fenêtre, on ne la détruit pas.
    let i = unsafe {
        let ask = |kind: u32| {
            let mut r = 0usize;
            SendMessageTimeoutW(w, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG, 60, Some(&mut r));
            r as isize
        };
        [ask(ICON_BIG), ask(ICON_SMALL2), GetClassLongPtrW(w, GCLP_HICON) as isize, GetClassLongPtrW(w, GCLP_HICONSM) as isize].into_iter().find(|i| *i != 0)?
    };
    paint(ICON, ICON, true, |dc| unsafe { DrawIconEx(dc, 0, 0, HICON(i as *mut _), ICON, ICON, 0, None, DI_NORMAL) }.is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_keep_their_shape() {
        assert_eq!(fit(1920, 1080), (320, 180));
        assert_eq!(fit(1080, 1920), (101, 180));
        assert_eq!(fit(200, 100), (200, 100));
    }

    #[test]
    fn this_pc_has_something_to_share() {
        let l = list();
        assert!(l.iter().any(|s| s.kind == "screen" && s.thumbnail.is_some()));
        for s in &l {
            assert!(find(&s.id).is_some(), "{}", s.id);
            assert!(!s.name.is_empty());
        }
        assert!(find("w:1").is_none() && find("m:0").is_none() && find("x").is_none());
    }
}
