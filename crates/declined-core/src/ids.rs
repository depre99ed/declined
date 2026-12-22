//! Identifiants. Aucun n'est choisi par celui qui envoie : chacun se calcule à partir du
//! contenu qu'il désigne. Impossible, donc, de donner à un fil l'identifiant d'une autre
//! conversation, de recréer un salon supprimé sous le même nom interne, d'envoyer deux versions
//! d'une même opération ou de remplacer l'acte de création d'un serveur.
//!
//! Forme : une lettre (`d` MP, `g` groupe, `s` serveur, `c` salon, `t` fil, `k` catégorie,
//! `r` rôle, `e` emoji, `n` son, `m` message, `o` autre opération) puis 32 chiffres hexadécimaux.

/// Identifiant dérivé de plusieurs champs (longueurs incluses, donc sans ambiguïté).
pub fn derive(prefix: char, label: &str, parts: &[&[u8]]) -> String {
    let mut h = blake3::Hasher::new_derive_key("declined/v1 identifiants");
    for p in std::iter::once(label.as_bytes()).chain(parts.iter().copied()) {
        h.update(&(p.len() as u64).to_le_bytes());
        h.update(p);
    }
    format!("{prefix}{}", hex::encode(&h.finalize().as_bytes()[..16]))
}

/// Objet créé par une opération (salon, rôle, fil…).
pub fn child(prefix: char, op_id: &str) -> String {
    derive(prefix, "objet", &[prefix.to_string().as_bytes(), op_id.as_bytes()])
}

pub fn valid(id: &str, kinds: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 33 && kinds.as_bytes().contains(&b[0]) && b[1..].iter().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// Les 16 octets d'un identifiant valide.
pub fn raw(id: &str) -> Option<[u8; 16]> {
    if !valid(id, "dgsctkremo") {
        return None;
    }
    hex::decode(&id[1..]).ok()?.try_into().ok()
}

pub fn valid_uid(u: &str) -> bool {
    u.len() == 64 && u.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// Empreinte d'image ou identifiant de 16 octets, en hexadécimal minuscule.
pub fn valid_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// Un nom affichable : ni caractère de contrôle, ni caractère invisible ou qui inverse le sens
/// de lecture (ils servent à imiter le nom de quelqu'un d'autre).
pub fn clean_text(s: &str) -> bool {
    !s.chars().any(|c| {
        c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{3164}' | '\u{e0000}'..='\u{e007f}')
            && c != '\u{200d}' // liant des emojis composés
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes() {
        let a = derive('c', "x", &[b"ab", b"c"]);
        assert!(valid(&a, "c") && !valid(&a, "t") && raw(&a).is_some());
        assert_ne!(a, derive('c', "x", &[b"a", b"bc"]));
        for bad in ["", "é", "s", "é0000000000000000000000000000000", "S00000000000000000000000000000000", "s0000000000000000000000000000000G"] {
            assert!(!valid(bad, "s"), "{bad}");
            assert!(raw(bad).is_none());
        }
        assert!(clean_text("Zoé 👩‍💻") && !clean_text("Ali\u{202e}ce") && !clean_text("Bob\u{200b}"));
    }
}
