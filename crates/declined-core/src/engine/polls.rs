//! Sondages : créer, voter, et ne compter que les votes arrivés à temps.
//!
//! Le comptage lui-même est dans `channel_log.rs` : même journal, même résultat. Ici se décide ce qui
//! entre dans le journal. La date écrite dans un vote ne prouve rien ; seule compte l'heure à laquelle il
//! est arrivé, chez moi ou dans ma boîte aux lettres.

use std::collections::{BTreeMap, BTreeSet};

use declined_proto::wire::*;

use super::state::*;
use crate::channel_log::{MsgOp, MsgOpKind, PollSpec};
use crate::model::*;

const MAX_EARLY: usize = 200;

/// Vote arrivé avant son sondage, avec son heure d'arrivée.
pub struct EarlyVote {
    pub id: String,
    pub from: Uid,
    pub scope: Scope,
    pub op: Signed,
    pub at: i64,
}

/// Que faire d'un vote reçu ?
pub enum Timing {
    Counts,
    TooLate,
    /// Son sondage n'est pas encore là : jugé quand il arrivera, à l'heure de maintenant.
    Early,
}

impl State {
    pub fn send_poll(&mut self, chan: &str, mut spec: PollSpec) -> Res<Message> {
        spec.question = spec.question.trim().into();
        spec.options = spec.options.iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect();
        if spec.question.is_empty() || spec.options.len() < 2 {
            return Err("Il faut une question et au moins deux réponses.".into());
        }
        let ttl = [self.chan_ttl(chan), self.settings.my_messages_expire].into_iter().flatten().min();
        self.check_slowmode(chan)?;
        let kind = MsgOpKind::Post { content: String::new(), reply_to: None, attachments: Vec::new(), mention_everyone: false, mentions: Vec::new(), call: None, ttl, once: false, poll: Some(spec) };
        let id = self.publish(chan, kind)?;
        self.mark_read(chan, &id, false);
        self.view_message(chan, &id).ok_or("message introuvable".into())
    }

    /// `choices` vide : retire mon vote.
    pub fn vote(&mut self, chan: &str, msg: &str, mut choices: Vec<u8>) -> Res<()> {
        choices.sort_unstable();
        choices.dedup();
        let spec = self.log(chan).get(msg).and_then(|m| Some(m.poll.as_ref()?.spec.clone())).ok_or(Fail::from("Ce sondage n'existe plus."))?;
        if spec.ends_at.is_some_and(|e| now_ms() >= e) {
            return Err("Ce sondage est terminé.".into());
        }
        if choices.iter().any(|c| *c as usize >= spec.options.len()) || (!spec.multi && choices.len() > 1) {
            return Err("Cette réponse n'existe pas.".into());
        }
        if !self.grants(&self.me, chan).has(Permission::SendMessages) {
            return Err("Tu n'as pas la permission de voter ici.".into());
        }
        self.publish(chan, MsgOpKind::Vote { msg: msg.into(), choices })?;
        Ok(())
    }

    /// Arrivé après la fin, un vote n'est cru que d'une personne de confiance, comme l'ancien historique.
    pub fn vote_timing(&mut self, from: &str, scope: &Scope, op: &MsgOp) -> Timing {
        let MsgOpKind::Vote { msg, .. } = &op.kind else { return Timing::Counts };
        // Un autre de mes appareils l'a jugé à l'heure où il l'a reçu.
        if from == self.me {
            return Timing::Counts;
        }
        let log = self.log(&scope.chan);
        let Some(m) = log.get(msg) else {
            let gone = log.contains(msg) || self.refused.get(&scope.chan).is_some_and(|r| r.contains_key(msg));
            return if gone { Timing::Counts } else { Timing::Early };
        };
        let end = m.poll.as_ref().and_then(|p| p.spec.ends_at);
        let trusted = from != op.author && self.grants(from, &scope.chan).has(Permission::ManageMessages);
        if trusted || end.is_none_or(|e| self.arrival() <= e) { Timing::Counts } else { Timing::TooLate }
    }

    pub fn keep_early_vote(&mut self, from: &str, scope: &Scope, op: &MsgOp, signed: &Signed) {
        let MsgOpKind::Vote { msg, .. } = &op.kind else { return };
        let at = self.arrival();
        if self.early_votes.len() >= MAX_EARLY && !self.early_votes.contains_key(msg) {
            return; // la prochaine comparaison des journaux le rendra
        }
        let v = self.early_votes.entry(msg.clone()).or_default();
        if v.len() < MAX_EARLY && !v.iter().any(|e| e.id == op.id) {
            v.push(EarlyVote { id: op.id.clone(), from: from.into(), scope: scope.clone(), op: signed.clone(), at });
        }
    }

    /// Mes votes que personne n'a reçus avant la fin ne comptent chez personne : ils partent d'ici aussi.
    pub fn drop_unsent_votes(&mut self, now: i64) {
        let mut waiting: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
        for (k, i) in self.outbox.iter().flat_map(|(k, q)| q.iter().map(move |i| (k, i))).filter(|(_, i)| i.deposited.is_none()) {
            if let Some(t) = i.track.as_ref().filter(|t| t.1.starts_with('o')) {
                waiting.entry(t.clone()).or_default().insert(k.clone());
            }
        }
        for ((chan, vote), keys) in waiting {
            let Some((poll, _)) = self.log(&chan).deadline_of(&vote).filter(|(_, end)| *end < now) else { continue };
            // Une personne l'a eu dès qu'un de ses appareils ne l'attend plus. Confié à mon appareil principal,
            // il attend dans la file de celui-ci, pour toutes les personnes que je ne joins pas moi-même.
            let through_main = keys.iter().any(|k| super::devices::uid_of(k) == self.me);
            if self.recipients(&chan).iter().any(|u| if self.reaches(u) { self.queues(u).iter().any(|k| !keys.contains(k)) } else { !through_main }) {
                continue; // quelqu'un l'a eu à temps
            }
            let Ok(scope) = self.scope(&chan) else { continue };
            self.erase_op(&scope, &vote);
            self.log(&chan).forget(&vote);
            let left: Vec<(Uid, u64)> =
                self.outbox.iter().flat_map(|(u, q)| q.iter().filter(|i| i.track.as_ref().is_some_and(|t| t.1 == vote)).map(|i| (u.clone(), i.seq))).collect();
            for (u, seq) in left {
                self.sent(&u, seq, false);
            }
            self.emit_message(&chan, &poll, false);
        }
    }
}
