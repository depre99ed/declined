//! On-disk storage. Defense in depth: blobs are already end-to-end encrypted by the apps; the
//! relay encrypts them again (and all its metadata) with a relay-local key, so a copied disk
//! or backup without `keys/` reveals nothing but sizes.
//!
//! Layout of `data_dir`:
//! ```text
//! keys/atrest.key      32 random bytes (XChaCha20-Poly1305 key)        0600
//! keys/mailbox.key     iroh secret key of the mailbox service          0600
//! state.bin            encrypted postcard of mailboxes/devices/tokens
//! blobs/<random>.part  deposit in progress
//! blobs/<random>.blob  complete deposit
//! pairing/<hash>       pending pairing code (hash of the code -> expiry)
//! acme/                Let's Encrypt account + certificates
//! ```
//!
//! Blob file: `MAGIC(4) || nonce_prefix(16) || seal(meta)(112+16) || chunk_0 || chunk_1 ...`
//! where `chunk_i = seal(nonce_prefix || i, plaintext[i*64KiB..])` (64 KiB + 16-byte tag,
//! the last one shorter). Meta uses index `u64::MAX` while in progress; on completion the
//! header is rewritten once (magic `ABB2`, index `u64::MAX - 1`) with the final `seq`, so no
//! nonce is ever used twice.

use std::io;
use std::path::{Path, PathBuf};

use declined_proto::mailbox::{BlobId, DEPOSIT_CHUNK, MailboxId, TokenHash};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use crate::common::random_bytes;

/// Plaintext bytes per stored chunk.
pub const CHUNK: u64 = DEPOSIT_CHUNK;
const TAG: u64 = 16;
/// Header of a blob still being deposited (meta sealed with index `u64::MAX`).
const BLOB_MAGIC: &[u8; 4] = b"ABB1";
/// Header of a complete blob (final meta, with its listing `seq`, sealed with `u64::MAX - 1`).
const BLOB_MAGIC_FINAL: &[u8; 4] = b"ABB2";
const STATE_MAGIC: &[u8; 4] = b"ABS1";
const META_LEN: usize = 112;
/// Size of a blob file header.
pub const HEADER_LEN: u64 = 4 + 16 + META_LEN as u64 + TAG;

/// Relay-local at-rest key.
pub struct AtRest {
    cipher: XChaCha20Poly1305,
}

impl std::fmt::Debug for AtRest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AtRest(..)")
    }
}

/// Creates a file only readable by its owner, failing if it exists.
pub fn write_secret_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        create_private_dir(dir)?;
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Creates a directory (and parents) only accessible by its owner.
pub fn create_private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Loads a 32-byte secret, creating it with OS randomness on first use.
pub fn load_or_create_secret(path: &Path) -> io::Result<[u8; 32]> {
    match std::fs::read(path) {
        Ok(b) => b
            .try_into()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "clé corrompue")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let k: [u8; 32] = random_bytes();
            write_secret_file(path, &k)?;
            Ok(k)
        }
        Err(e) => Err(e),
    }
}

fn nonce(prefix: &[u8; 16], index: u64) -> XNonce {
    let mut n = [0u8; 24];
    n[..16].copy_from_slice(prefix);
    n[16..].copy_from_slice(&index.to_le_bytes());
    XNonce::from(n)
}

impl AtRest {
    /// Loads (or creates) `data_dir/keys/atrest.key`.
    pub fn load_or_create(data_dir: &Path) -> io::Result<Self> {
        let k = load_or_create_secret(&data_dir.join("keys").join("atrest.key"))?;
        Ok(Self::from_key(k))
    }

    pub fn from_key(k: [u8; 32]) -> Self {
        Self {
            cipher: XChaCha20Poly1305::new(&k.into()),
        }
    }

    fn seal(&self, prefix: &[u8; 16], index: u64, plain: &[u8]) -> Vec<u8> {
        self.cipher
            .encrypt(&nonce(prefix, index), plain)
            .expect("XChaCha20-Poly1305 encryption cannot fail")
    }

    fn open(&self, prefix: &[u8; 16], index: u64, ct: &[u8]) -> io::Result<Vec<u8>> {
        self.cipher
            .decrypt(&nonce(prefix, index), ct)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "données altérées"))
    }

    /// Encrypts the state file content.
    pub fn seal_state(&self, plain: &[u8]) -> Vec<u8> {
        let prefix: [u8; 16] = random_bytes();
        let mut out = Vec::with_capacity(plain.len() + 36);
        out.extend_from_slice(STATE_MAGIC);
        out.extend_from_slice(&prefix);
        out.extend_from_slice(&self.seal(&prefix, 0, plain));
        out
    }

    /// Decrypts the state file content.
    pub fn open_state(&self, data: &[u8]) -> io::Result<Vec<u8>> {
        if data.len() < 20 + TAG as usize || &data[..4] != STATE_MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "état illisible"));
        }
        let prefix: [u8; 16] = data[4..20].try_into().expect("16 bytes");
        self.open(&prefix, 0, &data[20..])
    }
}

/// Writes `bytes` to `path` atomically (temp file + fsync + rename).
pub async fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = tokio::fs::File::create(&tmp).await?;
        f.write_all(bytes).await?;
        f.sync_all().await?;
    }
    tokio::fs::rename(&tmp, path).await
}

/// Metadata stored (encrypted) in each blob file header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlobMeta {
    pub mailbox: MailboxId,
    pub blob: BlobId,
    pub token_hash: TokenHash,
    pub total_len: u64,
    pub created_at: u64,
    pub expires_at: u64,
    pub seq: u64,
}

impl BlobMeta {
    fn encode(&self) -> [u8; META_LEN] {
        let mut b = [0u8; META_LEN];
        b[0..32].copy_from_slice(&self.mailbox);
        b[32..48].copy_from_slice(&self.blob);
        b[48..80].copy_from_slice(&self.token_hash);
        b[80..88].copy_from_slice(&self.total_len.to_le_bytes());
        b[88..96].copy_from_slice(&self.created_at.to_le_bytes());
        b[96..104].copy_from_slice(&self.expires_at.to_le_bytes());
        b[104..112].copy_from_slice(&self.seq.to_le_bytes());
        b
    }

    fn decode(b: &[u8]) -> io::Result<Self> {
        if b.len() != META_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "en-tête invalide",
            ));
        }
        let u = |r: std::ops::Range<usize>| u64::from_le_bytes(b[r].try_into().expect("8"));
        Ok(Self {
            mailbox: b[0..32].try_into().expect("32"),
            blob: b[32..48].try_into().expect("16"),
            token_hash: b[48..80].try_into().expect("32"),
            total_len: u(80..88),
            created_at: u(88..96),
            expires_at: u(96..104),
            seq: u(104..112),
        })
    }
}

/// Number of chunks of a blob of `total_len` bytes.
pub fn chunk_count(total_len: u64) -> u64 {
    total_len.div_ceil(CHUNK)
}

/// On-disk size of a blob of `total_len` bytes.
pub fn stored_len(total_len: u64) -> u64 {
    HEADER_LEN + total_len + chunk_count(total_len) * TAG
}

/// Plaintext bytes committed when the file has `file_len` bytes (whole chunks only).
fn committed_from_file_len(file_len: u64, total_len: u64) -> u64 {
    let body = file_len.saturating_sub(HEADER_LEN);
    let whole = body / (CHUNK + TAG);
    (whole * CHUNK).min(total_len)
}

/// Random file stem (unrelated to any id seen on the network).
pub fn new_file_stem() -> String {
    hex::encode(random_bytes::<16>())
}

/// Paths of a blob's file while in progress / when complete.
pub fn blob_paths(blobs_dir: &Path, stem: &str) -> (PathBuf, PathBuf) {
    (
        blobs_dir.join(format!("{stem}.part")),
        blobs_dir.join(format!("{stem}.blob")),
    )
}

/// Header read from an existing blob file.
#[derive(Debug, Clone)]
pub struct ScannedBlob {
    pub meta: BlobMeta,
    pub stem: String,
    pub complete: bool,
    /// Plaintext bytes committed (whole chunks; `total_len` if complete).
    pub received: u64,
}

async fn read_header(file: &mut tokio::fs::File, key: &AtRest) -> io::Result<([u8; 16], BlobMeta)> {
    let mut h = vec![0u8; HEADER_LEN as usize];
    file.seek(io::SeekFrom::Start(0)).await?;
    file.read_exact(&mut h).await?;
    let index = match &h[..4] {
        m if m == BLOB_MAGIC => u64::MAX,
        m if m == BLOB_MAGIC_FINAL => u64::MAX - 1,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "fichier inconnu",
            ));
        }
    };
    let prefix: [u8; 16] = h[4..20].try_into().expect("16");
    let meta = BlobMeta::decode(&key.open(&prefix, index, &h[20..])?)?;
    Ok((prefix, meta))
}

/// Reads the header of a `.part` or `.blob` file.
pub async fn scan_blob_file(path: &Path, key: &AtRest) -> io::Result<ScannedBlob> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "nom"))?
        .to_owned();
    let complete = path.extension().and_then(|e| e.to_str()) == Some("blob");
    let mut f = tokio::fs::File::open(path).await?;
    let (_, meta) = read_header(&mut f, key).await?;
    let len = f.metadata().await?.len();
    let received = if complete {
        if len != stored_len(meta.total_len) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "taille incohérente",
            ));
        }
        meta.total_len
    } else {
        committed_from_file_len(len, meta.total_len)
    };
    Ok(ScannedBlob {
        meta,
        stem,
        complete,
        received,
    })
}

/// Appends a deposit to a `.part` file, one encrypted chunk at a time.
#[derive(Debug)]
pub struct ChunkWriter {
    file: tokio::fs::File,
    prefix: [u8; 16],
    total_len: u64,
    /// Plaintext bytes already written as whole chunks.
    committed: u64,
    buf: Vec<u8>,
}

impl ChunkWriter {
    /// Creates a new `.part` file with its header.
    pub async fn create(path: &Path, key: &AtRest, meta: &BlobMeta) -> io::Result<Self> {
        let prefix: [u8; 16] = random_bytes();
        let mut o = tokio::fs::OpenOptions::new();
        o.write(true).create_new(true);
        let mut file = o.open(path).await?;
        let mut h = Vec::with_capacity(HEADER_LEN as usize);
        h.extend_from_slice(BLOB_MAGIC);
        h.extend_from_slice(&prefix);
        h.extend_from_slice(&key.seal(&prefix, u64::MAX, &meta.encode()));
        file.write_all(&h).await?;
        Ok(Self {
            file,
            prefix,
            total_len: meta.total_len,
            committed: 0,
            buf: Vec::with_capacity(CHUNK as usize),
        })
    }

    /// Reopens a `.part` file to resume; drops any torn trailing chunk.
    pub async fn resume(path: &Path, key: &AtRest) -> io::Result<(Self, BlobMeta)> {
        let mut file = tokio::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .await?;
        let (prefix, meta) = read_header(&mut file, key).await?;
        let len = file.metadata().await?.len();
        let committed = committed_from_file_len(len, meta.total_len);
        let keep = HEADER_LEN + (committed / CHUNK) * (CHUNK + TAG);
        file.set_len(keep).await?;
        file.seek(io::SeekFrom::Start(keep)).await?;
        Ok((
            Self {
                file,
                prefix,
                total_len: meta.total_len,
                committed,
                buf: Vec::with_capacity(CHUNK as usize),
            },
            meta,
        ))
    }

    /// Plaintext bytes durably handed to the OS as whole chunks.
    pub fn committed(&self) -> u64 {
        self.committed
    }

    /// Plaintext bytes accepted so far (committed + buffered).
    pub fn accepted(&self) -> u64 {
        self.committed + self.buf.len() as u64
    }

    async fn write_chunk(&mut self, key: &AtRest) -> io::Result<()> {
        let idx = self.committed / CHUNK;
        let ct = key.seal(&self.prefix, idx, &self.buf);
        self.file.write_all(&ct).await?;
        self.committed += self.buf.len() as u64;
        self.buf.clear();
        Ok(())
    }

    /// Adds bytes; never accepts more than `total_len` in total.
    pub async fn push(&mut self, key: &AtRest, mut data: &[u8]) -> io::Result<()> {
        if self.accepted() + data.len() as u64 > self.total_len {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "trop d'octets"));
        }
        while !data.is_empty() {
            let room = CHUNK as usize - self.buf.len();
            let n = room.min(data.len());
            self.buf.extend_from_slice(&data[..n]);
            data = &data[n..];
            if self.buf.len() == CHUNK as usize {
                self.write_chunk(key).await?;
            }
        }
        if self.accepted() == self.total_len && !self.buf.is_empty() {
            self.write_chunk(key).await?;
        }
        Ok(())
    }

    /// Rewrites the header with the final metadata (complete blob) and syncs.
    pub async fn finalize(&mut self, key: &AtRest, meta: &BlobMeta) -> io::Result<()> {
        if self.committed != self.total_len || meta.total_len != self.total_len {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "dépôt incomplet",
            ));
        }
        let mut h = Vec::with_capacity(HEADER_LEN as usize);
        h.extend_from_slice(BLOB_MAGIC_FINAL);
        h.extend_from_slice(&self.prefix);
        h.extend_from_slice(&key.seal(&self.prefix, u64::MAX - 1, &meta.encode()));
        self.file.seek(io::SeekFrom::Start(0)).await?;
        self.file.write_all(&h).await?;
        self.sync().await
    }

    /// Flushes to disk (call when the deposit is complete or interrupted).
    pub async fn sync(&mut self) -> io::Result<()> {
        self.file.flush().await?;
        self.file.sync_data().await
    }
}

/// Reads a complete blob from any offset.
#[derive(Debug)]
pub struct ChunkReader {
    file: tokio::fs::File,
    prefix: [u8; 16],
    total_len: u64,
}

impl ChunkReader {
    pub async fn open(path: &Path, key: &AtRest) -> io::Result<(Self, BlobMeta)> {
        let mut file = tokio::fs::File::open(path).await?;
        let (prefix, meta) = read_header(&mut file, key).await?;
        Ok((
            Self {
                file,
                prefix,
                total_len: meta.total_len,
            },
            meta,
        ))
    }

    /// Decrypts chunk `idx`.
    pub async fn chunk(&mut self, key: &AtRest, idx: u64) -> io::Result<Vec<u8>> {
        let start = idx * CHUNK;
        if start >= self.total_len {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "hors limites"));
        }
        let plain_len = (self.total_len - start).min(CHUNK);
        let pos = HEADER_LEN + idx * (CHUNK + TAG);
        self.file.seek(io::SeekFrom::Start(pos)).await?;
        let mut ct = vec![0u8; (plain_len + TAG) as usize];
        self.file.read_exact(&mut ct).await?;
        key.open(&self.prefix, idx, &ct)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn write_resume_read() {
        let dir = tempfile::tempdir().unwrap();
        let key = AtRest::from_key([9; 32]);
        let total = CHUNK * 2 + 1234;
        let meta = BlobMeta {
            mailbox: [1; 32],
            blob: [2; 16],
            token_hash: [3; 32],
            total_len: total,
            created_at: 10,
            expires_at: 20,
            seq: 7,
        };
        let data: Vec<u8> = (0..total).map(|i| (i % 251) as u8).collect();
        let (part, _) = blob_paths(dir.path(), "x");
        let mut w = ChunkWriter::create(&part, &key, &meta).await.unwrap();
        w.push(&key, &data[..(CHUNK + 100) as usize]).await.unwrap();
        w.sync().await.unwrap();
        drop(w);
        let s = scan_blob_file(&part, &key).await.unwrap();
        assert_eq!(s.received, CHUNK);
        assert_eq!(s.meta, meta);
        let (mut w, _) = ChunkWriter::resume(&part, &key).await.unwrap();
        assert_eq!(w.committed(), CHUNK);
        w.push(&key, &data[CHUNK as usize..]).await.unwrap();
        assert_eq!(w.committed(), total);
        let final_meta = BlobMeta { seq: 99, ..meta };
        w.finalize(&key, &final_meta).await.unwrap();
        drop(w);
        assert_eq!(std::fs::metadata(&part).unwrap().len(), stored_len(total));
        assert_eq!(scan_blob_file(&part, &key).await.unwrap().meta.seq, 99);
        let (mut r, _) = ChunkReader::open(&part, &key).await.unwrap();
        let mut out = Vec::new();
        for i in 0..chunk_count(total) {
            out.extend(r.chunk(&key, i).await.unwrap());
        }
        assert_eq!(out, data);
        // A different key cannot read anything.
        assert!(
            scan_blob_file(&part, &AtRest::from_key([8; 32]))
                .await
                .is_err()
        );
    }
}
