//! Messages de service (« X a épinglé un message », « X a commencé un fil », « X a rejoint le serveur »).
//!
//! Rien n'est envoyé ni enregistré pour eux : ils se relisent dans les opérations déjà signées. Ils ne
//! comptent donc jamais comme non lus, ne notifient pas et ne prennent aucune place dans une page : ils
//! s'ajoutent aux vrais messages qu'elle contient, entre leurs dates.

use super::state::*;
use crate::ids;
use crate::model::*;
use crate::server_state::{ChannelState, ServerOpKind, ServerState};

pub struct Notice {
    pub id: String,
    pub at: i64,
    pub author: Uid,
    pub kind: MessageKind,
    pub thread: Option<String>,
    pub text: String,
}

/// Où s'annoncent les arrivées : le premier salon textuel que tout le monde voit.
fn arrivals_channel(st: &ServerState) -> Option<&str> {
    let open = |c: &&ChannelState| {
        let all = c.overwrites.iter().find(|o| o.is_role && o.target == st.id);
        all.map_or(st.everyone_permissions, |o| (st.everyone_permissions & !o.deny) | o.allow) & Permission::ViewChannel.bit() != 0
    };
    let place = |c: &&ChannelState| (c.category_id.as_ref().and_then(|k| st.categories.get(k)).map_or(-1, |k| k.position), c.position, c.id.clone());
    st.channels.values().filter(|c| c.kind == ChannelKind::Text).filter(open).min_by_key(place).map(|c| c.id.as_str())
}

impl State {
    /// Messages de service d'une conversation, dans l'ordre des dates.
    pub fn notices(&mut self, chan: &str) -> Vec<Notice> {
        let mut v: Vec<Notice> = self
            .log(chan)
            .notable()
            .into_iter()
            .map(|(id, at, author, thread)| match thread {
                None => Notice { id, at, author, kind: MessageKind::Pin, thread: None, text: String::new() },
                Some((t, name)) => Notice { id, at, author, kind: MessageKind::ThreadCreated, thread: Some(t), text: name },
            })
            .collect();
        if let Some(log) = self.locate(chan).filter(|(s, p)| s.starts_with('s') && p == chan).and_then(|(s, _)| Some(&self.spaces.get(&s)?.log)) {
            let st = log.state();
            if arrivals_channel(st) == Some(chan) {
                // Sans le droit de lire l'historique, on ne voit que les arrivées depuis la sienne.
                let since = if st.has_in(&self.me, chan, Permission::ReadHistory) { 0 } else { st.members.get(&self.me).map_or(i64::MAX, |m| m.joined_at) };
                v.extend(log.ops().iter().filter(|o| o.at >= since && !st.rejected.contains_key(&o.id)).filter_map(|o| match &o.kind {
                    ServerOpKind::AddMember { user, .. } => Some(Notice { id: o.id.clone(), at: o.at, author: user.clone(), kind: MessageKind::System, thread: None, text: "a rejoint le serveur.".into() }),
                    _ => None,
                }));
            }
        }
        v.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        v
    }

    fn view_notice(&self, chan: &str, n: Notice) -> Message {
        Message {
            sticker: None,
            id: n.id,
            channel_id: chan.into(),
            thread_id: n.thread,
            author_id: n.author,
            kind: n.kind,
            content: n.text,
            created_at: n.at,
            edited_at: None,
            reply_to: None,
            attachments: Vec::new(),
            reactions: Vec::new(),
            pinned: false,
            mentions_me: false,
            mention_everyone: false,
            call_info: None,
            expires_at: None,
            delivery: DeliveryState::Delivered,
            read_by: Vec::new(),
            once: None,
            poll: None,
            capsule: None,
            opens: None,
            webhook: None,
            rich: None,
            silent: false,
        }
    }

    /// Repère de page donné par l'interface. Si c'est un message de service, le vrai message suivant (ou
    /// précédent) le remplace. Rend aussi la date où reprendre les messages de service.
    pub fn page_mark(&mut self, chan: &str, id: &str, next: bool) -> Res<(Option<String>, i64)> {
        if let Some(at) = self.log(chan).get(id).map(|m| m.at) {
            return Ok((Some(id.into()), at));
        }
        let at = self.notices(chan).into_iter().find(|n| n.id == id).map(|n| n.at).ok_or(Fail::from("Ce message vient d'être supprimé."))?;
        let mut all = self.log(chan).messages();
        Ok(if next { (all.find(|m| m.at > at).map(|m| m.id.clone()), at) } else { (all.rfind(|m| m.at <= at).map(|m| m.id.clone()), at + 1) })
    }

    /// Ajoute à une page les messages de service de sa période, début compris, fin exclue. Un bord d'où la
    /// conversation continue est toujours un vrai message : c'est lui qui servira de repère.
    pub fn add_notices(&mut self, chan: &str, page: &mut MessagePage, start: Option<i64>, end: Option<i64>) {
        let start = start.or(page.messages.first().filter(|_| page.has_more_before).map(|m| m.created_at)).unwrap_or(i64::MIN);
        let end = end.or(page.messages.last().filter(|_| page.has_more_after).map(|m| m.created_at)).unwrap_or(i64::MAX);
        for n in self.notices(chan).into_iter().filter(|n| n.at >= start && n.at < end) {
            let m = self.view_notice(chan, n);
            page.messages.push(m);
        }
        page.messages.sort_by_key(|m| m.created_at); // tri stable : à la même date, le vrai message d'abord
    }

    /// Montre tout de suite un message de service (l'interface le range à sa date).
    pub fn emit_notice(&mut self, chan: &str, id: &str) {
        if let Some(n) = self.notices(chan).into_iter().find(|n| n.id == id) {
            let message = self.view_notice(chan, n);
            self.emit(CoreEvent::MessageCreated { message });
        }
    }

    /// Arrivées sur un serveur où j'étais déjà : la dernière de chacun.
    pub fn emit_arrivals(&mut self, space: &str, new: &[Uid]) {
        let Some(sp) = self.spaces.get(space) else { return };
        let Some(chan) = arrivals_channel(sp.log.state()).map(String::from) else { return };
        let entry = |u: &Uid| sp.log.ops().iter().rev().find(|o| matches!(&o.kind, ServerOpKind::AddMember { user, .. } if user == u)).map(|o| o.id.clone());
        for id in new.iter().filter_map(entry).collect::<Vec<_>>() {
            self.emit_notice(&chan, &id);
        }
    }

    /// Le vrai message désigné : lui-même, ou celui qui précède ce message de service.
    pub fn real_message(&mut self, chan: &str, id: &str) -> Option<String> {
        if self.log(chan).get(id).is_some() {
            return Some(id.into());
        }
        if !ids::valid(id, "o") {
            return None;
        }
        let at = self.notices(chan).into_iter().find(|n| n.id == id)?.at;
        self.log(chan).messages().rev().find(|m| m.at <= at).map(|m| m.id.clone())
    }
}
