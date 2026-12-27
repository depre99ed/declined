//! Capsule temporelle : un message écrit maintenant, publié à une date (docs/AJOUTS-1.0.6.md, §4).
//!
//! Rien du contenu ne part avant la date : la carte scellée est un message ordinaire, et le reste
//! attend ici, dans le coffre (enregistrement `capsule`). À la date, l'appli de l'auteur publie le
//! vrai message en réponse à la carte. La publication et le retrait de la capsule sont écrits d'un
//! bloc : une coupure ne peut ni la perdre, ni la publier deux fois.

use declined_proto::extra::{Capsule, PostExtra};
use serde::{Deserialize, Serialize};

use super::chat::{parse_mentions, CAPSULE_MAX_MS};
use super::files::FileRec;
use super::state::*;
use crate::channel_log::{AttachmentMeta, MsgOpKind, MAX_ATTACHMENTS, MAX_CONTENT};
use crate::model::*;

pub const CAPSULE_MIN_MS: i64 = 5 * 60_000;
/// Le temps de cliquer après avoir choisi « dans cinq minutes ».
const SLACK_MS: i64 = 60_000;
pub const MAX_CAPSULES: usize = 50;
/// Fichiers des capsules gardés dans un fichier de secours, tous ensemble.
const BACKUP_FILES_MAX: u64 = 256 << 20;

#[derive(Clone, Serialize, Deserialize)]
pub struct CapsuleRec {
    pub space: String,
    pub chan: String,
    pub opens_at: i64,
    pub created_at: i64,
    /// Fin de vie de la carte (messages éphémères) : passé ce moment, ne plus la voir est normal.
    pub card_expires: Option<i64>,
    pub content: String,
    pub attachments: Vec<AttachmentMeta>,
}

/// Une capsule dans un fichier de secours, avec la copie chiffrée de ses fichiers.
#[derive(Serialize, Deserialize)]
pub struct CapsuleBackup {
    pub id: String,
    pub rec: CapsuleRec,
    pub files: Vec<(String, FileRec, Vec<u8>)>,
}

impl State {
    /// Contenu vu une fois : la carte reste « Ouverte », même après sa suppression. Celle-ci efface
    /// l'opération de publication, donc le journal ne peut pas le redire au lancement suivant.
    pub fn remember_opened(&mut self, chan: &str, card: &str) {
        if self.log(chan).get(card).is_some_and(|m| m.capsule.is_some_and(|c| c.opened)) {
            if let Err(e) = self.store.put_record("opened", card, &true) {
                tracing::error!("capsule ouverte : {e}");
            }
        }
    }

    pub fn was_opened(&self, card: &str) -> bool {
        self.store.get_record::<bool>("opened", card).ok().flatten().unwrap_or(false)
    }

    /// La carte disparaît (supprimée, expirée, effacée) : ce souvenir aussi.
    pub fn forget_opened(&mut self, card: &str) {
        let _ = self.store.delete_record("opened", card);
    }

    /// Tout ce qui peut refuser une capsule, avant de chiffrer le moindre fichier.
    pub fn check_capsule(&mut self, chan: &str, opens_at: i64, files: usize) -> Res<()> {
        let now = now_ms();
        if self.clock_is_wrong() {
            return Err("L'heure de ce PC semble fausse. Corrige-la avant de créer une capsule.".into());
        }
        if opens_at < now + CAPSULE_MIN_MS - SLACK_MS {
            return Err("Choisis une date au moins 5 minutes plus tard.".into());
        }
        if opens_at > now + CAPSULE_MAX_MS {
            return Err("Une capsule s'ouvre dans 5 ans au plus.".into());
        }
        if files > MAX_ATTACHMENTS {
            return Err("Dix fichiers au maximum par message.".into());
        }
        if self.capsules.len() >= MAX_CAPSULES {
            return Err("Tu as déjà 50 capsules en attente. Annules-en une ou attends qu'elle s'ouvre.".into());
        }
        let scope = self.scope(chan)?;
        if let Some(d) = self.dms.get(&scope.space) {
            let peer = d.peer.clone();
            self.can_talk(&peer)?;
        }
        let g = self.grants(&self.me, chan);
        if !g.has(Permission::SendMessages) || (files > 0 && !g.has(Permission::AttachFiles)) {
            return Err("Tu n'as pas la permission d'envoyer ça ici.".into());
        }
        self.check_slowmode(chan)
    }

    /// Publie la carte scellée et garde le contenu. `date` : la date écrite dans le texte de la
    /// carte, pour les versions qui ne connaissent pas les capsules.
    pub fn create_capsule(&mut self, chan: &str, content: &str, attachments: Vec<AttachmentMeta>, opens_at: i64, date: &str) -> Res<Message> {
        self.check_capsule(chan, opens_at, attachments.len())?;
        let content = content.trim_end().to_string();
        if content.trim().is_empty() && attachments.is_empty() {
            return Err("Écris un message ou ajoute un fichier.".into());
        }
        if content.chars().count() > MAX_CONTENT {
            return Err("Ce message est trop long.".into());
        }
        if attachments.iter().any(|a| a.voice.is_some()) {
            return Err("Un message vocal ne se met pas dans une capsule.".into());
        }
        let date: String = date.chars().filter(|c| !c.is_control()).take(60).collect();
        let space = self.scope(chan)?.space;
        // La même durée qu'un message ordinaire ; pour la carte, elle ne compte qu'à la date.
        let ttl = [self.chan_ttl(chan), self.settings.my_messages_expire].into_iter().flatten().min();
        let extra = PostExtra { capsule: Some(Capsule { opens_at }), ..Default::default() };
        let card_expires = crate::channel_log::post_expiry(now_ms(), ttl, &extra);
        let rec = CapsuleRec { space, chan: chan.into(), opens_at, created_at: now_ms(), card_expires, content, attachments };
        let kept = rec.clone();
        let id = self.publish_with(chan, post(format!("⏳ Capsule temporelle, à ouvrir le {date}"), None, Vec::new(), (false, Vec::new()), ttl), extra, move |st, id| {
            st.store.put_record("capsule", id, &kept)?;
            st.capsules.insert(id.into(), kept);
            Ok(())
        });
        // Refusé ou annulé par le disque : rien ne doit rester en mémoire.
        let id = match id {
            Ok(id) => id,
            Err(e) => {
                self.capsules.retain(|i, _| self.store.get_record::<CapsuleRec>("capsule", i).ok().flatten().is_some());
                return Err(e);
            }
        };
        self.mark_read(chan, &id, false);
        // La carte a déjà été annoncée, avant que son contenu soit rangé : on la redessine.
        self.emit_message(chan, &id, false);
        self.view_message(chan, &id).ok_or("message introuvable".into())
    }

    /// L'auteur renonce : la carte est supprimée partout.
    pub fn cancel_capsule(&mut self, chan: &str, card: &str) -> Res<()> {
        let me = self.me.clone();
        let mine = !self.was_opened(card) && self.log(chan).get(card).is_some_and(|m| m.author == me && m.capsule.is_some_and(|c| !c.opened));
        if mine {
            self.publish(chan, MsgOpKind::Delete { msg: card.into(), of: None })?;
        } else if !self.capsules.get(card).is_some_and(|r| r.chan == chan) {
            return Err("Cette capsule n'est plus en attente.".into());
        }
        self.discard_capsule(card);
        Ok(())
    }

    /// Jette une capsule et ses fichiers (ceux d'une capsule déjà publiée appartiennent à leur
    /// message : on n'y touche pas).
    pub fn discard_capsule(&mut self, card: &str) {
        let Some(r) = self.capsules.remove(card) else { return };
        let _ = self.store.delete_record("capsule", card);
        for a in r.attachments {
            if self.file(&a.id).is_some_and(|f| f.msg.is_empty()) {
                self.forget_file(&a.id);
            }
        }
        self.need_compact = true;
    }

    pub fn drop_capsules(&mut self, which: impl Fn(&CapsuleRec) -> bool) {
        let ids: Vec<String> = self.capsules.iter().filter(|(_, r)| which(r)).map(|(i, _)| i.clone()).collect();
        for id in ids {
            self.discard_capsule(&id);
        }
    }

    /// Conversation quittée, salon supprimé : la capsule n'a plus où s'ouvrir.
    pub fn drop_orphan_capsules(&mut self) {
        let gone: Vec<String> = self.capsules.iter().filter(|(_, r)| self.locate(&r.chan).is_none()).map(|(i, _)| i.clone()).collect();
        for id in gone {
            self.discard_capsule(&id);
        }
    }

    /// Publie ce dont la date est passée à `now`. Rien si l'heure du PC est manifestement fausse.
    pub fn open_due_capsules(&mut self, now: i64) {
        if self.clock_is_wrong() {
            return;
        }
        let mut due: Vec<(i64, String)> = self.capsules.iter().filter(|(_, r)| r.opens_at <= now).map(|(i, r)| (r.opens_at, i.clone())).collect();
        due.sort();
        for (_, card) in due {
            self.open_capsule(&card, now);
        }
    }

    fn open_capsule(&mut self, card: &str, now: i64) {
        let Some(rec) = self.capsules.get(card).cloned() else { return };
        let Some((space, _)) = self.locate(&rec.chan) else { return self.discard_capsule(card) };
        let blocked = self.dms.get(&space).is_some_and(|d| self.contacts.get(&d.peer).is_some_and(|c| c.rec.rel == Relationship::Blocked));
        if blocked {
            return self.discard_capsule(card);
        }
        if self.was_opened(card) {
            return self.discard_capsule(card);
        }
        match self.log(&rec.chan).get(card).map(|m| m.capsule) {
            // Déjà ouverte (autre PC restauré d'un secours) : jamais deux fois.
            Some(Some(c)) if c.opened => return self.discard_capsule(card),
            // Carte supprimée ; une carte éphémère a le droit d'avoir fini sa vie.
            None if rec.card_expires.is_none_or(|e| e > now) => return self.discard_capsule(card),
            _ => {}
        }
        // Exclusion temporaire, droit retiré… : on réessaiera, l'auteur peut aussi annuler.
        let g = self.grants(&self.me, &rec.chan);
        if !g.has(Permission::SendMessages) || (!rec.attachments.is_empty() && !g.has(Permission::AttachFiles)) {
            return;
        }
        let attachments: Vec<AttachmentMeta> = rec.attachments.iter().filter(|a| self.file(&a.id).is_some()).cloned().collect();
        let content = if attachments.is_empty() && rec.content.trim().is_empty() {
            "Les fichiers de cette capsule n'ont pas été retrouvés.".into()
        } else {
            rec.content.clone()
        };
        let ttl = [self.chan_ttl(&rec.chan), self.settings.my_messages_expire].into_iter().flatten().min();
        let mentions = parse_mentions(&content);
        let extra = PostExtra { opens: Some(card.into()), ..Default::default() };
        let key = card.to_string();
        let r = self.publish_with(&rec.chan, post(content, Some(card.into()), attachments, (mentions.1, mentions.0), ttl), extra, move |st, _| {
            st.store.delete_record("capsule", &key)?;
            Ok(())
        });
        match r {
            Ok(_) => {
                self.capsules.remove(card);
                self.emit_message(&rec.chan, card, false);
            }
            Err(e) => tracing::debug!("capsule pas encore ouverte : {e}"),
        }
    }

    /// Pour le fichier de secours. Le booléen : des fichiers trop gros n'y sont pas.
    pub fn export_capsules(&self, budget: &mut u64) -> (Vec<CapsuleBackup>, bool) {
        let mut left_out = false;
        let v = self
            .capsules
            .iter()
            .map(|(id, rec)| {
                let mut files = Vec::new();
                for a in &rec.attachments {
                    let Some(f) = self.file(&a.id) else {
                        left_out = true;
                        continue;
                    };
                    let blob = (a.size <= *budget && f.path.is_none()).then(|| std::fs::read(self.store.blob_path(&a.id)).ok()).flatten();
                    match blob {
                        Some(b) => {
                            *budget -= a.size;
                            files.push((a.id.clone(), f, b));
                        }
                        None => left_out = true,
                    }
                }
                CapsuleBackup { id: id.clone(), rec: rec.clone(), files }
            })
            .collect();
        (v, left_out)
    }

    pub fn import_capsules(&mut self, list: Vec<CapsuleBackup>) -> Res<()> {
        for c in list.into_iter().take(MAX_CAPSULES) {
            if !crate::ids::valid(&c.id, "m") {
                continue;
            }
            for (id, f, blob) in c.files {
                // Seulement les fichiers de cette capsule : un identifiant libre écrirait n'importe où.
                if c.rec.attachments.iter().any(|a| a.id == id) && crate::ids::valid_hex(&id, 32) {
                    std::fs::write(self.store.blob_path(&id), blob)?;
                    self.store.put_record("file", &id, &f)?;
                }
            }
            self.store.put_record("capsule", &c.id, &c.rec)?;
            self.capsules.insert(c.id, c.rec);
        }
        Ok(())
    }
}

pub fn backup_budget() -> u64 {
    BACKUP_FILES_MAX
}

fn post(content: String, reply_to: Option<String>, attachments: Vec<AttachmentMeta>, (mention_everyone, mentions): (bool, Vec<String>), ttl: Option<u64>) -> MsgOpKind {
    MsgOpKind::Post { content, reply_to, attachments, mention_everyone, mentions, call: None, ttl, once: false, poll: None }
}
