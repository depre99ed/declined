//! Stockage local. Une base SQLite où CHAQUE valeur est scellée par le coffre (chiffrement
//! authentifié lié à la table et à la ligne) et où les identifiants qui diraient « qui parle à
//! qui » (personnes, salons, serveurs) sont remplacés par des index aveugles (MAC avec une clé
//! du coffre). Sans le mot de passe, il ne reste que du bruit et un nombre de lignes.
//!
//! Les fichiers sont gardés tels qu'ils voyagent (chiffrés par blocs) dans `blobs/`, leur clé
//! étant scellée dans la base.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("base : {0}")]
    Db(#[from] rusqlite::Error),
    #[error("disque : {0}")]
    Io(#[from] std::io::Error),
    #[error("format : {0}")]
    Codec(#[from] postcard::Error),
    #[error("déchiffrement impossible (données altérées ou mauvaise clé)")]
    Open,
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Scellement par le coffre.
pub trait Sealer: Send + Sync {
    fn seal(&self, purpose: &str, row_id: &[u8], data: &[u8]) -> Vec<u8>;
    fn open(&self, purpose: &str, row_id: &[u8], sealed: &[u8]) -> Option<Vec<u8>>;
    /// Index aveugle : déterministe pour ce coffre, inexploitable sans lui.
    fn index(&self, purpose: &str, value: &[u8]) -> [u8; 32];
}

impl Sealer for declined_crypto::vault::Vault {
    fn seal(&self, purpose: &str, row_id: &[u8], data: &[u8]) -> Vec<u8> {
        declined_crypto::vault::Vault::seal(self, purpose, row_id, data)
    }
    fn open(&self, purpose: &str, row_id: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        declined_crypto::vault::Vault::open(self, purpose, row_id, sealed).ok()
    }
    fn index(&self, purpose: &str, value: &[u8]) -> [u8; 32] {
        self.blind_index(purpose, value)
    }
}

/// Ligne d'un journal de messages.
pub struct OpRow {
    pub op_id: String,
    pub lease: Option<String>,
    pub payload: Vec<u8>,
}

pub struct Store {
    conn: Connection,
    sealer: std::sync::Arc<dyn Sealer>,
    dir: PathBuf,
    depth: std::cell::Cell<u32>,
    /// Une écriture a échoué (disque plein, retiré…).
    failed: std::cell::Cell<bool>,
    /// Essais : le disque refuse tout.
    /// Des fichiers sont à effacer une fois le bloc validé.
    doomed: std::cell::Cell<bool>,
    #[cfg(test)]
    pub broken: std::cell::Cell<bool>,
}

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
PRAGMA secure_delete = ON;
PRAGMA cache_size = -2000;
CREATE TABLE IF NOT EXISTS kv (k TEXT PRIMARY KEY, v BLOB NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS server_ops (
  server BLOB NOT NULL, op_id TEXT NOT NULL, v BLOB NOT NULL, PRIMARY KEY (server, op_id));
CREATE TABLE IF NOT EXISTS channel_ops (
  chan BLOB NOT NULL, op_id TEXT NOT NULL, author BLOB NOT NULL, lease BLOB, v BLOB NOT NULL,
  PRIMARY KEY (chan, op_id));
CREATE INDEX IF NOT EXISTS channel_ops_author ON channel_ops(author);
CREATE INDEX IF NOT EXISTS channel_ops_lease ON channel_ops(lease);
CREATE TABLE IF NOT EXISTS records (
  kind TEXT NOT NULL, id BLOB NOT NULL, v BLOB NOT NULL, PRIMARY KEY (kind, id));
"#;

/// Un journal dont les pages n'ont pas la taille de celles de la base ne vient pas de nous. SQLite d'avant la 3.54 lirait alors
/// de la mémoire non initialisée (CVE-2026-119375) ; Tor nous garde sur une version plus ancienne.
fn check_journal(db: &Path) -> std::io::Result<()> {
    use std::io::Read;
    let head = |p: &Path| -> Vec<u8> {
        let mut b = Vec::new();
        let _ = std::fs::File::open(p).and_then(|f| f.take(32).read_to_end(&mut b));
        b
    };
    let mut wal = db.as_os_str().to_owned();
    wal.push("-wal");
    let (d, w) = (head(db), head(Path::new(&wal)));
    if d.len() < 32 || w.len() < 32 {
        return Ok(());
    }
    let page = match u16::from_be_bytes([d[16], d[17]]) {
        1 => 65536,
        n => n as u32,
    };
    if page != u32::from_be_bytes([w[8], w[9], w[10], w[11]]) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "le journal de la base ne lui correspond pas"));
    }
    Ok(())
}

impl Store {
    /// Ouvre (ou crée) la base dans `dir`.
    pub fn open(dir: &Path, sealer: std::sync::Arc<dyn Sealer>) -> Result<Self> {
        std::fs::create_dir_all(dir.join("blobs"))?;
        let file = dir.join("declined.db");
        check_journal(&file)?;
        let conn = Connection::open(file)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store { conn, sealer, dir: dir.to_path_buf(), depth: Default::default(), failed: Default::default(), doomed: Default::default(), #[cfg(test)] broken: Default::default() })
    }

    /// Base vide en mémoire : remplace la vraie pour que ses fichiers puissent être effacés.
    pub fn memory() -> Result<Self> {
        struct Blank;
        impl Sealer for Blank {
            fn seal(&self, _: &str, _: &[u8], _: &[u8]) -> Vec<u8> {
                Vec::new()
            }
            fn open(&self, _: &str, _: &[u8], _: &[u8]) -> Option<Vec<u8>> {
                None
            }
            fn index(&self, _: &str, _: &[u8]) -> [u8; 32] {
                [0; 32]
            }
        }
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store { conn, sealer: std::sync::Arc::new(Blank), dir: std::env::temp_dir().join("declined-vide"), depth: Default::default(), failed: Default::default(), doomed: Default::default(), #[cfg(test)] broken: Default::default() })
    }

    /// Essais : octets en clair d'une valeur, pour y chercher ce qui ne devrait pas y être.
    #[cfg(test)]
    pub fn raw(&self, key: &str) -> Option<Vec<u8>> {
        let s: Vec<u8> = self.conn.query_row("SELECT v FROM kv WHERE k = ?1", [key], |r| r.get(0)).optional().unwrap()?;
        self.sealer.open("kv", key.as_bytes(), &s)
    }

    /// Essais : octets en clair de tous les enregistrements d'un genre.
    #[cfg(test)]
    pub fn raw_records(&self, kind: &str) -> Vec<Vec<u8>> {
        let mut stmt = self.conn.prepare("SELECT v FROM records WHERE kind = ?1").unwrap();
        let rows: Vec<Vec<u8>> = stmt.query_map([kind], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        rows.iter()
            .map(|raw| {
                let (i, s) = Self::split(raw).unwrap();
                let id: String = self.unseal("record-id", kind, i).unwrap();
                self.sealer.open("record", format!("{kind}/{id}").as_bytes(), s).unwrap()
            })
            .collect()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn ix(&self, what: &str, v: &str) -> [u8; 32] {
        self.sealer.index(what, v.as_bytes())
    }

    fn seal<T: Serialize + ?Sized>(&self, purpose: &str, row: &str, v: &T) -> Result<Vec<u8>> {
        Ok(self.sealer.seal(purpose, row.as_bytes(), &postcard::to_allocvec(v)?))
    }

    fn unseal<T: DeserializeOwned>(&self, purpose: &str, row: &str, sealed: &[u8]) -> Result<T> {
        let bytes = self.sealer.open(purpose, row.as_bytes(), sealed).ok_or(StoreError::Open)?;
        Ok(postcard::from_bytes(&bytes)?)
    }

    /// Ouvre un bloc d'écritures (imbricable) : rien n'est visible sur le disque avant `commit`.
    pub fn begin(&self) -> Result<()> {
        if self.depth.get() == 0 {
            self.conn.execute_batch("BEGIN IMMEDIATE")?;
        }
        self.depth.set(self.depth.get() + 1);
        Ok(())
    }

    pub fn commit(&self) -> Result<()> {
        self.depth.set(self.depth.get().saturating_sub(1));
        if self.depth.get() == 0 {
            self.conn.execute_batch("COMMIT")?;
            if self.doomed.replace(false) {
                self.sweep_blobs();
            }
        }
        Ok(())
    }

    /// Repère dans le bloc ouvert, pour annuler la suite sans perdre ce qui précède.
    pub fn savepoint(&self) -> Result<()> {
        Ok(self.conn.execute_batch("SAVEPOINT message")?)
    }

    /// Revient au repère. À n'appeler que du niveau qui l'a posé (une panique a pu laisser des
    /// blocs imbriqués ouverts).
    pub fn rollback_to_savepoint(&self) -> Result<()> {
        self.conn.execute_batch("ROLLBACK TO message")?;
        self.depth.set(1);
        Ok(())
    }

    /// Annule tout le bloc. Un disque plein a pu le faire déjà : l'échec ne dit rien.
    pub fn abort(&self) {
        let _ = self.conn.execute_batch("ROLLBACK");
        self.depth.set(0);
        self.doomed.set(false);
    }

    pub fn in_block(&self) -> bool {
        self.depth.get() > 0
    }

    /// Une écriture a-t-elle échoué depuis la dernière question ?
    pub fn take_failure(&self) -> bool {
        self.failed.replace(false)
    }

    fn write(&self, r: rusqlite::Result<usize>) -> Result<usize> {
        #[cfg(test)]
        let r = if self.broken.get() { Err(rusqlite::Error::InvalidQuery) } else { r };
        if r.is_err() {
            self.failed.set(true);
        }
        Ok(r?)
    }

    /// Regroupe plusieurs écritures (bien plus rapide).
    pub fn batch<R>(&self, f: impl FnOnce(&Self) -> Result<R>) -> Result<R> {
        self.begin()?;
        let r = f(self);
        self.commit()?;
        r
    }

    // ---- clé/valeur (profil, réglages, identité… : noms fixes, sans information)

    pub fn put<T: Serialize + ?Sized>(&self, key: &str, v: &T) -> Result<()> {
        let s = self.seal("kv", key, v)?;
        self.write(self.conn.execute(
            "INSERT INTO kv(k, v) VALUES (?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v",
            params![key, s],
        ))?;
        Ok(())
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let row: Option<Vec<u8>> = self.conn.query_row("SELECT v FROM kv WHERE k = ?1", [key], |r| r.get(0)).optional()?;
        row.map(|s| self.unseal("kv", key, &s)).transpose()
    }

    // ---- enregistrements typés (contacts, sessions, MP, invitations, baux…)

    pub fn put_record<T: Serialize + ?Sized>(&self, kind: &str, id: &str, v: &T) -> Result<()> {
        let s = self.seal("record", &format!("{kind}/{id}"), &(id, v))?;
        // L'identifiant réel est scellé avec la valeur ; `idv` lie la ligne à son index.
        self.write(self.conn.execute(
            "INSERT INTO records(kind, id, v) VALUES (?1, ?2, ?3) ON CONFLICT(kind, id) DO UPDATE SET v = excluded.v",
            params![kind, self.ix(kind, id), [self.seal("record-id", kind, id)?, s].iter().fold(Vec::new(), |mut a, p| {
                a.extend_from_slice(&(p.len() as u32).to_le_bytes());
                a.extend_from_slice(p);
                a
            })],
        ))?;
        Ok(())
    }

    fn split(raw: &[u8]) -> Result<(&[u8], &[u8])> {
        let take = |b: &[u8]| -> Option<usize> { Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize) };
        let n = take(raw).ok_or(StoreError::Open)?;
        let id = raw.get(4..4 + n).ok_or(StoreError::Open)?;
        let rest = &raw[4 + n..];
        let m = take(rest).ok_or(StoreError::Open)?;
        Ok((id, rest.get(4..4 + m).ok_or(StoreError::Open)?))
    }

    pub fn get_record<T: DeserializeOwned>(&self, kind: &str, id: &str) -> Result<Option<T>> {
        let row: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT v FROM records WHERE kind = ?1 AND id = ?2", params![kind, self.ix(kind, id)], |r| r.get(0))
            .optional()?;
        let Some(raw) = row else { return Ok(None) };
        let (_, s) = Self::split(&raw)?;
        let (_, v): (String, T) = self.unseal("record", &format!("{kind}/{id}"), s)?;
        Ok(Some(v))
    }

    pub fn list_records<T: DeserializeOwned>(&self, kind: &str) -> Result<Vec<(String, T)>> {
        let mut stmt = self.conn.prepare_cached("SELECT v FROM records WHERE kind = ?1")?;
        let rows = stmt.query_map([kind], |r| r.get::<_, Vec<u8>>(0))?;
        let mut out = Vec::new();
        for raw in rows {
            let raw = raw?;
            let (i, s) = Self::split(&raw)?;
            let id: String = self.unseal("record-id", kind, i)?;
            out.push(self.unseal("record", &format!("{kind}/{id}"), s)?);
        }
        Ok(out)
    }

    pub fn delete_record(&self, kind: &str, id: &str) -> Result<()> {
        self.write(self.conn.execute("DELETE FROM records WHERE kind = ?1 AND id = ?2", params![kind, self.ix(kind, id)]))?;
        Ok(())
    }

    // ---- journaux de serveurs

    pub fn append_server_op<T: Serialize>(&self, server: &str, op_id: &str, op: &T) -> Result<()> {
        let s = self.seal("server_op", &format!("{server}/{op_id}"), op)?;
        self.write(self.conn.execute(
            "INSERT OR IGNORE INTO server_ops(server, op_id, v) VALUES (?1, ?2, ?3)",
            params![self.ix("server", server), op_id, s],
        ))?;
        Ok(())
    }

    pub fn load_server_ops<T: DeserializeOwned>(&self, server: &str) -> Result<Vec<T>> {
        let mut stmt = self.conn.prepare_cached("SELECT op_id, v FROM server_ops WHERE server = ?1")?;
        let rows = stmt.query_map([self.ix("server", server)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (op_id, s) = row?;
            out.push(self.unseal("server_op", &format!("{server}/{op_id}"), &s)?);
        }
        Ok(out)
    }

    pub fn delete_server(&self, server: &str) -> Result<()> {
        self.write(self.conn.execute("DELETE FROM server_ops WHERE server = ?1", [self.ix("server", server)]))?;
        Ok(())
    }

    // ---- journaux de messages
    //
    // `payload` est déjà scellé par la clé de bail de l'auteur quand l'auteur n'est pas moi :
    // si le bail expire ou est révoqué, la clé disparaît et ces lignes deviennent illisibles.

    pub fn append_channel_op(&self, chan: &str, op_id: &str, author: &str, lease: Option<&str>, payload: &[u8]) -> Result<()> {
        let s = self.seal("channel_op", &format!("{chan}/{op_id}"), &(lease, payload))?;
        self.write(self.conn.execute(
            "INSERT OR REPLACE INTO channel_ops(chan, op_id, author, lease, v) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![self.ix("chan", chan), op_id, self.ix("user", author), lease.map(|l| self.ix("lease", l)), s],
        ))?;
        Ok(())
    }

    fn op_row(&self, chan: &str, op_id: String, s: &[u8]) -> Result<OpRow> {
        let (lease, payload) = self.unseal("channel_op", &format!("{chan}/{op_id}"), s)?;
        Ok(OpRow { op_id, lease, payload })
    }

    pub fn load_channel_ops(&self, chan: &str) -> Result<Vec<OpRow>> {
        let mut stmt = self.conn.prepare_cached("SELECT op_id, v FROM channel_ops WHERE chan = ?1")?;
        let rows = stmt.query_map([self.ix("chan", chan)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (op_id, s) = row?;
            out.push(self.op_row(chan, op_id, &s)?);
        }
        Ok(out)
    }

    pub fn load_channel_op(&self, chan: &str, op_id: &str) -> Result<Option<OpRow>> {
        let row: Option<Vec<u8>> = self
            .conn
            .prepare_cached("SELECT v FROM channel_ops WHERE chan = ?1 AND op_id = ?2")?
            .query_row(params![self.ix("chan", chan), op_id], |r| r.get(0))
            .optional()?;
        row.map(|s| self.op_row(chan, op_id.to_string(), &s)).transpose()
    }

    pub fn delete_channel_op(&self, chan: &str, op_id: &str) -> Result<()> {
        self.write(self.conn.execute("DELETE FROM channel_ops WHERE chan = ?1 AND op_id = ?2", params![self.ix("chan", chan), op_id]))?;
        Ok(())
    }

    pub fn delete_channel(&self, chan: &str) -> Result<()> {
        self.write(self.conn.execute("DELETE FROM channel_ops WHERE chan = ?1", [self.ix("chan", chan)]))?;
        Ok(())
    }

    /// Bail expiré ou révoqué : tout ce qui était scellé par lui disparaît.
    pub fn delete_by_lease(&self, lease: &str) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM channel_ops WHERE lease = ?1", [self.ix("lease", lease)])?)
    }

    // ---- fichiers

    pub fn blob_path(&self, blob_id: &str) -> PathBuf {
        blob_path(&self.dir, blob_id)
    }

    /// Dans un bloc, le fichier n'est que condamné : si le bloc est annulé, le message revient, et son fichier
    /// doit encore être là. La liste est écrite avec le bloc : une coupure juste après ne l'oublie pas.
    pub fn delete_blob(&self, blob_id: &str) {
        if self.in_block() {
            if self.put_record("doomed", blob_id, &()).is_ok() {
                self.doomed.set(true);
            }
            return;
        }
        let p = self.blob_path(blob_id);
        if p.exists() {
            let _ = overwrite_then_remove(&p);
        }
    }

    /// Efface les fichiers condamnés. Un fichier encore ouvert ailleurs reste sur la liste, pour la prochaine fois.
    pub fn sweep_blobs(&self) {
        for (id, ()) in self.list_records("doomed").unwrap_or_default() {
            let p = self.blob_path(&id);
            // Apporté de nouveau entre-temps : ce n'est plus le même.
            let back = self.conn.query_row("SELECT 1 FROM records WHERE kind = 'file' AND id = ?1", [self.ix("file", &id)], |_| Ok(())).optional().ok().flatten().is_some();
            if back || !p.exists() || overwrite_then_remove(&p).is_ok() {
                let _ = self.delete_record("doomed", &id);
            }
        }
    }

    /// Vide le journal de la base : les lignes supprimées (déjà écrasées par secure_delete) n'y
    /// traînent plus.
    pub fn flush_deleted(&self) -> Result<()> {
        if self.depth.get() == 0 {
            self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        }
        Ok(())
    }

    /// Réduit la place prise par les lignes supprimées (déjà écrasées par secure_delete).
    pub fn compact(&self) -> Result<()> {
        if self.depth.get() == 0 {
            self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
        }
        Ok(())
    }
}

pub fn blob_path(dir: &Path, blob_id: &str) -> PathBuf {
    let safe: String = blob_id.chars().filter(|c| c.is_ascii_alphanumeric()).take(80).collect();
    dir.join("blobs").join(safe)
}

/// Bouton panique : efface tout le dossier de données. On écrase d'abord le contenu des
/// fichiers (utile sur disque dur ; sur SSD, c'est le chiffrement qui protège : l'en-tête du
/// coffre, écrasé en premier, contient la seule copie de la clé maîtresse).
pub fn wipe_dir(dir: &Path) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    let mut files = Vec::new();
    walk(dir, &mut files)?;
    files.sort_by_key(|p| (p.extension().is_none_or(|e| e != "header"), std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)));
    let mut left = Vec::new();
    for mut f in files {
        // L'en-tête change de nom avant d'être écrasé : une coupure en plein milieu ne laisse jamais un
        // coffre « verrouillé » mais illisible.
        if f.extension().is_some_and(|e| e == "header") {
            let gone = f.with_extension("gone");
            if std::fs::rename(&f, &gone).is_ok() {
                f = gone;
            }
        }
        if overwrite_then_remove(&f).is_err() {
            left.push(f);
        }
    }
    // Un fichier encore ouvert (journal SQLite) peut résister un instant.
    for _ in 0..20 {
        left.retain(|f| f.exists() && std::fs::remove_file(f).is_err());
        if left.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = std::fs::remove_dir_all(dir);
    if left.is_empty() { Ok(()) } else { Err(std::io::Error::other("fichiers encore ouverts")) }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() { walk(&p, out)? } else { out.push(p) }
    }
    Ok(())
}

/// Écrase au plus les 64 premiers Mio : au-delà, le contenu est de toute façon chiffré avec une
/// clé déjà détruite, et la rapidité compte.
pub fn overwrite_then_remove(p: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let len = std::fs::metadata(p)?.len().min(64 << 20);
    {
        let mut f = std::fs::OpenOptions::new().write(true).open(p)?;
        let mut buf = vec![0u8; 1 << 16];
        let mut left = len;
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            rand::fill(&mut buf[..n]);
            f.write_all(&buf[..n])?;
            left -= n as u64;
        }
        f.sync_all()?;
    }
    std::fs::remove_file(p)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    #[test]
    fn a_foreign_journal_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let (db, wal) = (d.path().join("declined.db"), d.path().join("declined.db-wal"));
        assert!(check_journal(&db).is_ok(), "rien encore");
        let mut head = vec![0u8; 100];
        head[16..18].copy_from_slice(&4096u16.to_be_bytes());
        std::fs::write(&db, &head).unwrap();
        for (n, ok) in [(4096u32, true), (512, false), (65536, false)] {
            let mut w = vec![0u8; 32];
            w[8..12].copy_from_slice(&n.to_be_bytes());
            std::fs::write(&wal, w).unwrap();
            assert_eq!(check_journal(&db).is_ok(), ok, "pages de {n}");
        }
        // Une vraie base et son vrai journal encore plein : elle se rouvre.
        let real = d.path().join("vraie.db");
        let c = Connection::open(&real).unwrap();
        c.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE t (x); INSERT INTO t VALUES (1);").unwrap();
        assert!(std::fs::metadata(d.path().join("vraie.db-wal")).unwrap().len() > 32 && check_journal(&real).is_ok());
    }

    use declined_crypto::vault::{KdfParams, Vault};

    use super::*;

    fn vault() -> Arc<Vault> {
        Arc::new(Vault::create_with_params("mot de passe", KdfParams::MINIMUM).unwrap().0)
    }

    #[test]
    fn values_are_bound_to_their_row() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(dir.path(), vault()).unwrap();
        s.put("profile", &("Alice".to_string(), 3u32)).unwrap();
        let v: (String, u32) = s.get("profile").unwrap().unwrap();
        assert_eq!(v.0, "Alice");
        // Déplacer une valeur scellée vers une autre ligne doit échouer.
        s.conn.execute("INSERT INTO kv(k, v) SELECT 'other', v FROM kv WHERE k = 'profile'", []).unwrap();
        assert!(s.get::<(String, u32)>("other").is_err());
    }

    /// Suppression annulée : le fichier est encore là. Validée : il part, même si l'appli s'arrête juste après.
    #[test]
    fn a_cancelled_deletion_keeps_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault();
        let s = Store::open(dir.path(), v.clone()).unwrap();
        let p = s.blob_path("aa");
        std::fs::write(&p, b"photo").unwrap();
        s.begin().unwrap();
        s.delete_blob("aa");
        s.abort();
        assert_eq!(std::fs::read(&p).unwrap(), b"photo");
        s.begin().unwrap();
        s.savepoint().unwrap();
        s.delete_blob("aa");
        s.rollback_to_savepoint().unwrap();
        s.commit().unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"photo");
        s.begin().unwrap();
        s.delete_blob("aa");
        assert!(p.exists(), "pas avant la validation");
        s.commit().unwrap();
        assert!(!p.exists());
        // Coupure entre la validation et l'effacement : la liste est sur le disque.
        std::fs::write(&p, b"photo").unwrap();
        s.put_record("doomed", "aa", &()).unwrap();
        drop(s);
        let s = Store::open(dir.path(), v).unwrap();
        s.sweep_blobs();
        assert!(!p.exists() && s.list_records::<()>("doomed").unwrap().is_empty());
    }

    #[test]
    fn records_roundtrip_and_wrong_key_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        {
            let s = Store::open(dir.path(), vault()).unwrap();
            s.put_record("contact", "u1", &"Bob".to_string()).unwrap();
            s.put_record("contact", "u2", &"Zoé".to_string()).unwrap();
            let mut l = s.list_records::<String>("contact").unwrap();
            l.sort();
            assert_eq!(l, vec![("u1".into(), "Bob".into()), ("u2".into(), "Zoé".into())]);
            s.delete_record("contact", "u2").unwrap();
            assert!(s.get_record::<String>("contact", "u2").unwrap().is_none());
        }
        let s = Store::open(dir.path(), vault()).unwrap(); // autre coffre
        assert!(s.list_records::<String>("contact").is_err());
    }

    #[test]
    fn nothing_readable_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(dir.path(), vault()).unwrap();
        s.put_record("contact", "identifiant-de-bob", &"Bob Martin".to_string()).unwrap();
        s.append_channel_op("salon-prive", "op1", "identifiant-de-bob", Some("bail-1"), b"message secret").unwrap();
        s.compact().unwrap();
        let mut files = Vec::new();
        walk(dir.path(), &mut files).unwrap();
        let all: Vec<u8> = files.iter().flat_map(|f| std::fs::read(f).unwrap_or_default()).collect();
        for needle in ["identifiant-de-bob", "Bob Martin", "message secret", "salon-prive", "bail-1"] {
            assert!(!all.windows(needle.len()).any(|w| w == needle.as_bytes()), "« {needle} » lisible sur le disque");
        }
    }

    #[test]
    fn channel_ops_and_leases() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(dir.path(), vault()).unwrap();
        s.append_channel_op("c", "o1", "alice", Some("L1"), b"a").unwrap();
        s.append_channel_op("c", "o2", "bob", Some("L2"), b"b").unwrap();
        s.append_channel_op("d", "o3", "bob", Some("L2"), b"c").unwrap();
        assert_eq!(s.load_channel_ops("c").unwrap().len(), 2);
        assert_eq!(s.load_channel_op("c", "o1").unwrap().unwrap().payload, b"a");
        assert_eq!(s.delete_by_lease("L2").unwrap(), 2);
        assert_eq!(s.load_channel_ops("c").unwrap().len(), 1);
    }

    #[test]
    fn wipe_removes_everything() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        {
            let s = Store::open(&data, vault()).unwrap();
            s.put("x", &1u8).unwrap();
            std::fs::write(s.blob_path("abc"), vec![1u8; 100_000]).unwrap();
        }
        wipe_dir(&data).unwrap();
        assert!(!data.exists());
    }
}
