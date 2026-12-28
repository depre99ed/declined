//! Images : réduction des avatars, vignettes, et retrait des données cachées (lieu de prise de
//! vue, modèle d'appareil, date…) avant tout envoi.

use std::io::Cursor;

use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, GenericImageView, ImageFormat, ImageReader};

use super::state::{Fail, Res};

/// Taille maximale d'une petite image (avatar, icône, emoji, décoration).
pub const MAX_ASSET: usize = 1 << 20;
/// Garde-fou contre les images piégées (dimensions énormes dans un petit fichier).
const MAX_SIDE: u32 = 16_384;

fn reader(bytes: &[u8]) -> Res<ImageReader<Cursor<&[u8]>>> {
    let mut r = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut lim = image::Limits::default();
    lim.max_image_width = Some(MAX_SIDE);
    lim.max_image_height = Some(MAX_SIDE);
    lim.max_alloc = Some(512 << 20);
    r.limits(lim);
    Ok(r)
}

/// Une image reçue d'autrui est affichée partout : on borne ses dimensions, pas seulement son poids.
/// Seuls autres contenus rangés avec elles : les sons des serveurs.
pub fn check_asset(bytes: &[u8]) -> Res<()> {
    if super::sounds::is_sound(bytes) {
        return Ok(());
    }
    if bytes.is_empty() || bytes.len() > MAX_ASSET || mime_of(bytes).is_none() {
        return Err("image refusée".into());
    }
    let (w, h) = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_dimensions()?;
    if w == 0 || h == 0 || w > 2048 || h > 2048 { Err("image trop grande".into()) } else { Ok(()) }
}

pub fn mime_of(bytes: &[u8]) -> Option<&'static str> {
    Some(match image::guess_format(bytes).ok()? {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::Gif => "image/gif",
        ImageFormat::WebP => "image/webp",
        _ => return None,
    })
}

pub fn is_animated(bytes: &[u8]) -> bool {
    let has = |n: &[u8]| bytes.windows(n.len()).take(4096).any(|w| w == n);
    match mime_of(bytes) {
        Some("image/gif") => true,
        Some("image/png") => has(b"acTL"),
        Some("image/webp") => has(b"ANIM"),
        _ => false,
    }
}

/// Prépare une petite image : les animations sont gardées telles quelles si elles sont assez
/// légères, le reste est réduit à `w`×`h` au plus et réencodé (donc sans données cachées).
pub fn asset(bytes: &[u8], w: u32, h: u32) -> Res<Vec<u8>> {
    if mime_of(bytes).is_none() {
        return Err("Format non pris en charge : PNG, JPEG, GIF ou WebP.".into());
    }
    if is_animated(bytes) {
        let clean = strip(bytes)?;
        check_asset(&clean).or_else(|e| if clean.len() > MAX_ASSET { Ok(()) } else { Err(e) })?;
        if clean.len() > MAX_ASSET {
            return Err("Animation trop lourde : 1 Mo au maximum.".into());
        }
        return Ok(clean);
    }
    let mut img = decode_oriented(bytes)?;
    if img.width() > w || img.height() > h {
        img = img.resize(w, h, FilterType::Lanczos3);
    }
    let mut out = Vec::new();
    if img.color().has_alpha() {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)?;
    }
    if out.is_empty() || out.len() > MAX_ASSET / 2 {
        out.clear();
        if img.color().has_alpha() {
            img.resize(w / 2, h / 2, FilterType::Lanczos3).write_to(&mut Cursor::new(&mut out), ImageFormat::Png)?;
        } else {
            JpegEncoder::new_with_quality(&mut out, 88).encode_image(&img.to_rgb8())?;
        }
    }
    if out.len() > MAX_ASSET { Err("image trop lourde".into()) } else { Ok(out) }
}

pub(super) fn decode_oriented(bytes: &[u8]) -> Res<DynamicImage> {
    use image::ImageDecoder;
    let mut dec = reader(bytes)?.into_decoder()?;
    let o = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(dec)?;
    img.apply_orientation(o);
    Ok(img)
}

/// Dimensions affichées et petite vignette (JPEG, 64 px) d'une image envoyée.
pub fn describe(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = decode_oriented(bytes).ok()?;
    let (w, h) = img.dimensions();
    let mut t = Vec::new();
    JpegEncoder::new_with_quality(&mut t, 60).encode_image(&img.thumbnail(64, 64).to_rgb8()).ok()?;
    Some((w, h, t))
}

/// Aperçu d'une image choisie, avant l'envoi : réduite, sauf une petite animation, gardée telle quelle.
pub fn preview(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() <= MAX_ASSET && is_animated(bytes) {
        return Some(bytes.to_vec());
    }
    let mut img = decode_oriented(bytes).ok()?;
    if img.width() > 640 || img.height() > 640 {
        img = img.thumbnail(640, 640);
    }
    let mut out = Vec::new();
    if img.color().has_alpha() {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).ok()?;
    } else {
        JpegEncoder::new_with_quality(&mut out, 82).encode_image(&img.to_rgb8()).ok()?;
    }
    Some(out)
}

/// Retire les métadonnées sans toucher aux pixels. Si la structure n'est pas celle attendue,
/// l'image est réencodée (donc nettoyée) ; si même ça échoue, elle est refusée : jamais envoyée
/// telle quelle en silence.
pub fn strip(bytes: &[u8]) -> Res<Vec<u8>> {
    let kind = mime_of(bytes);
    let r = match kind {
        Some("image/jpeg") => strip_jpeg(bytes),
        Some("image/png") => strip_png(bytes),
        Some("image/webp") => strip_webp(bytes),
        Some("image/gif") => strip_gif(bytes),
        _ => return Err("format d'image inconnu".into()),
    };
    if let Some(b) = r {
        return Ok(b);
    }
    let img = decode_oriented(bytes).map_err(|_| Fail::from("Cette image est abîmée : impossible d'en retirer les données cachées."))?;
    let mut out = Vec::new();
    if img.color().has_alpha() {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)?;
    } else {
        JpegEncoder::new_with_quality(&mut out, 92).encode_image(&img.to_rgb8())?;
    }
    Ok(out)
}

fn strip_jpeg(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![0xff, 0xd8];
    let mut i = 2;
    loop {
        while *b.get(i)? == 0xff && *b.get(i + 1)? == 0xff {
            i += 1;
        }
        if b[i] != 0xff {
            return None;
        }
        let m = *b.get(i + 1)?;
        if m == 0xd9 {
            // Fin de l'image : ce qui suit (seconde photo, vidéo d'une « photo animée ») est jeté.
            out.extend_from_slice(&[0xff, 0xd9]);
            return Some(out);
        }
        let len = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
        if len < 2 {
            return None;
        }
        let seg = b.get(i..i + 2 + len)?;
        i += 2 + len;
        match m {
            0xda => {
                out.extend_from_slice(seg);
                // Données compressées jusqu'au prochain vrai marqueur.
                let start = i;
                while !(*b.get(i)? == 0xff && !matches!(*b.get(i + 1)?, 0x00 | 0xd0..=0xd7 | 0xff)) {
                    i += 1;
                }
                out.extend_from_slice(&b[start..i]);
            }
            // EXIF : on ne garde que l'orientation, sinon la photo tournerait.
            0xe1 => {
                if let Some(o) = exif_orientation(&seg[4..]).filter(|o| (2..=8).contains(o)) {
                    out.extend_from_slice(&[0xff, 0xe1, 0, 34]);
                    out.extend_from_slice(b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
                    out.extend_from_slice(&[o as u8, 0, 0, 0, 0, 0, 0]);
                }
            }
            // APP2 : seulement le profil de couleur (pas l'index des images cachées « MPF »).
            0xe2 if !seg[4..].starts_with(b"ICC_PROFILE\0") => {}
            // APP3 à APP13, APP15 et commentaires : IPTC, Photoshop, texte libre… (APP0 JFIF et
            // APP14 Adobe servent à l'affichage).
            0xe3..=0xed | 0xef | 0xfe => {}
            _ => out.extend_from_slice(seg),
        }
    }
}

/// Garde l'image, les réglages d'animation et le nombre de répétitions ; retire commentaires,
/// textes et XMP.
fn strip_gif(b: &[u8]) -> Option<Vec<u8>> {
    let table = |f: u8| if f & 0x80 != 0 { 3usize << ((f & 7) + 1) } else { 0 };
    let mut i = 13 + table(*b.get(10)?);
    let mut out = b.get(..i)?.to_vec();
    let blocks = |mut j: usize| -> Option<usize> {
        loop {
            let n = *b.get(j)? as usize;
            j += 1 + n;
            if n == 0 {
                return Some(j);
            }
        }
    };
    loop {
        let start = i;
        match *b.get(i)? {
            0x3b => {
                out.push(0x3b);
                return Some(out);
            }
            0x2c => {
                i = blocks(i + 10 + table(*b.get(i + 9)?) + 1)?;
                out.extend_from_slice(b.get(start..i)?);
            }
            0x21 => {
                let label = *b.get(i + 1)?;
                i = blocks(i + 2)?;
                let keep = label == 0xf9 || (label == 0xff && b.get(start + 3..start + 14).is_some_and(|a| a == b"NETSCAPE2.0" || a == b"ANIMEXTS1.0"));
                if keep {
                    out.extend_from_slice(b.get(start..i)?);
                }
            }
            _ => return None,
        }
    }
}

fn exif_orientation(e: &[u8]) -> Option<u16> {
    let t = e.strip_prefix(b"Exif\0\0")?;
    let le = match t.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |i: usize| t.get(i..i + 2).map(|x| if le { u16::from_le_bytes([x[0], x[1]]) } else { u16::from_be_bytes([x[0], x[1]]) });
    let u32_at = |i: usize| Some(if le { u16_at(i)? as u32 | (u16_at(i + 2)? as u32) << 16 } else { (u16_at(i)? as u32) << 16 | u16_at(i + 2)? as u32 });
    let ifd = u32_at(4)? as usize;
    (0..u16_at(ifd)? as usize).map(|n| ifd + 2 + n * 12).find(|&p| u16_at(p) == Some(0x112)).and_then(|p| u16_at(p + 8))
}

fn strip_png(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = b.get(..8)?.to_vec();
    let mut i = 8;
    while i < b.len() {
        let len = u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize;
        let chunk = b.get(i..i.checked_add(12)?.checked_add(len)?)?;
        // Liste de ce qu'on garde (image, couleurs, animation) : tout le reste part, connu ou non.
        let useful = matches!(
            &chunk[4..8],
            b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND" | b"gAMA" | b"cHRM" | b"sRGB" | b"iCCP" | b"cICP" | b"sBIT" | b"pHYs" | b"acTL" | b"fcTL" | b"fdAT"
        );
        if useful {
            out.extend_from_slice(chunk);
        }
        if &chunk[4..8] == b"IEND" {
            return Some(out);
        }
        i += 12 + len;
    }
    None
}

fn strip_webp(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = b.get(..12)?.to_vec();
    let mut i = 12;
    while i + 8 <= b.len() {
        let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        let end = (i + 8 + len + (len & 1)).min(b.len());
        let mut chunk = b.get(i..end)?.to_vec();
        if &chunk[..4] == b"VP8X" {
            *chunk.get_mut(8)? &= !0b0000_1100; // annonce EXIF et XMP
        }
        if matches!(&chunk[..4], b"VP8 " | b"VP8L" | b"VP8X" | b"ALPH" | b"ANIM" | b"ANMF" | b"ICCP") {
            out.extend_from_slice(&chunk);
        }
        i = end;
    }
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

/// Formats qui peuvent contenir un lieu, une date ou un nom et qu'on ne sait pas nettoyer.
pub fn may_hide_data(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    ["heic", "heif", "avif", "tif", "tiff", "dng", "cr2", "nef", "arw", "psd", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "mkv", "avi", "webm"].contains(&ext.as_str())
}

/// Vidéo MP4/MOV : zones du fichier à mettre à zéro (lieu, auteur, appareil, dates). Les boîtes
/// gardent leur taille, donc la vidéo reste lisible sans être réécrite.
pub fn mp4_private_ranges(f: &mut (impl std::io::Read + std::io::Seek), size: u64) -> std::io::Result<Vec<(u64, u64, bool)>> {
    let mut out = Vec::new();
    walk_boxes(f, 0, size, 0, &mut out)?;
    Ok(out)
}

const MAX_ZONES: usize = 100_000;

/// Boîte `name` directement contenue dans `at..end` : (début, fin) de son contenu.
fn child(f: &mut (impl std::io::Read + std::io::Seek), mut at: u64, end: u64, name: &[u8; 4]) -> std::io::Result<Option<(u64, u64)>> {
    for _ in 0..1000 {
        if at + 8 > end {
            break;
        }
        let mut h = [0u8; 8];
        f.seek(std::io::SeekFrom::Start(at))?;
        f.read_exact(&mut h)?;
        let len = u32::from_be_bytes(h[..4].try_into().expect("4")) as u64;
        if len < 8 || at + len > end {
            break;
        }
        if &h[4..8] == name {
            return Ok(Some((at + 8, at + len)));
        }
        at += len;
    }
    Ok(None)
}

/// Piste de données (position GPS d'une caméra d'action, d'un drone, capteurs du téléphone) :
/// ni image, ni son, ni sous-titres. Son contenu est mis à zéro, la piste reste en place.
fn data_track(f: &mut (impl std::io::Read + std::io::Seek), at: u64, end: u64, out: &mut Vec<(u64, u64, bool)>) -> std::io::Result<()> {
    let Some(mdia) = child(f, at, end, b"mdia")? else { return Ok(()) };
    let Some(hdlr) = child(f, mdia.0, mdia.1, b"hdlr")? else { return Ok(()) };
    let mut kind = [0u8; 12];
    if hdlr.1 - hdlr.0 < 12 {
        return Ok(());
    }
    f.seek(std::io::SeekFrom::Start(hdlr.0))?;
    f.read_exact(&mut kind)?;
    if matches!(&kind[8..], b"vide" | b"soun" | b"text" | b"sbtl" | b"subt" | b"subp" | b"clcp" | b"tmcd" | b"auxv" | b"pict") {
        return Ok(());
    }
    let Some(minf) = child(f, mdia.0, mdia.1, b"minf")? else { return Ok(()) };
    let Some(stbl) = child(f, minf.0, minf.1, b"stbl")? else { return Ok(()) };
    // Table : version, puis des entiers de 32 bits.
    let mut table = |name: &[u8; 4]| -> std::io::Result<Option<Vec<u32>>> {
        let Some((a, z)) = child(f, stbl.0, stbl.1, name)? else { return Ok(None) };
        let mut b = vec![0u8; (z - a).min(16 << 20) as usize];
        f.seek(std::io::SeekFrom::Start(a))?;
        f.read_exact(&mut b)?;
        Ok(Some(b.chunks_exact(4).skip(1).map(|c| u32::from_be_bytes(c.try_into().expect("4"))).collect()))
    };
    let Some(sizes) = table(b"stsz")? else { return Ok(()) };
    let Some(groups) = table(b"stsc")? else { return Ok(()) };
    let chunks: Vec<u64> = match table(b"stco")? {
        Some(t) => t.into_iter().skip(1).map(u64::from).collect(),
        None => table(b"co64")?.unwrap_or_default().get(1..).unwrap_or_default().chunks_exact(2).map(|c| (c[0] as u64) << 32 | c[1] as u64).collect(),
    };
    let fixed = sizes.first().copied().unwrap_or(0) as u64;
    let mut each = sizes.iter().skip(2).map(|s| *s as u64);
    let mut left = sizes.get(1).copied().unwrap_or(0) as u64;
    let groups: Vec<(u64, u64)> = groups.get(1..).unwrap_or_default().chunks_exact(3).map(|g| (g[0] as u64, g[1] as u64)).collect();
    let mut g = 0;
    for (i, start) in chunks.into_iter().enumerate() {
        while groups.get(g + 1).is_some_and(|n| n.0 <= i as u64 + 1) {
            g += 1;
        }
        let n = groups.get(g).map_or(0, |x| x.1).min(left);
        left -= n;
        let len = if fixed > 0 { fixed * n } else { each.by_ref().take(n as usize).sum() };
        let full = out.len() >= MAX_ZONES;
        match out.last_mut() {
            Some(l) if !l.2 && l.0 + l.1 == start => l.1 += len,
            _ if full => break,
            _ => out.push((start, len, false)),
        }
    }
    Ok(())
}

/// (début, longueur, vrai = renommer l'en-tête en « free », faux = mettre à zéro)
fn walk_boxes(f: &mut (impl std::io::Read + std::io::Seek), mut at: u64, end: u64, depth: u8, out: &mut Vec<(u64, u64, bool)>) -> std::io::Result<()> {
    use std::io::SeekFrom;
    while at + 8 <= end && out.len() < MAX_ZONES {
        let mut h = [0u8; 16];
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut h[..8])?;
        let (mut len, mut head) = (u32::from_be_bytes(h[..4].try_into().expect("4")) as u64, 8);
        if len == 1 && at + 16 <= end {
            f.read_exact(&mut h[8..16])?;
            (len, head) = (u64::from_be_bytes(h[8..16].try_into().expect("8")), 16);
        } else if len == 0 {
            len = end - at;
        }
        if len < head || at + len > end {
            return Ok(());
        }
        let (body, stop) = (at + head, at + len);
        match &h[4..8] {
            b"moov" | b"trak" | b"mdia" if depth < 4 => {
                if &h[4..8] == b"trak" {
                    data_track(f, body, stop, out)?;
                }
                walk_boxes(f, body, stop, depth + 1, out)?
            }
            b"udta" | b"meta" | b"uuid" => out.extend([(at, 8, true), (body, len - head, false)]),
            // Dates de création et de modification.
            b"mvhd" | b"tkhd" | b"mdhd" if stop >= body + 20 => {
                let mut v = [0u8; 1];
                f.seek(SeekFrom::Start(body))?;
                f.read_exact(&mut v)?;
                out.push((body + 4, if v[0] == 1 { 16 } else { 8 }, false));
            }
            _ => {}
        }
        at = stop;
    }
    Ok(())
}

/// Applique ces zones à un morceau du fichier lu à partir de `at`.
pub fn blank(ranges: &[(u64, u64, bool)], at: u64, buf: &mut [u8]) {
    let end = at + buf.len() as u64;
    let mut set = |a: u64, z: u64, f: &dyn Fn(u64) -> u8| {
        for p in a.max(at)..z.min(end) {
            buf[(p - at) as usize] = f(p);
        }
    };
    for (s, len, rename) in ranges {
        if *rename {
            set(*s + 4, *s + 8, &|p| b"free"[(p - s - 4) as usize]);
        } else {
            set(*s, *s + *len, &|_| 0);
        }
    }
}

/// Type d'un fichier d'après son nom (et ses premiers octets pour les images).
pub fn guess_mime(name: &str, head: &[u8]) -> String {
    if let Some(m) = mime_of(head) {
        return m.into();
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" => "text/plain",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg() -> Vec<u8> {
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 80).encode_image(&image::RgbImage::from_pixel(40, 20, image::Rgb([9, 90, 200]))).unwrap();
        out
    }

    #[test]
    fn jpeg_loses_location_but_keeps_rotation() {
        let mut exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec();
        exif.extend_from_slice(b"GPS 48.8584 N 2.2945 E");
        let src = jpeg();
        let mut b = src[..2].to_vec();
        b.extend_from_slice(&[0xff, 0xe1]);
        b.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        b.extend_from_slice(&exif);
        b.extend_from_slice(&src[2..]);
        assert_eq!(describe(&b).unwrap().0, 20, "la rotation est lue");
        let c = strip(&b).unwrap();
        assert!(!c.windows(4).any(|w| w == b"48.8"));
        assert_eq!(describe(&c).unwrap().0, 20, "la rotation est gardée");
    }

    #[test]
    fn gps_track_of_an_action_camera_is_blanked() {
        let bx = |n: &[u8; 4], b: &[u8]| [&(b.len() as u32 + 8).to_be_bytes()[..], n, b].concat();
        let words = |v: &[u32]| v.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>();
        // Deux morceaux de données : 2 échantillons (8 et 4 octets), puis 1 (6 octets).
        let track = |kind: &[u8; 4], at: [u32; 2]| {
            let hdlr = bx(b"hdlr", &[&[0u8; 8][..], kind, &[0; 12]].concat());
            let stbl = [
                bx(b"stsz", &words(&[0, 0, 3, 8, 4, 6])),
                bx(b"stsc", &words(&[0, 2, 1, 2, 1, 2, 1, 1])),
                bx(b"stco", &words(&[0, 2, at[0], at[1]])),
            ]
            .concat();
            bx(b"trak", &bx(b"mdia", &[hdlr, bx(b"minf", &bx(b"stbl", &stbl))].concat()))
        };
        let data = b"IMAGE-IMAGE-LATITUDE4885image!LONGIT";
        let mut v = bx(b"mdat", data);
        v.extend(bx(b"moov", &[track(b"vide", [8, 32]), track(b"meta", [20, 38])].concat()));
        let zones = mp4_private_ranges(&mut Cursor::new(&v), v.len() as u64).unwrap();
        blank(&zones, 0, &mut v);
        assert_eq!(&v[8..20], b"IMAGE-IMAGE-");
        assert_eq!(&v[20..32], &[0; 12], "position encore lisible");
        assert_eq!(&v[32..38], b"image!");
        assert_eq!(&v[38..44], &[0; 6]);
    }

    #[test]
    fn png_text_is_removed_and_asset_is_small() {
        let img = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(900, 900, image::Rgba([1, 2, 3, 120])));
        let mut b = Vec::new();
        img.write_to(&mut Cursor::new(&mut b), ImageFormat::Png).unwrap();
        let mut t = b[..33].to_vec();
        t.extend_from_slice(&[0, 0, 0, 14]);
        t.extend_from_slice(b"tEXtAuteur\0Bob Mar");
        t.extend_from_slice(&[0, 0, 0, 0]);
        t.extend_from_slice(&b[33..]);
        let c = strip(&t).unwrap();
        assert_eq!(c, b);
        let a = asset(&b, 256, 256).unwrap();
        assert_eq!(describe(&a).unwrap().0, 256);
        assert!(asset(b"MZ pas une image", 256, 256).is_err());
    }

    #[test]
    fn video_loses_place_and_dates_but_keeps_its_layout() {
        let bx = |t: &[u8; 4], body: &[u8]| [&((body.len() + 8) as u32).to_be_bytes()[..], t, body].concat();
        let mvhd = bx(b"mvhd", &[&[0, 0, 0, 0][..], &[9; 8], &[7; 12]].concat());
        let udta = bx(b"udta", b"(c)xyz+48.8584+002.2945/");
        let v = [bx(b"ftyp", b"isom"), bx(b"moov", &[mvhd, udta].concat()), bx(b"mdat", &[5; 50])].concat();
        let r = mp4_private_ranges(&mut Cursor::new(&v), v.len() as u64).unwrap();
        // Par petits morceaux, comme à la lecture réelle.
        let mut c = v.clone();
        for (i, part) in c.chunks_mut(7).enumerate() {
            blank(&r, i as u64 * 7, part);
        }
        assert_eq!(c.len(), v.len());
        assert!(!c.windows(5).any(|w| w == b"48.85") && !c.windows(8).any(|w| w == [9; 8]));
        assert!(c.windows(4).any(|w| w == b"free") && c.ends_with(&[5; 50]) && c.windows(12).any(|w| w == [7; 12]));
    }

    #[test]
    fn hidden_trailers_and_comments_are_dropped() {
        let mut j = jpeg();
        j.extend_from_slice(b"SECONDE PHOTO CACHEE");
        assert_eq!(strip(&j).unwrap(), jpeg());
        let mut g = Vec::new();
        DynamicImage::ImageRgba8(image::RgbaImage::new(4, 4)).write_to(&mut Cursor::new(&mut g), ImageFormat::Gif).unwrap();
        let clean = strip(&g).unwrap();
        g.pop();
        g.extend_from_slice(&[0x21, 0xfe, 3, b'B', b'o', b'b', 0, 0x3b]);
        assert_eq!(strip(&g).unwrap(), clean);
        assert!(strip(&[0xff, 0xd8, 0xff, 0xe1, 0, 0]).is_err());
    }
}
