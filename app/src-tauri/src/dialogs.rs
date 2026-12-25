//! Fenêtres « ouvrir » et « enregistrer » de Windows, sans laisser les fichiers choisis dans la liste des
//! éléments récents (menu Démarrer, Explorateur, clic droit sur l'appli).

use std::path::PathBuf;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, FOS_ALLOWMULTISELECT, FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
    FOS_OVERWRITEPROMPT, SIGDN_FILESYSPATH,
};

/// Une fenêtre Windows demande son propre fil ; rien n'est renvoyé si l'utilisateur annule.
async fn on_thread<T: Send + 'static>(f: impl FnOnce() -> windows::core::Result<T> + Send + 'static) -> Option<T> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        // SAFETY: initialisé puis libéré sur ce même fil, une fois la fenêtre refermée.
        let r = unsafe {
            let ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let r = f();
            if ok {
                CoUninitialize();
            }
            r
        };
        let _ = tx.send(r.ok());
    });
    rx.await.ok().flatten()
}

unsafe fn path(i: &IShellItem) -> windows::core::Result<PathBuf> {
    unsafe {
        let p = i.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = p.to_hstring();
        CoTaskMemFree(Some(p.0 as _));
        Ok(PathBuf::from(s.to_os_string()))
    }
}

/// Fenêtre à laquelle rattacher la boîte de dialogue.
pub fn owner(w: &tauri::WebviewWindow) -> Result<isize, String> {
    w.hwnd().map(|h| h.0 as isize).map_err(|e| e.to_string())
}

pub async fn open(parent: isize, multiple: bool, images: bool) -> Vec<PathBuf> {
    // SAFETY: appels COM documentés ; les chaînes vivent jusqu'à la fermeture de la fenêtre.
    on_thread(move || unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut o = d.GetOptions()? | FOS_DONTADDTORECENT | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST;
        if multiple {
            o |= FOS_ALLOWMULTISELECT;
        }
        d.SetOptions(o)?;
        let (name, spec) = (HSTRING::from("Images"), HSTRING::from("*.png;*.apng;*.jpg;*.jpeg;*.gif;*.webp"));
        if images {
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
        }
        d.Show(Some(HWND(parent as _)))?;
        let l = d.GetResults()?;
        (0..l.GetCount()?).map(|i| path(&l.GetItemAt(i)?)).collect()
    })
    .await
    .unwrap_or_default()
}

pub async fn save(parent: isize, name: String) -> Option<PathBuf> {
    // SAFETY: comme ci-dessus.
    on_thread(move || unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(d.GetOptions()? | FOS_DONTADDTORECENT | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)?;
        d.SetFileName(&HSTRING::from(name.as_str()))?;
        // L'extension du fichier reçu est gardée si on ne retape que le nom.
        let (label, ext) = match name.rsplit_once('.') {
            Some((_, e)) if (1..=8).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()) => (HSTRING::from(format!("Fichier {}", e.to_uppercase())), e.to_string()),
            _ => (HSTRING::new(), String::new()),
        };
        let (spec, all, any) = (HSTRING::from(format!("*.{ext}")), HSTRING::from("Tous les fichiers"), HSTRING::from("*.*"));
        if !ext.is_empty() {
            let f = |n: &HSTRING, s: &HSTRING| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) };
            d.SetFileTypes(&[f(&label, &spec), f(&all, &any)])?;
            d.SetDefaultExtension(&HSTRING::from(ext.as_str()))?;
        }
        d.Show(Some(HWND(parent as _)))?;
        path(&d.GetResult()?)
    })
    .await
}
