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
    /// Depuis la 1.3.0, à la suite des champs ci-dessus (voir `read_post`).
    #[serde(skip)]
    pub hook: Option<HookMark>,
    /// Encarts, boutons, menus : du JSON que le cœur vérifie (`declined_core::rich`). Le texte ordinaire du message
    /// reste ce que voient les versions plus anciennes.
    #[serde(skip)]
    pub rich: Option<String>,
    /// N'avertit personne.
    #[serde(skip)]
    pub silent: bool,
    /// Sur une réaction retirée : la personne qui l'avait mise, quand ce n'est pas l'auteur de l'opération.
    #[serde(skip)]
    pub of: Option<String>,
    /// Sur un vote vide : clôt le sondage, à la date de l'opération.
    #[serde(skip)]
    pub close: bool,
    /// Sur un fil archivé : il disparaît, avec ses messages.
    #[serde(skip)]
    pub gone: bool,
    /// Sur une modification : les fichiers du message sont remplacés par ceux-ci (fiches encodées).
    #[serde(skip)]
    pub files: Option<Vec<Vec<u8>>>,
}

/// Ce que la 1.3.0 ajoute à la suite d'un `PostExtra`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
struct PostMore {
    hook: Option<HookMark>,
    rich: Option<String>,
    silent: bool,
    of: Option<String>,
    close: bool,
    gone: bool,
    files: Option<Vec<Vec<u8>>>,
}

/// Contenu riche d'un message, au plus.
pub const MAX_RICH: usize = 32 << 10;

/// Ce message vient d'un webhook. Le compte qui le porte le signe ; le nom ne vaut que pour l'affichage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookMark {
    pub id: String,
    /// Nom propre à ce message ; `None` : celui du webhook.
    pub name: Option<String>,
    /// Photo, seulement dans un MP ou un groupe : là, aucune liste de webhooks ne la connaît.
    pub avatar: Option<[u8; 32]>,
}

/// À la suite d'un `UpdateServer` qui ne change rien d'autre : les webhooks du serveur. Le secret du lien
/// n'y est jamais, il reste chez la personne qui porte le webhook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HookOp {
    /// `carrier` : le bot qui le porte à la place de l'auteur (une passerelle, allumée tout le temps).
    Create { channel: String, name: String, avatar: Option<[u8; 32]>, everyone: bool, carrier: Option<String> },
    Update { id: String, channel: String, name: String, avatar: Option<[u8; 32]>, everyone: bool },
    Remove { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ServerExtra {
    pub hook: Option<HookOp>,
    pub bot: Option<BotOp>,
}

/// Rendez-vous d'un serveur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub name: String,
    pub text: String,
    /// Salon du serveur ; `None` : ailleurs, dit par `place`.
    pub channel: Option<String>,
    pub place: String,
    /// Dates en ms.
    pub start: i64,
    pub end: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventOp {
    Create(Event),
    Update { id: String, event: Event },
    Remove { id: String },
}

/// Bots du serveur. Un membre déclaré bot ne reçoit que ce qui lui est adressé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BotOp {
    /// `read` : salons qu'il lit en entier, choisis par un administrateur et montrés à tous. `voice` : il sait qui est en
    /// vocal et peut y jouer du son ; il n'en reçoit jamais la clé, donc n'entend rien.
    ///
    /// `own` : il lit aussi les salons qu'il crée. `all` : il lit tout ce qu'il voit, même les salons à venir.
    Put { user: String, read: Vec<String>, voice: bool, rules: Vec<BotRule>, own: bool, all: bool },
}

/// Qui peut se servir d'une commande, et où. `command` vide : toutes celles du bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRule {
    pub command: String,
    pub off: bool,
    /// Il faut avoir l'un de ces rôles. Vide : tout le monde.
    pub roles: Vec<String>,
    /// Seulement dans ces salons. Vide : partout.
    pub channels: Vec<String>,
}

/// À la suite d'un `ServerProfile` : le reste de ma ligne dans ce serveur.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MemberMore {
    /// Commandes d'un bot, en JSON (`declined_core::rich::Command`).
    pub commands: Option<String>,
    /// Rendez-vous où je compte venir.
    pub going: Vec<String>,
    /// Porté par ma ligne, que chaque version accepte de tout membre : le droit est vérifié à part.
    pub event: Option<EventOp>,
}

/// Entre une personne et un bot, directement : jamais dans le salon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BotMsg {
    /// Commande, bouton, menu, formulaire ou suggestion demandée. `data` : JSON ; `files` : fiches des fichiers joints.
    Act { id: [u8; 16], scope: crate::wire::Scope, data: String, files: Vec<Vec<u8>> },
    /// Réponse à la personne seule. `data` : JSON.
    Answer { id: [u8; 16], data: String, files: Vec<Vec<u8>> },
    /// En vocal avec un bot : la clé de mes ordres « je regarde » et « image clé ». Elle ne chiffre ni ma voix ni mes
    /// images, qui ne lui sont d'ailleurs jamais envoyées.
    Watch { scope: crate::wire::Scope, key: Vec<u8> },
}

/// Taille d'un `data` ci-dessus.
pub const MAX_BOT_DATA: usize = 64 << 10;

/// Longueur du nom d'un webhook (celle de Discord).
pub const HOOK_NAME: usize = 80;

pub fn hook_name_ok(n: &str) -> bool {
    (1..=HOOK_NAME).contains(&n.chars().count()) && !n.trim().is_empty() && clean(n)
}

/// Suite d'un message, avec ce qu'ont ajouté les versions récentes.
pub fn post_tail(e: &PostExtra) -> Vec<u8> {
    let mut out = tail(e);
    let more = PostMore { hook: e.hook.clone(), rich: e.rich.clone(), silent: e.silent, of: e.of.clone(), close: e.close, gone: e.gone, files: e.files.clone() };
    if more != PostMore::default() {
        out.extend(tail(&more));
    }
    out
}

/// L'inverse, à partir des octets d'un message `T`. Écrit par une version plus ancienne : pas de webhook.
pub fn read_post<T: DeserializeOwned>(bytes: &[u8]) -> Option<PostExtra> {
    let (_, rest): (T, &[u8]) = postcard::take_from_bytes(bytes).ok()?;
    let (e, more): (PostExtra, &[u8]) = postcard::take_from_bytes(rest).ok()?;
    let m: PostMore = read(more).unwrap_or_default();
    Some(PostExtra { hook: m.hook, rich: m.rich, silent: m.silent, of: m.of, close: m.close, gone: m.gone, files: m.files, ..e })
}

impl PostExtra {
    /// Ce qu'on garde : un champ hors bornes n'existe pas.
    pub fn valid(mut self) -> Self {
        self.capsule = self.capsule.filter(|c| c.opens_at > 0);
        self.opens = self.opens.filter(|m| message_id(m));
        self.sticker = self.sticker.filter(|s| (1..=32).contains(&s.name.chars().count()) && !s.name.trim().is_empty() && clean(&s.name));
        self.tags.truncate(MAX_TAGS);
        self.rich = self.rich.filter(|r| r.len() <= MAX_RICH);
        self.hook = self.hook.filter(|h| object_id(&h.id, 'w')).map(|h| HookMark { name: h.name.filter(|n| hook_name_ok(n)), ..h });
        self
    }
}

/// Identifiant d'un message : `m` puis 32 chiffres hexadécimaux.
fn message_id(id: &str) -> bool {
    object_id(id, 'm')
}

fn object_id(id: &str, kind: char) -> bool {
    id.len() == 33 && id.starts_with(kind) && id.bytes().skip(1).all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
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
        let e = PostExtra { capsule: Some(Capsule { opens_at: 5 }), opens: Some(card), sticker: Some(Sticker { name: "chat".into() }), tags: vec![1, 2], hook: None, rich: None, silent: false, of: None, close: false, gone: false, files: None };
        assert_eq!(e.clone().valid(), e);
        // capsule, opens, sticker, tags : dans cet ordre sur le fil.
        assert_eq!(tail(&PostExtra { capsule: Some(Capsule { opens_at: 1 }), tags: vec![7], ..Default::default() }), [1, 2, 0, 0, 1, 7]);
        let bad = PostExtra { capsule: Some(Capsule { opens_at: -1 }), opens: Some("m../x".into()), sticker: Some(Sticker { name: "a\u{202e}b".into() }), tags: vec![0; 40], hook: None, rich: None, silent: false, of: None, close: false, gone: false, files: None }.valid();
        assert_eq!((bad.capsule, bad.opens, bad.sticker, bad.tags.len()), (None, None, None, MAX_TAGS));
        for name in [String::new(), "   ".into(), "x".repeat(33)] {
            assert_eq!(PostExtra { sticker: Some(Sticker { name }), ..Default::default() }.valid().sticker, None);
        }
    }

    #[test]
    fn a_webhook_mark_follows_everything_older_versions_know() {
        let id = format!("w{}", "0f".repeat(16));
        let e = PostExtra { tags: vec![1], hook: Some(HookMark { id: id.clone(), name: Some("Rewind".into()), avatar: Some([4; 32]) }), rich: Some("{}".into()), ..Default::default() };
        let bytes = [tail(&7u8), post_tail(&e)].concat();
        assert_eq!(read_post::<u8>(&bytes), Some(e.clone()));
        // Une 1.2.0 lit les mêmes champs qu'avant et ignore la suite.
        assert_eq!(after::<u8, PostExtra>(&bytes), Some(PostExtra { hook: None, rich: None, ..e.clone() }));
        // Écrit par une 1.2.0 : pas de webhook, le reste intact.
        assert_eq!(read_post::<u8>(&[tail(&7u8), tail(&e)].concat()), Some(PostExtra { hook: None, rich: None, ..e.clone() }));
        // Sans webhook, pas un octet de plus qu'avant.
        assert_eq!(post_tail(&PostExtra::default()), tail(&PostExtra::default()));
        for (id, name) in [("w../../etc", "x"), (&format!("m{}", "0f".repeat(16)), "x")] {
            assert_eq!(PostExtra { hook: Some(HookMark { id: id.into(), name: Some(name.into()), avatar: None }), ..Default::default() }.valid().hook, None);
        }
        for name in ["", "  ", "a\u{202e}b", &"x".repeat(81)] {
            assert_eq!(PostExtra { hook: Some(HookMark { id: id.clone(), name: Some(name.into()), avatar: None }), ..Default::default() }.valid().hook.unwrap().name, None);
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }
}
