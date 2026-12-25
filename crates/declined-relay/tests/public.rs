//! Relais ouvert à tous : de vrais clients iroh, un vrai relais, tout sur 127.0.0.1. Les inconnus ont leur part, et
//! rien de ce qu'ils font ne touche à celle des amis.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use declined_crypto::work;
use declined_proto::mailbox::{ErrorCode, Request, RequestV1, Response, ResponseV1, TokenPolicy};
use declined_relay::client::{ClientError, MailboxClient, Paired};
use declined_relay::common::{MailboxAddr, PUBLIC_ENTRY, net_report_config, new_blob_id, new_token, read_frame, relay_token_to_auth_string, token_hash, write_frame};
use declined_relay::server::{self, Config, MailboxService, ManualClock, RunningRelay, service};
use iroh::{Endpoint, RelayConfig, RelayMap, SecretKey};
use tokio::io::AsyncReadExt;

const T0: u64 = 1_900_000_000;
const MIB: usize = 1 << 20;

struct Relay {
    run: RunningRelay,
    clock: Arc<ManualClock>,
}

struct Owner {
    ep: Endpoint,
    c: MailboxClient,
    id: [u8; 32],
    auth: String,
}

/// Par quelle adresse on arrive.
#[derive(Clone, Copy, PartialEq)]
enum By {
    Friends,
    Public,
}

/// Adresse réservée aux inconnus.
fn theirs() -> String {
    "p".repeat(56) + ".onion"
}

async fn start(dir: &Path, f: impl FnOnce(&mut Config)) -> Relay {
    let mut c = Config::local_test(dir.to_path_buf());
    c.limits.relay_client_rx_kib_per_second = 0;
    c.limits.pairing_attempts_per_minute = 600;
    c.public.enabled = true;
    c.public.onion = Some(theirs());
    c.public.bind = Some("127.0.0.1:0".parse().unwrap());
    c.public.work_bits = 1;
    f(&mut c);
    let clock = Arc::new(ManualClock::new(T0));
    let run = server::start(c, clock.clone(), true).await.unwrap();
    Relay { run, clock }
}

impl Relay {
    fn port(&self, by: By) -> u16 {
        if by == By::Friends { self.run.bound_port } else { self.run.public.as_ref().unwrap().port.unwrap() }
    }

    fn addr(&self, by: By) -> MailboxAddr {
        match by {
            By::Friends => self.run.mailbox_addr(),
            By::Public => MailboxAddr { relay_url: format!("http://{}:{}", theirs(), self.port(by)).parse().unwrap(), node: self.run.public.as_ref().unwrap().endpoint.id() },
        }
    }

    async fn endpoint(&self, by: By, auth: &str, key: &SecretKey) -> Endpoint {
        let map = RelayMap::from(RelayConfig::new(self.addr(by).relay_url, None).with_auth_token(auth));
        let ep = Endpoint::builder(iroh::endpoint::presets::Minimal)
            .secret_key(key.clone())
            .relay_mode(iroh::RelayMode::Custom(map))
            .clear_ip_transports()
            .clear_address_lookup()
            .net_report_config(net_report_config())
            // Tient lieu de Tor : ce nom ne mène qu'ici.
            .dns_resolver(iroh::dns::DnsResolver::custom(server::LoopbackResolver::new(&theirs(), ([127, 0, 0, 1], 0).into())))
            .bind()
            .await
            .unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(10), ep.online()).await;
        ep
    }

    async fn connect(&self, by: By, ep: &Endpoint) -> Option<MailboxClient> {
        tokio::time::timeout(Duration::from_secs(8), MailboxClient::connect(ep, &self.addr(by))).await.ok()?.ok()
    }

    /// Une entrée qui doit réussir. Ce PC sous Windows perd parfois toute liaison locale pendant une vingtaine de
    /// secondes, même sans Declined : on patiente plus longtemps que cela.
    async fn enter(&self, by: By, ep: &Endpoint) -> Option<MailboxClient> {
        for _ in 0..8 {
            if let Some(c) = self.connect(by, ep).await {
                return Some(c);
            }
        }
        None
    }

    /// La salle d'attente : un inconnu qui n'a encore rien.
    async fn waiting(&self, key: &SecretKey) -> (Endpoint, MailboxClient) {
        let ep = self.endpoint(By::Public, PUBLIC_ENTRY, key).await;
        let c = self.enter(By::Public, &ep).await.expect("entre dans la salle d'attente");
        (ep, c)
    }

    async fn settle(&self, by: By, key: &SecretKey, p: Paired) -> Owner {
        let auth = relay_token_to_auth_string(&p.relay_token);
        let ep = self.endpoint(by, &auth, key).await;
        let c = self.enter(by, &ep).await.expect("entre avec son jeton");
        Owner { ep, c, id: p.mailbox, auth }
    }

    async fn stranger(&self) -> Owner {
        let key = SecretKey::generate();
        let (ep, c) = self.waiting(&key).await;
        let p = c.open_public().await.unwrap();
        ep.close().await;
        self.settle(By::Public, &key, p).await
    }

    fn pairing_code(&self) -> String {
        MailboxService::create_pairing_code(self.run.service.data_dir(), T0, 15).unwrap()
    }

    async fn friend(&self) -> Owner {
        let (key, code) = (SecretKey::generate(), self.pairing_code());
        let ep = self.endpoint(By::Friends, &code, &key).await;
        let p = self.enter(By::Friends, &ep).await.expect("un ami entre toujours").pair(Some(&code)).await.unwrap();
        ep.close().await;
        self.settle(By::Friends, &key, p).await
    }
}

impl Owner {
    async fn token(&self) -> [u8; 32] {
        let t = new_token();
        self.c.register_token(self.id, token_hash(&t), TokenPolicy { quota_bytes: 1 << 40, expires_at: None }).await.unwrap();
        t
    }
}

fn code<T: std::fmt::Debug>(r: Result<T, ClientError>) -> ErrorCode {
    let e = r.unwrap_err();
    e.code().unwrap_or_else(|| panic!("{e:?}"))
}

async fn raw(c: &MailboxClient, r: RequestV1) -> ResponseV1 {
    let (mut s, mut a) = c.connection().open_bi().await.unwrap();
    write_frame(&mut s, &Request::V1(r), 16384).await.unwrap();
    s.finish().unwrap();
    let Response::V1(r) = read_frame(&mut a, 1 << 17).await.unwrap();
    r
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_gets_a_small_mailbox_and_nothing_more() {
    let dir = tempfile::tempdir().unwrap();
    let r = start(dir.path(), |c| {
        (c.public.file_mib, c.public.mailbox_mib) = (1, 2);
        // L'adresse des amis : aucun inconnu ne doit l'apprendre.
        c.onion = Some("a".repeat(56) + ".onion");
    })
    .await;
    let (a, b) = (r.stranger().await, r.stranger().await);
    let st = a.c.status(a.id).await.unwrap();
    assert_eq!((st.limits.max_ttl_secs, st.limits.mailbox_quota_bytes), (7 * 86_400, 2 * MIB as u64));

    // Quelqu'un d'autre y dépose, avec l'accès que cette personne lui a donné.
    let t = a.token().await;
    let ep = r.endpoint(By::Public, &a.auth, &SecretKey::generate()).await;
    let dep = r.enter(By::Public, &ep).await.unwrap();
    let blob = new_blob_id();
    dep.deposit_bytes(a.id, t, blob, b"scelle", 14 * 86_400).await.unwrap();
    let (l, _) = a.c.list(a.id, 0, 10).await.unwrap();
    assert_eq!((l.len(), l[0].expires_at), (1, T0 + 7 * 86_400));
    assert_eq!(a.c.fetch_to_vec(a.id, blob, 100).await.unwrap(), b"scelle");
    dep.deposit_bytes(a.id, t, new_blob_id(), &vec![1; MIB], 0).await.unwrap();
    assert_eq!(code(dep.deposit_bytes(a.id, t, new_blob_id(), &vec![1; 2 * MIB], 0).await), ErrorCode::TooLarge);
    assert_eq!(code(dep.deposit_bytes(a.id, t, new_blob_id(), &vec![1; MIB + 1], 0).await), ErrorCode::QuotaExceeded);
    assert_eq!(a.c.ack(a.id, &[blob]).await.unwrap(), 1);

    // Ni la boîte des autres, ni prêter, ni un accès de plus, ni l'adresse ordinaire.
    assert_eq!(code(b.c.list(a.id, 0, 10).await), ErrorCode::Unauthorized);
    assert_eq!(code(a.c.invite(a.id, [5; 32]).await), ErrorCode::Unauthorized);
    assert_eq!(code(a.c.evict(a.id, [5; 32]).await), ErrorCode::Unauthorized);
    assert_eq!(code(a.c.access_token(a.id).await), ErrorCode::Unauthorized);
    assert_eq!(a.c.addresses(a.id).await.unwrap(), (format!("http://{}", theirs()), None));
    // Le jeton d'une boîte publique ne vaut pas celui d'un ami.
    assert!(!r.run.service.relay_access_allowed(Some(&a.auth)));

    // Une boîte par appareil : la nouvelle remplace l'ancienne.
    let key = a.ep.secret_key().clone();
    let p = a.c.open_public().await.unwrap();
    assert_ne!(p.mailbox, a.id);
    a.ep.close().await;
    let a2 = r.settle(By::Public, &key, p).await;
    assert_eq!(code(a2.c.status(a.id).await), ErrorCode::Unauthorized);
    a2.c.delete_mailbox(a2.id).await.unwrap();
    assert_eq!(r.run.service.report().mailboxes, 1);
    r.run.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_proof_serves_once_for_one_device_and_not_for_long() {
    let dir = tempfile::tempdir().unwrap();
    let r = start(dir.path(), |_| {}).await;
    let ((_e1, a), (_e2, b)) = (r.waiting(&SecretKey::generate()).await, r.waiting(&SecretKey::generate()).await);
    let ask = |c: MailboxClient| async move {
        let ResponseV1::Challenge { challenge, issued, bits } = raw(&c, RequestV1::PublicChallenge).await else { panic!() };
        let p = work::solve(&challenge, bits, &Default::default()).unwrap();
        RequestV1::PublicOpen { issued, bits, nonce: p.nonce, seal: p.seal }
    };
    let no = ResponseV1::Error(ErrorCode::Unauthorized);
    let good = ask(a.clone()).await;
    let RequestV1::PublicOpen { issued, bits, nonce, seal } = good else { panic!() };
    // Volée par un autre appareil, sans calcul, plus facile que demandé, datée de demain.
    assert_eq!(raw(&b, good.clone()).await, no);
    assert_eq!(raw(&a, RequestV1::PublicOpen { issued, bits, nonce, seal: seal ^ 1 }).await, no);
    assert_eq!(raw(&a, RequestV1::PublicOpen { issued, bits: 0, nonce, seal }).await, no);
    assert_eq!(raw(&a, RequestV1::PublicOpen { issued: issued + 60, bits, nonce, seal }).await, no);
    assert!(matches!(raw(&a, good.clone()).await, ResponseV1::Paired { .. }));
    assert_eq!(raw(&a, good).await, no, "rejouée");
    // Trop vieille.
    let late = ask(b.clone()).await;
    r.clock.advance(601);
    assert_eq!(raw(&b, late).await, no);
    assert_eq!(r.run.service.report().refused_work, 6);
    r.run.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_harder_it_is_asked_the_harder_it_gets() {
    let dir = tempfile::tempdir().unwrap();
    let r = start(dir.path(), |c| {
        c.public.max_mailboxes = 10;
        c.public.work_bits = 0;
    })
    .await;
    let mut seen = Vec::new();
    for _ in 0..10 {
        seen.push(r.run.service.report().work_bits);
        r.stranger().await.ep.close().await;
    }
    assert_eq!((seen[0], seen[4], seen[5], seen[8], seen[9]), (0, 0, 1, 2, 3), "{seen:?}");
    // Demander des défis sans rien calculer ne rend la vie plus dure à personne.
    let (_e, c) = r.waiting(&SecretKey::generate()).await;
    let before = r.run.service.report().work_bits;
    for _ in 0..20 {
        raw(&c, RequestV1::PublicChallenge).await;
    }
    assert_eq!(r.run.service.report().work_bits, before);
    assert_eq!(code(c.open_public().await), ErrorCode::QuotaExceeded);
    r.run.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_opens_and_closes_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let r = start(dir.path(), |c| c.public.enabled = false).await;
    let friend = r.friend().await;
    let key = SecretKey::generate();
    // Fermé par défaut : même la salle d'attente.
    let ep = r.endpoint(By::Public, PUBLIC_ENTRY, &key).await;
    assert!(r.connect(By::Public, &ep).await.is_none());
    ep.close().await;

    service::set_public_switch(dir.path(), true).unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    let s = r.stranger().await;
    assert!(s.c.status(s.id).await.is_ok());
    let shown = service::public_counters(dir.path()).unwrap();
    assert!(shown.open && shown.mailboxes <= 1);

    service::set_public_switch(dir.path(), false).unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(r.run.service.report().connections, 0, "les inconnus sont dehors");
    let again = tokio::time::timeout(Duration::from_secs(5), s.c.status(s.id)).await;
    assert!(!matches!(again, Ok(Ok(_))));
    friend.c.status(friend.id).await.expect("rien ne change pour un ami");
    // Rouvert : la boîte est toujours là.
    service::set_public_switch(dir.path(), true).unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    let ep = r.endpoint(By::Public, &s.auth, s.ep.secret_key()).await;
    r.enter(By::Public, &ep).await.unwrap().status(s.id).await.unwrap();
    r.run.shutdown().await;
}

/// Deux entrées, deux mondes : ce qui vaut d'un côté ne vaut rien de l'autre, dans les deux sens.
#[tokio::test(flavor = "multi_thread")]
async fn each_side_ignores_what_belongs_to_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let r = start(dir.path(), |_| {}).await;
    let (friend, s) = (r.friend().await, r.stranger().await);
    // Un jeton d'ami, un code d'appairage : refusés par l'entrée du public. Un jeton public, la salle d'attente :
    // refusés par celle des amis.
    let code_ = r.pairing_code();
    for (by, auth) in [(By::Public, &friend.auth), (By::Public, &code_), (By::Friends, &s.auth), (By::Friends, &PUBLIC_ENTRY.to_string())] {
        let ep = r.endpoint(by, auth, &SecretKey::generate()).await;
        assert!(r.connect(by, &ep).await.is_none(), "{auth}");
        ep.close().await;
    }
    assert!(r.run.service.stranger(Some(&friend.auth)).is_none() && !r.run.service.relay_access_allowed(Some(&s.auth)));

    // Un ami parle à un inconnu : il se présente aussi à l'entrée du public, avec le même appareil. Sa boîte ne s'y
    // ouvre pas, et sa place du côté des amis n'en souffre pas.
    let there = r.endpoint(By::Public, &s.auth, friend.ep.secret_key()).await;
    let c = r.enter(By::Public, &there).await.unwrap();
    assert_eq!(code(c.status(friend.id).await), ErrorCode::Unauthorized);
    assert_eq!(code(c.list(friend.id, 0, 10).await), ErrorCode::Unauthorized);
    assert_eq!(code(c.pair(Some(&code_)).await), ErrorCode::Unauthorized);
    let t = friend.token().await;
    assert_eq!(code(c.deposit_bytes(friend.id, t, new_blob_id(), b"par la mauvaise porte", 0).await), ErrorCode::Unauthorized);
    let ts = s.token().await;
    assert_eq!(code(friend.c.deposit_bytes(s.id, ts, new_blob_id(), b"idem", 0).await), ErrorCode::Unauthorized);
    assert_eq!(code(friend.c.open_public().await), ErrorCode::Unauthorized);
    friend.c.deposit_bytes(friend.id, t, new_blob_id(), b"par la bonne", 0).await.unwrap();
    assert_eq!(friend.c.list(friend.id, 0, 10).await.unwrap().0.len(), 1);
    // Et une liaison neuve d'ami marche pendant que l'autre est ouverte.
    let again = r.endpoint(By::Friends, &friend.auth, &SecretKey::generate()).await;
    assert!(r.enter(By::Friends, &again).await.is_some());
    // Rien ne relie les deux adresses : ni l'identifiant du service, ni la ligne publiée.
    assert_ne!(r.run.endpoint.id(), r.run.public.as_ref().unwrap().endpoint.id());
    r.run.shutdown().await;
}

/// Sans adresse à elle, la partie publique n'existe pas, même « allumée » par l'interrupteur.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_address_of_its_own_nothing_opens() {
    let dir = tempfile::tempdir().unwrap();
    service::set_public_switch(dir.path(), true).unwrap();
    let r = start(dir.path(), |c| (c.public.enabled, c.public.onion, c.public.bind) = (false, None, None)).await;
    assert!(r.run.public.is_none() && !r.run.service.hall().is_open());
    let friend = r.friend().await;
    friend.c.status(friend.id).await.unwrap();
    assert!(!dir.path().join("keys").join("public.key").exists());
    r.run.shutdown().await;
}

/// Le plus important : la partie publique est pleine de toutes les façons possibles, et un ami ne le sent pas.
#[tokio::test(flavor = "multi_thread")]
async fn friends_keep_their_place_when_the_public_part_is_full() {
    let dir = tempfile::tempdir().unwrap();
    let r = start(dir.path(), |c| {
        let p = &mut c.public;
        (p.max_mailboxes, p.connections, p.disk_mib, p.mailbox_mib, p.file_mib) = (4, 6, 4, 2, 1);
        (p.kib_per_second, p.total_kib_per_second, p.deposits_per_minute) = (256, 256, 1000);
        c.limits.max_mailboxes = 2;
    })
    .await;
    // Ce que vaut le relais au calme, pour comparer.
    let first = r.friend().await;
    let data = vec![7u8; 8 * MIB];
    let alone = {
        let (t, clock) = (first.token().await, Instant::now());
        first.c.deposit_bytes(first.id, t, new_blob_id(), &data, 0).await.unwrap();
        clock.elapsed()
    };

    // Boîtes : toutes prises.
    let mut crowd = Vec::new();
    for _ in 0..4 {
        crowd.push(r.stranger().await);
    }
    // Disque : rempli jusqu'au refus.
    let (mut refused, filler) = (0, vec![1u8; MIB - 9000]);
    for o in &crowd {
        let t = o.token().await;
        for _ in 0..2 {
            let one = o.c.deposit_bytes(o.id, t, new_blob_id(), &filler, 0);
            refused += usize::from(tokio::time::timeout(Duration::from_secs(60), one).await.unwrap().is_err());
        }
    }
    assert!(refused >= 4, "{refused} refus");
    // Liaisons : bien plus qu'il n'y a de places. Et des centaines de visiteurs muets.
    let mut extra = Vec::new();
    for o in crowd.iter().chain(&crowd) {
        extra.push(r.endpoint(By::Public, &o.auth, &SecretKey::generate()).await);
    }
    let port = r.port(By::Public);
    let mut silent = Vec::new();
    for _ in 0..400 {
        silent.extend(tokio::net::TcpStream::connect(("127.0.0.1", port)).await);
    }
    assert!(silent.len() > 300, "{} visiteurs muets", silent.len());
    assert!(r.run.service.report().connections <= 6);
    // Débit : tout le monde relit ses messages en boucle, et assaille de demandes.
    let moved = Arc::new(AtomicUsize::new(0));
    let busy: Vec<_> = crowd
        .iter()
        .map(|o| {
            let (c, id, moved) = (o.c.clone(), o.id, moved.clone());
            let ours = o.c.list(o.id, 0, 10);
            async move {
                let blobs = ours.await.map(|(l, _)| l).unwrap_or_default();
                tokio::spawn(async move {
                    loop {
                        for b in &blobs {
                            // Compté au fil de l'eau : c'est la ligne qu'on veut voir occupée.
                            let Ok(mut f) = c.fetch(id, b.blob, 0).await else { continue };
                            let mut part = vec![0; 16 * 1024];
                            while let Ok(n @ 1..) = f.read(&mut part).await {
                                moved.fetch_add(n, Ordering::Relaxed);
                            }
                        }
                        let _ = c.deposit_bytes(id, new_token(), new_blob_id(), b"faux jeton", 0).await;
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                })
            }
        })
        .collect();
    let mut tasks = Vec::new();
    for b in busy {
        tasks.push(b.await);
    }
    // La foule est bien là, et elle prend tout ce qu'on lui laisse, au moment où l'ami arrive.
    let before = moved.load(Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(4)).await;
    let rate = (moved.load(Ordering::Relaxed) - before) / 4 / 1024;
    let full = r.run.service.report();
    println!("foule : {rate} Kio/s sur 256, {} boîtes sur 4, {} liaisons sur 6, {} Kio sur 4096", full.mailboxes, full.connections, full.bytes / 1024);
    assert!(rate > 128, "la ligne n'est pas occupée : {rate} Kio/s");
    assert_eq!((full.mailboxes, full.connections), (4, 6));
    assert!(full.bytes > 2 << 20);

    // Un ami arrive en pleine foule : appairage, jeton, gros dépôt, relève.
    let clock = Instant::now();
    let friend = r.friend().await;
    let arrival = clock.elapsed();
    let (t, clock) = (friend.token().await, Instant::now());
    let blob = new_blob_id();
    friend.c.deposit_bytes(friend.id, t, blob, &data, 0).await.unwrap();
    let crowded = clock.elapsed();
    assert!(moved.load(Ordering::Relaxed) > before, "la foule n'était plus là");
    assert!(r.run.service.hall().friends_busy(), "la foule a dû céder le passage");
    assert_eq!(friend.c.fetch_to_vec(friend.id, blob, 1 << 30).await.unwrap(), data);
    first.c.status(first.id).await.expect("l'ami d'avant est toujours relié");
    println!("arrivée {arrival:?} ; 8 Mio en {crowded:?}, contre {alone:?} au calme");
    assert!(arrival < Duration::from_secs(8), "{arrival:?}");
    assert!(crowded < alone * 4 + Duration::from_secs(2), "{crowded:?} au lieu de {alone:?}");
    let st = friend.c.status(friend.id).await.unwrap();
    assert_eq!(st.limits.mailbox_quota_bytes, 5 << 30, "sa place n'a pas changé");
    tasks.iter().for_each(|b| b.abort());
    drop((extra, silent));
    r.run.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn public_mailboxes_survive_a_restart_and_do_not_outlive_their_owner() {
    let dir = tempfile::tempdir().unwrap();
    let r = start(dir.path(), |_| {}).await;
    let (friend, a, b) = (r.friend().await, r.stranger().await, r.stranger().await);
    let t = a.token().await;
    a.c.deposit_bytes(a.id, t, new_blob_id(), b"garde-moi", 0).await.unwrap();
    r.run.shutdown().await;
    // Une ancienne version ne lit que `state.bin` : elle y trouve les amis, et aucun inconnu pris pour l'hôte.
    assert_eq!(service::summary(dir.path()).unwrap().mailboxes, 1);

    let r = start(dir.path(), |_| {}).await;
    assert_eq!(r.run.service.mailbox_count(), 3);
    let ep = r.endpoint(By::Public, &a.auth, a.ep.secret_key()).await;
    let c = r.enter(By::Public, &ep).await.unwrap();
    assert_eq!(c.list(a.id, 0, 10).await.unwrap().0.len(), 1);
    assert_eq!(c.list_tokens(a.id).await.unwrap().len(), 1);
    // `a` revient le lendemain ; `b`, jamais.
    r.clock.advance(86_400);
    c.list(a.id, 0, 10).await.unwrap();
    r.clock.advance(3 * 86_400);
    r.run.service.purge_expired().await;
    assert_eq!(r.run.service.mailbox_count(), 2);
    assert!(r.run.service.stranger(Some(&a.auth)).is_some() && r.run.service.stranger(Some(&b.auth)).is_none());
    r.clock.advance(31 * 86_400);
    r.run.service.purge_expired().await;
    assert_eq!((r.run.service.mailbox_count(), r.run.service.report().bytes), (1, 0), "reste l'ami");
    assert!(r.run.service.relay_access_allowed(Some(&friend.auth)));
    r.run.shutdown().await;

    // Fichier public abîmé : les amis démarrent quand même.
    std::fs::write(dir.path().join("public.bin"), b"n'importe quoi").unwrap();
    let r = start(dir.path(), |_| {}).await;
    assert_eq!(r.run.service.mailbox_count(), 1);
    r.run.shutdown().await;
}

/// Un jeton public présenté ailleurs que par le tri des visiteurs ne donne rien, et une voie ne se devine pas.
#[tokio::test(flavor = "multi_thread")]
async fn a_forged_lane_opens_nothing() {
    use tokio::io::AsyncWriteExt;
    let dir = tempfile::tempdir().unwrap();
    let r = start(dir.path(), |_| {}).await;
    // Une demande interminable, puis une demande vide : fermées, sans gêner personne.
    for by in [By::Friends, By::Public] {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", r.port(by))).await.unwrap();
        let _ = s.write_all(&vec![b'a'; 64 * 1024]).await;
        let mut end = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(3), s.read_to_end(&mut end)).await.expect("fermée tout de suite");
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", r.port(by))).await.unwrap();
        s.write_all(b"GET /ping HTTP/1.1\r\nHost: relais\r\nx-declined-lane: 00\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut end = String::new();
        s.read_to_string(&mut end).await.unwrap();
        assert!(end.starts_with("HTTP/1.1 200"), "{end}");
    }
    assert_eq!(r.run.service.report().connections, 0);
    r.run.shutdown().await;
}
