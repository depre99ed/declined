//! Boîtes aux lettres : déposer pour un absent, relever la mienne, déclarer les jetons.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_crypto::{kdf, secretbox};
use declined_proto::mailbox::{ErrorCode, TokenPolicy};
use declined_proto::wire::*;
use declined_proto::{decode, encode};
use declined_relay::client::{Deposit, MailboxClient};
use declined_relay::common::{net_report_config, new_blob_id, token_hash, MailboxAddr, PairingTicket};
use iroh::{Endpoint, EndpointId, RelayMap, RelayMode};

use super::files::MAILBOX_FILE_LIMIT;
use super::social::LATER;
use super::state::*;
use super::Engine;
use crate::model::*;
use crate::net::{self, Net, NetOptions, RelayDesc};

const ENVELOPE: &str = "mailbox-envelope";
const ENVELOPE_MAX: usize = 3 << 20;
/// Une clé jetable sert dix minutes, puis on en change.
const DEPOSITOR_LIFE: Duration = Duration::from_secs(600);
const TOKEN_QUOTA: u64 = 2 << 30;
const TOR_ONLY: &str = "Ce relais n'est joignable que par Tor : active d'abord Tor dans les paramètres.";

pub struct Owner {
    pub client: MailboxClient,
    pub mailbox: [u8; 32],
}

/// Clé qui scelle les enveloppes : jamais montrée au relais.
fn envelope_key(secret: &[u8; 32]) -> [u8; 32] {
    kdf::derive("mailbox-envelope", secret)
}

/// Jeton montré au relais pour avoir le droit de déposer. Il n'ouvre rien.
fn deposit_token(secret: &[u8; 32]) -> [u8; 32] {
    kdf::derive("mailbox-deposit", secret)
}

fn e(x: impl std::fmt::Display) -> Fail {
    Fail(x.to_string())
}

/// Points d'accès jetables vers les relais où je dépose.
pub(crate) struct Depositors {
    pub(crate) open: tokio::sync::Mutex<HashMap<String, (Endpoint, Instant)>>,
    tor: Option<String>,
}

impl Depositors {
    pub(crate) fn new(tor: Option<String>) -> Depositors {
        Depositors { open: Default::default(), tor }
    }

    /// Point d'accès jetable : le relais voit un inconnu avec un jeton, pas mon appareil.
    async fn throwaway(&self, d: &RelayDesc) -> Res<Endpoint> {
        let relay = d.config(self.tor.is_some()).ok_or(Fail::from(TOR_ONLY))?;
        let key = d.to_string();
        let mut m = self.open.lock().await;
        if let Some((ep, t)) = m.get(&key) {
            if t.elapsed() < DEPOSITOR_LIFE && !ep.is_closed() {
                return Ok(ep.clone());
            }
        }
        if let Some((old, _)) = m.remove(&key) {
            tokio::spawn(async move { old.close().await });
        }
        let mut b = Endpoint::builder(iroh::endpoint::presets::Minimal)
            .relay_mode(RelayMode::Custom(RelayMap::from(relay)))
            .clear_ip_transports()
            .clear_address_lookup()
            .net_report_config(net_report_config())
            .dns_resolver(net::dns(self.tor.is_some()));
        if let Some(p) = &self.tor {
            b = b.proxy_url(net::tor_identity(p).parse().map_err(e)?);
        }
        let ep = b.bind().await.map_err(e)?;
        // Avec Tor, cette mesure coûte plusieurs secondes et ne sert pas à déposer : la liaison s'ouvre à la demande.
        if !self.tor.is_some() {
            let _ = tokio::time::timeout(Duration::from_secs(8), ep.online()).await;
        }
        m.insert(key, (ep.clone(), Instant::now()));
        Ok(ep)
    }

    async fn client(&self, mb: &MailboxAddress) -> Res<MailboxClient> {
        let d = RelayDesc::parse(&mb.relay).ok_or(Fail::from("relais"))?;
        let ep = self.throwaway(&d).await?;
        let addr = mailbox_addr(&mb.relay, &mb.relay_node_id, self.tor.is_some())?;
        tokio::time::timeout(net::connect_timeout(self.tor.is_some()), MailboxClient::connect(&ep, &addr)).await.map_err(e)?.map_err(e)
    }

    pub(crate) async fn deposit(&self, mb: &MailboxAddress, env: Envelope) -> Res<()> {
        let sealed = secretbox::seal(&envelope_key(&mb.secret), ENVELOPE, &mb.mailbox_id, &encode(&env)?);
        let c = self.client(mb).await?;
        let r = tokio::time::timeout(Duration::from_secs(60), c.deposit_bytes(mb.mailbox_id, deposit_token(&mb.secret), new_blob_id(), &sealed, 0)).await;
        c.close();
        r.map_err(e)?.map_err(e)
    }
}

impl Engine {
    fn tor(&self) -> bool {
        self.tor_proxy.is_some()
    }

    /// Tor vient d'être prêt (ou de revenir) : on oublie les échecs d'avant et on réessaie tout de suite,
    /// au lieu d'attendre la fin des délais.
    pub async fn network_ready(&self) {
        self.backoff.lock().unwrap().clear();
        self.net().endpoint().network_change().await;
        self.wake.notify_one();
    }

    /// Accès à mes relais pour une identité séparée : un jeton à elle, sinon il la relierait à moi.
    pub async fn relays_for_persona(&self) -> Res<Vec<RelayRec>> {
        let mut out = self.st.lock().await.relays.clone();
        for r in out.iter_mut().filter(|r| r.mailbox.is_some()) {
            let fresh = async {
                let (c, mailbox) = self.owner_client().await?;
                c.access_token(mailbox).await.map_err(e)
            };
            let t = fresh.await.map_err(|_| Fail::from("Ton relais ne répond pas, et cette identité a besoin d'un accès à elle. Réessaie dans un instant."))?;
            if let Some(mut d) = RelayDesc::parse(&r.desc) {
                d.token = Some(declined_relay::common::relay_token_to_auth_string(&t));
                r.desc = d.to_string();
            }
            r.mailbox = None;
        }
        Ok(out)
    }

    /// Connexion à ma propre boîte (réutilisée tant qu'elle vit).
    pub async fn owner_client(&self) -> Res<(MailboxClient, [u8; 32])> {
        let mine = self.st.lock().await.relays.iter().find_map(|r| r.mailbox.clone()).ok_or(Fail::from("pas de boîte aux lettres"))?;
        let mut o = self.owner.lock().await;
        if let Some(x) = o.as_ref() {
            if x.mailbox == mine.mailbox && x.client.connection().close_reason().is_none() {
                return Ok((MailboxClient::from_connection(x.client.connection().clone()), x.mailbox));
            }
        }
        *o = None;
        let addr = mailbox_addr(&mine.relay, &mine.node, self.tor())?;
        let c = tokio::time::timeout(net::connect_timeout(self.tor()), MailboxClient::connect(self.net().endpoint(), &addr)).await.map_err(e)?.map_err(e)?;
        let conn = c.connection().clone();
        *o = Some(Owner { client: c, mailbox: mine.mailbox });
        Ok((MailboxClient::from_connection(conn), mine.mailbox))
    }

    /// Associe un relais avec la ligne `declined-relais:…` affichée par le relais.
    pub async fn add_relay(self: &Arc<Self>, ticket: &str, label: &str) -> Res<RelayConfig> {
        self.pair_relay(ticket, label, false).await
    }

    async fn pair_relay(self: &Arc<Self>, ticket: &str, label: &str, lent: bool) -> Res<RelayConfig> {
        let t: PairingTicket = ticket.parse().map_err(|m: &str| Fail(format!("Ligne d'appairage incorrecte : {m}.")))?;
        let url = t.relay_url.clone();
        let desc = |token: String| RelayDesc { url: t.relay_url.clone(), token: Some(token), onion: t.onion.clone() };
        let Some(reach) = desc(String::new()).address(self.tor()) else { return Err(TOR_ONLY.into()) };
        // Mon relais a gagné une adresse ordinaire : je garde ma boîte et mes messages, la ligne ne sert pas.
        if !lent && self.upgrade_relay(&desc(String::new()), *t.mailbox_node.as_bytes()).await? {
            let st = self.st.lock().await;
            let r = st.relays.iter().find(|r| url_of(&r.desc) == url.to_string()).ok_or(Fail::from("relais"))?;
            return Ok(view_relay(r, None, None));
        }
        let same = |r: &RelayRec| RelayDesc::parse(&r.desc).is_some_and(|x| x.same(&desc(String::new())));
        if self.st.lock().await.relays.iter().filter(|r| !same(r)).count() >= 3 {
            return Err("Trois relais au maximum : retires-en un d'abord.".into());
        }
        // Avant d'avoir le vrai jeton, le code d'appairage ouvre le relais. Une boîte prêtée arrive sur un relais
        // auquel je suis déjà relié : la liaison en cours suffit, et une deuxième avec la même identité la
        // couperait. Sinon, un réseau neuf à chaque essai, car celui
        // qui tourne garderait le code de l'essai d'avant (voir `renew_net`).
        let temp = if lent {
            self.net().insert_relay(&desc(t.code.clone())).await;
            None
        } else {
            let hidden = self.net().is_hidden() && !self.tor();
            Some(Net::start(self.device_secret, NetOptions { relays: vec![desc(t.code.clone())], tor_proxy: self.tor_proxy.clone(), hidden, ..Default::default() }).await?)
        };
        let net = temp.as_ref().map_or_else(|| self.net(), |(n, _)| n.clone());
        let addr = MailboxAddr { relay_url: reach, node: t.mailbox_node };
        // Ne pas le joindre et être refusé sont deux choses : dans le premier cas, le code sert encore.
        let join = async {
            loop {
                match MailboxClient::connect(net.endpoint(), &addr).await {
                    Ok(c) => return c,
                    Err(x) => tracing::debug!("relais pas encore joint : {x}"),
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        };
        // Refusé dès la porte : inutile d'attendre la fin du délai.
        let denied = async {
            while temp.is_none() || !net.relay_denied() {
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        };
        let mut expired = false;
        let pairing = async {
            let c = tokio::time::timeout(Duration::from_secs(if self.tor() { 120 } else { 20 }), join).await.ok()?;
            tokio::time::timeout(Duration::from_secs(30), c.pair(Some(&t.code))).await.ok()
        };
        let paired = tokio::select! {
            r = pairing => r,
            _ = denied => { expired = true; None }
        };
        if let Some((n, _)) = &temp {
            let _ = tokio::time::timeout(Duration::from_secs(3), n.shutdown()).await;
        }
        let p = paired
            .ok_or_else(|| Fail::from(if expired { "Cette ligne a expiré ou a déjà servi. Relance la commande d'appairage et colle la nouvelle ligne." } else if self.tor() { "Pas de réponse du relais à travers Tor. Ta ligne n'a pas servi : vérifie que le relais est allumé, puis réessaie dans une minute." } else { "Pas de réponse du relais. Vérifie son adresse et le port 443." }))?
            .map_err(|x| Fail(format!("Le relais a refusé l'appairage ({x}). Le code ne sert qu'une fois : relance la commande d'appairage.")))?;
        let desc = desc(declined_relay::common::relay_token_to_auth_string(&p.relay_token));
        if temp.is_none() {
            self.net().insert_relay(&desc).await;
        }
        let mut st = self.st.lock().await;
        if lent && st.relays.iter().any(|r| r.mailbox.is_some()) {
            // J'ai relié mon propre relais pendant ce temps : il passe avant ce qu'on me prête.
            return Err("boîte déjà là".into());
        }
        let d = desc.to_string();
        st.relays.retain(|r| RelayDesc::parse(&r.desc).is_none_or(|x| !x.same(&desc)));
        // Une seule boîte aux lettres : la plus récente.
        for r in &mut st.relays {
            r.mailbox = None;
        }
        st.store.put("no_gift", &false)?;
        let label = if label.trim().is_empty() { "Mon relais".to_string() } else { label.trim().chars().take(40).collect() };
        st.relays.insert(0, RelayRec { desc: d.clone(), label, mailbox: Some(MyMailbox { relay: d, node: *t.mailbox_node.as_bytes(), mailbox: p.mailbox, lent }) });
        st.store.put("relays", &st.relays)?;
        st.direct.clear();
        st.refresh_card()?;
        for u in st.everyone() {
            st.share_mailbox(&u);
        }
        let v = view_relay(&st.relays[0], None, None);
        drop(st);
        *self.owner.lock().await = None;
        if temp.is_some() {
            self.renew_net().await?;
        }
        Ok(v)
    }

    /// Un de mes relais n'était joignable que par Tor et `new` lui donne une adresse ordinaire : la prend si elle
    /// mène bien à lui (`node`, sa boîte aux lettres, le prouve par sa clé). Rend `false` si rien n'est à changer.
    async fn upgrade_relay(self: &Arc<Self>, new: &RelayDesc, node: [u8; 32]) -> Res<bool> {
        let better = |s: &str| RelayDesc::parse(s).and_then(|d| d.with_address_of(new));
        let Some(mut probe) = self.st.lock().await.relays.iter().find_map(|r| better(&r.desc)) else { return Ok(false) };
        // Avec Tor aussi, c'est l'adresse ordinaire qu'on vérifie, par une sortie de Tor.
        probe.onion = None;
        let Some(reach) = probe.address(self.tor()) else { return Ok(false) };
        let hidden = self.net().is_hidden() && !self.tor();
        let (net, _rx) = Net::start(rand::random(), NetOptions { relays: vec![probe], tor_proxy: self.tor_proxy.clone(), hidden, ..Default::default() }).await?;
        let addr = MailboxAddr { relay_url: reach, node: EndpointId::from_bytes(&node).map_err(e)? };
        let join = async {
            while MailboxClient::connect(net.endpoint(), &addr).await.is_err() {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        };
        let ok = tokio::time::timeout(Duration::from_secs(if self.tor() { 60 } else { 15 }), join).await.is_ok();
        let _ = tokio::time::timeout(Duration::from_secs(3), net.shutdown()).await;
        if !ok {
            return Ok(false);
        }
        {
            let mut st = self.st.lock().await;
            for r in &mut st.relays {
                if let Some(d) = better(&r.desc) {
                    r.desc = d.to_string();
                }
                if let Some(m) = &mut r.mailbox {
                    if let Some(d) = better(&m.relay) {
                        m.relay = d.to_string();
                    }
                }
            }
            st.store.put("relays", &st.relays)?;
            st.refresh_card()?;
            for u in st.everyone() {
                st.share_mailbox(&u);
            }
        }
        *self.owner.lock().await = None;
        self.renew_net().await?;
        Ok(true)
    }

    /// Mon relais, connu par Tor seulement, a-t-il gagné une adresse ordinaire ? Je ne crois que lui, ou la personne
    /// qui me l'a donné si je n'y ai pas de boîte. N'importe quel autre ami pourrait m'envoyer chez lui.
    async fn follow_relays(self: &Arc<Self>) {
        let (mine, giver) = {
            let st = self.st.lock().await;
            let only = |r: &&RelayRec| RelayDesc::parse(&r.desc).is_some_and(|d| d.tor_only());
            let Some(r) = st.relays.iter().find(only) else { return };
            (r.clone(), st.store.get::<(String, Uid)>("relay_from").ok().flatten())
        };
        let found = match &mine.mailbox {
            Some(m) => {
                let Ok((c, id)) = self.owner_client().await else { return };
                match tokio::time::timeout(Duration::from_secs(10), c.addresses(id)).await {
                    Ok(Ok((url, onion))) => RelayDesc::parse(&format!("{url}##{}", onion.unwrap_or_default())).map(|d| (d, m.node)),
                    _ => return,
                }
            }
            None => {
                let st = self.st.lock().await;
                giver.filter(|(desc, _)| *desc == mine.desc).and_then(|(_, uid)| {
                    let c = st.contacts.get(&uid)?;
                    let old = RelayDesc::parse(&mine.desc)?;
                    let new = c.card.relays.iter().filter_map(|r| RelayDesc::parse(r)).find(|d| old.with_address_of(d).is_some())?;
                    Some((new, c.rec.mailbox.as_ref()?.relay_node_id))
                })
            }
        };
        if let Some((new, node)) = found.filter(|(d, _)| !d.tor_only()) {
            match self.upgrade_relay(&new, node).await {
                Ok(done) => tracing::info!("nouvelle adresse de relais : {done}"),
                Err(x) => tracing::warn!("nouvelle adresse de relais : {x}"),
            }
        }
    }

    pub async fn remove_relay(&self, url: &str) -> Res<()> {
        let is_mine = self.st.lock().await.relays.iter().any(|r| r.mailbox.is_some() && url_of(&r.desc) == url);
        if is_mine {
            if let Ok((c, m)) = self.owner_client().await {
                let _ = c.delete_mailbox(m).await;
            }
            // Je n'en veux plus : qu'on ne me la propose pas à nouveau.
            self.st.lock().await.store.put("no_gift", &true)?;
            *self.owner.lock().await = None;
        }
        let mut st = self.st.lock().await;
        let gone: Vec<_> = st.relays.iter().filter(|r| url_of(&r.desc) == url).filter_map(|r| RelayDesc::parse(&r.desc)).collect();
        st.relays.retain(|r| url_of(&r.desc) != url);
        st.store.put("relays", &st.relays)?;
        st.refresh_card()?;
        if is_mine {
            for u in st.everyone() {
                if let Some(c) = st.contacts.get_mut(&u) {
                    c.rec.my_token = None;
                }
                st.share_mailbox(&u);
            }
        }
        drop(st);
        for d in gone {
            self.net().remove_relay(&d).await;
        }
        Ok(())
    }

    pub async fn list_relays(&self) -> Vec<RelayConfig> {
        let relays = self.st.lock().await.relays.clone();
        let home = self.net().home_relays();
        let up = self.net().relay_connected();
        let usage = match self.owner_client().await {
            Ok((c, m)) => tokio::time::timeout(Duration::from_secs(4), c.status(m)).await.ok().and_then(|r| r.ok()),
            Err(_) => None,
        };
        relays
            .iter()
            .map(|r| {
                let on = RelayDesc::parse(&r.desc).and_then(|d| d.address(self.tor())).is_some_and(|u| home.contains(&u)) && up;
                let u = usage.as_ref().filter(|_| r.mailbox.is_some()).map(|s| MailboxUsage { used_bytes: s.used_bytes, quota_bytes: s.limits.mailbox_quota_bytes, waiting: s.complete_blobs });
                view_relay(r, Some(on || u.is_some()), u)
            })
            .collect()
    }

    /// Mesure un aller-retour réel avec le relais.
    pub async fn test_relay(&self, url: &str) -> serde_json::Value {
        let rec = self.st.lock().await.relays.iter().find(|r| url_of(&r.desc) == url).cloned();
        let Some(rec) = rec else { return serde_json::json!({ "ok": false, "latencyMs": null, "error": "Relais inconnu." }) };
        let t = Instant::now();
        let ok = match &rec.mailbox {
            Some(_) => match self.owner_client().await {
                Ok((c, m)) => c.status(m).await.is_ok(),
                Err(_) => false,
            },
            None => {
                let d = RelayDesc::parse(&rec.desc);
                match d {
                    Some(d) => match self.throwaway(&d).await {
                        Ok(ep) => tokio::time::timeout(Duration::from_secs(8), ep.online()).await.is_ok(),
                        Err(_) => false,
                    },
                    None => false,
                }
            }
        };
        let ms = t.elapsed().as_millis() as u64;
        if ok {
            serde_json::json!({ "ok": true, "latencyMs": ms })
        } else {
            serde_json::json!({ "ok": false, "latencyMs": null, "error": if RelayDesc::parse(&rec.desc).is_some_and(|d| d.address(self.tor()).is_none()) { TOR_ONLY } else if self.tor() { "Le relais ne répond pas à travers Tor : vérifie qu'il est allumé." } else { "Le relais ne répond pas : vérifie qu'il est allumé et que le port 443 est bien redirigé." } })
        }
    }

    // ------------------------------------------------------------ déposer

    async fn throwaway(&self, d: &RelayDesc) -> Res<Endpoint> {
        self.depositors.throwaway(d).await
    }

    async fn depositor(&self, mb: &MailboxAddress) -> Res<MailboxClient> {
        self.depositors.client(&self.reachable(mb).await).await
    }

    /// Boîte annoncée par la seule adresse Tor d'un relais que je connais aussi sous son adresse ordinaire.
    async fn reachable(&self, mb: &MailboxAddress) -> MailboxAddress {
        let mut mb = mb.clone();
        if let Some(d) = RelayDesc::parse(&mb.relay).filter(|d| d.tor_only() && !self.tor()) {
            let st = self.st.lock().await;
            if let Some(b) = st.relays.iter().filter_map(|r| RelayDesc::parse(&r.desc)).find_map(|m| d.with_address_of(&m)) {
                mb.relay = b.to_string();
            }
        }
        mb
    }

    pub async fn deposit_raw(&self, mb: &MailboxAddress, id: [u8; 16], wants_ack: bool, items: Vec<Vec<u8>>) -> Res<()> {
        self.deposit_env(mb, Envelope { id, wants_ack, from_node: self.net().node_id(), items, filler: Vec::new() }).await
    }

    /// Fausse enveloppe : le relais ne la distingue pas d'une vraie.
    pub(crate) async fn deposit_filler(&self, mb: &MailboxAddress, filler: Vec<u8>) -> Res<()> {
        self.deposit_env(mb, Envelope { id: declined_crypto::random_id(), wants_ack: false, from_node: self.net().node_id(), items: Vec::new(), filler }).await
    }

    async fn deposit_env(&self, mb: &MailboxAddress, env: Envelope) -> Res<()> {
        self.depositors.deposit(&self.reachable(mb).await, env).await
    }

    /// Dépose la file d'attente d'une personne absente dans sa boîte aux lettres.
    pub async fn deposit(self: &Arc<Self>, uid: &str) -> Res<()> {
        let mb = self.st.lock().await.contacts.get(uid).and_then(|c| c.rec.mailbox.clone());
        let Some(mb) = mb else { return Err("absent, sans boîte aux lettres".into()) };
        let gate = format!("mb:{uid}");
        if self.in_backoff(&gate) {
            return Ok(());
        }
        loop {
            // La connexion d'abord : chiffrer pour rien userait des clés de session.
            self.depositor(&mb).await.inspect_err(|_| self.hold(&gate, 30))?.close();
            let (items, seqs, tracks, wants_ack) = {
                let mut st = self.st.lock().await;
                let queue: Vec<OutItem> = st.outbox.get(uid).map(|q| q.iter().filter(|i| i.durable && i.deposited.is_none()).cloned().collect()).unwrap_or_default();
                let (mut items, mut seqs, mut tracks, mut size) = (Vec::new(), Vec::new(), Vec::new(), 0);
                let mut wants_ack = false;
                for i in queue {
                    if size > 0 && size + i.payload.len() > ENVELOPE_MAX {
                        break;
                    }
                    size += i.payload.len();
                    wants_ack |= !matches!(decode(&i.payload), Ok(AppPayload::EnvelopeAck(_)));
                    items.push(st.encrypt_for(uid, &i.payload)?.1);
                    seqs.push(i.seq);
                    tracks.extend(i.track);
                }
                (items, seqs, tracks, wants_ack)
            };
            if items.is_empty() {
                return Ok(());
            }
            let envelope = declined_crypto::random_id();
            let env = Envelope { id: envelope, wants_ack, from_node: self.net().node_id(), items, filler: Vec::new() };
            self.pace.real();
            self.deposit_env(&mb, env).await.inspect_err(|_| self.hold(&gate, 60))?;
            let mut st = self.st.lock().await;
            let mut files = Vec::new();
            st.deposited(uid, &seqs, envelope, wants_ack);
            for (chan, msg) in tracks {
                if let Some(m) = st.log(&chan).get(&msg) {
                    files.extend(m.attachments.iter().map(|a| a.id.clone()));
                }
            }
            // Noté sur le disque : verrouiller ou éteindre au milieu d'un gros fichier ne le fait pas oublier.
            for f in &files {
                let _ = st.store.put_record("file_out", &format!("{uid}/{f}"), &now_ms());
            }
            drop(st);
            self.deposit_files().await;
        }
    }

    /// Dépose les fichiers promis aux absents, un seul à la fois par personne et par fichier.
    pub(crate) async fn deposit_files(self: &Arc<Self>) {
        let todo: Vec<(String, MailboxAddress)> = {
            let st = self.st.lock().await;
            let list = st.store.list_records::<i64>("file_out").unwrap_or_default();
            list.into_iter()
                .filter_map(|(k, at)| {
                    let c = st.contacts.get(k.split_once('/')?.0);
                    // Revenue en ligne, elle prend le fichier chez moi directement.
                    let over = at < now_ms() - 14 * 86_400_000 || c.is_none_or(|c| c.online);
                    if over {
                        let _ = st.store.delete_record("file_out", &k);
                        return None;
                    }
                    Some((k, c?.rec.mailbox.clone()?))
                })
                .collect()
        };
        for (k, mb) in todo {
            if self.in_backoff(&k) || !self.depositing.lock().unwrap().insert(k.clone()) {
                continue;
            }
            let me = self.clone();
            self.spawn(async move {
                let (uid, file) = k.split_once('/').unwrap_or_default();
                match me.deposit_file(uid, &mb, file).await {
                    Ok(()) => drop(me.st.lock().await.store.delete_record("file_out", &k)),
                    Err(x) => {
                        tracing::info!("fichier non déposé : {x}");
                        me.hold(&k, 120);
                    }
                }
                me.depositing.lock().unwrap().remove(&k);
            });
        }
    }

    pub(crate) fn hold(&self, key: &str, secs: u64) {
        self.backoff.lock().unwrap().insert(key.into(), (Instant::now() + Duration::from_secs(secs), 0));
    }

    /// Le fichier (déjà chiffré par blocs) attend l'absent dans sa boîte.
    async fn deposit_file(&self, uid: &str, mb: &MailboxAddress, id: &str) -> Res<()> {
        let (pad, rec) = {
            let st = self.st.lock().await;
            (st.settings.disguise_files, st.file(id).filter(|r| r.complete() && r.size <= MAILBOX_FILE_LIMIT.min((st.settings.offline_file_max_mb as u64) << 20)))
        };
        // Supprimé, ou trop gros pour la boîte aux lettres : il se transmettra en direct.
        let Some(rec) = rec else { return Ok(()) };
        let (total, reader) = self.sealed_reader(id, rec, pad);
        let blob = new_blob_id();
        let c = self.depositor(mb).await?;
        let d = Deposit { mailbox: mb.mailbox_id, token: deposit_token(&mb.secret), blob, total_len: total, offset: 0, ttl_secs: 0 };
        c.deposit(&d, reader).await.map_err(e)?;
        c.close();
        let mut st = self.st.lock().await;
        st.enqueue(uid, &AppPayload::FileInMailbox { file: id.into(), blob, size: total }, true, None);
        Ok(())
    }

    // ------------------------------------------------------------ relever

    pub(crate) async fn mailbox_loop(self: Arc<Self>) {
        let mut wait = 1;
        let mut renewed: Option<Instant> = None;
        let mut followed = Instant::now();
        loop {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            // Mon relais refuse un jeton d'avant, gardé par la liaison : un réseau neuf présente le bon.
            if self.net().relay_denied() && renewed.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
                renewed = Some(Instant::now());
                if let Err(x) = self.renew_net().await {
                    tracing::warn!("réseau : {x}");
                }
            }
            if followed.elapsed() > Duration::from_secs(20) {
                self.follow_relays().await;
                followed = Instant::now();
            }
            let gift = self.st.lock().await.gift.take();
            if let Some((from, ticket)) = gift {
                self.accept_gift(&from, &ticket).await;
            }
            if self.st.lock().await.relays.iter().all(|r| r.mailbox.is_none()) {
                wait = 5;
                continue;
            }
            wait = match self.check_mailbox().await {
                // Avec Tor, le dépôt prend déjà quelques secondes : on relève plus souvent (la liaison est
                // ouverte, une relève vide coûte un seul petit échange).
                Ok(()) => match self.st.lock().await.settings.mailbox_seconds as u64 {
                    0 if self.tor() => 4,
                    0 => 10,
                    n => n,
                },
                Err(x) => {
                    tracing::debug!("boîte aux lettres : {x}");
                    *self.owner.lock().await = None;
                    if self.tor() { 5 } else { 20 }
                }
            };
        }
    }

    /// Une boîte sur le relais de quelqu'un que je connais : mes messages m'y attendront quand mon PC est éteint.
    async fn accept_gift(self: &Arc<Self>, from: &str, ticket: &str) {
        let name = self.st.lock().await.name_of(from);
        match self.pair_relay(ticket, &format!("Relais de {name}"), true).await {
            Ok(_) => self.st.lock().await.toast("info", format!("{name} te prête son relais : tes messages t'y attendront, chiffrés, quand ton PC est éteint. Tu peux le retirer dans les paramètres.")),
            Err(x) => tracing::info!("boîte offerte : {x}"),
        }
    }

    /// Le relais ne connaît plus ma boîte (reprise par qui me la prêtait, ou relais réinstallé) : mes contacts
    /// doivent cesser d'y déposer, et on peut m'en offrir une autre.
    async fn mailbox_gone(&self, mailbox: [u8; 32]) -> Res<()> {
        *self.owner.lock().await = None;
        let mut st = self.st.lock().await;
        for r in st.relays.iter_mut().filter(|r| r.mailbox.as_ref().is_some_and(|m| m.mailbox == mailbox)) {
            r.mailbox = None;
        }
        st.store.put("relays", &st.relays)?;
        for u in st.everyone() {
            if let Some(c) = st.contacts.get_mut(&u) {
                c.rec.my_token = None;
            }
            st.share_mailbox(&u);
        }
        st.toast("warning", "Ta boîte aux lettres n'existe plus sur le relais. En attendant une autre, tes amis et toi devez être en ligne en même temps.");
        Ok(())
    }

    /// Propose une boîte sur MON relais à ceux qui n'en ont pas, et retire celles des personnes qui ne sont
    /// plus dans mon entourage. Le relais ne l'accepte que de la personne qui l'a installé.
    async fn offer_mailboxes(&self, c: &MailboxClient, mailbox: [u8; 32]) {
        const AGAIN: i64 = 3_600_000;
        let (offer, evict, mine) = {
            let st = self.st.lock().await;
            let on = st.settings.share_relay && !st.persona;
            let offer: Vec<(Uid, [u8; 32])> = st
                .contacts
                .iter()
                .filter(|(u, c)| on && c.online && !c.transient && c.rec.mailbox.is_none() && st.gifts.get(*u).is_none_or(|g| g.0 < now_ms() - AGAIN) && st.shares_relay_with(u))
                .map(|(u, c)| (u.clone(), c.node))
                .take(10)
                .collect();
            let evict: Vec<(Uid, [u8; 32])> = st.gifts.iter().filter(|(u, _)| !on || !st.shares_relay_with(u)).map(|(u, g)| (u.clone(), g.1)).collect();
            (offer, evict, st.relays.iter().find_map(|r| r.mailbox.clone()))
        };
        for (u, node) in evict {
            if c.evict(mailbox, node).await.is_ok() {
                let mut st = self.st.lock().await;
                st.gifts.remove(&u);
                let _ = st.store.put("gifts", &st.gifts);
            }
        }
        let Some(m) = mine.filter(|_| !offer.is_empty()) else { return };
        let (Some(d), Ok(service)) = (RelayDesc::parse(&m.relay), EndpointId::from_bytes(&m.node)) else { return };
        for (u, node) in offer {
            // Refusé : cette boîte est elle-même prêtée par quelqu'un.
            let Ok(code) = c.invite(mailbox, node).await else { return };
            let ticket = PairingTicket { relay_url: d.url.clone(), onion: d.onion.clone(), mailbox_node: service, code };
            let mut st = self.st.lock().await;
            st.gifts.insert(u.clone(), (now_ms(), node));
            let _ = st.store.put("gifts", &st.gifts);
            st.enqueue(&u, &AppPayload::RelayGift(ticket.to_string()), false, None);
        }
    }

    pub async fn check_mailbox(&self) -> Res<()> {
        let (c, mailbox) = self.owner_client().await?;
        if std::mem::take(&mut self.st.lock().await.tokens_dirty) {
            if let Err(x) = self.declare_tokens(&c, mailbox).await {
                self.st.lock().await.tokens_dirty = true;
                return Err(x);
            }
        }
        self.offer_mailboxes(&c, mailbox).await;
        let mut after = 0;
        loop {
            let page = tokio::time::timeout(Duration::from_secs(20), c.list(mailbox, after, 200)).await.map_err(e)?;
            if page.as_ref().err().and_then(|x| x.code()) == Some(ErrorCode::Unauthorized) {
                self.mailbox_gone(mailbox).await?;
            }
            let (blobs, more) = page.map_err(e)?;
            // Un relais qui répète la même page ferait tourner la relève sans fin.
            if more && blobs.iter().all(|b| b.seq <= after) {
                return Err("liste incohérente".into());
            }
            for b in &blobs {
                after = after.max(b.seq);
                if self.seen_blobs.lock().unwrap().contains(&b.blob) {
                    continue;
                }
                let owner = {
                    let st = self.st.lock().await;
                    st.contacts.iter().find_map(|(u, c)| c.rec.my_token.filter(|t| token_hash(&deposit_token(t)) == b.token_hash).map(|t| (u.clone(), t)))
                };
                let Some((owner, token)) = owner else {
                    // Jeton d'une personne retirée : on jette sans lire.
                    let _ = c.ack(mailbox, &[b.blob]).await;
                    continue;
                };
                if b.total_len > ENVELOPE_MAX as u64 * 3 {
                    self.seen_blobs.lock().unwrap().insert(b.blob); // un fichier, relevé à part
                    continue;
                }
                let raw = c.fetch_to_vec(mailbox, b.blob, ENVELOPE_MAX as u64 * 3).await.map_err(e)?;
                let env = secretbox::open(&envelope_key(&token), ENVELOPE, &mailbox, &raw).ok().and_then(|p| decode::<Envelope>(&p).ok());
                let Some(env) = env else {
                    self.seen_blobs.lock().unwrap().insert(b.blob);
                    continue;
                };
                // Si le traitement précédent de ce dépôt a fait tomber l'appli, on ne recommence pas.
                let busy = hex::encode(b.blob);
                let crashed = {
                    let st = self.st.lock().await;
                    let was = st.store.get::<String>("mailbox_busy").ok().flatten();
                    st.store.put("mailbox_busy", &busy)?;
                    was.as_deref() == Some(busy.as_str())
                };
                let mut kept = true;
                if crashed {
                    tracing::error!("dépôt ignoré : il a déjà interrompu l'appli");
                } else {
                    // Heure arrondie à la minute par le relais : la fin de cette minute.
                    kept = self.take_envelope(&owner, env, (b.deposited_at.min(1 << 40) as i64) * 1000 + 59_999).await;
                }
                self.st.lock().await.store.put("mailbox_busy", "")?;
                if !kept {
                    return Err(DISK.into());
                }
                // Effacé du relais seulement après enregistrement ici.
                c.ack(mailbox, &[b.blob]).await.map_err(e)?;
            }
            if !more {
                return Ok(());
            }
        }
    }

    /// `owner` : la personne à qui j'avais donné ce jeton. Elle ne peut déposer qu'en son nom.
    /// Rend `false` si ce PC n'a pas pu l'enregistrer : le relais doit le garder.
    async fn take_envelope(&self, owner: &str, env: Envelope, at: i64) -> bool {
        let mut st = self.st.lock().await;
        if st.contacts.get(owner).is_none_or(|c| c.node != env.from_node) {
            tracing::warn!("dépôt au nom d'un autre appareil : ignoré");
            return true;
        }
        let id = hex::encode(env.id);
        let done = st.store.get_record::<i64>("envelope", &id).ok().flatten().is_some();
        let mut lost = false;
        if !done {
            for i in &env.items {
                st.arrived = Some(at);
                let r = st.receive(env.from_node, i);
                st.arrived = None;
                match r {
                    Ok(()) => {}
                    // Clé à revérifier : pas d'accusé, l'expéditeur garde tout.
                    Err(x) if x.0 == LATER => return true,
                    Err(x) if x.0 == DISK => return false,
                    Err(x) => {
                        tracing::info!("dépôt illisible : {x}");
                        lost = true;
                    }
                }
            }
        }
        if lost {
            // On ouvre une session neuve à côté des autres (sans rien jeter), et on n'accuse pas
            // réception : l'expéditeur renverra ce qui manque.
            if st.open_session(owner).is_ok() {
                if let Some(c) = st.contacts.get_mut(owner) {
                    c.rec.sent_rev = 0;
                }
                st.greet(owner);
            }
            return true;
        }
        let _ = st.store.put_record("envelope", &id, &now_ms());
        if env.wants_ack {
            st.enqueue(owner, &AppPayload::EnvelopeAck(vec![env.id]), true, None);
        }
        true
    }

    /// Aligne les jetons connus du relais sur mes contacts actuels.
    async fn declare_tokens(&self, c: &MailboxClient, mailbox: [u8; 32]) -> Res<()> {
        let want: HashSet<[u8; 32]> = {
            let st = self.st.lock().await;
            st.everyone().iter().filter_map(|u| st.contacts.get(u)).filter_map(|c| c.rec.my_token).map(|t| token_hash(&deposit_token(&t))).collect()
        };
        let have: HashSet<[u8; 32]> = c.list_tokens(mailbox).await.map_err(e)?.into_iter().map(|t| t.token_hash).collect();
        for h in want.difference(&have) {
            c.register_token(mailbox, *h, TokenPolicy { quota_bytes: TOKEN_QUOTA, expires_at: None }).await.map_err(e)?;
        }
        for h in have.difference(&want) {
            c.revoke_token(mailbox, *h, true).await.map_err(e)?;
        }
        Ok(())
    }
}

fn mailbox_addr(relay: &str, node: &[u8; 32], tor: bool) -> Res<MailboxAddr> {
    let d = RelayDesc::parse(relay).ok_or(Fail::from("relais"))?;
    Ok(MailboxAddr { relay_url: d.address(tor).ok_or(Fail::from(TOR_ONLY))?, node: EndpointId::from_bytes(node).map_err(e)? })
}

pub fn url_of(desc: &str) -> String {
    desc.split('#').next().unwrap_or("").to_string()
}

impl State {
    /// Mes relais tels qu'ils sont enregistrés, sans rien demander au réseau.
    pub fn relay_list(&self) -> Vec<RelayConfig> {
        self.relays.iter().map(|r| view_relay(r, None, None)).collect()
    }
}

fn view_relay(r: &RelayRec, online: Option<bool>, mailbox: Option<MailboxUsage>) -> RelayConfig {
    RelayConfig { url: url_of(&r.desc), label: r.label.clone(), is_mine: r.mailbox.is_some(), online, mailbox }
}
