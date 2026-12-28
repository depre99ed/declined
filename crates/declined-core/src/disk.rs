//! Fichiers que la personne désigne (à envoyer, à enregistrer). Sur PC, un chemin ordinaire. Sur téléphone,
//! une appli ne voit pas le stockage : le sélecteur d'Android prête un document, que la coque nomme
//! `/document/<numéro>/<nom>` et ouvre à chaque lecture. Rien n'est recopié en clair à côté.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::OnceLock;

/// Ouvre un document prêté par le système : son numéro, puis `true` pour écrire (contenu remplacé).
pub type Opener = Box<dyn Fn(u32, bool) -> io::Result<File> + Send + Sync>;

static OPENER: OnceLock<Opener> = OnceLock::new();

/// Le système décode une image prêtée, réduite à ce côté au plus, et la rend en PNG, sans ses données cachées.
pub type Decoder = Box<dyn Fn(u32, u32) -> Option<Vec<u8>> + Send + Sync>;

static DECODER: OnceLock<Decoder> = OnceLock::new();

pub fn set_decoder(d: Decoder) {
    let _ = DECODER.set(d);
}

/// Pour ce que l'appli ne lit pas elle-même : photos HEIC, ou trop grandes. Rien sur PC.
pub fn picture(p: &Path, side: u32) -> Option<Vec<u8>> {
    let (_, n) = document(p)?;
    DECODER.get()?(n, side)
}

/// Donné une fois par la coque. Sans lui, seuls les chemins ordinaires existent.
pub fn set_opener(o: Opener) {
    let _ = OPENER.set(o);
}

/// Numéro du document, si ce chemin en désigne un. Jamais sur PC : aucun `Opener` n'y est donné.
fn document(p: &Path) -> Option<(&'static Opener, u32)> {
    let o = OPENER.get()?;
    let mut it = p.to_str()?.strip_prefix("/document/")?.splitn(2, '/');
    let n = it.next()?.parse().ok()?;
    it.next().filter(|name| !name.is_empty())?;
    Some((o, n))
}

/// Prêté pour un moment seulement : une copie chiffrée doit en être gardée, quelle que soit sa taille.
pub fn is_lent(p: &Path) -> bool {
    document(p).is_some()
}

pub fn open(p: &Path) -> io::Result<File> {
    document(p).map_or_else(|| File::open(p), |(o, n)| o(n, false))
}

pub fn create(p: &Path) -> io::Result<File> {
    document(p).map_or_else(|| File::create(p), |(o, n)| o(n, true))
}

pub fn len(p: &Path) -> io::Result<u64> {
    match document(p) {
        Some((o, n)) => Ok(o(n, false)?.metadata()?.len()),
        None => Ok(std::fs::metadata(p)?.len()),
    }
}

pub fn is_file(p: &Path) -> bool {
    match document(p) {
        Some((o, n)) => o(n, false).and_then(|f| f.metadata()).is_ok_and(|m| m.is_file()),
        None => p.is_file(),
    }
}

pub fn read(p: &Path) -> io::Result<Vec<u8>> {
    if !is_lent(p) {
        return std::fs::read(p);
    }
    let mut b = Vec::new();
    open(p)?.read_to_end(&mut b)?;
    Ok(b)
}

/// Écrit un document prêté puis le relit : le remplacer d'un coup est impossible, vérifier ne l'est pas.
pub fn write_lent(p: &Path, b: &[u8]) -> io::Result<()> {
    let mut f = create(p)?;
    f.write_all(b)?;
    f.sync_all()?;
    drop(f);
    if read(p)? == b { Ok(()) } else { Err(io::Error::other("Le disque n'enregistre pas correctement.")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lent_document_is_read_and_written_through_the_shell() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("vrai.bin");
        std::fs::write(&real, b"bonjour").unwrap();
        let (doc, plain) = (Path::new("/document/7/photo.jpg"), real.clone());
        assert!(!is_lent(doc), "sans la coque, un chemin reste un chemin");
        set_opener(Box::new(move |n, w| if n != 7 { Err(io::ErrorKind::NotFound.into()) } else if w { File::create(&real) } else { File::open(&real) }));
        assert!(is_lent(doc) && is_file(doc) && len(doc).unwrap() == 7 && read(doc).unwrap() == b"bonjour");
        write_lent(doc, b"au revoir").unwrap();
        assert_eq!(read(&plain).unwrap(), b"au revoir");
        for bad in ["/document/8/x", "/document/7/", "/document/x/y", "/document/7", "document/7/x"] {
            assert!(open(Path::new(bad)).is_err(), "{bad}");
        }
    }
}
