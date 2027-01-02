// SPDX-License-Identifier: GPL-2.0-or-later
//! Chart reports — port of src/charts/ (groupsummaryreport,
//! collectionsizereport, yeardistributionreport) as data for a bar
//! chart drawn with egui primitives (no QtCharts).


use crate::data::document::Document;

/// One bar in a report.
#[derive(Debug, Clone)]
pub struct Bar {
    pub label: String,
    pub value: i64,
}

/// The report types available (like the C++ chartmanager list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportType {
    GroupSummary,
    CollectionSize,
    YearDistribution,
}

impl ReportType {
    pub fn title(self) -> &'static str {
        // localized in the UI layer (i18n::t); keep the English
        // source strings as the dictionary keys like everywhere else
        match self {
            ReportType::GroupSummary => "Группировка",
            ReportType::CollectionSize => "Размер коллекции",
            ReportType::YearDistribution => "Распределение по годам",
        }
    }
}

/// Compute the bars of a report.
pub fn compute(doc: &Document, report: ReportType, field: &str) -> Vec<Bar> {
    let coll = &doc.cur();
    match report {
        ReportType::GroupSummary => {
            if field.is_empty() {
                return vec![Bar {
                    label: "Total".into(),
                    value: coll.entry_count() as i64,
                }];
            }
            // top 5 groups like MAX_GROUP_VALUES, plus "other"
            let groups = coll.group_by_field(field);
            let mut bars: Vec<Bar> = groups
                .iter()
                .map(|(name, entries)| Bar {
                    label: name.clone(),
                    value: entries.len() as i64,
                })
                .collect();
            // W57-4: the LARGEST groups are shown — the list was
            // sorted by name, so «top 5» were simply the first five
            // alphabetically and the biggest group could end up in
            // «Other»
            bars.sort_by(|a, b| b.value.cmp(&a.value).then_with(|| a.label.cmp(&b.label)));
            if bars.len() > 5 {
                let rest: i64 = bars[5..].iter().map(|b| b.value).sum();
                let label = format!("Other ({} groups)", bars.len() - 5);
                bars.truncate(5);
                bars.push(Bar { label, value: rest });
            }
            bars
        }
        ReportType::CollectionSize => {
            // entries per collection field value (top 10)
            let mut bars: Vec<Bar> = coll
                .entries
                .iter()
                .map(|e| e.borrow().field(field))
                .filter(|s| !s.is_empty())
                .fold(Vec::new(), |mut acc, s| {
                    if let Some(b) = acc.iter_mut().find(|b| b.label == s) {
                        b.value += 1;
                    } else {
                        acc.push(Bar {
                            label: s,
                            value: 1,
                        });
                    }
                    acc
                });
            bars.sort_by(|a, b| b.value.cmp(&a.value).then(a.label.cmp(&b.label)));
            bars.truncate(10);
            bars
        }
        ReportType::YearDistribution => {
            // the year field (or pub_year) bucketed by decade
            let year_field = if coll.field_by_name(field).is_some() {
                field.to_string()
            } else {
                "pub_year".to_string()
            };
            let mut decades: Vec<(i64, i64)> = Vec::new();
            for e in &coll.entries {
                let y: i64 = e
                    .borrow()
                    .field(&year_field)
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .parse()
                    .unwrap_or(0);
                if y <= 0 {
                    continue;
                }
                let decade = y / 10 * 10;
                if let Some(d) = decades.iter_mut().find(|(dd, _)| *dd == decade) {
                    d.1 += 1;
                } else {
                    decades.push((decade, 1));
                }
            }
            decades.sort();
            decades
                .into_iter()
                .map(|(d, c)| Bar {
                    label: format!("{}s", d),
                    value: c,
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::collection::CollectionType;
    use crate::data::entry::Entry;

    fn doc_with_books() -> Document {
        let mut doc = Document::new(CollectionType::Book);
        for (title, genre, year) in [
            ("B1", "Fiction", "1990"),
            ("B2", "Fiction", "1995"),
            ("B3", "Non-fiction", "2001"),
            ("B4", "Fiction", "1999"),
            ("B5", "Poetry", "1992"),
        ] {
            let id = doc.cur_mut().next_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, false);
            e.set_field("genre", genre, false);
            e.set_field("pub_year", year, false);
            doc.cur_mut().add_entry(e);
        }
        doc
    }

    #[test]
    fn group_summary() {
        let doc = doc_with_books();
        let bars = compute(&doc, ReportType::GroupSummary, "genre");
        assert_eq!(bars.len(), 3);
        let fiction = bars.iter().find(|b| b.label == "Fiction").unwrap();
        assert_eq!(fiction.value, 3);
    }

    #[test]
    fn year_distribution() {
        let doc = doc_with_books();
        let bars = compute(&doc, ReportType::YearDistribution, "year");
        assert_eq!(bars[0].label, "1990s");
        assert_eq!(bars[0].value, 4);
        assert_eq!(bars[1].label, "2000s");
        assert_eq!(bars[1].value, 1);
    }
}

// ---------- the chart as a saved image (

use swash::scale::{Render, ScaleContext, Source};
use swash::FontRef;

/// A tiny RGBA canvas with rect fills and glyph text — enough to
/// rasterize the same column chart the report dialog draws with
/// egui (every stroke there is axis-aligned).
struct Canvas {
    w: usize,
    h: usize,
    buf: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        Canvas {
            w,
            h,
            buf: vec![255u8; w * h * 4],
        }
    }
    fn px(&mut self, x: i64, y: i64, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return;
        }
        let o = ((y as usize) * self.w + (x as usize)) * 4;
        self.buf[o..o + 4].copy_from_slice(&c);
    }
    fn fill_rect(&mut self, x0: f64, y0: f64, w: f64, h: f64, c: [u8; 4]) {
        let xa = x0.floor().max(0.0) as i64;
        let ya = y0.floor().max(0.0) as i64;
        let xb = (x0 + w).ceil().min(self.w as f64) as i64;
        let yb = (y0 + h).ceil().min(self.h as f64) as i64;
        for y in ya..yb {
            for x in xa..xb {
                self.px(x, y, c);
            }
        }
    }
    /// One glyph row, blitted with the alpha mask from swash.
    fn glyph(&mut self, img: &swash::scale::image::Image, x: f64, y: f64, c: [u8; 4]) {
        let p = img.placement;
        let (gw, gh) = (p.width as usize, p.height as usize);
        if gw == 0 || gh == 0 {
            return;
        }
        let ox = x.round() as i64 + p.left as i64;
        let oy = y.round() as i64 - p.top as i64;
        for gy in 0..gh as i64 {
            for gx in 0..gw as i64 {
                let a = img.data[(gy as usize * gw + gx as usize).min(
                    img.data.len().saturating_sub(1),
                )];
                if a == 0 {
                    continue;
                }
                let x = ox + gx;
                let y = oy + gy;
                if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
                    continue;
                }
                let o = ((y as usize) * self.w + (x as usize)) * 4;
                for k in 0..4 {
                    self.buf[o + k] =
                        ((self.buf[o + k] as u32 * (255 - a as u32)
                            + c[k] as u32 * a as u32)
                            / 255) as u8;
                }
            }
        }
    }
}

/// The candidate system fonts for the saved chart (DejaVu Sans first
/// — the full Cyrillic set; the same list as the PDF writer).
fn chart_font() -> Option<Vec<u8>> {
    // the DejaVu Sans face is EMBEDDED in the binary (
    // saved chart image no longer depends on the system font paths
    // («не найден системный шрифт для подписей» on systems without
    // them)
    let reg: &[u8] = include_bytes!("../resources/fonts/DejaVuSans.ttf");
    if FontRef::from_index(reg, 0).is_some() {
        return Some(reg.to_vec());
    }
    for p in [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ] {
        if let Ok(d) = std::fs::read(p) {
            return Some(d);
        }
    }
    None
}

/// Render the SAME column chart the report dialog shows into an
/// image file (PNG / JPEG / BMP). White background, Breeze-blue
/// columns — readable anywhere (
pub fn render_chart_image(
    doc: &Document,
    report: ReportType,
    field: &str,
    format: &str,
) -> Result<Vec<u8>, String> {
    let bars = compute(doc, report, field);
    if bars.is_empty() {
        return Err("нет данных для этого отчёта".into());
    }
    let font_data = chart_font()
        .ok_or_else(|| "не найден системный шрифт для подписей".to_string())?;
    let font = FontRef::from_index(&font_data, 0)
        .ok_or("не удалось прочитать шрифт")?;
    let mut scx = ScaleContext::new();
    let mut scaler = scx.builder(font).size(15.0).hint(true).build();
    let render = Render::new(&[Source::Outline]);
    // the text painter: advances by the glyph width
    let mut text = |cv: &mut Canvas, x: f64, y: f64, s: &str| {
        let mut pen = x;
        for ch in s.chars() {
            let gid = font.charmap().map(ch);
            if gid == 0 {
                pen += 8.0;
                continue;
            }
            if let Some(img) = render.render(&mut scaler, gid) {
                cv.glyph(&img, pen, y, [30, 32, 36, 255]);
                pen += img.placement.width as f64 + 1.0;
            } else {
                pen += 8.0;
            }
        }
    };

    const W: f64 = 900.0;
    const H: f64 = 560.0;
    let mut cv = Canvas::new(W as usize, H as usize);
    let title = report.title();
    let total: i64 = bars.iter().map(|b| b.value).sum();
    let n = bars.len();
    let max = bars.iter().map(|b| b.value).max().unwrap_or(1).max(1);
    let pad_l = 70.0;
    let pad_r = 24.0;
    let pad_t = 44.0;
    let pad_b = 72.0;
    let inner = (pad_l, pad_t, W - pad_r, H - pad_b);
    // the plot frame: white bg is the canvas; axis + gridlines
    let axis = [150u8, 154, 158, 255];
    for step in 0..=4 {
        let v = max as f64 * step as f64 / 4.0;
        let y = inner.3 - (v / max as f64) * (inner.3 - inner.1);
        cv.fill_rect(inner.0, y, inner.2 - inner.0, if step == 0 { 2.0 } else { 1.0 }, axis);
        let label = format!("{}", v as i64);
        text(&mut cv, inner.0 - 10.0 - label.chars().count() as f64 * 9.0, y + 5.0, &label);
    }
    // the title + total
    text(&mut cv, pad_l, 28.0, title);
    let total_line = format!("Всего записей: {}", total);
    text(&mut cv, W - pad_r - total_line.chars().count() as f64 * 9.2, 28.0, &total_line);
    // the columns
    let col_w = (inner.2 - inner.0) / n as f64;
    let bar = [61u8, 174, 253, 255];
    for (i, b) in bars.iter().enumerate() {
        let bh = b.value as f64 / max as f64 * (inner.3 - inner.1);
        let x0 = inner.0 + i as f64 * col_w + col_w * 0.15;
        let bw = col_w * 0.7;
        cv.fill_rect(x0, inner.3 - bh, bw, bh, bar);
        // the count above the column
        let cnt = format!("{}", b.value);
        text(&mut cv, x0 + bw / 2.0 - cnt.chars().count() as f64 * 4.6, inner.3 - bh - 8.0, &cnt);
        // the label below, wrapped to at most two lines of the
        // column width
        let maxch = ((bw / 8.0) as usize).clamp(3, 22);
        let mut line = String::new();
        let mut lines: Vec<String> = Vec::new();
        for word in b.label.split_whitespace() {
            if line.chars().count() + word.chars().count() + 1 > maxch {
                if !line.is_empty() {
                    lines.push(line.clone());
                    line.clear();
                }
                if lines.len() == 2 {
                    break;
                }
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() && lines.len() < 2 {
            lines.push(line);
        }
        for (li, l) in lines.iter().take(2).enumerate() {
            let short: String = l.chars().take(maxch).collect();
            text(
                &mut cv,
                (x0 + bw / 2.0 - short.chars().count() as f64 * 4.6).max(2.0),
                inner.3 + 20.0 + li as f64 * 17.0,
                &short,
            );
        }
    }
    // encode: PNG / JPEG / BMP through the `image` crate
    use image::ImageEncoder;
    let img = image::RgbaImage::from_raw(W as u32, H as u32, cv.buf.clone())
        .ok_or("ошибка буфера изображения")?;
    let mut out = std::io::Cursor::new(Vec::new());
    match format {
        "JPEG" => {
            let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
            enc.write_image(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
                .map_err(|e| e.to_string())?;
        }
        "BMP" => {
            let rgba = image::DynamicImage::ImageRgba8(img);
            rgba.write_to(&mut out, image::ImageFormat::Bmp)
                .map_err(|e| e.to_string())?;
        }
        _ => {
            let rgba = image::DynamicImage::ImageRgba8(img);
            rgba.write_to(&mut out, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(out.into_inner())
}

#[cfg(test)]
mod image_tests {
    use super::*;

    #[test]
    fn dump_visual_chart() {
        let mut doc = Document::new(crate::data::collection::CollectionType::Book);
        for (t, a) in [("Тёмная башня", "Стивен Кинг"), ("Оно", "Стивен Кинг"), ("Сияние", "Рэй Брэдбери")] {
            let id = doc.alloc_entry_id();
            let mut e = crate::data::entry::Entry::new(id);
            e.set_field("title", t, false);
            e.set_field("author", a, false);
            doc.cur_mut().add_entry(e);
        }
        let _ = std::fs::write(
            "/tmp/tellico-chart.png",
            render_chart_image(&doc, ReportType::GroupSummary, "author", "PNG").unwrap(),
        );
    }

    #[test]
    fn chart_image_encodes() {
        let mut doc = Document::new(crate::data::collection::CollectionType::Book);
        for (t, a) in [("B1", "A"), ("B2", "A"), ("B3", "B")] {
            let id = doc.alloc_entry_id();
            let mut e = crate::data::entry::Entry::new(id);
            e.set_field("title", t, false);
            e.set_field("author", a, false);
            doc.cur_mut().add_entry(e);
        }
        for fmt in ["PNG", "JPEG", "BMP"] {
            let bytes = render_chart_image(&doc, ReportType::GroupSummary, "author", fmt)
                .expect("the chart image renders");
            assert!(bytes.len() > 1000, "{} carries data", fmt);
        }
        assert!(render_chart_image(&doc, ReportType::GroupSummary, "author", "PNG")
            .unwrap()
            .starts_with(&[0x89, b'P', b'N', b'G']));
    }
}
