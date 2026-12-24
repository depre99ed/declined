//! Le dessin : une image 32 bits à alpha prémultiplié, calculée ici. GDI ne sert qu'au texte, pour donner
//! la forme des lettres (il ne sait pas écrire dans un canal alpha).

use std::collections::HashMap;
use std::ptr::null_mut;
use std::sync::Arc;

use windows_sys::Win32::Foundation::{RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush, GetTextExtentPoint32W, SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
    DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD, HBITMAP, HDC, HFONT, TRANSPARENT,
};

use super::{Avatar, Person, Scene, AVATAR};

type Rgb = [u8; 3];
// Les couleurs de l'appli (tokens.css) ; le cadre reste sombre quel que soit le thème, il est posé sur un jeu.
const PILL: Rgb = [17, 18, 20];
const PILL_ALPHA: f32 = 0.84;
const TEXT: Rgb = [219, 222, 225];
const MUTED: Rgb = [181, 186, 193];
const ONLINE: Rgb = [35, 165, 90];
const WHITE: Rgb = [255, 255, 255];

/// Icônes Lucide « mic-off » et « headphone-off » (grille de 24).
const MIC_OFF: [&str; 6] = ["M12 19v3", "M15 9.34V5a3 3 0 0 0-5.68-1.33", "M16.95 16.95A7 7 0 0 1 5 12v-2", "M18.89 13.23A7 7 0 0 0 19 12v-2", "m2 2 20 20", "M9 9v3a3 3 0 0 0 5.12 2.12"];
const HEADPHONE_OFF: [&str; 5] = [
    "M21 14h-1.343",
    "M9.128 3.47A9 9 0 0 1 21 12v3.343",
    "m2 2 20 20",
    "M20.414 20.414A2 2 0 0 1 19 21h-1a2 2 0 0 1-2-2v-3",
    "M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 2.636-6.364",
];

/// Image prémultipliée, un pixel = 0xAARRGGBB (l'ordre BVRA attendu par `UpdateLayeredWindow`).
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

impl Image {
    fn new(w: i32, h: i32) -> Image {
        Image { w, h, px: vec![0; (w * h) as usize] }
    }

    /// Pose une couleur par-dessus, `a` de 0 à 1.
    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.px[(y * self.w + x) as usize];
        let mix = |src: f32, shift: u32| ((src * a + ((*p >> shift) & 255) as f32 * (1.0 - a)).round() as u32).min(255) << shift;
        *p = mix(255.0, 24) | mix(c[0] as f32, 16) | mix(c[1] as f32, 8) | mix(c[2] as f32, 0);
    }

    /// Couvre la zone avec `cover(x, y)`, la couverture au centre de chaque pixel.
    fn paint(&mut self, area: [f32; 4], c: Rgb, alpha: f32, cover: impl Fn(f32, f32) -> f32) {
        let [x0, y0, x1, y1] = area;
        for y in y0.floor() as i32..y1.ceil() as i32 {
            for x in x0.floor() as i32..x1.ceil() as i32 {
                self.blend(x, y, c, cover(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0) * alpha);
            }
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, r: f32, c: Rgb) {
        self.paint([cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0], c, 1.0, |x, y| r - (x - cx).hypot(y - cy) + 0.5);
    }

    fn ring(&mut self, cx: f32, cy: f32, inner: f32, outer: f32, c: Rgb) {
        self.paint([cx - outer - 1.0, cy - outer - 1.0, cx + outer + 1.0, cy + outer + 1.0], c, 1.0, |x, y| {
            let d = (x - cx).hypot(y - cy);
            (outer - d + 0.5).min(d - inner + 0.5)
        });
    }

    fn rounded(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, alpha: f32) {
        let (cx, cy, hw, hh) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        self.paint([x, y, x + w, y + h], c, alpha, |px, py| {
            let (dx, dy) = ((px - cx).abs() - hw, (py - cy).abs() - hh);
            r - dx.max(0.0).hypot(dy.max(0.0)) - dx.max(dy).min(0.0) + 0.5
        });
    }

    /// Photo dans un rond : 9 prises par pixel, pour réduire sans crénelage.
    fn photo(&mut self, a: &Avatar, x: f32, y: f32, size: f32) {
        let (r, side) = (size / 2.0, AVATAR as f32);
        let (cx, cy) = (x + r, y + r);
        for py in y.floor() as i32..(y + size).ceil() as i32 {
            for px in x.floor() as i32..(x + size).ceil() as i32 {
                let cover = (r - (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy) + 0.5).clamp(0.0, 1.0);
                if cover == 0.0 {
                    continue;
                }
                let mut sum = [0u32; 4];
                for (i, j) in (0..3).flat_map(|i| (0..3).map(move |j| (i, j))) {
                    let at = |p: i32, o: f32, k: i32| (((p as f32 - o + (k as f32 + 0.5) / 3.0) / size * side) as i32).clamp(0, AVATAR as i32 - 1) as usize;
                    let s = &a.0[(at(py, y, j) * AVATAR as usize + at(px, x, i)) * 4..][..4];
                    let al = s[3] as u32;
                    (0..3).for_each(|c| sum[c] += s[c] as u32 * al);
                    sum[3] += al;
                }
                if sum[3] > 0 {
                    let rgb = [0, 1, 2].map(|c| (sum[c] / sum[3]) as u8);
                    self.blend(px, py, rgb, cover * sum[3] as f32 / (9.0 * 255.0));
                }
            }
        }
    }

    /// Icône : des traits arrondis de 2 unités sur 24.
    fn icon(&mut self, paths: &[&str], x: f32, y: f32, size: f32, c: Rgb) {
        let k = size / 24.0;
        let lines: Vec<Vec<(f32, f32)>> = paths.iter().map(|p| flatten(p).into_iter().map(|(u, v)| (x + u * k, y + v * k)).collect()).collect();
        let half = k.max(0.7);
        self.paint([x, y, x + size, y + size], c, 1.0, |px, py| {
            let d = lines.iter().flat_map(|l| l.windows(2)).map(|s| distance((px, py), s[0], s[1])).fold(f32::MAX, f32::min);
            half - d + 0.5
        });
    }

    /// Masque de lettres (0 à 255) teinté et posé à `(x, y)`.
    fn letters(&mut self, m: &Mask, x: i32, y: i32, c: Rgb) {
        for j in 0..m.h {
            for i in 0..m.w {
                self.blend(x + i, y + j, c, m.a[(j * m.w + i) as usize] as f32 / 255.0);
            }
        }
    }

}

fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Un tracé SVG (M, L, H, V, A, en absolu ou relatif) en suite de points. Pour nos icônes seulement.
fn flatten(path: &str) -> Vec<(f32, f32)> {
    let mut tokens = Vec::new();
    let mut number = String::new();
    for ch in path.chars().chain([' ']) {
        let digit = ch.is_ascii_digit();
        let joins = digit || (ch == '.' && !number.contains('.'));
        if !joins && !number.is_empty() {
            tokens.push(Err(number.parse::<f32>().unwrap_or(0.0)));
            number.clear();
        }
        if joins || ch == '-' || ch == '.' {
            number.push(ch);
        } else if ch.is_ascii_alphabetic() {
            tokens.push(Ok(ch));
        }
    }
    let (mut out, mut at, mut cmd, mut i) = (Vec::new(), (0.0f32, 0.0f32), 'M', 0);
    while i < tokens.len() {
        if let Ok(c) = tokens[i] {
            cmd = c;
            i += 1;
        }
        let mut next = || {
            let v = tokens.get(i).and_then(|t| t.err()).unwrap_or(0.0);
            i += 1;
            v
        };
        let base = if cmd.is_ascii_lowercase() { at } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            'M' | 'L' => {
                at = (base.0 + next(), base.1 + next());
                out.push(at);
                cmd = if cmd.is_ascii_lowercase() { 'l' } else { 'L' };
            }
            'H' => {
                at.0 = base.0 + next();
                out.push(at);
            }
            'V' => {
                at.1 = base.1 + next();
                out.push(at);
            }
            'A' => {
                let (r, _rot, large, sweep) = (next(), (next(), next()).1, next() != 0.0, next() != 0.0);
                let end = (base.0 + next(), base.1 + next());
                arc(&mut out, at, end, r, large, sweep);
                at = end;
            }
            _ => break,
        }
    }
    out
}

/// Arc de cercle au format SVG (rayons égaux, sans rotation).
fn arc(out: &mut Vec<(f32, f32)>, a: (f32, f32), b: (f32, f32), r: f32, large: bool, sweep: bool) {
    let (hx, hy) = ((a.0 - b.0) / 2.0, (a.1 - b.1) / 2.0);
    let d2 = hx * hx + hy * hy;
    if d2 == 0.0 {
        return;
    }
    let r = r.max(d2.sqrt());
    let k = ((r * r - d2).max(0.0) / d2).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = ((a.0 + b.0) / 2.0 + k * hy, (a.1 + b.1) / 2.0 - k * hx);
    let from = (a.1 - cy).atan2(a.0 - cx);
    let mut turn = (b.1 - cy).atan2(b.0 - cx) - from;
    let full = std::f32::consts::TAU;
    if sweep && turn < 0.0 {
        turn += full;
    } else if !sweep && turn > 0.0 {
        turn -= full;
    }
    out.extend((1..=12).map(|i| {
        let t = from + turn * i as f32 / 12.0;
        (cx + r * t.cos(), cy + r * t.sin())
    }));
}

struct Mask {
    w: i32,
    h: i32,
    a: Vec<u8>,
}

/// Surface GDI en mémoire (aucune fenêtre) où les lettres sont écrites en blanc sur noir.
pub struct Text {
    dc: HDC,
}

impl Text {
    pub fn new() -> Option<Text> {
        // SAFETY: un contexte de mémoire, détruit avec la structure.
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        (!dc.is_null()).then_some(Text { dc })
    }

    fn font(&self, px: i32) -> HFONT {
        let face: Vec<u16> = "Segoe UI Semibold".encode_utf16().chain([0]).collect();
        // SAFETY: nom terminé par zéro ; la police est détruite par l'appelant.
        unsafe { CreateFontW(-px, 0, 0, 0, FW_SEMIBOLD as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, ANTIALIASED_QUALITY as u32, 0, face.as_ptr()) }
    }

    /// Lettres de `text` dans au plus `max` × `h` pixels (coupé par « … »). `center` : au milieu de `max`.
    fn mask(&self, text: &str, px: i32, max: i32, h: i32, center: bool) -> Mask {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let font = self.font(px);
        // SAFETY: la surface créée ici fait `max` × `h` pixels de 4 octets ; elle n'est lue qu'après `GdiFlush`,
        // puis libérée avec la police après avoir été retirée du contexte.
        unsafe {
            let old_font = SelectObject(self.dc, font);
            let mut size = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
            let w = if center { max } else { size.cx.clamp(1, max) };
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() },
                ..std::mem::zeroed()
            };
            let mut bits = null_mut();
            let surface: HBITMAP = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let mut a = vec![0u8; (w * h) as usize];
            if !surface.is_null() && !bits.is_null() {
                let old = SelectObject(self.dc, surface);
                SetBkMode(self.dc, TRANSPARENT as _);
                SetTextColor(self.dc, 0x00ff_ffff);
                let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
                let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | if center { DT_CENTER } else { DT_END_ELLIPSIS };
                DrawTextW(self.dc, wide.as_ptr(), wide.len() as i32, &mut r, flags);
                GdiFlush();
                let pixels = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize);
                a.iter_mut().zip(pixels).for_each(|(a, p)| *a = (*p >> 8) as u8);
                SelectObject(self.dc, old);
                DeleteObject(surface);
            }
            SelectObject(self.dc, old_font);
            DeleteObject(font);
            Mask { w, h, a }
        }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: notre contexte, plus rien n'y est sélectionné.
        unsafe { DeleteDC(self.dc) };
    }
}

fn hex(c: &str) -> Rgb {
    let n = c.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()).unwrap_or(0x607d8b);
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

/// Dessine le cadre. `dpi` : mise à l'échelle de l'écran (1 = 96 points par pouce).
/// Une ligne par personne : avatar rond, puis son nom et ses icônes sur une plaque sombre ; en miroir à droite.
pub fn render(scene: &Scene, avatars: &HashMap<String, Option<Arc<Avatar>>>, dpi: f32, text: &Text) -> Image {
    let k = scene.scale * dpi.clamp(0.5, 5.0);
    let px = |v: f32| (v * k).round();
    let (row, avatar, gap, space) = (px(36.0), px(28.0), px(4.0), px(4.0));
    let (pill_h, pad, icon, icon_gap, name_max) = (px(26.0), px(9.0), px(15.0), px(5.0), px(150.0));
    let rows: Vec<(&Person, Mask, f32)> = scene
        .people
        .iter()
        .map(|p| {
            let name = text.mask(&p.name, px(14.0) as i32, name_max as i32, pill_h as i32, false);
            let icons = p.muted as u8 + p.deaf as u8;
            let pill = pad * 2.0 + name.w as f32 + icons as f32 * (icon_gap + icon);
            (p, name, pill)
        })
        .collect();
    let width = rows.iter().map(|r| row + gap + r.2).fold(1.0, f32::max);
    let height = (rows.len() as f32 * (row + space) - space).max(1.0);
    let mut img = Image::new(width as i32, height as i32);
    for (i, (p, name, pill)) in rows.iter().enumerate() {
        let top = i as f32 * (row + space);
        let left = if scene.right { width - row } else { 0.0 };
        let (cx, cy, r) = (left + row / 2.0, top + row / 2.0, avatar / 2.0);
        match p.avatar.as_ref().and_then(|u| avatars.get(u)).and_then(|a| a.as_ref()) {
            Some(a) => {
                // Un fond sombre sous les photos transparentes : elles restent lisibles sur un jeu clair.
                img.disc(cx, cy, r, PILL);
                img.photo(a, cx - r, cy - r, avatar);
            }
            None => {
                img.disc(cx, cy, r, hex(&p.color));
                let initial: String = p.name.chars().take(1).flat_map(char::to_uppercase).collect();
                let m = text.mask(&initial, px(14.0) as i32, avatar as i32, avatar as i32, true);
                img.letters(&m, (cx - r) as i32, (cy - r) as i32, WHITE);
            }
        }
        if p.speaking {
            let w = (2.0 * k).max(2.0);
            img.ring(cx, cy, r + k.max(1.0) * 0.75, r + k.max(1.0) * 0.75 + w, ONLINE);
        }
        let x = if scene.right { width - row - gap - pill } else { row + gap };
        let y = (cy - pill_h / 2.0).round();
        img.rounded(x, y, *pill, pill_h, px(6.0), PILL, PILL_ALPHA);
        let ink = if p.speaking { WHITE } else if p.muted || p.deaf { MUTED } else { TEXT };
        img.letters(name, (x + pad) as i32, y as i32, ink);
        let mut ix = x + pad + name.w as f32 + icon_gap;
        for (on, paths) in [(p.muted, &MIC_OFF[..]), (p.deaf, &HEADPHONE_OFF[..])] {
            if on {
                img.icon(paths, ix, (cy - icon / 2.0).round(), icon, MUTED);
                ix += icon + icon_gap;
            }
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(names: &[&str], right: bool) -> Scene {
        let colors = ["#3b6ef5", "#23a55a", "#e67e22", "#9b59b6", "#e91e63", "#1abc9c", "#f0b232", "#c0392b"];
        let people = names.iter().enumerate().map(|(i, n)| Person { name: (*n).into(), color: colors[i % 8].into(), avatar: (i == 1).then(|| "photo".into()), muted: i == 2 || i == 3, deaf: i == 3, speaking: i == 0 || i == 5 }).collect();
        Scene { people, right, bottom: false, scale: 1.0, alpha: 230 }
    }

    fn avatars() -> HashMap<String, Option<Arc<Avatar>>> {
        let px = (0..AVATAR * AVATAR).flat_map(|i| {
            let (x, y) = (i % AVATAR, i / AVATAR);
            [(x * 2) as u8, (y * 2) as u8, if (x / 12 + y / 12) % 2 == 0 { 220 } else { 60 }, 255]
        });
        HashMap::from([("photo".to_string(), Some(Arc::new(Avatar(px.collect()))))])
    }

    const EIGHT: [&str; 8] = ["Camille", "Zoé Lefèvre-Çağlar", "Un nom beaucoup trop long pour tenir", "Bob & Alice", "Éloïse 🎮✨", "日本語の名前", "שלום", "jq"];

    /// Écrit l'image sur un fond façon jeu (dégradé clair → sombre) dans le dossier donné, pour la relire.
    fn save(img: &Image, alpha: u8, name: &str) {
        let Some(dir) = std::env::var_os("DECLINED_APERCU") else { return };
        let (w, h) = (img.w as u32 + 32, img.h as u32 + 32);
        let out = image::RgbImage::from_fn(w, h, |x, y| {
            let bg = 230 - (x * 200 / w) as i32;
            let bg = [bg as f32, (bg + 10) as f32, (bg - 10).max(0) as f32];
            let (i, j) = (x as i32 - 16, y as i32 - 16);
            let p = if i >= 0 && j >= 0 && i < img.w && j < img.h { img.px[(j * img.w + i) as usize] } else { 0 };
            let o = alpha as f32 / 255.0;
            let a = (p >> 24) as f32 / 255.0 * o;
            image::Rgb([16, 8, 0].map(|s| (((p >> s) & 255) as f32 * o + bg[2 - s as usize / 8] * (1.0 - a)).round() as u8))
        });
        out.save(std::path::Path::new(&dir).join(name)).unwrap();
    }

    #[test]
    fn draws_one_and_eight_people_at_two_scales() {
        let text = Text::new().unwrap();
        let av = avatars();
        for (names, label) in [(&EIGHT[..1], "1"), (&EIGHT[..], "8")] {
            for (dpi, right) in [(1.0, false), (1.5, false), (1.5, true)] {
                let s = scene(names, right);
                let img = render(&s, &av, dpi, &text);
                assert!(img.px.iter().all(|p| [16, 8, 0].iter().all(|s| (p >> s) & 255 <= p >> 24)), "alpha prémultiplié");
                assert!(img.px[0] >> 24 == 0, "coin transparent");
                assert!(img.w as f32 <= 300.0 * dpi && img.h as f32 <= (40.0 * names.len() as f32) * dpi);
                save(&img, s.alpha, &format!("jeu-{label}-{}{}.png", (dpi * 100.0) as u32, if right { "-droite" } else { "" }));
            }
        }
    }

    #[test]
    fn a_frame_is_cheap() {
        let text = Text::new().unwrap();
        let av = avatars();
        let s = Scene { scale: 1.25, ..scene(&EIGHT, false) };
        let big = render(&s, &av, 2.0, &text);
        let start = std::time::Instant::now();
        for _ in 0..20 {
            render(&s, &av, 2.0, &text);
        }
        let ms = start.elapsed().as_secs_f64() * 50.0;
        // La plus grande image possible : 8 personnes, grande taille, écran à 200 %. La fenêtre en garde deux copies.
        let kb = big.px.len() * 4 / 1024;
        println!("affichage en jeu : {} × {} px, {kb} Kio par copie, {ms:.2} ms par image", big.w, big.h);
        assert!(kb * 2 + av.len() * (AVATAR * AVATAR * 4) as usize / 1024 < 10 * 1024);
        assert!(ms < 60.0);
    }

    #[test]
    fn icon_paths_stay_in_their_grid() {
        for p in MIC_OFF.iter().chain(&HEADPHONE_OFF) {
            let points = flatten(p);
            assert!(points.len() >= 2 && points.iter().all(|(x, y)| (1.5..=22.5).contains(x) && (1.5..=22.5).contains(y)), "{p} {points:?}");
        }
    }
}
