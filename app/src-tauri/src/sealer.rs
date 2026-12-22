//! Protection de Windows liée au compte (DPAPI) : ce qui est chiffré ici ne se relit que dans ce compte
//! Windows, sur ce PC. Sert à l'ouverture sans mot de passe.

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

const PURPOSE: &[u8] = b"declined/open.key/1";

/// `on` : chiffre, sinon déchiffre. `None` : Windows a refusé (autre compte, autre PC, fichier abîmé).
pub fn seal(on: bool, data: &[u8]) -> Option<Vec<u8>> {
    let blob = |b: &[u8]| CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr().cast_mut() };
    let (from, extra) = (blob(data), blob(PURPOSE));
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: les entrées vivent pendant l'appel et ne sont que lues ; la sortie est copiée, effacée puis rendue.
    unsafe {
        let ok = if on {
            CryptProtectData(&from, std::ptr::null(), &extra, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&from, std::ptr::null_mut(), &extra, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let s = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let v = s.to_vec();
        s.fill(0);
        std::hint::black_box(&s);
        LocalFree(out.pbData.cast());
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::seal;

    #[test]
    fn only_windows_opens_it() {
        let s = seal(true, &[7; 32]).unwrap();
        assert!(!s.windows(8).any(|w| w == [7; 8]));
        assert_eq!(seal(false, &s).unwrap(), [7; 32]);
        let mut bad = s.clone();
        let n = bad.len() / 2;
        bad[n] ^= 1;
        assert!(seal(false, &bad).is_none());
    }
}
