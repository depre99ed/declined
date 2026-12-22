//! The mailbox service: state, quotas, request handling over iroh connections.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use declined_proto::ALPN_MAILBOX;
use declined_proto::mailbox::{
    BlobId, BlobInfo, DeviceId, ErrorCode, MAX_ACK_IDS, MAX_LIST_LIMIT, MAX_REQUEST_FRAME,
    MAX_RESPONSE_FRAME, MailboxId, MailboxLimits, MailboxStatus, Request, RequestV1, Response,
    ResponseV1, Token, TokenHash, TokenInfo, TokenPolicy,
};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use super::config::{Config, RelayAccess, parse_node_id};
use super::store::{
    self, AtRest, BlobMeta, CHUNK, ChunkReader, ChunkWriter, blob_paths, new_file_stem, stored_len,
};
use super::util::{Clock, RateLimiter};
use crate::common::{
    pairing_code_hash, random_bytes, read_frame, relay_token_from_auth_string, relay_token_hash,
    token_hash, write_frame,
};

/// A pending pairing code on disk: expiry, then the device it was made for (zeros: printed on the relay).
const PAIRING_LEN: usize = 40;
const MAX_EXTRA_TOKENS: usize = 32;
/// An announced deposit that never sent a byte only holds its place this long.
const SILENT_DEPOSIT_SECS: u64 = 600;
const MAX_PENDING_PAIRINGS: usize = 256;
const GUEST_CODE_MINUTES: u32 = 60;
/// Max owner devices per mailbox.
const MAX_DEVICES: usize = 16;
/// Time allowed to send the request frame.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

type Res<T> = Result<T, ErrorCode>;

// ---------------------------------------------------------------- persisted state

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedState {
    version: u8,
    mailboxes: Vec<PersistedMailbox>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedMailbox {
    id: MailboxId,
    devices: Vec<DeviceId>,
    tokens: Vec<(TokenHash, TokenPolicy)>,
    relay_token_hash: [u8; 32],
    created_at: u64,
    /// Lent by the host to this device. `None`: paired with a code printed on the relay itself, may invite.
    guest: Option<DeviceId>,
    /// Extra relay access tokens (hashes), oldest first.
    extra_tokens: Vec<[u8; 32]>,
}

fn guest_quota(l: &MailboxLimits) -> u64 {
    l.mailbox_quota_bytes / 5
}

/// Read-only summary of a data directory (for `declined-relay status`).
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub mailboxes: usize,
    pub devices: usize,
    pub tokens: usize,
    pub blob_files: usize,
    pub partial_files: usize,
    pub blob_bytes: u64,
    pub pending_pairings: usize,
}

/// Reads a summary without modifying anything (safe while the server runs).
pub fn summary(data_dir: &std::path::Path) -> Result<Summary, ServiceError> {
    let mut s = Summary::default();
    let key = AtRest::from_key(
        std::fs::read(data_dir.join("keys").join("atrest.key"))?
            .try_into()
            .map_err(|_| ServiceError::State)?,
    );
    match std::fs::read(data_dir.join("state.bin")) {
        Ok(b) => {
            let plain = key.open_state(&b).map_err(|_| ServiceError::State)?;
            let st: PersistedState =
                postcard::from_bytes(&plain).map_err(|_| ServiceError::State)?;
            s.mailboxes = st.mailboxes.len();
            s.devices = st.mailboxes.iter().map(|m| m.devices.len()).sum();
            s.tokens = st.mailboxes.iter().map(|m| m.tokens.len()).sum();
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    if let Ok(rd) = std::fs::read_dir(data_dir.join("blobs")) {
        for e in rd.flatten() {
            let p = e.path();
            match p.extension().and_then(|x| x.to_str()) {
                Some("blob") => s.blob_files += 1,
                Some("part") => s.partial_files += 1,
                _ => continue,
            }
            s.blob_bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    if let Ok(rd) = std::fs::read_dir(data_dir.join("pairing")) {
        s.pending_pairings = rd.count();
    }
    Ok(s)
}

// ---------------------------------------------------------------- in-memory index

#[derive(Debug, Default)]
struct TokenUsage {
    policy: Option<TokenPolicy>,
    used_bytes: u64,
    blobs: u32,
}

#[derive(Debug)]
struct BlobEntry {
    stem: String,
    meta: BlobMeta,
    received: u64,
    complete: bool,
    /// Serialises writers of this blob.
    lock: Arc<tokio::sync::Mutex<()>>,
    /// Bumped to cancel the current writer (resume, purge, ack).
    generation: Arc<AtomicU64>,
}

#[derive(Debug)]
struct Mailbox {
    devices: Vec<DeviceId>,
    /// Usage by token hash; `policy == None` = token no longer registered (blobs remain).
    tokens: HashMap<TokenHash, TokenUsage>,
    relay_token_hash: [u8; 32],
    created_at: u64,
    guest: Option<DeviceId>,
    extra_tokens: Vec<[u8; 32]>,
    blobs: HashMap<BlobId, BlobEntry>,
    used_bytes: u64,
}

impl Mailbox {
    fn is_owner(&self, dev: &DeviceId) -> bool {
        self.devices.iter().any(|d| d == dev)
    }
    fn registered_tokens(&self) -> usize {
        self.tokens.values().filter(|t| t.policy.is_some()).count()
    }
}

#[derive(Debug, Default)]
struct Index {
    mailboxes: HashMap<MailboxId, Mailbox>,
    token_owner: HashMap<TokenHash, MailboxId>,
    relay_tokens: HashMap<[u8; 32], MailboxId>,
    /// Bytes on disk (all blob files), for the global quota.
    disk_bytes: u64,
    /// Last `seq` handed out (completion order).
    last_seq: u64,
}

impl Index {
    fn owned(&mut self, id: &MailboxId, dev: &DeviceId) -> Res<&mut Mailbox> {
        match self.mailboxes.get_mut(id) {
            Some(m) if m.is_owner(dev) => Ok(m),
            _ => Err(ErrorCode::Unauthorized),
        }
    }

    /// Removes a blob from the index; returns its file stem (files to delete).
    /// Forgets a mailbox and everything in it. Returns the files to delete.
    fn remove_mailbox(&mut self, id: &MailboxId) -> Vec<String> {
        let ids: Vec<BlobId> = match self.mailboxes.get(id) {
            Some(m) => m.blobs.keys().copied().collect(),
            None => return Vec::new(),
        };
        let stems = ids
            .iter()
            .filter_map(|b| self.remove_blob(id, b))
            .collect();
        if let Some(m) = self.mailboxes.remove(id) {
            self.relay_tokens.remove(&m.relay_token_hash);
            for h in &m.extra_tokens {
                self.relay_tokens.remove(h);
            }
        }
        self.token_owner.retain(|_, mb| mb != id);
        stems
    }

    fn remove_blob(&mut self, mb: &MailboxId, blob: &BlobId) -> Option<String> {
        let m = self.mailboxes.get_mut(mb)?;
        let e = m.blobs.remove(blob)?;
        e.generation.fetch_add(1, Ordering::SeqCst);
        m.used_bytes = m.used_bytes.saturating_sub(e.meta.total_len);
        if let Some(t) = m.tokens.get_mut(&e.meta.token_hash) {
            t.used_bytes = t.used_bytes.saturating_sub(e.meta.total_len);
            t.blobs = t.blobs.saturating_sub(1);
            if t.policy.is_none() && t.blobs == 0 {
                m.tokens.remove(&e.meta.token_hash);
            }
        }
        self.disk_bytes = self.disk_bytes.saturating_sub(stored_len(e.meta.total_len));
        Some(e.stem)
    }

    fn next_seq(&mut self, now: u64) -> u64 {
        self.last_seq = (self.last_seq + 1).max(now.saturating_mul(1_000_000));
        self.last_seq
    }
}

// ---------------------------------------------------------------- service

/// Counts live connections; decrements on drop.
struct ConnGuard {
    svc: Arc<Inner>,
    node: [u8; 32],
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.svc.conn_total.fetch_sub(1, Ordering::SeqCst);
        let mut m = self.svc.conn_per_node.lock().expect("poisoned");
        if let Some(c) = m.get_mut(&self.node) {
            *c -= 1;
            if *c == 0 {
                m.remove(&self.node);
            }
        }
    }
}

#[derive(Debug)]
struct Inner {
    cfg: Config,
    key: AtRest,
    clock: Arc<dyn Clock>,
    blobs_dir: PathBuf,
    pairing_dir: PathBuf,
    state_path: PathBuf,
    index: Mutex<Index>,
    persist_lock: tokio::sync::Mutex<()>,
    node_limiter: RateLimiter<[u8; 32]>,
    token_limiter: RateLimiter<TokenHash>,
    pair_limiter: RateLimiter<()>,
    conn_total: AtomicU32,
    conn_per_node: Mutex<HashMap<[u8; 32], u32>>,
    preauthorized: HashSet<[u8; 32]>,
    shutting_down: AtomicBool,
}

/// The mailbox service. Cheap to clone.
#[derive(Debug, Clone)]
pub struct MailboxService {
    inner: Arc<Inner>,
}

/// Errors at startup.
#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("stockage: {0}")]
    Io(#[from] std::io::Error),
    #[error("état illisible (mauvaise clé ou fichier corrompu)")]
    State,
}

impl MailboxService {
    /// Opens (or creates) the data directory and rebuilds the index from disk.
    pub async fn open(cfg: Config, clock: Arc<dyn Clock>) -> Result<Self, ServiceError> {
        let data = cfg.data_dir.clone();
        store::create_private_dir(&data)?;
        let key = AtRest::load_or_create(&data)?;
        let blobs_dir = data.join("blobs");
        let pairing_dir = data.join("pairing");
        store::create_private_dir(&blobs_dir)?;
        store::create_private_dir(&pairing_dir)?;
        let state_path = data.join("state.bin");
        let l = &cfg.limits;
        let preauthorized = cfg
            .owners
            .iter()
            .filter_map(|o| parse_node_id(&o.node_id))
            .map(|k| *k.as_bytes())
            .collect();
        let inner = Inner {
            node_limiter: RateLimiter::per_minute(
                l.requests_per_minute_per_node,
                l.requests_per_minute_per_node.min(120),
            ),
            token_limiter: RateLimiter::per_minute(
                l.requests_per_minute_per_token,
                l.requests_per_minute_per_token.min(60),
            ),
            pair_limiter: RateLimiter::per_minute(
                l.pairing_attempts_per_minute,
                l.pairing_attempts_per_minute.min(5),
            ),
            cfg,
            key,
            clock,
            blobs_dir,
            pairing_dir,
            state_path,
            index: Mutex::new(Index::default()),
            persist_lock: tokio::sync::Mutex::new(()),
            conn_total: AtomicU32::new(0),
            conn_per_node: Mutex::new(HashMap::new()),
            preauthorized,
            shutting_down: AtomicBool::new(false),
        };
        let svc = Self {
            inner: Arc::new(inner),
        };
        svc.load().await?;
        Ok(svc)
    }

    /// The data directory.
    pub fn data_dir(&self) -> &std::path::Path {
        &self.inner.cfg.data_dir
    }

    pub fn mailbox_count(&self) -> usize {
        self.lock().mailboxes.len()
    }

    fn cfg(&self) -> &Config {
        &self.inner.cfg
    }

    fn now(&self) -> u64 {
        self.inner.clock.now()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Index> {
        self.inner.index.lock().expect("index poisoned")
    }

    /// Limits announced to owners.
    pub fn limits(&self) -> MailboxLimits {
        let l = &self.cfg().limits;
        MailboxLimits {
            max_ttl_secs: l.max_ttl_days * 86_400,
            max_blob_len: l.max_blob_mib * 1024 * 1024,
            mailbox_quota_bytes: l.mailbox_quota_mib * 1024 * 1024,
            max_tokens: l.max_tokens_per_mailbox,
            max_blobs: l.max_blobs_per_mailbox,
        }
    }

    async fn load(&self) -> Result<(), ServiceError> {
        let mut idx = Index::default();
        match tokio::fs::read(&self.inner.state_path).await {
            Ok(bytes) => {
                let plain = self
                    .inner
                    .key
                    .open_state(&bytes)
                    .map_err(|_| ServiceError::State)?;
                let st: PersistedState =
                    postcard::from_bytes(&plain).map_err(|_| ServiceError::State)?;
                for pm in st.mailboxes {
                    let mut tokens = HashMap::new();
                    for (h, p) in pm.tokens {
                        idx.token_owner.insert(h, pm.id);
                        tokens.insert(
                            h,
                            TokenUsage {
                                policy: Some(p),
                                ..Default::default()
                            },
                        );
                    }
                    idx.relay_tokens.insert(pm.relay_token_hash, pm.id);
                    for h in &pm.extra_tokens {
                        idx.relay_tokens.insert(*h, pm.id);
                    }
                    idx.mailboxes.insert(
                        pm.id,
                        Mailbox {
                            devices: pm.devices,
                            tokens,
                            relay_token_hash: pm.relay_token_hash,
                            created_at: pm.created_at,
                            guest: pm.guest,
                            extra_tokens: pm.extra_tokens,
                            blobs: HashMap::new(),
                            used_bytes: 0,
                        },
                    );
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }

        // Rebuild the blob index from the files themselves.
        let now = self.now();
        let mut doomed = Vec::new();
        let mut rd = tokio::fs::read_dir(&self.inner.blobs_dir).await?;
        while let Some(ent) = rd.next_entry().await? {
            let path = ent.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext != "part" && ext != "blob" {
                doomed.push(path);
                continue;
            }
            let s = match store::scan_blob_file(&path, &self.inner.key).await {
                Ok(s) => s,
                Err(_) => {
                    warn!("fichier de dépôt illisible ignoré et supprimé");
                    doomed.push(path);
                    continue;
                }
            };
            let partial_ttl = u64::from(self.cfg().limits.partial_upload_ttl_hours) * 3600;
            let stale =
                s.meta.expires_at <= now || (!s.complete && s.meta.created_at + partial_ttl <= now);
            let Some(m) = idx.mailboxes.get_mut(&s.meta.mailbox) else {
                doomed.push(path);
                continue;
            };
            if stale || m.blobs.contains_key(&s.meta.blob) {
                doomed.push(path);
                continue;
            }
            m.used_bytes += s.meta.total_len;
            let t = m.tokens.entry(s.meta.token_hash).or_default();
            t.used_bytes += s.meta.total_len;
            t.blobs += 1;
            idx.disk_bytes += store::stored_len(s.meta.total_len);
            if s.complete {
                idx.last_seq = idx.last_seq.max(s.meta.seq);
            }
            m.blobs.insert(
                s.meta.blob,
                BlobEntry {
                    stem: s.stem,
                    meta: s.meta,
                    received: s.received,
                    complete: s.complete,
                    lock: Arc::new(tokio::sync::Mutex::new(())),
                    generation: Arc::new(AtomicU64::new(0)),
                },
            );
        }
        for p in doomed {
            let _ = tokio::fs::remove_file(p).await;
        }
        let (n, b) = (
            idx.mailboxes.len(),
            idx.mailboxes.values().map(|m| m.blobs.len()).sum::<usize>(),
        );
        *self.lock() = idx;
        info!("{n} boîte(s) aux lettres, {b} dépôt(s) en attente");
        Ok(())
    }

    async fn persist(&self) -> Res<()> {
        let _g = self.inner.persist_lock.lock().await;
        let plain = {
            let idx = self.lock();
            let st = PersistedState {
                version: 1,
                mailboxes: idx
                    .mailboxes
                    .iter()
                    .map(|(id, m)| PersistedMailbox {
                        id: *id,
                        devices: m.devices.clone(),
                        tokens: m
                            .tokens
                            .iter()
                            .filter_map(|(h, t)| t.policy.map(|p| (*h, p)))
                            .collect(),
                        relay_token_hash: m.relay_token_hash,
                        created_at: m.created_at,
                        guest: m.guest,
                        extra_tokens: m.extra_tokens.clone(),
                    })
                    .collect(),
            };
            postcard::to_allocvec(&st).map_err(|_| ErrorCode::Internal)?
        };
        let sealed = self.inner.key.seal_state(&plain);
        store::write_atomic(&self.inner.state_path, &sealed)
            .await
            .map_err(|e| {
                warn!("écriture de l'état impossible: {e}");
                ErrorCode::Unavailable
            })
    }

    async fn delete_files(&self, stems: Vec<String>) {
        for stem in stems {
            let (part, blob) = blob_paths(&self.inner.blobs_dir, &stem);
            let _ = tokio::fs::remove_file(part).await;
            let _ = tokio::fs::remove_file(blob).await;
        }
    }

    // ------------------------------------------------------------ relay access

    /// Decides whether an iroh endpoint may use the relay, from its `auth_token`.
    pub fn relay_access_allowed(&self, auth_token: Option<&str>) -> bool {
        if self.cfg().relay_access == RelayAccess::Open {
            return true;
        }
        let Some(tok) = auth_token else { return false };
        if let Some(t) = relay_token_from_auth_string(tok) {
            return self.lock().relay_tokens.contains_key(&relay_token_hash(&t));
        }
        // A pending pairing code also works, so a new owner can connect to pair.
        self.pairing_code_valid(tok)
    }

    fn pairing_path(&self, code: &str) -> Option<PathBuf> {
        pairing_code_hash(code).map(|h| self.inner.pairing_dir.join(hex::encode(h)))
    }

    fn pairing_code_valid(&self, code: &str) -> bool {
        let Some(path) = self.pairing_path(code) else {
            return false;
        };
        match std::fs::read(path) {
            Ok(b) if b.len() == PAIRING_LEN => {
                u64::from_le_bytes(b[..8].try_into().expect("8")) > self.now()
            }
            _ => false,
        }
    }

    /// Creates a one-time pairing code valid `minutes` (used by `declined-relay pair`).
    pub fn create_pairing_code(
        data_dir: &std::path::Path,
        now: u64,
        minutes: u32,
    ) -> std::io::Result<String> {
        Self::write_pairing_code(data_dir, now, minutes, [0; 32])
    }

    fn write_pairing_code(
        data_dir: &std::path::Path,
        now: u64,
        minutes: u32,
        guest: DeviceId,
    ) -> std::io::Result<String> {
        let code = crate::common::new_pairing_code();
        let h = pairing_code_hash(&code).expect("generated code is valid");
        let path = data_dir.join("pairing").join(hex::encode(h));
        let exp = now + u64::from(minutes) * 60;
        let mut b = exp.to_le_bytes().to_vec();
        b.extend_from_slice(&guest);
        store::write_secret_file(&path, &b)?;
        Ok(code)
    }

    // ------------------------------------------------------------ purge

    /// Deletes expired blobs, stale partial deposits, expired tokens and pairing codes.
    /// Returns the number of blobs deleted. Runs every minute in the server.
    pub async fn purge_expired(&self) -> usize {
        let now = self.now();
        let partial_ttl = u64::from(self.cfg().limits.partial_upload_ttl_hours) * 3600;
        let (stems, tokens_changed) = {
            let mut idx = self.lock();
            let mut victims = Vec::new();
            let mut tokens_changed = false;
            let mut expired_tokens = Vec::new();
            for (mid, m) in idx.mailboxes.iter_mut() {
                for (bid, e) in &m.blobs {
                    if e.meta.expires_at <= now
                        || (!e.complete && e.meta.created_at + partial_ttl <= now)
                        || (!e.complete
                            && e.received == 0
                            && e.meta.created_at + SILENT_DEPOSIT_SECS <= now)
                    {
                        victims.push((*mid, *bid));
                    }
                }
                for (h, t) in m.tokens.iter_mut() {
                    if let Some(p) = t.policy
                        && p.expires_at.is_some_and(|e| e <= now)
                    {
                        t.policy = None;
                        tokens_changed = true;
                        expired_tokens.push(*h);
                    }
                }
                m.tokens.retain(|_, t| t.policy.is_some() || t.blobs > 0);
            }
            for h in expired_tokens {
                idx.token_owner.remove(&h);
            }
            let stems: Vec<String> = victims
                .iter()
                .filter_map(|(m, b)| idx.remove_blob(m, b))
                .collect();
            (stems, tokens_changed)
        };
        let n = stems.len();
        self.delete_files(stems).await;
        if tokens_changed {
            let _ = self.persist().await;
        }
        // Expired pairing codes.
        if let Ok(mut rd) = tokio::fs::read_dir(&self.inner.pairing_dir).await {
            while let Ok(Some(ent)) = rd.next_entry().await {
                let expired = match tokio::fs::read(ent.path()).await {
                    Ok(b) if b.len() == PAIRING_LEN => {
                        u64::from_le_bytes(b[..8].try_into().expect("8")) <= now
                    }
                    _ => true,
                };
                if expired {
                    let _ = tokio::fs::remove_file(ent.path()).await;
                }
            }
        }
        if n > 0 {
            debug!("{n} dépôt(s) expiré(s) supprimé(s)");
        }
        n
    }

    /// Stops accepting new work.
    pub fn begin_shutdown(&self) {
        self.inner.shutting_down.store(true, Ordering::SeqCst);
    }

    // ------------------------------------------------------------ connections

    /// Accept loop of the mailbox endpoint. Returns when the endpoint is closed.
    pub async fn serve(&self, endpoint: iroh::Endpoint) {
        let max_total = self.cfg().limits.max_mailbox_connections;
        while let Some(incoming) = endpoint.accept().await {
            if self.inner.shutting_down.load(Ordering::SeqCst)
                || self.inner.conn_total.load(Ordering::SeqCst) >= max_total
            {
                incoming.refuse();
                continue;
            }
            let svc = self.clone();
            tokio::spawn(async move {
                let conn = match tokio::time::timeout(Duration::from_secs(20), incoming).await {
                    Ok(Ok(c)) => c,
                    _ => return,
                };
                if conn.alpn() != ALPN_MAILBOX {
                    conn.close(1u32.into(), b"alpn");
                    return;
                }
                svc.handle_connection(conn).await;
            });
        }
    }

    fn admit(&self, node: [u8; 32]) -> Option<ConnGuard> {
        let l = &self.cfg().limits;
        let mut per = self.inner.conn_per_node.lock().expect("poisoned");
        let c = per.entry(node).or_insert(0);
        if *c >= l.max_mailbox_connections_per_node
            || self.inner.conn_total.load(Ordering::SeqCst) >= l.max_mailbox_connections
        {
            if *c == 0 {
                per.remove(&node);
            }
            return None;
        }
        *c += 1;
        self.inner.conn_total.fetch_add(1, Ordering::SeqCst);
        Some(ConnGuard {
            svc: self.inner.clone(),
            node,
        })
    }

    /// Serves one connection (any number of request streams).
    pub async fn handle_connection(&self, conn: Connection) {
        let remote = *conn.remote_id().as_bytes();
        let Some(_guard) = self.admit(remote) else {
            conn.close(2u32.into(), b"busy");
            return;
        };
        let streams = Arc::new(tokio::sync::Semaphore::new(
            self.cfg().limits.max_streams_per_connection as usize,
        ));
        loop {
            let (send, recv) = match conn.accept_bi().await {
                Ok(s) => s,
                Err(_) => break,
            };
            let Ok(permit) = streams.clone().try_acquire_owned() else {
                // Should not happen thanks to QUIC stream limits; refuse anyway.
                let (mut send, mut recv) = (send, recv);
                let _ = recv.stop(3u32.into());
                let _ = send.reset(3u32.into());
                continue;
            };
            let svc = self.clone();
            tokio::spawn(async move {
                svc.handle_stream(remote, send, recv).await;
                drop(permit);
            });
        }
    }

    async fn handle_stream(&self, remote: DeviceId, mut send: SendStream, mut recv: RecvStream) {
        let req = match tokio::time::timeout(
            REQUEST_TIMEOUT,
            read_frame::<_, Request>(&mut recv, MAX_REQUEST_FRAME),
        )
        .await
        {
            Ok(Ok(Request::V1(r))) => r,
            Ok(Err(crate::common::FrameError::Decode(_))) => {
                let _ = recv.stop(4u32.into());
                respond(&mut send, ResponseV1::Error(ErrorCode::BadRequest)).await;
                return;
            }
            _ => {
                let _ = recv.stop(4u32.into());
                let _ = send.reset(4u32.into());
                return;
            }
        };
        let resp = if self.inner.shutting_down.load(Ordering::SeqCst) {
            Err(ErrorCode::Unavailable)
        } else if let Err(s) = self.inner.node_limiter.check(&remote) {
            Err(ErrorCode::RateLimited {
                retry_after_secs: s,
            })
        } else {
            self.dispatch(remote, req, &mut send, &mut recv).await
        };
        match resp {
            Ok(Some(r)) => respond(&mut send, r).await,
            Ok(None) => {
                let _ = send.finish();
            }
            Err(code) => {
                let _ = recv.stop(0u32.into());
                respond(&mut send, ResponseV1::Error(code)).await;
            }
        }
    }

    /// `Ok(None)` = the handler already wrote everything (fetch body).
    async fn dispatch(
        &self,
        remote: DeviceId,
        req: RequestV1,
        send: &mut SendStream,
        recv: &mut RecvStream,
    ) -> Res<Option<ResponseV1>> {
        use RequestV1 as R;
        let r = match req {
            R::Pair { code } => self.pair(remote, code).await?,
            R::AddDevice { mailbox, device } => {
                if iroh::PublicKey::from_bytes(&device).is_err() {
                    return Err(ErrorCode::BadRequest);
                }
                {
                    let mut idx = self.lock();
                    let m = idx.owned(&mailbox, &remote)?;
                    if !m.is_owner(&device) {
                        if m.devices.len() >= MAX_DEVICES {
                            return Err(ErrorCode::QuotaExceeded);
                        }
                        m.devices.push(device);
                    }
                }
                self.persist().await?;
                ResponseV1::Ok
            }
            R::RemoveDevice { mailbox, device } => {
                {
                    let mut idx = self.lock();
                    let m = idx.owned(&mailbox, &remote)?;
                    if m.is_owner(&device) {
                        if m.devices.len() == 1 {
                            return Err(ErrorCode::BadRequest);
                        }
                        m.devices.retain(|d| d != &device);
                    }
                }
                self.persist().await?;
                ResponseV1::Ok
            }
            R::RegisterToken {
                mailbox,
                token_hash,
                policy,
            } => {
                self.register_token(remote, mailbox, token_hash, policy)?;
                self.persist().await?;
                ResponseV1::Ok
            }
            R::RevokeToken {
                mailbox,
                token_hash,
                purge_blobs,
            } => {
                let stems = {
                    let mut idx = self.lock();
                    let m = idx.owned(&mailbox, &remote)?;
                    let mut victims = Vec::new();
                    if let Some(t) = m.tokens.get_mut(&token_hash) {
                        t.policy = None;
                        if purge_blobs {
                            victims = m
                                .blobs
                                .iter()
                                .filter(|(_, e)| e.meta.token_hash == token_hash)
                                .map(|(b, _)| *b)
                                .collect();
                        }
                        if t.blobs == 0 {
                            m.tokens.remove(&token_hash);
                        }
                    }
                    if idx.token_owner.get(&token_hash) == Some(&mailbox) {
                        idx.token_owner.remove(&token_hash);
                    }
                    victims
                        .iter()
                        .filter_map(|b| idx.remove_blob(&mailbox, b))
                        .collect::<Vec<_>>()
                };
                self.delete_files(stems).await;
                self.persist().await?;
                ResponseV1::Ok
            }
            R::ListTokens { mailbox } => {
                let mut idx = self.lock();
                let m = idx.owned(&mailbox, &remote)?;
                let tokens = m
                    .tokens
                    .iter()
                    .filter_map(|(h, t)| {
                        t.policy.map(|policy| TokenInfo {
                            token_hash: *h,
                            policy,
                            used_bytes: t.used_bytes,
                            blobs: t.blobs,
                        })
                    })
                    .collect();
                ResponseV1::Tokens { tokens }
            }
            R::RotateRelayToken { mailbox } => {
                let relay_token: [u8; 32] = random_bytes();
                {
                    let mut idx = self.lock();
                    let m = idx.owned(&mailbox, &remote)?;
                    let old =
                        std::mem::replace(&mut m.relay_token_hash, relay_token_hash(&relay_token));
                    idx.relay_tokens.remove(&old);
                    idx.relay_tokens
                        .insert(relay_token_hash(&relay_token), mailbox);
                }
                self.persist().await?;
                ResponseV1::RelayToken { relay_token }
            }
            R::Status { mailbox } => {
                let limits = self.limits();
                let mut idx = self.lock();
                let m = idx.owned(&mailbox, &remote)?;
                let complete = m.blobs.values().filter(|e| e.complete).count() as u32;
                ResponseV1::Status(MailboxStatus {
                    limits: MailboxLimits {
                        mailbox_quota_bytes: match m.guest {
                            Some(_) => guest_quota(&limits),
                            None => limits.mailbox_quota_bytes,
                        },
                        ..limits
                    },
                    used_bytes: m.used_bytes,
                    complete_blobs: complete,
                    partial_blobs: m.blobs.len() as u32 - complete,
                    devices: m.devices.clone(),
                })
            }
            R::List {
                mailbox,
                after_seq,
                limit,
            } => {
                let limit = limit.clamp(1, MAX_LIST_LIMIT) as usize;
                let mut idx = self.lock();
                let m = idx.owned(&mailbox, &remote)?;
                let mut all: Vec<BlobInfo> = m
                    .blobs
                    .values()
                    .filter(|e| e.complete && e.meta.seq > after_seq)
                    .map(|e| BlobInfo {
                        blob: e.meta.blob,
                        seq: e.meta.seq,
                        total_len: e.meta.total_len,
                        deposited_at: e.meta.created_at / 60 * 60,
                        expires_at: e.meta.expires_at,
                        token_hash: e.meta.token_hash,
                    })
                    .collect();
                all.sort_by_key(|b| b.seq);
                let more = all.len() > limit;
                all.truncate(limit);
                ResponseV1::Listing { blobs: all, more }
            }
            R::Fetch {
                mailbox,
                blob,
                offset,
            } => {
                self.fetch(remote, mailbox, blob, offset, send).await?;
                return Ok(None);
            }
            R::Ack { mailbox, blobs } => {
                if blobs.len() > MAX_ACK_IDS {
                    return Err(ErrorCode::BadRequest);
                }
                let stems = {
                    let mut idx = self.lock();
                    idx.owned(&mailbox, &remote)?;
                    blobs
                        .iter()
                        .filter_map(|b| idx.remove_blob(&mailbox, b))
                        .collect::<Vec<_>>()
                };
                let deleted = stems.len() as u32;
                self.delete_files(stems).await;
                ResponseV1::Acked { deleted }
            }
            R::DeleteMailbox { mailbox } => {
                let stems = {
                    let mut idx = self.lock();
                    idx.owned(&mailbox, &remote)?;
                    idx.remove_mailbox(&mailbox)
                };
                self.delete_files(stems).await;
                self.persist().await?;
                info!("une boîte aux lettres a été supprimée par son propriétaire");
                ResponseV1::Ok
            }
            R::Invite { mailbox, guest } => {
                if self.lock().owned(&mailbox, &remote)?.guest.is_some() || guest == [0; 32] {
                    return Err(ErrorCode::Unauthorized);
                }
                let dir = &self.inner.pairing_dir;
                if std::fs::read_dir(dir).map_or(0, |d| d.count()) >= MAX_PENDING_PAIRINGS {
                    return Err(ErrorCode::QuotaExceeded);
                }
                let root = self.data_dir();
                let code = Self::write_pairing_code(root, self.now(), GUEST_CODE_MINUTES, guest)
                    .map_err(|_| ErrorCode::Unavailable)?;
                ResponseV1::PairingCode { code }
            }
            R::Evict { mailbox, device } => {
                let stems: Vec<String> = {
                    let mut idx = self.lock();
                    if idx.owned(&mailbox, &remote)?.guest.is_some() {
                        return Err(ErrorCode::Unauthorized);
                    }
                    let gone: Vec<MailboxId> = idx
                        .mailboxes
                        .iter()
                        .filter(|(_, m)| m.guest == Some(device))
                        .map(|(id, _)| *id)
                        .collect();
                    gone.iter().flat_map(|id| idx.remove_mailbox(id)).collect()
                };
                self.delete_files(stems).await;
                self.persist().await?;
                ResponseV1::Ok
            }
            R::Addresses { mailbox } => {
                self.lock().owned(&mailbox, &remote)?;
                let cfg = &self.inner.cfg;
                ResponseV1::Addresses { url: cfg.advertised_url(cfg.https_bind.port()), onion: cfg.advertised_onion() }
            }
            R::AccessToken { mailbox } => {
                let relay_token: [u8; 32] = random_bytes();
                {
                    let mut idx = self.lock();
                    let h = relay_token_hash(&relay_token);
                    let m = idx.owned(&mailbox, &remote)?;
                    m.extra_tokens.push(h);
                    let old = (m.extra_tokens.len() > MAX_EXTRA_TOKENS)
                        .then(|| m.extra_tokens.remove(0));
                    idx.relay_tokens.insert(h, mailbox);
                    if let Some(o) = old {
                        idx.relay_tokens.remove(&o);
                    }
                }
                self.persist().await?;
                ResponseV1::RelayToken { relay_token }
            }
            R::Deposit {
                mailbox,
                token,
                blob,
                total_len,
                offset,
                ttl_secs,
            } => {
                self.deposit(mailbox, token, blob, total_len, offset, ttl_secs, recv)
                    .await?
            }
            R::DepositStatus {
                mailbox,
                token,
                blob,
            } => {
                let th = self.check_token(&mailbox, &token)?;
                let idx = self.lock();
                let m = idx.mailboxes.get(&mailbox).ok_or(ErrorCode::Unauthorized)?;
                match m.blobs.get(&blob) {
                    Some(e) if e.meta.token_hash == th => ResponseV1::DepositProgress {
                        received: e.received,
                        total_len: e.meta.total_len,
                        complete: e.complete,
                    },
                    Some(_) => return Err(ErrorCode::Conflict),
                    None => return Err(ErrorCode::NotFound),
                }
            }
        };
        Ok(Some(r))
    }

    async fn pair(&self, remote: DeviceId, code: Option<String>) -> Res<ResponseV1> {
        if let Err(s) = self.inner.pair_limiter.check(&()) {
            return Err(ErrorCode::RateLimited {
                retry_after_secs: s,
            });
        }
        let guest: Option<DeviceId> = match code {
            Some(code) => {
                if !self.pairing_code_valid(&code) {
                    return Err(ErrorCode::Unauthorized);
                }
                // Single use: burn it before creating anything.
                let path = self.pairing_path(&code).ok_or(ErrorCode::Unauthorized)?;
                let guest: DeviceId = std::fs::read(&path)
                    .ok()
                    .and_then(|b| b.get(8..PAIRING_LEN)?.try_into().ok())
                    .ok_or(ErrorCode::Unauthorized)?;
                let guest = (guest != [0; 32]).then_some(guest);
                // A lent mailbox is for the friend it was offered to, not for whoever holds the code.
                if guest.is_some_and(|g| g != remote) {
                    return Err(ErrorCode::Unauthorized);
                }
                tokio::fs::remove_file(path)
                    .await
                    .map_err(|_| ErrorCode::Unauthorized)?;
                guest
            }
            None => {
                if !self.inner.preauthorized.contains(&remote) {
                    return Err(ErrorCode::Unauthorized);
                }
                if self.lock().mailboxes.values().any(|m| m.is_owner(&remote)) {
                    return Err(ErrorCode::Conflict);
                }
                None
            }
        };
        let mailbox: MailboxId = random_bytes();
        let relay_token: [u8; 32] = random_bytes();
        let stems = {
            let mut idx = self.lock();
            // One mailbox per guest: the new one replaces the one it says it lost.
            let old: Vec<MailboxId> = match guest {
                Some(_) => idx
                    .mailboxes
                    .iter()
                    .filter(|(_, m)| m.guest == guest)
                    .map(|(id, _)| *id)
                    .collect(),
                None => Vec::new(),
            };
            let stems: Vec<String> = old.iter().flat_map(|id| idx.remove_mailbox(id)).collect();
            if idx.mailboxes.len() >= self.cfg().limits.max_mailboxes as usize {
                return Err(ErrorCode::QuotaExceeded);
            }
            let rth = relay_token_hash(&relay_token);
            idx.relay_tokens.insert(rth, mailbox);
            idx.mailboxes.insert(
                mailbox,
                Mailbox {
                    devices: vec![remote],
                    tokens: HashMap::new(),
                    relay_token_hash: rth,
                    created_at: self.now(),
                    guest,
                    extra_tokens: Vec::new(),
                    blobs: HashMap::new(),
                    used_bytes: 0,
                },
            );
            stems
        };
        self.delete_files(stems).await;
        self.persist().await?;
        info!("nouvelle boîte aux lettres appairée");
        Ok(ResponseV1::Paired {
            mailbox,
            relay_token,
            limits: MailboxLimits {
                mailbox_quota_bytes: match guest {
                    Some(_) => guest_quota(&self.limits()),
                    None => self.limits().mailbox_quota_bytes,
                },
                ..self.limits()
            },
        })
    }

    fn register_token(
        &self,
        remote: DeviceId,
        mailbox: MailboxId,
        th: TokenHash,
        mut policy: TokenPolicy,
    ) -> Res<()> {
        let now = self.now();
        if policy.expires_at.is_some_and(|e| e <= now) || policy.quota_bytes == 0 {
            return Err(ErrorCode::BadRequest);
        }
        let limits = self.limits();
        policy.quota_bytes = policy.quota_bytes.min(limits.mailbox_quota_bytes);
        let mut idx = self.lock();
        if let Some(owner) = idx.token_owner.get(&th)
            && owner != &mailbox
        {
            return Err(ErrorCode::Conflict);
        }
        let m = idx.owned(&mailbox, &remote)?;
        let exists = m.tokens.get(&th).is_some_and(|t| t.policy.is_some());
        if !exists && m.registered_tokens() >= limits.max_tokens as usize {
            return Err(ErrorCode::QuotaExceeded);
        }
        m.tokens.entry(th).or_default().policy = Some(policy);
        idx.token_owner.insert(th, mailbox);
        Ok(())
    }

    /// Checks a depositor token; returns its hash.
    fn check_token(&self, mailbox: &MailboxId, token: &Token) -> Res<TokenHash> {
        let th = token_hash(token);
        if let Err(s) = self.inner.token_limiter.check(&th) {
            return Err(ErrorCode::RateLimited {
                retry_after_secs: s,
            });
        }
        let now = self.now();
        let idx = self.lock();
        let m = idx.mailboxes.get(mailbox).ok_or(ErrorCode::Unauthorized)?;
        match m.tokens.get(&th).and_then(|t| t.policy) {
            Some(p) if p.expires_at.is_none_or(|e| e > now) => Ok(th),
            _ => Err(ErrorCode::Unauthorized),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn deposit(
        &self,
        mailbox: MailboxId,
        token: Token,
        blob: BlobId,
        total_len: u64,
        offset: u64,
        ttl_secs: u32,
        recv: &mut RecvStream,
    ) -> Res<ResponseV1> {
        let th = self.check_token(&mailbox, &token)?;
        let limits = self.limits();
        if total_len == 0 || offset > total_len {
            return Err(ErrorCode::BadRequest);
        }
        if total_len > limits.max_blob_len {
            return Err(ErrorCode::TooLarge);
        }
        let now = self.now();
        let ttl = if ttl_secs == 0 {
            limits.max_ttl_secs
        } else {
            ttl_secs.min(limits.max_ttl_secs)
        };
        let disk_quota = self.cfg().limits.disk_quota_mib * 1024 * 1024;

        // Phase 1: find or reserve the blob.
        let (stem, lock, generation, is_new, meta) = {
            let mut idx = self.lock();
            let disk_bytes = idx.disk_bytes;
            // Guests share half of the disk, a fifth of a mailbox each: whatever they do, the person who
            // installed the relay keeps receiving.
            let guests: u64 = idx
                .mailboxes
                .values()
                .filter(|m| m.guest.is_some())
                .map(|m| m.used_bytes)
                .sum();
            let m = idx
                .mailboxes
                .get_mut(&mailbox)
                .ok_or(ErrorCode::Unauthorized)?;
            if let Some(e) = m.blobs.get(&blob) {
                if e.meta.token_hash != th || e.meta.total_len != total_len {
                    return Err(ErrorCode::Conflict);
                }
                if e.complete {
                    return Ok(ResponseV1::Deposited { total_len });
                }
                let g = e.generation.fetch_add(1, Ordering::SeqCst) + 1;
                (
                    e.stem.clone(),
                    e.lock.clone(),
                    (e.generation.clone(), g),
                    false,
                    e.meta,
                )
            } else {
                if offset != 0 {
                    return Err(ErrorCode::OffsetMismatch { received: 0 });
                }
                let t = m.tokens.get(&th).ok_or(ErrorCode::Unauthorized)?;
                let tq = t.policy.map(|p| p.quota_bytes).unwrap_or(0);
                if m.blobs.len() >= limits.max_blobs as usize
                    || m.used_bytes + total_len > limits.mailbox_quota_bytes
                    || t.used_bytes + total_len > tq
                    || disk_bytes + stored_len(total_len) > disk_quota
                    || (m.guest.is_some()
                        && (m.used_bytes + total_len > guest_quota(&limits)
                            || guests + total_len > disk_quota / 2))
                {
                    return Err(ErrorCode::QuotaExceeded);
                }
                let meta = BlobMeta {
                    mailbox,
                    blob,
                    token_hash: th,
                    total_len,
                    created_at: now,
                    expires_at: now + u64::from(ttl),
                    seq: 0,
                };
                let stem = new_file_stem();
                let lock = Arc::new(tokio::sync::Mutex::new(()));
                let generation = Arc::new(AtomicU64::new(1));
                m.used_bytes += total_len;
                let t = m.tokens.get_mut(&th).expect("checked");
                t.used_bytes += total_len;
                t.blobs += 1;
                m.blobs.insert(
                    blob,
                    BlobEntry {
                        stem: stem.clone(),
                        meta,
                        received: 0,
                        complete: false,
                        lock: lock.clone(),
                        generation: generation.clone(),
                    },
                );
                idx.disk_bytes += stored_len(total_len);
                (stem, lock, (generation, 1), true, meta)
            }
        };
        let (gen_cell, my_gen) = generation;
        let idle = Duration::from_secs(u64::from(self.cfg().limits.transfer_idle_secs));

        // Phase 2: exclusive access to the file.
        let _guard = tokio::time::timeout(idle, lock.lock())
            .await
            .map_err(|_| ErrorCode::Conflict)?;
        if gen_cell.load(Ordering::SeqCst) != my_gen {
            return Err(ErrorCode::Conflict);
        }
        let (part, final_path) = blob_paths(&self.inner.blobs_dir, &stem);
        let key = &self.inner.key;
        let mut writer = if is_new {
            ChunkWriter::create(&part, key, &meta).await
        } else {
            ChunkWriter::resume(&part, key).await.map(|(w, _)| w)
        }
        .map_err(|e| {
            warn!("fichier de dépôt inaccessible: {e}");
            ErrorCode::Unavailable
        })?;
        let set_received = |r: u64| {
            if let Some(e) = self
                .lock()
                .mailboxes
                .get_mut(&mailbox)
                .and_then(|m| m.blobs.get_mut(&blob))
                && e.generation.load(Ordering::SeqCst) == my_gen
            {
                e.received = r;
            }
        };
        set_received(writer.committed());
        if writer.committed() != offset {
            return Err(ErrorCode::OffsetMismatch {
                received: writer.committed(),
            });
        }

        // Phase 3: stream the bytes in, chunk by chunk (bounded memory).
        let mut last_committed = writer.committed();
        while writer.accepted() < total_len {
            if gen_cell.load(Ordering::SeqCst) != my_gen {
                let _ = writer.sync().await;
                return Err(ErrorCode::Conflict);
            }
            let want = (total_len - writer.accepted()).min(CHUNK) as usize;
            let chunk = match tokio::time::timeout(idle, recv.read_chunk(want)).await {
                Ok(Ok(Some(c))) => c,
                Ok(Ok(None)) => {
                    // The client finished early: keep whole chunks, tell it where to resume.
                    let _ = writer.sync().await;
                    set_received(writer.committed());
                    return Err(ErrorCode::OffsetMismatch {
                        received: writer.committed(),
                    });
                }
                _ => {
                    let _ = writer.sync().await;
                    set_received(writer.committed());
                    return Err(ErrorCode::Unavailable);
                }
            };
            if writer.push(key, &chunk).await.is_err() {
                let _ = writer.sync().await;
                set_received(writer.committed());
                return Err(ErrorCode::Unavailable);
            }
            if writer.committed() != last_committed {
                last_committed = writer.committed();
                set_received(last_committed);
            }
        }
        // Exactly `total_len` bytes: the stream must end now.
        match tokio::time::timeout(idle, recv.read_chunk(1)).await {
            Ok(Ok(None)) => {}
            _ => {
                let _ = writer.sync().await;
                return Err(ErrorCode::BadRequest);
            }
        }

        // Phase 4: finalize (seq in completion order) and publish.
        let final_meta = {
            let mut idx = self.lock();
            let seq = idx.next_seq(now);
            BlobMeta { seq, ..meta }
        };
        if writer.finalize(key, &final_meta).await.is_err() {
            return Err(ErrorCode::Unavailable);
        }
        drop(writer);
        let still_wanted = {
            let idx = self.lock();
            idx.mailboxes
                .get(&mailbox)
                .and_then(|m| m.blobs.get(&blob))
                .is_some_and(|e| e.generation.load(Ordering::SeqCst) == my_gen)
        };
        if !still_wanted {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(ErrorCode::Conflict);
        }
        tokio::fs::rename(&part, &final_path).await.map_err(|e| {
            warn!("publication du dépôt impossible: {e}");
            ErrorCode::Unavailable
        })?;
        let published = {
            let mut idx = self.lock();
            match idx
                .mailboxes
                .get_mut(&mailbox)
                .and_then(|m| m.blobs.get_mut(&blob))
            {
                Some(e) if e.generation.load(Ordering::SeqCst) == my_gen => {
                    e.meta = final_meta;
                    e.received = total_len;
                    e.complete = true;
                    true
                }
                _ => false,
            }
        };
        if published {
            Ok(ResponseV1::Deposited { total_len })
        } else {
            // Acked/purged in the meantime.
            let _ = tokio::fs::remove_file(&final_path).await;
            Err(ErrorCode::Conflict)
        }
    }

    async fn fetch(
        &self,
        remote: DeviceId,
        mailbox: MailboxId,
        blob: BlobId,
        offset: u64,
        send: &mut SendStream,
    ) -> Res<()> {
        let (stem, total_len) = {
            let mut idx = self.lock();
            let m = idx.owned(&mailbox, &remote)?;
            match m.blobs.get(&blob) {
                Some(e) if e.complete => (e.stem.clone(), e.meta.total_len),
                _ => return Err(ErrorCode::NotFound),
            }
        };
        if offset > total_len {
            return Err(ErrorCode::BadRequest);
        }
        let (_, path) = blob_paths(&self.inner.blobs_dir, &stem);
        let key = &self.inner.key;
        let (mut reader, meta) = ChunkReader::open(&path, key)
            .await
            .map_err(|_| ErrorCode::NotFound)?;
        if meta.mailbox != mailbox || meta.blob != blob {
            return Err(ErrorCode::Internal);
        }
        write_frame(
            send,
            &Response::V1(ResponseV1::FetchStart { total_len }),
            MAX_RESPONSE_FRAME,
        )
        .await
        .map_err(|_| ErrorCode::Unavailable)?;
        let idle = Duration::from_secs(u64::from(self.cfg().limits.transfer_idle_secs));
        let mut idx = offset / CHUNK;
        let mut skip = (offset % CHUNK) as usize;
        while idx * CHUNK < total_len {
            let plain = match reader.chunk(key, idx).await {
                Ok(p) => p,
                Err(_) => {
                    let _ = send.reset(5u32.into());
                    return Ok(());
                }
            };
            let res = tokio::time::timeout(idle, send.write_all(&plain[skip..])).await;
            if !matches!(res, Ok(Ok(()))) {
                let _ = send.reset(5u32.into());
                return Ok(());
            }
            skip = 0;
            idx += 1;
        }
        let _ = send.finish();
        Ok(())
    }
}

async fn respond(send: &mut SendStream, r: ResponseV1) {
    if write_frame(send, &Response::V1(r), MAX_RESPONSE_FRAME)
        .await
        .is_ok()
    {
        let _ = send.finish();
    }
}
