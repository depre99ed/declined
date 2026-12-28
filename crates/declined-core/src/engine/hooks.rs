//! Webhooks : un logiciel poste dans un salon avec un nom et une photo à lui (voir docs/WEBHOOKS-ET-BOTS.md).
//!
//! Le message est écrit, signé et chiffré par le compte qui porte le webhook : le lien ne donne donc jamais plus
//! que ce que cette personne peut faire elle-même, et s'arrête avec elle.

use declined_crypto::ct_eq;
use declined_proto::extra::{self, HookMark, HookOp, PostExtra, ServerExtra};
use declined_proto::wire::{AppPayload, AssetHash};
use serde::{Deserialize, Serialize};

use super::state::*;
use crate::channel_log::{AttachmentMeta, MAX_CONTENT};
use crate::ids;
use crate::model::{CoreEvent, Message, Permission};
use crate::server_state::{HookState, ServerOpKind, MAX_HOOKS};

/// Gardé dans le coffre chiffré de la personne qui porte le webhook, nulle part ailleurs.
#[derive(Clone, Serialize, Deserialize)]
struct HookSecret {
    /// Serveur, groupe ou MP.
    place: String,
    token: [u8; 32],
    /// MP ou groupe : ses réglages vivent ici, il n'y a pas de liste commune.
    own: Option<OwnHook>,
}

#[derive(Clone, Serialize, Deserialize)]
struct OwnHook {
    name: String,
    avatar: Option<AssetHash>,
    created_at: i64,
}

/// Webhooks à moi dans un même MP ou groupe.
const MAX_OWN: usize = 10;
/// Photos de webhooks gardées par personne et par conversation : au-delà, la plus ancienne s'en va.
const FACES: usize = 8;

/// Un MP ou un groupe, par opposition à un serveur.
fn private(space: &str) -> bool {
    space.starts_with(['d', 'g'])
}

fn face_key(space: &str, author: &str) -> String {
    format!("{space}/{author}")
}

/// Réglages choisis par une personne.
pub struct HookSettings {
    pub channel: String,
    pub name: String,
    pub avatar: Option<AssetHash>,
    pub everyone: bool,
    /// Bot passerelle qui le porte ; `None` : moi.
    pub carrier: Option<String>,
}

/// Ce que demande une requête acceptée.
#[derive(Default)]
pub struct HookPost {
    pub content: String,
    /// Nom pour ce message seulement.
    pub name: Option<String>,
    pub attachments: Vec<AttachmentMeta>,
    pub thread: Option<String>,
    /// La requête demande à prévenir tout le monde.
    pub everyone: bool,
    /// Encarts.
    pub rich: Option<String>,
}

/// Refus, sans jamais dire si c'est l'identifiant ou le jeton qui est faux.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum HookRefusal {
    Unknown,
    /// Le compte qui le porte ne peut plus écrire dans ce salon.
    NotAllowed,
}

fn new_token() -> [u8; 32] {
    let mut t = [0; 32];
    t[..16].copy_from_slice(&declined_crypto::random_id());
    t[16..].copy_from_slice(&declined_crypto::random_id());
    t
}

impl State {
    fn hook(&self, server: &str, id: &str) -> Res<HookState> {
        self.spaces.get(server).and_then(|s| s.log.state().hooks.get(id)).filter(|w| !w.removed).cloned().ok_or("Ce webhook n'existe plus.".into())
    }

    fn check_hook(&self, server: &str, h: &HookSettings) -> Res<()> {
        let st = self.spaces.get(server).ok_or(Fail::from("serveur introuvable"))?.log.state();
        if st.is_group {
            return Err("Les webhooks n'existent que dans un serveur.".into());
        }
        if !extra::hook_name_ok(&h.name) {
            return Err("Le nom d'un webhook fait de 1 à 80 caractères.".into());
        }
        if !st.channels.get(&h.channel).is_some_and(|c| c.kind == crate::model::ChannelKind::Text && !c.forum) {
            return Err("Choisis un salon texte.".into());
        }
        Ok(())
    }

    fn hook_op(&mut self, server: &str, op: HookOp) -> Res<String> {
        let nothing = ServerOpKind::UpdateServer { name: None, description: None, icon_blob: None, banner_blob: None, allow_unofficial_clients: None };
        self.server_op_with(server, nothing, extra::tail(&ServerExtra { hook: Some(op), ..Default::default() }))
    }

    /// Crée un webhook que je porte.
    pub fn create_hook(&mut self, server: &str, h: HookSettings) -> Res<String> {
        self.check_hook(server, &h)?;
        let st = self.spaces[server].log.state();
        if st.live_hooks().count() >= MAX_HOOKS {
            return Err(Fail(format!("{MAX_HOOKS} webhooks au maximum par serveur.")));
        }
        if h.carrier.as_ref().is_some_and(|b| !st.is_bot(b) || !st.is_member(b) || !st.has_in(b, &h.channel, Permission::SendMessages)) {
            return Err("Cette passerelle ne peut pas écrire dans ce salon.".into());
        }
        if !st.has_in(&self.me, &h.channel, Permission::SendMessages) {
            return Err("Tu ne peux pas écrire dans ce salon : un webhook n'a jamais plus de droits que toi.".into());
        }
        let carried = h.carrier.is_some();
        let op = self.hook_op(server, HookOp::Create { channel: h.channel, name: h.name.trim().into(), avatar: h.avatar, everyone: h.everyone, carrier: h.carrier })?;
        let id = ids::child('w', &op);
        self.hook(server, &id).map_err(|_| Fail::from("Ce serveur a déjà eu trop de webhooks."))?;
        if carried {
            return Ok(id); // son lien naît chez la passerelle, et n'est connu que d'elle
        }
        self.store.put_record("hook", &id, &HookSecret { place: server.into(), token: new_token(), own: None })?;
        Ok(id)
    }

    pub fn update_hook(&mut self, server: &str, id: &str, h: HookSettings) -> Res<()> {
        self.check_hook(server, &h)?;
        self.hook(server, id)?;
        self.hook_op(server, HookOp::Update { id: id.into(), channel: h.channel, name: h.name.trim().into(), avatar: h.avatar, everyone: h.everyone })?;
        Ok(())
    }

    pub fn remove_hook(&mut self, server: &str, id: &str) -> Res<()> {
        self.hook(server, id)?;
        self.hook_op(server, HookOp::Remove { id: id.into() })?;
        self.store.delete_record("hook", id)?;
        Ok(())
    }

    /// Jeton du lien, si c'est moi qui porte ce webhook sur cet appareil.
    pub fn hook_token(&self, id: &str) -> Res<[u8; 32]> {
        self.store.get_record::<HookSecret>("hook", id)?.map(|s| s.token).ok_or("Le lien n'est connu que de la personne qui a créé ce webhook, sur l'appareil où elle l'a créé.".into())
    }

    /// Nouveau jeton : l'ancien lien cesse de marcher aussitôt.
    pub fn renew_hook(&mut self, id: &str) -> Res<[u8; 32]> {
        self.hook_token(id)?;
        let s: HookSecret = self.store.get_record("hook", id)?.ok_or(Fail::from("Ce webhook n'existe plus."))?;
        if s.own.is_none() {
            self.hook(&s.place, id)?;
        }
        let token = new_token();
        self.store.put_record("hook", id, &HookSecret { token, ..s })?;
        Ok(token)
    }

    /// Je suis la passerelle qui porte ce webhook : son adresse, pour une personne qui gère le serveur.
    pub fn carried_address(&mut self, server: &str, id: &str, user: &str, renew: bool) -> Res<String> {
        let base = self.bots.gateway.clone().ok_or(Fail::from("Ce bot n'est pas une passerelle de webhooks."))?;
        let w = self.hook(server, id)?;
        if w.owner != self.me || !self.spaces.get(server).is_some_and(|s| s.log.state().has(user, Permission::ManageServer)) {
            return Err("Seules les personnes qui gèrent le serveur reçoivent cette adresse.".into());
        }
        let old = self.store.get_record::<HookSecret>("hook", id)?.filter(|_| !renew);
        let token = old.as_ref().map_or_else(new_token, |s| s.token);
        if old.is_none() {
            self.store.put_record("hook", id, &HookSecret { place: server.into(), token, own: None })?;
        }
        Ok(crate::hook_http::address_at(&base, id, &token))
    }

    // ------------------------------------------------------------ MP et groupes

    /// Une conversation privée où je peux écrire en ce moment.
    fn private_place(&self, space: &str) -> Res<()> {
        let need = Permission::ViewChannel.bit() | Permission::SendMessages.bit();
        if !private(space) || self.grants(&self.me, space).0 & need != need {
            return Err("Tu ne peux pas écrire dans cette conversation.".into());
        }
        match self.dms.get(space) {
            Some(d) => self.can_talk(&d.peer),
            None => Ok(()),
        }
    }

    pub fn own_hooks(&self, space: &str) -> Vec<HookState> {
        let mut v: Vec<HookState> = self.store.list_records::<HookSecret>("hook").unwrap_or_default().into_iter().filter(|(_, s)| s.place == space).filter_map(|(id, s)| Some(self.as_state(id, space, s.own?))).collect();
        v.sort_by_key(|w| w.created_at);
        v
    }

    fn as_state(&self, id: String, space: &str, o: OwnHook) -> HookState {
        HookState { id, channel: space.into(), name: o.name, avatar: o.avatar.map(hex::encode), everyone: false, owner: self.me.clone(), created_at: o.created_at, removed: false }
    }

    /// Crée (`id` absent) ou règle un webhook dans un MP ou un groupe. Les autres n'en savent rien avant son premier
    /// message.
    pub fn save_own_hook(&mut self, space: &str, id: Option<String>, name: &str, avatar: Option<AssetHash>) -> Res<String> {
        self.private_place(space)?;
        if !extra::hook_name_ok(name) {
            return Err("Le nom d'un webhook fait de 1 à 80 caractères.".into());
        }
        let name = name.trim().to_string();
        let (id, secret) = match id {
            Some(id) => {
                let old = self.store.get_record::<HookSecret>("hook", &id)?.filter(|s| s.place == space).ok_or(Fail::from("Ce webhook n'existe plus."))?;
                let created_at = old.own.as_ref().ok_or(Fail::from("Ce webhook n'existe plus."))?.created_at;
                (id, HookSecret { own: Some(OwnHook { name, avatar, created_at }), ..old })
            }
            None => {
                if self.own_hooks(space).len() >= MAX_OWN {
                    return Err(Fail(format!("{MAX_OWN} webhooks au maximum par conversation.")));
                }
                let id = ids::derive('w', "webhook privé", &[&new_token()]);
                (id, HookSecret { place: space.into(), token: new_token(), own: Some(OwnHook { name, avatar, created_at: now_ms() }) })
            }
        };
        self.store.put_record("hook", &id, &secret)?;
        Ok(id)
    }

    pub fn remove_own_hook(&mut self, space: &str, id: &str) -> Res<()> {
        let old = self.store.get_record::<HookSecret>("hook", id)?.filter(|s| s.place == space && s.own.is_some()).ok_or(Fail::from("Ce webhook n'existe plus."))?;
        self.store.delete_record("hook", id)?;
        old.own.and_then(|o| o.avatar).iter().for_each(|h| self.drop_unused_asset(h));
        Ok(())
    }

    /// Un message de webhook vient d'arriver dans un MP ou un groupe : retient sa photo, et la demande s'il le faut.
    /// Borné : quelqu'un qui en changerait à chaque message ne remplit pas mon disque.
    pub fn note_hook_face(&mut self, space: &str, author: &str, mark: &HookMark) {
        let Some(h) = mark.avatar.filter(|_| private(space)) else { return };
        let key = face_key(space, author);
        let faces = self.hook_faces.entry(key.clone()).or_default();
        if !faces.contains(&h) {
            faces.push(h);
            let gone = (faces.len() > FACES).then(|| faces.remove(0));
            let _ = self.store.put_record("hookface", &key, &self.hook_faces[&key]);
            gone.iter().for_each(|g| self.drop_unused_asset(g));
        }
        if self.assets.contains(&h) {
            return;
        }
        let ask = AppPayload::AssetRequest(vec![h]);
        if author != self.me {
            self.enqueue(author, &ask, true, None);
        } else {
            for n in self.other_nodes() {
                self.enqueue(&super::devices::device_addr(&self.me, &n), &ask, false, None);
            }
        }
    }

    /// Cette image est-elle la photo d'un webhook d'une conversation privée ?
    pub fn is_hook_face(&self, h: &AssetHash) -> bool {
        self.hook_faces.values().any(|f| f.contains(h)) || self.store.list_records::<HookSecret>("hook").unwrap_or_default().iter().any(|(_, s)| s.own.as_ref().is_some_and(|o| o.avatar.as_ref() == Some(h)))
    }

    /// La photo est arrivée : les messages affichés la prennent.
    pub fn hook_face_arrived(&mut self, h: &AssetHash) {
        let spaces: std::collections::BTreeSet<String> = self.hook_faces.iter().filter(|(_, f)| f.contains(h)).filter_map(|(k, _)| Some(k.split_once('/')?.0.to_string())).collect();
        for s in spaces {
            let ids: Vec<String> = self.log(&s).messages().rev().take(200).filter(|m| m.hook.as_ref().is_some_and(|k| k.avatar.as_ref() == Some(h))).map(|m| m.id.clone()).collect();
            for id in ids {
                if let Some(message) = self.view_message(&s, &id) {
                    self.emit(CoreEvent::MessageUpdated { message });
                }
            }
        }
    }

    /// Le webhook que ce lien ouvre, s'il est toujours en service et que je peux encore y écrire.
    pub fn open_hook(&self, id: &str, token: &[u8; 32]) -> Result<(String, HookState), HookRefusal> {
        let secret = ids::valid(id, "w").then(|| self.store.get_record::<HookSecret>("hook", id).ok().flatten()).flatten();
        // Toujours une comparaison, même sans webhook : le temps de réponse ne dit pas lequel des deux est faux.
        let same = ct_eq(&secret.as_ref().map_or([0; 32], |s| s.token), token);
        let Some(secret) = secret.filter(|_| same) else { return Err(HookRefusal::Unknown) };
        if let Some(o) = secret.own {
            self.private_place(&secret.place).map_err(|_| HookRefusal::NotAllowed)?;
            let w = self.as_state(id.into(), &secret.place, o);
            return Ok((secret.place, w));
        }
        let w = self.hook(&secret.place, id).ok().filter(|w| w.owner == self.me).ok_or(HookRefusal::Unknown)?;
        let need = Permission::ViewChannel.bit() | Permission::SendMessages.bit();
        if self.grants(&self.me, &w.channel).0 & need != need {
            return Err(HookRefusal::NotAllowed);
        }
        Ok((secret.place, w))
    }

    /// Écrit le message d'un webhook déjà ouvert par `open_hook`.
    pub fn post_hook(&mut self, id: &str, token: &[u8; 32], p: HookPost) -> Res<Message> {
        // Relu ici : il a pu être retiré pendant l'arrivée d'un gros fichier.
        let (server, w) = self.open_hook(id, token).map_err(|_| Fail::from("Ce webhook n'existe plus."))?;
        let chan = match &p.thread {
            Some(t) if self.locate(t).is_some_and(|(s, parent)| s == server && parent == w.channel) => t.clone(),
            Some(_) => return Err("Ce fil n'est pas dans le salon du webhook.".into()),
            None => w.channel.clone(),
        };
        if p.content.chars().count() > MAX_CONTENT {
            return Err(Fail(format!("{MAX_CONTENT} caractères au maximum.")));
        }
        let everyone = p.everyone && w.everyone && self.grants(&self.me, &chan).has(Permission::MentionEveryone);
        let mut mark = HookMark { id: id.into(), name: p.name.map(|n| n.trim().to_string()).filter(|n| extra::hook_name_ok(n) && *n != w.name), avatar: None };
        if private(&server) {
            // Ici, personne d'autre ne connaît ce webhook : le message dit tout.
            mark.name.get_or_insert(w.name);
            mark.avatar = w.avatar.and_then(|h| hex::decode(h).ok()?.try_into().ok());
        }
        let hook = Some(mark);
        self.send_hook_message(&chan, &p.content, None, p.attachments, everyone, PostExtra { hook, rich: p.rich, ..Default::default() })
    }
}
