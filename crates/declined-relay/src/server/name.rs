//! `declined-relay nom`: keeps a DuckDNS name pointing at this home, with a Let's Encrypt certificate.
//!
//! Runs apart from the relay, a few seconds at a time, because it needs to go out on the Internet and the relay must
//! not. It never sees the relay's data; the relay only reads the certificate it leaves.
//!
//! Two ways to prove the name to Let's Encrypt. With the DuckDNS token: through DNS, so any outside port works, and
//! the address is followed when it changes. Without any secret: through the open port itself (TLS-ALPN-01, RFC 8737),
//! for any domain name, as long as the outside port is 443.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use instant_acme::{Account, AccountCredentials, AuthorizationStatus, ChallengeType, Identifier, LetsEncrypt, NewAccount, NewOrder, OrderStatus, RetryPolicy};

/// Renewed when a third of its life is left.
const RENEW_AT: f64 = 1.0 / 3.0;

/// Where things are, and which name to keep.
pub struct Name {
    /// `monrelais.duckdns.org`
    pub domain: String,
    /// File holding the DuckDNS token (never printed, never on the command line). Absent or empty: no secret at all.
    pub token: PathBuf,
    /// Directory receiving `certificat.pem` and `cle.pem`. The Let's Encrypt account stays next to the token, out of
    /// the relay's sight.
    pub dir: PathBuf,
    /// Where outside port 443 arrives on this machine, for the proof without a token.
    pub port: u16,
    /// Let's Encrypt's test service: same steps, certificate not trusted by apps.
    pub trial: bool,
}

/// The label DuckDNS knows, or why the name cannot be one of theirs.
pub fn label(domain: &str) -> Result<&str, String> {
    let l = domain.strip_suffix(".duckdns.org").ok_or("cette commande ne gère que les noms en .duckdns.org")?;
    let ok = !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !l.starts_with('-') && !l.ends_with('-');
    if ok { Ok(l) } else { Err("nom DuckDNS invalide : lettres minuscules, chiffres et tirets".into()) }
}

fn token(p: &Path) -> Result<String, String> {
    let t = std::fs::read_to_string(p).map_err(|e| format!("jeton DuckDNS illisible : {e}"))?;
    let t = t.trim();
    if t.len() == 36 && t.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') { Ok(t.into()) } else { Err("le jeton DuckDNS doit ressembler à xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx".into()) }
}

/// The address contains the token: errors are reported without it.
async fn duckdns(http: &reqwest::Client, label: &str, token: &str, what: &str) -> Result<(), String> {
    let url = format!("https://www.duckdns.org/update?domains={label}&token={token}{what}");
    let r = http.get(url).send().await.map_err(|e| format!("DuckDNS injoignable : {}", e.without_url()))?;
    match r.text().await.map_err(|e| format!("DuckDNS : {}", e.without_url()))?.trim() {
        "OK" => Ok(()),
        _ => Err("DuckDNS a refusé : vérifie le nom et le jeton".into()),
    }
}

/// Part of the certificate's life still ahead, 0 if there is none or it is for another name.
fn life_left(dir: &Path, domain: &str) -> f64 {
    let Ok(s) = std::fs::read_to_string(dir.join("validite")) else { return 0.0 };
    let mut w = s.split_whitespace();
    let (Some(d), Some(Ok(from)), Some(Ok(to))) = (w.next(), w.next().map(str::parse::<f64>), w.next().map(str::parse::<f64>)) else { return 0.0 };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    if d != domain || to <= from || !dir.join("certificat.pem").exists() || !dir.join("cle.pem").exists() { 0.0 } else { ((to - now) / (to - from)).clamp(0.0, 1.0) }
}

fn write(dir: &Path, name: &str, data: &str) -> Result<(), String> {
    use std::io::Write;
    let tmp = dir.join(format!("{name}.neuf"));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let e = |e: std::io::Error| format!("{name} : {e}");
    let mut f = o.open(&tmp).map_err(e)?;
    f.write_all(data.as_bytes()).and_then(|()| f.sync_all()).map_err(e)?;
    std::fs::rename(&tmp, dir.join(name)).map_err(e)
}

/// Let's Encrypt shuts out a name that keeps failing: tries are spaced out, further and further. Kept next to the
/// token; `installer.sh` removes it, because someone has just fixed something.
const REST: &str = "attente";

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Minutes left before the next try.
fn resting(n: &Name) -> Option<u64> {
    let s = std::fs::read_to_string(n.token.parent()?.join(REST)).ok()?;
    let until: u64 = s.split_whitespace().nth(1)?.parse().ok()?;
    let left = until.checked_sub(now())?;
    (left > 0 && left <= 86_400).then_some(left.div_ceil(60))
}

fn rest(n: &Name, ok: bool) {
    let Some(dir) = n.token.parent() else { return };
    let f = dir.join(REST);
    if ok {
        let _ = std::fs::remove_file(f);
        return;
    }
    let fails: usize = std::fs::read_to_string(&f).ok().and_then(|s| s.split_whitespace().next()?.parse().ok()).unwrap_or(0);
    let wait = [900, 3600, 10_800, 43_200, 86_400][fails.min(4)];
    let _ = write(dir, REST, &format!("{} {}\n", fails + 1, now() + wait));
}

/// Updates the address, and renews the certificate when it is time. Returns what was done.
pub async fn keep(n: &Name) -> Result<String, String> {
    if std::fs::metadata(&n.token).map_or(0, |m| m.len()) == 0 {
        if !valid(&n.domain) {
            return Err("nom de domaine invalide".into());
        }
        if life_left(&n.dir, &n.domain) > RENEW_AT {
            return Ok("certificat encore bon".into());
        }
        if let Some(m) = resting(n) {
            return Ok(format!("certificat refusé la dernière fois, nouvel essai dans {m} min"));
        }
        let r = certificate(n, Proof::Port).await;
        rest(n, r.is_ok());
        for f in [PROOF.0, PROOF.1] {
            let _ = std::fs::remove_file(n.dir.join(f));
        }
        return r.map(|()| "nouveau certificat".into());
    }
    let (label, token) = (label(&n.domain)?, token(&n.token)?);
    let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    // Without `ip`, DuckDNS takes the address the request comes from.
    duckdns(&http, label, &token, "&ip=").await?;
    if life_left(&n.dir, &n.domain) > RENEW_AT {
        return Ok("adresse à jour, certificat encore bon".into());
    }
    if let Some(m) = resting(n) {
        return Ok(format!("adresse à jour, certificat refusé la dernière fois, nouvel essai dans {m} min"));
    }
    let r = certificate(n, Proof::Dns(&http, label, &token)).await;
    rest(n, r.is_ok());
    // The proof is of no use afterwards, whether it worked or not.
    let _ = duckdns(&http, label, &token, "&txt=effacer&clear=true").await;
    r?;
    Ok("adresse à jour, nouveau certificat".into())
}

enum Proof<'a> {
    Dns(&'a reqwest::Client, &'a str, &'a str),
    Port,
}

/// Certificate and key shown to Let's Encrypt only, by the relay's door or by us if it is not open yet.
pub const PROOF: (&str, &str) = ("preuve.pem", "preuve-cle.pem");

fn valid(domain: &str) -> bool {
    domain.len() <= 253
        && domain.contains('.')
        && domain.split('.').all(|l| !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !l.starts_with('-') && !l.ends_with('-'))
}

fn proof_pair(domain: &str, digest: &[u8]) -> Result<(String, String), rcgen::Error> {
    let mut p = rcgen::CertificateParams::new([domain.to_string()])?;
    p.custom_extensions = vec![rcgen::CustomExtension::new_acme_identifier(digest)];
    let key = rcgen::KeyPair::generate()?;
    Ok((p.self_signed(&key)?.pem(), key.serialize_pem()))
}

/// Answers on the port while the relay is not there to do it. Nothing to do if it is.
fn stand_in(n: &Name) -> Result<Option<tokio::task::JoinHandle<()>>, String> {
    let l = match std::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, n.port)) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => return Ok(None),
        Err(e) => return Err(format!("port {} : {e}", n.port)),
    };
    l.set_nonblocking(true).map_err(|e| e.to_string())?;
    let l = tokio::net::TcpListener::from_std(l).map_err(|e| e.to_string())?;
    let tls = tokio_rustls::TlsAcceptor::from(super::door::proof_only(&n.dir)?);
    Ok(Some(tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let _ = tokio::time::timeout(Duration::from_secs(10), tls.accept(s)).await;
        }
    })))
}

async fn certificate(n: &Name, proof: Proof<'_>) -> Result<(), String> {
    let e = |e: instant_acme::Error| format!("Let's Encrypt : {e}");
    let file = if n.trial { "compte-essai.json" } else { "compte.json" };
    let private = n.token.parent().ok_or("dossier du jeton")?;
    let known = std::fs::read_to_string(private.join(file)).ok().and_then(|s| serde_json::from_str::<AccountCredentials>(&s).ok());
    let account = match known {
        Some(c) => Account::builder().map_err(e)?.from_credentials(c).await.map_err(e)?,
        None => {
            let url = if n.trial { LetsEncrypt::Staging.url() } else { LetsEncrypt::Production.url() };
            let new = NewAccount { contact: &[], terms_of_service_agreed: true, only_return_existing: false };
            let (a, c) = Account::builder().map_err(e)?.create(&new, url.to_owned(), None).await.map_err(e)?;
            write(private, file, &serde_json::to_string(&c).map_err(|x| x.to_string())?)?;
            a
        }
    };
    let ids = [Identifier::Dns(n.domain.clone())];
    let mut order = account.new_order(&NewOrder::new(&ids)).await.map_err(e)?;
    let mut helper = None;
    let mut all = order.authorizations();
    while let Some(a) = all.next().await {
        let mut a = a.map_err(e)?;
        if a.status == AuthorizationStatus::Valid {
            continue;
        }
        let kind = if matches!(proof, Proof::Port) { ChallengeType::TlsAlpn01 } else { ChallengeType::Dns01 };
        let mut c = a.challenge(kind).ok_or("Let's Encrypt ne propose pas cette preuve")?;
        match proof {
            Proof::Dns(http, label, token) => {
                duckdns(http, label, token, &format!("&txt={}", c.key_authorization().dns_value())).await?;
                // DuckDNS keeps answers for up to a minute.
                tokio::time::sleep(Duration::from_secs(70)).await;
            }
            Proof::Port => {
                let (cert, key) = proof_pair(&n.domain, c.key_authorization().digest().as_ref()).map_err(|x| x.to_string())?;
                write(&n.dir, PROOF.1, &key)?;
                write(&n.dir, PROOF.0, &cert)?;
                helper = stand_in(n)?;
            }
        }
        c.set_ready().await.map_err(e)?;
    }
    let wait = RetryPolicy::new().timeout(Duration::from_secs(180));
    let ready = order.poll_ready(&wait).await;
    if let Some(h) = helper {
        h.abort();
        let _ = h.await; // the port is free again before anyone else needs it
    }
    if ready.map_err(e)? != OrderStatus::Ready {
        return Err(match proof {
            Proof::Dns(..) => "Let's Encrypt n'a pas trouvé la preuve sur DuckDNS. Réessaie dans une heure.".into(),
            Proof::Port => format!("Let's Encrypt n'a pas pu entrer par le port 443. Vérifie que le nom mène à ta box, et que son port 443 est redirigé vers le port {} de cette machine.", n.port),
        });
    }
    let key = order.finalize().await.map_err(e)?;
    let cert = order.poll_certificate(&wait).await.map_err(e)?;
    let (from, to) = validity(&cert)?;
    // Key first: the relay looks at the certificate's date, and refuses a pair that does not match.
    write(&n.dir, "cle.pem", &key)?;
    write(&n.dir, "certificat.pem", &cert)?;
    write(&n.dir, "validite", &format!("{} {from} {to}\n", n.domain))
}

/// Dates of a certificate. Let's Encrypt shortens their life over the years: never assumed.
fn validity(pem: &str) -> Result<(i64, i64), String> {
    use rustls::pki_types::{pem::PemObject, CertificateDer};
    let der = CertificateDer::from_pem_slice(pem.as_bytes()).map_err(|e| e.to_string())?;
    let (_, c) = x509_parser::parse_x509_certificate(&der).map_err(|e| e.to_string())?;
    Ok((c.validity().not_before.timestamp(), c.validity().not_after.timestamp()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_tokens() {
        assert_eq!(label("mon-relais.duckdns.org"), Ok("mon-relais"));
        for bad in ["duckdns.org", ".duckdns.org", "a.b.duckdns.org", "Mon.duckdns.org", "x&token=1.duckdns.org", "exemple.fr", "-a.duckdns.org"] {
            assert!(label(bad).is_err(), "{bad}");
        }
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("jeton");
        std::fs::write(&f, "12345678-1234-1234-1234-123456789abc\n").unwrap();
        assert!(token(&f).is_ok());
        std::fs::write(&f, "x&ip=1.2.3.4").unwrap();
        assert!(!token(&f).unwrap_err().contains("1.2.3.4"));
    }

    #[test]
    fn failures_space_out_the_tries() {
        let d = tempfile::tempdir().unwrap();
        let n = Name { domain: "a.fr".into(), token: d.path().join("jeton"), dir: d.path().into(), port: 1, trial: true };
        assert_eq!(resting(&n), None);
        for m in [15, 60, 180, 720, 1440, 1440] {
            rest(&n, false);
            assert_eq!(resting(&n), Some(m));
        }
        rest(&n, true);
        assert_eq!(resting(&n), None);
    }

    #[test]
    fn any_domain_without_a_token() {
        for good in ["relais.exemple.fr", "a.duckdns.org", "xn--caf-dma.fr"] {
            assert!(valid(good), "{good}");
        }
        for bad in ["localhost", "a..fr", "Relais.fr", "a b.fr", "-a.fr", "", "a.fr/x"] {
            assert!(!valid(bad), "{bad}");
        }
    }

    /// What Let's Encrypt looks for (RFC 8737): its own protocol, the name, and the digest in a critical extension.
    #[tokio::test]
    async fn the_proof_is_shown_to_the_inspector_only() {
        use rustls::pki_types::{pem::PemObject, CertificateDer};
        let _ = std::sync::Arc::unwrap_or_clone(iroh_relay::tls::default_provider()).install_default();
        let d = tempfile::tempdir().unwrap();
        let (c, k) = proof_pair("relais.exemple.fr", &[7; 32]).unwrap();
        write(d.path(), PROOF.0, &c).unwrap();
        write(d.path(), PROOF.1, &k).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let n = Name { domain: "relais.exemple.fr".into(), token: d.path().join("rien"), dir: d.path().into(), port, trial: true };
        let helper = stand_in(&n).unwrap().expect("port libre");
        assert!(stand_in(&n).unwrap().is_none(), "déjà tenu");

        let der = CertificateDer::from_pem_slice(c.as_bytes()).unwrap();
        #[derive(Debug)]
        struct Any;
        impl rustls::client::danger::ServerCertVerifier for Any {
            fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &rustls::pki_types::ServerName<'_>, _: &[u8], _: rustls::pki_types::UnixTime) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
                Ok(rustls::client::danger::ServerCertVerified::assertion())
            }
            fn verify_tls12_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
                Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
            }
            fn verify_tls13_signature(&self, _: &[u8], _: &CertificateDer<'_>, _: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
                Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
            }
            fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
                iroh_relay::tls::default_provider().signature_verification_algorithms.supported_schemes()
            }
        }
        let visit = |alpn: &[u8]| {
            let mut c = rustls::ClientConfig::builder_with_provider(iroh_relay::tls::default_provider()).with_safe_default_protocol_versions().unwrap().dangerous().with_custom_certificate_verifier(std::sync::Arc::new(Any)).with_no_client_auth();
            c.alpn_protocols = vec![alpn.to_vec()];
            async move {
                let s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                tokio_rustls::TlsConnector::from(std::sync::Arc::new(c)).connect("relais.exemple.fr".try_into().unwrap(), s).await
            }
        };
        let s = visit(b"acme-tls/1").await.unwrap();
        assert_eq!(s.get_ref().1.peer_certificates().unwrap()[0], der);
        assert!(visit(b"http/1.1").await.is_err());
        helper.abort();
        let (_, x) = x509_parser::parse_x509_certificate(&der).unwrap();
        let ext = x.extensions().iter().find(|e| e.oid.to_id_string() == "1.3.6.1.5.5.7.1.31").expect("extension");
        assert!(ext.critical && ext.value.ends_with(&[7; 32]));
    }

    #[test]
    fn a_certificate_is_renewed_in_time_and_for_the_right_name() {
        let d = tempfile::tempdir().unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let set = |from: u64, to: u64| write(d.path(), "validite", &format!("a.duckdns.org {from} {to}\n")).unwrap();
        set(now, now + 100);
        assert_eq!(life_left(d.path(), "a.duckdns.org"), 0.0, "fichiers absents");
        write(d.path(), "certificat.pem", "x").unwrap();
        write(d.path(), "cle.pem", "x").unwrap();
        assert!(life_left(d.path(), "a.duckdns.org") > 0.9);
        assert_eq!(life_left(d.path(), "b.duckdns.org"), 0.0);
        set(now - 80, now + 20);
        assert!(life_left(d.path(), "a.duckdns.org") < RENEW_AT);
        set(now - 200, now - 100);
        assert_eq!(life_left(d.path(), "a.duckdns.org"), 0.0);
    }
}
