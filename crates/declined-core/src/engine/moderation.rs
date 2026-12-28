//! Exclusions temporaires et journal des actions d'un serveur.
//!
//! **Exclusion.** Un message est refusé dans deux cas. Son auteur est exclu à l'heure où je le reçois,
//! quoi que disent la date et l'état du serveur qu'il annonce ; ou le message est daté d'une exclusion,
//! qui que ce soit qui l'apporte. Ce qui a été écrit avant n'est jamais effacé : si je ne l'avais pas
//! encore, une personne de confiance (qui gère les messages) peut me le transmettre tout de suite, les
//! autres après la fin de l'exclusion.
//!
//! **Journal.** Rien n'est enregistré pour lui : il se relit dans les opérations signées.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use declined_proto::wire::Scope;

use super::chat::day;
use super::state::*;
use crate::channel_log::{MsgOp, MsgOpKind};
use crate::model::*;
use crate::server_state::{ServerOp, ServerOpKind, ServerState, MAX_TIMEOUT_MS};

/// Suppressions à la suite, par la même personne, réunies en une ligne.
const GROUP_MS: i64 = 5 * 60_000;

/// Reste permis à une personne exclue : retirer ce qu'elle a elle-même mis.
fn takes_back(k: &MsgOpKind) -> bool {
    matches!(k, MsgOpKind::Delete { of: None, .. } | MsgOpKind::Unreact { .. })
}

fn duration(ms: i64) -> String {
    let s = (ms + 500) / 1000;
    let n = |v: i64, one: &str, many: &str| format!("{v} {}", if v > 1 { many } else { one });
    match s {
        0..60 => format!("{} s", s.max(1)),
        60..3600 => format!("{} min", (s + 30) / 60),
        3600..86_400 => format!("{} h", (s + 1800) / 3600),
        _ => n((s + 43_200) / 86_400, "jour", "jours"),
    }
}

impl State {
    // ------------------------------------------------------------ exclusion temporaire

    /// `seconds` : `None` lève l'exclusion.
    pub fn timeout_member(&mut self, space: &str, user: &str, seconds: Option<i64>) -> Res<()> {
        let until = match seconds {
            None => None,
            Some(s) if (1..=MAX_TIMEOUT_MS / 1000).contains(&s) => Some(now_ms() + s * 1000),
            _ => return Err("Une exclusion dure au plus 28 jours.".into()),
        };
        self.server_op(space, ServerOpKind::Timeout { user: user.into(), until })?;
        Ok(())
    }

    /// Avant d'écrire : suis-je exclu ici ?
    pub(super) fn check_timeout(&self, space: &str, kind: &MsgOpKind) -> Res<()> {
        let now = now_ms();
        match self.spaces.get(space).and_then(|s| s.log.state().timeout_until(&self.me, now)) {
            Some(t) if !takes_back(kind) => Err(Fail(format!("Tu es exclu temporairement de ce serveur (encore {}).", duration(t - now)))),
            _ => Ok(()),
        }
    }

    /// Faut-il refuser ce message reçu à cause d'une exclusion de son auteur ? `trusted` : transmis par
    /// quelqu'un d'autre, qui gère les messages.
    pub(super) fn silenced(&self, scope: &Scope, op: &MsgOp, trusted: bool) -> bool {
        let Some(st) = self.spaces.get(&scope.space).map(|s| s.log.state()) else { return false };
        !takes_back(&op.kind) && (st.during_timeout(&op.author, op.at, op.srv, trusted) || !trusted && st.timeout_until(&op.author, now_ms()).is_some())
    }

    /// Un message d'avant l'exclusion m'arrive trop tard pour être cru sur parole : une personne de
    /// confiance l'a peut-être.
    pub(super) fn ask_trusted(&mut self, scope: &Scope, op: &MsgOp) {
        let dated = self.spaces.get(&scope.space).is_none_or(|s| s.log.state().during_timeout(&op.author, op.at, op.srv, true));
        if dated {
            return;
        }
        let to = self.audience(&scope.chan).into_iter().find(|u| self.contacts.get(u).is_some_and(|c| c.online) && self.grants(u, &scope.chan).has(Permission::ManageMessages));
        if let Some(u) = to.filter(|u| self.may_ask(u, &format!("exclusion/{}", scope.chan))) {
            self.tell_have(&u, scope.clone(), vec![day(op.at)]);
        }
    }

    /// Réagit aux exclusions qui commencent (sortie du vocal) et à celles qui finissent (ce qui avait
    /// été refusé en attendant est redemandé).
    pub fn settle_timeouts(&mut self) {
        let now = now_ms();
        let on: BTreeSet<(String, Uid)> = self
            .spaces
            .iter()
            .flat_map(|(id, s)| {
                let st = s.log.state();
                st.timeouts.keys().filter(|u| st.timeout_until(u, now).is_some()).map(|u| (id.clone(), u.clone()))
            })
            .collect();
        if on == self.timed_out {
            return;
        }
        let old = std::mem::replace(&mut self.timed_out, on.clone());
        for (space, user) in on.difference(&old) {
            if *user == self.me {
                if self.voice.mine.as_ref().is_some_and(|m| m.space == *space) {
                    self.voice_leave();
                    self.toast("info", "Tu es exclu temporairement : tu as quitté le salon vocal.");
                }
                continue;
            }
            let rooms: Vec<String> = self.voice.rooms.iter().filter(|(c, r)| r.contains_key(user) && self.locate(c).is_some_and(|l| l.0 == *space)).map(|(c, _)| c.clone()).collect();
            for c in rooms {
                self.peer_left(user, &c);
            }
        }
        let over: BTreeSet<String> = old.difference(&on).map(|(s, _)| s.clone()).filter(|s| self.spaces.contains_key(s)).collect();
        for space in over {
            self.retry_refused(&space);
            self.emit_space(&space);
        }
    }

    fn retry_refused(&mut self, space: &str) {
        let chans: Vec<String> = self.refused.keys().filter(|c| self.locate(c).is_some_and(|l| l.0 == space)).cloned().collect();
        for chan in chans {
            let Some(m) = self.refused.get_mut(&chan) else { continue };
            let days: BTreeSet<u32> = m.values().filter(|r| !r.1).map(|r| r.0).collect();
            m.retain(|_, r| r.1);
            let scope = Scope { space: space.into(), chan: chan.clone() };
            let online: Vec<Uid> = self.audience(&chan).into_iter().filter(|u| self.contacts.get(u).is_some_and(|c| c.online)).take(5).collect();
            for u in online {
                self.tell_have(&u, scope.clone(), days.iter().copied().collect());
            }
        }
    }

    // ------------------------------------------------------------ journal des actions

    /// Page du journal, du plus récent au plus ancien. `before` : dernière ligne déjà reçue.
    pub fn audit_log(&mut self, space: &str, user: Option<&str>, action: Option<&str>, before: Option<&str>, limit: usize) -> Res<AuditPage> {
        let st = self.spaces.get(space).map(|s| s.log.state()).filter(|s| !s.is_group && !self.is_hidden(space)).ok_or(Fail::from("serveur introuvable"))?;
        if !st.has(&self.me, Permission::ViewAuditLog) {
            return Err("Tu n'as pas la permission de voir le journal des actions.".into());
        }
        let mut all = if action == Some("message_delete") { Vec::new() } else { self.audit_server(space) };
        if action.is_none_or(|a| a == "message_delete") {
            all.extend(self.audit_messages(space));
        }
        all.retain(|(_, e)| user.is_none_or(|u| u == e.user_id) && action.is_none_or(|a| a == e.action));
        all.sort_by(|a, b| (b.0, &b.1.id).cmp(&(a.0, &a.1.id)));
        let from = match before {
            None => 0,
            Some(b) => all.iter().position(|(_, e)| e.id == b).map_or(all.len(), |i| i + 1),
        };
        let limit = limit.clamp(1, 100);
        let has_more = all.len() > from + limit;
        Ok(AuditPage { entries: all.into_iter().skip(from).take(limit).map(|x| x.1).collect(), has_more })
    }

    /// Chaque ligne avec son rang : (date, horloge). Une opération antidatée reste après celles
    /// qu'elle connaissait.
    fn audit_server(&self, space: &str) -> Vec<((i64, u64), AuditEntry)> {
        let log = &self.spaces[space].log;
        let (now_st, now) = (log.state(), now_ms());
        let all = now_st.has(&self.me, Permission::Administrator);
        let mut dates: HashMap<String, i64> = HashMap::new();
        // Salon supprimé : le voyais-je juste avant ?
        let mut seen: BTreeMap<String, bool> = BTreeMap::new();
        let rows = log.walk(|op, st| {
            let at = op.parents.iter().filter_map(|p| dates.get(p).copied()).fold(op.at.min(now), i64::max);
            dates.insert(op.id.clone(), at);
            if let ServerOpKind::DeleteChannel { id } = &op.kind {
                seen.insert(id.clone(), st.has_in(&self.me, id, Permission::ViewChannel));
            }
            let (chan, action, target_id, target_name, details) = self.describe(op, st)?;
            Some((chan, ((at, op.lamport), AuditEntry { id: op.id.clone(), at: op.at.min(now), user_id: op.author.clone(), action: action.into(), target_id, target_name, details })))
        });
        let visible = |c: &String| all || now_st.has_in(&self.me, c, Permission::ViewChannel) || !now_st.channels.contains_key(c) && seen.get(c) == Some(&true);
        rows.into_iter().filter(|(c, _)| c.as_ref().is_none_or(visible)).map(|x| x.1).collect()
    }

    fn audit_messages(&mut self, space: &str) -> Vec<((i64, u64), AuditEntry)> {
        let st = self.spaces[space].log.state();
        let mut chans: Vec<(String, String)> = Vec::new();
        for (c, r) in self.chans.iter().filter(|(_, r)| r.space == space) {
            let parent = r.parent.as_ref().unwrap_or(c);
            if let Some(ch) = st.channels.get(parent).filter(|_| st.has_in(&self.me, parent, Permission::ViewChannel)) {
                chans.push((c.clone(), if r.parent.is_some() { format!("Fil dans #{}", ch.name) } else { format!("Salon : #{}", ch.name) }));
            }
        }
        let now = now_ms();
        let mut out = Vec::new();
        for (chan, place) in chans {
            let mut dels: Vec<(i64, String, Uid, Uid)> = self.log(&chan).moderated().map(|(o, of)| (o.at.min(now), o.id.clone(), o.author.clone(), of.clone())).collect();
            dels.sort();
            let mut groups: Vec<(i64, u32, (i64, String, Uid, Uid))> = Vec::new();
            for d in dels {
                match groups.iter_mut().rev().find(|g| g.2 .2 == d.2 && g.2 .3 == d.3).filter(|g| d.0 - g.0 <= GROUP_MS) {
                    Some(g) => (g.0, g.1) = (d.0, g.1 + 1),
                    None => groups.push((d.0, 1, d)),
                }
            }
            for (at, n, (_, id, by, of)) in groups {
                let details = if n > 1 { vec![place.clone(), format!("{n} messages")] } else { vec![place.clone()] };
                out.push(((at, 0), AuditEntry { id, at, user_id: by, action: "message_delete".into(), target_name: Some(self.name_of(&of)), target_id: Some(of), details }));
            }
        }
        out
    }

    /// (salon concerné, action, cible, nom de la cible, détails). `None` : rien à montrer.
    #[allow(clippy::type_complexity)]
    fn describe(&self, op: &ServerOp, st: &ServerState) -> Option<(Option<String>, &'static str, Option<String>, Option<String>, Vec<String>)> {
        use ServerOpKind::*;
        let mut d: Vec<String> = Vec::new();
        let text = |s: &str| if s.trim().is_empty() { "aucun".to_string() } else { s.trim().chars().take(120).collect() };
        let change = |d: &mut Vec<String>, what: &str, old: String, new: String| {
            if old != new {
                d.push(format!("{what} : {old} → {new}"));
            }
        };
        let person = |u: &str| st.members.get(u).and_then(|m| m.nickname.clone()).unwrap_or_else(|| self.name_of(u));
        let role = |id: &str| if id == st.id { "@everyone".to_string() } else { st.roles.iter().find(|r| r.id == id).map_or("rôle supprimé".into(), |r| r.name.clone()) };
        let on_user = |a: &'static str, u: &str, d: Vec<String>| Some((None, a, Some(u.to_string()), Some(person(u)), d));
        let on = |a: &'static str, id: &str, name: String, d: Vec<String>| Some((None, a, Some(id.to_string()), Some(name), d));
        let yes = |b: bool| if b { "oui".to_string() } else { "non".to_string() };
        let time = |s: u64| if s == 0 { "aucun".to_string() } else { duration(s as i64 * 1000) };

        match &op.kind {
            UpdateServer { name, description, icon_blob, banner_blob, allow_unofficial_clients } => {
                name.iter().for_each(|n| change(&mut d, "Nom", st.name.clone(), n.trim().into()));
                description.iter().for_each(|n| change(&mut d, "Description", text(&st.description), text(n)));
                for (what, new, old) in [("Icône", icon_blob, &st.icon_blob), ("Bannière", banner_blob, &st.banner_blob)] {
                    if let Some(new) = new.as_ref().filter(|n| *n != old) {
                        d.push(format!("{what} {}", if new.is_some() { "changée" } else { "retirée" }));
                    }
                }
                allow_unofficial_clients.iter().for_each(|u| change(&mut d, "Versions non officielles acceptées", yes(st.allow_unofficial_clients), yes(*u)));
                let more = declined_proto::extra::read::<declined_proto::extra::ServerExtra>(&op.extra).unwrap_or_default();
                if let Some(h) = more.hook {
                    use declined_proto::extra::HookOp;
                    let known = |id: &String| st.hooks.get(id).filter(|w| !w.removed);
                    let place = |c: &String| st.channels.get(c).map(|c| format!("#{}", c.name)).unwrap_or_default();
                    return match h {
                        HookOp::Create { channel, name, .. } => {
                            d.push(format!("Salon : {}", place(&channel)));
                            on("webhook_create", &crate::ids::child('w', &op.id), name, d)
                        }
                        HookOp::Update { id, channel, name, avatar, everyone } => {
                            let w = known(&id)?;
                            change(&mut d, "Nom", w.name.clone(), name);
                            change(&mut d, "Salon", place(&w.channel), place(&channel));
                            change(&mut d, "Peut prévenir tout le monde", yes(w.everyone), yes(everyone));
                            if w.avatar != avatar.map(hex::encode) {
                                d.push("Photo changée".into());
                            }
                            if d.is_empty() { None } else { on("webhook_update", &id, w.name.clone(), d) }
                        }
                        HookOp::Remove { id } => on("webhook_delete", &id, known(&id)?.name.clone(), d),
                    };
                }
                (!d.is_empty()).then_some((None, "server_update", None, None, d))
            }
            TransferOwnership { to } => on_user("owner_transfer", to, d),
            CreateRole { name } => on("role_create", &crate::ids::child('r', &op.id), name.trim().into(), d),
            UpdateRole { id, name, color, hoist, mentionable, permissions } => {
                let everyone = *id == st.id;
                let r = st.roles.iter().find(|r| r.id == *id);
                if let Some(r) = r {
                    name.iter().for_each(|n| change(&mut d, "Nom", r.name.clone(), n.trim().into()));
                    color.iter().for_each(|c| change(&mut d, "Couleur", r.color.clone().unwrap_or("aucune".into()), c.clone().unwrap_or("aucune".into())));
                    hoist.iter().for_each(|v| change(&mut d, "Affiché séparément", yes(r.hoist), yes(*v)));
                    mentionable.iter().for_each(|v| change(&mut d, "Mentionnable par tous", yes(r.mentionable), yes(*v)));
                }
                if let Some(p) = permissions {
                    let old = if everyone { st.everyone_permissions } else { r?.permissions };
                    d.extend(perms_line("Permissions accordées", p & !old));
                    d.extend(perms_line("Permissions retirées", old & !p));
                }
                let shown = r.map_or("@everyone".into(), |r| r.name.clone());
                if d.is_empty() { None } else { on("role_update", id, shown, d) }
            }
            DeleteRole { id } => on("role_delete", id, role(id), d),
            ReorderRoles { .. } => Some((None, "role_reorder", None, None, d)),
            CreateCategory { name } => on("category_create", &crate::ids::child('k', &op.id), name.trim().into(), d),
            UpdateCategory { id, name } => {
                let old = st.categories.get(id)?.name.clone();
                change(&mut d, "Nom", old.clone(), name.trim().into());
                if d.is_empty() { None } else { on("category_update", id, old, d) }
            }
            DeleteCategory { id } => on("category_delete", id, st.categories.get(id)?.name.clone(), d),
            CreateChannel { name, kind, category_id, private } => {
                let id = crate::ids::child('c', &op.id);
                d.push(format!("Type : {}", if *kind == ChannelKind::Text { "textuel" } else { "vocal" }));
                if let Some(c) = category_id.as_ref().and_then(|c| st.categories.get(c)) {
                    d.push(format!("Catégorie : {}", c.name));
                }
                if *private {
                    d.push("Salon privé".into());
                }
                let name = if *kind == ChannelKind::Text { crate::server_state::normalize_text_channel(name) } else { name.trim().into() };
                Some((Some(id.clone()), "channel_create", Some(id), Some(name), d))
            }
            UpdateChannel { id, name, topic, ephemeral_seconds, slowmode_seconds, user_limit, overwrites } => {
                let c = st.channels.get(id)?;
                name.iter().for_each(|n| change(&mut d, "Nom", c.name.clone(), if c.kind == ChannelKind::Text { crate::server_state::normalize_text_channel(n) } else { n.trim().into() }));
                topic.iter().for_each(|t| change(&mut d, "Sujet", text(&c.topic), text(t)));
                ephemeral_seconds.iter().for_each(|e| change(&mut d, "Messages éphémères", time(c.ephemeral_seconds.unwrap_or(0)), time(e.unwrap_or(0))));
                slowmode_seconds.iter().for_each(|s| change(&mut d, "Mode lent", time(c.slowmode_seconds.into()), time((*s).into())));
                user_limit.iter().for_each(|u| {
                    let n = |v: u32| if v == 0 { "aucune".to_string() } else { v.to_string() };
                    change(&mut d, "Limite de personnes", n(c.user_limit), n(*u));
                });
                if let Some(new) = overwrites {
                    let mut who: Vec<(bool, &String)> = new.iter().chain(&c.overwrites).map(|o| (o.is_role, &o.target)).collect();
                    who.sort();
                    who.dedup();
                    for (is_role, t) in who {
                        let bits = |v: &[crate::server_state::WireOverwrite]| v.iter().find(|o| o.is_role == is_role && o.target == *t).map_or((0, 0), |o| (o.allow, o.deny));
                        let ((a0, d0), (a1, d1)) = (bits(&c.overwrites), bits(new));
                        let name = if is_role { role(t) } else { person(t) };
                        d.extend(perms_line(&format!("{name}, autorisé"), a1 & !a0));
                        d.extend(perms_line(&format!("{name}, refusé"), d1 & !d0));
                        d.extend(perms_line(&format!("{name}, remis par défaut"), (a0 | d0) & !(a1 | d1)));
                    }
                }
                (!d.is_empty()).then(|| (Some(id.clone()), "channel_update", Some(id.clone()), Some(c.name.clone()), d))
            }
            DeleteChannel { id } => Some((Some(id.clone()), "channel_delete", Some(id.clone()), Some(st.channels.get(id)?.name.clone()), d)),
            MoveChannel { id, category_id, .. } => {
                // Un simple changement de place en décale d'autres : seule la catégorie compte.
                let c = st.channels.get(id)?;
                let cat = |c: &Option<String>| c.as_ref().and_then(|c| st.categories.get(c)).map_or("aucune".to_string(), |c| c.name.clone());
                if c.category_id == *category_id {
                    return None;
                }
                change(&mut d, "Catégorie", cat(&c.category_id), cat(category_id));
                Some((Some(id.clone()), "channel_update", Some(id.clone()), Some(c.name.clone()), d))
            }
            AddMember { user, .. } => on_user("member_add", user, d),
            SetMemberRoles { user, roles } => {
                let old = &st.members.get(user)?.roles;
                let new: BTreeSet<String> = roles.iter().cloned().collect();
                for (what, l) in [("Rôles ajoutés", new.difference(old).collect::<Vec<_>>()), ("Rôles retirés", old.difference(&new).collect())] {
                    if !l.is_empty() {
                        d.push(format!("{what} : {}", l.into_iter().map(|r| role(r)).collect::<Vec<_>>().join(", ")));
                    }
                }
                if d.is_empty() { None } else { on_user("member_roles", user, d) }
            }
            SetNickname { user, nickname } => {
                let old = st.members.get(user)?.nickname.clone().unwrap_or_default();
                change(&mut d, "Pseudo", text(&old), text(nickname.as_deref().unwrap_or_default()));
                // Changement de profil seul : le pseudo est repris tel quel, rien à noter.
                if d.is_empty() { None } else { Some((None, "member_nickname", Some(user.clone()), Some(self.name_of(user)), d)) }
            }
            Kick { user, reason } => {
                if !reason.trim().is_empty() {
                    d.push(format!("Raison : {}", reason.trim()));
                }
                on_user("member_kick", user, d)
            }
            Ban { user, reason } => {
                if !reason.trim().is_empty() {
                    d.push(format!("Raison : {}", reason.trim()));
                }
                on_user("member_ban", user, d)
            }
            Unban { user } => on_user("member_unban", user, d),
            Timeout { user, until: Some(t) } => {
                d.push(format!("Durée : {}", duration(t - op.at)));
                on_user("member_timeout", user, d)
            }
            Timeout { user, until: None } => on_user("member_timeout_end", user, d),
            CreateEmoji { name, .. } => {
                let sticker = declined_proto::extra::read::<declined_proto::extra::EmojiExtra>(&op.extra).and_then(|x| x.sticker);
                let (what, name) = sticker.map_or(("emoji_create", name.clone()), |s| ("sticker_create", s.name));
                on(what, &crate::ids::child('e', &op.id), name, d)
            }
            RenameEmoji { id, name } => {
                let old = st.emojis.get(id)?.name.clone();
                change(&mut d, "Nom", old.clone(), name.clone());
                if d.is_empty() { None } else { on("emoji_update", id, old, d) }
            }
            DeleteEmoji { id } => {
                let e = st.emojis.get(id)?;
                let (what, name) = e.sticker.clone().map_or(("emoji_delete", e.name.clone()), |s| ("sticker_delete", s));
                on(what, id, name, d)
            }
            CreateSound { name, .. } => on("sound_create", &crate::ids::child('n', &op.id), name.trim().into(), d),
            DeleteSound { id } => on("sound_delete", id, st.sounds.get(id)?.name.clone(), d),
            CreateServer { .. } | CreateGroup { .. } | DeleteServer | Leave | MoveCategory { .. } => None,
        }
    }
}

fn perms_line(what: &str, bits: u64) -> Option<String> {
    let l: Vec<&str> = perms_to_vec(bits).into_iter().map(perm_label).collect();
    (!l.is_empty()).then(|| format!("{what} : {}", l.join(", ")))
}

/// Mêmes noms que dans l'interface (`util/permissions.ts`).
fn perm_label(p: Permission) -> &'static str {
    use Permission::*;
    match p {
        Administrator => "Administrateur",
        ViewChannel => "Voir les salons",
        ManageChannels => "Gérer les salons",
        ManageRoles => "Gérer les rôles",
        ManageExpressions => "Gérer les émojis et les sons",
        ManageServer => "Gérer le serveur",
        CreateInvite => "Créer une invitation",
        ChangeNickname => "Changer le pseudo",
        ManageNicknames => "Gérer les pseudos",
        KickMembers => "Expulser des membres",
        BanMembers => "Bannir des membres",
        SendMessages => "Envoyer des messages",
        SendInThreads => "Envoyer des messages dans les fils",
        CreateThreads => "Créer des fils",
        AttachFiles => "Joindre des fichiers",
        AddReactions => "Ajouter des réactions",
        UseExternalEmojis => "Utiliser des émojis externes",
        MentionEveryone => "Mentionner @everyone et tous les rôles",
        ManageMessages => "Gérer les messages",
        PinMessages => "Épingler des messages",
        ManageThreads => "Gérer les fils",
        ReadHistory => "Voir les anciens messages",
        Connect => "Se connecter",
        Speak => "Parler",
        Video => "Vidéo",
        MuteMembers => "Rendre les membres muets",
        DeafenMembers => "Mettre des membres en sourdine",
        MoveMembers => "Déplacer des membres",
        PrioritySpeaker => "Voix prioritaire",
        AllowUnofficialClients => "Utiliser une version non officielle",
        ModerateMembers => "Exclure temporairement des membres",
        ViewAuditLog => "Voir le journal des actions",
    }
}
