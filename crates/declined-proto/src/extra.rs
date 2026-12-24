//! Ajouts depuis la 1.0.5, **à la suite** d'un contenu connu.
//!
//! postcard ne regarde pas ce qui suit ce qu'il attend : une 1.0.4 lit la carte ou l'opération comme
//! avant et ignore la suite, qui reste couverte par la signature et par l'identifiant (calculés sur
//! tous les octets). Aucune variante nouvelle, donc rien qu'une ancienne version refuserait — et surtout
//! aucune opération de serveur qu'elle jetterait en bloquant tout ce qui s'appuie dessus.
//!
//! Plus tard : ajouter d'autres champs encore à la suite, jamais au milieu.

use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub type Rgb = [u8; 3];

/// Polices proposées pour un pseudo (la liste est dans l'interface).
pub const NAME_FONTS: u8 = 13;
/// Effets d'un pseudo : uni, dégradé, néon, toon, pop, gomme, prisme — et combien de couleurs chacun demande.
pub const NAME_COLORS: [usize; 7] = [1, 2, 1, 2, 2, 1, 5];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameLook {
    pub font: u8,
    pub effect: u8,
    pub colors: Vec<Rgb>,
}

impl NameLook {
    pub fn valid(&self) -> bool {
        self.font < NAME_FONTS && NAME_COLORS.get(self.effect as usize) == Some(&self.colors.len())
    }
}

/// À la suite d'une carte.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CardExtra {
    pub name: Option<NameLook>,
    /// Thème du profil : couleur principale, couleur d'accent.
    pub theme: Option<[Rgb; 2]>,
}

/// À la suite d'un `SetNickname` sur soi-même : mon profil dans CE serveur.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ServerProfile {
    pub avatar: Option<[u8; 32]>,
    pub banner: Option<[u8; 32]>,
    pub bio: Option<String>,
    pub theme: Option<[Rgb; 2]>,
}

/// À la suite d'un `UpdateRole` : seconde couleur du dégradé.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RoleExtra {
    pub color2: Option<Rgb>,
}

/// Capsule temporelle : la carte scellée qui annonce un message à venir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capsule {
    /// Date d'ouverture (ms).
    pub opens_at: i64,
}

/// Autocollant : son nom dans le serveur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sticker {
    pub name: String,
}

/// Étiquettes d'un sujet de forum, au plus.
pub const MAX_TAGS: usize = 5;

/// À la suite d'un message (`MsgOp`). L'ordre des champs est figé.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PostExtra {
    /// Ce message est une carte scellée.
    pub capsule: Option<Capsule>,
    /// Ce message est le contenu d'une capsule : identifiant de sa carte.
    pub opens: Option<String>,
    pub sticker: Option<Sticker>,
    pub tags: Vec<u8>,
}

impl PostExtra {
    /// Ce qu'on garde : un champ hors bornes n'existe pas.
    pub fn valid(mut self) -> Self {
        self.capsule = self.capsule.filter(|c| c.opens_at > 0);
        self.opens = self.opens.filter(|m| message_id(m));
        self.sticker = self.sticker.filter(|s| (1..=32).contains(&s.name.chars().count()) && !s.name.trim().is_empty() && clean(&s.name));
        self.tags.truncate(MAX_TAGS);
        self
    }
}

/// Identifiant d'un message : `m` puis 32 chiffres hexadécimaux.
fn message_id(id: &str) -> bool {
    id.len() == 33 && id.starts_with('m') && id.bytes().skip(1).all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// Ni caractère de contrôle, ni invisible, ni inversion du sens de lecture.
fn clean(s: &str) -> bool {
    !s.chars().any(|c| c.is_control() || (c != '\u{200d}' && matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{3164}' | '\u{e0000}'..='\u{e007f}')))
}

/// À la suite d'un `CreateEmoji` : cette image est un autocollant du serveur. Une version plus
/// ancienne y voit un emoji.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EmojiExtra {
    pub sticker: Option<Sticker>,
}

/// À la suite d'un `CreateChannel` (salon texte : c'est un forum) ou d'un `UpdateChannel` (ses
/// étiquettes). Une version plus ancienne y voit un salon texte avec des fils.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ChannelExtra {
    pub forum: bool,
    pub tags: Vec<ForumTag>,
}

/// Les sujets désignent une étiquette par son numéro : renommer ou retirer les autres ne change rien.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForumTag {
    pub id: u8,
    pub name: String,
}

/// Octets à coller après le contenu.
pub fn tail<T: Serialize>(extra: &T) -> Vec<u8> {
    crate::encode(extra).unwrap_or_default()
}

/// Ce qui suit un `T` dans `bytes`, s'il y a quelque chose de lisible.
pub fn after<T: DeserializeOwned, E: DeserializeOwned>(bytes: &[u8]) -> Option<E> {
    let (_, rest): (T, &[u8]) = postcard::take_from_bytes(bytes).ok()?;
    read(rest)
}

pub fn read<E: DeserializeOwned>(rest: &[u8]) -> Option<E> {
    if rest.is_empty() {
        return None;
    }
    postcard::take_from_bytes(rest).ok().map(|(e, _)| e)
}

impl CardExtra {
    /// Ce qu'on affiche : ce qui est hors bornes n'existe pas.
    pub fn checked(mut self) -> Self {
        self.name = self.name.filter(NameLook::valid);
        self
    }
}

pub fn hex_colour(c: &Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn parse_colour(s: &str) -> Option<Rgb> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{Card, Profile, Style};

    /// Une carte écrite par la 1.0.4 (mêmes structures, rien à la suite).
    fn old_card() -> Card {
        Card { revision: 7, profile: Profile { username: "lea".into(), display_name: "Léa".into(), bio: "salut".into(), pronouns: String::new(), banner_color: Some("#112233".into()), avatar: Some([9; 32]), banner: None, style: Style::default() }, bundle: vec![1, 2, 3], relays: vec!["r".into()], direct: vec![] }
    }

    /// Octets produits par la 1.0.4 pour cette carte : figés ici, ils ne doivent plus jamais changer.
    const OLD_CARD: &str = "07036c6561044cc3a9610573616c7574000107233131323233330109090909090909090909090909090909090909090909090909090909090909090000000000000301020301017200";

    #[test]
    fn a_card_of_1_0_4_still_reads_and_carries_nothing() {
        let bytes = hex(OLD_CARD);
        assert_eq!(crate::encode(&old_card()).unwrap(), bytes);
        assert_eq!(crate::decode::<Card>(&bytes).unwrap(), old_card());
        assert_eq!(after::<Card, CardExtra>(&bytes), None);
    }

    #[test]
    fn a_1_0_4_reads_a_new_card_as_before() {
        let extra = CardExtra { name: Some(NameLook { font: 3, effect: 1, colors: vec![[255, 0, 0], [0, 0, 255]] }), theme: Some([[1, 2, 3], [4, 5, 6]]) };
        let new = [hex(OLD_CARD), tail(&extra)].concat();
        // La 1.0.4 décode exactement ainsi.
        assert_eq!(crate::decode::<Card>(&new).unwrap(), old_card());
        assert_eq!(after::<Card, CardExtra>(&new), Some(extra.clone()));
        // Une version plus récente encore : d'autres champs à la suite n'empêchent rien.
        let later = [new, vec![1, 2, 3]].concat();
        assert_eq!(after::<Card, CardExtra>(&later), Some(extra));
    }

    #[test]
    fn hostile_extras_are_dropped() {
        for bad in [NameLook { font: NAME_FONTS, effect: 0, colors: vec![[0; 3]] }, NameLook { font: 0, effect: 7, colors: vec![] }, NameLook { font: 0, effect: 0, colors: vec![[0; 3]; 40] }, NameLook { font: 0, effect: 6, colors: vec![[0; 3]; 4] }] {
            assert_eq!(CardExtra { name: Some(bad), theme: None }.checked().name, None);
        }
        assert_eq!(read::<CardExtra>(&[9, 9, 9, 9]), None);
        assert_eq!(parse_colour("#12zz00"), None);
        assert_eq!(parse_colour("url(x)"), None);
        assert_eq!(parse_colour(&hex_colour(&[1, 200, 255])), Some([1, 200, 255]));
    }

    #[test]
    fn a_post_tail_is_bounded_and_keeps_its_field_order() {
        let card = format!("m{}", "a1".repeat(16));
        let e = PostExtra { capsule: Some(Capsule { opens_at: 5 }), opens: Some(card), sticker: Some(Sticker { name: "chat".into() }), tags: vec![1, 2] };
        assert_eq!(e.clone().valid(), e);
        // capsule, opens, sticker, tags : dans cet ordre sur le fil.
        assert_eq!(tail(&PostExtra { capsule: Some(Capsule { opens_at: 1 }), tags: vec![7], ..Default::default() }), [1, 2, 0, 0, 1, 7]);
        let bad = PostExtra { capsule: Some(Capsule { opens_at: -1 }), opens: Some("m../x".into()), sticker: Some(Sticker { name: "a\u{202e}b".into() }), tags: vec![0; 40] }.valid();
        assert_eq!((bad.capsule, bad.opens, bad.sticker, bad.tags.len()), (None, None, None, MAX_TAGS));
        for name in [String::new(), "   ".into(), "x".repeat(33)] {
            assert_eq!(PostExtra { sticker: Some(Sticker { name }), ..Default::default() }.valid().sticker, None);
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }
}
