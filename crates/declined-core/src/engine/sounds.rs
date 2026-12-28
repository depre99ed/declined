//! Table de sons : ce qu'un fichier de son a le droit d'être, et qui peut en jouer.
//!
//! Un son reçu vient d'un inconnu possible. Il n'est accepté que sous une forme unique (Opus dans Ogg,
//! réécrit par [`clean`]) : ni nom, ni date, ni réglage de volume caché, ni durée qui mente.

use std::sync::Arc;
use std::time::{Duration, Instant};

use declined_proto::wire::{AppPayload, AssetHash, VoiceMsg};
use serde::{Deserialize, Serialize};

use super::state::*;
use super::voice::Peer;
use crate::ids;
use crate::model::*;

pub const MAX_SOUND: usize = 512 << 10;
const MAX_SOUND_MS: u64 = 5_000;
/// Livrés avec l'appli : tout le monde les a.
pub const BUILTIN: [&str; 6] = ["builtin:goutte", "builtin:ressort", "builtin:victoire", "builtin:rate", "builtin:suspense", "builtin:grillons"];
/// Rafales permises : (d'un coup, puis par seconde), par personne. Un peu moins à l'envoi, pour que le réseau
/// ait le droit de varier. Au-delà, un appareil trafiqué ne peut pas noyer l'appel.
const TURNS: (f32, f32) = (20.0, 10.0);
const MY_TURNS: (f32, f32) = (15.0, 8.0);
/// Liaison lente : au-delà, les sons suivants arriveraient bien après coup. On les saute pour cette personne.
const MAX_QUEUED: usize = 6;

const RATE_MS: u64 = 48;
const MAX_PACKET: usize = 8 << 10;
const MAX_SKIP: u16 = 5_760;

struct Opus {
    channels: u8,
    skip: u16,
    packets: Vec<Vec<u8>>,
    /// Position annoncée de la fin, en échantillons.
    end: u64,
}

/// Durée d'un paquet Opus en échantillons (RFC 6716, § 3).
fn samples(p: &[u8]) -> Option<u64> {
    let toc = *p.first()?;
    let (config, size) = (toc >> 3, (toc >> 3 & 3) as usize);
    let one: u64 = match config {
        0..=11 => [480, 960, 1920, 2880][size],
        12..=15 => [480, 960][size & 1],
        _ => [120, 240, 480, 960][size],
    };
    let n = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => (*p.get(1)? & 0x3f) as u64,
    };
    (n > 0 && n * one <= 5_760).then_some(n * one)
}

fn read(b: &[u8]) -> Option<Opus> {
    let (mut packets, mut part, mut serial, mut end, mut at) = (Vec::new(), Vec::new(), None, 0, 0);
    while at < b.len() {
        let h = b.get(at..at + 27)?;
        if &h[..5] != b"OggS\0" || *serial.get_or_insert(&h[14..18]) != &h[14..18] || (h[5] & 1 == 1) != !part.is_empty() {
            return None;
        }
        let granule = u64::from_le_bytes(h[6..14].try_into().ok()?);
        let lacing = b.get(at + 27..at + 27 + h[26] as usize)?;
        at += 27 + lacing.len();
        for l in lacing {
            part.extend_from_slice(b.get(at..at + *l as usize)?);
            at += *l as usize;
            if part.len() > MAX_PACKET && packets.len() != 1 {
                return None;
            }
            if *l < 255 {
                packets.push(std::mem::take(&mut part));
            }
        }
        // −1 : aucun paquet ne finit dans cette page.
        if granule != u64::MAX {
            end = granule;
        }
    }
    if packets.len() < 3 || !part.is_empty() {
        return None;
    }
    let audio = packets.split_off(2);
    let head = &packets[0];
    // Une seule voie ou deux, sans table de canaux.
    let ok = head.len() == 19 && head.starts_with(b"OpusHead") && head[8] & 0xf0 == 0 && (1..=2).contains(&head[9]) && head[18] == 0 && packets[1].starts_with(b"OpusTags");
    let skip = u16::from_le_bytes([*head.get(10)?, *head.get(11)?]);
    (ok && skip <= MAX_SKIP).then(|| Opus { channels: head[9], skip, packets: audio, end })
}

fn crc(b: &[u8]) -> u32 {
    b.iter().fold(0u32, |c, x| (0..8).fold(c ^ (*x as u32) << 24, |c, _| if c >> 31 == 1 { c << 1 ^ 0x04c1_1db7 } else { c << 1 }))
}

fn page(out: &mut Vec<u8>, flags: u8, granule: u64, seq: &mut u32, packets: &[&[u8]]) {
    let start = out.len();
    out.extend_from_slice(b"OggS\0");
    out.push(flags);
    out.extend_from_slice(&granule.to_le_bytes());
    out.extend_from_slice(b"dcld");
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    let lacing: Vec<u8> = packets.iter().flat_map(|p| std::iter::repeat_n(255, p.len() / 255).chain([(p.len() % 255) as u8])).collect();
    out.push(lacing.len() as u8);
    out.extend_from_slice(&lacing);
    packets.iter().for_each(|p| out.extend_from_slice(p));
    let sum = crc(&out[start..]);
    out[start + 22..start + 26].copy_from_slice(&sum.to_le_bytes());
    *seq += 1;
}

/// Réécrit un fichier Ogg Opus : même son, rien d'autre. Rend aussi sa durée (ms).
pub fn rewrite(b: &[u8], max_ms: u64) -> Res<(Vec<u8>, u64)> {
    let bad = || Fail::from("Ce fichier audio n'est pas lisible.");
    let mut o = read(b).ok_or_else(bad)?;
    let mut durations = o.packets.iter().map(|p| samples(p)).collect::<Option<Vec<u64>>>().ok_or_else(bad)?;
    let mut total: u64 = durations.iter().sum();
    let end = o.end.min(total);
    // Les encodeurs ajoutent un ou deux paquets de silence après la fin annoncée : ils ne servent à rien.
    while let Some(last) = durations.last().copied().filter(|d| total - d >= end) {
        total -= last;
        durations.pop();
        o.packets.pop();
    }
    let heard = end.saturating_sub(o.skip as u64);
    if heard == 0 {
        return Err(bad());
    }
    if heard > max_ms * RATE_MS {
        return Err("Ce son est trop long.".into());
    }
    let (mut out, mut seq) = (Vec::with_capacity(b.len()), 0);
    let mut head = b"OpusHead\x01".to_vec();
    head.push(o.channels);
    head.extend_from_slice(&o.skip.to_le_bytes());
    head.extend_from_slice(&48_000u32.to_le_bytes());
    head.extend_from_slice(&[0, 0, 0]);
    page(&mut out, 2, 0, &mut seq, &[&head]);
    page(&mut out, 0, 0, &mut seq, &[b"OpusTags\0\0\0\0\0\0\0\0"]);
    let (mut group, mut slots, mut pos) = (Vec::<&[u8]>::new(), 0, 0);
    for (i, p) in o.packets.iter().enumerate() {
        let need = p.len() / 255 + 1;
        if slots + need > 255 {
            page(&mut out, 0, pos, &mut seq, &group);
            group.clear();
            slots = 0;
        }
        group.push(p);
        slots += need;
        pos += durations[i];
    }
    page(&mut out, 4, end, &mut seq, &group);
    Ok((out, heard / RATE_MS))
}

/// Morceau à jouer en direct : un paquet toutes les 20 ms, et s'il est en stéréo.
pub fn track(b: &[u8]) -> Res<(Vec<Vec<u8>>, bool)> {
    let o = read(b).ok_or(Fail::from("Ce fichier n'est pas de l'Ogg Opus lisible."))?;
    if o.packets.is_empty() || o.packets.iter().any(|p| samples(p) != Some(960)) {
        return Err("Il faut de l'Opus en paquets de 20 ms : ffmpeg -i entree.mp3 -c:a libopus -b:a 96k -frame_duration 20 sortie.ogg".into());
    }
    if o.packets.iter().any(|p| p.len() > 480) {
        return Err("Ce fichier a un débit trop élevé : 160 kbit/s au plus.".into());
    }
    Ok((o.packets, o.channels == 2))
}

/// Son à ajouter à la table.
pub fn clean(b: &[u8]) -> Res<Vec<u8>> {
    let (out, _) = rewrite(b, MAX_SOUND_MS).map_err(|e| if e.0.contains("long") { "Un son dure 5 secondes au plus.".into() } else { e })?;
    if out.len() > MAX_SOUND { Err("Ce son est trop lourd : 512 Kio au plus.".into()) } else { Ok(out) }
}

/// Un son reçu doit être exactement ce que [`clean`] aurait produit.
pub fn is_sound(b: &[u8]) -> bool {
    b.len() <= MAX_SOUND && b.starts_with(b"OggS") && clean(b).is_ok_and(|c| c == b)
}

/// Sons de l'appli que chacun peut remplacer chez soi, et leur durée la plus longue (ms).
pub const CUES: [(&str, u64); 17] = [
    ("message", 5_000), ("mention", 5_000), ("friend", 5_000), ("ring_in", 30_000), ("ring_out", 30_000), ("join", 5_000), ("leave", 5_000), ("hangup", 5_000),
    ("mute", 5_000), ("unmute", 5_000), ("deafen", 5_000), ("undeafen", 5_000), ("stream_start", 5_000), ("stream_stop", 5_000), ("launch", 10_000), ("lock", 5_000), ("unlock", 5_000),
];
const MAX_CUE: usize = 1 << 20;

/// Son choisi par la personne pour remplacer `cue`. Il ne quitte jamais son PC, sauf dans son fichier de secours.
pub fn clean_cue(cue: &str, b: &[u8]) -> Res<Vec<u8>> {
    let (_, max) = CUES.iter().find(|(n, _)| *n == cue).ok_or(Fail::from("Ce son n'existe pas."))?;
    let (out, _) = rewrite(b, *max)?;
    if out.len() > MAX_CUE { Err("Ce son est trop lourd : 1 Mio au plus.".into()) } else { Ok(out) }
}

// ---------------------------------------------------------------- mes sons
//
// Ils restent chez moi (et dans mon fichier de secours). Les autres n'en reçoivent les octets que
// lorsque je les joue dans un appel où ils sont, sur leur demande. Dans le réseau, un son perso est
// `mine:<empreinte>:<volume>[:<emoji>]` (`entry:` pour un son d'entrée) dans le même message `Sound`
// que les autres : une 1.0.4 ne le connaît pas et l'ignore.

pub const MAX_MY_SOUNDS: usize = 48;
/// Sons des autres gardés en mémoire (jamais sur le disque).
const HEARD: usize = 24;
/// Un son demandé qui arrive plus tard n'est plus joué : le moment est passé.
const LATE: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MySound {
    pub name: String,
    pub emoji: Option<String>,
    pub volume: u8,
    pub at: i64,
    pub bytes: Vec<u8>,
}

/// Un son perso tel qu'il est annoncé.
#[derive(Debug, Clone, PartialEq)]
pub struct Announce {
    pub entry: bool,
    pub hash: String,
    pub volume: u8,
    pub emoji: Option<String>,
}

/// Un son attendu de quelqu'un.
pub struct Wanted {
    what: Announce,
    chan: String,
    at: Instant,
}

/// Un emoji, pas du texte : affiché chez les autres.
pub fn valid_emoji(e: &str) -> bool {
    !e.is_empty() && e.len() <= 64 && e.chars().count() <= 16 && ids::clean_text(e) && !e.chars().any(|c| c.is_alphabetic() || c.is_whitespace() || c == ':')
}

impl Announce {
    pub fn parse(id: &str) -> Option<Announce> {
        let (entry, rest) = id.strip_prefix("mine:").map(|r| (false, r)).or_else(|| id.strip_prefix("entry:").map(|r| (true, r)))?;
        let mut it = rest.splitn(3, ':');
        let hash = it.next().filter(|h| ids::valid_hex(h, 64))?.to_string();
        let volume = it.next()?.parse::<u8>().ok().filter(|v| *v <= 100)?;
        let emoji = match it.next() {
            None => None,
            Some(e) => Some(Some(e).filter(|e| valid_emoji(e))?.to_string()),
        };
        Some(Announce { entry, hash, volume, emoji })
    }

    fn write(&self) -> String {
        let kind = if self.entry { "entry" } else { "mine" };
        let emoji = self.emoji.as_ref().map(|e| format!(":{e}")).unwrap_or_default();
        format!("{kind}:{}:{}{emoji}", self.hash, self.volume)
    }

    fn heard(&self) -> HeardSound {
        HeardSound { url: format!("{}/s/{}", super::view::BLOB_BASE, self.hash), emoji: self.emoji.clone(), volume: self.volume, entry: self.entry }
    }
}

/// Version annoncée plus ancienne que celle-ci ? Illisible ou inconnue : on ne dit rien.
fn older(v: &str, than: [u32; 3]) -> bool {
    let n: Vec<u32> = v.split('.').map_while(|p| p.parse().ok()).collect();
    <[u32; 3]>::try_from(n).is_ok_and(|n| n < than)
}

fn sound_name(name: &str) -> Res<String> {
    let name: String = name.trim().chars().take(32).collect();
    if name.is_empty() || !ids::clean_text(&name) {
        return Err("Donne un nom à ce son.".into());
    }
    Ok(name)
}

fn sound_emoji(e: Option<String>) -> Res<Option<String>> {
    match e.filter(|e| !e.is_empty()) {
        Some(e) if !valid_emoji(&e) => Err("Choisis un emoji standard.".into()),
        e => Ok(e),
    }
}

impl State {
    pub fn my_sounds(&self) -> Res<Vec<(String, MySound)>> {
        let mut v = self.store.list_records::<MySound>("mysound")?;
        v.sort_by(|a, b| (a.1.at, &a.0).cmp(&(b.1.at, &b.0)));
        Ok(v)
    }

    pub fn my_sound(&self, id: &str) -> Option<MySound> {
        ids::valid_hex(id, 64).then(|| self.store.get_record("mysound", id).ok().flatten()).flatten()
    }

    /// `bytes` : sortie de [`clean`]. Renvoie l'identifiant du son (son empreinte).
    pub fn add_my_sound(&mut self, name: &str, emoji: Option<String>, volume: u8, bytes: Vec<u8>) -> Res<String> {
        if !is_sound(&bytes) {
            return Err("Ce fichier audio n'est pas lisible.".into());
        }
        let (name, emoji) = (sound_name(name)?, sound_emoji(emoji)?);
        let id = hex::encode(blake3::hash(&bytes).as_bytes());
        if self.my_sound(&id).is_some() {
            return Err("Ce son est déjà dans tes sons.".into());
        }
        if self.my_sounds()?.len() >= MAX_MY_SOUNDS {
            return Err("48 sons au plus : supprimes-en un d'abord.".into());
        }
        self.store.put_record("mysound", &id, &MySound { name, emoji, volume: volume.min(100), at: now_ms(), bytes })?;
        Ok(id)
    }

    pub fn update_my_sound(&mut self, id: &str, name: Option<String>, emoji: Option<Option<String>>, volume: Option<u8>) -> Res<()> {
        let mut s = self.my_sound(id).ok_or(Fail::from("Ce son n'existe plus."))?;
        if let Some(n) = name {
            s.name = sound_name(&n)?;
        }
        if let Some(e) = emoji {
            s.emoji = sound_emoji(e)?;
        }
        if let Some(v) = volume {
            s.volume = v.min(100);
        }
        Ok(self.store.put_record("mysound", id, &s)?)
    }

    pub fn delete_my_sound(&mut self, id: &str) -> Res<()> {
        if !ids::valid_hex(id, 64) {
            return Err("Ce son n'existe plus.".into());
        }
        self.store.delete_record("mysound", id)?;
        if self.settings.entrance_sound.as_deref() == Some(id) {
            self.settings.entrance_sound = None;
            self.store.put("settings", &serde_json::to_string(&self.settings)?)?;
        }
        self.need_compact = true;
        Ok(())
    }

    /// Les octets d'un son perso : le mien, ou celui d'un autre gardé en mémoire.
    pub fn sound_bytes(&self, id: &str) -> Option<Vec<u8>> {
        self.voice.heard.iter().find(|(h, _)| h == id).map(|(_, b)| b.to_vec()).or_else(|| self.my_sound(id).map(|s| s.bytes))
    }

    /// Un son perso demandé par quelqu'un de mon appel, et par personne d'autre.
    pub fn serve_my_sound(&mut self, to: &str, h: &AssetHash) -> Option<Vec<u8>> {
        let b = self.call_peers().iter().any(|u| u == to).then(|| self.my_sound(&hex::encode(h)).map(|s| s.bytes)).flatten()?;
        self.voice.hears_mine.insert(to.into());
        Some(b)
    }

    /// Octets reçus : est-ce un son que j'attendais de cette personne ?
    pub fn sound_arrived(&mut self, from: &str, h: &AssetHash, bytes: &[u8]) -> bool {
        let hx = hex::encode(h);
        if self.voice.wanted.get(from).is_none_or(|w| w.what.hash != hx) {
            return false;
        }
        let w = self.voice.wanted.remove(from).expect("présent");
        if !is_sound(bytes) {
            return true;
        }
        self.voice.heard.retain(|(k, _)| *k != hx);
        self.voice.heard.push_back((hx, Arc::new(bytes.to_vec())));
        while self.voice.heard.len() > HEARD {
            self.voice.heard.pop_front();
        }
        if w.at.elapsed() < LATE && self.voice.mine.as_ref().is_some_and(|m| m.chan == w.chan) && self.voice.rooms.get(&w.chan).is_some_and(|r| r.contains_key(from)) {
            self.emit_sound(&w.chan, from, &w.what);
        }
        true
    }

    fn emit_sound(&self, chan: &str, user: &str, a: &Announce) {
        let id = format!("mine:{}", a.hash);
        self.emit(CoreEvent::SoundPlayed { channel_id: chan.into(), user_id: user.into(), sound_id: id, sound: Some(a.heard()) });
    }

    /// Joue un de mes sons dans l'appel en cours. `entry` : mon son d'entrée.
    fn play_mine(&mut self, id: &str, entry: bool) -> Res<()> {
        let m = self.voice.mine.as_ref().ok_or(Fail::from("Rejoins un appel pour jouer un son."))?;
        let (chan, space, peer) = (m.chan.clone(), m.space.clone(), m.me.clone());
        let me = self.me.clone();
        // Une identité séparée n'a pas mes sons : les y jouer la relierait à moi.
        let s = self.my_sound(id).ok_or(Fail::from("Ce son n'est pas disponible dans cet appel."))?;
        if !self.may_play(&me, &chan, &peer) {
            return Err("Réactive ton micro et ton casque pour jouer un son.".into());
        }
        if !self.sound_turn(&me, MY_TURNS) {
            return Ok(());
        }
        let a = Announce { entry, hash: id.into(), volume: s.volume, emoji: s.emoji };
        for u in self.sound_peers() {
            self.voice_send(&u, &chan, &space, VoiceMsg::Sound { id: a.write() });
        }
        self.emit_sound(&chan, &me, &a);
        if let Some(m) = &mut self.voice.mine {
            m.played.get_or_insert_with(Instant::now);
        }
        Ok(())
    }

    /// Avant la 1.0.5, l'appli ignore les sons perso : le dire, une fois par personne et par appel. Une 1.0.5
    /// fraîchement installée se fait encore passer pour la version d'avant : on la croit si elle a demandé un son.
    pub fn tell_who_cannot_hear(&mut self) {
        if self.voice.mine.as_ref().is_none_or(|m| m.played.is_none_or(|t| t.elapsed() < LATE)) {
            return;
        }
        let old: Vec<Uid> = self.call_peers().into_iter().filter(|u| !self.voice.hears_mine.contains(u) && self.contacts.get(u).is_some_and(|c| older(&c.rec.version, [1, 0, 5]))).collect();
        let Some(m) = &mut self.voice.mine else { return };
        m.played = None;
        let new: Vec<Uid> = old.into_iter().filter(|u| m.deaf_to_mine.insert(u.clone())).collect();
        if new.is_empty() {
            return;
        }
        let names = new.iter().map(|u| self.name_of(u)).collect::<Vec<_>>().join(", ");
        self.toast("warning", format!("Pas entendu par {names} : il faut mettre Declined à jour pour recevoir les sons perso."));
    }

    /// J'entre dans un salon vocal de serveur : mon son d'entrée, si j'en ai choisi un.
    pub fn play_entrance(&mut self) {
        let Some(id) = self.settings.entrance_sound.clone() else { return };
        if self.settings.mic_muted || self.settings.deafened || self.voice.mine.as_ref().is_none_or(|m| !m.space.starts_with('s')) {
            return;
        }
        if let Err(e) = self.play_mine(&id, true) {
            tracing::debug!("son d'entrée : {e}");
        }
    }

    /// Quelqu'un joue un de ses sons : je le demande si je ne l'ai pas.
    fn on_personal(&mut self, from: &str, chan: &str, a: Announce) {
        if a.entry && !self.settings.hear_entry_sounds {
            return;
        }
        let Some(p) = self.voice.rooms.get(chan).and_then(|r| r.get(from)).cloned() else { return };
        if !self.may_play(from, chan, &p) || !self.sound_turn(from, TURNS) {
            return;
        }
        if self.sound_bytes(&a.hash).is_some() {
            self.voice.wanted.remove(from);
            return self.emit_sound(chan, from, &a);
        }
        // En rafale : déjà demandé, il arrive.
        if self.voice.wanted.get(from).is_some_and(|w| w.what.hash == a.hash && w.at.elapsed() < LATE / 2) {
            return;
        }
        let Some(h) = hex::decode(&a.hash).ok().and_then(|h| h.try_into().ok()) else { return };
        self.voice.wanted.insert(from.into(), Wanted { what: a, chan: chan.into(), at: Instant::now() });
        self.enqueue(from, &AppPayload::AssetRequest(vec![h]), false, None);
    }

    /// (son, nom du fichier choisi, contenu)
    pub fn cues(&self) -> Res<Vec<(String, String, Vec<u8>)>> {
        Ok(self.store.list_records::<(String, Vec<u8>)>("cue")?.into_iter().map(|(c, (n, b))| (c, n, b)).collect())
    }

    pub fn set_cue(&self, cue: &str, name: &str, bytes: &[u8]) -> Res<()> {
        let name: String = name.trim().chars().take(32).collect();
        Ok(self.store.put_record("cue", cue, &(name, clean_cue(cue, bytes)?))?)
    }

    /// Les règles de la voix : ce qui fait taire quelqu'un fait taire ses sons.
    fn may_play(&self, uid: &str, chan: &str, p: &Peer) -> bool {
        !p.mute && !p.deaf && !p.server_mute && self.grants(uid, chan).has(Permission::Speak)
    }

    /// Un son livré avec l'appli, ou du serveur où se passe l'appel : nommer celui d'un autre serveur
    /// dirait que j'y suis.
    fn knows_sound(&self, space: &str, id: &str) -> bool {
        BUILTIN.contains(&id) || (ids::valid(id, "n") && self.spaces.get(space).is_some_and(|s| s.log.state().sounds.contains_key(id)))
    }

    /// Vrai si cette personne a encore droit à un son : une réserve qui se remplit avec le temps.
    fn sound_turn(&mut self, uid: &str, (burst, per_second): (f32, f32)) -> bool {
        let (left, at) = self.voice.sounds_at.entry(uid.into()).or_insert((burst, Instant::now()));
        *left = (*left + at.elapsed().as_secs_f32() * per_second).min(burst);
        *at = Instant::now();
        let ok = *left >= 1.0;
        if ok {
            *left -= 1.0;
        }
        ok
    }

    /// Les gens de mon appel dont la liaison suit le rythme.
    fn sound_peers(&self) -> Vec<Uid> {
        let mut v = self.call_peers();
        let chan = self.voice.mine.as_ref().map(|m| m.chan.clone()).unwrap_or_default();
        let key = |u: &Uid| self.voice.rooms.get(&chan).and_then(|r| r.get(u)).map_or_else(|| u.clone(), |p| self.queue_key(u, &p.node));
        v.retain(|u| self.outbox.get(&key(u)).is_none_or(|q| q.iter().filter(|i| !i.durable).count() < MAX_QUEUED));
        v
    }

    pub fn play_sound(&mut self, id: &str) -> Res<()> {
        if let Some(mine) = id.strip_prefix("mine:") {
            return self.play_mine(mine, false);
        }
        let m = self.voice.mine.as_ref().ok_or(Fail::from("Rejoins un appel pour jouer un son."))?;
        let (chan, space, peer) = (m.chan.clone(), m.space.clone(), m.me.clone());
        let me = self.me.clone();
        if !self.knows_sound(&space, id) {
            return Err("Ce son n'est pas disponible dans cet appel.".into());
        }
        if !self.may_play(&me, &chan, &peer) {
            return Err("Réactive ton micro et ton casque pour jouer un son.".into());
        }
        if !self.sound_turn(&me, MY_TURNS) {
            return Ok(());
        }
        for u in self.sound_peers() {
            self.voice_send(&u, &chan, &space, VoiceMsg::Sound { id: id.into() });
        }
        self.emit(CoreEvent::SoundPlayed { channel_id: chan, user_id: me, sound_id: id.into(), sound: None });
        Ok(())
    }

    /// Quelqu'un joue un son dans mon appel : je joue MA copie.
    pub fn on_sound(&mut self, from: &str, chan: &str, id: &str) {
        let Some(m) = self.voice.mine.as_ref().filter(|m| m.chan == chan) else { return };
        let space = m.space.clone();
        // Chuchotement : pas des sons, avec leur propre limite de rythme.
        if self.on_call_extra(from, id) {
            return;
        }
        if let Some(a) = Announce::parse(id) {
            return self.on_personal(from, chan, a);
        }
        let Some(p) = self.voice.rooms.get(chan).and_then(|r| r.get(from)).cloned() else { return };
        if self.may_play(from, chan, &p) && self.knows_sound(&space, id) && self.sound_turn(from, TURNS) {
            self.emit(CoreEvent::SoundPlayed { channel_id: chan.into(), user_id: from.into(), sound_id: id.into(), sound: None });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paquets CELT de 20 ms, au contenu quelconque : seule l'enveloppe est lue ici.
    fn file(packets: usize, tags: &[u8]) -> Vec<u8> {
        let (mut out, mut seq) = (Vec::new(), 0);
        page(&mut out, 2, 0, &mut seq, &[b"OpusHead\x01\x01\x38\x01\x80\xbb\0\0\0\0\0"]);
        page(&mut out, 0, 0, &mut seq, &[tags]);
        let p: Vec<Vec<u8>> = (0..packets).map(|i| [vec![0xf8], vec![i as u8; 200 + i % 90]].concat()).collect();
        for (i, g) in p.chunks(40).enumerate() {
            let done = ((i * 40 + g.len()) * 960) as u64;
            page(&mut out, 0, done, &mut seq, &g.iter().map(Vec::as_slice).collect::<Vec<_>>());
        }
        out
    }

    #[test]
    fn a_sound_is_rewritten_without_anything_else() {
        let raw = file(100, b"OpusTags\x04\0\0\0Zoom\x01\0\0\0\x10\0\0\0ARTIST=Camille !");
        let c = clean(&raw).unwrap();
        assert!(!is_sound(&raw) && is_sound(&c) && clean(&c).unwrap() == c);
        assert!(!c.windows(7).any(|w| w == b"Camille") && !c.windows(4).any(|w| w == b"Zoom"));
        let (a, b) = (read(&raw).unwrap(), read(&c).unwrap());
        assert!(a.packets == b.packets && a.skip == b.skip);
    }

    #[test]
    fn hostile_sounds_are_refused_without_a_crash() {
        let good = clean(&file(60, b"OpusTags\0\0\0\0\0\0\0\0")).unwrap();
        // Coupé n'importe où, ou un seul octet changé n'importe où.
        for i in 0..good.len() {
            assert!(!is_sound(&good[..i]), "coupé à {i}");
        }
        for i in (0..600).chain((600..good.len()).step_by(7)) {
            let mut b = good.clone();
            b[i] ^= 0x41;
            let _ = clean(&b);
            assert!(!is_sound(&b), "octet {i}");
        }
        assert!(clean(&file(252, b"OpusTags\0\0\0\0\0\0\0\0")).is_err(), "plus de cinq secondes");
        assert!(clean(&file(250, b"OpusTags\0\0\0\0\0\0\0\0")).is_ok());
        // Paquets de trop après la fin annoncée : ce que produit l'encodeur du navigateur.
        let (mut long, mut seq) = (Vec::new(), 0);
        page(&mut long, 2, 0, &mut seq, &[b"OpusHead\x01\x01\x38\x01\x80\xbb\0\0\0\0\0"]);
        page(&mut long, 0, 0, &mut seq, &[b"OpusTags\0\0\0\0\0\0\0\0"]);
        for i in 0..4 {
            page(&mut long, 0, [60_480, 120_960, 181_440, 240_312][i], &mut seq, &[&[0xf8u8, 1, 2][..]; 63]);
        }
        let (c, ms) = rewrite(&long, 5_000).unwrap();
        assert!(ms == 5_000 && read(&c).unwrap().packets.len() == 251 && is_sound(&c));
        assert!(!is_sound(&[good.clone(), vec![0; 30]].concat()) && !is_sound(&[good.clone(), good].concat()));
        assert!(!is_sound(b"") && !is_sound(&vec![0xff; 100_000]));
    }

    #[test]
    fn only_known_older_versions_count() {
        for (v, old) in [("1.0.4", true), ("0.9.12", true), ("1.0.5", false), ("1.0.10", false), ("2.0.0", false), ("test", false), ("", false)] {
            assert_eq!(older(v, [1, 0, 5]), old, "{v}");
        }
    }

    #[test]
    fn packet_lengths_follow_the_standard() {
        assert_eq!(samples(&[0xf8]), Some(960)); // CELT 20 ms
        assert_eq!(samples(&[0x08]), Some(960)); // SILK 20 ms
        assert_eq!(samples(&[0x18]), Some(2880));
        assert_eq!(samples(&[0xfb, 3]), Some(2880));
        assert_eq!(samples(&[0xfb, 0]), None);
        assert_eq!(samples(&[0x1b, 48]), None, "plus de 120 ms");
        assert_eq!(samples(&[]), None);
    }
}
