//! Chuchoter pendant un appel, « ma voix dans son micro », et le cinéma.
//!
//! **Micro partagé.** Bob fait entendre la voix d'Alice dans un autre appel (Discord, un jeu). Le mélange se
//! fait chez Bob, dans son interface ; le cœur ne l'autorise qu'avec l'accord d'Alice, pour cet appel :
//! `mic:ask` → `mic:yes` ou `mic:no` ; puis `mic:on` / `mic:off` pour qu'elle le voie.
//!
//! **Cinéma.** La vidéo est un fichier ordinaire de la conversation, lu chez chacun au même moment. Ici, seul
//! l'accord sur ce qu'on lit : `film:o` (ouvrir), `film:r` (où en est mon téléchargement), `film:s` (lecture,
//! pause, position, numéro d'ordre), `film:q` (quitter). Le dernier ordre fait foi : numéro, puis identifiant.
//!
//! Ses messages voyagent comme un identifiant de son inconnu (`VoiceMsg::Sound`), qu'une 1.0.5 ignore.
//! Ils viennent d'un inconnu possible : texte borné, droits vérifiés à la réception, rythme limité.
//! Tout ce qui est ici disparaît avec l'appel ([`CallExtra`] vit dans `Mine`).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use declined_proto::wire::VoiceMsg;

use super::state::*;
use crate::model::*;
use crate::{ids, net};

/// Au-delà, rien à lire : aucun de ces messages n'est aussi long.
const MAX_MSG: usize = 200;
/// Familles de messages, chacune avec sa réserve : (d'un coup, puis par seconde), par personne.
const WHISPER: (u8, f32, f32) = (0, 20.0, 5.0);
const MIC: (u8, f32, f32) = (1, 20.0, 4.0);
const FILM: (u8, f32, f32) = (2, 40.0, 8.0);
/// Position la plus loin qu'on croie (un jour), numéro d'ordre le plus grand, et le plus grand saut permis d'un
/// coup : sans lui, un seul message au numéro énorme figerait le film pour tout le monde.
const MAX_POS: u64 = 86_400_000;
const MAX_ORDER: u32 = 1_000_000_000;
const MAX_STEP: u32 = 1_000;
/// Rappel de position, par qui a donné le dernier ordre.
const BEAT: Duration = Duration::from_secs(5);

pub struct Film {
    msg: String,
    att: String,
    order: u32,
    /// Qui a donné le dernier ordre.
    from: Uid,
    playing: bool,
    /// Position au moment `at`.
    pos: u64,
    at: Instant,
    /// Qui suit le film, et où en est son téléchargement (%).
    ready: BTreeMap<Uid, u8>,
    joined: bool,
    beat: Instant,
}

impl Film {
    fn now(&self) -> u64 {
        let run = if self.playing { self.at.elapsed().as_millis() as u64 } else { 0 };
        (self.pos + run).min(MAX_POS)
    }

    fn state_msg(&self) -> String {
        format!("film:s:{}:{}:{}:{}", self.att, self.order, if self.playing { "l" } else { "p" }, self.now())
    }

    fn open_msg(&self) -> String {
        format!("film:o:{}:{}:{}", self.msg, self.att, self.order)
    }
}

/// Une position reçue, là où elle en est à l'arrivée : en lecture, elle a avancé de la moitié de l'aller-retour.
fn landed(pos: u64, playing: bool, rtt_ms: u32) -> u64 {
    (pos + if playing { u64::from(rtt_ms.min(10_000)) / 2 } else { 0 }).min(MAX_POS)
}

fn number<T: std::str::FromStr>(s: &str) -> Option<T> {
    s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse().ok()).flatten()
}

/// Ce qu'une personne m'a répondu quand je lui ai demandé sa voix.
#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    Waiting,
    Yes,
    No,
}

/// Ce que j'ai répondu à une personne qui demande la mienne.
#[derive(Clone, Copy, PartialEq)]
pub enum Lend {
    Asked,
    Yes,
    No,
}

#[derive(Default)]
pub struct CallExtra {
    /// À qui je chuchote. Vide : tout le monde m'entend.
    pub whisper: BTreeSet<Uid>,
    /// Qui me chuchote.
    pub whispering: BTreeSet<Uid>,
    /// Les voix que j'ai demandées, et celles que je fais passer.
    pub borrow: BTreeMap<Uid, Answer>,
    pub passing: BTreeSet<Uid>,
    /// Qui veut la mienne, et qui la fait passer en ce moment.
    pub lend: BTreeMap<Uid, Lend>,
    pub used: BTreeSet<Uid>,
    pub film: Option<Film>,
    turns: BTreeMap<(Uid, u8), (f32, Instant)>,
}

impl CallExtra {
    /// Vrai si cette personne a encore droit à un message de cette famille.
    fn turn(&mut self, uid: &str, (family, burst, per_second): (u8, f32, f32)) -> bool {
        let (left, at) = self.turns.entry((uid.into(), family)).or_insert((burst, Instant::now()));
        *left = (*left + at.elapsed().as_secs_f32() * per_second).min(burst);
        *at = Instant::now();
        let ok = *left >= 1.0;
        if ok {
            *left -= 1.0;
        }
        ok
    }

    /// Cette personne n'est plus là : rien de ce qui la concernait ne survit.
    fn forget(&mut self, uid: &str) {
        self.whispering.remove(uid);
        self.borrow.remove(uid);
        self.passing.remove(uid);
        self.lend.remove(uid);
        self.used.remove(uid);
        if let Some(f) = &mut self.film {
            f.ready.remove(uid);
            if f.ready.is_empty() {
                self.film = None;
            }
        }
    }

    pub fn film_view(&self) -> Option<FilmView> {
        let f = self.film.as_ref()?;
        Some(FilmView {
            message_id: f.msg.clone(),
            attachment_id: f.att.clone(),
            by: f.from.clone(),
            playing: f.playing,
            position_ms: f.now(),
            order: f.order,
            joined: f.joined,
            viewers: f.ready.iter().map(|(u, p)| FilmViewer { user_id: u.clone(), percent: *p }).collect(),
        })
    }

    pub fn mic_view(&self) -> MicShare {
        let by = |want: Lend| self.lend.iter().filter(|(_, l)| **l == want).map(|(u, _)| u.clone()).collect();
        MicShare {
            asks: by(Lend::Asked),
            lent: by(Lend::Yes),
            used: self.used.iter().cloned().collect(),
            borrow: self.borrow.iter().map(|(u, a)| MicRequest { user_id: u.clone(), state: match a { Answer::Waiting => "waiting", Answer::Yes => "yes", Answer::No => "no" }.into() }).collect(),
            // Une voix qu'on me chuchote ne sort jamais de Declined.
            passing: self.passing.iter().filter(|u| !self.whispering.contains(*u)).cloned().collect(),
        }
    }
}

impl State {
    fn call_msg(&mut self, to: &str, text: String) {
        let Some(m) = &self.voice.mine else { return };
        let (chan, space) = (m.chan.clone(), m.space.clone());
        self.voice_send(to, &chan, &space, VoiceMsg::Sound { id: text });
    }

    fn in_call(&self, uid: &str) -> bool {
        self.call_peers().iter().any(|u| u == uid)
    }

    /// Message caché d'un participant de mon appel. Vrai : c'en était un (même refusé), pas un son.
    pub(super) fn on_call_extra(&mut self, from: &str, id: &str) -> bool {
        let Some((family, rest)) = id.split_once(':').filter(|(f, _)| matches!(*f, "whisper" | "mic" | "film")) else { return false };
        if id.len() <= MAX_MSG && self.in_call(from) {
            match family {
                "whisper" => self.on_whisper(from, rest),
                "mic" => self.on_mic(from, rest),
                _ => self.on_film(from, rest),
            }
        }
        true
    }

    fn on_whisper(&mut self, from: &str, rest: &str) {
        let Some(m) = &mut self.voice.mine else { return };
        if !matches!(rest, "0" | "1") || !m.extra.turn(from, WHISPER) {
            return;
        }
        let changed = if rest == "1" { m.extra.whispering.insert(from.into()) } else { m.extra.whispering.remove(from) };
        if changed {
            let chan = m.chan.clone();
            self.emit_voice(&chan);
            self.emit_call();
        }
    }

    fn on_mic(&mut self, from: &str, rest: &str) {
        let Some(m) = &mut self.voice.mine else { return };
        if !matches!(rest, "ask" | "yes" | "no" | "on" | "off") || !m.extra.turn(from, MIC) {
            return;
        }
        let x = &mut m.extra;
        let changed = match rest {
            // On me demande ma voix. Ce que j'ai déjà répondu vaut pour tout l'appel : pas de relance.
            "ask" => match x.lend.get(from) {
                None => {
                    x.lend.insert(from.into(), Lend::Asked);
                    true
                }
                Some(Lend::Asked) => false,
                Some(l) => {
                    let answer = if *l == Lend::Yes { "mic:yes" } else { "mic:no" };
                    self.call_msg(from, answer.into());
                    false
                }
            },
            // Un « oui » que je n'attends pas ne vaut rien.
            "yes" => x.borrow.get_mut(from).filter(|a| **a == Answer::Waiting).map(|a| *a = Answer::Yes).is_some(),
            "no" => {
                x.passing.remove(from);
                x.borrow.get_mut(from).filter(|a| **a != Answer::No).map(|a| *a = Answer::No).is_some()
            }
            // Ma voix passe chez cette personne : seulement si je l'ai permis.
            "on" => x.lend.get(from) == Some(&Lend::Yes) && x.used.insert(from.into()),
            _ => x.used.remove(from),
        };
        if changed {
            self.emit_call();
        }
    }

    // ------------------------------------------------------------ cinéma

    fn on_film(&mut self, from: &str, rest: &str) {
        let rtt = self.voice.hub.lock().unwrap().peers.get(from).and_then(|p| p.conn.as_ref()).and_then(net::rtt_ms).unwrap_or(0);
        let me = self.me.clone();
        let Some(m) = &mut self.voice.mine else { return };
        if !m.extra.turn(from, FILM) {
            return;
        }
        let film = &mut m.extra.film;
        let parts: Vec<&str> = rest.split(':').collect();
        // Un film nouveau pour moi : aux autres de savoir que je le suis.
        let mut announce = None;
        let changed = match parts[..] {
            ["o", msg, att, order] => {
                let Some(order) = number::<u32>(order).filter(|n| (1..=MAX_ORDER).contains(n)) else { return };
                if !ids::valid(msg, "m") || !ids::valid_hex(att, 32) {
                    return;
                }
                let newer = match film {
                    // Celui que je connais déjà, redit : rien ne bouge.
                    Some(f) if f.att == att && f.order == order => false,
                    Some(f) => order <= f.order.saturating_add(MAX_STEP) && (order, from) > (f.order, f.from.as_str()),
                    None => true,
                };
                if newer {
                    let old = film.take().filter(|f| f.att == att);
                    let joined = old.as_ref().is_none_or(|f| f.joined);
                    if old.is_none() {
                        announce = Some(format!("film:r:{att}:0"));
                    }
                    let mut ready = old.map(|f| f.ready).unwrap_or_default();
                    ready.entry(from.into()).or_insert(0);
                    if joined {
                        ready.entry(me).or_insert(0);
                    }
                    *film = Some(Film { msg: msg.into(), att: att.into(), order, from: from.into(), playing: false, pos: 0, at: Instant::now(), ready, joined, beat: Instant::now() });
                }
                newer
            }
            ["s", att, order, run, pos] => {
                let (Some(order), Some(pos), Some(f)) = (number::<u32>(order), number::<u64>(pos), film.as_mut()) else { return };
                if f.att != att || !matches!(run, "l" | "p") || pos > MAX_POS || order > MAX_ORDER || order > f.order.saturating_add(MAX_STEP) || (order, from) < (f.order, f.from.as_str()) {
                    return;
                }
                f.order = order;
                f.from = from.into();
                f.playing = run == "l";
                f.pos = landed(pos, f.playing, rtt);
                f.at = Instant::now();
                true
            }
            ["r", att, percent] => {
                let (Some(percent), Some(f)) = (number::<u8>(percent).filter(|p| *p <= 100), film.as_mut()) else { return };
                f.att == att && f.ready.insert(from.into(), percent) != Some(percent)
            }
            ["q", att] => {
                let Some(f) = film.as_mut().filter(|f| f.att == att) else { return };
                let gone = f.ready.remove(from).is_some();
                if f.ready.is_empty() {
                    *film = None;
                }
                gone
            }
            _ => return,
        };
        if let Some(text) = announce {
            self.to_call(text);
        }
        if changed {
            self.emit_call();
        }
    }

    fn film_of(&mut self, att: &str) -> Res<&mut Film> {
        let film = self.voice.mine.as_mut().and_then(|m| m.extra.film.as_mut());
        film.filter(|f| f.att == att).ok_or(Fail::from("Ce film n'est plus là."))
    }

    fn to_call(&mut self, text: String) {
        for u in self.call_peers() {
            self.call_msg(&u, text.clone());
        }
    }

    /// Lance cette vidéo de la conversation pour l'appel.
    pub fn film_open(&mut self, msg: &str, att: &str) -> Res<()> {
        let chan = self.voice.mine.as_ref().ok_or(Fail::from("Rejoins un appel pour lancer le cinéma."))?.chan.clone();
        let video = self.view_message(&chan, msg).is_some_and(|m| m.attachments.iter().any(|a| a.id == att && a.mime.starts_with("video/")));
        if !video || !ids::valid_hex(att, 32) {
            return Err("Cette vidéo n'est pas dans la conversation de l'appel.".into());
        }
        let me = self.me.clone();
        let m = self.voice.mine.as_mut().expect("présent");
        // Deux de plus : entre un nouveau film et une pause donnée au même instant sur l'ancien, le film gagne.
        let order = m.extra.film.as_ref().map_or(1, |f| f.order.saturating_add(2)).min(MAX_ORDER);
        let film = Film { msg: msg.into(), att: att.into(), order, from: me.clone(), playing: false, pos: 0, at: Instant::now(), ready: [(me, 0)].into(), joined: true, beat: Instant::now() };
        let text = film.open_msg();
        m.extra.film = Some(film);
        self.to_call(text);
        self.emit_call();
        Ok(())
    }

    /// Lecture, pause ou saut : tout le monde suit.
    pub fn film_state(&mut self, att: &str, playing: bool, position_ms: u64) -> Res<()> {
        let me = self.me.clone();
        let f = self.film_of(att)?;
        if !f.joined {
            return Err("Rejoins le film pour le commander.".into());
        }
        f.order = f.order.saturating_add(1).min(MAX_ORDER);
        f.from = me;
        f.playing = playing;
        f.pos = position_ms.min(MAX_POS);
        f.at = Instant::now();
        f.beat = Instant::now();
        let text = f.state_msg();
        self.to_call(text);
        self.emit_call();
        Ok(())
    }

    /// Où en est mon téléchargement.
    pub fn film_ready(&mut self, att: &str, percent: u8) -> Res<()> {
        let me = self.me.clone();
        let f = self.film_of(att)?;
        let percent = percent.min(100);
        if f.joined && f.ready.insert(me, percent) != Some(percent) {
            self.to_call(format!("film:r:{att}:{percent}"));
            self.emit_call();
        }
        Ok(())
    }

    /// Je quitte le film (les autres continuent), ou j'y reviens.
    pub fn film_join(&mut self, att: &str, join: bool) -> Res<()> {
        let me = self.me.clone();
        let f = self.film_of(att)?;
        if f.joined == join {
            return Ok(());
        }
        f.joined = join;
        if join {
            f.ready.insert(me, 0);
            self.to_call(format!("film:r:{att}:0"));
        } else {
            f.ready.remove(&me);
            if f.ready.is_empty() {
                self.voice.mine.as_mut().expect("présent").extra.film = None;
            }
            self.to_call(format!("film:q:{att}"));
        }
        self.emit_call();
        Ok(())
    }

    /// Quelqu'un arrive dans l'appel : lui dire ce qu'on regarde. Une seule personne le dit : qui a donné le
    /// dernier ordre, ou à défaut la première de celles qui regardent.
    pub(super) fn film_welcome(&mut self, to: &str) {
        let me = self.me.clone();
        let Some(f) = self.voice.mine.as_ref().and_then(|m| m.extra.film.as_ref()).filter(|f| f.joined) else { return };
        let teller = if f.ready.contains_key(&f.from) { Some(&f.from) } else { f.ready.keys().next() };
        let mut texts = if teller == Some(&me) { vec![f.open_msg(), f.state_msg()] } else { Vec::new() };
        texts.push(format!("film:r:{}:{}", f.att, f.ready.get(&me).copied().unwrap_or(0)));
        for t in texts {
            self.call_msg(to, t);
        }
    }

    /// Appelé régulièrement : toutes les 5 s, mon avancement, et la position si le dernier ordre est le mien.
    pub fn film_tick(&mut self) {
        let me = self.me.clone();
        let Some(f) = self.voice.mine.as_mut().and_then(|m| m.extra.film.as_mut()).filter(|f| f.joined && f.beat.elapsed() >= BEAT) else { return };
        f.beat = Instant::now();
        let mut texts = vec![format!("film:r:{}:{}", f.att, f.ready.get(&me).copied().unwrap_or(0))];
        if f.from == me {
            texts.push(f.state_msg());
        }
        for t in texts {
            self.to_call(t);
        }
    }

    // ------------------------------------------------------------ micro partagé

    fn extra_of(&mut self, uid: &str) -> Res<&mut CallExtra> {
        if !self.in_call(uid) {
            return Err("Cette personne n'est plus dans l'appel.".into());
        }
        Ok(&mut self.voice.mine.as_mut().expect("présent").extra)
    }

    /// Je demande à cette personne si je peux faire entendre sa voix ailleurs.
    pub fn mic_ask(&mut self, uid: &str) -> Res<()> {
        let x = self.extra_of(uid)?;
        match x.borrow.get(uid) {
            Some(Answer::No) => Err(Fail(format!("{} a refusé pour cet appel.", self.name_of(uid)))),
            Some(_) => Ok(()),
            None => {
                x.borrow.insert(uid.into(), Answer::Waiting);
                self.call_msg(uid, "mic:ask".into());
                self.emit_call();
                Ok(())
            }
        }
    }

    /// Ma réponse à une demande ; `accept` faux retire aussi un accord déjà donné, aussitôt.
    pub fn mic_answer(&mut self, uid: &str, accept: bool) -> Res<()> {
        let x = self.extra_of(uid)?;
        match (x.lend.get(uid), accept) {
            (Some(Lend::Asked), true) => {
                x.lend.insert(uid.into(), Lend::Yes);
            }
            (Some(Lend::Asked | Lend::Yes), false) => {
                x.lend.insert(uid.into(), Lend::No);
                x.used.remove(uid);
            }
            _ => return Err("Cette demande n'est plus là.".into()),
        }
        self.call_msg(uid, if accept { "mic:yes" } else { "mic:no" }.into());
        self.emit_call();
        Ok(())
    }

    /// Commence ou arrête de faire passer sa voix. Sans son accord, rien.
    pub fn mic_pass(&mut self, uid: &str, on: bool) -> Res<()> {
        let x = self.extra_of(uid)?;
        if on && x.borrow.get(uid) != Some(&Answer::Yes) {
            return Err("Il faut d'abord son accord.".into());
        }
        let changed = if on { x.passing.insert(uid.into()) } else { x.passing.remove(uid) };
        if changed {
            self.call_msg(uid, if on { "mic:on" } else { "mic:off" }.into());
            self.emit_call();
        }
        Ok(())
    }

    // ------------------------------------------------------------ chuchoter

    /// Ma voix ne part plus qu'à ces personnes (liste vide : à tout le monde de nouveau).
    pub fn set_whisper(&mut self, to: Vec<Uid>) -> Res<()> {
        let peers: BTreeSet<Uid> = self.call_peers().into_iter().collect();
        let m = self.voice.mine.as_mut().ok_or(Fail::from("Rejoins un appel pour chuchoter."))?;
        let to: BTreeSet<Uid> = to.into_iter().collect();
        if !to.iter().all(|u| peers.contains(u)) {
            return Err("Cette personne n'est plus dans l'appel.".into());
        }
        // Moi et deux autres au moins, sinon il n'y a personne à tenir à l'écart.
        if m.extra.whisper.is_empty() && !to.is_empty() && peers.len() < 2 {
            return Err("On chuchote à partir de trois dans l'appel.".into());
        }
        let added: Vec<Uid> = to.difference(&m.extra.whisper).cloned().collect();
        let removed: Vec<Uid> = m.extra.whisper.difference(&to).cloned().collect();
        if added.is_empty() && removed.is_empty() {
            return Ok(());
        }
        m.extra.whisper = to.clone();
        // Le tri d'abord : la prochaine trame de voix le suit déjà.
        self.voice.hub.lock().unwrap().set_whisper((!to.is_empty()).then(|| to.into_iter().collect()));
        for u in added {
            self.call_msg(&u, "whisper:1".into());
        }
        for u in removed {
            self.call_msg(&u, "whisper:0".into());
        }
        self.emit_call();
        Ok(())
    }

    /// Quelqu'un de mon appel est parti (appelé avant que la nouvelle clé ne soit envoyée).
    pub(super) fn extra_peer_left(&mut self, uid: &str) {
        let Some(m) = &mut self.voice.mine else { return };
        m.extra.forget(uid);
        if !m.extra.whisper.remove(uid) {
            return;
        }
        let rest = m.extra.whisper.clone();
        if !rest.is_empty() {
            self.voice.hub.lock().unwrap().set_whisper(Some(rest.into_iter().collect()));
            return;
        }
        // Plus personne à qui chuchoter : le micro est coupé AVANT de rouvrir à tout le monde, pour que la
        // phrase en cours ne parte pas à ceux qui ne devaient pas l'entendre.
        let _ = self.voice_set(|p| p.mute = true);
        self.voice.hub.lock().unwrap().set_whisper(None);
        self.emit(CoreEvent::WhisperStopped { user_id: uid.into() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_received_position_includes_the_trip() {
        assert_eq!(landed(10_000, true, 200), 10_100);
        assert_eq!(landed(10_000, false, 200), 10_000, "en pause, rien n'avance");
        assert_eq!(landed(10_000, true, u32::MAX), 15_000);
        assert_eq!(landed(MAX_POS, true, 500), MAX_POS);
        assert!(number::<u32>("+3").is_none() && number::<u32>("").is_none() && number::<u32>("4294967296").is_none() && number::<u8>("100") == Some(100));
    }
}
