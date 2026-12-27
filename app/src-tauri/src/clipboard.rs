//! Fichiers copiés dans l'Explorateur puis collés dans l'appli : on lit leurs chemins, pas leurs
//! octets, pour pouvoir envoyer un fichier de n'importe quelle taille. Et copie de texte qui ne laisse
//! pas de trace dans l'historique de Windows.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Shell::DragQueryFileW;

const CF_HDROP: u32 = 15;

pub fn files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    // Le presse-papiers est refermé dans tous les cas ; la poignée reçue appartient à Windows.
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP) == 0 || OpenClipboard(std::ptr::null_mut()) == 0 {
            return out;
        }
        let h = GetClipboardData(CF_HDROP);
        if !h.is_null() {
            for i in 0..DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0).min(100) {
                let n = DragQueryFileW(h, i, std::ptr::null_mut(), 0);
                let mut b = vec![0u16; n as usize + 1];
                let n = DragQueryFileW(h, i, b.as_mut_ptr(), b.len() as u32);
                let p = PathBuf::from(OsString::from_wide(&b[..n as usize]));
                if p.is_file() {
                    out.push(p);
                }
            }
        }
        CloseClipboard();
    }
    out
}

const CF_UNICODETEXT: u32 = 13;
/// Formats reconnus par Windows (documentation « Cloud Clipboard and Clipboard History Formats »).
const PRIVATE: [&str; 3] = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];

/// Numéro du presse-papiers après notre dernière copie protégée ; 0 : rien à vider.
static OURS: AtomicU32 = AtomicU32::new(0);

/// Vide le presse-papiers s'il contient encore ce que l'appli y a mis.
pub fn clear_ours() {
    let seq = OURS.load(Ordering::Relaxed);
    // SAFETY: ouvert puis refermé ici. Une autre appli peut le tenir un instant : on insiste, et on ne l'oublie qu'une fois vidé.
    unsafe {
        for _ in 0..20 {
            if seq == 0 || GetClipboardSequenceNumber() != seq {
                break;
            }
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                EmptyClipboard();
                CloseClipboard();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if seq == 0 || GetClipboardSequenceNumber() != seq {
            let _ = OURS.compare_exchange(seq, 0, Ordering::Relaxed, Ordering::Relaxed);
        }
    }
}

pub fn copy(text: &str, guard: bool) -> Result<(), String> {
    let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    // SAFETY: Windows devient propriétaire de chaque bloc accepté ; le presse-papiers est refermé.
    let ok = unsafe {
        if (0..10).all(|_| OpenClipboard(std::ptr::null_mut()) == 0 && { std::thread::sleep(std::time::Duration::from_millis(10)); true }) {
            return Err("Le presse-papiers est occupé par une autre appli. Réessaie.".into());
        }
        EmptyClipboard();
        // Les interdictions d'abord : le texte n'est jamais présent sans elles.
        let mut kept_out = true;
        if guard {
            for f in PRIVATE {
                let name: Vec<u16> = f.encode_utf16().chain([0]).collect();
                kept_out &= put(RegisterClipboardFormatW(name.as_ptr()), &0u32.to_le_bytes());
            }
        }
        // Windows refuse une des interdictions : pas de copie plutôt qu'un texte gardé dans l'historique.
        let ok = kept_out && put(CF_UNICODETEXT, &wide);
        CloseClipboard();
        ok
    };
    if guard && ok {
        // Effacé au bout d'une minute, sauf si autre chose a été copié entre-temps.
        let seq = unsafe { GetClipboardSequenceNumber() };
        OURS.store(seq, Ordering::Relaxed);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(60));
            if OURS.load(Ordering::Relaxed) == seq {
                clear_ours();
            }
        });
    }
    if ok { Ok(()) } else { Err("Copie impossible.".into()) }
}

/// SAFETY : presse-papiers ouvert par l'appelant.
unsafe fn put(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        let p = GlobalLock(h);
        if p.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
        GlobalUnlock(h);
        !SetClipboardData(format, h).is_null()
    }
}
