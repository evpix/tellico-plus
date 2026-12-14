// SPDX-License-Identifier: GPL-2.0-or-later
//! Color emoji from the SYSTEM font — the same way GTK and Qt load
//! them: the emoji font is located through fontconfig (fc-match), the
//! glyph is rasterized from the font's embedded color tables
//! (CBDT/COLR/sbix — NotoColorEmoji on most Linux systems) by the
//! swash scaler, and the RGBA bitmap becomes an egui texture.
//!
//! egui's own text rasterizer only supports monochrome outlines, so
//! text emoji are drawn as color textures from here instead.

use std::collections::HashMap;
use std::path::PathBuf;

use swash::scale::image::Content;
use swash::scale::{ScaleContext, StrikeWith};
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

/// Cache of rasterized color emoji glyphs (one texture per character).
pub struct EmojiCache {
    /// raw bytes of the system emoji font (None when none is installed)
    font_data: Option<Vec<u8>>,
    /// rendered textures by character
    textures: HashMap<char, (eframe::egui::TextureHandle, [usize; 2])>,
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

    /// Rasterize one emoji character from the system font's color
    /// tables; returns (width, height, RGBA pixels). `None` when no
    /// emoji font exists or the glyph has no color bitmap.
    #[cfg(test)]
    pub fn rasterize(&self, c: char) -> Option<(usize, usize, Vec<u8>)> {
        self.rasterize_impl(c)
    }

    fn rasterize_impl(&self, c: char) -> Option<(usize, usize, Vec<u8>)> {
        let data = self.font_data.as_ref()?;
        let font = FontRef::from_index(data, 0)?;
        let mut context = ScaleContext::new();
        let mut scaler = context.builder(font).build();
        let glyph_id = font.charmap().map(c);
        if glyph_id == 0 {
            return None;
        }
        // color bitmaps come in fixed strikes — take the largest
        let image = scaler.scale_color_bitmap(glyph_id, StrikeWith::LargestSize);
        let image = image?;
        if image.content != Content::Color {
            return None;
        }
        let w = image.placement.width as usize;
        let h = image.placement.height as usize;
        if w == 0 || h == 0 || image.data.len() < w * h * 4 {
            return None;
        }
        Some((w, h, image.data))
    }

    /// The color texture of an emoji character, scaled to `height`
    /// pixels. The texture is rendered once and cached forever.
    pub fn texture(
        &mut self,
        ctx: &eframe::egui::Context,
        c: char,
        height: f32,
    ) -> Option<(eframe::egui::TextureHandle, eframe::egui::Vec2)> {
        if let Some((tex, [w, h])) = self.textures.get(&c) {
            let scale = if *h > 0 { height / *h as f32 } else { 1.0 };
            return Some((tex.clone(), eframe::egui::vec2(*w as f32 * scale, height)));
        }
        let (w, h, data) = self.rasterize_impl(c)?;
        let image = eframe::egui::ColorImage::from_rgba_unmultiplied([w, h], &data);
        let tex = ctx.load_texture(
            format!("emoji-{:04x}", c as u32),
            image,
            eframe::egui::TextureOptions::default(),
        );
        let scale = if h > 0 { height / h as f32 } else { 1.0 };
        self.textures.insert(c, (tex.clone(), [w, h]));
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
        let (w, h, data) = cache.rasterize('🔥').expect("fire emoji rasterizes");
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
}
