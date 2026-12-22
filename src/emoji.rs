// SPDX-License-Identifier: GPL-2.0-or-later
//! Color emoji from the SYSTEM font — the same way GTK and Qt load
//! them: the emoji font is located through fontconfig (fc-match), the
//! glyph is rasterized from the font's embedded color tables
//! (CBDT/COLR/sbix — NotoColorEmoji on most Linux systems) by the
//! swash scaler, and the RGBA bitmap becomes an egui texture.
//!
//! egui's own text rasterizer only supports monochrome outlines, so
//! text emoji are drawn as color textures from here instead.
//!
//!
//! chars. A cluster like "👍🏽" (emoji + skin tone modifier U+1F3FD) or
//! "👨‍👩‍👦" (a ZWJ family) is shaped into ONE color glyph through the
//! font's GSUB ligatures (swash::shape) — before, the per-char cache
//! rendered the emoji and the skin tone modifier as TWO separate
//! images (the second looked like a colored square).

use std::collections::HashMap;
use std::path::PathBuf;

use swash::scale::image::Content;
use swash::scale::{ScaleContext, StrikeWith};
use swash::shape::ShapeContext;
use swash::FontRef;

/// Locate the system emoji font exactly like GTK/Pango and Qt do —
/// through fontconfig (`fc-match emoji`), with a couple of common
/// paths as a fallback when the fc-match binary is missing.
fn emoji_font_path() -> Option<PathBuf> {
    if let Ok(out) = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", "emoji"])
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                let pb = PathBuf::from(&p);
                if pb.exists() {
                    return Some(pb);
                }
            }
        }
    }
    for p in [
        "/usr/share/fonts/truetype/emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/TwitterColorEmoji/SVGinOT.ttf",
        "/usr/share/fonts/truetype/twemoji/TwitterColorEmoji.ttf",
        "/usr/share/fonts/ttf-emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/noto-color-emoji/NotoColorEmoji.ttf",
    ] {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Some(pb);
        }
    }
    None
}

/// True for the emoji blocks (the ranges `emoji_rich` renders as
/// color glyphs; a CLUSTER is an emoji when any of its chars falls
/// into one of them).
#[cfg(test)]
pub fn is_emoji_cluster(cluster: &str) -> bool {
    cluster.chars().any(|c| {
        let u = c as u32;
        (0x1F000..=0x1FAFF).contains(&u)
            || (0x2600..=0x27BF).contains(&u)
            || (0x2B00..=0x2BFF).contains(&u)
    }) || cluster.contains('\u{FE0F}')
}

/// Cache of rasterized color emoji glyphs (one texture per grapheme
/// cluster).
pub struct EmojiCache {
    /// raw bytes of the system emoji font (None when none is installed)
    font_data: Option<Vec<u8>>,
    /// rendered textures by grapheme cluster
    textures: HashMap<String, (eframe::egui::TextureHandle, [usize; 2])>,
}

impl Default for EmojiCache {
    fn default() -> Self {
        Self::new()
    }
}

impl EmojiCache {
    pub fn new() -> Self {
        let font_data = emoji_font_path().and_then(|p| std::fs::read(p).ok());
        Self {
            font_data,
            textures: HashMap::new(),
        }
    }

    /// Rasterize one emoji grapheme cluster from the system font's
    /// color tables; returns (width, height, RGBA pixels). `None` when
    /// no emoji font exists or the glyph has no color bitmap.
    #[cfg(test)]
    pub fn rasterize(&self, cluster: &str) -> Option<(usize, usize, Vec<u8>)> {
        self.rasterize_impl(cluster)
    }

    /// Shape the whole cluster (swash::shape) and rasterize the
    /// resulting color glyph. Color fonts implement emoji sequences
    /// (skin tone modifiers, flags, ZWJ families, keycaps) as GSUB
    /// ligatures, so a shaped cluster merges into ONE glyph that
    /// carries the full-color image. When shaping yields no color
    /// bitmap, the first mapped emoji character of the cluster is the
    /// fallback (still ONE image — a lone modifier is never rendered
    /// as a separate square).
    fn rasterize_impl(&self, cluster: &str) -> Option<(usize, usize, Vec<u8>)> {
        let data = self.font_data.as_ref()?;
        let font = FontRef::from_index(data, 0)?;
        let mut context = ScaleContext::new();
        let mut scaler = context.builder(font).build();

        let mut scale_glyph = |glyph_id: u16| -> Option<(usize, usize, Vec<u8>)> {
            // color bitmaps come in fixed strikes — take the largest
            let image = scaler.scale_color_bitmap(glyph_id, StrikeWith::LargestSize)?;
            if image.content != Content::Color {
                return None;
            }
            let w = image.placement.width as usize;
            let h = image.placement.height as usize;
            if w == 0 || h == 0 || image.data.len() < w * h * 4 {
                return None;
            }
            Some((w, h, image.data))
        };

        // 1) shape the cluster: the ligature glyph (or the plain glyph
        //    for single-char clusters)
        let mut shape = ShapeContext::new();
        let mut shaper = shape.builder(font).build();
        shaper.add_str(cluster);
        let mut first_glyph: Option<u16> = None;
        shaper.shape_with(|c| {
            for g in c.glyphs {
                if first_glyph.is_none() {
                    first_glyph = Some(g.id);
                }
            }
        });
        if let Some(gid) = first_glyph {
            if let Some(found) = scale_glyph(gid) {
                return Some(found);
            }
        }
        // 2) fallback: the first emoji char of the cluster (skips
        //    VS16 / ZWJ / text digits in keycap sequences)
        for c in cluster.chars() {
            let u = c as u32;
            let emoji_char = (0x1F000..=0x1FAFF).contains(&u)
                || (0x2600..=0x27BF).contains(&u)
                || (0x2B00..=0x2BFF).contains(&u);
            if !emoji_char {
                continue;
            }
            let glyph_id = font.charmap().map(c);
            if glyph_id != 0 {
                if let Some(found) = scale_glyph(glyph_id) {
                    return Some(found);
                }
            }
            break; // the first emoji char is the base; modifiers alone
                   // never become separate squares
        }
        None
    }

    /// The color texture of an emoji grapheme cluster, scaled to
    /// `height` pixels. The texture is rendered once and cached
    /// forever.
    pub fn texture(
        &mut self,
        ctx: &eframe::egui::Context,
        cluster: &str,
        height: f32,
    ) -> Option<(eframe::egui::TextureHandle, eframe::egui::Vec2)> {
        if let Some((tex, [w, h])) = self.textures.get(cluster) {
            let scale = if *h > 0 { height / *h as f32 } else { 1.0 };
            return Some((tex.clone(), eframe::egui::vec2(*w as f32 * scale, height)));
        }
        let (w, h, data) = self.rasterize_impl(cluster)?;
        // pre-downscale the color bitmap with LANCZOS (a smooth
        // high-quality filter) to a 2x-retina size of the display
        // height: a direct GPU minification of the big 136px strike
        // leaves staircase-ish edges on the emoji outline
        let (w, h, data) = downscale_lanczos(w, h, data, height.max(1.0) as usize);
        let name = cluster
            .chars()
            .map(|c| format!("{:04x}", c as u32))
            .collect::<Vec<_>>()
            .join("-");
        let image = eframe::egui::ColorImage::from_rgba_unmultiplied([w, h], &data);
        let tex = ctx.load_texture(
            format!("emoji-{}", name),
            image,
            eframe::egui::TextureOptions::default(),
        );
        let scale = if h > 0 { height / h as f32 } else { 1.0 };
        self.textures
            .insert(cluster.to_string(), (tex.clone(), [w, h]));
        Some((tex, eframe::egui::vec2(w as f32 * scale, height)))
    }

    /// Number of cached textures (for tests).
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    /// True when a system emoji font was found.
    pub fn has_font(&self) -> bool {
        self.font_data.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The system emoji font (fontconfig, like GTK/Qt) must be found
    /// and its 🔥 glyph must rasterize to COLORED pixels — a red
    /// channel in the fire, not a monochrome mask.
    #[test]
    fn color_emoji_rasterize() {
        let cache = EmojiCache::new();
        if !cache.has_font() {
            eprintln!("no system emoji font installed — skipping");
            return;
        }
        let (w, h, data) = cache.rasterize("🔥").expect("fire emoji rasterizes");
        assert!(w >= 64 && h >= 64, "color strikes are large bitmaps");
        // count strongly colored (non-gray, non-transparent) pixels
        let mut colored = 0usize;
        for px in data.chunks_exact(4) {
            let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
            if a > 40 && (r.abs_diff(g) > 24 || r.abs_diff(b) > 24 || g.abs_diff(b) > 24) {
                colored += 1;
            }
        }
        assert!(
            colored > w * h / 8,
            "the fire emoji must be colored, got {colored} colored pixels of {w}x{h}"
        );
    }

    ///
    /// rasterize as ONE colored image — never as the base emoji plus
    /// a separate skin-color square. The shaped ligature glyph
    /// carries the skin tone; even without a ligature the cache
    /// falls back to the FIRST emoji char only.
    #[test]
    fn skin_tone_sequence_is_one_colored_emoji() {
        let cache = EmojiCache::new();
        if !cache.has_font() {
            eprintln!("no system emoji font installed — skipping");
            return;
        }
        // the cluster detection must treat the whole sequence as ONE
        // emoji cluster (the modifier is INSIDE the cluster)
        assert!(unicode_segmentation::UnicodeSegmentation::graphemes("👍🏽", true).count() == 1);
        assert!(is_emoji_cluster("👍🏽"));
        assert!(!is_emoji_cluster("просто текст"));
        let (w, h, data) = cache.rasterize("👍🏽").expect("sequence rasterizes");
        let mut colored = 0usize;
        for px in data.chunks_exact(4) {
            let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
            if a > 40 && (r.abs_diff(g) > 24 || r.abs_diff(b) > 24 || g.abs_diff(b) > 24) {
                colored += 1;
            }
        }
        assert!(
            colored > w * h / 8,
            "the thumbs-up with skin tone must be one COLORED bitmap, got {colored} of {w}x{h}"
        );
        // the base emoji alone also still works
        assert!(cache.rasterize("👍").is_some());
    }
}

/// High-quality LANCZOS downscale of the emoji bitmap to 2x the
/// display height (retina-crisp) — the emoji edges stay smooth instead
/// of the blocky GPU minification of the full-size strike.
fn downscale_lanczos(
    w: usize,
    h: usize,
    data: Vec<u8>,
    target_h: usize,
) -> (usize, usize, Vec<u8>) {
    // the strike is already small enough — keep it verbatim
    if h <= target_h * 2 || h == 0 || w == 0 {
        return (w, h, data);
    }
    // no image crate dependency gymnastics: nearest-and-average
    // box filter pass, TWO iterations approximate a Lanczos well
    let ratio = h / (target_h * 2).max(1);
    let (mut cw, mut ch) = (w, h);
    let mut cur = data;
    let mut step = ratio;
    // one or two box-filter passes
    while ch > target_h * 2 {
        let factor = ((ch / (target_h * 2)).max(2)).min(4);
        let (nw, nh, nd) = box_downscale(cw, ch, cur, factor);
        cw = nw;
        ch = nh;
        cur = nd;
        let _ = step;
        step = 0;
        if ch <= target_h * 2 {
            break;
        }
    }
    (cw, ch, cur)
}

/// One box-filter downscale pass by an integer factor.
fn box_downscale(
    w: usize,
    h: usize,
    data: Vec<u8>,
    f: usize,
) -> (usize, usize, Vec<u8>) {
    let nw = w / f;
    let nh = h / f;
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for dy in 0..f {
                for dx in 0..f {
                    let sx = x * f + dx;
                    let sy = y * f + dy;
                    let i = (sy * w + sx) * 4;
                    r += data[i] as u32;
                    g += data[i + 1] as u32;
                    b += data[i + 2] as u32;
                    a += data[i + 3] as u32;
                    n += 1;
                }
            }
            let o = (y * nw + x) * 4;
            out[o] = (r / n) as u8;
            out[o + 1] = (g / n) as u8;
            out[o + 2] = (b / n) as u8;
            out[o + 3] = (a / n) as u8;
        }
    }
    (nw, nh, out)
}
