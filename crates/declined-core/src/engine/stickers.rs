//! Autocollants : les miens (dans le coffre et le fichier de secours) et ceux d'un serveur.
//!
//! Un autocollant est toujours réécrit ici avant d'être gardé ou envoyé : 320 px et 512 Kio au plus,
//! sans métadonnées. Envoyé, c'est un message ordinaire avec l'image en pièce jointe.

use std::io::Cursor;
use std::path::PathBuf;

use declined_proto::extra::{self, EmojiExtra, PostExtra, Sticker};
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::{imageops::FilterType, AnimationDecoder, DynamicImage, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};

use super::images;
use super::state::*;
use super::Engine;
use crate::channel_log::{sticker_name_ok, STICKER_NAME, STICKER_SIDE, STICKER_SIZE};
use crate::ids;
use crate::model::*;
use crate::server_state::{ServerOpKind, MAX_EMOJIS, MAX_SERVER_STICKERS};

pub const MAX_MY_STICKERS: usize = 60;
const TOO_HEAVY: &str = "Cette image est trop lourde : 20 Mo au plus.";
/// Fichier choisi, avant réduction.
const MAX_SOURCE: u64 = 20 << 20;
const MAX_SOURCE_SIDE: u32 = 4096;
const MAX_FRAMES: usize = 200;
/// Images d'animation décodées en tout (pixels) : au-delà, on ne passe pas des minutes dessus.
const MAX_PIXELS: u64 = 400 << 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MySticker {
    pub name: String,
    pub at: i64,
    pub bytes: Vec<u8>,
}

fn name_of(name: &str) -> Res<String> {
    let name: String = name.trim().chars().take(STICKER_NAME).collect();
    if !sticker_name_ok(&name) {
        return Err("Donne un nom à cet autocollant.".into());
    }
    Ok(name.trim().into())
}

fn dimensions(b: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// Ces octets peuvent-ils être un autocollant tels quels ?
pub fn is_sticker(b: &[u8]) -> bool {
    b.len() as u64 <= STICKER_SIZE
        && matches!(images::mime_of(b), Some("image/png" | "image/webp" | "image/gif"))
        && dimensions(b).is_some_and(|(w, h)| (1..=STICKER_SIDE).contains(&w) && (1..=STICKER_SIDE).contains(&h))
}

/// Fichier choisi ou collé, réécrit en autocollant.
pub fn load(src: Result<PathBuf, Vec<u8>>) -> Res<Vec<u8>> {
    let b = match src {
        Ok(p) => {
            let heavy = crate::disk::len(&p)? > MAX_SOURCE;
            let b = if heavy {
                let mut head = Vec::new(); // assez pour reconnaître une animation
                std::io::Read::read_to_end(&mut std::io::Read::take(crate::disk::open(&p)?, 8 << 10), &mut head)?;
                head
            } else {
                crate::disk::read(&p)?
            };
            let fits = !heavy && dimensions(&b).is_some_and(|(w, h)| w <= MAX_SOURCE_SIDE && h <= MAX_SOURCE_SIDE);
            // Photo HEIC ou immense : le téléphone sait la lire. Pas une animation, dont il ne garderait qu'une image.
            match if fits || images::is_animated(&b) { None } else { crate::disk::picture(&p, 2 * STICKER_SIDE) } {
                Some(small) => small,
                None if heavy => return Err(TOO_HEAVY.into()),
                None => b,
            }
        }
        Err(b) => b,
    };
    clean(&b)
}

pub fn clean(b: &[u8]) -> Res<Vec<u8>> {
    let unreadable = || Fail::from("Cette image n'est pas lisible.");
    if b.len() as u64 > MAX_SOURCE {
        return Err(TOO_HEAVY.into());
    }
    let mime = images::mime_of(b).filter(|m| matches!(*m, "image/jpeg" | "image/png" | "image/webp" | "image/gif")).ok_or(Fail::from("Un autocollant est une image JPEG, PNG, WebP, GIF ou APNG."))?;
    let (w, h) = dimensions(b).ok_or_else(unreadable)?;
    if w == 0 || h == 0 || w > MAX_SOURCE_SIDE || h > MAX_SOURCE_SIDE {
        return Err("Cette image est trop grande.".into());
    }
    if images::is_animated(b) {
        // Déjà assez petite : on retire seulement les données cachées, l'animation reste intacte.
        let kept = images::strip(b)?;
        if is_sticker(&kept) {
            return Ok(kept);
        }
        return shrink_animation(b, mime, w, h);
    }
    // Image fixe : toujours réencodée, donc sans données cachées. Une photo garde le bon sens.
    let img = images::decode_oriented(b).map_err(|_| unreadable())?;
    for side in [STICKER_SIDE, 256, 192, 128] {
        let small = if img.width() > side || img.height() > side { img.resize(side, side, FilterType::Lanczos3) } else { img.clone() };
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(small.to_rgba8()).write_to(&mut Cursor::new(&mut out), ImageFormat::Png)?;
        if out.len() as u64 <= STICKER_SIZE {
            return Ok(out);
        }
    }
    Err("Cette image est trop lourde.".into())
}

/// (image, durée en ms) de chaque étape, réduites à `side`.
fn frames(b: &[u8], mime: &str, side: u32, pixels: u64) -> Res<Vec<(RgbaImage, u16)>> {
    let bad = |_| Fail::from("Cette animation n'est pas lisible.");
    let all = match mime {
        "image/gif" => GifDecoder::new(Cursor::new(b)).map_err(bad)?.into_frames(),
        "image/png" => PngDecoder::new(Cursor::new(b)).map_err(bad)?.apng().map_err(bad)?.into_frames(),
        _ => WebPDecoder::new(Cursor::new(b)).map_err(bad)?.into_frames(),
    };
    let mut out = Vec::new();
    for f in all {
        let f = f.map_err(bad)?;
        if out.len() >= MAX_FRAMES || (out.len() as u64 + 1) * pixels > MAX_PIXELS {
            return Err("Cette animation est trop longue.".into());
        }
        let (n, d) = f.delay().numer_denom_ms();
        let img = DynamicImage::ImageRgba8(f.into_buffer());
        let img = if img.width() > side || img.height() > side { img.resize(side, side, FilterType::Triangle) } else { img };
        out.push((img.to_rgba8(), (n / d.max(1)).min(u16::MAX as u32) as u16));
    }
    if out.is_empty() { Err("Cette animation n'est pas lisible.".into()) } else { Ok(out) }
}

/// Réécrit une animation trop grande en PNG animé.
fn shrink_animation(b: &[u8], mime: &str, w: u32, h: u32) -> Res<Vec<u8>> {
    let failed = |_| Fail::from("Impossible de réduire cette animation.");
    for side in [STICKER_SIDE, 240, 176, 128] {
        let all = frames(b, mime, side, w as u64 * h as u64)?;
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, all[0].0.width(), all[0].0.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_animated(all.len() as u32, 0).map_err(failed)?;
        let mut writer = enc.write_header().map_err(failed)?;
        for (img, ms) in &all {
            writer.set_frame_delay(*ms, 1000).map_err(failed)?;
            writer.write_image_data(img.as_raw()).map_err(failed)?;
        }
        writer.finish().map_err(failed)?;
        if out.len() as u64 <= STICKER_SIZE {
            return Ok(out);
        }
    }
    Err("Animation trop lourde : 512 Kio au plus. Essaie une animation plus courte.".into())
}

impl State {
    /// Une identité séparée n'a pas mes autocollants : les y envoyer la relierait à moi.
    fn own_stickers(&self) -> Res<()> {
        if self.persona { Err("Tes autocollants ne sont pas disponibles sous une identité séparée.".into()) } else { Ok(()) }
    }

    pub fn my_stickers(&self) -> Res<Vec<(String, MySticker)>> {
        let mut v = self.store.list_records::<MySticker>("mysticker")?;
        v.sort_by(|a, b| (a.1.at, &a.0).cmp(&(b.1.at, &b.0)));
        Ok(v)
    }

    pub fn view_my_stickers(&self) -> Res<Vec<MyStickerView>> {
        Ok(self
            .my_stickers()?
            .into_iter()
            .map(|(id, s)| MyStickerView { url: format!("{}/k/{id}", super::view::BLOB_BASE), animated: images::is_animated(&s.bytes), id, name: s.name })
            .collect())
    }

    pub fn my_sticker(&self, id: &str) -> Option<MySticker> {
        ids::valid_hex(id, 64).then(|| self.store.get_record("mysticker", id).ok().flatten()).flatten()
    }

    /// `bytes` : sortie de [`clean`]. Renvoie l'identifiant (l'empreinte).
    pub fn add_my_sticker(&mut self, name: &str, bytes: Vec<u8>) -> Res<String> {
        self.own_stickers()?;
        if !is_sticker(&bytes) {
            return Err("Cette image n'est pas lisible.".into());
        }
        let name = name_of(name)?;
        let id = hex::encode(blake3::hash(&bytes).as_bytes());
        if self.my_sticker(&id).is_some() {
            return Err("Cet autocollant est déjà dans les tiens.".into());
        }
        if self.my_stickers()?.len() >= MAX_MY_STICKERS {
            return Err("60 autocollants au plus : supprimes-en un d'abord.".into());
        }
        self.store.put_record("mysticker", &id, &MySticker { name, at: now_ms(), bytes })?;
        Ok(id)
    }

    pub fn rename_my_sticker(&mut self, id: &str, name: &str) -> Res<()> {
        let mut s = self.my_sticker(id).ok_or(Fail::from("Cet autocollant n'existe plus."))?;
        s.name = name_of(name)?;
        Ok(self.store.put_record("mysticker", id, &s)?)
    }

    pub fn delete_my_sticker(&mut self, id: &str) -> Res<()> {
        if !ids::valid_hex(id, 64) {
            return Err("Cet autocollant n'existe plus.".into());
        }
        self.store.delete_record("mysticker", id)?;
        self.need_compact = true;
        Ok(())
    }

    /// Depuis un fichier de secours : mêmes bornes que pour un ajout.
    pub fn restore_stickers(&self, list: Vec<(String, MySticker)>) {
        for (id, s) in list.into_iter().take(MAX_MY_STICKERS) {
            if is_sticker(&s.bytes) && sticker_name_ok(&s.name) && id == hex::encode(blake3::hash(&s.bytes).as_bytes()) {
                let _ = self.store.put_record("mysticker", &id, &s);
            }
        }
    }

    /// `bytes` : sortie de [`clean`].
    pub fn add_server_sticker(&mut self, space: &str, name: &str, bytes: &[u8]) -> Res<Option<ServerSticker>> {
        if !is_sticker(bytes) {
            return Err("Cette image n'est pas lisible.".into());
        }
        let name = name_of(name)?;
        let st = self.spaces.get(space).map(|s| s.log.state()).ok_or(Fail::from("serveur introuvable"))?;
        if st.emojis.values().filter(|e| e.sticker.is_some()).count() >= MAX_SERVER_STICKERS {
            return Err("50 autocollants au plus sur un serveur.".into());
        }
        if st.emojis.len() >= MAX_EMOJIS {
            return Err("Ce serveur a déjà 100 emojis et autocollants en tout : supprimes-en un.".into());
        }
        // Une version plus ancienne le voit parmi les emojis : un nom d'emoji libre.
        let base: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(24).collect();
        let base = if base.len() < 2 { "autocollant".to_string() } else { base };
        let taken = |n: &str| st.emojis.values().any(|e| e.name.eq_ignore_ascii_case(n));
        let emoji = std::iter::once(base.clone()).chain((2..).map(|i| format!("{base}_{i}"))).find(|n| !taken(n)).unwrap_or(base.clone());
        let animated = images::is_animated(bytes);
        let h = self.add_asset(bytes)?;
        let tail = extra::tail(&EmojiExtra { sticker: Some(Sticker { name }) });
        let op = match self.server_op_with(space, ServerOpKind::CreateEmoji { name: emoji, blob: hex::encode(h), animated }, tail) {
            Ok(op) => op,
            Err(x) => {
                self.drop_unused_asset(&h);
                return Err(x);
            }
        };
        let id = ids::child('e', &op);
        Ok(self.view_server(space).and_then(|s| s.stickers.into_iter().find(|x| x.id == id)))
    }

    /// Octets et nom d'un autocollant à envoyer : d'un serveur (`from`), sinon un des miens.
    fn sticker_to_send(&self, id: &str, from: Option<&str>) -> Res<(String, Vec<u8>)> {
        let gone = || Fail::from("Cet autocollant n'existe plus.");
        let (name, bytes) = match from {
            None => {
                self.own_stickers()?;
                let s = self.my_sticker(id).ok_or_else(gone)?;
                (s.name, s.bytes)
            }
            Some(space) => {
                let e = self.spaces.get(space).and_then(|s| s.log.state().emojis.get(id)).ok_or_else(gone)?;
                let name = e.sticker.clone().ok_or_else(gone)?;
                let bytes: Vec<u8> = self.store.get_record("asset", &e.blob)?.ok_or(Fail::from("Cet autocollant n'est pas encore arrivé."))?;
                (name, bytes)
            }
        };
        if !is_sticker(&bytes) {
            return Err("Cet autocollant est trop grand pour être envoyé.".into());
        }
        Ok((name, bytes))
    }
}

impl Engine {
    pub async fn send_sticker(&self, chan: &str, id: String, from: Option<String>, reply_to: Option<String>) -> Res<Message> {
        let (name, bytes) = {
            let mut st = self.st.lock().await;
            st.check_slowmode(chan)?;
            st.sticker_to_send(&id, from.as_deref())?
        };
        let ext = match images::mime_of(&bytes) {
            Some("image/gif") => "gif",
            Some("image/webp") => "webp",
            _ => "png",
        };
        let staged = format!("staged:{}", hex::encode(declined_crypto::random_id()));
        self.staged.lock().unwrap().insert(staged.clone(), (format!("autocollant.{ext}"), bytes));
        let (file, mut rec, meta) = self.prepare_file(&staged).await?;
        let mut st = self.st.lock().await;
        (rec.author, rec.chan) = (st.me.clone(), chan.into());
        st.store.put_record("file", &file, &rec)?;
        let extra = PostExtra { sticker: Some(Sticker { name }), ..Default::default() };
        let r = st.send_message_with(chan, "", reply_to, vec![meta], false, false, extra);
        if r.is_err() {
            st.forget_file(&file);
        }
        r
    }

    /// Le contenu d'une pièce jointe reçue, réécrit, pour la garder parmi mes autocollants.
    pub async fn sticker_attachment(self: &std::sync::Arc<Self>, id: &str) -> Res<Vec<u8>> {
        let size = self.st.lock().await.ready(id).map(|r| r.size).ok_or(Fail::from("Ce fichier n'est pas encore arrivé."))?;
        if size > STICKER_SIZE {
            return Err("Cette image est trop lourde pour un autocollant.".into());
        }
        let (me, path) = (self.clone(), format!("f/{id}"));
        tokio::task::spawn_blocking(move || clean(&me.read_blob(&path, None)?.data)).await.map_err(|e| Fail(e.to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::gif::GifEncoder, Delay, Frame, Rgba};

    fn still(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(w, h, Rgba([9, 90, 200, 180]))).write_to(&mut Cursor::new(&mut out), format).unwrap();
        out
    }

    fn animation(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = GifEncoder::new(&mut out);
        for i in 0..4u8 {
            let img = RgbaImage::from_pixel(w, h, Rgba([i * 60, 20, 20, 255]));
            enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(80, 1))).unwrap();
        }
        drop(enc);
        out
    }

    #[test]
    fn pictures_are_reduced_and_rewritten() {
        for format in [ImageFormat::Png, ImageFormat::WebP, ImageFormat::Gif] {
            let out = clean(&still(900, 450, format)).unwrap();
            assert!(is_sticker(&out));
            assert_eq!(dimensions(&out), Some((320, 160)));
        }
        let mut jpeg = Vec::new();
        DynamicImage::ImageRgb8(image::RgbImage::new(4000, 3000)).write_to(&mut Cursor::new(&mut jpeg), ImageFormat::Jpeg).unwrap();
        let photo = clean(&jpeg).unwrap();
        assert!(is_sticker(&photo) && images::mime_of(&photo) == Some("image/png"), "une photo de téléphone convient");
        assert_eq!(dimensions(&photo), Some((320, 240)));
        assert!(clean(b"MZ pas une image").is_err() && clean(&vec![0; 9 << 20]).is_err());
        assert!(clean(&still(5000, 2, ImageFormat::Png)).is_err(), "côté démesuré");
    }

    #[test]
    fn animations_stay_animated() {
        let small = clean(&animation(100, 100)).unwrap();
        assert!(images::is_animated(&small) && images::mime_of(&small) == Some("image/gif"));
        let big = clean(&animation(640, 320)).unwrap();
        assert!(is_sticker(&big) && images::is_animated(&big));
        assert_eq!(dimensions(&big), Some((320, 160)));
        // Le résultat se relit, avec toutes ses étapes, et la réécriture est stable.
        let steps = frames(&big, "image/png", 320, 320 * 160).unwrap();
        assert_eq!((steps.len(), steps[0].1), (4, 80));
        assert_eq!(clean(&big).unwrap(), big);
        assert!(!is_sticker(&animation(640, 320)));
    }
}
