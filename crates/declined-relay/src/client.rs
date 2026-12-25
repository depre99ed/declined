//! Client side of the mailbox protocol (feature `client`), used by `declined-core`.
//!
//! The app owns its iroh [`Endpoint`]s; this module only opens connections with the
//! `declined/mailbox/1` ALPN on them.
//!
//! * Owner operations: use the app's **device** endpoint (its `EndpointId` is the owner id).
//! * Deposits: use a **throw-away** endpoint (see [`relay_only_endpoint`]) so the relay cannot
//!   link deposits to a contact's identity, only to the token and the IP.
//!
//! ```no_run
//! # async fn demo(ep: iroh::Endpoint, addr: declined_relay::common::MailboxAddr) -> Result<(), declined_relay::client::ClientError> {
//! use declined_relay::client::MailboxClient;
//! let c = MailboxClient::connect(&ep, &addr).await?;
//! let paired = c.pair(Some("7KQ2-M9XD-4TRW")).await?;
//! let token = declined_relay::common::new_token();
//! c.register_token(paired.mailbox, declined_relay::common::token_hash(&token),
//!     declined_proto::mailbox::TokenPolicy { quota_bytes: 1 << 30, expires_at: None }).await?;
//! # Ok(()) }
//! ```

use std::pin::Pin;
use std::task::{Context, Poll};

use declined_proto::ALPN_MAILBOX;
use declined_proto::mailbox::{
    BlobId, BlobInfo, DeviceId, ErrorCode, MAX_REQUEST_FRAME, MAX_RESPONSE_FRAME, MailboxId,
    MailboxLimits, MailboxStatus, RelayAccessToken, Request, RequestV1, Response, ResponseV1,
    Token, TokenHash, TokenInfo, TokenPolicy,
};
use iroh::Endpoint;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};

use crate::common::{FrameError, MailboxAddr, read_frame, write_frame};

/// Errors returned by [`MailboxClient`].
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("connexion au relais impossible : {0}")]
    Connect(String),
    #[error("flux QUIC interrompu : {0}")]
    Stream(String),
    #[error("trame invalide : {0}")]
    Frame(#[from] FrameError),
    #[error("refusé par le relais : {0:?}")]
    Refused(ErrorCode),
    #[error("réponse inattendue du relais")]
    Unexpected,
    /// The proof of work asked by the relay is beyond what an app accepts to spend.
    #[error("le relais demande trop de calculs")]
    TooHard,
    #[error("la source de données a fourni {got} octets au lieu de {expected}")]
    ShortReader { expected: u64, got: u64 },
}

impl ClientError {
    /// The relay's error code, if the relay refused the request.
    pub fn code(&self) -> Option<ErrorCode> {
        match self {
            Self::Refused(c) => Some(*c),
            _ => None,
        }
    }
}

#[derive(Default)]
struct StopOnDrop(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

type Result<T> = std::result::Result<T, ClientError>;

/// Result of a successful pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    pub mailbox: MailboxId,
    /// Use `common::relay_token_to_auth_string` for iroh's `RelayConfig::auth_token`.
    pub relay_token: RelayAccessToken,
    pub limits: MailboxLimits,
}

/// Parameters of a deposit.
#[derive(Debug, Clone)]
pub struct Deposit {
    pub mailbox: MailboxId,
    pub token: Token,
    pub blob: BlobId,
    /// Full size of the blob.
    pub total_len: u64,
    /// 0, or where to resume (see [`MailboxClient::deposit_status`]).
    pub offset: u64,
    /// 0 = relay maximum.
    pub ttl_secs: u32,
}

/// Progress of a deposit, as known by the relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepositProgress {
    pub received: u64,
    pub total_len: u64,
    pub complete: bool,
}

/// A connection to a relay's mailbox service.
#[derive(Debug, Clone)]
pub struct MailboxClient {
    conn: Connection,
}

fn stream_err(e: impl std::fmt::Display) -> ClientError {
    ClientError::Stream(e.to_string())
}

impl MailboxClient {
    /// Connects `endpoint` to the mailbox service at `addr` (through its relay).
    ///
    /// The endpoint's relay map must contain `addr.relay_url` with the relay access token
    /// (or the pairing code, before pairing) as `auth_token`.
    pub async fn connect(endpoint: &Endpoint, addr: &MailboxAddr) -> Result<Self> {
        let conn = endpoint
            .connect(addr.endpoint_addr(), ALPN_MAILBOX)
            .await
            .map_err(|e| ClientError::Connect(e.to_string()))?;
        Ok(Self { conn })
    }

    /// Wraps an existing connection that negotiated [`ALPN_MAILBOX`].
    pub fn from_connection(conn: Connection) -> Self {
        Self { conn }
    }

    /// The underlying QUIC connection.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Closes the connection politely.
    pub fn close(&self) {
        self.conn.close(0u32.into(), b"bye");
    }

    async fn open(&self, req: RequestV1) -> Result<(SendStream, RecvStream)> {
        let (mut send, recv) = self.conn.open_bi().await.map_err(stream_err)?;
        write_frame(&mut send, &Request::V1(req), MAX_REQUEST_FRAME).await?;
        Ok((send, recv))
    }

    async fn read_response(recv: &mut RecvStream) -> Result<ResponseV1> {
        match read_frame::<_, Response>(recv, MAX_RESPONSE_FRAME).await? {
            Response::V1(ResponseV1::Error(code)) => Err(ClientError::Refused(code)),
            Response::V1(r) => Ok(r),
        }
    }

    async fn call(&self, req: RequestV1) -> Result<ResponseV1> {
        let (mut send, mut recv) = self.open(req).await?;
        send.finish().map_err(stream_err)?;
        Self::read_response(&mut recv).await
    }

    async fn call_ok(&self, req: RequestV1) -> Result<()> {
        match self.call(req).await? {
            ResponseV1::Ok => Ok(()),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Creates a mailbox owned by this endpoint. `code` comes from `declined-relay pair`
    /// (`None` only if the operator pre-authorised this endpoint).
    pub async fn pair(&self, code: Option<&str>) -> Result<Paired> {
        match self
            .call(RequestV1::Pair {
                code: code.map(str::to_owned),
            })
            .await?
        {
            ResponseV1::Paired {
                mailbox,
                relay_token,
                limits,
            } => Ok(Paired {
                mailbox,
                relay_token,
                limits,
            }),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Opens a mailbox on a relay open to everybody. Looks for the proof of work on a blocking thread, one or two
    /// seconds on an ordinary PC, more when the relay is in demand. Dropping the future stops the search.
    pub async fn open_public(&self) -> Result<Paired> {
        let ResponseV1::Challenge { challenge, issued, bits } = self.call(RequestV1::PublicChallenge).await? else {
            return Err(ClientError::Unexpected);
        };
        let stop = StopOnDrop::default();
        let flag = stop.0.clone();
        let proof = tokio::task::spawn_blocking(move || declined_crypto::work::solve(&challenge, bits, &flag))
            .await
            .map_err(stream_err)?
            .ok_or(ClientError::TooHard)?;
        let ask = RequestV1::PublicOpen { issued, bits, nonce: proof.nonce, seal: proof.seal };
        match self.call(ask).await? {
            ResponseV1::Paired { mailbox, relay_token, limits } => Ok(Paired { mailbox, relay_token, limits }),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: adds another owner device.
    pub async fn add_device(&self, mailbox: MailboxId, device: DeviceId) -> Result<()> {
        self.call_ok(RequestV1::AddDevice { mailbox, device }).await
    }

    /// Owner: removes an owner device.
    pub async fn remove_device(&self, mailbox: MailboxId, device: DeviceId) -> Result<()> {
        self.call_ok(RequestV1::RemoveDevice { mailbox, device })
            .await
    }

    /// Owner: registers (or updates) a capability token, identified by its hash
    /// (`common::token_hash`). The token itself goes to the contact, E2E-encrypted.
    pub async fn register_token(
        &self,
        mailbox: MailboxId,
        token_hash: TokenHash,
        policy: TokenPolicy,
    ) -> Result<()> {
        self.call_ok(RequestV1::RegisterToken {
            mailbox,
            token_hash,
            policy,
        })
        .await
    }

    /// Owner: revokes a token, optionally deleting what it deposited.
    pub async fn revoke_token(
        &self,
        mailbox: MailboxId,
        token_hash: TokenHash,
        purge_blobs: bool,
    ) -> Result<()> {
        self.call_ok(RequestV1::RevokeToken {
            mailbox,
            token_hash,
            purge_blobs,
        })
        .await
    }

    /// Owner: registered tokens and their usage.
    pub async fn list_tokens(&self, mailbox: MailboxId) -> Result<Vec<TokenInfo>> {
        match self.call(RequestV1::ListTokens { mailbox }).await? {
            ResponseV1::Tokens { tokens } => Ok(tokens),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: replaces the relay access token.
    pub async fn rotate_relay_token(&self, mailbox: MailboxId) -> Result<RelayAccessToken> {
        match self.call(RequestV1::RotateRelayToken { mailbox }).await? {
            ResponseV1::RelayToken { relay_token } => Ok(relay_token),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: usage and limits.
    pub async fn status(&self, mailbox: MailboxId) -> Result<MailboxStatus> {
        match self.call(RequestV1::Status { mailbox }).await? {
            ResponseV1::Status(s) => Ok(s),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: address the relay goes by, and its onion name if it has one besides.
    pub async fn addresses(&self, mailbox: MailboxId) -> Result<(String, Option<String>)> {
        match self.call(RequestV1::Addresses { mailbox }).await? {
            ResponseV1::Addresses { url, onion } => Ok((url, onion)),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: one page of complete blobs with `seq > after_seq`. Returns `(blobs, more)`.
    pub async fn list(
        &self,
        mailbox: MailboxId,
        after_seq: u64,
        limit: u32,
    ) -> Result<(Vec<BlobInfo>, bool)> {
        match self
            .call(RequestV1::List {
                mailbox,
                after_seq,
                limit,
            })
            .await?
        {
            ResponseV1::Listing { blobs, more } => Ok((blobs, more)),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: streams a blob from `offset`. Read the returned [`FetchStream`] to the end
    /// (it yields exactly `total_len - offset` bytes, or an error).
    pub async fn fetch(
        &self,
        mailbox: MailboxId,
        blob: BlobId,
        offset: u64,
    ) -> Result<FetchStream> {
        let (mut send, mut recv) = self
            .open(RequestV1::Fetch {
                mailbox,
                blob,
                offset,
            })
            .await?;
        send.finish().map_err(stream_err)?;
        match Self::read_response(&mut recv).await? {
            ResponseV1::FetchStart { total_len } if total_len >= offset => Ok(FetchStream {
                total_len,
                inner: recv.take(total_len - offset),
            }),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: fetches a whole blob into memory, refusing blobs larger than `max_len`.
    pub async fn fetch_to_vec(
        &self,
        mailbox: MailboxId,
        blob: BlobId,
        max_len: u64,
    ) -> Result<Vec<u8>> {
        let mut s = self.fetch(mailbox, blob, 0).await?;
        if s.total_len() > max_len {
            return Err(ClientError::Refused(ErrorCode::TooLarge));
        }
        let mut out = Vec::with_capacity(s.total_len() as usize);
        s.read_to_end(&mut out).await.map_err(stream_err)?;
        if out.len() as u64 != s.total_len() {
            return Err(ClientError::ShortReader {
                expected: s.total_len(),
                got: out.len() as u64,
            });
        }
        Ok(out)
    }

    /// Owner: deletes blobs (at most `MAX_ACK_IDS`). Returns how many were deleted.
    pub async fn ack(&self, mailbox: MailboxId, blobs: &[BlobId]) -> Result<u32> {
        match self
            .call(RequestV1::Ack {
                mailbox,
                blobs: blobs.to_vec(),
            })
            .await?
        {
            ResponseV1::Acked { deleted } => Ok(deleted),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: deletes the whole mailbox (panic button).
    pub async fn delete_mailbox(&self, mailbox: MailboxId) -> Result<()> {
        self.call_ok(RequestV1::DeleteMailbox { mailbox }).await
    }

    /// Host: a one-time code for a friend's mailbox. `Unauthorized` if this mailbox is a guest.
    pub async fn invite(&self, mailbox: MailboxId, guest: DeviceId) -> Result<String> {
        match self.call(RequestV1::Invite { mailbox, guest }).await? {
            ResponseV1::PairingCode { code } => Ok(code),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Owner: another relay access token, for a separate identity.
    pub async fn access_token(&self, mailbox: MailboxId) -> Result<RelayAccessToken> {
        match self.call(RequestV1::AccessToken { mailbox }).await? {
            ResponseV1::RelayToken { relay_token } => Ok(relay_token),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Host: deletes the mailbox lent to this device.
    pub async fn evict(&self, mailbox: MailboxId, device: DeviceId) -> Result<()> {
        self.call_ok(RequestV1::Evict { mailbox, device }).await
    }

    /// Depositor: what the relay already has for this blob.
    pub async fn deposit_status(
        &self,
        mailbox: MailboxId,
        token: Token,
        blob: BlobId,
    ) -> Result<DepositProgress> {
        match self
            .call(RequestV1::DepositStatus {
                mailbox,
                token,
                blob,
            })
            .await?
        {
            ResponseV1::DepositProgress {
                received,
                total_len,
                complete,
            } => Ok(DepositProgress {
                received,
                total_len,
                complete,
            }),
            _ => Err(ClientError::Unexpected),
        }
    }

    /// Depositor: streams `d.total_len - d.offset` bytes from `reader` (which must be
    /// positioned at `d.offset`). Memory use is bounded (64 KiB buffer).
    ///
    /// On `Refused(OffsetMismatch { received })`, reposition the reader and call again with
    /// `offset = received`. On a network error, call [`Self::deposit_status`] (possibly on a
    /// new connection) and resume.
    pub async fn deposit<R: AsyncRead + Unpin>(&self, d: &Deposit, mut reader: R) -> Result<u64> {
        if d.offset > d.total_len {
            return Err(ClientError::Refused(ErrorCode::BadRequest));
        }
        let (mut send, mut recv) = self
            .open(RequestV1::Deposit {
                mailbox: d.mailbox,
                token: d.token,
                blob: d.blob,
                total_len: d.total_len,
                offset: d.offset,
                ttl_secs: d.ttl_secs,
            })
            .await?;
        let expected = d.total_len - d.offset;
        let mut sent = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        let mut write_failed = false;
        while sent < expected {
            let want = (expected - sent).min(buf.len() as u64) as usize;
            let n = match reader.read(&mut buf[..want]).await {
                Ok(n) => n,
                Err(e) => {
                    // Abort: the relay keeps the whole chunks it already has (resumable).
                    let _ = send.reset(1u32.into());
                    return Err(stream_err(e));
                }
            };
            if n == 0 {
                let _ = send.reset(1u32.into());
                return Err(ClientError::ShortReader {
                    expected,
                    got: sent,
                });
            }
            if send.write_all(&buf[..n]).await.is_err() {
                // The relay stopped reading: it has sent (or will send) an error response.
                write_failed = true;
                break;
            }
            sent += n as u64;
        }
        if !write_failed {
            let _ = send.finish();
        }
        match Self::read_response(&mut recv).await {
            Ok(ResponseV1::Deposited { total_len }) => Ok(total_len),
            Ok(_) => Err(ClientError::Unexpected),
            Err(e) => Err(e),
        }
    }

    /// Depositor: deposits an in-memory blob, resuming automatically once if the relay
    /// already has part of it.
    pub async fn deposit_bytes(
        &self,
        mailbox: MailboxId,
        token: Token,
        blob: BlobId,
        data: &[u8],
        ttl_secs: u32,
    ) -> Result<()> {
        let mut d = Deposit {
            mailbox,
            token,
            blob,
            total_len: data.len() as u64,
            offset: 0,
            ttl_secs,
        };
        for _ in 0..2 {
            match self.deposit(&d, &data[d.offset as usize..]).await {
                Ok(_) => return Ok(()),
                Err(ClientError::Refused(ErrorCode::OffsetMismatch { received }))
                    if received <= d.total_len =>
                {
                    d.offset = received;
                }
                Err(e) => return Err(e),
            }
        }
        Err(ClientError::Unexpected)
    }
}

/// Body of a fetched blob. Implements [`AsyncRead`]; ends after `total_len - offset` bytes
/// (a premature end of stream is reported as `UnexpectedEof`).
#[derive(Debug)]
pub struct FetchStream {
    total_len: u64,
    inner: tokio::io::Take<RecvStream>,
}

impl FetchStream {
    /// Full size of the blob (not just the part being streamed).
    pub fn total_len(&self) -> u64 {
        self.total_len
    }
    /// Bytes still to be read.
    pub fn remaining(&self) -> u64 {
        self.inner.limit()
    }
}

impl AsyncRead for FetchStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let remaining = self.inner.limit();
        if remaining == 0 || buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        let before = buf.filled().len();
        match Pin::new(&mut self.inner).poll_read(cx, buf) {
            Poll::Ready(Ok(())) if buf.filled().len() == before => {
                Poll::Ready(Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "le relais a coupé le transfert",
                )))
            }
            other => other,
        }
    }
}

/// Builds a throw-away, relay-only iroh endpoint for deposits (fresh random key, no direct
/// UDP sockets, no n0 relays/DNS, no UPnP, minimal network probes).
///
/// `relays` must contain the target relay with its access token. `dns`: resolver to use for
/// the relay host name (`None` = iroh's default, which reads the system configuration).
pub async fn relay_only_endpoint(
    relays: iroh::RelayMap,
    dns: Option<iroh::dns::DnsResolver>,
) -> std::result::Result<Endpoint, iroh::endpoint::BindError> {
    let mut b = Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Custom(relays))
        .clear_ip_transports()
        .clear_address_lookup()
        .net_report_config(crate::common::net_report_config());
    if let Some(dns) = dns {
        b = b.dns_resolver(dns);
    }
    b.bind().await
}
