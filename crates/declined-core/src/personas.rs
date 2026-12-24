//! Identités séparées : un serveur où l'on est quelqu'un d'autre.
//!
//! Chaque identité séparée est un moteur complet (ses clés, son appareil réseau, son coffre), rangé dans
//! un sous-dossier et scellé par une clé tirée du coffre principal. Rien ne la relie au vrai compte sur
//! le réseau : ni identifiant, ni relais, ni adresse, ni ami. Pour l'interface il n'y a qu'une personne :
//! l'identifiant est remplacé ici, dans les deux sens.

use std::sync::Arc;

use declined_crypto::vault::Vault;
use declined_proto::wire::Profile;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::broadcast;

use crate::app::App;
use crate::engine::privacy::Backup;
use crate::engine::state::*;
use crate::engine::{Engine, Origin};
use crate::model::CoreEvent;
use crate::store::{wipe_dir, Store};

/// Chacune garde ses connexions ouvertes : au-delà, le PC le sentirait.
const MAX: usize = 10;

pub struct Persona {
    pub id: String,
    pub uid: Uid,
    pub engine: Arc<Engine>,
    /// Empreinte du code d'invitation pour lequel elle a été créée.
    code: [u8; 32],
}

#[derive(Serialize, Deserialize)]
struct Rec {
    code: [u8; 32],
}

fn code_hash(code: &str) -> [u8; 32] {
    declined_crypto::kdf::derive("persona-code", code.trim().as_bytes())
}

/// Plus rien à y faire ni à y perdre : ni serveur, ni message privé.
fn is_done(st: &State) -> bool {
    st.spaces.is_empty() && st.dms.keys().all(|d| st.chans.get(d).is_none_or(|c| c.messages == 0))
}

/// Codes de serveur déjà ouverts, et sous quel genre d'identité : la personne qui invite ne doit jamais
/// voir arriver deux identités avec le même code. Toujours la même taille sur le disque.
type Seen = Vec<[u8; 32]>;
const SEEN: usize = 64;

fn seen_hash(code: &str, separate: bool) -> [u8; 32] {
    declined_crypto::kdf::derive(if separate { "seen-separate" } else { "seen-usual" }, code.trim().as_bytes())
}

/// Remplace un identifiant par un autre partout dans une réponse ou une demande.
fn swap(v: &Value, from: &str, to: &str) -> Value {
    match v {
        Value::String(s) if s.contains(from) => Value::String(s.replace(from, to)),
        Value::Array(l) => l.iter().map(|x| swap(x, from, to)).collect(),
        Value::Object(o) => o.iter().map(|(k, x)| (k.replace(from, to), swap(x, from, to))).collect(),
        x => x.clone(),
    }
}

impl State {
    fn adopt(&mut self, main: &State) {
        self.settings = main.settings.clone();
        self.status = main.status;
        if self.hidden_open && !main.hidden_open {
            self.blank_since.clear();
        }
        (self.hidden, self.hidden_open, self.hidden_code) = (main.hidden.clone(), main.hidden_open, main.hidden_code);
    }
}

impl App {
    fn personas(&self) -> Vec<Arc<Persona>> {
        self.personas.read().unwrap().clone()
    }

    /// Moteurs ouverts, le principal d'abord.
    pub fn engines(&self) -> Vec<Arc<Engine>> {
        self.engine().into_iter().chain(self.personas().into_iter().map(|p| p.engine.clone())).collect()
    }

    /// Ouvre celles qui existent. Une création jamais suivie d'une entrée sur un serveur est effacée.
    pub(crate) async fn open_personas(&self, main: &Arc<Engine>, vault: &Arc<Vault>) -> Res<()> {
        let recs = main.st.lock().await.store.list_records::<Rec>("persona")?;
        for (id, r) in recs {
            match self.start_persona(main, vault, &id, Origin::Existing, r.code, false).await {
                Ok(p) => {
                    let unused = {
                        let st = p.engine.st.lock().await;
                        is_done(&st) && st.joining.is_empty() && st.outbox.is_empty()
                    };
                    if unused {
                        self.drop_persona(main, &p).await;
                    } else {
                        self.personas.write().unwrap().push(p);
                    }
                }
                Err(e) => tracing::error!("identité séparée illisible : {e}"),
            }
        }
        Ok(())
    }

    async fn start_persona(&self, main: &Arc<Engine>, vault: &Arc<Vault>, id: &str, origin: Origin, code: [u8; 32], expects_relay: bool) -> Res<Arc<Persona>> {
        let dir = main.dir.join("personas").join(id);
        std::fs::create_dir_all(&dir)?;
        let (events, mut rx) = broadcast::channel(1024);
        let (d, v, build) = (dir.clone(), Arc::new(vault.child(id)), self.build.clone());
        let (mut st, secret) = tokio::task::spawn_blocking(move || State::open(Store::open(&d, v)?, origin, build, events)).await.map_err(|e| Fail(e.to_string()))??;
        st.persona = true;
        st.expects_relay = expects_relay;
        {
            let m = main.st.lock().await;
            st.adopt(&m);
        }
        let engine = Engine::start(dir, st, secret, main.tor_proxy.clone(), main.paths.clone()).await?;
        engine.hub.lock().unwrap().sink = main.hub.lock().unwrap().sink.clone();
        let uid = engine.st.lock().await.me.clone();
        let p = Arc::new(Persona { id: id.into(), uid: uid.clone(), engine: engine.clone(), code });
        // Ses événements rejoignent les autres, sous l'identifiant que l'interface connaît.
        let (out, main) = (self.raw.clone(), Arc::downgrade(main));
        engine.spawn(async move {
            loop {
                let ev = match rx.recv().await {
                    Ok(ev) => ev,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue, // trop d'un coup : on reprend au suivant
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                let Some(m) = main.upgrade() else { return };
                let (me, known) = {
                    let st = m.st.lock().await;
                    (st.me.clone(), if let CoreEvent::UserUpdated { user } = &ev { st.contacts.contains_key(&user.user_id) } else { false })
                };
                let skip = known || matches!(ev, CoreEvent::MeUpdated { .. } | CoreEvent::AppPhase { .. } | CoreEvent::SecurityUpdated { .. } | CoreEvent::Connection { .. } | CoreEvent::HiddenChanged);
                if let (false, Ok(v)) = (skip, serde_json::to_value(&ev)) {
                    let _ = out.send(swap(&v, &uid, &me));
                }
            }
        });
        Ok(p)
    }

    /// Les conversations cachées et le statut du compte principal valent aussi pour elles.
    async fn follow(&self, main: &Arc<Engine>) {
        for p in self.personas() {
            let m = main.st.lock().await;
            p.engine.st.lock().await.adopt(&m);
        }
    }

    pub(crate) async fn restore_personas(&self, list: Vec<Backup>) -> Res<()> {
        let (main, vault) = (self.engine()?, self.vault()?);
        for b in list {
            let (id, code) = (hex::encode(declined_crypto::random_id()), declined_crypto::kdf::derive("persona-code", &declined_crypto::random_id()));
            main.st.lock().await.store.put_record("persona", &id, &Rec { code })?;
            let p = self.start_persona(&main, &vault, &id, Origin::Backup(Box::new(b)), code, false).await?;
            self.personas.write().unwrap().push(p);
        }
        Ok(())
    }

    async fn drop_persona(&self, main: &Arc<Engine>, p: &Arc<Persona>) {
        self.personas.write().unwrap().retain(|x| x.id != p.id);
        p.engine.stop().await;
        if let Ok(empty) = Store::memory() {
            p.engine.st.lock().await.store = empty;
        }
        let _ = main.st.lock().await.store.delete_record("persona", &p.id);
        let dir = main.dir.join("personas").join(&p.id);
        let _ = tokio::task::spawn_blocking(move || wipe_dir(&dir)).await;
    }

    /// Celle créée pour ce code (l'aperçu puis l'entrée utilisent la même), ou une neuve.
    async fn persona_for(&self, main: &Arc<Engine>, code: &str, names: &Value, expects_relay: bool) -> Res<Arc<Persona>> {
        let _g = self.persona_gate.lock().await;
        let h = code_hash(code);
        let want = Profile { username: names["username"].as_str().unwrap_or_default().trim().to_lowercase(), display_name: names["displayName"].as_str().unwrap_or_default().trim().into(), ..Default::default() };
        let old = self.personas().into_iter().find(|p| p.code == h);
        if let Some(p) = old {
            let same = {
                let st = p.engine.st.lock().await;
                st.profile.username == want.username && st.profile.display_name == want.display_name || !st.spaces.is_empty()
            };
            if same {
                return Ok(p);
            }
            self.drop_persona(main, &p).await;
        }
        if self.personas().len() >= MAX {
            return Err("Dix identités séparées au maximum.".into());
        }
        let id = hex::encode(declined_crypto::random_id());
        main.st.lock().await.store.put_record("persona", &id, &Rec { code: h })?;
        let origin = Origin::New { username: want.username, display_name: want.display_name };
        let p = match self.start_persona(main, &self.vault()?, &id, origin, h, expects_relay).await {
            Ok(p) => p,
            Err(e) => {
                let _ = main.st.lock().await.store.delete_record("persona", &id);
                let _ = wipe_dir(&main.dir.join("personas").join(&id));
                return Err(e);
            }
        };
        self.personas.write().unwrap().push(p.clone());
        Ok(p)
    }

    /// Identité concernée par une commande, d'après ce qu'elle désigne.
    async fn persona_of(&self, main: &Arc<Engine>, a: &Value) -> Option<Arc<Persona>> {
        let all = self.personas();
        if all.is_empty() {
            return None;
        }
        let text = |k: &str| a[k].as_str().map(str::to_string);
        let places: Vec<String> = ["serverId", "channelId", "parentChannelId", "threadId", "dmId", "spaceId", "categoryId", "id"]
            .iter()
            .filter_map(|k| text(k))
            .chain(["serverId", "channelId", "dmId"].iter().filter_map(|k| a["scope"][*k].as_str().map(str::to_string)))
            .collect();
        let file = text("attachmentId");
        let user = text("userId");
        if let Some(u) = &user {
            if places.is_empty() && file.is_none() && main.st.lock().await.contacts.get(u).is_some_and(|c| !c.transient) {
                return None;
            }
        }
        for p in all {
            let st = p.engine.st.lock().await;
            let here = places.iter().any(|c| st.spaces.contains_key(c) || st.dms.contains_key(c) || st.chans.contains_key(c) || st.locate(c).is_some() || st.spaces.values().any(|s| s.log.state().categories.contains_key(c)))
                || file.as_ref().is_some_and(|f| st.file(f).is_some())
                || places.is_empty() && user.as_ref().is_some_and(|u| st.contacts.contains_key(u));
            if here {
                drop(st);
                return Some(p);
            }
        }
        None
    }

    /// Ce que les identités séparées changent à une commande. `None` : rien, elle suit son cours.
    pub(crate) async fn with_personas(&self, main: &Arc<Engine>, method: &str, a: &Value) -> Res<Option<Value>> {
        let me = main.st.lock().await.me.clone();
        let names = &a["separateIdentity"];
        let opens = matches!(method, "previewInvite" | "joinServer");
        let code = a["code"].as_str().unwrap_or_default().to_string();
        let mut to_mark = None;
        if opens {
            let invite = declined_crypto::Invite::decode(&code).map_err(|_| Fail::from("invite_invalid"))?;
            if matches!(invite.target, declined_crypto::InviteTarget::Friend) {
                if names.is_object() {
                    return Err("Un ami s'ajoute avec ton identité habituelle.".into());
                }
            } else {
                let seen: Seen = main.st.lock().await.store.get("seen_codes")?.unwrap_or_default();
                if seen.contains(&seen_hash(&code, !names.is_object())) {
                    return Err("Tu as déjà ouvert ce code sous une autre identité : la personne qui t'invite ferait le lien. Demande-lui un nouveau code.".into());
                }
                to_mark = Some(seen_hash(&code, names.is_object()));
            }
        }
        if let Some(h) = to_mark {
            // Avant de se connecter : une coupure ne doit pas faire oublier que ce code a servi.
            let st = main.st.lock().await;
            let mut seen: Seen = st.store.get("seen_codes")?.unwrap_or_default();
            seen.resize(SEEN, [0; 32]);
            if !seen.contains(&h) {
                seen.remove(0);
                seen.push(h);
                st.store.put("seen_codes", &seen)?;
            }
        }
        if names.is_object() {
            let mut b = a.clone();
            b["separateIdentity"] = Value::Null;
            // Un serveur que je crée n'a pas de code : une identité neuve à chaque fois.
            let made = method == "createServer";
            let code = if made { hex::encode(declined_crypto::random_id()) } else { a["code"].as_str().unwrap_or_default().to_string() };
            let relays = if made { main.relays_for_persona().await? } else { Vec::new() };
            let expects_relay = match declined_crypto::Invite::decode(&code) {
                Ok(i) => i.relays.iter().any(|r| !r.starts_with("direct:")),
                Err(_) => !relays.is_empty(),
            };
            let p = self.persona_for(main, &code, names, expects_relay).await?;
            if made {
                // Il faut bien un relais pour qu'on puisse m'y rejoindre : le mien, sans sa boîte aux lettres.
                let mut st = p.engine.st.lock().await;
                st.relays = relays;
                st.store.put("relays", &st.relays)?;
                st.refresh_card()?;
                let descs: Vec<_> = st.relays.iter().filter_map(|r| crate::net::RelayDesc::parse(&r.desc)).collect();
                drop(st);
                for d in descs {
                    p.engine.net().insert_relay(&d).await;
                }
            }
            let r = self.on_engine(p.engine.clone(), method, b).await;
            if r.is_err() && made {
                self.drop_persona(main, &p).await;
            }
            return r.map(|v| Some(swap(&v, &p.uid, &me)));
        }
        if self.personas().is_empty() {
            return Ok(None);
        }
        match method {
            // En appel, une seule identité à la fois : ces commandes vont à celle qui parle.
            "leaveVoice" | "setSelfMute" | "setSelfDeaf" | "setVideo" | "setScreenShare" | "playSound" => {
                for p in self.personas() {
                    if p.engine.st.lock().await.voice.mine.is_some() {
                        return self.on_engine(p.engine.clone(), method, a.clone()).await.map(Some);
                    }
                }
                return Ok(None);
            }
            "getVoiceStates" => {
                let mut all = self.on_engine(main.clone(), method, a.clone()).await?;
                for p in self.personas() {
                    if let (Some(all), Value::Object(v)) = (all.as_object_mut(), swap(&self.on_engine(p.engine.clone(), method, a.clone()).await?, &p.uid, &me)) {
                        all.extend(v);
                    }
                }
                return Ok(Some(all));
            }
            // Chacune ne connaît que ses serveurs : le rang de chacun dans la liste complète est gardé.
            "reorderServers" | "resendMessage" => {
                for p in self.personas() {
                    self.on_engine(p.engine.clone(), method, a.clone()).await?;
                }
                return Ok(None);
            }
            "revokeInvite" => {
                let id = declined_crypto::Invite::decode(&code)?.id();
                for p in self.personas() {
                    if p.engine.st.lock().await.invites.contains_key(&id) {
                        return self.on_engine(p.engine.clone(), method, a.clone()).await.map(Some);
                    }
                }
                return Ok(None);
            }
            // Listes : celles de tout le monde, à la suite.
            "listServers" | "listDms" | "listUsers" | "searchMessages" if a["scope"]["serverId"].is_null() && a["scope"]["channelId"].is_null() && a["scope"]["dmId"].is_null() => {
                let mut all = self.on_engine(main.clone(), method, a.clone()).await?;
                for p in self.personas() {
                    let v = swap(&self.on_engine(p.engine.clone(), method, swap(a, &me, &p.uid)).await?, &p.uid, &me);
                    let (Some(all), Value::Array(v)) = (all.as_array_mut(), v) else { continue };
                    // Quelqu'un que je connais déjà sous mon vrai nom garde sa fiche.
                    let fresh = |x: &Value| method != "listUsers" || !all.iter().any(|y| y["userId"] == x["userId"]);
                    let v: Vec<Value> = v.into_iter().filter(fresh).collect();
                    all.extend(v);
                }
                if let (Some(l), "listServers") = (all.as_array_mut(), method) {
                    l.sort_by_key(|s| s["position"].as_i64().unwrap_or(0));
                }
                return Ok(Some(all));
            }
            // Ces choix valent pour toutes.
            "updateSettings" | "applyPreset" | "setGhostMode" => {
                let v = self.on_engine(main.clone(), method, a.clone()).await?;
                let now = self.engine()?.st.lock().await.settings.clone();
                for p in self.personas() {
                    let mut st = p.engine.st.lock().await;
                    let old = std::mem::replace(&mut st.settings, now.clone());
                    if old.lease_days != now.lease_days {
                        st.renew_all_leases();
                    }
                    if old.share_presence != now.share_presence || old.ghost_mode != now.ghost_mode {
                        st.broadcast_presence();
                    }
                    if old.hide_name_styles != now.hide_name_styles {
                        let all: Vec<_> = st.contacts.keys().cloned().collect();
                        all.iter().for_each(|u| st.emit_user(u));
                    }
                }
                return Ok(Some(v));
            }
            "setStatus" => {
                for p in self.personas() {
                    self.on_engine(p.engine.clone(), method, a.clone()).await?;
                }
                return Ok(None);
            }
            "setHiddenCode" | "openHidden" | "closeHidden" => {
                let v = self.on_engine(main.clone(), method, a.clone()).await?;
                self.follow(main).await;
                return Ok(Some(v));
            }
            "getProtection" => return Ok(None),
            _ => {}
        }
        let target = self.persona_of(main, a).await;
        if matches!(method, "joinVoice" | "startDmCall" | "acceptCall") {
            // Raccrocher d'abord partout ailleurs, sinon mon micro resterait ouvert dans l'autre appel.
            let to = target.as_ref().map_or_else(|| main.clone(), |p| p.engine.clone());
            let mut left = false;
            for e in self.engines().iter().filter(|e| !Arc::ptr_eq(e, &to)) {
                let mut st = e.st.lock().await;
                left |= st.voice.mine.is_some();
                st.voice_leave();
            }
            if left {
                // « Appel terminé » doit atteindre l'écran avant le nouvel appel (deux files d'événements).
                tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            }
        }
        let Some(p) = target else { return Ok(None) };
        // Ce qui a été collé ou enregistré attend chez le compte principal.
        for f in a["filePaths"].as_array().into_iter().flatten().chain([&a["path"], &a["iconPath"], &a["bannerPath"]]).filter_map(Value::as_str) {
            if let Some(x) = main.staged.lock().unwrap().remove(f) {
                p.engine.staged.lock().unwrap().insert(f.into(), x);
            }
        }
        if method == "hideConversation" {
            // Le code est au compte principal ; la marque aussi.
            {
                let mut st = main.st.lock().await;
                if let Some(c) = a["code"].as_str() {
                    st.use_hidden_code(c)?;
                }
                st.hide_foreign(a["id"].as_str().unwrap_or_default(), a["hidden"] == true)?;
            }
            self.follow(main).await;
            return Ok(Some(Value::Null));
        }
        let r = self.on_engine(p.engine.clone(), method, swap(a, &me, &p.uid)).await?;
        if matches!(method, "leaveServer" | "deleteServer") && is_done(&*p.engine.st.lock().await) {
            // L'identité disparaît avec son serveur, une fois son départ envoyé. Des messages privés échangés
            // sous ce nom la gardent en vie : ils ne sont jamais détruits sans le demander.
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            self.drop_persona(main, &p).await;
            return Ok(Some(json!(null)));
        }
        Ok(Some(swap(&r, &p.uid, &me)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_replaced_everywhere() {
        let v = json!({ "aa": [{ "userId": "aa", "n": 3 }, "x aa y"], "b": null });
        assert_eq!(swap(&v, "aa", "zz"), json!({ "zz": [{ "userId": "zz", "n": 3 }, "x zz y"], "b": null }));
    }
}
