//! Traduction de l'état interne vers ce que l'interface affiche.

use declined_proto::extra::{hex_colour, CardExtra};
use declined_proto::wire::{AssetHash, Style};

use super::state::*;
use crate::model::*;

/// Adresse locale servie par la coque (jamais Internet).
pub const BLOB_BASE: &str = "http://declined.localhost";

pub fn asset_ref(h: &AssetHash) -> BlobRef {
    let id = hex::encode(h);
    BlobRef { url: format!("{BLOB_BASE}/a/{id}"), id, mime: "image/*".into(), width: None, height: None }
}

fn hex_ref(h: &str) -> Option<BlobRef> {
    Some(asset_ref(&hex::decode(h).ok()?.try_into().ok()?))
}

pub fn webhook(w: &crate::server_state::HookState) -> Webhook {
    Webhook { id: w.id.clone(), channel_id: w.channel.clone(), name: w.name.clone(), avatar: w.avatar.as_deref().and_then(hex_ref), everyone: w.everyone, owner_id: w.owner.clone(), created_at: w.created_at }
}

impl State {
    fn style(&self, s: &Style, x: &CardExtra, hide_name: bool) -> ProfileStyle {
        let mut custom = std::collections::BTreeMap::new();
        for d in [&s.avatar_frame, &s.profile_effect, &s.nameplate, &s.banner].into_iter().flatten() {
            if let Some(h) = d.strip_prefix("custom:") {
                if let Some(r) = hex_ref(h).filter(|r| hex::decode(&r.id).ok().and_then(|b| b.try_into().ok()).is_some_and(|b: AssetHash| self.assets.contains(&b))) {
                    custom.insert(h.to_string(), r);
                }
            }
        }
        ProfileStyle {
            avatar_frame: s.avatar_frame.clone(),
            profile_effect: s.profile_effect.clone(),
            nameplate: s.nameplate.clone(),
            name_style: s.name_style.clone().filter(|_| !hide_name),
            name_look: x.name.as_ref().filter(|_| !hide_name).map(|n| NameLookView { font: n.font, effect: n.effect, colors: n.colors.iter().map(hex_colour).collect() }),
            theme: x.theme.map(|t| t.map(|c| hex_colour(&c))),
            banner: s.banner.clone(),
            custom,
        }
    }

    /// Avatar ou bannière : « #anim » dit à l'interface qu'elle bouge (le protocole local n'en tient pas compte).
    fn portrait(&self, h: &AssetHash) -> BlobRef {
        let mut r = asset_ref(h);
        if self.animated.contains(h) {
            r.url.push_str("#anim");
        }
        r
    }

    fn have(&self, h: &Option<AssetHash>) -> Option<BlobRef> {
        h.as_ref().filter(|h| self.assets.contains(*h)).map(|h| self.portrait(h))
    }

    pub fn view_me(&self) -> Me {
        let p = &self.profile;
        Me {
            user_id: self.me.clone(),
            username: p.username.clone(),
            tag: tag_of(&self.me),
            display_name: p.display_name.clone(),
            avatar: self.have(&p.avatar),
            banner: self.have(&p.banner),
            banner_color: p.banner_color.clone(),
            bio: p.bio.clone(),
            pronouns: p.pronouns.clone(),
            status: self.status,
            custom_status: self.custom.clone(),
            fingerprint: self.fingerprint().to_string(),
            style: self.style(&p.style, &self.my_extra, false),
            created_at: self.created_at,
        }
    }

    pub fn view_user(&self, uid: &str) -> Option<User> {
        let c = self.contacts.get(uid)?;
        let p = &c.card.profile;
        Some(User {
            user_id: uid.into(),
            username: p.username.clone(),
            tag: tag_of(uid),
            homonym: self.homonym(uid),
            display_name: p.display_name.clone(),
            avatar: self.have(&p.avatar),
            banner: self.have(&p.banner),
            banner_color: p.banner_color.clone(),
            bio: p.bio.clone(),
            pronouns: p.pronouns.clone(),
            status: if !c.online || c.status == Status::Invisible { Status::Offline } else { c.status },
            custom_status: c.custom.clone().filter(|s| c.online && c.status != Status::Invisible && s.expires_at.is_none_or(|e| e > now_ms())),
            relationship: c.rec.rel,
            note: c.rec.note.clone(),
            since: c.rec.since,
            official: c.rec.official,
            recording_detected: c.recording,
            key_changed: c.rec.key_changed,
            verified: self.verified(uid),
            ghost: c.ghost && c.online,
            style: self.style(&p.style, &c.extra, self.settings.hide_name_styles),
        })
    }

    /// Quelqu'un d'autre que je connais (ou moi) porte-t-il le même nom ?
    pub fn homonym(&self, uid: &str) -> bool {
        let Some(c) = self.contacts.get(uid) else { return false };
        let same = |p: &declined_proto::wire::Profile| {
            // Accents, casse et lettres presque identiques : « A1ice » ressemble à « Alice ».
            let n = |s: &str| -> String {
                let s = s.trim().to_lowercase();
                s.chars().filter(|c| c.is_alphanumeric()).map(|c| match c { '1' | 'l' | 'і' | 'ı' => 'i', '0' | 'о' => 'o', 'а' => 'a', 'е' => 'e', 'с' => 'c', 'р' => 'p', 'ѕ' | '5' => 's', c => c }).collect()
            };
            n(&p.username) == n(&c.card.profile.username) || n(&p.display_name) == n(&c.card.profile.display_name)
        };
        same(&self.profile) || self.contacts.iter().any(|(u, o)| u != uid && !o.transient && o.card.revision > 0 && same(&o.card.profile))
    }

    pub fn name_of(&self, uid: &str) -> String {
        if uid == self.me {
            return self.profile.display_name.clone();
        }
        self.contacts.get(uid).map(|c| c.card.profile.display_name.clone()).unwrap_or_else(|| "Quelqu'un".into())
    }

    pub fn view_dm(&self, id: &str) -> Option<DmChannel> {
        let r = self.chans.get(id).cloned().unwrap_or_default();
        if let Some(d) = self.dms.get(id) {
            return d.open.then(|| DmChannel {
                id: id.into(),
                kind: DmKind::Dm,
                member_ids: vec![d.peer.clone()],
                name: None,
                icon: None,
                owner_id: None,
                last_message_at: r.last_at,
                unread: r.unread > 0,
                mention_count: r.mentions,
                ephemeral_seconds: d.ephemeral,
                is_request: d.request,
                last_read_message_id: r.read_id.clone(),
                hidden: self.hidden.contains(id),
            as_identity: self.persona.then(|| self.profile.display_name.clone()),
            });
        }
        let st = self.spaces.get(id)?.log.state();
        st.is_group.then(|| DmChannel {
            id: id.into(),
            kind: DmKind::GroupDm,
            member_ids: st.members.keys().cloned().collect(),
            name: Some(st.name.clone()).filter(|n| !n.is_empty()),
            icon: st.icon_blob.as_deref().and_then(hex_ref),
            owner_id: Some(st.owner.clone()),
            last_message_at: r.last_at,
            unread: r.unread > 0,
            mention_count: r.mentions,
            ephemeral_seconds: st.channels.get(id).and_then(|c| c.ephemeral_seconds),
            is_request: false,
            last_read_message_id: r.read_id,
            hidden: self.hidden.contains(id),
            as_identity: self.persona.then(|| self.profile.display_name.clone()),
        })
    }

    pub fn view_server(&self, id: &str) -> Option<Server> {
        let sp = self.spaces.get(id)?;
        let st = sp.log.state();
        if st.is_group || st.owner.is_empty() {
            return None;
        }
        let perms = st.base_permissions(&self.me);
        let now = now_ms();
        let mut roles = vec![Role {
            id: id.into(),
            name: "@everyone".into(),
            color: None,
            color2: None,
            hoist: false,
            mentionable: false,
            position: 0,
            permissions: perms_to_vec(st.everyone_permissions),
        }];
        let n = st.roles.len() as i32;
        roles.extend(st.roles.iter().enumerate().map(|(i, r)| Role {
            id: r.id.clone(),
            name: r.name.clone(),
            color: r.color.clone(),
            color2: r.color2.as_ref().map(declined_proto::extra::hex_colour),
            hoist: r.hoist,
            mentionable: r.mentionable,
            position: n - i as i32,
            permissions: perms_to_vec(r.permissions),
        }));
        let all_muted = sp.rec.muted.contains(id);
        let mut channels: Vec<Channel> = st
            .channels
            .values()
            .filter(|c| st.has_in(&self.me, &c.id, Permission::ViewChannel))
            .map(|c| {
                let r = self.chans.get(&c.id).cloned().unwrap_or_default();
                let muted = sp.rec.muted.contains(&c.id);
                Channel {
                    id: c.id.clone(),
                    server_id: id.into(),
                    category_id: c.category_id.clone(),
                    kind: c.kind,
                    name: c.name.clone(),
                    topic: c.topic.clone(),
                    position: c.position,
                    private: c.private,
                    overwrites: c
                        .overwrites
                        .iter()
                        .map(|o| PermissionOverwrite {
                            target_id: o.target.clone(),
                            target_kind: if o.is_role { OverwriteTarget::Role } else { OverwriteTarget::Member },
                            allow: perms_to_vec(o.allow),
                            deny: perms_to_vec(o.deny),
                        })
                        .collect(),
                    ephemeral_seconds: c.ephemeral_seconds,
                    slowmode_seconds: c.slowmode_seconds,
                    user_limit: c.user_limit,
                    unread: r.unread > 0 && !muted && !all_muted,
                    mention_count: r.mentions,
                    muted,
                    muted_until: self.mute_until.get(&c.id).copied(),
                    last_read_message_id: r.read_id,
                    my_permissions: perms_to_vec(st.channel_permissions(&self.me, &c.id)),
                    forum: c.forum,
                    forum_tags: c.tags.iter().map(|t| ForumTagView { id: t.id, name: t.name.clone() }).collect(),
                }
            })
            .collect();
        channels.sort_by(|a, b| (a.position, &a.id).cmp(&(b.position, &b.id)));
        let mut categories: Vec<Category> = st
            .categories
            .values()
            .map(|c| Category { id: c.id.clone(), server_id: id.into(), name: c.name.clone(), position: c.position, collapsed: sp.rec.collapsed.contains(&c.id) })
            .collect();
        categories.sort_by(|a, b| (a.position, &a.id).cmp(&(b.position, &b.id)));
        Some(Server {
            id: id.into(),
            name: st.name.clone(),
            icon: st.icon_blob.as_deref().and_then(hex_ref),
            banner: st.banner_blob.as_deref().and_then(hex_ref),
            description: st.description.clone(),
            owner_id: st.owner.clone(),
            unread: channels.iter().any(|c| c.unread),
            mention_count: channels.iter().map(|c| c.mention_count).sum(),
            roles,
            categories,
            channels,
            members: st
                .members
                .values()
                .map(|m| {
                    let own = m.profile.as_ref();
                    let image = |h: &Option<String>| h.as_deref().and_then(|h| hex::decode(h).ok()?.try_into().ok()).filter(|b: &AssetHash| self.assets.contains(b)).map(|b| self.portrait(&b));
                    Member {
                        server_id: id.into(),
                        user_id: m.user.clone(),
                        nickname: m.nickname.clone().or_else(|| (self.persona && m.user == self.me).then(|| self.profile.display_name.clone())),
                        role_ids: m.roles.iter().cloned().collect(),
                        joined_at: m.joined_at,
                        avatar: own.and_then(|p| image(&p.avatar)),
                        banner: own.and_then(|p| image(&p.banner)),
                        bio: own.and_then(|p| p.bio.clone()),
                        theme: own.and_then(|p| p.theme).map(|t| t.map(|c| hex_colour(&c))),
                        timeout_until: st.timeout_until(&m.user, now),
                    }
                })
                .collect(),
            stickers: st
                .emojis
                .values()
                .filter_map(|e| Some(ServerSticker { id: e.id.clone(), server_id: id.into(), name: e.sticker.clone()?, image: hex_ref(&e.blob)?, animated: e.animated, created_by: e.created_by.clone() }))
                .collect(),
            emojis: st
                .emojis
                .values()
                .filter(|e| e.sticker.is_none())
                .filter_map(|e| Some(CustomEmoji { id: e.id.clone(), server_id: id.into(), name: e.name.clone(), image: hex_ref(&e.blob)?, animated: e.animated, created_by: e.created_by.clone() }))
                .collect(),
            sounds: st
                .sounds
                .values()
                .map(|s| ServerSound {
                    id: s.id.clone(),
                    server_id: id.into(),
                    name: s.name.clone(),
                    audio: hex_ref(&s.blob).filter(|_| hex::decode(&s.blob).ok().and_then(|b| b.try_into().ok()).is_some_and(|b: AssetHash| self.assets.contains(&b))).map(|r| BlobRef { mime: "audio/ogg".into(), ..r }),
                    emoji: s.emoji.clone(),
                    volume: s.volume,
                    created_by: s.created_by.clone(),
                    created_at: s.created_at,
                })
                .collect(),
            webhooks: if st.has(&self.me, Permission::ManageServer) {
                st.live_hooks().map(webhook).collect()
            } else {
                Vec::new()
            },
            bots: st
                .bots
                .iter()
                .filter(|(u, _)| st.is_member(u))
                .map(|(u, b)| BotView { user_id: u.clone(), owner_id: b.owner.clone(), read_channel_ids: b.read.iter().cloned().collect(), reading_ids: st.channels.keys().filter(|c| st.bot_reads(u, c)).cloned().collect(), voice: b.voice, read_own: b.own, read_all: b.all, rules: b.rules.iter().map(|r| BotRuleView { command: r.command.clone(), off: r.off, role_ids: r.roles.clone(), channel_ids: r.channels.clone() }).collect(), added_at: b.added_at, commands: st.members[u].commands.as_deref().and_then(crate::rich::commands).unwrap_or_default() })
                .collect(),
            events: self.view_events(st),
            allow_unofficial_clients: st.allow_unofficial_clients,
            hidden: self.hidden.contains(id),
            separate_identity: self.persona,
            muted: all_muted,
            muted_until: self.mute_until.get(id).copied(),
            position: sp.rec.position,
            my_permissions: perms_to_vec(perms),
        })
    }

    pub fn view_thread(&mut self, id: &str) -> Option<Thread> {
        let r = self.chans.get(id)?.clone();
        let parent = r.parent?;
        let t = self.log(&parent).threads.get(id)?.clone();
        let mut members: std::collections::BTreeSet<Uid> = self.log(id).messages().map(|m| m.author.clone()).collect();
        members.insert(t.owner.clone());
        if r.joined {
            members.insert(self.me.clone());
        }
        Some(Thread {
            id: id.into(),
            parent_channel_id: parent,
            root_message_id: t.root.unwrap_or_default(),
            name: t.name,
            owner_id: t.owner,
            archived: t.archived,
            message_count: r.messages,
            member_ids: members.into_iter().collect(),
            last_message_at: r.last_at,
            created_at: t.created_at,
        })
    }

    pub fn view_message(&mut self, chan: &str, id: &str) -> Option<Message> {
        let m = self.log(chan).get(id)?.clone();
        let reply_to = m.reply_to.as_ref().map(|r| match self.log(chan).get(r) {
            Some(o) => ReplyRef {
                message_id: r.clone(),
                author_id: o.author.clone(),
                excerpt: if o.once { "Message à lecture unique".into() } else if o.sticker.is_some() { "Autocollant".into() } else if let Some(p) = &o.poll { format!("Sondage : {}", p.spec.question).chars().take(140).collect() } else if o.attachments.iter().any(|a| a.voice.is_some()) { "Message vocal".into() } else if o.content.is_empty() && !o.attachments.is_empty() { "Pièce jointe".into() } else { o.content.chars().take(140).collect() },
                deleted: false,
            },
            None => ReplyRef { message_id: r.clone(), author_id: String::new(), excerpt: String::new(), deleted: true },
        });
        let mine = m.author == self.me;
        // Seul un webhook connu du serveur, porté par cet auteur, change ce qui s'affiche.
        let webhook = m.hook.as_ref().and_then(|h| {
            let (space, _) = self.locate(chan)?;
            if space.starts_with(['d', 'g']) {
                // Sans liste commune, le message se présente lui-même. L'étiquette « Webhook » et l'auteur restent.
                return Some(WebhookTag { id: h.id.clone(), name: h.name.clone()?, avatar: h.avatar.filter(|a| self.assets.contains(a)).map(|a| asset_ref(&a)) });
            }
            let w = self.spaces.get(&space)?.log.state().hook_of(&h.id, &m.author)?;
            Some(WebhookTag { id: w.id.clone(), name: h.name.clone().unwrap_or_else(|| w.name.clone()), avatar: w.avatar.as_deref().and_then(hex_ref) })
        });
        let rich = self.view_rich(&m, webhook.is_some());
        let read_by: Vec<Id> = if mine {
            self.read_by.get(chan).map(|r| r.iter().filter(|(_, at)| **at >= m.at).map(|(u, _)| u.clone()).collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let delivery = if !mine {
            DeliveryState::Delivered
        } else if !read_by.is_empty() {
            DeliveryState::Read
        } else {
            self.delivered.get(id).copied().unwrap_or_else(|| if self.is_pending(id) { DeliveryState::Sending } else { DeliveryState::Sent })
        };
        Some(Message {
            id: id.into(),
            channel_id: chan.into(),
            thread_id: m.thread_id.clone(),
            author_id: m.author.clone(),
            kind: if m.call.is_some() { MessageKind::Call } else { MessageKind::Default },
            once: m.once.then(|| if m.opened() { "opened" } else { "sealed" }.into()),
            content: if m.once { String::new() } else { m.content.clone() },
            created_at: m.at,
            edited_at: m.edited_at,
            reply_to,
            attachments: m.attachments.iter().filter(|_| !m.once).map(|a| self.view_attachment(a, chan, id)).collect(),
            reactions: m
                .reactions
                .iter()
                .map(|(e, u, big)| Reaction { emoji: e.clone(), count: u.len() as u32, me: u.contains(&self.me), user_ids: u.iter().cloned().collect(), super_ids: big.iter().cloned().collect() })
                .collect(),
            pinned: m.pinned,
            mentions_me: !mine && (m.mentions.contains(&self.me) || m.mention_everyone),
            mention_everyone: m.mention_everyone,
            call_info: m.call.map(|(d, p)| CallInfo { duration_ms: d, missed: d.is_none(), participant_ids: p }),
            expires_at: m.expires_at,
            delivery,
            read_by,
            poll: m.poll.map(|p| self.view_poll(p)),
            sticker: m.sticker.map(|s| StickerTag { name: s }),
            capsule: m.capsule.map(|c| {
                let opened = c.opened || self.was_opened(id);
                let own = self.capsules.get(id).filter(|_| mine && !opened);
                CapsuleView {
                    opens_at: c.opens_at,
                    opened,
                    content: own.map(|r| r.content.clone()),
                    files: own.map(|r| r.attachments.iter().map(|a| CapsuleFile { name: a.name.clone(), size: a.size }).collect()).unwrap_or_default(),
                }
            }),
            opens: m.opens,
            webhook,
            rich,
            silent: m.silent,
        })
    }

    fn view_poll(&self, p: crate::channel_log::Poll) -> Poll {
        let voters = |i: usize| p.votes.iter().filter(|(_, c)| c.contains(&(i as u8))).map(|(u, _)| u.clone()).collect::<Vec<Id>>();
        Poll {
            options: p.spec.options.iter().enumerate().map(|(i, t)| (t.clone(), voters(i))).map(|(text, voter_ids)| PollOption { text, votes: voter_ids.len() as u32, voter_ids }).collect(),
            question: p.spec.question,
            multi: p.spec.multi,
            ends_at: p.spec.ends_at,
            closed: p.spec.ends_at.is_some_and(|e| e <= now_ms()),
            mine: p.votes.get(&self.me).cloned().unwrap_or_default(),
        }
    }

    /// Un message encore dans une file d'envoi.
    fn is_pending(&self, msg: &str) -> bool {
        self.outbox.values().flatten().any(|i| i.track.as_ref().is_some_and(|t| t.1 == msg))
    }

    pub fn view_page(&mut self, chan: &str, ids: Vec<String>, before: bool, after: bool) -> MessagePage {
        MessagePage { messages: ids.iter().filter_map(|i| self.view_message(chan, i)).collect(), has_more_before: before, has_more_after: after }
    }

    pub fn view_invite(&self, r: &InviteRec) -> Invite {
        let i = &r.invite;
        Invite {
            code: i.encode(),
            kind: if matches!(i.target, declined_crypto::InviteTarget::Friend) { InviteKind::Friend } else { InviteKind::Server },
            server_id: match i.target {
                declined_crypto::InviteTarget::Friend => None,
                declined_crypto::InviteTarget::Server(b) => Some(format!("s{}", hex::encode(b))),
            },
            channel_id: r.channel.clone(),
            max_uses: i.max_uses as u32,
            uses: r.uses.len() as u32,
            expires_at: (i.expires_at != 0).then_some(i.expires_at as i64 * 1000),
            revoked: r.revoked,
            created_at: r.created_at,
            created_by: self.me.clone(),
        }
    }

    // ------------------------------------------------------------ événements

    pub fn emit_me(&self) {
        self.emit(CoreEvent::MeUpdated { me: self.view_me() });
    }

    pub fn emit_user(&self, uid: &str) {
        if self.contacts.get(uid).is_some_and(|c| c.transient) {
            return;
        }
        if let Some(user) = self.view_user(uid) {
            self.emit(CoreEvent::UserUpdated { user });
        }
    }

    pub fn emit_message(&mut self, chan: &str, id: &str, created: bool) {
        if let Some(message) = self.view_message(chan, id) {
            self.emit(if created { CoreEvent::MessageCreated { message } } else { CoreEvent::MessageUpdated { message } });
        }
    }

    pub fn emit_thread(&mut self, id: &str) {
        if let Some(thread) = self.view_thread(id) {
            self.emit(CoreEvent::ThreadUpdated { thread });
        }
    }

    pub fn emit_space(&self, space: &str) {
        if space.starts_with('s') {
            if let Some(server) = self.view_server(space) {
                self.emit(CoreEvent::ServerUpdated { server });
            }
        } else if let Some(dm) = self.view_dm(space) {
            self.emit(CoreEvent::DmUpdated { dm });
        }
    }

    // ------------------------------------------------------------ notifications

    pub fn notify_message(&mut self, chan: &str, id: &str, important: bool) {
        if !self.settings.desktop_notifications || self.status == Status::Dnd {
            return;
        }
        let Some(m) = self.log(chan).get(id).cloned() else { return };
        // Dans un serveur, seules les mentions dérangent.
        if !important || m.silent {
            return;
        }
        let (space, _) = self.locate(chan).unwrap_or_default();
        let place = self.spaces.get(&space).map(|s| s.log.state().name.clone()).filter(|n| !n.is_empty());
        let name = m.hook.as_ref().and_then(|h| h.name.clone().or_else(|| Some(self.spaces.values().find_map(|s| s.log.state().hook_of(&h.id, &m.author))?.name.clone()))).unwrap_or_else(|| self.name_of(&m.author));
        let title = place.map(|p| format!("{name} ({p})")).unwrap_or(name);
        let body = if !self.settings.show_message_preview_in_notifications {
            "Nouveau message".to_string()
        } else if m.once {
            "Message à lecture unique".into()
        } else if let Some(p) = &m.poll {
            format!("a lancé un sondage : {}", p.spec.question).chars().take(160).collect()
        } else if m.sticker.is_some() {
            "a envoyé un autocollant".into()
        } else if m.attachments.iter().any(|a| a.voice.is_some()) {
            "a envoyé un message vocal".into()
        } else if m.content.is_empty() {
            "a envoyé un fichier".into()
        } else {
            m.content.chars().take(160).collect()
        };
        self.notify(title, body, chan);
    }

    /// Notification hors message, avec les mêmes réglages.
    pub fn alert(&self, title: String, body: String, chan: &str) {
        if self.settings.desktop_notifications && self.status != Status::Dnd {
            self.notify(title, body, chan);
        }
    }

    fn notify(&self, title: String, body: String, chan: &str) {
        let (title, body) = if self.settings.discreet_notifications { ("Nouvelle notification".into(), String::new()) } else { (title, body) };
        self.emit(CoreEvent::Notify { title, body, channel_id: chan.into() });
    }

    pub fn notify_friend(&self, uid: &str, what: &str) {
        let name = self.name_of(uid);
        self.toast("info", format!("{name} {what}."));
        if self.settings.desktop_notifications && self.status != Status::Dnd {
            self.notify(name, what.to_string(), "");
        }
    }
}
