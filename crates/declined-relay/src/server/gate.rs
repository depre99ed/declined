//! The only program that holds sockets of the machine's own network: `declined-relay porte`.
//!
//! systemd opens the public ports and hands them over. A process without any network can still abuse such a socket:
//! an accepted connection can be disconnected then connected elsewhere, a UDP socket can write to anyone. So the
//! relay, which reads what strangers send, must never hold one. This program does, and is as dumb as possible: it
//! counts visitors and moves bytes to the relay's Unix sockets. It parses nothing, reads no file, knows no secret.
#![cfg_attr(not(unix), allow(dead_code))] // runs on Linux only; tested everywhere

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) const MAX_CONNECTIONS: usize = 2048;
/// Open connections of one home (several PCs share an address).
const MAX_PER_VISITOR: u32 = 16;
/// New connections one visitor may open per minute.
const NEW_PER_MINUTE: u32 = 90;
/// File names of the relay's sockets, next to the one Tor uses.
pub const VISITORS: &str = "public.sock";
pub const ADDRESSES: &str = "adresses.sock";
pub const REPLIES: &str = "reponses.sock";
/// Address in front of every datagram: IPv6 (or mapped IPv4), then port.
const HEAD: usize = 18;
/// Largest datagram worth moving: no path carries more without splitting it.
const DATAGRAM: usize = 1500;
/// An answer may only go to someone who wrote this recently: a hijacked relay cannot pick targets.
const HEARD: Duration = Duration::from_secs(90);
const MAX_HEARD: usize = 8192;

/// One home: an IPv4 address, or the /64 every IPv6 home gets.
pub(super) fn visitor(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v) => {
            let s = v.segments();
            IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
        }
        v4 => v4,
    }
}

#[derive(Default)]
struct Count {
    open: u32,
    recent: u32,
    since: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Visitors(Mutex<HashMap<IpAddr, Count>>);

impl Visitors {
    pub(super) fn enter(self: &Arc<Self>, ip: IpAddr, now: Instant) -> Option<Pass> {
        let mut m = self.0.lock().expect("poisoned");
        if m.len() > 10_000 {
            m.retain(|_, c| c.open > 0 || c.since.is_some_and(|s| now.duration_since(s) < Duration::from_secs(60)));
        }
        let c = m.entry(ip).or_default();
        if c.since.is_none_or(|s| now.duration_since(s) >= Duration::from_secs(60)) {
            (c.since, c.recent) = (Some(now), 0);
        }
        if c.open >= MAX_PER_VISITOR || c.recent >= NEW_PER_MINUTE {
            return None;
        }
        c.open += 1;
        c.recent += 1;
        Some(Pass(self.clone(), ip))
    }
}

pub(super) struct Pass(Arc<Visitors>, IpAddr);

impl Drop for Pass {
    fn drop(&mut self) {
        if let Some(c) = self.0.0.lock().expect("poisoned").get_mut(&self.1) {
            c.open -= 1;
        }
    }
}

fn head(a: SocketAddr) -> [u8; HEAD] {
    let mut h = [0; HEAD];
    let ip = match a.ip() {
        IpAddr::V4(v) => v.to_ipv6_mapped(),
        IpAddr::V6(v) => v,
    };
    h[..16].copy_from_slice(&ip.octets());
    h[16..].copy_from_slice(&a.port().to_be_bytes());
    h
}

fn split(b: &[u8]) -> Option<(SocketAddr, &[u8])> {
    let (h, rest) = b.split_at_checked(HEAD)?;
    let ip = Ipv6Addr::from(<[u8; 16]>::try_from(&h[..16]).ok()?);
    Some((SocketAddr::new(IpAddr::V6(ip).to_canonical(), u16::from_be_bytes([h[16], h[17]])), rest))
}

/// Who wrote lately, hence who may be answered.
#[derive(Default)]
struct Heard(HashMap<SocketAddr, Instant>);

impl Heard {
    fn hear(&mut self, a: SocketAddr, now: Instant) -> bool {
        if self.0.len() >= MAX_HEARD && !self.0.contains_key(&a) {
            self.0.retain(|_, t| now.duration_since(*t) < HEARD);
            if self.0.len() >= MAX_HEARD {
                return false;
            }
        }
        self.0.insert(a, now);
        true
    }

    fn may_answer(&self, a: &SocketAddr, now: Instant) -> bool {
        self.0.get(a).is_some_and(|t| now.duration_since(*t) < HEARD)
    }
}

#[cfg(unix)]
pub use unix::*;

#[cfg(unix)]
mod unix {
    use std::{io, path::Path, path::PathBuf, pin::Pin, task::Context, task::Poll};

    use tokio::{
        io::ReadBuf,
        net::{TcpListener, UdpSocket, UnixDatagram, UnixListener, UnixStream},
        sync::Semaphore,
    };

    use super::*;

    /// Runs the gate on the sockets systemd handed over, towards the relay's Unix sockets in `dir`.
    pub async fn run(dir: PathBuf) -> Result<(), String> {
        let mut fds = listenfd::ListenFd::from_env();
        let mut all = tokio::task::JoinSet::new();
        for i in 0..fds.len() {
            if let Ok(Some(l)) = fds.take_tcp_listener(i) {
                let l = l.set_nonblocking(true).and_then(|()| TcpListener::from_std(l)).map_err(|e| e.to_string())?;
                all.spawn(connections(l, dir.join(VISITORS)));
            } else if let Ok(Some(u)) = fds.take_udp_socket(i) {
                let u = u.set_nonblocking(true).and_then(|()| UdpSocket::from_std(u)).map_err(|e| e.to_string())?;
                let back = bind(&dir.join(REPLIES)).map_err(|e| format!("{REPLIES} : {e}"))?;
                all.spawn(datagrams(u, back, dir.join(ADDRESSES)));
            }
        }
        if all.is_empty() {
            return Err("aucun port confié par systemd".into());
        }
        while all.join_next().await.is_some() {}
        Ok(())
    }

    pub(crate) fn bind(p: &Path) -> io::Result<UnixDatagram> {
        let _ = std::fs::remove_file(p);
        UnixDatagram::bind(p)
    }

    pub fn listen(p: &Path) -> io::Result<UnixListener> {
        let _ = std::fs::remove_file(p);
        UnixListener::bind(p)
    }

    async fn connections(l: TcpListener, to: PathBuf) {
        let (slots, visitors) = (Arc::new(Semaphore::new(MAX_CONNECTIONS)), Arc::new(Visitors::default()));
        loop {
            let Ok((mut s, from)) = l.accept().await else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let (Ok(slot), Some(pass)) = (slots.clone().try_acquire_owned(), visitors.enter(visitor(from.ip()), Instant::now())) else { continue };
            let to = to.clone();
            tokio::spawn(async move {
                let _ = s.set_nodelay(true);
                if let Ok(mut relay) = UnixStream::connect(&to).await {
                    let _ = tokio::io::copy_bidirectional(&mut s, &mut relay).await;
                }
                drop((slot, pass));
            });
        }
    }

    pub(crate) async fn datagrams(u: UdpSocket, back: UnixDatagram, to: PathBuf) {
        let mut heard = Heard::default();
        let (mut a, mut b) = ([0; HEAD + DATAGRAM], [0; HEAD + DATAGRAM]);
        // Lost datagrams are part of UDP: a full socket or a relay that is restarting simply loses some.
        loop {
            tokio::select! {
                r = u.recv_from(&mut a[HEAD..]) => match r {
                    Ok((n, from)) => {
                        if heard.hear(from, Instant::now()) {
                            a[..HEAD].copy_from_slice(&head(from));
                            let _ = back.try_send_to(&a[..HEAD + n], &to);
                        }
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
                },
                r = back.recv(&mut b) => match r {
                    Ok(n) => {
                        if let Some((dest, data)) = split(&b[..n]).filter(|(d, _)| heard.may_answer(d, Instant::now())) {
                            let _ = u.try_send_to(data, dest);
                        }
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
                },
            }
        }
    }

    /// The relay's end of the datagrams: looks like a UDP socket, without being one.
    #[derive(Debug)]
    pub struct Through {
        sock: Arc<UnixDatagram>,
        replies: PathBuf,
    }

    impl Through {
        pub fn open(dir: &Path) -> io::Result<Self> {
            Ok(Self { sock: Arc::new(bind(&dir.join(ADDRESSES))?), replies: dir.join(REPLIES) })
        }
    }

    impl noq::AsyncUdpSocket for Through {
        fn create_sender(&self) -> Pin<Box<dyn noq::UdpSender>> {
            Box::pin(Back { sock: self.sock.clone(), replies: self.replies.clone() })
        }

        fn poll_recv(&mut self, cx: &mut Context<'_>, bufs: &mut [io::IoSliceMut<'_>], meta: &mut [noq::udp::RecvMeta]) -> Poll<io::Result<usize>> {
            let mut b = [0; HEAD + DATAGRAM];
            loop {
                let mut r = ReadBuf::new(&mut b);
                match self.sock.poll_recv(cx, &mut r) {
                    Poll::Pending => return Poll::Pending,
                    Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                    Poll::Ready(Ok(())) => {}
                }
                let Some((addr, data)) = split(r.filled()) else { continue };
                let (Some(buf), Some(m)) = (bufs.first_mut(), meta.first_mut()) else { return Poll::Ready(Ok(0)) };
                if data.is_empty() || data.len() > buf.len() {
                    continue;
                }
                buf[..data.len()].copy_from_slice(data);
                *m = noq::udp::RecvMeta::default();
                (m.addr, m.len, m.stride) = (addr, data.len(), data.len());
                return Poll::Ready(Ok(1));
            }
        }

        fn local_addr(&self) -> io::Result<SocketAddr> {
            Ok(SocketAddr::from(([0, 0, 0, 0], 7842)))
        }
    }

    #[derive(Debug)]
    struct Back {
        sock: Arc<UnixDatagram>,
        replies: PathBuf,
    }

    impl noq::UdpSender for Back {
        fn poll_send(self: Pin<&mut Self>, t: &noq::udp::Transmit<'_>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            let mut b = Vec::with_capacity(HEAD + t.contents.len());
            b.extend_from_slice(&head(t.destination));
            b.extend_from_slice(t.contents);
            let _ = self.sock.try_send_to(&b, &self.replies); // full: lost, like any datagram
            Poll::Ready(Ok(()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_visitor_cannot_take_every_place() {
        let v = Arc::new(Visitors::default());
        let (a, b, t) = (visitor("203.0.113.7".parse().unwrap()), visitor("203.0.113.8".parse().unwrap()), Instant::now());
        let passes: Vec<_> = (0..MAX_PER_VISITOR).map(|_| v.enter(a, t).unwrap()).collect();
        assert!(v.enter(a, t).is_none());
        assert!(v.enter(b, t).is_some());
        drop(passes);
        for _ in MAX_PER_VISITOR..NEW_PER_MINUTE {
            assert!(v.enter(a, t).is_some());
        }
        assert!(v.enter(a, t).is_none(), "trop d'entrées en une minute");
        assert!(v.enter(a, t + Duration::from_secs(61)).is_some());
        // Une maison en IPv6 compte pour un visiteur, quelle que soit la fin de l'adresse.
        assert_eq!(visitor("2001:db8:1:2:3::4".parse().unwrap()), visitor("2001:db8:1:2:ffff::1".parse().unwrap()));
        assert_eq!(visitor("::ffff:203.0.113.7".parse().unwrap()), a);
    }

    #[test]
    fn answers_go_only_to_those_who_wrote() {
        for s in ["203.0.113.7:4500", "[2001:db8::7]:4500"] {
            let a: SocketAddr = s.parse().unwrap();
            let mut b = head(a).to_vec();
            b.extend_from_slice(b"abc");
            assert_eq!(split(&b), Some((a, &b"abc"[..])));
        }
        assert_eq!(split(&[0; HEAD - 1]), None);
        let (mut h, t) = (Heard::default(), Instant::now());
        let (a, home) = ("203.0.113.7:4500".parse().unwrap(), "192.168.1.1:53".parse().unwrap());
        assert!(h.hear(a, t) && h.may_answer(&a, t) && !h.may_answer(&home, t));
        assert!(!h.may_answer(&a, t + HEARD));
        for i in 0..MAX_HEARD {
            h.hear(SocketAddr::from(([10, 0, (i >> 8) as u8, i as u8], 1000 + (i >> 16) as u16)), t);
        }
        assert!(h.0.len() <= MAX_HEARD && !h.hear("198.51.100.1:1".parse().unwrap(), t));
        assert!(h.hear("198.51.100.1:1".parse().unwrap(), t + HEARD), "les anciens laissent la place");
    }
}
