//! Pare-feu de Windows : savoir si Declined y est autorisé, et l'autoriser en une seule demande
//! administrateur. L'appli elle-même ne tourne jamais en administrateur : seul `netsh`, l'outil de
//! Windows, est lancé, avec deux ordres fixes qui ne concernent que cet exécutable.

use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::WaitForSingleObject;
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

const RULES: &str = r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";

/// `allowed`, `blocked` (une règle le refuse, et elle l'emporte sur les autres) ou `unset`.
pub fn status() -> &'static str {
    match std::env::current_exe() {
        Ok(exe) => judge(&rules(), &exe.to_string_lossy()),
        Err(_) => "unset",
    }
}

/// Ouvre la demande administrateur de Windows et attend la fin. `false` : elle a été refusée.
pub fn allow() -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let system = system_dir().ok_or("Dossier de Windows introuvable.")?;
    let args = command(&system, &exe)?;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file, args) = (wide("runas"), wide(&format!(r"{system}\cmd.exe")), wide(&args));
    // SAFETY: structure à zéro valable ; les textes vivent jusqu'à la fin de la fonction ; poignée refermée.
    unsafe {
        let mut i: SHELLEXECUTEINFOW = std::mem::zeroed();
        i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        i.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        i.lpVerb = verb.as_ptr();
        i.lpFile = file.as_ptr();
        i.lpParameters = args.as_ptr();
        i.nShow = SW_HIDE;
        if ShellExecuteExW(&mut i) == 0 {
            return match GetLastError() {
                ERROR_CANCELLED => Ok(false),
                e => Err(format!("Windows n'a pas pu ouvrir la demande administrateur (erreur {e}).")),
            };
        }
        if !i.hProcess.is_null() {
            WaitForSingleObject(i.hProcess, 30_000);
            CloseHandle(i.hProcess);
        }
    }
    if status() == "allowed" { Ok(true) } else { Err("Windows n'a pas gardé l'autorisation. Un antivirus ou un réglage de ce PC l'empêche peut-être.".into()) }
}

/// Retire toutes les règles d'entrée de cet exécutable (dont un refus), puis l'autorise en UDP seulement.
fn command(system: &str, exe: &Path) -> Result<String, String> {
    let exe = exe.to_str().filter(|p| !p.contains(['"', '%'])).ok_or("Le dossier d'installation contient un caractère que Windows ne sait pas transmettre.")?;
    let netsh = format!(r#""{system}\netsh.exe" advfirewall firewall"#);
    Ok(format!(r#"/d /s /c "{netsh} delete rule name=all dir=in program="{exe}" & {netsh} add rule name="Declined" dir=in action=allow protocol=UDP profile=private,public program="{exe}"""#))
}

fn system_dir() -> Option<String> {
    let mut b = [0u16; 260];
    // SAFETY: la taille annoncée est celle du tampon.
    let n = unsafe { GetSystemDirectoryW(b.as_mut_ptr(), b.len() as u32) } as usize;
    (n > 0 && n < b.len()).then(|| String::from_utf16_lossy(&b[..n]))
}

/// Les règles, telles que Windows les range : `v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=17|…`.
fn rules() -> Vec<String> {
    let path: Vec<u16> = RULES.encode_utf16().chain([0]).collect();
    let mut out = Vec::new();
    // SAFETY: tailles annoncées exactes, clé refermée ; lecture seule.
    unsafe {
        let mut key = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        let mut data = vec![0u16; 32 * 1024];
        for i in 0.. {
            let (mut name, mut n, mut kind, mut len) = ([0u16; 1024], 1024u32, 0u32, (data.len() * 2) as u32);
            match RegEnumValueW(key, i, name.as_mut_ptr(), &mut n, std::ptr::null(), &mut kind, data.as_mut_ptr().cast(), &mut len) {
                ERROR_SUCCESS if kind == REG_SZ => out.push(String::from_utf16_lossy(&data[..len as usize / 2]).trim_end_matches('\0').to_string()),
                ERROR_SUCCESS | windows_sys::Win32::Foundation::ERROR_MORE_DATA => {}
                _ => break,
            }
        }
        RegCloseKey(key);
    }
    out
}

fn judge(rules: &[String], exe: &str) -> &'static str {
    let (mut private, mut public) = (false, false);
    for r in rules {
        let all = |k: &str| r.split('|').filter_map(|f| f.split_once('=')).filter(|(n, _)| *n == k).map(|(_, v)| v.to_string()).collect::<Vec<_>>();
        let is = |k: &str, v: &str| all(k).iter().any(|x| x.eq_ignore_ascii_case(v));
        let mine = all("App").iter().any(|a| a.to_lowercase() == exe.to_lowercase());
        // 17 : UDP. Sans protocole, la règle vaut pour tous.
        if !mine || !is("Active", "TRUE") || !is("Dir", "In") || !(is("Protocol", "17") || all("Protocol").is_empty()) {
            continue;
        }
        if is("Action", "Block") {
            return "blocked";
        }
        let everywhere = all("Profile").is_empty();
        private |= everywhere || is("Profile", "Private");
        public |= everywhere || is("Profile", "Public");
    }
    // Un réseau de maison est souvent classé « public » par Windows : il faut les deux.
    if private && public { "allowed" } else { "unset" }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Users\Zoé & Co\AppData\Local\Declined\declined.exe";

    fn rule(action: &str, more: &str) -> String {
        format!(r"v2.33|Action={action}|Active=TRUE|Dir=In|{more}|App=c:\users\zoé & co\appdata\local\declined\DECLINED.exe|Name=Declined|")
    }

    #[test]
    fn verdicts() {
        let j = |r: &[String]| judge(r, EXE);
        assert_eq!(j(&[]), "unset");
        assert_eq!(j(&[rule("Allow", "Protocol=17|Profile=Private|Profile=Public")]), "allowed");
        assert_eq!(j(&[rule("Allow", "Protocol=17|Profile=Private"), rule("Allow", "Protocol=17|Profile=Public")]), "allowed");
        assert_eq!(j(&[rule("Allow", "")]), "allowed");
        assert_eq!(j(&[rule("Allow", "Protocol=17|Profile=Private")]), "unset");
        assert_eq!(j(&[rule("Allow", "Protocol=6")]), "unset");
        // Fenêtre de Windows fermée sans accepter : un refus, qui l'emporte.
        assert_eq!(j(&[rule("Allow", ""), rule("Block", "Protocol=17|Profile=Public")]), "blocked");
        assert_eq!(j(&[rule("Block", "").replace("Active=TRUE", "Active=FALSE")]), "unset");
        assert_eq!(j(&[rule("Block", "").replace("declined\\", "autre\\")]), "unset");
    }

    #[test]
    fn only_this_program_is_named() {
        let c = command(r"C:\Windows\system32", Path::new(EXE)).unwrap();
        assert_eq!(c.matches(&format!("program=\"{EXE}\"")).count(), 2);
        assert!(c.contains("protocol=UDP") && c.starts_with("/d /s /c \"") && c.ends_with("\"\""));
        assert!(command("C:", Path::new(r"C:\%TEMP%\declined.exe")).is_err());
    }

    #[test]
    fn windows_rules_can_be_read() {
        assert!(rules().iter().any(|r| r.contains("|Dir=In|")));
    }

    /// Windows lit bien les deux ordres (sans droits, il les refuse ensuite : rien n'est modifié).
    #[test]
    fn command_line_is_understood() {
        use std::os::windows::process::CommandExt;
        let s = system_dir().unwrap();
        let exe = Path::new(r"C:\Declined essai & co\absent.exe");
        let run = |a: &str| String::from_utf8_lossy(&std::process::Command::new(format!(r"{s}\cmd.exe")).raw_arg(a).creation_flags(0x0800_0000).output().unwrap().stdout).to_string();
        let good = run(&command(&s, exe).unwrap());
        let bad = run(&command(&s, exe).unwrap().replace("action=allow", "action=nimporte"));
        println!("bon : {good}\nmauvais : {bad}");
        // Une erreur de frappe fait réciter tout le mode d'emploi.
        assert!(good.len() * 3 < bad.len());
    }
}
