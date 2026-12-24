//! Salons forum : un salon texte dont chaque sujet est un fil, parti d'un premier message.
//!
//! Rien de nouveau ne voyage : un sujet est un message ordinaire (ses étiquettes à la suite) et le fil
//! créé à partir de lui. Droits, mode lent et messages éphémères sont ceux des salons et des fils.

use declined_proto::extra::{ChannelExtra, ForumTag, PostExtra};
use serde::Deserialize;

use super::state::*;
use super::Engine;
use crate::channel_log::{MsgOpKind, MAX_ATTACHMENTS, MAX_POST_TAGS};
use crate::ids;
use crate::model::*;
use crate::server_state::{MAX_TAGS, MAX_TAG_NAME};

/// Au-delà, les sujets les moins actifs ne sont pas listés.
const MAX_LISTED: usize = 500;

/// Étiquette saisie : sans numéro, elle est nouvelle.
#[derive(Debug, Clone, Deserialize)]
pub struct ForumTagInput {
    pub id: Option<u8>,
    pub name: String,
}

impl State {
    /// Étiquettes à écrire avec la création (`chan` absent) ou la modification d'un forum.
    pub fn forum_extra(&self, chan: Option<&str>, tags: Vec<ForumTagInput>) -> Res<ChannelExtra> {
        if tags.len() > MAX_TAGS {
            return Err("20 étiquettes au plus.".into());
        }
        let channel = chan.and_then(|c| self.spaces.values().find_map(|s| s.log.state().channels.get(c)));
        if chan.is_some() && !channel.is_some_and(|c| c.forum) {
            return Err("Ce salon n'est pas un forum.".into());
        }
        let mut next = channel.map_or(0, |c| c.next_tag);
        let mut out: Vec<ForumTag> = Vec::new();
        for t in tags {
            let name = t.name.trim().to_string();
            if name.is_empty() || name.chars().count() > MAX_TAG_NAME || !ids::clean_text(&name) {
                return Err("Une étiquette fait de 1 à 20 caractères.".into());
            }
            if out.iter().any(|o| o.name.eq_ignore_ascii_case(&name)) {
                return Err("Deux étiquettes portent le même nom.".into());
            }
            let known = t.id.filter(|i| channel.is_some_and(|c| c.tags.iter().any(|x| x.id == *i)) && !out.iter().any(|o| o.id == *i));
            let id = match known {
                Some(i) => i,
                None => {
                    let i = next;
                    next = next.checked_add(1).ok_or(Fail::from("Ce forum a eu trop d'étiquettes différentes."))?;
                    i
                }
            };
            out.push(ForumTag { id, name });
        }
        Ok(ChannelExtra { forum: true, tags: out })
    }

    /// Tout ce qui interdirait de publier ce sujet, avant de chiffrer ses fichiers.
    fn check_forum_post(&mut self, chan: &str, title: &str, content: &str, files: usize, tags: &[u8]) -> Res<()> {
        let (space, _) = self.locate(chan).ok_or(Fail::from("conversation introuvable"))?;
        let known: Vec<u8> = self
            .spaces
            .get(&space)
            .and_then(|s| s.log.state().channels.get(chan))
            .filter(|c| c.forum)
            .map(|c| c.tags.iter().map(|t| t.id).collect())
            .ok_or(Fail::from("Ce salon n'est pas un forum."))?;
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 100 || !ids::clean_text(title) {
            return Err("Le titre d'un sujet fait de 1 à 100 caractères.".into());
        }
        if content.trim().is_empty() && files == 0 {
            return Err("Écris un premier message, ou joins un fichier.".into());
        }
        if content.chars().count() > crate::channel_log::MAX_CONTENT {
            return Err("Ce message est trop long.".into());
        }
        if files > MAX_ATTACHMENTS {
            return Err("Dix fichiers au maximum par message.".into());
        }
        if tags.len() > MAX_POST_TAGS || tags.iter().any(|t| !known.contains(t)) {
            return Err("Cinq étiquettes au plus, parmi celles du forum.".into());
        }
        let g = self.grants(&self.me, chan);
        for p in [Some(Permission::SendMessages), Some(Permission::CreateThreads), (files > 0).then_some(Permission::AttachFiles)].into_iter().flatten() {
            if !g.has(p) {
                return Err(p.refusal().into());
            }
        }
        self.check_slowmode(chan)
    }

    pub fn forum_posts(&mut self, chan: &str) -> Res<Vec<ForumPost>> {
        if !self.grants(&self.me, chan).has(Permission::ViewChannel) {
            return Err("Cette conversation n'est plus accessible.".into());
        }
        if self.is_hidden(chan) {
            return Ok(Vec::new());
        }
        let now = self.safe_now();
        let read_at = self.chans.get(chan).map_or(0, |r| r.read_at);
        let threads: Vec<(String, ChanRec)> = self.chans.iter().filter(|(_, r)| r.parent.as_deref() == Some(chan)).map(|(c, r)| (c.clone(), r.clone())).collect();
        let mut out = Vec::new();
        for (id, r) in threads {
            let log = self.log(chan);
            let Some(t) = log.threads.get(&id).cloned() else { continue };
            let root = t.root.as_deref().and_then(|m| log.get(m)).filter(|m| m.expires_at.is_none_or(|e| e > now)).cloned();
            let excerpt = root.as_ref().map(|m| match (&m.poll, m.once) {
                (_, true) => "Message à lecture unique".to_string(),
                (Some(p), _) => format!("Sondage : {}", p.spec.question),
                _ if m.sticker.is_some() => "Autocollant".into(),
                _ => m.content.chars().take(200).collect(),
            });
            let thumbnail = root.as_ref().filter(|m| !m.once).and_then(|m| {
                let a = m.attachments.iter().find(|a| a.mime.starts_with("image/") || a.mime.starts_with("video/"))?;
                Some(self.view_attachment(a, chan, &m.id))
            });
            let fresh = root.as_ref().is_some_and(|m| m.author != self.me && m.at > read_at);
            out.push(ForumPost {
                thread_id: id,
                root_message_id: root.as_ref().map(|m| m.id.clone()).unwrap_or_default(),
                title: t.name,
                author_id: root.as_ref().map_or(t.owner, |m| m.author.clone()),
                excerpt: excerpt.unwrap_or_default(),
                thumbnail,
                replies: r.messages,
                created_at: t.created_at,
                last_activity_at: r.last_at.unwrap_or(0).max(t.created_at),
                unread: r.unread > 0 || fresh,
                pinned: root.as_ref().is_some_and(|m| m.pinned),
                archived: t.archived,
                tags: root.map(|m| m.tags).unwrap_or_default(),
            });
        }
        out.sort_by(|a, b| (b.pinned, b.last_activity_at, &b.thread_id).cmp(&(a.pinned, a.last_activity_at, &a.thread_id)));
        out.truncate(MAX_LISTED);
        Ok(out)
    }
}

impl Engine {
    pub async fn create_forum_post(&self, chan: &str, title: &str, content: &str, paths: Vec<String>, tags: Vec<u8>) -> Res<String> {
        self.st.lock().await.check_forum_post(chan, title, content, paths.len(), &tags)?;
        // Contenu collé : rendu si la publication échoue, pour pouvoir réessayer.
        let kept: Vec<_> = self.staged.lock().unwrap().iter().filter(|(k, _)| paths.contains(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut files = Vec::new();
        let r = async {
            let mut metas = Vec::new();
            for p in &paths {
                let (id, mut rec, meta) = self.prepare_file(p).await?;
                files.push(id.clone());
                let st = self.st.lock().await;
                (rec.author, rec.chan) = (st.me.clone(), chan.into());
                st.store.put_record("file", &id, &rec)?;
                metas.push(meta);
            }
            let mut st = self.st.lock().await;
            st.check_forum_post(chan, title, content, paths.len(), &tags)?;
            let extra = PostExtra { tags, ..Default::default() };
            let root = st.send_message_with(chan, content, None, metas, false, false, extra)?.id;
            match st.publish(chan, MsgOpKind::CreateThread { root: Some(root.clone()), name: title.trim().into() }) {
                Ok(op) => Ok::<_, Fail>(ids::child('t', &op)),
                // Sans son fil, ce ne serait qu'un message perdu dans le forum.
                Err(e) => {
                    let _ = st.publish(chan, MsgOpKind::Delete { msg: root, of: None });
                    Err(e)
                }
            }
        }
        .await;
        if r.is_err() {
            let mut st = self.st.lock().await;
            files.iter().for_each(|i| st.forget_file(i));
            self.staged.lock().unwrap().extend(kept);
        }
        r
    }
}
