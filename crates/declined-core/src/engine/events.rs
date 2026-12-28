//! Rendez-vous d'un serveur.
//!
//! Un rendez-vous voyage à la suite de la ligne de son auteur (`SetNickname` sur soi) : toute version accepte cette
//! opération de tout membre, et le droit de le créer est vérifié par ceux qui savent le lire.

use declined_proto::extra::{Event, EventOp, MemberMore};

use super::bots::self_extra;
use super::state::*;
use crate::ids;
use crate::model::EventView;
use crate::server_state::{ServerOpKind, ServerState, EVENT_LENGTH};

/// Un rappel arrivé plus tard que ça après le début ne sert plus à rien.
const LATE: i64 = 30 * 60_000;

fn over(e: &Event, now: i64) -> bool {
    e.end.unwrap_or(e.start + EVENT_LENGTH) <= now
}

impl State {
    /// Ma ligne dans ce serveur, avec ce qui change.
    fn my_line(&mut self, server: &str, change: impl FnOnce(&mut MemberMore)) -> Res<String> {
        let me = self.me.clone();
        let m = self.spaces.get(server).filter(|s| !s.log.state().is_group).and_then(|s| s.log.state().members.get(&me)).cloned().ok_or(Fail::from("serveur introuvable"))?;
        let mut more = MemberMore { commands: m.commands.clone(), going: m.going.iter().cloned().collect(), event: None };
        change(&mut more);
        self.server_op_with(server, ServerOpKind::SetNickname { user: me, nickname: m.nickname.clone() }, self_extra(m.profile.as_ref(), more))
    }

    fn may_plan(&self, server: &str) -> Res<()> {
        let st = self.spaces.get(server).ok_or(Fail::from("serveur introuvable"))?.log.state();
        let ok = st.has(&self.me, crate::model::Permission::ManageServer) || st.has(&self.me, crate::model::Permission::ManageChannels);
        ok.then_some(()).ok_or("Il faut pouvoir gérer le serveur ou ses salons pour organiser un événement.".into())
    }

    /// `id` : celui à changer. Rend son identifiant.
    pub fn save_event(&mut self, server: &str, id: Option<String>, e: Event) -> Res<String> {
        self.may_plan(server)?;
        if e.end.is_some_and(|x| x <= e.start) || id.is_none() && e.start < now_ms() - 60_000 {
            return Err("Vérifie les dates : la fin vient après le début, et le début n'est pas passé.".into());
        }
        let event = Event { name: e.name.trim().into(), text: e.text.trim().into(), place: e.place.trim().into(), ..e };
        let op = match id.clone() {
            Some(id) => EventOp::Update { id, event: event.clone() },
            None => EventOp::Create(event.clone()),
        };
        let done = self.my_line(server, |m| m.event = Some(op))?;
        let id = id.unwrap_or_else(|| ids::child('v', &done));
        match self.spaces[server].log.state().events.get(&id) {
            Some(x) if x.event == event => Ok(id),
            _ => Err("Événement refusé : un nom de 100 caractères au plus, une description de 1000, et cent événements à venir par serveur.".into()),
        }
    }

    pub fn remove_event(&mut self, server: &str, id: &str) -> Res<()> {
        self.may_plan(server)?;
        self.my_line(server, |m| m.event = Some(EventOp::Remove { id: id.into() })).map(|_| ())
    }

    pub fn join_event(&mut self, server: &str, id: &str, on: bool) -> Res<()> {
        let st = self.spaces.get(server).ok_or(Fail::from("serveur introuvable"))?.log.state();
        if on && !st.events.contains_key(id) {
            return Err("Cet événement n'existe plus.".into());
        }
        // Les événements disparus sortent de ma ligne au passage.
        let alive: Vec<String> = st.events.keys().cloned().collect();
        self.my_line(server, |m| {
            m.going.retain(|e| e != id && alive.contains(e));
            if on {
                m.going.push(id.into());
            }
        })
        .map(|_| ())
    }

    pub fn view_events(&self, st: &ServerState) -> Vec<EventView> {
        let now = now_ms();
        let mut l: Vec<EventView> = st
            .events
            .values()
            .filter(|e| !over(&e.event, now))
            // Un rendez-vous dans un salon que je ne vois pas ne me dit rien.
            .filter(|e| e.event.channel.as_ref().is_none_or(|c| st.has_in(&self.me, c, crate::model::Permission::ViewChannel)))
            .map(|e| EventView {
                id: e.id.clone(),
                name: e.event.name.clone(),
                text: e.event.text.clone(),
                channel_id: e.event.channel.clone(),
                place: e.event.place.clone(),
                starts_at: e.event.start,
                ends_at: e.event.end,
                by_user_id: e.by.clone(),
                going_ids: st.members.values().filter(|m| m.going.contains(&e.id)).map(|m| m.user.clone()).collect(),
            })
            .collect();
        l.sort_by(|a, b| (a.starts_at, &a.id).cmp(&(b.starts_at, &b.id)));
        l
    }

    /// Prévient une fois, au début d'un événement où j'ai dit venir. Un rappel n'est jamais envoyé : chaque appli le fait.
    pub fn remind_events(&mut self, now: i64) {
        let due: Vec<(String, String, String, String)> = self
            .spaces
            .iter()
            .flat_map(|(sid, s)| {
                let st = s.log.state();
                let going = st.members.get(&self.me).map(|m| m.going.clone()).unwrap_or_default();
                st.events
                    .values()
                    .filter(|e| going.contains(&e.id) && e.event.start <= now && now < e.event.start + LATE)
                    .map(|e| (e.id.clone(), format!("{} commence", e.event.name), st.name.clone(), e.event.channel.clone().unwrap_or_else(|| sid.clone())))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (id, title, server, chan) in due {
            if self.store.get_record::<bool>("eventtold", &id).ok().flatten().is_none() {
                let _ = self.store.put_record("eventtold", &id, &true);
                self.alert(title, server, &chan);
            }
        }
    }
}
