//! Album d'une conversation : ses photos et ses vidéos, lues dans le journal local
//! (docs/AJOUTS-1.0.6.md, §3). Rien n'est envoyé, rien n'est écrit.

use super::files::SHOWN;
use super::state::*;
use super::view::BLOB_BASE;
use crate::model::*;

pub const MAX_PAGE: usize = 60;

/// Repère d'une page : la date et l'identifiant du dernier message donné.
fn parse_mark(s: &str) -> Option<(i64, &str)> {
    let (at, id) = s.split_once(':')?;
    Some((at.parse().ok()?, id)).filter(|(_, id)| crate::ids::valid(id, "m"))
}

fn is_media(mime: &str) -> bool {
    (mime.starts_with("image/") || mime.starts_with("video/")) && SHOWN.contains(&mime)
}

impl State {
    /// Du plus récent au plus ancien. Jamais les lectures uniques, les messages effacés ou expirés,
    /// ceux des personnes bloquées ; une conversation cachée n'en montre pas plus que sa liste de
    /// messages. Un message n'est jamais coupé entre deux pages.
    pub fn list_media(&mut self, chan: &str, before: Option<&str>, limit: usize) -> Res<MediaPage> {
        let g = self.grants(&self.me, chan);
        if !g.has(Permission::ViewChannel) || !g.has(Permission::ReadHistory) {
            return Err("Tu ne peux pas lire l'historique de cette conversation.".into());
        }
        let empty = MediaPage { items: Vec::new(), next_before: None };
        let since = if self.is_hidden(chan) {
            match self.blank_since.get(chan) {
                Some(t) => *t,
                None => return Ok(empty),
            }
        } else {
            i64::MIN
        };
        let mark = match before {
            Some(b) => Some(parse_mark(b).ok_or(Fail::from("repère inconnu"))?),
            None => None,
        };
        let limit = limit.clamp(1, MAX_PAGE);
        let now = self.safe_now();
        let blocked: std::collections::BTreeSet<Uid> = self.contacts.iter().filter(|(_, c)| c.rec.rel == Relationship::Blocked).map(|(u, _)| u.clone()).collect();

        let log = self.log(chan);
        let all: Box<dyn Iterator<Item = &crate::channel_log::StoredMessage>> = match mark {
            Some((at, id)) => Box::new(log.older_than(at, id)),
            None => Box::new(log.messages().rev()),
        };
        let mut picked: Vec<(String, Uid, i64, Vec<crate::channel_log::AttachmentMeta>)> = Vec::new();
        let (mut count, mut more) = (0, false);
        for m in all {
            if m.at < since {
                break;
            }
            // Un autocollant n'est pas une photo.
            if m.once || m.sticker.is_some() || m.expires_at.is_some_and(|e| e <= now) || blocked.contains(&m.author) {
                continue;
            }
            let files: Vec<_> = m.attachments.iter().filter(|a| is_media(&a.mime)).cloned().collect();
            if files.is_empty() {
                continue;
            }
            if count >= limit {
                more = true;
                break;
            }
            count += files.len();
            picked.push((m.id.clone(), m.author.clone(), m.at, files));
        }
        let next_before = picked.last().filter(|_| more).map(|p| format!("{}:{}", p.2, p.0));
        let mut items = Vec::new();
        for (message_id, author_id, created_at, files) in picked {
            for a in files {
                let thumb = a.thumbnail.as_ref().map(|_| format!("{BLOB_BASE}/t/{chan}/{message_id}/{}", a.id));
                let attachment = self.view_attachment(&a, chan, &message_id);
                items.push(MediaItem { message_id: message_id.clone(), author_id: author_id.clone(), created_at, attachment, thumb });
            }
        }
        Ok(MediaPage { items, next_before })
    }
}
