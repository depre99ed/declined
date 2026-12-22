//! Veille discrète autour de l'appli : clés USB, verrouillage et mise en veille de Windows, logiciels
//! d'enregistrement et de contrôle à distance. Un coup d'œil par seconde, aucun crochet dans Windows.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use declined_core::app::App;
use declined_core::guard::Drive;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows_sys::Win32::System::Power::{PowerRegisterSuspendResumeNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS};
use windows_sys::Win32::System::RemoteDesktop::{WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SESSION};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, SwitchDesktop};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, DEVICE_NOTIFY_CALLBACK, PBT_APMSUSPEND, SM_REMOTESESSION};

const REMOVABLE: u32 = 2;

/// Logiciels capables d'enregistrer l'écran ou le son (noms d'exécutables, en minuscules).
const RECORDERS: &[(&str, &str)] = &[
    ("obs64.exe", "OBS Studio"),
    ("obs32.exe", "OBS Studio"),
    ("streamlabs obs.exe", "Streamlabs"),
    ("streamlabs desktop.exe", "Streamlabs"),
    ("audacity.exe", "Audacity"),
    ("sharex.exe", "ShareX"),
    ("bdcam.exe", "Bandicam"),
    ("fraps.exe", "Fraps"),
    ("xsplit.core.exe", "XSplit"),
    ("medal.exe", "Medal"),
    ("loom.exe", "Loom"),
    ("camrecorder.exe", "Camtasia"),
    ("camtasiastudio.exe", "Camtasia"),
    ("screentogif.exe", "ScreenToGif"),
    ("snagit32.exe", "Snagit"),
    ("snagiteditor.exe", "Snagit"),
    ("soundrecorder.exe", "Enregistreur vocal"),
    ("voicerecorder.exe", "Enregistreur vocal"),
    ("gamebarftserver.exe", "Xbox Game Bar (enregistrement)"),
    ("action.exe", "Mirillis Action!"),
    ("dxtory.exe", "Dxtory"),
];

/// Rewind laisse Declined hors de ses clips, image et son, à partir de cette version. Avant, il l'enregistre.
const REWIND_SAFE: [u16; 3] = [0, 4, 22];

fn rewind_records(version: Option<[u16; 3]>) -> bool {
    version.is_none_or(|v| v < REWIND_SAFE)
}

/// Numéro de version écrit dans un programme. Rien n'est lancé ni demandé au programme lui-même.
fn file_version(path: &std::path::Path) -> Option<[u16; 3]> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: tampon de la taille demandée par Windows ; la structure rendue vit dans ce tampon.
    unsafe {
        let n = GetFileVersionInfoSizeW(w.as_ptr(), std::ptr::null_mut());
        if n == 0 {
            return None;
        }
        let mut b = vec![0u32; (n as usize).div_ceil(4)];
        let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
        if GetFileVersionInfoW(w.as_ptr(), 0, n, b.as_mut_ptr().cast()) == 0 || VerQueryValueW(b.as_ptr().cast(), [b'\\' as u16, 0].as_ptr(), &mut p, &mut len) == 0 || (len as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let i = p.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        Some([(i.dwFileVersionMS >> 16) as u16, i.dwFileVersionMS as u16, (i.dwFileVersionLS >> 16) as u16])
    }
}

/// Programmes qui n'existent que pendant une prise de contrôle (ou qu'on ouvre pour ça). Ceux qui
/// tournent en permanence en arrière-plan sont exclus : une alerte continuelle ne servirait à rien.
const REMOTE: &[(&str, &str)] = &[
    ("teamviewer_desktop.exe", "TeamViewer"),
    ("quickassist.exe", "Assistance rapide"),
    ("msra.exe", "Assistance à distance Windows"),
    ("screenconnect.windowsclient.exe", "ScreenConnect"),
    ("ultraviewer_desktop.exe", "UltraViewer"),
    ("aeroadmin.exe", "AeroAdmin"),
    ("supremo.exe", "Supremo"),
    ("aa_v3.exe", "Ammyy Admin"),
];

pub fn start(handle: tauri::AppHandle, core: Arc<App>) {
    on_suspend(core.clone());
    std::thread::spawn(move || {
        let lock = |c: &Arc<App>| {
            lock_within(c, Duration::from_secs(8));
            crate::leave_no_trace(&handle);
        };
        let mut sys = System::new();
        let mut locked = false;
        let mut seen = Default::default();
        for n in 0u64.. {
            crate::background::look_for_someone(&mut seen);
            if core.set_drives(drives()) {
                lock(&core);
            }
            let now = windows_locked();
            if now && !locked && core.locks_with_windows() {
                lock(&core);
            }
            locked = now;
            if n % 5 == 0 {
                let (recorders, remote) = programs(&mut sys);
                core.set_local_recorders(recorders);
                core.set_remote_control(remote);
            }
            if n % 1800 == 60 {
                let c = core.clone();
                tauri::async_runtime::spawn(async move { c.refresh_duress().await });
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Attend au plus `d` ; le verrouillage, lui, va toujours au bout.
fn lock_within(core: &Arc<App>, d: Duration) {
    let c = core.clone();
    let _ = tauri::async_runtime::block_on(async { tokio::time::timeout(d, tokio::spawn(async move { c.lock().await })).await });
}

/// Mise en veille : les clés quittent la mémoire AVANT que le PC s'endorme.
fn on_suspend(core: Arc<App>) {
    static CORE: OnceLock<Arc<App>> = OnceLock::new();
    unsafe extern "system" fn told(_: *const core::ffi::c_void, kind: u32, _: *const core::ffi::c_void) -> u32 {
        if kind == PBT_APMSUSPEND {
            if let Some(c) = CORE.get().filter(|c| c.locks_with_windows()) {
                lock_within(c, Duration::from_millis(1500));
            }
        }
        0
    }
    let _ = CORE.set(core);
    let p = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(told), Context: std::ptr::null_mut() };
    let mut h = std::ptr::null_mut();
    // SAFETY: les paramètres sont lus pendant l'appel ; la fonction rappelée vit autant que l'appli.
    unsafe { PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, &p as *const _ as HANDLE, &mut h) };
}

/// Ce que Windows dit de la session : verrouillée, ouverte, ou inconnu.
fn session_locked() -> Option<bool> {
    let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
    // SAFETY: Windows alloue `n` octets, vérifiés avant lecture puis rendus.
    unsafe {
        if WTSQuerySessionInformationW(std::ptr::null_mut(), WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut p, &mut n) == 0 || p.is_null() {
            return None;
        }
        let i = p.cast::<WTSINFOEXW>().read_unaligned();
        WTSFreeMemory(p.cast());
        if (n as usize) < size_of::<WTSINFOEXW>() || i.Level != 1 {
            return None;
        }
        match i.Data.WTSInfoExLevel1.SessionFlags {
            0 => Some(true),
            1 => Some(false),
            _ => None,
        }
    }
}

/// Écran de verrouillage affiché. Une demande administrateur de Windows cache aussi le bureau : ce n'en
/// est pas un, d'où la question posée d'abord à Windows.
fn windows_locked() -> bool {
    if let Some(l) = session_locked() {
        return l;
    }
    const DESKTOP_SWITCHDESKTOP: u32 = 0x0100;
    // SAFETY: poignée ouverte puis refermée ici.
    unsafe {
        let d = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if d.is_null() {
            return true;
        }
        let ok = SwitchDesktop(d);
        CloseDesktop(d);
        ok == 0
    }
}

fn drives() -> Vec<Drive> {
    // SAFETY: lectures simples ; les tampons ont la taille annoncée.
    unsafe {
        let mask = GetLogicalDrives();
        (0..26u8)
            .filter(|i| mask >> i & 1 == 1)
            .filter_map(|i| {
                let path = format!("{}:\\", (b'A' + i) as char);
                let w: Vec<u16> = path.encode_utf16().chain([0]).collect();
                if GetDriveTypeW(w.as_ptr()) != REMOVABLE {
                    return None;
                }
                let (mut name, mut free) = ([0u16; 64], 0u64);
                let none = std::ptr::null_mut();
                // Lecteur de cartes vide : pas de volume, on l'ignore.
                if GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), 64, none, none, none, std::ptr::null_mut(), 0) == 0 {
                    return None;
                }
                GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut());
                let len = name.iter().position(|c| *c == 0).unwrap_or(64);
                Some(Drive { path, label: String::from_utf16_lossy(&name[..len]), free_mb: free >> 20 })
            })
            .collect()
    }
}

fn programs(sys: &mut System) -> (Vec<String>, Vec<String>) {
    // Seulement la liste des noms : pas de mémoire, de disque ni de processeur par processus.
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let (mut rec, mut remote, mut ask, mut rewind) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (pid, p) in sys.processes() {
        let name = p.name().to_string_lossy().to_lowercase();
        rec.extend(RECORDERS.iter().find(|(e, _)| *e == name).map(|(_, l)| l.to_string()));
        remote.extend(REMOTE.iter().find(|(e, _)| *e == name).map(|(_, l)| l.to_string()));
        if matches!(name.as_str(), "anydesk.exe" | "rustdesk.exe") {
            ask.push(*pid);
        }
        if name == "rewind.exe" {
            rewind.push(*pid);
        }
    }
    if !rewind.is_empty() {
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&rewind), false, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
        if rewind.iter().filter_map(|i| sys.process(*i)).any(|p| rewind_records(p.exe().and_then(file_version))) {
            rec.push("Rewind".into());
        }
    }
    if !ask.is_empty() {
        // Ces deux-là tournent aussi en service : leur ligne de commande dit s'ils servent vraiment.
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&ask), false, ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet));
        for p in ask.iter().filter_map(|i| sys.process(*i)) {
            let args: Vec<String> = p.cmd().iter().skip(1).map(|a| a.to_string_lossy().to_lowercase()).collect();
            if p.name().to_string_lossy().to_lowercase() == "anydesk.exe" {
                if !args.iter().any(|a| a == "--service" || a == "--control") && !p.cmd().is_empty() {
                    remote.push("AnyDesk".into());
                }
            } else if args.iter().any(|a| a == "--cm") {
                remote.push("RustDesk".into());
            }
        }
    }
    // SAFETY: lecture d'un état de Windows.
    if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 {
        remote.push("Bureau à distance".into());
    }
    for v in [&mut rec, &mut remote] {
        v.sort();
        v.dedup();
    }
    (rec, remote)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_old_rewind_is_reported() {
        assert!(rewind_records(None) && rewind_records(Some([0, 4, 21])) && rewind_records(Some([0, 3, 99])));
        assert!(!rewind_records(Some(REWIND_SAFE)) && !rewind_records(Some([1, 0, 0])));
        let shell = std::path::Path::new(&std::env::var_os("SystemRoot").unwrap()).join("explorer.exe");
        assert!(file_version(&shell).is_some()); // Windows ment sur ses propres numéros aux applis sans manifeste
        assert_eq!(file_version(std::path::Path::new("C:/rien.exe")), None);
    }

    /// Voit-on la version d'un Rewind ouvert sur ce PC ? (rien à vérifier s'il n'y en a pas)
    #[test]
    fn the_running_rewind_has_a_version() {
        let mut sys = System::new();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
        for p in sys.processes().values().filter(|p| p.name().eq_ignore_ascii_case("rewind.exe")) {
            println!("rewind : {:?}", p.exe().and_then(file_version));
        }
    }

    #[test]
    fn looks_at_this_pc_without_failing() {
        assert!(!windows_locked() || std::env::var_os("CI").is_some());
        let _ = drives();
        let (a, b) = programs(&mut System::new());
        println!("enregistreurs {a:?}, contrôle à distance {b:?}, clés {:?}", drives());
    }
}
