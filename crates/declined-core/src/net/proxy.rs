//! Petit proxy HTTP local entre iroh et Tor : lit la demande, laisse l'appelant ouvrir la liaison, puis
//! recopie. Il ne résout jamais un nom et n'ouvre rien lui-même : ce choix revient à `dial`.

use std::io;
use std::time::Duration;

use tokio::io::{copy_bidirectional, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

/// iroh ne choisit son relais qu'après une mesure réussie en moins de 3 s. Un circuit neuf vers une
/// `.onion` en demande souvent plus : passé ce délai, on répond à sa place, et la liaison continue.
const PROBE: Duration = Duration::from_secs(2);

/// Où aller, et pour qui : deux demandes de `user` différents ne doivent pas partager un circuit Tor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub user: String,
    pub host: String,
    pub port: u16,
}

/// Sert une demande `CONNECT hôte:port`, ou `GET http://hôte/…` (mesure de latence d'iroh vers un
/// relais `.onion`, qui n'a pas de certificat).
pub async fn serve<S, F>(mut s: TcpStream, dial: impl FnOnce(Target) -> F) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: Future<Output = io::Result<S>>,
{
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 8192 {
            return s.write_all(b"HTTP/1.1 431 Too Large\r\n\r\n").await;
        }
        head.push(s.read_u8().await?);
    }
    let Some((target, connect)) = parse(&String::from_utf8_lossy(&head)) else {
        return s.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n").await;
    };
    let up = if connect {
        dial(target).await
    } else {
        match tokio::time::timeout(PROBE, dial(target)).await {
            Ok(r) => r,
            Err(_) => return s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await,
        }
    };
    let Ok(mut up) = up else {
        return s.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await;
    };
    if connect {
        s.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?;
    } else {
        up.write_all(&head).await?;
        up.flush().await?;
    }
    copy_bidirectional(&mut s, &mut up).await.map(|_| ())
}

fn parse(head: &str) -> Option<(Target, bool)> {
    let user = head
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("proxy-authorization"))
        .map(|(_, v)| v.trim().to_string())
        .unwrap_or_default();
    let mut words = head.lines().next()?.split(' ');
    let (method, what) = (words.next()?, words.next()?);
    let (host, port) = match method {
        "CONNECT" => what.rsplit_once(':').and_then(|(h, p)| Some((h, p.parse().ok()?)))?,
        "GET" => {
            let at = what.strip_prefix("http://")?.split('/').next()?;
            at.rsplit_once(':').and_then(|(h, p)| Some((h, p.parse().ok()?))).unwrap_or((at, 80))
        }
        _ => return None,
    };
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    (!host.is_empty()).then_some((Target { user, host, port }, method == "CONNECT"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        let t = |user: &str, host: &str, port| Target { user: user.into(), host: host.into(), port };
        assert_eq!(parse("CONNECT Relais.exemple:443 HTTP/1.1\r\nproxy-authorization: Basic YTo=\r\n\r\n"), Some((t("Basic YTo=", "relais.exemple", 443), true)));
        assert_eq!(parse("GET http://abc.onion/ping HTTP/1.1\r\n\r\n"), Some((t("", "abc.onion", 80), false)));
        assert_eq!(parse("GET http://abc.onion:81/ping HTTP/1.1\r\n\r\n"), Some((t("", "abc.onion", 81), false)));
        // Une page web ouverte dans un navigateur ne sait envoyer que ceci : refusé.
        assert_eq!(parse("GET /ping HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"), None);
        assert_eq!(parse("POST http://abc.onion/ HTTP/1.1\r\n\r\n"), None);
    }
}
