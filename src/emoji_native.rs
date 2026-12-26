// SPDX-License-Identifier: GPL-2.0-or-later
//! Нативный ЦВЕТНОЙ эмодзи-растеризатор для egui (GlyphRasterizer,
//! FontPriority::Lowest — фолбэк): эмодзи-кластеры, которые НИ ОДИН
//! установленный шрифт не смог отрисовать, растеризуются из
//! системного эмодзи-шрифта (NotoColorEmoji через fontconfig, CBDT/
//! COLR-таблицы, swash) в ЦВЕТНУЮ битмапу и попадают прямо в ГЛИФ-
//! АТЛАС egui — как ОБЫЧНЫЕ глифы. Это путь «как в панели просмотра
//! записи» (там тот же swash-растр), но на уровне текстового движка:
//!
//! * эмодзи отображаются ЦВЕЛЬНО (Lanczos, сглаженные края) в ЛЮБОМ
//!   тексте — кнопках-строках, TextEdit-полях редактора записи и
//!   полей коллекции, лейблах, списке записей, панели групп, окне
//!   «Список связей» — ВЕЗДЕ, где есть текст;
//! * монохромные фолбэк-глифы НЕ рисуются вообще (наш растеризатор
//!   отвечает РАНЬШЕ поиска фолбэк-шрифта fontconfig'ом? НЕТ —
//!   Lowest-приоритет: запрашивается ПОСЛЕ того как ВСЕ шрифты
//!   семьи промахнулись, но ДО системного FontProvider — см.
//!   Family::resolve в epaint: растеризаторы Lowest спрашиваются
//!   раньше провайдеров);
//! * НЕТ закрашенного фона-маски под эмодзи (rect_filled-маска из
//!   paint_emoji_over_text больше не нужна и удалена): глиф в галли
//!   сам корректен, вёрстка текста не ломается;
//! * ширина/высота эмодзи = метрики ГЛИФА (advance), текст
//!   «Огонь (1)» идёт ровно за «🔥» — никаких наложений.
//!
//! Растеризатор без состояния; кэш — атлас глифов egui (per cluster
//! + family + size), так что растеризация происходит один раз.
//! Растрируем в 2x-размере (retina) с LANCZOS — края сглаженные,
//! без «лесенки» и без смазывания (тот же фильтр, что в emoji.rs).

use std::sync::OnceLock;

use swash::scale::image::Content;
use swash::scale::{ScaleContext, StrikeWith};
use swash::shape::ShapeContext;
use swash::FontRef;

/// Bytes of the system emoji font (loaded once, None if absent).
static EMOJI_FONT: OnceLock<Option<Vec<u8>>> = OnceLock::new();

fn emoji_font_data() -> Option<&'static [u8]> {
    EMOJI_FONT
        .get_or_init(|| {
            crate::emoji::emoji_font_path().and_then(|p| std::fs::read(p).ok())
        })
        .as_deref()
}

/// The egui GlyphRasterizer: FALLBACK (Lowest) — asked for clusters
/// no installed font can draw; emoji clusters get a COLOR bitmap.
pub fn color_emoji_rasterizer() -> eframe::egui::GlyphRasterizer {
    // FontPriority::Highest: спрашивается ДО любого шрифта и ДО
    // системного FontProvider (fontconfig), который иначе подсовывает
    // МОНОХРОМНЫЙ фолбэк-глиф раньше нас; для не-эмодзи кластеров
    // возвращаем None мгновенно — обычный текст идёт штатным путём
    eframe::egui::GlyphRasterizer::new("tellico_plus::color_emoji", rasterize_cluster)
        .with_priority(eframe::egui::FontPriority::Highest)
}

/// True when the cluster falls into the emoji ranges the app treats
/// as color emoji (the same ranges `emoji_rich` uses).
fn is_emoji_cluster(cluster: &str) -> bool {
    cluster.chars().any(|c| {
        let u = c as u32;
        (0x1F000..=0x1FAFF).contains(&u)
            || (0x2600..=0x27BF).contains(&u)
            || (0x2B00..=0x2BFF).contains(&u)
    }) || cluster.contains('\u{FE0F}')
}

fn rasterize_cluster(
    req: &eframe::egui::GlyphRasterizerRequest<'_>,
) -> Option<eframe::egui::RasterizedGlyph> {
    let cluster = req.cluster;
    if !is_emoji_cluster(cluster) {
        return None;
    }
    let data = emoji_font_data()?;
    let font = FontRef::from_index(data, 0)?;

    // the bitmap height ≈ the line height: egui draws rasterized
    // glyphs at their NATURAL pixel size, so the bitmap is
    // LANCZOS-downscaled from the big strike straight to the
    // requested font size (smooth edges, no staircase, no blur).
    // A hair taller than the em-square (1.2x) matches how emoji
    // sit in a text line (the emoji ascends a little above caps).
    let target_px = (req.font_size_px.max(1.0) * 1.2).round() as usize;
    let (w, h, rgba) = rasterize_swash(&font, cluster, target_px)?;

    let image = eframe::egui::ColorImage::from_rgba_unmultiplied(
        [w.max(1), h.max(1)],
        &rgba,
    );
    let advance = w as f32;
    // vertical placement: the glyph origin sits ON THE BASELINE,
    // and a bitmap drawn from there hangs BELOW the line; a text
    // glyph occupies (ascent … descent) around the baseline, so an
    // emoji square of height h lifts by ~0.72*h — its bottom just
    // under the baseline like a letter's descender-less box
    let lift = h as f32 * 0.72;
    Some(eframe::egui::RasterizedGlyph {
        bitmap: eframe::egui::GlyphBitmap {
            image,
            offset_px: eframe::egui::Vec2::new(0.0, -lift),
            is_color: true,
        },
        advance_px: advance,
    })
}

/// Shape the cluster (GSUB ligature for ZWJ families / skin tones)
/// and rasterize the color glyph — the same path as emoji.rs, but
/// standalone (no egui texture, a raw RGBA bitmap for the atlas).
fn rasterize_swash(
    font: &FontRef<'_>,
    cluster: &str,
    target_h: usize,
) -> Option<(usize, usize, Vec<u8>)> {
    let mut context = ScaleContext::new();
    let mut scaler = context.builder(*font).build();
    let mut scale_glyph = |glyph_id: u16| -> Option<(usize, usize, Vec<u8>)> {
        let image = scaler.scale_color_bitmap(glyph_id, StrikeWith::LargestSize)?;
        if image.content != Content::Color {
            return None;
        }
        let w = image.placement.width as usize;
        let h = image.placement.height as usize;
        if w == 0 || h == 0 || image.data.len() < w * h * 4 {
            return None;
        }
        Some((w, h, image.data.to_vec()))
    };

    // 1) shape the whole cluster: the ligature glyph (or the plain
    //    glyph for single-char clusters)
    let mut shape = ShapeContext::new();
    let mut shaper = shape.builder(*font).build();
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
            return downscale(found, target_h);
        }
    }
    // 2) fallback: the first emoji char of the cluster (skips VS16 /
    //    ZWJ / digits of keycaps); modifiers alone never become
    //    separate squares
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
                return downscale(found, target_h);
            }
        }
        break;
    }
    None
}

/// LANCZOS3 downscale to `target_h` PIXELS of bitmap height (the
/// caller already passed 2x-retina) — smooth edges, no staircase,
/// no blur (the same filter as emoji.rs).
fn downscale(
    (w, h, data): (usize, usize, Vec<u8>),
    target_h: usize,
) -> Option<(usize, usize, Vec<u8>)> {
    if h == 0 || w == 0 {
        return None;
    }
    if h <= target_h {
        return Some((w, h, data));
    }
    let target_w = ((w as f64) * (target_h as f64) / (h as f64)).max(1.0) as u32;
    let img = image::RgbaImage::from_raw(w as u32, h as u32, data)
        .unwrap_or_else(|| image::RgbaImage::new(1, 1));
    let img = image::DynamicImage::ImageRgba8(img).resize_exact(
        target_w,
        target_h as u32,
        image::imageops::FilterType::Lanczos3,
    );
    let rgba = img.to_rgba8();
    Some((rgba.width() as usize, rgba.height() as usize, rgba.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_clusters_detected() {
        assert!(is_emoji_cluster("\u{1F525}"));
        assert!(is_emoji_cluster("\u{1F30A} Вода"));
    }

    #[test]
    fn plain_text_not_emoji() {
        assert!(!is_emoji_cluster("Огонь"));
        assert!(!is_emoji_cluster("a"));
    }
}
