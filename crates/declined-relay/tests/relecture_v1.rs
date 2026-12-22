//! Relecture hostile avant la première sortie : boîtes prêtées. Chaque essai décrit ce qui DEVRAIT être
//! vrai et échoue tant que la faille existe.

use std::sync::Arc;
use std::time::Duration;

use declined_proto::mailbox::{ErrorCode, TokenPolicy};
use declined_relay::client::{Deposit, MailboxClient};
use declined_relay::common::{net_report_config, new_blob_id, new_token, relay_token_to_auth_string, token_hash};
use declined_relay::server::{self, Config, MailboxService, ManualClock, RunningRelay};
use iroh::{Endpoint, RelayConfig, RelayMap, SecretKey};

const T0: u64 = 1_900_000_000;
const MIB: u64 = 1 << 20;

struct Relay {
    run: RunningRelay,
    _dir: tempfile::TempDir,
}

struct Owner {
    ep: Endpoint,
    client: MailboxClient,
    mailbox: [u8; 32],
    auth: String,
}

impl Relay {
    async fn start(f: impl FnOnce(&mut Config)) -> Relay {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Config::local_test(dir.path().to_path_buf());
        c.limits.relay_client_rx_kib_per_second = 0;
        c.limits.pairing_attempts_per_minute = 600;
        f(&mut c);
        let run = server::start(c, Arc::new(ManualClock::new(T0)), true).await.unwrap();
        Relay { run, _dir: dir }
    }

    async fn endpoint(&self, auth: &str) -> Endpoint {
        self.endpoint_as(auth, SecretKey::generate()).await
    }

    async fn endpoint_as(&self, auth: &str, key: SecretKey) -> Endpoint {
        let map = RelayMap::from(RelayConfig::new(self.run.public_url.clone(), None).with_auth_token(auth));
        let ep = Endpoint::builder(iroh::endpoint::presets::Minimal)
            .secret_key(key)
            .relay_mode(iroh::RelayMode::Custom(map))
            .clear_ip_transports()
            .clear_address_lookup()
            .net_report_config(net_report_config())
            .bind()
            .await
            .unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(10), ep.online()).await;
        ep
    }

    async fn pair(&self, code: &str) -> Owner {
        self.pair_as(code, SecretKey::generate()).await
    }

    async fn pair_as(&self, code: &str, key: SecretKey) -> Owner {
        let ep = self.endpoint_as(code, key).await;
        let client = MailboxClient::connect(&ep, &self.run.mailbox_addr()).await.unwrap();
        let p = client.pair(Some(code)).await.unwrap();
        Owner { ep, client, mailbox: p.mailbox, auth: relay_token_to_auth_string(&p.relay_token) }
    }

    /// La personne qui a installé le relais.
    async fn host(&self) -> Owner {
        self.pair(&MailboxService::create_pairing_code(self.run.service.data_dir(), T0, 15).unwrap()).await
    }

    async fn guest(&self, host: &Owner) -> Owner {
        let key = SecretKey::generate();
        let code = host.client.invite(host.mailbox, *key.public().as_bytes()).await.unwrap();
        self.pair_as(&code, key).await
    }

    fn boxes(&self) -> usize {
        self.run.service.mailbox_count()
    }
}

impl Owner {
    fn node(&self) -> [u8; 32] {
        *self.ep.id().as_bytes()
    }
    async fn token(&self, quota: u64) -> [u8; 32] {
        let t = new_token();
        self.client.register_token(self.mailbox, token_hash(&t), TokenPolicy { quota_bytes: quota, expires_at: None }).await.unwrap();
        t
    }
}

/// Témoin : ce que les invitations savent déjà refuser.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_is_never_a_host_nor_reads_another_box() {
    let r = Relay::start(|_| {}).await;
    let host = r.host().await;
    let (g, v) = (r.guest(&host).await, r.guest(&host).await);
    let unauthorized = |e: declined_relay::client::ClientError| e.code() == Some(ErrorCode::Unauthorized);
    assert!(g.client.invite(g.mailbox, v.node()).await.is_err_and(unauthorized));
    assert!(g.client.invite(host.mailbox, v.node()).await.is_err_and(unauthorized));
    assert!(g.client.evict(g.mailbox, v.node()).await.is_err_and(unauthorized));
    assert!(g.client.list(v.mailbox, 0, 10).await.is_err_and(unauthorized));
    assert!(g.client.ack(v.mailbox, &[[1; 16]]).await.is_err_and(unauthorized));
    assert!(g.client.delete_mailbox(host.mailbox).await.is_err_and(unauthorized));
    // Se dire propriétaire avec l'appareil de l'hôte ne donne rien non plus.
    g.client.add_device(g.mailbox, host.node()).await.unwrap();
    assert!(g.client.invite(g.mailbox, v.node()).await.is_err_and(unauthorized));
    assert_eq!(r.boxes(), 3);
}

/// Le nettoyage passe toutes les minutes (et dès le démarrage). Un code annoncé « 15 minutes » (terminal) ou
/// donné pour une heure (boîte offerte) doit y survivre.
#[tokio::test(flavor = "multi_thread")]
async fn a_pairing_code_survives_the_cleaning() {
    let r = Relay::start(|_| {}).await;
    let host = r.host().await; // témoin : sans nettoyage entre-temps, un code marche
    let printed = MailboxService::create_pairing_code(r.run.service.data_dir(), T0, 15).unwrap();
    let given = host.client.invite(host.mailbox, host.node()).await.unwrap();
    let valid = |c: &str| r.run.service.relay_access_allowed(Some(c));
    assert!(valid(&printed) && valid(&given), "témoin : valables juste après leur création");
    r.run.service.purge_expired().await;
    assert!(valid(&printed) && valid(&given), "codes effacés par le premier nettoyage : terminal {}, offert {}", valid(&printed), valid(&given));
}

/// L'hôte reprend une boîte en nommant l'appareil à qui il l'avait offerte.
#[tokio::test(flavor = "multi_thread")]
async fn a_lent_box_can_always_be_taken_back() {
    let r = Relay::start(|_| {}).await;
    let host = r.host().await;
    let honest = r.guest(&host).await;
    host.client.evict(host.mailbox, honest.node()).await.unwrap();
    assert_eq!(r.boxes(), 1, "témoin : une boîte ordinaire est reprise");

    // L'invité change l'appareil de sa boîte dès qu'il l'a.
    let g = r.guest(&host).await;
    let known = g.node();
    let other = r.endpoint(&g.auth).await;
    g.client.add_device(g.mailbox, *other.id().as_bytes()).await.unwrap();
    let c2 = MailboxClient::connect(&other, &r.run.mailbox_addr()).await.unwrap();
    c2.remove_device(g.mailbox, known).await.unwrap();
    let answer = host.client.evict(host.mailbox, known).await;
    let alive = c2.status(g.mailbox).await.is_ok();
    assert!(!alive && r.boxes() == 1, "réponse à l'hôte : {answer:?} ; l'invité retiré garde sa boîte : {alive}");
}

/// Quatre invités suffisent avec les réglages livrés (5 Gio par boîte, 20 Gio en tout) ; ici à l'échelle
/// 1/1024. Aucun octet n'est envoyé : la place est réservée à l'annonce, pour 24 h.
#[tokio::test(flavor = "multi_thread")]
async fn guests_cannot_close_the_relay_to_its_owner() {
    let r = Relay::start(|c| {
        c.limits.mailbox_quota_mib = 5;
        c.limits.disk_quota_mib = 20;
        c.limits.max_blob_mib = 4;
        c.limits.requests_per_minute_per_token = 6000;
    })
    .await;
    let host = r.host().await;
    let mine = host.token(5 * MIB).await;
    let addr = r.run.mailbox_addr();
    let to_host = || async {
        let ep = r.endpoint(&host.auth).await;
        let c = MailboxClient::connect(&ep, &addr).await.unwrap();
        c.deposit_bytes(host.mailbox, mine, new_blob_id(), b"un message", 0).await
    };
    to_host().await.expect("témoin : l'hôte reçoit");
    let mut sent = 0;
    for _ in 0..5 {
        let g = r.guest(&host).await;
        let t = g.token(5 * MIB).await;
        // 4 Mio, puis de plus en plus petit : le moindre espace restant est réservé.
        for total_len in (0..=22).rev().map(|n| 1u64 << n) {
            let d = Deposit { mailbox: g.mailbox, token: t, blob: new_blob_id(), total_len, offset: 0, ttl_secs: 0 };
            // Annonce la taille, puis se tait et s'en va.
            let (silent, _open) = tokio::io::duplex(8);
            let _ = tokio::time::timeout(Duration::from_millis(150), g.client.deposit(&d, silent)).await;
            sent += 1;
        }
    }
    let used: u64 = std::fs::read_dir(r.run.service.data_dir().join("blobs")).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum();
    assert!(used < MIB, "témoin : presque rien n'est vraiment écrit ({used} octets)");
    let after = to_host().await;
    assert!(after.is_ok(), "{sent} annonces sans contenu, et l'hôte ne reçoit plus rien : {after:?}");
}

/// Un code offert à une personne ne sert à aucune autre, et une nouvelle offre remplace la boîte d'avant.
#[tokio::test(flavor = "multi_thread")]
async fn a_lent_box_is_personal_and_unique() {
    let r = Relay::start(|_| {}).await;
    let host = r.host().await;
    let key = SecretKey::generate();
    let code = host.client.invite(host.mailbox, *key.public().as_bytes()).await.unwrap();
    let thief = r.endpoint(&code).await;
    let c = MailboxClient::connect(&thief, &r.run.mailbox_addr()).await.unwrap();
    assert_eq!(c.pair(Some(&code)).await.unwrap_err().code(), Some(ErrorCode::Unauthorized));
    let first = r.pair_as(&code, key.clone()).await;
    first.ep.close().await;
    let again = host.client.invite(host.mailbox, *key.public().as_bytes()).await.unwrap();
    let second = r.pair_as(&again, key).await;
    assert_eq!(r.boxes(), 2);
    assert_ne!(first.mailbox, second.mailbox);
    // Un accès de plus, pour une identité séparée : distinct, et repris avec la boîte.
    let extra = relay_token_to_auth_string(&second.client.access_token(second.mailbox).await.unwrap());
    let ok = |t: &str| r.run.service.relay_access_allowed(Some(t));
    assert!(ok(&extra) && extra != second.auth);
    host.client.evict(host.mailbox, second.node()).await.unwrap();
    assert!(!ok(&extra) && !ok(&second.auth) && r.boxes() == 1);
}
