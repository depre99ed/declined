//! Fichiers de toute taille : chiffrés par blocs de 1 Mio, jamais chargés en entier.
//!
//! - Jusqu'à 512 Mo, une copie chiffrée est gardée (elle survit au déplacement de l'original).
//! - Au-delà, on relit l'original à la demande ; un bloc dont l'empreinte a changé n'est jamais
//!   envoyé (rechiffrer un contenu différent avec la même clé serait une faute grave).
//! - Tout détenteur du fichier peut le servir à quelqu'un qui a le message (reprise au bloc près).

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use declined_crypto::file::{chunk_count, chunk_hash, file_root, SEALED_CHUNK_SIZE};
use declined_crypto::{ct_eq, kdf, FileDecryptor, FileEncryptor, FileKey, CHUNK_SIZE};
use declined_proto::wire::*;
use declined_proto::{decode, encode, ALPN_FILE};
use iroh::endpoint::Connection;
use serde::{Deserialize, Serialize};

use super::state::*;
use super::{images, Engine};
use crate::channel_log::{AttachmentMeta, VoiceMeta, MAX_PEAKS, MAX_VOICE_MS, MAX_VOICE_SIZE};
use crate::disk;
use crate::model::*;
use crate::net;
use crate::store::blob_path;

const COPY_LIMIT: u64 = 512 << 20;
/// Au-delà, on ne remplit pas la boîte aux lettres de quelqu'un : le fichier attend sa connexion.
pub const MAILBOX_FILE_LIMIT: u64 = 1 << 30;
/// Types affichés dans l'appli : aucun ne peut contenir de script.
pub(crate) const SHOWN: [&str; 14] = [
    "image/png", "image/jpeg", "image/gif", "image/webp", "video/mp4", "video/webm", "video/quicktime", "audio/mpeg", "audio/ogg", "audio/wav", "audio/flac", "audio/mp4",
    "audio/webm", "audio/x-wav",
];
const FILE_ACCESS: &str = "file-access";
/// Connexion comptée (données mobiles). Sur téléphone, supposée comptée tant que le système n'a rien dit.
pub static METERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(cfg!(target_os = "android"));

#[derive(Clone, Serialize, Deserialize)]
pub struct FileRec {
    pub name: String,
    pub size: u64,
    pub mime: String,
    pub root: [u8; 32],
    pub key: [u8; 32],
    pub thumb: Option<Vec<u8>>,
    pub author: Uid,
    pub chan: String,
    /// Message qui l'a apporté : lui seul peut le faire disparaître.
    pub msg: String,
    /// Zones de l'original à effacer à la lecture (lieu, dates… d'une vidéo).
    pub blank: Vec<(u64, u64, bool)>,
    /// Original à relire (gros fichiers envoyés par moi) ; sinon le blob chiffré.
    pub path: Option<PathBuf>,
    pub hashes: Vec<[u8; 32]>,
    /// Blocs déjà reçus.
    pub have: u64,
    pub mailbox: Option<([u8; 16], u64)>,
}

impl FileRec {
    pub fn complete(&self) -> bool {
        self.have == chunk_count(self.size)
    }
    fn key(&self) -> Res<FileKey> {
        Ok(FileKey::from_bytes(&self.key)?)
    }
}

/// Le numéro d'un fichier dépend de son auteur et de sa clé (tirée au hasard) : personne d'autre
/// ne peut annoncer un fichier sous le même numéro.
pub fn id_for(author: &str, key: &[u8; 32]) -> String {
    hex::encode(&kdf::mac(key, "file-id", author.as_bytes())[..16])
}

fn file_id(id: &str) -> Res<[u8; 16]> {
    if !crate::ids::valid_hex(id, 32) {
        return Err("identifiant de fichier".into());
    }
    hex::decode(id).ok().and_then(|b| b.try_into().ok()).ok_or("identifiant de fichier".into())
}

/// Bloc scellé n° `i`, depuis la copie chiffrée ou l'original.
fn sealed_chunk(dir: &Path, id: &str, r: &FileRec, i: u64) -> Res<Vec<u8>> {
    let last = i + 1 == chunk_count(r.size);
    let out = match &r.path {
        None => {
            let mut f = std::fs::File::open(blob_path(dir, id))?;
            f.seek(SeekFrom::Start(i * SEALED_CHUNK_SIZE as u64))?;
            let mut b = Vec::with_capacity(SEALED_CHUNK_SIZE);
            f.take(SEALED_CHUNK_SIZE as u64).read_to_end(&mut b)?;
            b
        }
        Some(p) => {
            let mut f = std::fs::File::open(p)?;
            f.seek(SeekFrom::Start(i * CHUNK_SIZE as u64))?;
            let mut b = Vec::with_capacity(CHUNK_SIZE);
            f.take(CHUNK_SIZE as u64).read_to_end(&mut b)?;
            images::blank(&r.blank, i * CHUNK_SIZE as u64, &mut b);
            FileEncryptor::new(&r.key()?, file_id(id)?).seal_chunk(i, &b, last)?
        }
    };
    match r.hashes.get(i as usize) {
        Some(h) if ct_eq(h, &chunk_hash(&out)) => Ok(out),
        _ => Err("Le fichier d'origine a changé ou n'est plus lisible.".into()),
    }
}

/// Bloc en clair n° `i`.
fn plain_chunk(dir: &Path, id: &str, r: &FileRec, i: u64) -> Res<Vec<u8>> {
    let last = i + 1 == chunk_count(r.size);
    let s = sealed_chunk(dir, id, r, i)?;
    Ok(FileDecryptor::new(&r.key()?, file_id(id)?).open_chunk(i, &s, last)?)
}

/// Fichier reçu de l'extérieur, le temps de le recevoir en entier : jamais en clair sur le disque, jamais entier
/// en mémoire. Sa clé n'existe qu'ici : interrompu ou oublié, il est illisible. Effacé dès qu'il ne sert plus.
pub struct Incoming {
    path: PathBuf,
    key: FileKey,
    id: [u8; 16],
    out: Option<std::fs::File>,
    /// Dernier bloc, pas encore écrit : lui seul sait s'il est le dernier.
    tail: Vec<u8>,
    size: u64,
    blocks: u64,
}

pub const INCOMING: &str = "arrivee-";

impl Incoming {
    pub fn new(dir: &Path) -> Res<Incoming> {
        let id: [u8; 16] = declined_crypto::random_id();
        let path = dir.join(format!("{INCOMING}{}", hex::encode(id)));
        let out = Some(std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?);
        Ok(Incoming { path, key: FileKey::generate(), id, out, tail: Vec::new(), size: 0, blocks: 0 })
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn write(&mut self, mut data: &[u8]) -> Res<()> {
        while !data.is_empty() {
            if self.tail.len() == CHUNK_SIZE {
                self.flush(false)?;
            }
            let n = data.len().min(CHUNK_SIZE - self.tail.len());
            self.tail.extend_from_slice(&data[..n]);
            self.size += n as u64;
            data = &data[n..];
        }
        Ok(())
    }

    fn flush(&mut self, last: bool) -> Res<()> {
        let s = FileEncryptor::new(&self.key, self.id).seal_chunk(self.blocks, &self.tail, last)?;
        self.out.as_mut().ok_or(Fail::from("fichier fermé"))?.write_all(&s)?;
        self.blocks += 1;
        self.tail.clear();
        Ok(())
    }

    /// Tout est arrivé.
    pub fn finish(&mut self) -> Res<()> {
        self.flush(true)?;
        self.out = None;
        Ok(())
    }

    fn reader(&self) -> Res<IncomingReader<'_>> {
        Ok(IncomingReader { of: self, file: std::fs::File::open(&self.path)?, at: 0, block: None })
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        self.out = None;
        let _ = std::fs::remove_file(&self.path);
    }
}

struct IncomingReader<'a> {
    of: &'a Incoming,
    file: std::fs::File,
    at: u64,
    block: Option<(u64, Vec<u8>)>,
}

impl Read for IncomingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.of.size || buf.is_empty() {
            return Ok(0);
        }
        let (i, skip) = (self.at / CHUNK_SIZE as u64, (self.at % CHUNK_SIZE as u64) as usize);
        if self.block.as_ref().is_none_or(|(n, _)| *n != i) {
            let mut s = Vec::with_capacity(SEALED_CHUNK_SIZE);
            self.file.seek(SeekFrom::Start(i * SEALED_CHUNK_SIZE as u64))?;
            Read::by_ref(&mut self.file).take(SEALED_CHUNK_SIZE as u64).read_to_end(&mut s)?;
            let b = FileDecryptor::new(&self.of.key, self.of.id).open_chunk(i, &s, i + 1 == self.of.blocks).map_err(std::io::Error::other)?;
            self.block = Some((i, b));
        }
        let b = &self.block.as_ref().expect("lu").1[skip..];
        let n = b.len().min(buf.len());
        buf[..n].copy_from_slice(&b[..n]);
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for IncomingReader<'_> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.of.size.checked_add_signed(d),
            SeekFrom::Current(d) => self.at.checked_add_signed(d),
        };
        self.at = at.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        Ok(self.at)
    }
}

trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

/// D'où vient un fichier à envoyer.
enum Source<'a> {
    Path(PathBuf),
    Incoming(&'a Incoming),
}

impl Source<'_> {
    fn len(&self) -> Res<u64> {
        match self {
            Source::Path(p) => Ok(disk::len(p)?),
            Source::Incoming(i) => Ok(i.size),
        }
    }
    fn open(&self) -> Res<Box<dyn ReadSeek + '_>> {
        Ok(match self {
            Source::Path(p) => Box::new(disk::open(p)?),
            Source::Incoming(i) => Box::new(i.reader()?),
        })
    }
    fn read(&self) -> Res<Vec<u8>> {
        match self {
            Source::Path(p) => Ok(disk::read(p)?),
            Source::Incoming(i) => {
                let mut b = Vec::with_capacity(i.size as usize);
                i.reader()?.read_to_end(&mut b)?;
                Ok(b)
            }
        }
    }
    /// L'original à relire plus tard, au lieu d'en garder une copie chiffrée.
    fn original(&self) -> Option<PathBuf> {
        match self {
            Source::Path(p) if !disk::is_lent(p) => Some(p.clone()),
            _ => None,
        }
    }
}

/// Chiffre un fichier choisi par l'utilisateur. `bytes` : contenu déjà en mémoire (collé).
fn seal_file(dir: &Path, me: &str, name: &str, src: Result<PathBuf, Vec<u8>>, progress: impl Fn(f32), copy_limit: u64) -> Res<(String, FileRec, AttachmentMeta)> {
    seal_source(dir, me, name, src.map(Source::Path), progress, copy_limit)
}

fn seal_source(dir: &Path, me: &str, name: &str, src: Result<Source<'_>, Vec<u8>>, progress: impl Fn(f32), copy_limit: u64) -> Res<(String, FileRec, AttachmentMeta)> {
    let key = FileKey::generate();
    let id = id_for(me, key.expose());
    let mut dims = None;
    let mut head = Vec::new();
    // Une image passe en mémoire : on en retire les données cachées et on fait la vignette.
    let src = match src {
        Ok(p) => {
            let len = p.len()?;
            p.open()?.take(64).read_to_end(&mut head)?;
            if images::mime_of(&head).is_none() {
                Ok((p, len))
            } else if len <= MAX_IMAGE {
                Err(p.read()?)
            } else {
                // Envoyée telle quelle, elle dirait peut-être où et quand elle a été prise.
                return Err("Cette image est trop lourde pour en retirer le lieu et la date (256 Mo au plus). Réduis-la, ou mets-la dans un fichier ZIP si ces informations peuvent partir.".into());
            }
        }
        Err(b) => Err(b),
    };
    let src = match src {
        Ok(x) => Ok(x),
        Err(b) => {
            head = b[..b.len().min(64)].to_vec();
            if images::mime_of(&head).is_some() {
                let clean = images::strip(&b)?;
                dims = images::describe(&clean);
                Err(clean)
            } else {
                Err(b)
            }
        }
    };
    // Vidéo de téléphone : le lieu et les dates sont effacés à la lecture, bloc par bloc.
    let blank = match &src {
        Ok((p, len)) if head.get(4..8) == Some(b"ftyp") => images::mp4_private_ranges(&mut p.open()?, *len)?,
        Err(b) if head.get(4..8) == Some(b"ftyp") => images::mp4_private_ranges(&mut std::io::Cursor::new(b), b.len() as u64)?,
        _ => Vec::new(),
    };
    let (size, path) = match &src {
        Ok((p, len)) => (*len, if *len > copy_limit { p.original() } else { None }),
        Err(b) => (b.len() as u64, None),
    };
    let mut reader: Box<dyn Read + '_> = match &src {
        Ok((p, _)) => Box::new(p.open()?),
        Err(b) => Box::new(b.as_slice()),
    };
    let enc = FileEncryptor::new(&key, file_id(&id)?);
    let mut out = match path {
        None => Some(std::fs::File::create(blob_path(dir, &id))?),
        Some(_) => None,
    };
    let n = chunk_count(size);
    let mut hashes = Vec::with_capacity(n as usize);
    for i in 0..n {
        let want = (size - i * CHUNK_SIZE as u64).min(CHUNK_SIZE as u64);
        let mut b = Vec::with_capacity(want as usize);
        reader.by_ref().take(want).read_to_end(&mut b)?;
        if b.len() as u64 != want {
            return Err("Le fichier a changé pendant la lecture.".into());
        }
        images::blank(&blank, i * CHUNK_SIZE as u64, &mut b);
        let s = enc.seal_chunk(i, &b, i + 1 == n)?;
        hashes.push(chunk_hash(&s));
        if let Some(f) = &mut out {
            f.write_all(&s)?;
        }
        if n > 8 {
            progress((i + 1) as f32 / n as f32);
        }
    }
    let root = file_root(size, &hashes);
    let (width, height, thumbnail) = match dims {
        Some((w, h, t)) => (Some(w), Some(h), Some(t)),
        None => (None, None, None),
    };
    let name: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    let mime = images::guess_mime(&name, &head);
    let meta = AttachmentMeta { id: id.clone(), name: name.clone(), size, mime: mime.clone(), width, height, duration_ms: None, root, file_key: *key.expose(), thumbnail: thumbnail.clone(), voice: None };
    let rec = FileRec { name, size, mime, root, key: *key.expose(), thumb: thumbnail, author: String::new(), chan: String::new(), msg: String::new(), blank, path, hashes, have: n, mailbox: None };
    Ok((id, rec, meta))
}

impl State {
    pub fn file(&self, id: &str) -> Option<FileRec> {
        self.store.get_record("file", id).ok().flatten()
    }

    /// Entier et, à ce qu'on sait, toujours lisible.
    pub fn ready(&self, id: &str) -> Option<FileRec> {
        self.file(id).filter(|r| r.complete() && !self.lost.contains_key(id))
    }

    /// À télécharger maintenant, dans l'ordre : d'abord ce qu'on vient de demander.
    pub fn next_files(&mut self) -> Vec<String> {
        self.first_files.retain(|i| self.wanted_files.contains(i));
        let first = self.first_files.iter().cloned();
        first.chain(self.wanted_files.iter().filter(|i| !self.first_files.contains(i)).cloned()).collect()
    }

    /// La source ne se lit plus : ne plus l'annoncer comme disponible. Si elle revient (disque rebranché), ou si
    /// quelqu'un d'autre l'a, un nouveau téléchargement la retrouve.
    fn mark_lost(&mut self, id: &str, chunk: u64) {
        let Some(r) = self.ready(id) else {
            if let Some(l) = self.lost.get_mut(id) {
                l.insert(chunk);
            }
            return;
        };
        tracing::info!("fichier {id} : source illisible");
        self.lost.insert(id.into(), [chunk].into());
        self.set_progress(id, TransferState::Failed, 0.0);
        self.redraw_file(id);
        if r.path.is_some() {
            self.toast("warning", format!("« {} » a été déplacé, modifié ou supprimé de ce disque : Declined ne peut plus l'envoyer.", r.name));
        }
    }

    /// Place prise ici par conversation. Un original gardé à sa place d'origine ne compte pas.
    pub fn storage(&self, all: &mut std::collections::BTreeMap<String, StorageUse>) {
        for (id, r) in self.store.list_records::<FileRec>("file").unwrap_or_default() {
            let bytes = std::fs::metadata(self.store.blob_path(&id)).map_or(0, |m| m.len());
            if bytes == 0 {
                continue;
            }
            let named = self.locate(&r.chan).is_some() && !self.is_hidden(&r.chan);
            let chan = if named { r.chan.clone() } else { String::new() };
            let u = all.entry(chan.clone()).or_insert_with(|| StorageUse { channel_id: chan, ..Default::default() });
            u.files += 1;
            u.bytes += bytes;
            if named && self.can_free(&r) {
                u.free_files += 1;
                u.free_bytes += bytes;
            }
        }
    }

    /// Mes propres envois restent : c'est chez moi que les autres viennent les chercher.
    fn can_free(&self, r: &FileRec) -> bool {
        r.author != self.me && r.complete()
    }

    /// Efface d'ici les fichiers reçus dans cette conversation ; les messages restent. Rend la place gagnée.
    pub fn free_storage(&mut self, chan: &str) -> u64 {
        if self.locate(chan).is_none() || self.is_hidden(chan) {
            return 0;
        }
        let mut freed = 0;
        for (id, r) in self.store.list_records::<FileRec>("file").unwrap_or_default() {
            if r.chan != chan || !self.can_free(&r) {
                continue;
            }
            let size = std::fs::metadata(self.store.blob_path(&id)).map_or(0, |m| m.len());
            // Noté avant d'effacer : une coupure entre les deux laisse un fichier en trop, jamais un message menteur.
            if self.try_save_file(&id, &FileRec { have: 0, hashes: Vec::new(), mailbox: None, ..r }).is_err() {
                break;
            }
            self.lost.remove(&id);
            self.store.delete_blob(&id);
            freed += size;
            self.choose_file(&id, false); // ne revient que si on le redemande
        }
        freed
    }

    /// À télécharger de soi-même, sauf si la personne l'a annulé.
    /// Ce fichier vient-il tout seul ? Jusqu'à la limite générale ; et, plus haut, pour la vidéo d'un ami, si la
    /// connexion n'est pas comptée (données mobiles).
    pub fn auto_takes(&self, r: &FileRec) -> bool {
        let under = |mb: u32| r.size <= (mb as u64) << 20;
        under(self.settings.auto_download_max_mb)
            || under(self.settings.auto_video_max_mb)
                && r.mime.starts_with("video/")
                && !METERED.load(std::sync::atomic::Ordering::Relaxed)
                && (r.author == self.me || self.contacts.get(&r.author).is_some_and(|c| c.rec.rel == Relationship::Friend))
    }

    /// Les fichiers qui viennent tout seuls et manquent encore (ouverture, retour du Wi-Fi).
    pub fn want_auto_files(&mut self) {
        for (id, r) in self.store.list_records::<FileRec>("file").unwrap_or_default() {
            if !r.complete() && self.auto_takes(&r) {
                self.want_file(&id);
            }
        }
    }

    fn want_file(&mut self, id: &str) {
        if !self.paused.contains(id) {
            self.wanted_files.insert(id.into());
            self.wake.notify_one();
        }
    }

    /// Demandé (`true`) ou annulé par la personne : retenu, même après un redémarrage.
    pub fn choose_file(&mut self, id: &str, on: bool) {
        if on {
            self.paused.remove(id);
            let _ = self.store.delete_record("paused", id);
            self.wanted_files.insert(id.into());
            if !self.first_files.iter().any(|i| i == id) {
                self.first_files.push_back(id.into());
            }
            self.wake.notify_one();
        } else {
            self.wanted_files.remove(id);
            if self.file(id).is_some_and(|r| !r.complete()) {
                self.paused.insert(id.into());
                let _ = self.store.put_record("paused", id, &());
            }
        }
        self.redraw_file(id);
    }

    fn save_file(&self, id: &str, r: &FileRec) {
        let _ = self.try_save_file(id, r);
    }

    /// À utiliser quand la suite dépend de cette écriture (« reçu », accusé au relais).
    fn try_save_file(&self, id: &str, r: &FileRec) -> Res<()> {
        self.store.put_record("file", id, r).map_err(|e| {
            tracing::error!("fichier : {e}");
            Fail::from(DISK)
        })
    }

    /// Pièce jointe vue dans un message : on la note, et on la télécharge si elle est petite.
    pub fn register_file(&mut self, a: &AttachmentMeta, author: &str, chan: &str, msg: &str) {
        if file_id(&a.id).is_err() {
            return;
        }
        if let Some(mut r) = self.file(&a.id) {
            // Le mien, préparé juste avant l'envoi : on le rattache à son message.
            if r.msg.is_empty() && r.author == author {
                r.msg = msg.into();
                self.save_file(&a.id, &r);
            }
            return;
        }
        let r = FileRec {
            name: a.name.chars().take(200).collect(),
            size: a.size,
            mime: a.mime.clone(),
            root: a.root,
            key: a.file_key,
            thumb: a.thumbnail.clone(),
            author: author.into(),
            chan: chan.into(),
            msg: msg.into(),
            blank: Vec::new(),
            path: None,
            hashes: Vec::new(),
            have: 0,
            mailbox: None,
        };
        self.save_file(&a.id, &r);
        // Écrit sur un autre de mes appareils : le principal le garde, il le servira à qui ne connaît que lui.
        let to_serve = self.account.is_some() && self.is_main() && author == self.me && a.size <= MAILBOX_FILE_LIMIT;
        if to_serve || self.auto_takes(&r) {
            self.want_file(&a.id);
        }
    }

    /// Un message disparaît : son fichier aussi, si c'est bien CE message qui l'avait apporté.
    pub fn forget_file_of(&mut self, id: &str, author: &str, msg: &str) {
        if self.file(id).is_some_and(|r| r.author == author && r.msg == msg) {
            self.forget_file(id);
        }
    }

    pub fn forget_file(&mut self, id: &str) {
        self.wanted_files.remove(id);
        self.progress.remove(id);
        self.lost.remove(id);
        self.store.delete_blob(id);
        if self.paused.remove(id) {
            let _ = self.store.delete_record("paused", id);
        }
        let _ = self.store.delete_record("file", id);
    }

    pub fn on_file_in_mailbox(&mut self, from: &str, file: &str, blob: [u8; 16], size: u64) {
        let Some(mut r) = self.file(file) else { return };
        if r.complete() || r.author != from || !(r.size + 16 * chunk_count(r.size)..=super::decoy::padme(r.size + 16 * chunk_count(r.size))).contains(&size) {
            return;
        }
        r.mailbox = Some((blob, size));
        self.save_file(file, &r);
        // Au-delà de la limite automatique, seulement si on l'a demandé.
        if self.auto_takes(&r) {
            self.want_file(file);
        }
    }

    pub fn view_attachment(&self, a: &AttachmentMeta, chan: &str, msg: &str) -> Attachment {
        let done = self.ready(&a.id).is_some();
        let (state, progress) = if done {
            (TransferState::Available, 1.0)
        } else {
            self.progress.get(&a.id).copied().unwrap_or((TransferState::WaitingPeer, 0.0))
        };
        let viewable = SHOWN.contains(&a.mime.as_str());
        let base = super::view::BLOB_BASE;
        let preview = if done && viewable {
            Some(BlobRef { id: a.id.clone(), url: format!("{base}/f/{}", a.id), mime: a.mime.clone(), width: a.width, height: a.height })
        } else {
            a.thumbnail.as_ref().map(|_| BlobRef { id: a.id.clone(), url: format!("{base}/t/{chan}/{msg}/{}", a.id), mime: "image/jpeg".into(), width: a.width, height: a.height })
        };
        let voice = a.voice.as_ref().map(|v| VoiceInfo { duration_ms: v.duration_ms, peaks: v.peaks.clone() });
        Attachment { id: a.id.clone(), name: a.name.clone(), size: a.size, mime: a.mime.clone(), width: a.width, height: a.height, duration_ms: a.duration_ms, state, progress, preview, paused: !done && self.paused.contains(&a.id), held: !done && !self.wanted_files.contains(&a.id), voice }
    }

    /// Un de mes fichiers, écrit sur un autre appareil, pas encore complet ici.
    pub fn awaits_own_file(&self, id: &str) -> bool {
        self.account.is_some() && self.file(id).is_some_and(|r| r.author == self.me && !r.complete() && r.size <= MAILBOX_FILE_LIMIT)
    }

    pub fn set_progress(&mut self, id: &str, state: TransferState, p: f32) {
        self.progress.insert(id.into(), (state, p));
        self.emit(CoreEvent::TransferProgress { attachment_id: id.into(), progress: p, state });
        if state == TransferState::Available {
            self.progress.remove(id);
            self.redraw_file(id); // l'aperçu devient disponible
        }
    }

    fn redraw_file(&mut self, id: &str) {
        let Some(r) = self.file(id) else { return };
        let msg = self.log(&r.chan).messages().find(|m| m.attachments.iter().any(|a| a.id == id)).map(|m| m.id.clone());
        if let Some(m) = msg {
            self.emit_message(&r.chan, &m, false);
        }
    }
}

/// Dit à Windows que ce fichier vient d'ailleurs, comme le font les navigateurs : il préviendra avant de lancer un
/// programme, et Office ouvrira un document en lecture protégée. Rien n'y dit d'où, ni de qui. Sans effet sur une clé
/// USB en FAT, qui ne sait pas garder cette marque : le fichier est enregistré quand même.
fn from_the_web(p: &Path) {
    #[cfg(windows)]
    {
        let mut mark = p.as_os_str().to_owned();
        mark.push(":Zone.Identifier");
        if let Err(e) = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n") {
            tracing::info!("marque « vient d'ailleurs » : {e}");
        }
    }
    #[cfg(not(windows))]
    let _ = p;
}

/// Écrit la copie à côté, puis la met en place d'un coup : une lecture ou un disque qui lâche en route ne laisse ni un
/// fragment, ni un trou à la place de l'ancien fichier. Un document d'Android n'a pas de « à côté » : on vérifie d'abord
/// que tout se lit.
fn write_copy(to: &Path, chunks: u64, mut chunk: impl FnMut(u64) -> Res<Vec<u8>>) -> Res<()> {
    if disk::is_lent(to) {
        for i in 0..chunks {
            chunk(i)?;
        }
        let mut f = disk::create(to)?;
        for i in 0..chunks {
            f.write_all(&chunk(i)?)?;
        }
        return Ok(f.sync_all()?);
    }
    let mut part = to.as_os_str().to_owned();
    part.push(format!(".{:08x}.declined-partiel", rand::random::<u32>()));
    let part = PathBuf::from(part);
    let r = (|| -> Res<()> {
        let mut f = std::fs::File::create(&part)?;
        for i in 0..chunks {
            f.write_all(&chunk(i)?)?;
        }
        f.sync_all()?;
        drop(f);
        from_the_web(&part);
        Ok(std::fs::rename(&part, to)?)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}

impl Engine {
    /// Prépare une pièce jointe à partir d'un chemin (ou d'un contenu collé, `staged:…`).
    pub async fn prepare_file(&self, path: &str) -> Res<(String, FileRec, AttachmentMeta)> {
        self.prepare(path, COPY_LIMIT).await
    }

    /// Fichier reçu par un webhook, arrivé en entier.
    pub async fn prepare_incoming(&self, name: String, file: Incoming) -> Res<(String, FileRec, AttachmentMeta)> {
        let dir = self.dir.clone();
        let me = self.st.lock().await.me.clone();
        tokio::task::spawn_blocking(move || seal_source(&dir, &me, &name, Ok(Source::Incoming(&file)), |_| {}, u64::MAX)).await.map_err(|e| Fail(e.to_string()))?
    }

    /// Pour une capsule : la copie chiffrée est gardée quelle que soit la taille, l'original peut
    /// disparaître avant la date.
    pub async fn prepare_copy(&self, path: &str) -> Res<(String, FileRec, AttachmentMeta)> {
        self.prepare(path, u64::MAX).await
    }

    async fn prepare(&self, path: &str, copy_limit: u64) -> Res<(String, FileRec, AttachmentMeta)> {
        let (name, src) = self.take_source(path)?;
        let dir = self.dir.clone();
        let me = self.st.lock().await.me.clone();
        tokio::task::spawn_blocking(move || seal_file(&dir, &me, &name, src, |_| {}, copy_limit)).await.map_err(|e| Fail(e.to_string()))?
    }

    /// Message vocal : le son enregistré par l'interface, encore en mémoire. Une fois réécrit, il ne
    /// contient plus que du son.
    pub async fn prepare_voice(&self, path: &str, mut v: VoiceMeta) -> Res<(String, FileRec, AttachmentMeta)> {
        let (_, src) = self.take_source(path)?;
        let raw = match src {
            Err(b) => b,
            Ok(p) if disk::len(&p)? > MAX_VOICE_SIZE => return Err("Ce message vocal est trop long : 10 minutes au plus.".into()),
            Ok(p) => disk::read(&p)?,
        };
        let (bytes, mime, name) = if raw.starts_with(b"OggS") {
            let (b, ms) = super::sounds::rewrite(&raw, MAX_VOICE_MS + 1_000)?;
            v.duration_ms = ms;
            (b, "audio/ogg", "message-vocal.ogg")
        } else if raw.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
            (raw, "audio/webm", "message-vocal.webm")
        } else {
            return Err("Ce n'est pas un enregistrement.".into());
        };
        v.duration_ms = v.duration_ms.clamp(1, MAX_VOICE_MS);
        v.peaks.truncate(MAX_PEAKS);
        let dir = self.dir.clone();
        let me = self.st.lock().await.me.clone();
        let (id, mut rec, mut meta) = tokio::task::spawn_blocking(move || seal_file(&dir, &me, name, Err(bytes), |_| {}, COPY_LIMIT)).await.map_err(|e| Fail(e.to_string()))??;
        (rec.mime, meta.mime) = (mime.into(), mime.into());
        meta.voice = Some(v);
        Ok((id, rec, meta))
    }

    /// Contenu désigné par un chemin choisi dans une boîte de dialogue, ou collé.
    pub fn take_source(&self, path: &str) -> Res<(String, Result<PathBuf, Vec<u8>>)> {
        if path.starts_with("staged:") {
            let (name, b) = self.staged.lock().unwrap().remove(path).ok_or(Fail::from("Ce contenu collé n'est plus disponible."))?;
            return Ok((name, Err(b)));
        }
        let p = PathBuf::from(path);
        self.paths.check(&p)?;
        if !disk::is_file(&p) {
            return Err("Ce fichier est introuvable (un dossier ne peut pas être envoyé).".into());
        }
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "fichier".into());
        Ok((name, Ok(p)))
    }

    /// Taille et aperçu d'un fichier choisi, avant l'envoi. Même contrôle que pour l'envoyer : l'interface
    /// ne peut rien apprendre d'un fichier que l'utilisateur n'a pas désigné.
    pub async fn describe_file(&self, path: &str) -> Res<FileInfo> {
        // Deux à la fois : une grande photo décodée occupe beaucoup de mémoire.
        static TURN: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
        let p = PathBuf::from(path);
        self.paths.check(&p)?;
        let _turn = TURN.acquire().await.map_err(|e| Fail(e.to_string()))?;
        tokio::task::spawn_blocking(move || {
            if !disk::is_file(&p) {
                return Err("Ce fichier est introuvable (un dossier ne peut pas être envoyé).".into());
            }
            let size = disk::len(&p)?;
            let mut head = Vec::new();
            disk::open(&p)?.take(64).read_to_end(&mut head)?;
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let image = images::mime_of(&head).is_some() && size <= 64 << 20;
            let small = if image { images::preview(&disk::read(&p)?) } else { disk::picture(&p, 640).and_then(|b| images::preview(&b)) };
            let preview = small.map(|b| format!("data:{};base64,{}", images::mime_of(&b).unwrap_or("image/jpeg"), data_encoding::BASE64.encode(&b)));
            Ok(FileInfo { size, mime: images::guess_mime(&name, &head), preview })
        })
        .await
        .map_err(|e| Fail(e.to_string()))?
    }

    /// Petite image lue depuis un chemin ou un contenu collé.
    pub async fn load_asset(&self, path: &str, w: u32, h: u32) -> Res<Vec<u8>> {
        let (_, src) = self.take_source(path)?;
        tokio::task::spawn_blocking(move || {
            let b = match src {
                Err(b) => b,
                Ok(p) if disk::len(&p)? > 64 << 20 => return Err("Image trop lourde.".into()),
                Ok(p) => disk::read(&p)?,
            };
            images::asset(&b, w, h)
        })
        .await
        .map_err(|e| Fail(e.to_string()))?
    }

    /// Avant d'envoyer un film : l'adresse où l'interface essaie de le lire. Seulement un fichier choisi
    /// depuis l'appli, d'un format qu'elle sait ensuite afficher ; un seul à la fois.
    pub fn preview_video(&self, path: &str) -> Res<String> {
        let p = PathBuf::from(path);
        self.paths.check(&p)?;
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mime = images::guess_mime(&name, &[]);
        let mime = SHOWN.iter().find(|m| **m == mime && m.starts_with("video/")).ok_or(Fail::from("Declined ne lit pas cette vidéo (les MKV et AVI ne passent pas) : choisis un MP4 (H.264), un WebM ou un MOV."))?;
        if !disk::is_file(&p) {
            return Err("Ce fichier est introuvable.".into());
        }
        let token = hex::encode(declined_crypto::random_id());
        *self.trial.lock().unwrap() = Some((token.clone(), p, mime));
        Ok(format!("{}/p/{token}", super::view::BLOB_BASE))
    }

    fn read_trial(&self, token: &str, range: Option<&str>) -> Res<crate::app::BlobStream> {
        use std::io::{Seek, SeekFrom};
        let (path, mime) = self.trial.lock().unwrap().as_ref().filter(|t| t.0 == token).map(|t| (t.1.clone(), t.2)).ok_or(Fail::from("absent"))?;
        let mut file = disk::open(&path)?;
        let size = file.metadata()?.len();
        let (start, end) = parse_range(range, size);
        if range.is_none() && end > WHOLE {
            return Err("trop gros pour être lu d'un coup".into());
        }
        // Plus court que demandé seulement pour une plage : sans elle, la réponse annonce le fichier entier.
        let end = if range.is_some() { end.min(start + (4 << 20)) } else { end };
        file.seek(SeekFrom::Start(start))?;
        let mut data = Vec::new();
        file.take(end - start).read_to_end(&mut data)?;
        Ok(crate::app::BlobStream { mime: mime.into(), total: size, start, data })
    }

    // ------------------------------------------------------------ servir

    pub async fn serve_files(self: std::sync::Arc<Self>, conn: Connection) {
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            let me = self.clone();
            tokio::spawn(async move {
                let Ok(req) = net::read_frame(&mut recv, 4096).await else { return };
                let Ok(req) = decode::<FileRequest>(&req) else { return };
                let rec = me.st.lock().await.ready(&req.file);
                let rec = rec.filter(|r| ct_eq(&kdf::mac(&r.key, FILE_ACCESS, req.file.as_bytes()), &req.proof));
                let Some(rec) = rec else {
                    let _ = net::write_frame(&mut send, &encode(&FileReply::NotFound).unwrap_or_default()).await;
                    let _ = send.finish();
                    return;
                };
                let (pad, calm) = {
                    let st = me.st.lock().await;
                    (st.settings.disguise_files, st.settings.voice_first.then(|| me.calm.clone()))
                };
                let head = encode(&FileReply::Found { chunk_hashes: rec.hashes.clone() }).unwrap_or_default();
                if net::write_frame(&mut send, &head).await.is_err() {
                    return;
                }
                let (n, mut told) = (chunk_count(rec.size), std::time::Instant::now());
                for i in req.from_chunk..n {
                    // L'interface sait ainsi qu'un envoi est en cours (elle ne verrouille pas au milieu).
                    if told.elapsed() > std::time::Duration::from_secs(5) {
                        told = std::time::Instant::now();
                        me.st.lock().await.emit(CoreEvent::TransferProgress { attachment_id: req.file.clone(), progress: i as f32 / n as f32, state: TransferState::Available });
                    }
                    let (dir, id, r) = (me.dir.clone(), req.file.clone(), rec.clone());
                    let Ok(Ok(b)) = tokio::task::spawn_blocking(move || sealed_chunk(&dir, &id, &r, i)).await else { return me.check_source(&req.file, &rec, i).await };
                    if write_calmly(&mut send, &b, calm.as_deref()).await.is_err() {
                        return;
                    }
                }
                // La taille transmise ne dit plus de quel fichier il s'agit.
                let real = rec.size + 16 * n;
                if pad && write_filler(&mut send, super::decoy::padme(real) - real).await.is_err() {
                    return;
                }
                let _ = send.finish();
                let _ = send.stopped().await;
            });
        }
    }

    // ------------------------------------------------------------ recevoir

    /// Télécharge un fichier : d'abord ma boîte aux lettres, puis l'auteur, puis tout membre qui l'a.
    pub async fn download(&self, id: &str) -> Res<()> {
        let stop = self.cancel.subscribe();
        if !self.downloading.lock().unwrap().insert(id.to_string()) {
            return Ok(());
        }
        if self.st.lock().await.paused.contains(id) {
            self.st.lock().await.choose_file(id, true); // annulé avant, redemandé maintenant
        }
        self.download_held(id, stop).await
    }

    /// La même, une fois sa place prise dans `downloading`.
    pub(super) async fn download_held(&self, id: &str, mut stop: tokio::sync::broadcast::Receiver<String>) -> Res<()> {
        let stopped = async {
            while stop.recv().await.is_ok_and(|x| x != id) {}
        };
        // Ce qui est déjà arrivé reste sur le disque : reprendre plus tard repart de là.
        let r = tokio::select! {
            biased;
            _ = stopped => Err("annulé".into()),
            r = self.download_inner(id) => r,
        };
        self.downloading.lock().unwrap().remove(id);
        let mut st = self.st.lock().await;
        if st.file(id).is_none() {
            // Son message a disparu pendant ce temps : ce qui est arrivé depuis aussi.
            st.wanted_files.remove(id);
            st.progress.remove(id);
            st.store.delete_blob(id);
            return Err("message supprimé".into());
        }
        match &r {
            Ok(()) => {
                st.wanted_files.remove(id);
                st.set_progress(id, TransferState::Available, 1.0);
            }
            Err(e) => {
                tracing::debug!("téléchargement {id} : {e}");
                let p = st.progress.get(id).map(|p| p.1).unwrap_or(0.0);
                // Mon disque refuse d'écrire : la personne en face n'y peut rien, ne pas dire qu'on l'attend.
                let mine = e.0 == DISK || e.0 == WRONG;
                let told = st.progress.get(id).is_some_and(|p| p.0 == TransferState::Failed);
                st.set_progress(id, if mine { TransferState::Failed } else { TransferState::WaitingPeer }, p);
                if mine {
                    self.hold(&format!("file:{id}"), 60); // insister tout de suite n'y changerait rien
                }
                if mine && !told {
                    st.toast("error", if e.0 == WRONG { "Un fichier reçu est abîmé ou modifié : il a été refusé." } else { "Un fichier n'a pas pu être enregistré. Vérifie la place libre sur ce disque." });
                }
            }
        }
        r
    }

    async fn download_inner(&self, id: &str) -> Res<()> {
        let (rec, lost, peers) = {
            let st = self.st.lock().await;
            let r = st.file(id).ok_or(Fail::from("fichier inconnu"))?;
            // Mes autres appareils d'abord : ils sont souvent dans la même maison.
            let own = st.other_nodes().into_iter().map(|n| super::devices::device_addr(&st.me, &n));
            let people = std::iter::once(r.author.clone()).chain(st.audience(&r.chan).into_iter().filter(|u| *u != r.author));
            let peers: Vec<String> = own.chain(people.flat_map(|u| st.queues(&u))).filter(|k| st.is_up(k)).collect();
            if st.paused.contains(id) {
                return Err("annulé".into());
            }
            (r, st.lost.get(id).cloned(), peers)
        };
        if rec.complete() {
            // La source est-elle revenue ? Les blocs qui avaient échoué d'abord : relire seulement les bords laisserait
            // passer un fichier abîmé au milieu.
            let mut back = true;
            if let Some(mut bad) = lost {
                bad.extend([0, chunk_count(rec.size) - 1]);
                for i in bad {
                    back = back && self.readable(id, &rec, i).await;
                }
            }
            if back {
                self.st.lock().await.lost.remove(id);
                return Ok(());
            }
        }
        // Mon disque refuse d'écrire : en demander une copie à quelqu'un d'autre n'y changerait rien.
        let mut last = Fail::from("Personne n'a ce fichier en ligne pour l'instant.");
        if let Some((blob, _)) = rec.mailbox {
            match self.fetch_from_mailbox(id, &rec, blob).await {
                Ok(()) => return Ok(()),
                Err(e) if e.0 == DISK => return Err(e),
                Err(e) => {
                    tracing::debug!("boîte aux lettres : {e}");
                    if e.0 == WRONG {
                        last = e;
                    }
                }
            }
        }
        for uid in peers {
            match self.fetch_from_peer(id, &uid).await {
                Ok(()) => return Ok(()),
                Err(e) if e.0 == DISK => return Err(e),
                Err(_) if last.0 == WRONG => {} // la cause la plus utile à dire
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// À l'ouverture : les gros fichiers dont je n'ai gardé que l'adresse sont-ils encore là ?
    pub(super) async fn check_sources(self: std::sync::Arc<Self>) {
        let all = self.st.lock().await.store.list_records::<FileRec>("file").unwrap_or_default();
        let kept: Vec<(String, PathBuf, u64)> = all.into_iter().filter(|(_, r)| r.complete()).filter_map(|(i, r)| Some((i, r.path?, r.size))).collect();
        if kept.is_empty() {
            return;
        }
        let gone = tokio::task::spawn_blocking(move || kept.into_iter().filter(|(_, p, n)| disk::len(p).ok() != Some(*n)).map(|(i, ..)| i).collect::<Vec<_>>()).await.unwrap_or_default();
        let mut st = self.st.lock().await;
        for id in gone {
            st.mark_lost(&id, 0);
        }
    }

    async fn readable(&self, id: &str, rec: &FileRec, i: u64) -> bool {
        let (dir, id, rec) = (self.dir.clone(), id.to_string(), rec.clone());
        tokio::task::spawn_blocking(move || sealed_chunk(&dir, &id, &rec, i)).await.is_ok_and(|r| r.is_ok())
    }

    /// Un bloc ne s'est pas lu. Un antivirus a pu tenir le fichier un instant : on relit avant de conclure.
    async fn check_source(&self, id: &str, rec: &FileRec, i: u64) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if !self.readable(id, rec, i).await {
            self.st.lock().await.mark_lost(id, i);
        }
    }

    async fn fetch_from_peer(&self, id: &str, uid: &str) -> Res<()> {
        let mut rec = {
            let st = self.st.lock().await;
            let r = st.file(id).ok_or(Fail::from("fichier inconnu"))?;
            // Ma source est perdue : une copie entière, chiffrée, la remplacera.
            if st.lost.contains_key(id) { FileRec { have: 0, hashes: Vec::new(), blank: Vec::new(), path: None, mailbox: None, ..r } } else { r }
        };
        rec.have = rec.have.min(chunk_count(rec.size));
        let conn = self.dial(uid, ALPN_FILE).await?;
        let (mut send, mut recv) = conn.open_bi().await.map_err(|e| Fail(e.to_string()))?;
        let req = FileRequest { file: id.into(), from_chunk: rec.have, proof: kdf::mac(&rec.key, FILE_ACCESS, id.as_bytes()) };
        net::write_frame(&mut send, &encode(&req)?).await?;
        let _ = send.finish();
        let max = 64 + 32 * chunk_count(rec.size) as usize;
        let FileReply::Found { chunk_hashes } = decode(&net::read_frame(&mut recv, max).await?)? else {
            return Err("Cette personne n'a pas le fichier.".into());
        };
        let r = self.receive_chunks(id, rec, Some(chunk_hashes), &mut recv).await;
        // Le remplissage arrive encore : on le jette sans faire attendre l'interface.
        tokio::spawn(async move {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(600), tokio::io::copy(&mut recv, &mut tokio::io::sink())).await;
            conn.close(0u32.into(), b"");
        });
        r
    }

    /// Écrit les blocs reçus un par un, en vérifiant chacun avant de l'enregistrer.
    async fn receive_chunks(&self, id: &str, mut rec: FileRec, hashes: Option<Vec<[u8; 32]>>, src: &mut (impl tokio::io::AsyncRead + Unpin)) -> Res<()> {
        use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
        let n = chunk_count(rec.size);
        if let Some(h) = &hashes {
            if h.len() as u64 != n || !ct_eq(&file_root(rec.size, h), &rec.root) {
                return Err(WRONG.into());
            }
            rec.hashes = h.clone();
        }
        let calm = self.st.lock().await.settings.voice_first.then_some(&self.calm);
        let path = blob_path(&self.dir, id);
        // Une erreur d'ici vient de mon disque, pas de la personne en face : elle ne se présente pas pareil.
        let disk = |e: std::io::Error| {
            tracing::error!("fichier : {e}");
            Fail::from(DISK)
        };
        let mut f = tokio::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&path).await.map_err(disk)?;
        f.set_len(rec.have * SEALED_CHUNK_SIZE as u64).await.map_err(disk)?;
        f.seek(SeekFrom::End(0)).await.map_err(disk)?;
        let dec = FileDecryptor::new(&rec.key()?, file_id(id)?);
        let mut shown = -1.0f32;
        let mut seen = Vec::new();
        while rec.have < n {
            let last = rec.have + 1 == n;
            let len = if last { (rec.size - rec.have * CHUNK_SIZE as u64) as usize + 16 } else { SEALED_CHUNK_SIZE };
            let mut b = vec![0u8; len];
            // Lu moins vite, l'autre envoie moins vite : la place revient à la voix.
            for piece in b.chunks_mut(super::calm::PIECE) {
                if let Some(c) = calm {
                    c.turn().await;
                }
                tokio::time::timeout(std::time::Duration::from_secs(60), src.read_exact(piece)).await.map_err(|_| Fail::from("délai dépassé"))??;
            }
            let h = chunk_hash(&b);
            match &hashes {
                Some(hs) if !ct_eq(&hs[rec.have as usize], &h) => return Err(WRONG.into()),
                _ => {}
            }
            dec.open_chunk(rec.have, &b, last)?;
            seen.push(h);
            f.write_all(&b).await.map_err(disk)?;
            rec.have += 1;
            let p = rec.have as f32 / n as f32;
            // On note l'avancement de temps en temps : la reprise repart de là.
            if last || p - shown >= 0.02 {
                shown = p;
                f.flush().await.map_err(disk)?;
                let mut st = self.st.lock().await;
                if st.file(id).is_none() {
                    return Err("message supprimé".into());
                }
                if hashes.is_some() && !last {
                    st.save_file(id, &rec);
                    st.lost.remove(id);
                }
                if !last {
                    st.set_progress(id, TransferState::Downloading, p);
                }
            }
        }
        if hashes.is_none() {
            if !ct_eq(&file_root(rec.size, &seen), &rec.root) {
                return Err(WRONG.into());
            }
            rec.hashes = seen;
        }
        f.sync_all().await.map_err(disk)?;
        // Pas noté : pas reçu. Le relais garde sa copie, et le téléchargement reprendra.
        let mut st = self.st.lock().await;
        if st.file(id).is_none_or(|r| r.msg != rec.msg) {
            return Err("message supprimé".into()); // pendant l'enregistrement : il ne doit pas revenir
        }
        st.try_save_file(id, &rec)?;
        st.lost.remove(id);
        Ok(())
    }

    async fn fetch_from_mailbox(&self, id: &str, rec: &FileRec, blob: [u8; 16]) -> Res<()> {
        let (client, mailbox) = self.owner_client().await?;
        let mut stream = client.fetch(mailbox, blob, 0).await.map_err(|e| Fail(e.to_string()))?;
        // Reprise à zéro, et on le note : un fichier à moitié réécrit ne doit pas passer pour avancé.
        let mut fresh = rec.clone();
        fresh.have = 0;
        fresh.hashes.clear();
        {
            let st = self.st.lock().await;
            if st.file(id).is_none_or(|r| r.msg != rec.msg) {
                return Err("message supprimé".into());
            }
            st.try_save_file(id, &fresh)?;
        }
        self.receive_chunks(id, fresh, None, &mut stream).await?;
        let _ = tokio::io::copy(&mut stream, &mut tokio::io::sink()).await;
        let _ = client.ack(mailbox, &[blob]).await;
        Ok(())
    }

    /// Tous les blocs scellés à la suite, pour un dépôt en boîte aux lettres.
    pub fn sealed_reader(&self, id: &str, rec: FileRec, pad: bool, calm: Option<std::sync::Arc<super::calm::Calm>>) -> (u64, impl tokio::io::AsyncRead + Unpin + use<>) {
        let n = chunk_count(rec.size);
        let real = rec.size + 16 * n;
        let total = if pad { super::decoy::padme(real) } else { real };
        let (mut w, r) = tokio::io::duplex(2 * SEALED_CHUNK_SIZE);
        let (dir, id) = (self.dir.clone(), id.to_string());
        tokio::spawn(async move {
            for i in 0..n {
                let (d, f, r) = (dir.clone(), id.clone(), rec.clone());
                let Ok(Ok(b)) = tokio::task::spawn_blocking(move || sealed_chunk(&d, &f, &r, i)).await else { return };
                if write_calmly(&mut w, &b, calm.as_deref()).await.is_err() {
                    return;
                }
            }
            let _ = write_filler(&mut w, total - real).await;
        });
        (total, r)
    }

    /// Enregistre une copie en clair là où l'utilisateur l'a demandé.
    pub async fn save_as(&self, id: &str, to: &str) -> Res<()> {
        if self.st.lock().await.ready(id).is_none() {
            self.download(id).await?;
        }
        let rec = self.st.lock().await.ready(id).ok_or(Fail::from("Fichier pas encore reçu."))?;
        let (dir, name, to, r) = (self.dir.clone(), id.to_string(), PathBuf::from(to), rec.clone());
        self.paths.check(&to)?;
        let bad = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX));
        let b = bad.clone();
        let done = tokio::task::spawn_blocking(move || {
            write_copy(&to, chunk_count(r.size), |i| plain_chunk(&dir, &name, &r, i).inspect_err(|_| b.store(i, std::sync::atomic::Ordering::Relaxed)))
        })
        .await
        .map_err(|e| Fail(e.to_string()))?;
        match bad.load(std::sync::atomic::Ordering::Relaxed) {
            u64::MAX => {}
            i => self.check_source(id, &rec, i).await,
        }
        done
    }

    /// Lecture pour l'affichage (protocole `declined://`), avec plages pour les vidéos.
    pub fn read_blob(&self, path: &str, range: Option<&str>) -> Res<crate::app::BlobStream> {
        let mut it = path.trim_matches('/').split('/');
        let whole = |mime: String, data: Vec<u8>| crate::app::BlobStream { mime, total: data.len() as u64, start: 0, data };
        match (it.next(), it.next()) {
            (Some("a"), Some(h)) => {
                let b: Vec<u8> = self.st.blocking_lock().store.get_record("asset", h)?.ok_or(Fail::from("absent"))?;
                let other = if super::sounds::is_sound(&b) { "audio/ogg" } else { "application/octet-stream" };
                Ok(whole(images::mime_of(&b).unwrap_or(other).into(), b))
            }
            // Son perso : le mien, ou celui que quelqu'un vient de jouer.
            (Some("s"), Some(h)) => Ok(whole("audio/ogg".into(), self.st.blocking_lock().sound_bytes(h).ok_or(Fail::from("absent"))?)),
            // Un de mes autocollants.
            (Some("k"), Some(h)) => {
                let b = self.st.blocking_lock().my_sticker(h).ok_or(Fail::from("absent"))?.bytes;
                Ok(whole(images::mime_of(&b).unwrap_or("application/octet-stream").into(), b))
            }
            (Some("t"), Some(chan)) => {
                let (Some(msg), Some(id)) = (it.next(), it.next()) else { return Err("adresse".into()) };
                let mut st = self.st.blocking_lock();
                let t = st.log(chan).get(msg).and_then(|m| m.attachments.iter().find(|a| a.id == id)).and_then(|a| a.thumbnail.clone());
                Ok(whole("image/jpeg".into(), t.ok_or(Fail::from("absent"))?))
            }
            (Some("p"), Some(token)) => self.read_trial(token, range),
            (Some("f"), Some(id)) => {
                let rec = self.st.blocking_lock().ready(id).ok_or(Fail::from("absent"))?;
                // Seuls des types sans script sont affichés tels quels.
                let mime = if SHOWN.contains(&rec.mime.as_str()) { rec.mime.clone() } else { "application/octet-stream".into() };
                let (start, mut end) = parse_range(range, rec.size);
                // Jamais un gros fichier entier en mémoire : une plage plus courte que demandé, la page redemande la suite.
                if range.is_some() {
                    end = end.min(start + MAX_SERVED);
                } else if end > WHOLE {
                    return Err("trop gros pour être lu d'un coup".into());
                }
                let mut data = Vec::new();
                let mut i = start / CHUNK_SIZE as u64;
                while i * (CHUNK_SIZE as u64) < end {
                    let b = match plain_chunk(&self.dir, id, &rec, i) {
                        Ok(b) => b,
                        Err(e) => {
                            std::thread::sleep(std::time::Duration::from_millis(300));
                            let Ok(b) = plain_chunk(&self.dir, id, &rec, i) else {
                                self.st.blocking_lock().mark_lost(id, i);
                                return Err(e);
                            };
                            b
                        }
                    };
                    let base = i * CHUNK_SIZE as u64;
                    let (a, z) = (start.max(base) - base, end.min(base + b.len() as u64) - base);
                    data.extend_from_slice(&b[a as usize..z as usize]);
                    i += 1;
                }
                Ok(crate::app::BlobStream { mime, total: rec.size, start, data })
            }
            _ => Err("adresse".into()),
        }
    }
}

/// Envoie par petits morceaux, chacun à son tour si un appel souffre.
async fn write_calmly(w: &mut (impl tokio::io::AsyncWrite + Unpin), b: &[u8], calm: Option<&super::calm::Calm>) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    for piece in b.chunks(super::calm::PIECE) {
        if let Some(c) = calm {
            c.turn().await;
        }
        w.write_all(piece).await?;
    }
    Ok(())
}

/// Remplissage au hasard, pour qu'un relais ne le distingue pas des blocs chiffrés.
async fn write_filler(w: &mut (impl tokio::io::AsyncWrite + Unpin), mut left: u64) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut b = vec![0u8; 64 << 10];
    while left > 0 {
        rand::fill(&mut b[..]);
        let n = left.min(b.len() as u64) as usize;
        w.write_all(&b[..n]).await?;
        left -= n as u64;
    }
    Ok(())
}

/// Le contenu reçu n'est pas celui que l'auteur a envoyé.
const WRONG: &str = "Ce fichier ne correspond pas à celui du message.";
/// Au-delà, on ne sait plus retirer les données cachées d'une image sans vider la mémoire.
const MAX_IMAGE: u64 = 256 << 20;
/// Plus gros morceau rendu à la page, et plus gros fichier rendu d'un coup (images, sans demande de plage).
const MAX_SERVED: u64 = 16 << 20;
const WHOLE: u64 = 100 << 20;

/// `bytes=a-b` → [a, b+1). Une plage ouverte est servie par morceaux de 4 Mio.
fn parse_range(h: Option<&str>, size: u64) -> (u64, u64) {
    let Some((a, b)) = h.and_then(|h| h.strip_prefix("bytes=")).and_then(|r| r.split(',').next()).and_then(|r| r.split_once('-')) else {
        return (0, size);
    };
    match (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
        (Ok(a), Ok(b)) => (a.min(size), b.saturating_add(1).clamp(a.min(size), size)),
        (Ok(a), Err(_)) => (a.min(size), a.saturating_add(4 << 20).min(size)),
        (Err(_), Ok(n)) => (size.saturating_sub(n), size),
        _ => (0, size),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_copy_leaves_the_old_file_alone() {
        let d = tempfile::tempdir().unwrap();
        let to = d.path().join("rapport.txt");
        std::fs::write(&to, b"ancien contenu").unwrap();
        let bad = write_copy(&to, 2, |i| if i == 0 { Ok(b"fragment".to_vec()) } else { Err("illisible".into()) });
        assert!(bad.is_err() && std::fs::read(&to).unwrap() == b"ancien contenu");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1, "aucun fragment en clair ne reste");
        write_copy(&to, 2, |i| Ok(vec![b'a' + i as u8; 3])).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"aaabbb");
    }

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 100), (0, 100));
        assert_eq!(parse_range(Some("bytes=10-19"), 100), (10, 20));
        assert_eq!(parse_range(Some("bytes=90-"), 100), (90, 100));
        assert_eq!(parse_range(Some("bytes=-5"), 100), (95, 100));
        assert_eq!(parse_range(Some("bytes=500-600"), 100), (100, 100));
    }

    #[test]
    fn seal_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("blobs")).unwrap();
        let data: Vec<u8> = (0..2_500_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let (id, rec, meta) = seal_file(dir.path(), "moi", "note\u{7}.bin", Err(data.clone()), |_| {}, COPY_LIMIT).unwrap();
        assert_eq!((meta.name.as_str(), rec.hashes.len()), ("note.bin", 3));
        let back: Vec<u8> = (0..3).flat_map(|i| plain_chunk(dir.path(), &id, &rec, i).unwrap()).collect();
        assert_eq!(back, data);
        // Un octet changé sur le disque : refusé.
        let p = blob_path(dir.path(), &id);
        let mut b = std::fs::read(&p).unwrap();
        b[10] ^= 1;
        std::fs::write(&p, b).unwrap();
        assert!(plain_chunk(dir.path(), &id, &rec, 0).is_err());
        assert!(plain_chunk(dir.path(), &id, &rec, 1).is_ok());
    }

    #[test]
    fn a_changed_original_is_never_resealed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("blobs")).unwrap();
        let orig = dir.path().join("film.bin");
        std::fs::write(&orig, vec![1u8; 100]).unwrap();
        let (id, mut rec, _) = seal_file(dir.path(), "moi", "film.bin", Ok(orig.clone()), |_| {}, COPY_LIMIT).unwrap();
        rec.path = Some(orig.clone());
        assert!(sealed_chunk(dir.path(), &id, &rec, 0).is_ok());
        std::fs::write(&orig, vec![2u8; 100]).unwrap();
        assert!(sealed_chunk(dir.path(), &id, &rec, 0).is_err());
    }
}
