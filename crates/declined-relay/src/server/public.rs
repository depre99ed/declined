//! A relay open to strangers, without ever costing the owner's friends anything.
//!
//! There are two ways in, each with an onion address and a Tor program of its own, and behind each a whole iroh relay
//! and mailbox service of its own ([`Side`]). They share the storage and nothing else:
//!
//! * **friends** come by the relay's usual addresses. Strangers are never told of them, and nothing public is served
//!   there, not even to someone who shows a public token;
//! * **the public** comes by the second onion address. Nothing of the friends is served there, not even to someone
//!   who shows a friend's token. Its people have places, disk and bandwidth of their own, and that bandwidth shrinks
//!   as soon as friends need some.
//!
//! Behind Tor every connection seems to come from the same machine, so nothing here looks at an address: what a
//! visitor may take depends on the way in and on the token it shows. Whoever shows none, or a wrong one, only makes a
//! short visit, and the oldest visit makes room for the newest, so a crowd of silent strangers keeps nobody out.
//! Visits are counted apart on each side.
//!
//! [`Front`] sits before each iroh relay: it reads the first request of each connection, sorts it, then moves bytes.
//! The relay's gatekeeper (`RelayGate`) has the last word, once it knows who is really there.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use declined_proto::mailbox::MailboxId;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;

use super::config::Public;
use super::service::MailboxService;
use crate::common::random_bytes;

/// Header that ties a relay connection to its lane. Its value is random and serves once.
pub(super) const LANE_HEADER: &str = "x-declined-lane";
const MAX_HEAD: usize = 8 * 1024;
const HEAD_TIME: Duration = Duration::from_secs(10);
/// Visitors without a valid token: how many at once, and for how long.
const MAX_VISITS: usize = 256;
const VISIT_TIME: Duration = Duration::from_secs(30);
/// Time to ask for a mailbox, proof of work included.
const ENTRY_TIME: Duration = Duration::from_secs(300);
/// Someone in the waiting room keeps their place at least this long.
const ENTRY_GRACE: Duration = Duration::from_secs(45);
/// Lanes of one mailbox: its owner, and the contacts who come to leave something.
const LANES_PER_BOX: usize = 8;
/// Friends moving more than this in one second need the line: the public slows down for a while.
const FRIENDS_NEED: u64 = 16 * 1024;
const FRIENDS_HOLD: Duration = Duration::from_secs(3);
/// What is left to the public meanwhile.
const YIELD: f64 = 1.0 / 8.0;

/// Whose share a public connection uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Person {
    /// Waiting room: no mailbox yet.
    Entry,
    /// Shows the access token of this public mailbox.
    Box(MailboxId),
}

/// Way in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Friends,
    Public,
}

// ---------------------------------------------------------------- bandwidth

/// Bytes that may still pass. Goes below zero, and then whoever wants more waits.
#[derive(Debug)]
struct Bucket {
    level: Mutex<(f64, Instant)>,
    /// Those who wait go in the order they came.
    turn: tokio::sync::Mutex<()>,
}

impl Bucket {
    fn new() -> Self {
        Self { level: Mutex::new((0.0, Instant::now())), turn: tokio::sync::Mutex::new(()) }
    }

    /// Takes `n` bytes. `Err`: not yet, come back after this long.
    fn take(&self, rate: f64, n: usize, force: bool) -> Result<(), Duration> {
        let mut l = self.level.lock().expect("poisoned");
        let now = Instant::now();
        l.0 = (l.0 + now.duration_since(l.1).as_secs_f64() * rate).min(rate / 2.0);
        l.1 = now;
        if l.0 < 0.0 && !force {
            return Err(Duration::from_secs_f64((-l.0 / rate).clamp(0.002, 5.0)));
        }
        // A debt is never longer than a few seconds.
        l.0 = (l.0 - n as f64).max(-3.0 * rate);
        Ok(())
    }

    async fn wait(&self, rate: impl Fn() -> f64, n: usize) {
        while let Err(d) = self.take(rate(), n, false) {
            // The rate can go back up meanwhile.
            tokio::time::sleep(d.min(Duration::from_millis(500))).await;
        }
    }
}

// ---------------------------------------------------------------- places

#[derive(Debug)]
struct Lane {
    id: u64,
    key: [u8; 16],
    person: Person,
    since: Instant,
    /// The mailbox's own device, as proved to the relay.
    owner: bool,
    claimed: bool,
    cut: Arc<Notify>,
}

/// Holds one place; gives it back when dropped.
struct Place {
    hall: Arc<Hall>,
    id: u64,
    key: [u8; 16],
    cut: Arc<Notify>,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.hall.lanes.lock().expect("poisoned").retain(|l| l.id != self.id);
        for v in &self.hall.visits {
            v.lock().expect("poisoned").retain(|(id, _)| *id != self.id);
        }
    }
}

/// Counters of the public service. Numbers only: no name, no key, no address.
#[derive(Debug, Default)]
pub struct Counters {
    pub opened: AtomicU64,
    pub refused_full: AtomicU64,
    pub refused_work: AtomicU64,
    pub refused_places: AtomicU64,
}

/// Everything shared between the front, the gatekeeper and the mailbox service.
#[derive(Debug)]
pub struct Hall {
    cfg: Public,
    open: AtomicBool,
    next: AtomicU64,
    lanes: Mutex<Vec<Lane>>,
    /// Friends' side, then public side.
    visits: [Mutex<VecDeque<(u64, Arc<Notify>)>>; 2],
    total: Bucket,
    people: Mutex<HashMap<Person, Weak<Bucket>>>,
    /// Bytes moved by friends since, and until when they are considered busy.
    friends: Mutex<(u64, Instant, Option<Instant>)>,
    pub counters: Counters,
}

impl Hall {
    pub fn new(cfg: Public) -> Arc<Self> {
        Arc::new(Self {
            open: AtomicBool::new(cfg.enabled),
            cfg,
            next: AtomicU64::new(0),
            lanes: Mutex::default(),
            visits: Default::default(),
            total: Bucket::new(),
            people: Mutex::default(),
            friends: Mutex::new((0, Instant::now(), None)),
            counters: Counters::default(),
        })
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    /// Opens or closes the public part at once. Closing shows everybody out; mailboxes stay until they expire.
    pub fn set_open(&self, on: bool) {
        if self.open.swap(on, Ordering::SeqCst) && !on {
            for l in self.lanes.lock().expect("poisoned").iter() {
                l.cut.notify_one();
            }
        }
    }

    /// Public connections right now: (all, waiting room).
    pub fn public_connections(&self) -> (usize, usize) {
        let l = self.lanes.lock().expect("poisoned");
        (l.len(), l.iter().filter(|l| l.person == Person::Entry).count())
    }

    fn place(self: &Arc<Self>) -> Place {
        Place { hall: self.clone(), id: self.next.fetch_add(1, Ordering::Relaxed), key: random_bytes(), cut: Arc::new(Notify::new()) }
    }

    fn visit(self: &Arc<Self>, side: Side) -> Place {
        let p = self.place();
        let mut v = self.visits[side as usize].lock().expect("poisoned");
        v.push_back((p.id, p.cut.clone()));
        if v.len() > MAX_VISITS
            && let Some((_, oldest)) = v.pop_front()
        {
            oldest.notify_one();
        }
        drop(v);
        p
    }

    fn entry_places(&self) -> usize {
        (self.cfg.connections as usize / 10).max(1)
    }

    /// A place for this person, or nothing. When it is full, whoever holds the most places gives one back, never
    /// someone who has only one; and a mailbox's owner is the last of its visitors to be shown out.
    fn enter(self: &Arc<Self>, person: Person) -> Option<Place> {
        let now = Instant::now();
        let mut lanes = self.lanes.lock().expect("poisoned");
        let mine = lanes.iter().filter(|l| l.person == person).count();
        let cap = if person == Person::Entry { self.entry_places() } else { LANES_PER_BOX };
        let from = if mine >= cap {
            Some(person)
        } else if lanes.len() >= self.cfg.connections as usize {
            let mut n: HashMap<Person, usize> = HashMap::new();
            lanes.iter().for_each(|l| *n.entry(l.person).or_default() += 1);
            let (who, most) = n.into_iter().max_by_key(|(_, n)| *n)?;
            if most <= mine + 1 {
                return None;
            }
            Some(who)
        } else {
            None
        };
        if let Some(who) = from {
            let old_enough = |l: &Lane| who != Person::Entry || now.duration_since(l.since) > ENTRY_GRACE;
            let i = lanes.iter().enumerate().filter(|(_, l)| l.person == who && old_enough(l)).min_by_key(|(_, l)| (l.owner, l.since)).map(|(i, _)| i)?;
            lanes.remove(i).cut.notify_one();
        }
        let p = self.place();
        lanes.push(Lane { id: p.id, key: p.key, person, since: now, owner: false, claimed: false, cut: p.cut.clone() });
        Some(p)
    }

    /// The relay has checked who is at the other end of this lane. `false`: no such lane, or it already served.
    pub(super) fn claim(&self, key: &str, person: Person, owner: bool) -> bool {
        let mut k = [0u8; 16];
        if hex::decode_to_slice(key, &mut k).is_err() {
            return false;
        }
        let mut lanes = self.lanes.lock().expect("poisoned");
        match lanes.iter_mut().find(|l| l.key == k && l.person == person && !l.claimed) {
            Some(l) => {
                (l.claimed, l.owner) = (true, owner);
                true
            }
            None => false,
        }
    }

    // ------------------------------------------------------------ bandwidth

    /// Friends have moved `n` bytes.
    pub(super) fn friends_moved(&self, n: usize) {
        let mut f = self.friends.lock().expect("poisoned");
        let now = Instant::now();
        if now.duration_since(f.1) > Duration::from_secs(1) {
            (f.0, f.1) = (0, now);
        }
        f.0 += n as u64;
        if f.0 > FRIENDS_NEED {
            f.2 = Some(now + FRIENDS_HOLD);
        }
    }

    pub fn friends_busy(&self) -> bool {
        self.friends.lock().expect("poisoned").2.is_some_and(|t| t > Instant::now())
    }

    /// Bytes per second for the whole public, both directions together.
    fn total_rate(&self) -> f64 {
        let r = f64::from(self.cfg.total_kib_per_second) * 1024.0;
        if self.friends_busy() { r * YIELD } else { r }
    }

    fn bucket(&self, person: Person) -> Arc<Bucket> {
        let mut m = self.people.lock().expect("poisoned");
        if m.len() > 4 * self.cfg.connections as usize {
            m.retain(|_, b| b.strong_count() > 0);
        }
        if let Some(b) = m.get(&person).and_then(Weak::upgrade) {
            return b;
        }
        let b = Arc::new(Bucket::new());
        m.insert(person, Arc::downgrade(&b));
        b
    }

    /// Waits until this person, then the public as a whole, may move `n` bytes. One wait at a time per person: the
    /// line is shared between people, not between connections.
    async fn pass(&self, mine: &Bucket, n: usize, count: bool) {
        let one = f64::from(self.cfg.kib_per_second) * 1024.0;
        let _mine = mine.turn.lock().await;
        mine.wait(|| one, n).await;
        let _all = self.total.turn.lock().await;
        self.total.wait(|| self.total_rate(), if count { n } else { 0 }).await;
    }

    /// Before the mailbox service sends `n` bytes of a public mailbox. The front counts them on the way out.
    pub(super) async fn pace(&self, mailbox: MailboxId, n: usize) {
        let b = self.bucket(Person::Box(mailbox));
        self.pass(&b, n, false).await;
    }
}

// ---------------------------------------------------------------- the front

/// What moving bytes costs, in one direction.
enum Toll {
    Free,
    Friend,
    /// From a stranger: they wait their turn.
    In(Arc<Bucket>),
    /// To a stranger: counted, never held back (the relay drops a client that does not read within two seconds).
    Out,
}

async fn pump(hall: &Hall, mut r: impl AsyncRead + Unpin, mut w: impl AsyncWrite + Unpin, toll: Toll) {
    let mut b = vec![0u8; 16 * 1024];
    while let Ok(n @ 1..) = r.read(&mut b).await {
        match &toll {
            Toll::Free => {}
            Toll::Friend => hall.friends_moved(n),
            Toll::In(mine) => hall.pass(mine, n, true).await,
            Toll::Out => drop(hall.total.take(hall.total_rate(), n, true)),
        }
        if w.write_all(&b[..n]).await.is_err() {
            break;
        }
    }
    let _ = w.shutdown().await;
}

async fn splice<A, B>(hall: &Hall, a: A, b: B, up: Toll, down: Toll)
where
    A: AsyncRead + AsyncWrite,
    B: AsyncRead + AsyncWrite,
{
    let ((ar, aw), (br, bw)) = (tokio::io::split(a), tokio::io::split(b));
    let (up, down) = (pump(hall, ar, bw, up), pump(hall, br, aw, down));
    tokio::pin!(up, down);
    // One side is done: what is still on its way gets a moment, then everything closes.
    let rest = Duration::from_secs(5);
    tokio::select! {
        _ = &mut up => drop(tokio::time::timeout(rest, down).await),
        _ = &mut down => drop(tokio::time::timeout(rest, up).await),
    }
}

/// First request of a connection, up to its blank line (and whatever came with it).
async fn read_head(s: &mut (impl AsyncRead + Unpin)) -> Option<(Vec<u8>, usize)> {
    let mut b = Vec::with_capacity(1024);
    loop {
        let seen = b.len().saturating_sub(3);
        if s.read_buf(&mut b).await.ok()? == 0 {
            return None;
        }
        if let Some(i) = b[seen..].windows(4).position(|w| w == b"\r\n\r\n") {
            return Some((b, seen + i + 2));
        }
        if b.len() > MAX_HEAD {
            return None;
        }
    }
}

/// Access token shown by this request, read like iroh reads it: the first `Authorization: Bearer`.
fn bearer(head: &[u8]) -> Option<&str> {
    std::str::from_utf8(head).ok()?.split("\r\n").skip(1).find_map(|l| {
        let (name, value) = l.split_once(':')?;
        let (scheme, token) = value.trim().split_once(' ')?;
        (name.eq_ignore_ascii_case("authorization") && scheme.eq_ignore_ascii_case("bearer")).then_some(token)
    })
}

/// Sorts the visitors of one side before its iroh relay, which listens on `inner` (this machine's loopback only).
#[derive(Debug, Clone)]
pub struct Front {
    pub(super) side: Side,
    pub(super) service: MailboxService,
    pub(super) inner: SocketAddr,
}

impl Front {
    async fn relay(&self) -> Option<TcpStream> {
        let s = TcpStream::connect(self.inner).await.ok()?;
        let _ = s.set_nodelay(true);
        Some(s)
    }

    /// Serves one visitor who speaks plain HTTP (through Tor, or through the public door that ends TLS).
    pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(self, mut s: S) {
        let hall = self.service.hall().clone();
        let visit = hall.visit(self.side);
        let first = tokio::select! {
            h = tokio::time::timeout(HEAD_TIME, read_head(&mut s)) => h.ok().flatten(),
            _ = visit.cut.notified() => None,
        };
        let Some((mut head, end)) = first else { return };
        // Each side only looks for its own people.
        let token = bearer(&head[..end]);
        let (friend, person) = match self.side {
            Side::Friends => (self.service.relay_access_allowed(token), None),
            Side::Public => (false, self.service.stranger(token)),
        };
        match person {
            None if friend => {
                drop(visit);
                let Some(mut to) = self.relay().await else { return };
                if to.write_all(&head).await.is_ok() {
                    splice(&hall, s, to, Toll::Friend, Toll::Friend).await;
                }
            }
            Some(person) => {
                drop(visit);
                let Some(lane) = hall.enter(person) else {
                    hall.counters.refused_places.fetch_add(1, Ordering::Relaxed);
                    let _ = s.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    return;
                };
                let line = format!("{LANE_HEADER}: {}\r\n", hex::encode(lane.key));
                head.splice(end..end, line.into_bytes());
                let Some(mut to) = self.relay().await else { return };
                if to.write_all(&head).await.is_err() {
                    return;
                }
                let life = if person == Person::Entry { ENTRY_TIME } else { Duration::from_secs(u64::from(u32::MAX)) };
                tokio::select! {
                    _ = splice(&hall, s, to, Toll::In(hall.bucket(person)), Toll::Out) => {}
                    _ = lane.cut.notified() => {}
                    _ = tokio::time::sleep(life) => {}
                }
            }
            // The relay itself says no, in its own words: an app needs them to know its token is out of date.
            None => {
                let Some(mut to) = self.relay().await else { return };
                if to.write_all(&head).await.is_err() {
                    return;
                }
                let (up, down) = match self.side {
                    Side::Friends => (Toll::Free, Toll::Free),
                    Side::Public => (Toll::In(hall.bucket(Person::Entry)), Toll::Out),
                };
                tokio::select! {
                    _ = splice(&hall, s, to, up, down) => {}
                    _ = visit.cut.notified() => {}
                    _ = tokio::time::sleep(VISIT_TIME) => {}
                }
            }
        }
    }

    /// Serves one visitor of the relay's own HTTPS port, on the friends' side: what passes is counted as their need.
    pub(super) async fn serve_tls(self, s: TcpStream) {
        let hall = self.service.hall().clone();
        if let Some(to) = self.relay().await {
            splice(&hall, s, to, Toll::Friend, Toll::Friend).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hall(connections: u32) -> Arc<Hall> {
        Hall::new(Public { enabled: true, connections, ..Default::default() })
    }

    #[test]
    fn a_full_hall_takes_from_whoever_holds_the_most() {
        let h = hall(6);
        let (a, b, c) = (Person::Box([1; 32]), Person::Box([2; 32]), Person::Box([3; 32]));
        let mut greedy: Vec<_> = (0..6).map(|_| h.enter(a).unwrap()).collect();
        // The device of the mailbox keeps its place, even as the oldest.
        assert!(h.claim(&hex::encode(greedy[0].key), a, true));
        assert!(!h.claim(&hex::encode(greedy[0].key), a, true), "une voie ne sert qu'une fois");
        assert!(!h.claim(&hex::encode(greedy[1].key), b, false), "la voie d'un autre");
        let _b = h.enter(b).unwrap();
        let _c = h.enter(c).unwrap();
        assert_eq!(h.public_connections().0, 6);
        let left: Vec<_> = h.lanes.lock().unwrap().iter().map(|l| l.id).collect();
        assert!(left.contains(&greedy[0].id) && !left.contains(&greedy[1].id) && !left.contains(&greedy[2].id));
        assert!(h.enter(a).is_none(), "déjà le mieux servi");
        greedy.clear();
        assert_eq!(h.public_connections().0, 2, "les places se rendent");
        // Never more than its share, even alone.
        let many: Vec<_> = (0..20).filter_map(|_| hall(300).enter(a)).collect();
        assert_eq!(many.len(), 20);
        let h = hall(300);
        let _many: Vec<_> = (0..20).filter_map(|_| h.enter(a)).collect();
        assert_eq!(h.public_connections().0, LANES_PER_BOX);
    }

    #[test]
    fn the_waiting_room_is_small_and_never_takes_a_place_from_a_mailbox() {
        let h = hall(20);
        let _in: Vec<_> = (0..2).map(|_| h.enter(Person::Entry).unwrap()).collect();
        assert!(h.enter(Person::Entry).is_none());
        let boxes: Vec<_> = (0..18u8).map(|i| h.enter(Person::Box([i; 32])).unwrap()).collect();
        assert_eq!(h.public_connections(), (20, 2));
        assert!(h.enter(Person::Box([99; 32])).is_none(), "chacun n'a qu'une place");
        drop(boxes);
        h.set_open(false);
        assert!(!h.is_open());
    }

    #[test]
    fn silent_visitors_make_room_for_the_newest() {
        let h = hall(1);
        let friend = h.visit(Side::Friends);
        let v: Vec<_> = (0..MAX_VISITS + 3).map(|_| h.visit(Side::Public)).collect();
        assert_eq!(h.visits[Side::Friends as usize].lock().unwrap()[0].0, friend.id, "la foule ne pousse personne dehors chez les amis");
        let now: Vec<_> = h.visits[Side::Public as usize].lock().unwrap().iter().map(|(id, _)| *id).collect();
        assert_eq!((now.len(), now[0]), (MAX_VISITS, v[3].id));
    }

    #[tokio::test]
    async fn the_public_slows_down_when_friends_need_the_line() {
        let h = Hall::new(Public { enabled: true, kib_per_second: 4096, total_kib_per_second: 1024, ..Default::default() });
        let moved = |h: Arc<Hall>| async move {
            let (b, t, mut n) = (h.bucket(Person::Box([1; 32])), Instant::now(), 0);
            while t.elapsed() < Duration::from_millis(1500) {
                h.pass(&b, 8192, true).await;
                n += 8;
            }
            n as f64 / 1.5
        };
        let free = moved(h.clone()).await;
        assert!((700.0..1500.0).contains(&free), "{free} Kio/s");
        h.friends_moved(20_000);
        assert!(h.friends_busy());
        let yielding = moved(h.clone()).await;
        assert!(yielding < free / 4.0, "{yielding} Kio/s au lieu de {free}");
    }

    #[test]
    fn the_token_is_read_like_iroh_does() {
        assert_eq!(bearer(b"GET /relay HTTP/1.1\r\nHost: a\r\nauthorization: Bearer abc\r\n"), Some("abc"));
        assert_eq!(bearer(b"GET /relay HTTP/1.1\r\nAuthorization: Basic abc\r\nAuthorization: bearer d\r\n"), Some("d"));
        assert_eq!(bearer(b"GET /ping HTTP/1.1\r\nHost: a\r\n"), None);
        assert_eq!(bearer(b"\xff\xfe"), None);
    }

    #[tokio::test]
    async fn a_head_has_an_end_and_a_size() {
        let mut ok = &b"GET / HTTP/1.1\r\nA: b\r\n\r\nsuite"[..];
        let (all, end) = read_head(&mut ok).await.unwrap();
        assert_eq!((&all[end..], &all[..end]), (&b"\r\nsuite"[..], &b"GET / HTTP/1.1\r\nA: b\r\n"[..]));
        assert!(read_head(&mut &vec![b'a'; 100_000][..]).await.is_none());
        assert!(read_head(&mut &b"GET / HT"[..]).await.is_none());
    }
}
