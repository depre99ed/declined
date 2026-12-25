//! Shared by the relay and the client: framing, token hashing, pairing tickets.

use declined_proto::mailbox::{RelayAccessToken, Token, TokenHash};
use serde::{Serialize, de::DeserializeOwned};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Domain-separation context for [`token_hash`].
const TOKEN_HASH_CONTEXT: &str = "declined/mailbox/1 token-hash";
/// Domain-separation context for [`relay_token_hash`].
const RELAY_TOKEN_HASH_CONTEXT: &str = "declined/relay/1 access-token-hash";
/// Domain-separation context for [`pairing_code_hash`].
const PAIRING_HASH_CONTEXT: &str = "declined/relay/1 pairing-code-hash";

/// Prefix of a pairing ticket string.
pub const TICKET_PREFIX: &str = "declined-relais:";

/// Prefix of a public relay line string.
pub const PUBLIC_PREFIX: &str = "declined-public:";
/// Relay access "token" of someone who has no mailbox yet. Not a secret: it only opens the small, slow and short
/// waiting room of a public relay, just long enough to ask for a mailbox.
pub const PUBLIC_ENTRY: &str = "declinedpublic1";

/// Alphabet of pairing codes (Crockford base32: no I, L, O, U).
const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Number of significant characters in a pairing code (12 x 5 bits = 60 bits).
pub const PAIRING_CODE_CHARS: usize = 12;

/// Errors of the framing layer.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    #[error("frame too large ({0} bytes)")]
    TooLarge(u32),
    #[error("malformed frame: {0}")]
    Decode(#[from] postcard::Error),
    #[error("stream ended before a frame was received")]
    Eof,
}

/// Writes `len(u32 BE) || postcard(value)`.
pub async fn write_frame<W, T>(w: &mut W, value: &T, max: u32) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let body = postcard::to_allocvec(value)?;
    let len = u32::try_from(body.len()).map_err(|_| FrameError::TooLarge(u32::MAX))?;
    if len > max {
        return Err(FrameError::TooLarge(len));
    }
    let mut buf = Vec::with_capacity(4 + body.len());
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(&body);
    w.write_all(&buf).await?;
    Ok(())
}

/// Reads one frame of at most `max` bytes. Never allocates more than `max`.
pub async fn read_frame<R, T>(r: &mut R, max: u32) -> Result<T, FrameError>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let mut len = [0u8; 4];
    match r.read_exact(&mut len).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Err(FrameError::Eof),
        Err(e) => return Err(e.into()),
    }
    let len = u32::from_be_bytes(len);
    if len > max {
        return Err(FrameError::TooLarge(len));
    }
    let mut body = vec![0u8; len as usize];
    r.read_exact(&mut body).await?;
    Ok(postcard::from_bytes(&body)?)
}

/// Hash under which the relay stores a depositor capability token.
pub fn token_hash(token: &Token) -> TokenHash {
    blake3::derive_key(TOKEN_HASH_CONTEXT, token)
}

/// Hash under which the relay stores a relay access token.
pub fn relay_token_hash(token: &RelayAccessToken) -> [u8; 32] {
    blake3::derive_key(RELAY_TOKEN_HASH_CONTEXT, token)
}

/// String form of a relay access token, to put in iroh's `RelayConfig::auth_token`.
pub fn relay_token_to_auth_string(token: &RelayAccessToken) -> String {
    hex::encode(token)
}

/// Parses the string form of a relay access token.
pub fn relay_token_from_auth_string(s: &str) -> Option<RelayAccessToken> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    hex::decode_to_slice(s, &mut out).ok()?;
    Some(out)
}

/// Fills a buffer with OS randomness.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("OS random generator unavailable");
    b
}

/// A fresh random 32-byte capability token (owner side).
pub fn new_token() -> Token {
    random_bytes()
}

/// A fresh random blob id (depositor side).
pub fn new_blob_id() -> declined_proto::mailbox::BlobId {
    random_bytes()
}

/// Generates a pairing code like `7KQ2-M9XD-4TRW` (60 random bits).
pub fn new_pairing_code() -> String {
    let raw: [u8; PAIRING_CODE_CHARS] = random_bytes();
    let chars: Vec<char> = raw
        .iter()
        .map(|b| CODE_ALPHABET[(b & 31) as usize] as char)
        .collect();
    chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// Normalises a pairing code typed by a human (case, dashes, spaces, Crockford
/// look-alikes). Returns `None` if it cannot be a valid code.
pub fn normalize_pairing_code(code: &str) -> Option<String> {
    if code.len() > declined_proto::mailbox::MAX_PAIRING_CODE_LEN {
        return None;
    }
    let mut out = String::with_capacity(PAIRING_CODE_CHARS);
    for c in code.chars() {
        let c = match c.to_ascii_uppercase() {
            '-' | ' ' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if !CODE_ALPHABET.contains(&(c as u8)) || !c.is_ascii() {
            return None;
        }
        out.push(c);
    }
    (out.len() == PAIRING_CODE_CHARS).then_some(out)
}

/// Hash under which the relay stores a pending pairing code.
pub fn pairing_code_hash(code: &str) -> Option<[u8; 32]> {
    let n = normalize_pairing_code(code)?;
    Some(blake3::derive_key(PAIRING_HASH_CONTEXT, n.as_bytes()))
}

/// Is this a v3 onion address (`<56 base32 characters>.onion`)?
pub fn is_onion(s: &str) -> bool {
    s.strip_suffix(".onion").is_some_and(|k| {
        k.len() == 56 && k.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
    })
}

/// Everything an owner app needs to pair with a relay, as printed by `declined-relay pair`.
///
/// String form: `declined-relais:<relay_url>#<mailbox endpoint id, z-base-32>#<code>`, with
/// `#<onion address>` after the URL when the relay has both a public and an onion address.
/// The `code` is also accepted by the relay as a temporary relay access token, so the app can
/// connect before it has a real one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingTicket {
    /// Public URL of the relay, e.g. `https://monrelais.duckdns.org`.
    pub relay_url: iroh::RelayUrl,
    /// Onion address of the same relay, when it also has a public one.
    pub onion: Option<String>,
    /// iroh endpoint id of the relay's mailbox service.
    pub mailbox_node: iroh::EndpointId,
    /// One-time pairing code.
    pub code: String,
}

impl std::fmt::Display for PairingTicket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{TICKET_PREFIX}{}", self.relay_url)?;
        if let Some(o) = &self.onion {
            write!(f, "#{o}")?;
        }
        write!(f, "#{}#{}", self.mailbox_node.to_z32(), self.code)
    }
}

impl std::str::FromStr for PairingTicket {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let rest = s
            .trim()
            .strip_prefix(TICKET_PREFIX)
            .ok_or("préfixe manquant")?;
        let mut parts = rest.rsplitn(3, '#');
        let code = parts.next().ok_or("code manquant")?;
        let node = parts.next().ok_or("identifiant manquant")?;
        let url = parts.next().ok_or("adresse manquante")?;
        let (url, onion) = match url.split_once('#') {
            Some((u, o)) if is_onion(o) => (u, Some(o.to_owned())),
            Some(_) => return Err("adresse .onion invalide"),
            None => (url, None),
        };
        let code = normalize_pairing_code(code).ok_or("code invalide")?;
        Ok(Self {
            relay_url: url.parse().map_err(|_| "adresse invalide")?,
            onion,
            mailbox_node: iroh::EndpointId::from_z32(node).map_err(|_| "identifiant invalide")?,
            code,
        })
    }
}

/// A relay opened to everybody: its onion address (never an ordinary one) and its mailbox service.
///
/// String form: `declined-public:<onion>#<mailbox endpoint id, z-base-32>`. Printed by `declined-relay public status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicRelay {
    pub onion: String,
    pub mailbox_node: iroh::EndpointId,
}

impl std::fmt::Display for PublicRelay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{PUBLIC_PREFIX}{}#{}", self.onion, self.mailbox_node.to_z32())
    }
}

impl std::str::FromStr for PublicRelay {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let rest = s.trim().strip_prefix(PUBLIC_PREFIX).ok_or("préfixe manquant")?;
        let (onion, node) = rest.split_once('#').ok_or("identifiant manquant")?;
        if !is_onion(onion) {
            return Err("seule une adresse .onion est acceptée");
        }
        Ok(Self { onion: onion.into(), mailbox_node: iroh::EndpointId::from_z32(node).map_err(|_| "identifiant invalide")? })
    }
}

/// Network-probe settings for Declined endpoints: HTTPS latency probes to the configured relays
/// stay on (without them a relay-only endpoint never picks a home relay), the captive-portal
/// check (plain HTTP on port 80) is off.
pub fn net_report_config() -> iroh::NetReportConfig {
    let mut c = iroh::NetReportConfig::default();
    c.captive_portal_check = false;
    c
}

/// Address of a relay's mailbox service: relay URL + mailbox endpoint id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxAddr {
    pub relay_url: iroh::RelayUrl,
    pub node: iroh::EndpointId,
}

impl MailboxAddr {
    /// The iroh address to dial (relay path only: the mailbox service has no direct address).
    pub fn endpoint_addr(&self) -> iroh::EndpointAddr {
        iroh::EndpointAddr::new(self.node).with_relay_url(self.relay_url.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_code_roundtrip() {
        let c = new_pairing_code();
        assert_eq!(c.len(), 14);
        let n = normalize_pairing_code(&c.to_lowercase()).unwrap();
        assert_eq!(n, c.replace('-', ""));
        assert!(normalize_pairing_code("ABC").is_none());
        assert!(normalize_pairing_code("UUUU-UUUU-UUUU").is_none());
        assert_eq!(pairing_code_hash(&c), pairing_code_hash(&c.to_lowercase()));
    }

    #[test]
    fn ticket_roundtrip() {
        let key = iroh::SecretKey::from_bytes(&[7; 32]);
        let onion = "a".repeat(56) + ".onion";
        for (url, onion) in [
            ("https://relais.example.org".to_owned(), None),
            ("https://relais.example.org".to_owned(), Some(onion.clone())),
            (format!("http://{onion}"), None),
        ] {
            let t = PairingTicket {
                relay_url: url.parse().unwrap(),
                onion,
                mailbox_node: key.public(),
                code: normalize_pairing_code(&new_pairing_code()).unwrap(),
            };
            let s = t.to_string();
            assert_eq!(s.parse::<PairingTicket>().unwrap(), t);
        }
    }

    #[test]
    fn a_public_line_never_holds_an_ordinary_address() {
        let p = PublicRelay { onion: "a".repeat(56) + ".onion", mailbox_node: iroh::SecretKey::from_bytes(&[7; 32]).public() };
        assert_eq!(p.to_string().parse::<PublicRelay>().unwrap(), p);
        let node = p.mailbox_node.to_z32();
        for bad in [format!("{PUBLIC_PREFIX}relais.example.org#{node}"), format!("{PUBLIC_PREFIX}https://relais.example.org#{node}"), format!("{PUBLIC_PREFIX}{}", p.onion), String::new()] {
            assert!(bad.parse::<PublicRelay>().is_err(), "{bad}");
        }
    }

    #[test]
    fn relay_token_string() {
        let t = random_bytes::<32>();
        assert_eq!(
            relay_token_from_auth_string(&relay_token_to_auth_string(&t)),
            Some(t)
        );
    }
}
