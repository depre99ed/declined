//! Prépare un fichier pour le vocal : de l'Ogg Opus en paquets de 20 ms, et du H.264 pour l'image. Ce qui ne l'est pas
//! passe par ffmpeg, si l'hébergeur l'a installé.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use declined_core::engine::player::Video;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

/// Fichier prêt à lire. Celui que ffmpeg a produit est effacé dès qu'il a servi.
pub struct Ready(PathBuf, bool);

impl Ready {
    pub fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Ready {
    fn drop(&mut self) {
        if self.1 {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

/// Un fichier de ce PC, sous une forme que ffmpeg comprend (Windows : sans « \\\\?\\ »).
fn local(file: &Path) -> Result<(PathBuf, String), String> {
    if file.to_string_lossy().contains("://") {
        return Err("Donne un fichier de ce PC, pas une adresse : une adresse montrerait ton IP au site.".into());
    }
    let file = std::fs::canonicalize(file).map_err(|e| format!("{} : {e}", file.display()))?;
    let input = file.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    Ok((file, input))
}

/// `file` seul : une liste de lecture piégée ne peut pas lui faire ouvrir une adresse.
fn tool(name: &str) -> Command {
    let mut c = Command::new(name);
    if name == "ffmpeg" {
        c.arg("-nostdin");
    }
    c.args(["-v", "error", "-protocol_whitelist", "file"]).stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // sans fenêtre
    c
}

async fn run(mut c: Command, seconds: u64) -> Result<Vec<u8>, String> {
    match tokio::time::timeout(std::time::Duration::from_secs(seconds), c.stdout(Stdio::piped()).stderr(Stdio::piped()).output()).await {
        Err(_) => Err("ffmpeg a mis trop de temps à préparer ce fichier.".into()),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => Err("Pour jouer ce fichier, installe ffmpeg, ou donne un fichier .ogg (Opus, paquets de 20 ms).".into()),
        Ok(Err(e)) => Err(format!("ffmpeg : {e}")),
        Ok(Ok(o)) if !o.status.success() => Err(format!("ffmpeg n'a pas pu lire ce fichier : {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or(""))),
        Ok(Ok(o)) => Ok(o.stdout),
    }
}

fn fresh(dir: &Path) -> PathBuf {
    dir.join(format!("son-{}.ogg", declined_crypto::random_id().iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

const OPUS: [&str; 6] = ["-c:a", "libopus", "-b:a", "96k", "-frame_duration", "20"];

pub async fn opus(file: &Path, volume: f64, dir: &Path) -> Result<Ready, String> {
    let (file, input) = local(file)?;
    if !(0.0..=2.0).contains(&volume) {
        return Err("Le volume va de 0 à 2.".into());
    }
    let ready = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("ogg") || e.eq_ignore_ascii_case("opus"));
    if ready && volume == 1.0 && std::fs::read(&file).is_ok_and(|b| declined_core::engine::sounds::track(&b).is_ok()) {
        return Ok(Ready(file, false));
    }
    let done = Ready(fresh(dir), true);
    let mut c = tool("ffmpeg");
    c.args(["-i", &input, "-vn", "-sn", "-dn", "-map_metadata", "-1", "-t", "10800", "-ac", "2", "-ar", "48000", "-filter:a", &format!("volume={volume}")]).args(OPUS).arg("-y").arg(&done.0);
    run(c, 300).await?;
    Ok(done)
}

const FPS: u8 = 30;

/// (son, images). L'image est compressée à mesure qu'elle est jouée : un film ne remplit pas le disque.
pub async fn video(file: &Path, volume: f64, height: u32, dir: &Path) -> Result<(Ready, Video), String> {
    let (path, input) = local(file)?;
    let mut c = tool("ffprobe");
    c.args(["-of", "json", "-show_entries", "format=duration:stream=codec_type,width,height:stream_side_data=rotation", &input]);
    let info: serde_json::Value = serde_json::from_slice(&run(c, 30).await?).map_err(|_| "ffprobe n'a pas compris ce fichier.".to_string())?;
    let streams = info["streams"].as_array().cloned().unwrap_or_default();
    let v = streams.iter().find(|s| s["codec_type"] == "video").ok_or("Ce fichier n'a pas d'image.")?;
    let turned = v["side_data_list"].as_array().into_iter().flatten().any(|d| d["rotation"].as_i64().is_some_and(|r| r % 180 != 0));
    let size = |k: &str| v[k].as_u64().filter(|n| (1..=16_000).contains(n)).ok_or("Dimensions inconnues.");
    let (mut w, mut h) = (size("width")?, size("height")?);
    if turned {
        (w, h) = (h, w);
    }
    let seconds: f64 = info["format"]["duration"].as_str().and_then(|d| d.parse().ok()).filter(|d: &f64| d.is_finite() && *d > 0.0).unwrap_or(10_800.0).min(10_800.0);
    let nh = (h.min(height.clamp(144, 1080) as u64) / 2 * 2).max(2);
    let nw = ((w * nh / h) / 2 * 2).clamp(2, 3840);

    let sound = if streams.iter().any(|s| s["codec_type"] == "audio") {
        opus(&path, volume, dir).await?
    } else {
        // Sans piste de son, c'est un silence de la bonne durée qui donne le rythme.
        let done = Ready(fresh(dir), true);
        let mut c = Command::new("ffmpeg");
        #[cfg(windows)]
        c.creation_flags(0x0800_0000);
        c.stdin(Stdio::null()).kill_on_drop(true).args(["-nostdin", "-v", "error", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo", "-t", &format!("{seconds:.2}")]).args(OPUS).arg("-y").arg(&done.0);
        run(c, 120).await?;
        done
    };

    let rate = match nh { 0..=480 => 1200, 481..=720 => 2500, _ => 4500 };
    let level = if nh > 720 { ("4.0", "28") } else { ("3.1", "1f") };
    let mut c = tool("ffmpeg");
    c.args(["-i", &input, "-an", "-sn", "-dn", "-map_metadata", "-1", "-t", "10800", "-vf", &format!("scale={nw}:{nh},setsar=1,fps={FPS},format=yuv420p")]);
    c.args(["-c:v", "libx264", "-preset", "veryfast", "-profile:v", "main", "-level", level.0, "-bf", "0", "-g", &FPS.to_string(), "-sc_threshold", "0"]);
    c.args(["-b:v", &format!("{rate}k"), "-maxrate", &format!("{rate}k"), "-bufsize", &format!("{rate}k"), "-threads", "4", "-bsf:v", "h264_metadata=aud=insert", "-f", "h264", "pipe:1"]);
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("ffmpeg : {e}"))?;
    let mut out = child.stdout.take().ok_or("ffmpeg")?;
    let (tx, frames) = tokio::sync::mpsc::channel(FPS as usize);
    tokio::spawn(async move {
        let (mut buf, mut part) = (Vec::new(), vec![0; 64 << 10]);
        // Le lecteur s'arrête : l'envoi échoue, et ffmpeg est arrêté avec cette tâche.
        while let Ok(n) = out.read(&mut part).await {
            buf.extend_from_slice(&part[..n]);
            while let Some(end) = next_image(&buf, n == 0) {
                let rest = buf.split_off(end);
                if tx.send(std::mem::replace(&mut buf, rest)).await.is_err() {
                    return;
                }
            }
            if n == 0 || buf.len() > 16 << 20 {
                break;
            }
        }
        let _ = child.wait().await;
    });
    Ok((sound, Video { frames, codec: format!("avc1.4d00{}", level.1), width: nw as u16, height: nh as u16, fps: FPS }))
}

/// Fin de la première image de ce flux : là où commence la suivante, annoncée par un délimiteur (type 9).
fn next_image(b: &[u8], over: bool) -> Option<usize> {
    let mut i = 4;
    while i + 4 < b.len() {
        if b[i..i + 4] == [0, 0, 0, 1] && b[i + 4] & 0x1f == 9 {
            return Some(i);
        }
        i += 1;
    }
    (over && !b.is_empty()).then_some(b.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_is_cut_between_images() {
        let one = |t: u8| [&[0, 0, 0, 1, 9, 0xf0, 0, 0, 0, 1][..], &[t, 1, 2, 3]].concat();
        let mut b = [one(0x65), one(0x41), one(0x41)].concat();
        assert_eq!(next_image(&b, false), Some(14));
        b.drain(..28);
        assert_eq!((next_image(&b, false), next_image(&b, true), next_image(&[], true)), (None, Some(14), None));
    }
}
