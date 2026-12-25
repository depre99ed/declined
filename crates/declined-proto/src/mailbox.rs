//! Mailbox (store-and-forward) protocol between apps and `declined-relay`.
//!
//! ALPN: [`crate::ALPN_MAILBOX`] (`declined/mailbox/1`).
//!
//! # What the relay stores
//! Opaque blobs that are **already end-to-end encrypted** by the app. The relay never sees
//! plaintext, never sees who the sender is (depositors authenticate with a capability token
//! only and should connect with a throw-away iroh key) and keeps only the metadata listed in
//! [`BlobInfo`].
//!
//! # Framing
//! One request per QUIC **bidirectional stream**, opened by the client:
//!
//! ```text
//! client -> relay : frame(Request) [raw blob bytes, only for Deposit] FIN
//! relay  -> client: frame(Response) [raw blob bytes, only for a successful Fetch] FIN
//! ```
//!
//! `frame(x)` = 4-byte big-endian length `n` followed by `n` bytes of `postcard(x)`.
//! A request frame larger than [`MAX_REQUEST_FRAME`] or a response frame larger than
//! [`MAX_RESPONSE_FRAME`] is a protocol violation: the peer closes the stream.
//!
//! * **Deposit**: the client sends the `Deposit` frame and immediately streams exactly
//!   `total_len - offset` raw bytes, then finishes the stream. If the relay refuses the
//!   deposit it answers with [`ResponseV1::Error`] and stops reading (the client's writes then
//!   fail with "stopped"): the client must then read the response to learn why.
//!   If the connection drops, the relay keeps what it received in whole 64 KiB chunks; ask
//!   [`RequestV1::DepositStatus`] and resume with `offset = received`.
//! * **Fetch**: on success the relay answers `FetchStart { total_len }` and then streams the
//!   bytes `offset..total_len` and finishes. Resume an interrupted fetch with a new `offset`.
//!
//! # Authentication
//! * **Owner** requests (everything except `Pair`, `Deposit`, `DepositStatus`) are authorised
//!   by the iroh `EndpointId` of the QUIC connection (proved by the QUIC/TLS handshake): it
//!   must be one of the mailbox's registered devices.
//! * **Depositors** present a 32-byte capability [`Token`]. The relay only stores
//!   [`TokenHash`] = `blake3::derive_key("declined/mailbox/1 token-hash", token)`
//!   (see `declined_relay::common::token_hash`).
//! * Unknown mailbox, unknown/revoked/expired token and "not an owner" all answer
//!   [`ErrorCode::Unauthorized`] so the relay is not an oracle for which ids exist.
//!
//! # Versioning
//! Every top-level message is an enum whose first variant is `V1`. A future incompatible
//! change adds `V2` (postcard encodes the variant index first) and/or a new ALPN.

use serde::{Deserialize, Serialize};

/// Max size of a request frame (postcard payload, without the 4-byte length prefix).
pub const MAX_REQUEST_FRAME: u32 = 16 * 1024;
/// Max size of a response frame (postcard payload, without the 4-byte length prefix).
pub const MAX_RESPONSE_FRAME: u32 = 128 * 1024;
/// Max number of blob ids in one [`RequestV1::Ack`].
pub const MAX_ACK_IDS: usize = 512;
/// Max `limit` honoured by [`RequestV1::List`].
pub const MAX_LIST_LIMIT: u32 = 500;
/// Max length of a pairing code string (with or without dashes).
pub const MAX_PAIRING_CODE_LEN: usize = 64;
/// Size of the relay's internal storage chunks; resumed deposits restart at a multiple of it
/// (or wherever [`ResponseV1::DepositProgress`] says).
pub const DEPOSIT_CHUNK: u64 = 64 * 1024;

/// Random 32-byte id of a mailbox, chosen by the relay at pairing time.
pub type MailboxId = [u8; 32];
/// 16-byte id of a blob, chosen at random by the **depositor** (unique per mailbox).
pub type BlobId = [u8; 16];
/// 32-byte random capability token, created by the mailbox owner and given to contacts
/// inside end-to-end encrypted messages. Never stored by the relay.
pub type Token = [u8; 32];
/// Hash of a [`Token`]; this is what the owner registers and what the relay stores.
pub type TokenHash = [u8; 32];
/// Raw bytes of an iroh `EndpointId` (Ed25519 public key) of an owner device.
pub type DeviceId = [u8; 32];
/// 32-byte random secret that lets iroh endpoints use the relay (sent as the iroh relay
/// `auth_token`, hex-encoded). Given to the owner at pairing; the owner shares it with its
/// contacts so their apps can reach it through this relay.
pub type RelayAccessToken = [u8; 32];

/// A request, sent by the client as the first frame of a bidirectional stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    V1(RequestV1),
}

/// Version 1 requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RequestV1 {
    /// Create a new mailbox owned by the connecting endpoint.
    ///
    /// `code`: one-time pairing code printed by `declined-relay pair` (dashes and case are
    /// ignored). `None` is only accepted if the relay operator listed this endpoint in the
    /// config's `[[owners]]`. Answer: [`ResponseV1::Paired`].
    Pair { code: Option<String> },

    /// Owner: authorise another device (iroh `EndpointId`) to act as owner. Answer: `Ok`.
    AddDevice {
        mailbox: MailboxId,
        device: DeviceId,
    },
    /// Owner: remove a device. The last device cannot be removed (delete the mailbox
    /// instead). Answer: `Ok`.
    RemoveDevice {
        mailbox: MailboxId,
        device: DeviceId,
    },

    /// Owner: register (or update the policy of) a capability token. Answer: `Ok`.
    RegisterToken {
        mailbox: MailboxId,
        token_hash: TokenHash,
        policy: TokenPolicy,
    },
    /// Owner: revoke a token. Further deposits with it are refused. With `purge_blobs`,
    /// blobs already deposited with it (complete or partial) are deleted too. Answer: `Ok`.
    RevokeToken {
        mailbox: MailboxId,
        token_hash: TokenHash,
        purge_blobs: bool,
    },
    /// Owner: list registered tokens and their usage. Answer: [`ResponseV1::Tokens`].
    ListTokens { mailbox: MailboxId },
    /// Owner: replace this mailbox's relay access token (the old one stops working for
    /// *new* relay connections). Answer: [`ResponseV1::RelayToken`].
    RotateRelayToken { mailbox: MailboxId },
    /// Owner: usage and limits. Answer: [`ResponseV1::Status`].
    Status { mailbox: MailboxId },

    /// Owner: list **complete** blobs with `seq > after_seq`, oldest first, at most
    /// `min(limit, MAX_LIST_LIMIT)`. Start with `after_seq = 0`. Answer: [`ResponseV1::Listing`].
    List {
        mailbox: MailboxId,
        after_seq: u64,
        limit: u32,
    },
    /// Owner: read a complete blob starting at `offset`.
    /// Answer: [`ResponseV1::FetchStart`] followed by the raw bytes `offset..total_len`.
    Fetch {
        mailbox: MailboxId,
        blob: BlobId,
        offset: u64,
    },
    /// Owner: delete blobs (after they were fetched and stored locally). Unknown ids are
    /// ignored. At most [`MAX_ACK_IDS`]. Answer: [`ResponseV1::Acked`].
    Ack {
        mailbox: MailboxId,
        blobs: Vec<BlobId>,
    },
    /// Owner: delete the mailbox, all its blobs, tokens and its relay access token
    /// (used by the panic button). Answer: `Ok`.
    DeleteMailbox { mailbox: MailboxId },

    /// Depositor: store a blob (see module docs for the byte stream that follows).
    ///
    /// * `total_len`: full size of the blob in bytes (>= 1).
    /// * `offset`: 0 for a new blob, or the `received` value from `DepositProgress` /
    ///   `OffsetMismatch` to resume.
    /// * `ttl_secs`: requested lifetime; 0 or anything above the relay maximum means the
    ///   relay maximum (14 days by default).
    ///
    /// Answer: [`ResponseV1::Deposited`].
    Deposit {
        mailbox: MailboxId,
        token: Token,
        blob: BlobId,
        total_len: u64,
        offset: u64,
        ttl_secs: u32,
    },
    /// Depositor: how many bytes of this (possibly partial) blob the relay already has.
    /// Answer: [`ResponseV1::DepositProgress`] (or `NotFound` if nothing was received).
    DepositStatus {
        mailbox: MailboxId,
        token: Token,
        blob: BlobId,
    },

    /// Host (owner of a mailbox paired with a code printed on the relay itself): create a
    /// one-time code that lets one friend, named by its device, open a mailbox here. That mailbox
    /// is a guest: it cannot invite anybody, and replaces any mailbox lent to the same device.
    /// Answer: [`ResponseV1::PairingCode`].
    Invite { mailbox: MailboxId, guest: DeviceId },
    /// Host: delete the mailbox lent to `device`, whatever its owner devices are now. Unknown
    /// devices are ignored. Answer: `Ok`.
    Evict {
        mailbox: MailboxId,
        device: DeviceId,
    },
    /// Owner: one more relay access token for this mailbox, unlinkable to the first by those who
    /// only see tokens. Answer: [`ResponseV1::RelayToken`].
    AccessToken { mailbox: MailboxId },
    /// Owner: the addresses this relay goes by today. Asked to the relay itself, so that nobody else can send its
    /// users elsewhere. Answer: [`ResponseV1::Addresses`].
    Addresses { mailbox: MailboxId },

    /// Anyone, on a relay opened to the public: what to work on before [`RequestV1::PublicOpen`]. Older relays
    /// answer `BadRequest`; a relay that is not (or no longer) public answers `Unavailable`.
    /// Answer: [`ResponseV1::Challenge`].
    PublicChallenge,
    /// Anyone: open a small public mailbox, against the proof of work asked by the challenge with the same `issued`
    /// and `bits`. One per device: it replaces the previous one. It can neither lend nor invite.
    /// Answer: [`ResponseV1::Paired`].
    PublicOpen { issued: u64, bits: u8, nonce: u64, seal: u64 },
}

/// Policy of a capability token, set by the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenPolicy {
    /// Max bytes this token may have stored at the same time (complete + in progress).
    /// Capped by the relay's per-mailbox quota.
    pub quota_bytes: u64,
    /// Unix time (seconds) after which the token is refused and forgotten. `None` = no
    /// expiry (until revoked).
    pub expires_at: Option<u64>,
}

/// A response, sent by the relay as the first frame of the stream's receive side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Response {
    V1(ResponseV1),
}

/// Version 1 responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResponseV1 {
    /// Generic success.
    Ok,
    /// The request failed; nothing was changed (except for an interrupted deposit, which
    /// keeps its committed chunks).
    Error(ErrorCode),
    /// A new mailbox was created; the connecting endpoint is its first owner device.
    Paired {
        mailbox: MailboxId,
        /// Secret to put in the iroh `RelayConfig::auth_token` (hex) for this relay, and to
        /// share with contacts (inside E2E-encrypted invites) so their apps can use it too.
        relay_token: RelayAccessToken,
        limits: MailboxLimits,
    },
    /// New relay access token after [`RequestV1::RotateRelayToken`].
    RelayToken { relay_token: RelayAccessToken },
    /// Registered tokens.
    Tokens { tokens: Vec<TokenInfo> },
    /// Mailbox usage.
    Status(MailboxStatus),
    /// One page of complete blobs. `more` = there are blobs after the last one returned.
    Listing { blobs: Vec<BlobInfo>, more: bool },
    /// Fetch accepted: `total_len - offset` raw bytes follow on the stream.
    FetchStart { total_len: u64 },
    /// Number of blobs actually deleted by an `Ack`.
    Acked { deleted: u32 },
    /// Deposit finished: the blob is complete and visible to the owner.
    Deposited { total_len: u64 },
    /// Answer to `DepositStatus`.
    DepositProgress {
        received: u64,
        total_len: u64,
        complete: bool,
    },
    /// Answer to `Invite`.
    PairingCode { code: String },
    /// Answer to `Addresses`: ordinary (or onion-only) address, and onion name if there is one besides.
    Addresses { url: String, onion: Option<String> },
    /// Answer to `PublicChallenge` (see `declined_crypto::work`). Good for ten minutes, for this device only.
    Challenge { challenge: [u8; 32], issued: u64, bits: u8 },
}

/// Why a request failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    /// Malformed or out-of-range request.
    BadRequest,
    /// Unknown mailbox, unknown/revoked/expired token, not an owner device, or bad pairing
    /// code. Deliberately indistinguishable.
    Unauthorized,
    /// The blob does not exist (or is not complete yet, for `Fetch`).
    NotFound,
    /// The blob id is already used by another token, or with another `total_len`.
    Conflict,
    /// Token, mailbox or relay disk quota (or a count limit) would be exceeded.
    QuotaExceeded,
    /// `total_len` is above the relay's max blob size.
    TooLarge,
    /// Resume at `received` instead.
    OffsetMismatch { received: u64 },
    /// Slow down and retry after this many seconds.
    RateLimited { retry_after_secs: u32 },
    /// Temporarily unavailable (shutting down, disk error...). Retry later.
    Unavailable,
    /// The request version is not supported by this relay.
    UnsupportedVersion,
    /// Unexpected relay-side failure.
    Internal,
}

/// Limits of a mailbox, given at pairing time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailboxLimits {
    /// Max lifetime of a blob, in seconds.
    pub max_ttl_secs: u32,
    /// Max size of one blob, in bytes.
    pub max_blob_len: u64,
    /// Max bytes stored for the whole mailbox.
    pub mailbox_quota_bytes: u64,
    /// Max number of registered tokens.
    pub max_tokens: u32,
    /// Max number of stored blobs (complete + in progress).
    pub max_blobs: u32,
}

/// Usage of a mailbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailboxStatus {
    pub limits: MailboxLimits,
    /// Bytes stored or reserved by in-progress deposits.
    pub used_bytes: u64,
    /// Complete blobs waiting to be fetched.
    pub complete_blobs: u32,
    /// Deposits in progress (partial).
    pub partial_blobs: u32,
    /// Registered owner devices.
    pub devices: Vec<DeviceId>,
}

/// A registered token and its usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenInfo {
    pub token_hash: TokenHash,
    pub policy: TokenPolicy,
    /// Bytes currently stored (or reserved) by this token.
    pub used_bytes: u64,
    /// Blobs currently stored (complete or partial) by this token.
    pub blobs: u32,
}

/// Everything the relay knows about a stored blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobInfo {
    pub blob: BlobId,
    /// Monotonic per-mailbox sequence number (order of deposit start). Use it as the
    /// `after_seq` cursor of [`RequestV1::List`].
    pub seq: u64,
    pub total_len: u64,
    /// Unix time (seconds) the deposit started, rounded down to the minute.
    pub deposited_at: u64,
    /// Unix time (seconds) after which the relay deletes the blob.
    pub expires_at: u64,
    /// Token used to deposit it (lets the owner tell contacts apart and revoke abusers).
    pub token_hash: TokenHash,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let r = Request::V1(RequestV1::Deposit {
            mailbox: [1; 32],
            token: [2; 32],
            blob: [3; 16],
            total_len: 10,
            offset: 0,
            ttl_secs: 0,
        });
        let b = crate::encode(&r).unwrap();
        assert_eq!(crate::decode::<Request>(&b).unwrap(), r);
        let e = Response::V1(ResponseV1::Error(ErrorCode::OffsetMismatch {
            received: 65536,
        }));
        let b = crate::encode(&e).unwrap();
        assert_eq!(crate::decode::<Response>(&b).unwrap(), e);
    }

    #[test]
    fn max_list_fits_frame() {
        let info = BlobInfo {
            blob: [0xff; 16],
            seq: u64::MAX,
            total_len: u64::MAX,
            deposited_at: u64::MAX,
            expires_at: u64::MAX,
            token_hash: [0xff; 32],
        };
        let r = Response::V1(ResponseV1::Listing {
            blobs: vec![info; MAX_LIST_LIMIT as usize],
            more: true,
        });
        assert!(crate::encode(&r).unwrap().len() <= MAX_RESPONSE_FRAME as usize);
        let a = Request::V1(RequestV1::Ack {
            mailbox: [0xff; 32],
            blobs: vec![[0xff; 16]; MAX_ACK_IDS],
        });
        assert!(crate::encode(&a).unwrap().len() <= MAX_REQUEST_FRAME as usize);
    }
}
