//! Contenu riche des bots et des webhooks : encarts, boutons, menus, formulaires, commandes.
//!
//! Tout arrive en JSON d'un programme qu'on ne connaît pas. Rien n'est affiché ni transmis sans être passé par ici :
//! types connus, tailles bornées, textes sans caractère trompeur, liens web seulement, images jointes au message
//! seulement (une image désignée par une adresse montrerait l'IP de chaque lecteur).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ids;
use crate::model::Permission;

type R<T> = Result<T, String>;

pub const MAX_EMBEDS: usize = 10;
/// Composants d'un message, imbriqués compris.
pub const MAX_PARTS: usize = 40;
const MAX_DEPTH: usize = 4;
pub const MAX_COMMANDS: usize = 130;
/// Toutes les commandes d'un bot ensemble (JSON).
pub const MAX_COMMANDS_SIZE: usize = 48 << 10;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rich {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub embeds: Vec<Embed>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<Part>,
    /// Commande à laquelle ce message répond, telle que le bot l'annonce.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<ReplyTo>,
    /// Le texte du message n'est qu'un secours pour les versions qui ne savent pas dessiner le reste.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyTo {
    pub user: String,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Embed {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<EmbedAuthor>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<EmbedField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
    /// `attachment://nom`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    /// Millisecondes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmbedAuthor {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmbedField {
    pub name: String,
    pub value: String,
    #[serde(default)]
    pub inline: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub emoji: Option<String>,
    #[serde(default)]
    pub default: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Media {
    /// `attachment://nom`
    pub media: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub description: Option<String>,
    #[serde(default)]
    pub spoiler: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub emoji: Option<String>,
    #[serde(default)]
    pub danger: bool,
}

/// Menu déroulant : options données, ou personnes, rôles et salons du serveur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Select {
    pub id: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub options: Vec<Choice>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub placeholder: Option<String>,
    #[serde(default = "one")]
    pub min: u8,
    #[serde(default = "one")]
    pub max: u8,
    /// Déjà choisis (identifiants).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub disabled: bool,
}

fn one() -> u8 {
    1
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Part {
    // --- messages
    Row { components: Vec<Part> },
    Button {
        #[serde(default = "secondary")]
        style: String,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        label: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        emoji: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        url: Option<String>,
        #[serde(default)]
        disabled: bool,
    },
    /// Bouton « … » qui ouvre une petite liste d'actions.
    Menu { items: Vec<MenuItem> },
    Text { content: String },
    Section { texts: Vec<String>, accessory: Box<Part> },
    Thumbnail(Media),
    Gallery { items: Vec<Media> },
    File(Media),
    Separator {
        #[serde(default = "yes")]
        line: bool,
        #[serde(default)]
        large: bool,
    },
    Container {
        #[serde(skip_serializing_if = "Option::is_none", default)]
        color: Option<String>,
        #[serde(default)]
        spoiler: bool,
        components: Vec<Part>,
    },
    Collapsible {
        label: String,
        #[serde(default)]
        open: bool,
        components: Vec<Part>,
    },
    // --- messages et formulaires
    Select(Select),
    UserSelect(Select),
    RoleSelect(Select),
    MentionableSelect(Select),
    ChannelSelect(Select),
    // --- formulaires
    Label {
        label: String,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        description: Option<String>,
        component: Box<Part>,
    },
    Input {
        id: String,
        #[serde(default)]
        multiline: bool,
        #[serde(default)]
        min: u32,
        #[serde(default = "long")]
        max: u32,
        #[serde(default = "yes")]
        required: bool,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        value: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        placeholder: Option<String>,
    },
    Radio {
        id: String,
        options: Vec<Choice>,
        #[serde(default = "yes")]
        required: bool,
    },
    Checkboxes {
        id: String,
        options: Vec<Choice>,
        #[serde(default)]
        min: u8,
        #[serde(default = "ten")]
        max: u8,
    },
    Checkbox {
        id: String,
        #[serde(default)]
        checked: bool,
    },
    Upload {
        id: String,
        #[serde(default = "one")]
        max: u8,
        #[serde(default = "yes")]
        required: bool,
    },
    Color {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        value: Option<String>,
    },
}

fn secondary() -> String {
    "secondary".into()
}
fn long() -> u32 {
    4000
}
fn ten() -> u8 {
    10
}

// ---------------------------------------------------------------- contrôles communs

fn text(s: &str, what: &str, max: usize) -> R<()> {
    let n = s.chars().count();
    if s.trim().is_empty() || n > max {
        return Err(format!("{what} : de 1 à {max} caractères."));
    }
    if !ids::clean_text(&s.replace(['\n', '\t'], " ")) {
        return Err(format!("{what} : caractère invisible ou trompeur."));
    }
    Ok(())
}

fn maybe(s: &Option<String>, what: &str, max: usize) -> R<()> {
    s.as_ref().map_or(Ok(()), |s| text(s, what, max))
}

pub fn web_link(u: &str) -> bool {
    u.len() <= 512 && (u.starts_with("https://") || u.starts_with("http://")) && ids::clean_text(u) && !u.contains([' ', '"', '<', '>', '\\'])
}

fn link(u: &Option<String>) -> R<()> {
    if u.as_ref().is_none_or(|u| web_link(u)) { Ok(()) } else { Err("Un lien commence par https:// ou http:// et fait 512 caractères au plus.".into()) }
}

fn colour(c: &Option<String>) -> R<()> {
    if c.as_ref().is_none_or(|c| declined_proto::extra::parse_colour(c).is_some()) { Ok(()) } else { Err("Une couleur s'écrit #rrggbb.".into()) }
}

fn media(m: &str) -> R<()> {
    match m.strip_prefix("attachment://") {
        Some(n) if !n.is_empty() && n.chars().count() <= 200 && ids::clean_text(n) => Ok(()),
        _ => Err("Une image se joint au message et s'écrit attachment://nom : l'appli ne va jamais la chercher sur Internet.".into()),
    }
}

fn emoji(e: &Option<String>) -> R<()> {
    if e.as_ref().is_none_or(|e| !e.is_empty() && e.len() <= 80 && ids::clean_text(&e.replace(['\u{fe0f}'], ""))) { Ok(()) } else { Err("Emoji invalide.".into()) }
}

struct Check {
    parts: usize,
    ids: HashSet<String>,
    /// Formulaire ou message.
    form: bool,
}

impl Check {
    fn id(&mut self, id: &str) -> R<()> {
        if id.is_empty() || id.chars().count() > 100 || id.chars().any(char::is_control) {
            return Err("Un identifiant fait de 1 à 100 caractères.".into());
        }
        if self.ids.insert(id.into()) { Ok(()) } else { Err(format!("L'identifiant « {id} » sert deux fois.")) }
    }

    fn choices(&self, o: &[Choice], max: usize) -> R<()> {
        if o.is_empty() || o.len() > max {
            return Err(format!("De 1 à {max} options."));
        }
        let mut seen = HashSet::new();
        for c in o {
            text(&c.label, "Option", 100)?;
            text(&c.value, "Valeur d'une option", 100)?;
            maybe(&c.description, "Description d'une option", 100)?;
            emoji(&c.emoji)?;
            if !seen.insert(&c.value) {
                return Err(format!("La valeur « {} » sert deux fois.", c.value));
            }
        }
        Ok(())
    }

    fn select(&mut self, s: &Select, own: bool) -> R<()> {
        self.id(&s.id)?;
        maybe(&s.placeholder, "Texte d'attente", 150)?;
        if own {
            self.choices(&s.options, 25)?;
        } else if !s.options.is_empty() || s.values.len() > 25 || !s.values.iter().all(|v| v.len() <= 80) {
            return Err("Ce menu se remplit tout seul : pas d'options.".into());
        }
        if s.max == 0 || s.max > 25 || s.min > s.max {
            return Err("Un menu demande de 0 à 25 choix, et min ne dépasse pas max.".into());
        }
        Ok(())
    }

    fn list(&mut self, l: &[Part], depth: usize) -> R<()> {
        l.iter().try_for_each(|p| self.part(p, depth))
    }

    fn part(&mut self, p: &Part, depth: usize) -> R<()> {
        self.parts += 1;
        if self.parts > MAX_PARTS || depth > MAX_DEPTH {
            return Err(format!("{MAX_PARTS} composants au plus, sur {MAX_DEPTH} niveaux."));
        }
        let only_message = matches!(p, Part::Row { .. } | Part::Button { .. } | Part::Menu { .. } | Part::Section { .. } | Part::Thumbnail(_) | Part::Gallery { .. } | Part::File(_) | Part::Separator { .. } | Part::Container { .. } | Part::Collapsible { .. });
        let only_form = matches!(p, Part::Label { .. } | Part::Input { .. } | Part::Radio { .. } | Part::Checkboxes { .. } | Part::Checkbox { .. } | Part::Upload { .. } | Part::Color { .. });
        if self.form && only_message || !self.form && only_form {
            return Err(if self.form { "Ce composant ne va pas dans un formulaire." } else { "Ce composant ne va que dans un formulaire." }.into());
        }
        match p {
            Part::Row { components } => {
                let buttons = components.iter().all(|c| matches!(c, Part::Button { .. } | Part::Menu { .. }));
                let select = components.len() == 1 && is_select(&components[0]);
                if components.is_empty() || components.len() > 5 || !(buttons || select) {
                    return Err("Une rangée contient de 1 à 5 boutons, ou un seul menu.".into());
                }
                self.list(components, depth + 1)
            }
            Part::Button { style, label, emoji: e, id, url, .. } => {
                maybe(label, "Texte d'un bouton", 80)?;
                emoji(e)?;
                if label.is_none() && e.is_none() {
                    return Err("Un bouton a un texte ou un emoji.".into());
                }
                match (style.as_str(), id, url) {
                    ("link", None, Some(_)) => link(url),
                    ("primary" | "secondary" | "success" | "danger", Some(id), None) => self.id(id),
                    _ => Err("Un bouton a un style (primary, secondary, success, danger) et un id, ou le style link et une url.".into()),
                }
            }
            Part::Menu { items } => {
                if items.is_empty() || items.len() > 10 {
                    return Err("Un menu d'actions a de 1 à 10 entrées.".into());
                }
                items.iter().try_for_each(|i| {
                    text(&i.label, "Entrée d'un menu", 80)?;
                    emoji(&i.emoji)?;
                    self.id(&i.id)
                })
            }
            Part::Text { content } => text(content, "Texte", 4000),
            Part::Section { texts, accessory } => {
                if texts.is_empty() || texts.len() > 3 || !matches!(**accessory, Part::Button { .. } | Part::Thumbnail(_)) {
                    return Err("Une section a de 1 à 3 textes, et un bouton ou une vignette à côté.".into());
                }
                texts.iter().try_for_each(|t| text(t, "Texte", 4000))?;
                self.part(accessory, depth + 1)
            }
            Part::Thumbnail(m) | Part::File(m) => {
                maybe(&m.description, "Description", 1024)?;
                media(&m.media)
            }
            Part::Gallery { items } => {
                if items.is_empty() || items.len() > 10 {
                    return Err("Une galerie a de 1 à 10 images.".into());
                }
                items.iter().try_for_each(|m| {
                    maybe(&m.description, "Description", 1024)?;
                    media(&m.media)
                })
            }
            Part::Separator { .. } => Ok(()),
            Part::Container { color, components, .. } => {
                colour(color)?;
                if components.is_empty() || components.iter().any(|c| matches!(c, Part::Container { .. } | Part::Button { .. } | Part::Menu { .. } | Part::Thumbnail(_)) || is_select(c)) {
                    return Err("Un cadre contient des textes, rangées, sections, galeries, fichiers et séparateurs.".into());
                }
                self.list(components, depth + 1)
            }
            Part::Collapsible { label, components, .. } => {
                text(label, "Titre d'un repli", 100)?;
                if components.is_empty() || components.iter().any(|c| matches!(c, Part::Collapsible { .. } | Part::Button { .. } | Part::Menu { .. } | Part::Thumbnail(_)) || is_select(c)) {
                    return Err("Un repli contient des textes, rangées, sections, galeries, fichiers et séparateurs.".into());
                }
                self.list(components, depth + 1)
            }
            Part::Select(s) => self.select(s, true),
            Part::UserSelect(s) | Part::RoleSelect(s) | Part::MentionableSelect(s) | Part::ChannelSelect(s) => self.select(s, false),
            Part::Label { label, description, component } => {
                text(label, "Libellé", 45)?;
                maybe(description, "Description", 100)?;
                if matches!(**component, Part::Label { .. } | Part::Text { .. }) {
                    return Err("Un libellé accompagne un champ.".into());
                }
                self.part(component, depth + 1)
            }
            Part::Input { id, min, max, value, placeholder, .. } => {
                self.id(id)?;
                maybe(placeholder, "Texte d'attente", 100)?;
                if *max == 0 || *max > 4000 || min > max || value.as_ref().is_some_and(|v| v.chars().count() > 4000) {
                    return Err("Un champ accepte de 1 à 4000 caractères.".into());
                }
                Ok(())
            }
            Part::Radio { id, options, .. } => {
                self.id(id)?;
                self.choices(options, 10)
            }
            Part::Checkboxes { id, options, min, max } => {
                self.id(id)?;
                self.choices(options, 10)?;
                if min > max || *max == 0 { Err("Cases à cocher : min ne dépasse pas max.".into()) } else { Ok(()) }
            }
            Part::Checkbox { id, .. } => self.id(id),
            Part::Upload { id, max, .. } => {
                self.id(id)?;
                if (1..=10).contains(max) { Ok(()) } else { Err("De 1 à 10 fichiers.".into()) }
            }
            Part::Color { id, value } => {
                self.id(id)?;
                colour(value)
            }
        }
    }
}

fn is_select(p: &Part) -> bool {
    matches!(p, Part::Select(_) | Part::UserSelect(_) | Part::RoleSelect(_) | Part::MentionableSelect(_) | Part::ChannelSelect(_))
}

impl Embed {
    fn check(&self) -> R<usize> {
        maybe(&self.title, "Titre", 256)?;
        maybe(&self.description, "Description", 4096)?;
        maybe(&self.footer, "Bas d'encart", 2048)?;
        link(&self.url)?;
        colour(&self.color)?;
        if let Some(a) = &self.author {
            text(&a.name, "Auteur", 256)?;
            link(&a.url)?;
        }
        if self.fields.len() > 25 {
            return Err("25 champs au plus par encart.".into());
        }
        for f in &self.fields {
            text(&f.name, "Nom d'un champ", 256)?;
            text(&f.value, "Valeur d'un champ", 1024)?;
        }
        self.image.iter().chain(&self.thumbnail).try_for_each(|m| media(m))?;
        let n = |s: &Option<String>| s.as_ref().map_or(0, |s| s.chars().count());
        let size = n(&self.title) + n(&self.description) + n(&self.footer) + self.author.as_ref().map_or(0, |a| a.name.chars().count()) + self.fields.iter().map(|f| f.name.chars().count() + f.value.chars().count()).sum::<usize>();
        if size == 0 && self.image.is_none() && self.thumbnail.is_none() { Err("Un encart ne peut pas être vide.".into()) } else { Ok(size) }
    }
}

impl Rich {
    pub fn is_empty(&self) -> bool {
        self.embeds.is_empty() && self.components.is_empty()
    }

    pub fn check(&self) -> R<()> {
        if self.embeds.len() > MAX_EMBEDS {
            return Err(format!("{MAX_EMBEDS} encarts au plus."));
        }
        let size: usize = self.embeds.iter().map(Embed::check).sum::<R<usize>>()?;
        if size > 6000 {
            return Err("6000 caractères au plus pour tous les encarts.".into());
        }
        if self.components.iter().any(|c| matches!(c, Part::Button { .. } | Part::Menu { .. } | Part::Thumbnail(_)) || is_select(c)) {
            return Err("Un bouton ou un menu se place dans une rangée (row).".into());
        }
        if let Some(r) = &self.reply {
            text(&r.command, "Commande", 100)?;
            if !ids::valid_uid(&r.user) {
                return Err("personne inconnue".into());
            }
        }
        Check { parts: 0, ids: HashSet::new(), form: false }.list(&self.components, 1)
    }

    /// Reçu d'ailleurs : ce qui n'est pas valable n'existe pas.
    pub fn read(json: &str) -> Option<Rich> {
        let r: Rich = serde_json::from_str(json).ok()?;
        (!r.is_empty() || r.reply.is_some()).then_some(())?;
        r.check().ok().map(|_| r)
    }

    pub fn write(&self) -> R<Option<String>> {
        if self.is_empty() && self.reply.is_none() {
            return Ok(None);
        }
        self.check()?;
        let s = serde_json::to_string(self).map_err(|e| e.to_string())?;
        if s.len() > declined_proto::extra::MAX_RICH { Err("Ce message est trop lourd : moins de texte ou de composants.".into()) } else { Ok(Some(s)) }
    }

    /// Ce que lisent les versions plus anciennes et les notifications, quand le message n'a pas de texte.
    pub fn plain(&self) -> String {
        fn walk(p: &Part, out: &mut Vec<String>) {
            match p {
                Part::Text { content } => out.push(content.clone()),
                Part::Section { texts, .. } => out.extend(texts.iter().cloned()),
                Part::Container { components, .. } => components.iter().for_each(|c| walk(c, out)),
                Part::Collapsible { label, components, .. } => {
                    out.push(label.clone());
                    components.iter().for_each(|c| walk(c, out));
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for e in &self.embeds {
            out.extend(e.title.iter().map(|t| format!("**{t}**")));
            out.extend(e.description.clone());
            out.extend(e.fields.iter().map(|f| format!("**{}** {}", f.name, f.value)));
        }
        self.components.iter().for_each(|c| walk(c, &mut out));
        out.join("\n").chars().take(crate::channel_log::MAX_CONTENT).collect()
    }

    /// Un composant actif de ce message porte-t-il cet identifiant ? Sinon, personne n'a pu cliquer dessus.
    pub fn component(&self, id: &str) -> Option<&Part> {
        fn find<'a>(l: &'a [Part], id: &str) -> Option<&'a Part> {
            l.iter().find_map(|p| match p {
                Part::Button { id: Some(i), disabled: false, .. } if i == id => Some(p),
                Part::Menu { items } if items.iter().any(|i| i.id == id) => Some(p),
                Part::Select(s) | Part::UserSelect(s) | Part::RoleSelect(s) | Part::MentionableSelect(s) | Part::ChannelSelect(s) if s.id == id && !s.disabled => Some(p),
                Part::Section { accessory, .. } => find(std::slice::from_ref(accessory), id),
                Part::Row { components } | Part::Container { components, .. } | Part::Collapsible { components, .. } => find(components, id),
                _ => None,
            })
        }
        find(&self.components, id)
    }
}

/// Valeurs choisies dans un menu : ce que le bot recevra, ou un refus.
pub fn check_values(p: &Part, values: &[String]) -> R<()> {
    let bad = || Err("Choix impossible.".to_string());
    match p {
        Part::Button { .. } | Part::Menu { .. } => if values.is_empty() { Ok(()) } else { bad() },
        Part::Select(s) | Part::UserSelect(s) | Part::RoleSelect(s) | Part::MentionableSelect(s) | Part::ChannelSelect(s) => {
            let n = values.len();
            let unique = values.iter().collect::<HashSet<_>>().len() == n;
            let known = !matches!(p, Part::Select(_)) || values.iter().all(|v| s.options.iter().any(|o| o.value == *v));
            if unique && known && n >= s.min as usize && n <= s.max as usize && values.iter().all(|v| v.len() <= 100) { Ok(()) } else { bad() }
        }
        _ => bad(),
    }
}

// ---------------------------------------------------------------- formulaires

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub id: String,
    pub title: String,
    pub components: Vec<Part>,
}

impl Form {
    pub fn check(&self) -> R<()> {
        text(&self.title, "Titre du formulaire", 45)?;
        if self.components.is_empty() || self.components.len() > 5 || !self.components.iter().all(|c| matches!(c, Part::Label { .. } | Part::Text { .. })) {
            return Err("Un formulaire a de 1 à 5 lignes : des champs avec leur libellé (label), ou du texte.".into());
        }
        let mut c = Check { parts: 0, ids: HashSet::new(), form: true };
        c.id(&self.id)?;
        c.list(&self.components, 1)
    }

    /// Réponses d'une personne, contrôlées champ par champ. `files` : identifiants des fichiers joints.
    pub fn answers(&self, given: &Map<String, Value>, files: &HashSet<String>) -> R<Map<String, Value>> {
        let mut out = Map::new();
        for c in &self.components {
            let Part::Label { label, component, .. } = c else { continue };
            let no = |why: &str| Err(format!("{label} : {why}"));
            let list = |v: Option<&Value>| v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
            let (id, v) = match &**component {
                Part::Input { id, min, max, required, .. } => {
                    let s = given.get(id).and_then(Value::as_str).unwrap_or("").to_string();
                    let n = s.chars().count();
                    if s.trim().is_empty() && !required {
                        (id, Value::from(""))
                    } else if s.trim().is_empty() || n < *min as usize || n > *max as usize {
                        return no(&format!("de {} à {max} caractères.", (*min).max(1)));
                    } else {
                        (id, Value::from(s))
                    }
                }
                Part::Radio { id, options, required } => match given.get(id).and_then(Value::as_str) {
                    Some(v) if options.iter().any(|o| o.value == v) => (id, Value::from(v)),
                    None if !required => (id, Value::Null),
                    _ => return no("choisis une réponse."),
                },
                Part::Checkboxes { id, options, min, max } => {
                    let v = list(given.get(id));
                    if v.len() < *min as usize || v.len() > *max as usize || !v.iter().all(|x| options.iter().any(|o| o.value == *x)) {
                        return no("choix impossible.");
                    }
                    (id, Value::from(v))
                }
                Part::Checkbox { id, .. } => (id, Value::from(given.get(id).and_then(Value::as_bool).unwrap_or(false))),
                Part::Upload { id, max, required } => {
                    let v = list(given.get(id));
                    if v.len() > *max as usize || *required && v.is_empty() || !v.iter().all(|f| files.contains(f)) {
                        return no("joins le fichier demandé.");
                    }
                    (id, Value::from(v))
                }
                Part::Color { id, .. } => match given.get(id).and_then(Value::as_str) {
                    Some(c) if declined_proto::extra::parse_colour(c).is_some() => (id, Value::from(c)),
                    _ => return no("couleur invalide."),
                },
                p if is_select(p) => {
                    let (Part::Select(s) | Part::UserSelect(s) | Part::RoleSelect(s) | Part::MentionableSelect(s) | Part::ChannelSelect(s)) = p else { continue };
                    let v = list(given.get(&s.id));
                    if check_values(p, &v).is_err() {
                        return no("choix impossible.");
                    }
                    (&s.id, Value::from(v))
                }
                _ => continue,
            };
            out.insert(id.clone(), v);
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- commandes

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    /// `slash` (écrite avec /), `user` (clic droit sur une personne) ou `message` (clic droit sur un message).
    #[serde(default = "slash")]
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub options: Vec<Opt>,
    /// Droits qu'il faut avoir TOUS pour s'en servir.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub permissions: Vec<Permission>,
    /// Utilisable aussi en message privé avec le bot.
    #[serde(default = "yes")]
    pub dm: bool,
    /// Secondes entre deux usages par une même personne.
    #[serde(default)]
    pub cooldown: u32,
}

fn slash() -> String {
    "slash".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opt {
    #[serde(rename = "type")]
    pub kind: OptKind,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub required: bool,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub choices: Vec<OptChoice>,
    #[serde(default)]
    pub autocomplete: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub min_length: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub max_length: Option<u32>,
    /// Pour `channel` : `text`, `voice`, `forum`, `category`. Vide : tous.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub channel_kinds: Vec<String>,
    /// Pour `attachment` : `image`, `video`, `audio`, ou une extension comme `.pdf`. Vide : tous.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub file_types: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub options: Vec<Opt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OptKind {
    Subcommand,
    Group,
    String,
    Integer,
    Number,
    Boolean,
    User,
    Channel,
    Role,
    Mentionable,
    Attachment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OptChoice {
    pub name: String,
    pub value: Value,
}

fn command_name(n: &str) -> R<()> {
    let ok = (1..=32).contains(&n.chars().count()) && n.chars().all(|c| c.is_alphanumeric() && !c.is_uppercase() || matches!(c, '-' | '_')) && ids::clean_text(n);
    if ok { Ok(()) } else { Err(format!("« {n} » : un nom de commande ou d'option fait de 1 à 32 lettres minuscules, chiffres, - ou _.")) }
}

fn fits(o: &Opt, v: &Value) -> bool {
    let within = |x: f64| x.is_finite() && o.min.is_none_or(|m| x >= m) && o.max.is_none_or(|m| x <= m);
    match o.kind {
        OptKind::String => v.as_str().is_some_and(|s| {
            let n = s.chars().count();
            n <= o.max_length.unwrap_or(6000).min(6000) as usize && n >= o.min_length.unwrap_or(0) as usize && n > 0
        }),
        OptKind::Integer => v.as_i64().is_some_and(|i| i.abs() < 1 << 53 && within(i as f64)),
        OptKind::Number => v.as_f64().is_some_and(within),
        OptKind::Boolean => v.is_boolean(),
        OptKind::User => v.as_str().is_some_and(ids::valid_uid),
        OptKind::Channel => v.as_str().is_some_and(|c| ids::valid(c, "ckgdt")),
        OptKind::Role => v.as_str().is_some_and(|r| ids::valid(r, "rs")),
        OptKind::Mentionable => v.as_str().is_some_and(|m| ids::valid_uid(m) || ids::valid(m, "rs")),
        OptKind::Attachment => v.as_str().is_some_and(|f| ids::valid_hex(f, 32)),
        OptKind::Subcommand | OptKind::Group => false,
    }
}

fn check_options(l: &[Opt], level: usize) -> R<()> {
    if l.len() > 25 {
        return Err("25 options au plus.".into());
    }
    let nested = |o: &Opt| matches!(o.kind, OptKind::Subcommand | OptKind::Group);
    if l.iter().any(nested) && !l.iter().all(nested) {
        return Err("Une commande a des sous-commandes, ou des options, pas les deux.".into());
    }
    let (mut names, mut optional) = (HashSet::new(), false);
    for o in l {
        command_name(&o.name)?;
        text(&o.description, &format!("Description de « {} »", o.name), 100)?;
        if !names.insert(&o.name) {
            return Err(format!("L'option « {} » existe deux fois.", o.name));
        }
        if nested(o) {
            if o.kind == OptKind::Group && (level > 0 || o.options.is_empty() || o.options.iter().any(|x| x.kind != OptKind::Subcommand)) || o.kind == OptKind::Subcommand && (level > 1 || o.options.iter().any(nested)) {
                return Err("Un groupe contient des sous-commandes, et une sous-commande des options.".into());
            }
            check_options(&o.options, level + 1)?;
            continue;
        }
        if !o.options.is_empty() || o.choices.len() > 25 {
            return Err(format!("« {} » : 25 choix au plus.", o.name));
        }
        if !o.channel_kinds.iter().all(|k| o.kind == OptKind::Channel && matches!(k.as_str(), "text" | "voice" | "forum" | "category")) {
            return Err(format!("« {} » : channelKinds va avec channel, et vaut text, voice, forum ou category.", o.name));
        }
        if o.file_types.len() > 10 || !o.file_types.iter().all(|t| o.kind == OptKind::Attachment && (matches!(t.as_str(), "image" | "video" | "audio") || t.starts_with('.') && t.len() <= 10 && t[1..].bytes().all(|b| b.is_ascii_alphanumeric()))) {
            return Err(format!("« {} » : fileTypes va avec attachment, et vaut image, video, audio ou une extension.", o.name));
        }
        if o.required && optional {
            return Err("Les options obligatoires viennent d'abord.".into());
        }
        optional |= !o.required;
        if (o.autocomplete || !o.choices.is_empty()) && !matches!(o.kind, OptKind::String | OptKind::Integer | OptKind::Number) || o.autocomplete && !o.choices.is_empty() {
            return Err(format!("« {} » : choix ou suggestions, pour un texte ou un nombre.", o.name));
        }
        for c in &o.choices {
            text(&c.name, "Choix", 100)?;
            if !fits(o, &c.value) {
                return Err(format!("« {} » : le choix « {} » n'a pas une valeur du bon type.", o.name, c.name));
            }
        }
    }
    Ok(())
}

pub fn check_commands(l: &[Command]) -> R<()> {
    let mut seen = HashSet::new();
    for c in l {
        match c.kind.as_str() {
            "slash" => {
                command_name(&c.name)?;
                text(&c.description, &format!("Description de /{}", c.name), 100)?;
                check_options(&c.options, 0)?;
            }
            "user" | "message" => {
                text(&c.name, "Nom d'une commande", 32)?;
                if !c.options.is_empty() {
                    return Err("Seule une commande / a des options.".into());
                }
            }
            _ => return Err("Une commande est de genre slash, user ou message.".into()),
        }
        if c.cooldown > 86_400 {
            return Err(format!("« {} » : un jour d'attente au plus.", c.name));
        }
        if !seen.insert((&c.kind, &c.name)) {
            return Err(format!("La commande « {} » existe deux fois.", c.name));
        }
    }
    let n = |k: &str| l.iter().filter(|c| c.kind == k).count();
    if n("slash") > 100 || n("user") > 15 || n("message") > 15 { Err("100 commandes /, 15 sur une personne et 15 sur un message, au plus.".into()) } else { Ok(()) }
}

/// Commandes annoncées par un bot : tout ou rien.
pub fn commands(json: &str) -> Option<Vec<Command>> {
    if json.len() > MAX_COMMANDS_SIZE {
        return None;
    }
    let l: Vec<Command> = serde_json::from_str(json).ok()?;
    check_commands(&l).ok().map(|_| l)
}

/// Options remplies, comparées à ce que le bot a déclaré. `partial` : saisie en cours (suggestions).
/// Rend le chemin complet (« config salon ») et les valeurs.
pub fn fill(cmd: &Command, path: &[String], given: &Map<String, Value>, partial: bool) -> R<Map<String, Value>> {
    let mut opts = &cmd.options;
    for step in path {
        let o = opts.iter().find(|o| o.name == *step && matches!(o.kind, OptKind::Subcommand | OptKind::Group)).ok_or("Sous-commande inconnue.")?;
        opts = &o.options;
    }
    if opts.iter().any(|o| matches!(o.kind, OptKind::Subcommand | OptKind::Group)) {
        return Err("Choisis une sous-commande.".into());
    }
    if let Some(k) = given.keys().find(|k| !opts.iter().any(|o| o.name == **k)) {
        return Err(format!("Option inconnue : {k}."));
    }
    let mut out = Map::new();
    for o in opts {
        match given.get(&o.name).filter(|v| !v.is_null()) {
            None if o.required && !partial => return Err(format!("« {} » est obligatoire.", o.name)),
            None => {}
            Some(v) if partial => {
                if v.is_boolean() || v.is_number() || v.as_str().is_some_and(|s| s.len() <= 6000) {
                    out.insert(o.name.clone(), v.clone());
                }
            }
            Some(v) if fits(o, v) && (o.choices.is_empty() || o.choices.iter().any(|c| c.value == *v)) => {
                out.insert(o.name.clone(), v.clone());
            }
            Some(_) => return Err(format!("« {} » : valeur refusée.", o.name)),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rich(v: Value) -> R<Rich> {
        let r: Rich = serde_json::from_value(v).map_err(|e| e.to_string())?;
        r.check().map(|_| r)
    }
    fn button(id: &str) -> Value {
        json!({ "type": "button", "id": id, "label": "Oui" })
    }

    #[test]
    fn everything_a_bot_can_draw_is_accepted() {
        let r = rich(json!({
            "embeds": [{ "title": "T", "url": "https://x.fr", "description": "D", "color": "#112233", "author": { "name": "A" }, "fields": [{ "name": "N", "value": "V", "inline": true }], "footer": "F", "image": "attachment://a.png", "timestamp": 1 }],
            "components": [
                { "type": "row", "components": [button("a"), { "type": "button", "style": "link", "label": "Site", "url": "https://x.fr" }, { "type": "menu", "items": [{ "id": "m1", "label": "Plus" }] }] },
                { "type": "row", "components": [{ "type": "select", "id": "s", "min": 0, "max": 2, "options": [{ "label": "Un", "value": "1" }, { "label": "Deux", "value": "2" }] }] },
                { "type": "container", "color": "#ff0000", "components": [{ "type": "text", "content": "x" }, { "type": "separator" }, { "type": "gallery", "items": [{ "media": "attachment://a.png" }] }, { "type": "section", "texts": ["x"], "accessory": button("b") }] },
                { "type": "collapsible", "label": "Suite", "components": [{ "type": "row", "components": [{ "type": "userSelect", "id": "u" }] }] },
            ],
        })).unwrap();
        for id in ["a", "b", "m1", "s", "u"] {
            assert!(r.component(id).is_some(), "{id}");
        }
        assert!(r.component("autre").is_none());
        assert_eq!(Rich::read(&r.write().unwrap().unwrap()), Some(r.clone()), "aller et retour");
        assert_eq!(r.plain(), "**T**\nD\n**N** V\nx\nx\nSuite");
        let s = r.component("s").unwrap();
        assert!(check_values(s, &["1".into(), "2".into()]).is_ok() && check_values(s, &[]).is_ok());
        for bad in [vec!["3".to_string()], vec!["1".into(), "1".into()]] {
            assert!(check_values(s, &bad).is_err());
        }
    }

    #[test]
    fn hostile_content_is_refused_whole() {
        let row = |c: Value| json!({ "components": [{ "type": "row", "components": c }] });
        let deep = (0..6).fold(json!({ "type": "text", "content": "x" }), |p, _| json!({ "type": "container", "components": [p] }));
        for (what, v) in [
            ("image d'Internet", json!({ "embeds": [{ "image": "https://pisteur/x.png" }] })),
            ("lien piégé", json!({ "embeds": [{ "title": "T", "url": "javascript:alert(1)" }] })),
            ("fichier local", json!({ "embeds": [{ "title": "T", "url": "file:///c:/x" }] })),
            ("couleur", json!({ "embeds": [{ "title": "T", "color": "red;background:url(x)" }] })),
            ("texte retourné", json!({ "embeds": [{ "title": "a\u{202e}b" }] })),
            ("encart vide", json!({ "embeds": [{}] })),
            ("bouton seul", json!({ "components": [button("a")] })),
            ("six boutons", row((0..6).map(|i| button(&i.to_string())).collect())),
            ("même identifiant", row(json!([button("a"), button("a")]))),
            ("bouton sans texte", row(json!([{ "type": "button", "id": "a" }]))),
            ("lien avec identifiant", row(json!([{ "type": "button", "style": "link", "id": "a", "label": "x", "url": "https://x.fr" }]))),
            ("lien piégé sur un bouton", row(json!([{ "type": "button", "style": "link", "label": "x", "url": "data:text/html,x" }]))),
            ("champ hors formulaire", json!({ "components": [{ "type": "input", "id": "a" }] })),
            ("trop profond", json!({ "components": [deep] })),
            ("type inconnu", json!({ "components": [{ "type": "script", "content": "x" }] })),
            ("trop de composants", json!({ "components": (0..41).map(|_| json!({ "type": "separator" })).collect::<Vec<_>>() })),
            ("trop d'encarts", json!({ "embeds": (0..11).map(|_| json!({ "title": "x" })).collect::<Vec<_>>() })),
            ("encarts trop longs", json!({ "embeds": [{ "description": "x".repeat(4000) }, { "description": "x".repeat(4000) }] })),
        ] {
            assert!(rich(v.clone()).is_err(), "{what}");
            assert_eq!(Rich::read(&v.to_string()), None, "{what}");
        }
        assert_eq!(Rich::read(&"[".repeat(30_000)), None);
    }

    fn command(options: Value) -> R<Vec<Command>> {
        let l: Vec<Command> = serde_json::from_value(json!([{ "name": "sondage", "description": "Lance un sondage", "options": options }])).map_err(|e| e.to_string())?;
        check_commands(&l).map(|_| l)
    }

    #[test]
    fn commands_and_what_people_fill_in() {
        let c = command(json!([
            { "type": "string", "name": "question", "description": "Q", "required": true, "maxLength": 10 },
            { "type": "integer", "name": "durée", "description": "D", "min": 1, "max": 5 },
            { "type": "string", "name": "genre", "description": "G", "choices": [{ "name": "Oui ou non", "value": "on" }] },
        ])).unwrap().remove(0);
        let go = |v: Value| fill(&c, &[], v.as_object().unwrap(), false);
        assert_eq!(go(json!({ "question": "Ça va ?", "durée": 3 })).unwrap().len(), 2);
        for (what, v) in [("obligatoire", json!({})), ("trop long", json!({ "question": "x".repeat(11) })), ("hors bornes", json!({ "question": "a", "durée": 9 })), ("mauvais type", json!({ "question": "a", "durée": "3" })), ("choix inventé", json!({ "question": "a", "genre": "x" })), ("option inventée", json!({ "question": "a", "admin": true }))] {
            assert!(go(v).is_err(), "{what}");
        }
        assert!(fill(&c, &[], json!({ "question": "" }).as_object().unwrap(), true).is_ok(), "saisie en cours");
        assert!(fill(&c, &["x".into()], &Map::new(), false).is_err());

        let sub = command(json!([{ "type": "group", "name": "salon", "description": "x", "options": [{ "type": "subcommand", "name": "ajouter", "description": "x", "options": [{ "type": "channel", "name": "ou", "description": "x", "required": true }] }] }])).unwrap().remove(0);
        let chan = format!("c{}", "0".repeat(32));
        assert!(fill(&sub, &["salon".into(), "ajouter".into()], json!({ "ou": chan }).as_object().unwrap(), false).is_ok());
        assert!(fill(&sub, &["salon".into()], &Map::new(), false).is_err() && fill(&sub, &[], &Map::new(), false).is_err());

        for (what, o) in [
            ("majuscule", json!([{ "type": "string", "name": "Nom", "description": "x" }])),
            ("sans description", json!([{ "type": "string", "name": "nom" }])),
            ("obligatoire après facultative", json!([{ "type": "string", "name": "a", "description": "x" }, { "type": "string", "name": "b", "description": "x", "required": true }])),
            ("choix et suggestions", json!([{ "type": "string", "name": "a", "description": "x", "autocomplete": true, "choices": [{ "name": "x", "value": "x" }] }])),
            ("choix du mauvais type", json!([{ "type": "integer", "name": "a", "description": "x", "choices": [{ "name": "x", "value": "x" }] }])),
            ("mélange", json!([{ "type": "subcommand", "name": "a", "description": "x" }, { "type": "string", "name": "b", "description": "x" }])),
            ("deux fois", json!([{ "type": "user", "name": "a", "description": "x" }, { "type": "user", "name": "a", "description": "x" }])),
        ] {
            assert!(command(o).is_err(), "{what}");
        }
    }

    #[test]
    fn a_form_checks_every_answer() {
        let f: Form = serde_json::from_value(json!({ "id": "f", "title": "Avis", "components": [
            { "type": "text", "content": "Bonjour" },
            { "type": "label", "label": "Avis", "component": { "type": "input", "id": "avis", "multiline": true, "min": 3, "max": 20 } },
            { "type": "label", "label": "Note", "component": { "type": "radio", "id": "note", "options": [{ "label": "1", "value": "1" }] } },
            { "type": "label", "label": "Règles lues", "component": { "type": "checkbox", "id": "ok" } },
            { "type": "label", "label": "Capture", "component": { "type": "upload", "id": "img", "required": false } },
        ] })).unwrap();
        f.check().unwrap();
        let files = HashSet::from(["f1".to_string()]);
        let go = |v: Value| f.answers(v.as_object().unwrap(), &files);
        assert_eq!(go(json!({ "avis": "super", "note": "1", "ok": true, "img": ["f1"], "intrus": 1 })).unwrap(), *json!({ "avis": "super", "note": "1", "ok": true, "img": ["f1"] }).as_object().unwrap());
        for bad in [json!({ "note": "1" }), json!({ "avis": "ok", "note": "1" }), json!({ "avis": "super", "note": "9" }), json!({ "avis": "super", "note": "1", "img": ["volé"] })] {
            assert!(go(bad.clone()).is_err(), "{bad}");
        }
        assert!(Form { components: Vec::new(), ..f.clone() }.check().is_err());
        assert!(Form { components: vec![Part::Row { components: vec![] }], ..f }.check().is_err());
    }
}
