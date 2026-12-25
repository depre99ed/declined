//! « Ouvrir un passage sur ma box pendant les appels » : demander à la box de laisser entrer les liaisons directes,
//! le temps d'un appel. Éteint par défaut.
//!
//! iroh sait le faire seul (sa fonction `portmapper`), mais dès le lancement et jusqu'à la fermeture de l'appli, sans
//! rendre le port. On prend donc la même bibliothèque, tenue ici. Ce qu'elle envoie, et rien d'autre, sur le réseau
//! de la maison :
//! - UPnP : une question à tous les appareils (SSDP, 239.255.255.250:1900), puis des demandes HTTP à la box qui répond ;
//! - PCP et NAT-PMP : quelques octets à la box (UDP 5351).
//!
//! Tant qu'aucun appel direct n'a lieu, l'objet n'existe même pas : rien ne part. Il n'est jamais créé avec « Cacher
//! ton adresse IP aux autres », en mode fantôme, pour une identité séparée, ni dans une version d'essai.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::num::NonZeroU16;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::state::State;
use super::Engine;
use crate::net::{self, Net};

/// Un port demandé à la box. Le lâcher le rend.
pub(crate) trait Door: Send {
    /// Adresse vue d'Internet, dès que la box l'a donnée.
    fn outside(&self) -> Option<SocketAddrV4>;
}

type Open = Arc<dyn Fn(NonZeroU16) -> Option<Box<dyn Door>> + Send + Sync>;

struct Opened {
    door: Box<dyn Door>,
    port: NonZeroU16,
    net: Net,
    told: Option<SocketAddrV4>,
    since: Instant,
}

pub(crate) struct Passage {
    now: Option<Opened>,
    pub(crate) open: Open,
}

impl Default for Passage {
    fn default() -> Self {
        Passage { now: None, open: Arc::new(Router::ask) }
    }
}

impl Passage {
    /// Pour l'écran d'appel : off, asking, open, shared (la box n'a pas d'adresse à elle) ou refused.
    pub(crate) fn state(&self) -> &'static str {
        match &self.now {
            None => "off",
            Some(o) => match o.door.outside() {
                Some(a) if public(*a.ip()) => "open",
                Some(_) => "shared",
                None if o.since.elapsed() < Duration::from_secs(12) => "asking",
                None => "refused",
            },
        }
    }
}

/// Une adresse qu'on peut joindre d'Internet. Une box derrière celle de l'opérateur n'en a pas.
fn public(a: Ipv4Addr) -> bool {
    let [x, y, ..] = a.octets();
    !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_unspecified() || a.is_multicast() || a.is_broadcast() || a.is_documentation() || x == 0 || x >= 240 || x == 100 && (64..128).contains(&y))
}

/// Le passage est-il permis en ce moment ? Tout doit l'autoriser, et un appel direct doit être en cours.
pub(crate) fn allowed(st: &State, net: &Net) -> bool {
    let s = &st.settings;
    let direct = st.voice.route.as_ref().is_none_or(|r| r.open && r.net.is_none());
    s.open_port && !s.relay_calls && !s.ghost_mode && !st.persona && !net.is_hidden() && direct && st.voice.mine.is_some()
}

impl Engine {
    /// Chaque seconde, et à chaque fin d'appel. `true` : l'état a changé.
    pub(crate) fn passage_tick(&self, st: &mut State) -> bool {
        let net = self.net();
        let port = net.endpoint().bound_sockets().iter().find(|a| a.is_ipv4()).and_then(|a| NonZeroU16::new(a.port())).filter(|_| allowed(st, &net));
        let mut p = self.passage.lock().unwrap();
        if p.now.as_ref().is_some_and(|o| Some(o.port) != port || o.net.node_id() != net.node_id() || o.net.endpoint().is_closed()) {
            if let Some(o) = p.now.take() {
                close(o);
            }
        }
        if let (None, Some(port)) = (&p.now, port) {
            p.now = (p.open)(port).map(|door| Opened { door, port, net, told: None, since: Instant::now() });
        }
        if let Some(o) = &mut p.now {
            let seen = o.door.outside().filter(|a| public(*a.ip()));
            if seen != o.told {
                let (ep, old) = (o.net.endpoint().clone(), std::mem::replace(&mut o.told, seen));
                // iroh la propose alors à ceux de l'appel, par la liaison déjà ouverte.
                tokio::spawn(async move {
                    if let Some(a) = old {
                        ep.remove_external_addr(&SocketAddr::V4(a)).await;
                    }
                    if let Some(a) = seen {
                        ep.add_external_addr(SocketAddr::V4(a)).await;
                    }
                });
            }
        }
        std::mem::replace(&mut st.voice.passage, p.state()) != p.state()
    }

    pub(crate) fn close_passage(&self) {
        if let Some(o) = self.passage.lock().unwrap().now.take() {
            close(o);
        }
    }
}

fn close(o: Opened) {
    drop(o.door);
    if let (Some(a), Ok(rt)) = (o.told, tokio::runtime::Handle::try_current()) {
        rt.spawn(async move { o.net.endpoint().remove_external_addr(&SocketAddr::V4(a)).await });
    }
}

/// La vraie box.
struct Router {
    client: portmapper::Client,
    /// Rendu : plus aucune demande ne doit partir, même si la recherche de la box finit après.
    over: Arc<Mutex<bool>>,
}

impl Router {
    fn ask(port: NonZeroU16) -> Option<Box<dyn Door>> {
        // Versions d'essai : jamais, comme pour les prises qui n'écoutent que sur ce PC.
        if cfg!(test) || net::loopback() {
            return None;
        }
        let r = Router { client: portmapper::Client::default(), over: Arc::default() };
        let (client, over) = (r.client.clone(), r.over.clone());
        tokio::spawn(async move {
            // Savoir d'abord ce que la box comprend : sans cette question, seul UPnP serait essayé.
            let _ = client.probe().await;
            let over = over.lock().unwrap();
            if !*over {
                client.update_local_port(port);
            }
        });
        Some(Box::new(r))
    }
}

impl Door for Router {
    fn outside(&self) -> Option<SocketAddrV4> {
        *self.client.watch_external_address().borrow()
    }
}

impl Drop for Router {
    fn drop(&mut self) {
        let mut over = self.over.lock().unwrap();
        *over = true;
        self.client.deactivate();
        // Le temps de rendre le port. S'il n'y arrive pas (PC éteint d'un coup), la box le reprend au bout de deux heures.
        let c = self.client.clone();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                tokio::time::sleep(Duration::from_secs(10)).await;
                drop(c);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fake(SocketAddrV4, Arc<AtomicUsize>);
    impl Door for Fake {
        fn outside(&self) -> Option<SocketAddrV4> {
            Some(self.0)
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            self.1.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn only_addresses_reachable_from_the_internet() {
        for (a, ok) in [("8.8.8.8", true), ("192.168.1.1", false), ("10.0.0.1", false), ("100.64.0.1", false), ("100.128.0.1", true), ("127.0.0.1", false), ("0.0.0.0", false), ("169.254.1.1", false), ("255.255.255.255", false)] {
            assert_eq!(public(a.parse().unwrap()), ok, "{a}");
        }
    }

    /// Muet partout sauf pendant un appel direct, réglage allumé ; et le port est rendu en raccrochant.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_router_is_only_asked_during_a_direct_call() {
        let (a, b) = (Pc::new("alice").await, Pc::new("bob").await);
        let dm = befriend(&a, &b).await;
        let e = a.app.engine().unwrap();
        let (asked, given_back) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (n, back) = (asked.clone(), given_back.clone());
        let outside: SocketAddrV4 = "8.8.4.4:4242".parse().unwrap();
        e.passage.lock().unwrap().open = Arc::new(move |_| {
            n.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(Fake(outside, back.clone())))
        });
        let told = || e.net().endpoint().addr().addrs.contains(&iroh::TransportAddr::Ip(SocketAddr::V4(outside)));
        let pause = || tokio::time::sleep(Duration::from_millis(2500));
        let call = || a.call("startDmCall", json!({ "dmId": dm, "video": false }));

        // Réglage éteint (par défaut) : un appel ne demande rien.
        call().await;
        pause().await;
        a.call("leaveVoice", json!({})).await;
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        // Allumé, sans appel : rien non plus.
        a.call("updateSettings", json!({ "patch": { "openPort": true } })).await;
        pause().await;
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        // En appel : une demande, une seule, et l'adresse obtenue est proposée à l'autre.
        call().await;
        until("passage ouvert", || async { told() }).await;
        pause().await;
        assert_eq!(e.st.lock().await.view_call().unwrap().passage, "open");
        assert_eq!((asked.load(Ordering::SeqCst), given_back.load(Ordering::SeqCst)), (1, 0));
        a.call("leaveVoice", json!({})).await;
        until("passage refermé", || async { !told() }).await;
        assert_eq!(given_back.load(Ordering::SeqCst), 1);

        // Chaque raison de se taire suffit à elle seule, même en plein appel.
        call().await;
        let net = e.net();
        let mut st = e.st.lock().await;
        assert!(allowed(&st, &net));
        for f in [|s: &mut State| s.settings.open_port = false, |s: &mut State| s.settings.relay_calls = true, |s: &mut State| s.settings.ghost_mode = true, |s: &mut State| s.persona = true] {
            let (keep, persona) = (st.settings.clone(), st.persona);
            f(&mut st);
            assert!(!allowed(&st, &net));
            (st.settings, st.persona) = (keep, persona);
        }
        drop(st);
        // La vraie box n'est jamais contactée par une version d'essai.
        assert!(Router::ask(NonZeroU16::new(4000).unwrap()).is_none());
    }
}
