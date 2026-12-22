// SPDX-License-Identifier: GPL-2.0-or-later
//! PDF generation for printing — replaces PrintHandler +
//! QWebEngineView::printToPdf. A minimal PDF 1.4 writer that renders
//! the print-report structure: collection title, grouped entries.
//!
//! Этап 35: the text is written through an EMBEDDED TrueType font
//! (DejaVu Sans, full Cyrillic) as a CIDFontType2 with Identity-H —
//! the old WinAnsi core-font path turned every Russian title into
//! "?????". When no system font is found the writer falls back to
//! WinAnsi with a Latin transliteration of the Cyrillic text.

use crate::data::collection::Collection;
use crate::data::document::Document;
use crate::data::field::FieldType;

// ---------- the embedded TrueType font ----------

/// A parsed TrueType font, just enough to embed it in a PDF and map
/// characters to glyph ids.
pub struct TtfFont {
    data: Vec<u8>,
    /// unicode → glyph id
    cmap: std::collections::HashMap<u32, u16>,
    units_per_em: u16,
    /// advance width per glyph id (glyph units)
    widths: Vec<u16>,
    bbox: (i16, i16, i16, i16),
    ascent: i16,
    descent: i16,
    name: String,
}

fn be16(d: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([d[o], d[o + 1]])
}
fn bei16(d: &[u8], o: usize) -> i16 {
    i16::from_be_bytes([d[o], d[o + 1]])
}
fn be32(d: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

impl TtfFont {
    /// Read and parse a .ttf file.
    fn parse(data: Vec<u8>, name: &str) -> Option<TtfFont> {
        if data.len() < 12 {
            return None;
        }
        let num_tables = be16(&data, 4) as usize;
        if data.len() < 12 + 16 * num_tables {
            return None;
        }
        let mut tabs: std::collections::HashMap<&[u8], (usize, usize)> =
            std::collections::HashMap::new();
        for i in 0..num_tables {
            let rec = 12 + 16 * i;
            let tag = &data[rec..rec + 4];
            let off = be32(&data, rec + 8) as usize;
            let len = be32(&data, rec + 12) as usize;
            if off.checked_add(len).map(|e| e <= data.len()).unwrap_or(false) {
                tabs.insert(tag, (off, len));
            }
        }
        let head = *tabs.get(b"head".as_slice())?;
        let hhea = *tabs.get(b"hhea".as_slice())?;
        let hmtx = *tabs.get(b"hmtx".as_slice())?;
        let cmap = *tabs.get(b"cmap".as_slice())?;
        let (ho, hl) = head;
        if hl < 54 {
            return None;
        }
        let units_per_em = be16(&data, ho + 18);
        let bbox = (
            bei16(&data, ho + 36),
            bei16(&data, ho + 38),
            bei16(&data, ho + 40),
            bei16(&data, ho + 42),
        );
        let (ho2, _hl2) = hhea;
        let ascent = bei16(&data, ho2 + 4);
        let descent = bei16(&data, ho2 + 6);
        let n_hm = be16(&data, ho2 + 34) as usize;
        let (mo, _ml) = hmtx;
        let mut widths = Vec::with_capacity(n_hm + 8);
        let mut last = 0u16;
        for i in 0..n_hm {
            let w = be16(&data, mo + 4 * i);
            last = w;
            widths.push(w);
        }
        // glyphs beyond numberOfHMetrics repeat the last width
        while widths.len() < 65536 && widths.len() < 20000 {
            widths.push(last);
            if widths.len() > 3000 {
                break;
            }
        }
        let map = Self::parse_cmap(&data, cmap.0, cmap.1)?;
        Some(TtfFont {
            data,
            cmap: map,
            units_per_em,
            widths,
            bbox,
            ascent,
            descent,
            name: name.to_string(),
        })
    }

    /// The cmap subtable (format 4 or 12) → unicode→glyph map.
    fn parse_cmap(
        d: &[u8],
        off: usize,
        len: usize,
    ) -> Option<std::collections::HashMap<u32, u16>> {
        if off + len > d.len() || len < 4 {
            return None;
        }
        let n = be16(d, off + 2) as usize;
        let mut best: Option<(u32, u32, usize)> = None; // (platform, encoding, offset)
        for i in 0..n {
            let rec = off + 4 + 8 * i;
            if rec + 8 > d.len() {
                break;
            }
            let plat = be16(d, rec) as u32;
            let enc = be16(d, rec + 2) as u32;
            let sub = be32(d, rec + 4) as usize;
            // prefer Windows Unicode tables, then Apple Unicode
            let rank = match (plat, enc) {
                (3, 10) | (3, 1) => 3,
                (0, _) => 2,
                _ => 0,
            };
            if rank > 0 && best.map(|b| rank > b.0).unwrap_or(true) {
                best = Some((rank, plat * 256 + enc, off + sub));
            }
        }
        let (_, _, sub) = best?;
        if sub + 2 > d.len() {
            return None;
        }
        let format = be16(d, sub);
        let mut map = std::collections::HashMap::new();
        match format {
            4 => {
                if sub + 14 > d.len() {
                    return None;
                }
                let seg_count = be16(d, sub + 6) as usize / 2;
                let end_off = sub + 14;
                let start_off = end_off + 2 * seg_count + 2;
                let delta_off = start_off + 2 * seg_count;
                let range_off = delta_off + 2 * seg_count;
                for i in 0..seg_count {
                    let end = be16(d, end_off + 2 * i) as u32;
                    let start = be16(d, start_off + 2 * i) as u32;
                    let delta = be16(d, delta_off + 2 * i) as u32;
                    let roff = be16(d, range_off + 2 * i) as usize;
                    if start > end {
                        continue;
                    }
                    for c in start..=end {
                        if c == 0xFFFF {
                            break;
                        }
                        let gid = if roff == 0 {
                            ((c + delta) & 0xFFFF) as u16
                        } else {
                            let gi = range_off
                                + 2 * i
                                + roff
                                + 2 * (c - start) as usize;
                            if gi + 2 <= d.len() {
                                let g = be16(d, gi);
                                if g == 0 {
                                    0
                                } else {
                                    ((g as u32 + delta) & 0xFFFF) as u16
                                }
                            } else {
                                0
                            }
                        };
                        if gid != 0 {
                            map.insert(c, gid);
                        }
                    }
                }
            }
            12 => {
                if sub + 16 > d.len() {
                    return None;
                }
                let n_groups = be32(d, sub + 12) as usize;
                for g in 0..n_groups {
                    let rec = sub + 16 + 12 * g;
                    if rec + 12 > d.len() {
                        break;
                    }
                    let start = be32(d, rec);
                    let end = be32(d, rec + 4);
                    let gid_start = be32(d, rec + 8);
                    for (i, c) in (start..=end).enumerate() {
                        let gid = (gid_start + i as u32) & 0xFFFF;
                        if gid != 0 && c <= 0xFFFF {
                            map.insert(c, gid as u16);
                        }
                    }
                }
            }
            _ => return None,
        }
        if map.is_empty() {
            None
        } else {
            Some(map)
        }
    }

    fn glyph(&self, c: char) -> u16 {
        *self.cmap.get(&(c as u32)).unwrap_or(&0)
    }

    /// The glyph advance in 1000/em units (the PDF W-array scale).
    fn width1000(&self, gid: u16) -> u16 {
        let w = self
            .widths
            .get(gid as usize)
            .copied()
            .unwrap_or(self.widths.last().copied().unwrap_or(500));
        (w as u32 * 1000 / self.units_per_em.max(1) as u32) as u16
    }
}

/// Load the regular and bold faces of the print font. The DejaVu
/// Sans pair is EMBEDDED in the binary (этап 37): a system without
/// those exact font paths used to fall into the WinAnsi fallback and
/// produced PDF pages with no visible record text — the embedded
/// font makes the export work everywhere and keeps the Cyrillic.
pub fn load_print_fonts() -> Option<(TtfFont, TtfFont)> {
    let reg: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");
    let bold: &[u8] = include_bytes!("../fonts/DejaVuSans-Bold.ttf");
    let r = TtfFont::parse(reg.to_vec(), "PrintFont");
    let b = TtfFont::parse(bold.to_vec(), "PrintFont-Bold");
    if let (Some(r), Some(b)) = (r, b) {
        return Some((r, b));
    }
    // a paranoid fallback: the system paths, should the embedded
    // data ever fail to parse
    let candidates = [
        (
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ),
        (
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ),
    ];
    for (reg, bold) in candidates {
        if let (Ok(rd), Ok(bd)) = (std::fs::read(reg), std::fs::read(bold)) {
            let r = TtfFont::parse(rd, "PrintFont");
            let b = TtfFont::parse(bd, "PrintFont-Bold");
            if let (Some(r), Some(b)) = (r, b) {
                return Some((r, b));
            }
        }
    }
    None
}

/// A Latin transliteration of the Cyrillic text (the WinAnsi
/// fallback when no TrueType font is available).
fn translit(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let r = match c {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d",
            'е' => "e", 'ё' => "yo", 'ж' => "zh", 'з' => "z", 'и' => "i",
            'й' => "j", 'к' => "k", 'л' => "l", 'м' => "m", 'н' => "n",
            'о' => "o", 'п' => "p", 'р' => "r", 'с' => "s", 'т' => "t",
            'у' => "u", 'ф' => "f", 'х' => "h", 'ц' => "ts", 'ч' => "ch",
            'ш' => "sh", 'щ' => "sch", 'ъ' => "", 'ы' => "y", 'ь' => "",
            'э' => "e", 'ю' => "yu", 'я' => "ya",
            'А' => "A", 'Б' => "B", 'В' => "V", 'Г' => "G", 'Д' => "D",
            'Е' => "E", 'Ё' => "Yo", 'Ж' => "Zh", 'З' => "Z", 'И' => "I",
            'Й' => "J", 'К' => "K", 'Л' => "L", 'М' => "M", 'Н' => "N",
            'О' => "O", 'П' => "P", 'Р' => "R", 'С' => "S", 'Т' => "T",
            'У' => "U", 'Ф' => "F", 'Х' => "H", 'Ц' => "Ts", 'Ч' => "Ch",
            'Ш' => "Sh", 'Щ' => "Sch", 'Ъ' => "", 'Ы' => "Y", 'Ь' => "",
            'Э' => "E", 'Ю' => "Yu", 'Я' => "Ya",
            _ => "",
        };
        if r.is_empty() && !c.is_ascii() {
            out.push('?');
        } else if !r.is_empty() {
            out.push_str(r);
        } else {
            out.push(c);
        }
    }
    out
}

/// Escape a string for a PDF literal string (WinAnsi).
fn pdf_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            // Latin-1 is representable in WinAnsi as is
            c if (c as u32) < 0x100 => out.push(c),
            // Cyrillic transliterates to readable Latin (the
            // embedded-font path is not taken); the rest degrades
            // to '?'
            c => match translit(&c.to_string()).as_str() {
                "" => out.push('?'),
                t => out.push_str(t),
            },
        }
    }
    out
}

/// One embedded font in the PDF object list.
struct PdfFont {
    /// object numbers: (Type0, CIDFont, Descriptor, FontFile2)
    objs: [usize; 4],
}

// ---------- the report model ----------

/// A simple text cell for the print layout.
struct PrintLine {
    text: String,
    bold: bool,
    size: f64,
    gap_before: f64,
}

/// The print report model (like PrintHandler's m_html via
/// tellico-printing.xsl): title, total, groups with entries.
pub struct PrintReport {
    title: String,
    /// the TITLE of the grouping field (этап 39) — the report header
    /// shows «Коллекция (Группировка)» so a saved PDF says what the
    /// list is grouped by
    group_label: Option<String>,
    total: usize,
    /// (group name, entries as (title, subtitle))
    groups: Vec<(String, Vec<(String, String)>)>,
}

impl PrintReport {
    /// `group_field` — the field to group the entries by (None =
    /// no grouping, one flat list). The print dialog PICKS the
    /// field now (этап 38); the old «first groupable field» default
    /// is gone.
    pub fn from_document(doc: &Document, group_field: Option<&str>) -> PrintReport {
        let coll = &doc.cur();
        // этап 39: the grouping field's user-facing title, shown in
        // parentheses next to the collection name in the header
        let group_label = match group_field {
            Some(gf) if !gf.is_empty() => coll
                .field_by_name(gf)
                .map(|f| Self::strip_emoji(&f.borrow().title)),
            _ => None,
        };
        let mut report = PrintReport {
            title: Self::strip_emoji(&coll.title),
            group_label,
            total: coll.entry_count(),
            groups: Vec::new(),
        };
        let make_pairs = |entries: &[std::rc::Rc<std::cell::RefCell<crate::data::entry::Entry>>]| {
            entries
                .iter()
                .map(|e| {
                    let eb = e.borrow();
                    // emoji never reach the page (этап 38): they
                    // printed as empty squares in the PDF
                    let title = Self::strip_emoji(&eb.field("title"));
                    // a meta line: author/director + year
                    let mut meta = String::new();
                    for f in ["author", "artist", "director"] {
                        if let Some(fld) = coll.field_by_name(f) {
                            let v = eb.formatted_field(&fld.borrow());
                            if !v.is_empty() {
                                meta = Self::strip_emoji(&v);
                                break;
                            }
                        }
                    }
                    let year = eb
                        .field("year")
                        .split(';')
                        .next()
                        .unwrap_or("")
                        .to_string();
                    if !year.is_empty() {
                        if !meta.is_empty() {
                            meta.push_str(" · ");
                        }
                        meta.push_str(&year);
                    }
                    (title, meta)
                })
                .collect::<Vec<_>>()
        };
        if let Some(gf) = group_field {
            if !gf.is_empty() && coll.field_by_name(gf).is_some() {
                for (gname, entries) in coll.group_by_field(gf) {
                    report.groups.push((
                        Self::strip_emoji(&gname),
                        make_pairs(&entries),
                    ));
                }
                return report;
            }
        }
        report.groups.push(("All".into(), make_pairs(&coll.entries)));
        report
    }

    /// Remove every EMOJI glyph from the text (этап 38): the PDF
    /// core-font fallback has no emoji faces, so an emoji in a title
    /// printed as an empty square. Both the preview and the saved
    /// PDF use this — the emoji never reach the page.
    pub fn strip_emoji(text: &str) -> String {
        text.chars()
            .filter(|c| !Self::is_emoji_char(*c))
            .collect()
    }

    /// True for the emoji blocks (symbols, faces, people, food,
    /// activity, objects, flags), the variation selectors and the
    /// modifiers that travel with an emoji.
    fn is_emoji_char(c: char) -> bool {
        let u = c as u32;
        matches!(u,
            0x1F000..=0x1FAFF      // emoji blocks (incl. skin tones,
                                   // regional flags, keycaps)
            | 0x2600..=0x27BF      // misc symbols + dingbats
            | 0x2B00..=0x2BFF      // arrows/stars
            | 0xFE00..=0xFE0F      // variation selectors
            | 0x200D               // zero-width joiner
        )
    }

    /// The report lines for the egui PREVIEW — the same model the
    /// PDF pages are built from (этап 35).
    pub fn preview_lines(&self) -> Vec<(String, bool, f64)> {
        self.lines()
            .into_iter()
            .map(|l| (l.text, l.bold, l.size))
            .collect()
    }

    fn lines(&self) -> Vec<PrintLine> {
        let mut lines = Vec::new();
        // этап 39: the collection name carries the grouping in
        // parentheses; the former separate "Title" column header is
        // gone (removed from the preview and the saved PDF)
        let title = match &self.group_label {
            Some(g) => format!("{} ({})", self.title, g),
            None => self.title.clone(),
        };
        lines.push(PrintLine {
            text: title,
            bold: true,
            size: 16.0,
            gap_before: 0.0,
        });
        lines.push(PrintLine {
            text: format!("{} entries", self.total),
            bold: false,
            size: 9.0,
            gap_before: 2.0,
        });
        for (gname, entries) in &self.groups {
            if gname != "All" {
                lines.push(PrintLine {
                    text: format!("{} ({})", gname, entries.len()),
                    bold: true,
                    size: 12.0,
                    gap_before: 10.0,
                });
            }
            for (title, meta) in entries {
                lines.push(PrintLine {
                    text: title.clone(),
                    bold: false,
                    size: 10.0,
                    gap_before: 5.0,
                });
                if !meta.is_empty() {
                    lines.push(PrintLine {
                        text: meta.clone(),
                        bold: false,
                        size: 8.5,
                        gap_before: 1.0,
                    });
                }
            }
        }
        lines
    }

    /// Lay out the report into A4 pages of content streams. With the
    /// embedded font each command carries a hex string of glyph ids.
    fn pages(&self, font: Option<(&TtfFont, &TtfFont)>) -> Vec<String> {
        #[allow(dead_code)]
        const PAGE_W: f64 = 595.0; // A4 points
        const PAGE_H: f64 = 842.0;
        const MARGIN: f64 = 56.0;
        let left = MARGIN;
        let top = PAGE_H - MARGIN;
        let bottom = MARGIN;
        let mut pages: Vec<Vec<String>> = vec![Vec::new()];
        let mut y = top;
        for line in self.lines() {
            let lh = line.size + 2.0;
            let need = line.gap_before + lh;
            if y - need < bottom {
                pages.push(Vec::new());
                y = top;
            }
            y -= line.gap_before;
            y -= lh;
            let fkey = if line.bold { "F2" } else { "F1" };
            let text = match font {
                Some((reg, bold)) => {
                    let fnt = if line.bold { bold } else { reg };
                    let mut hex = String::new();
                    for c in line.text.chars() {
                        hex.push_str(&format!("{:04x}", fnt.glyph(c)));
                    }
                    format!("<{}>", hex)
                }
                None => format!("({})", pdf_escape(&line.text)),
            };
            // (font, size, x, y, text) draw command
            // NOTE the Tf operator binds the font SIZE — without
            // it poppler renders NOTHING ("No font in show")
            pages.last_mut().unwrap().push(format!(
                "BT /{} {} Tf {} {} Td {} Tj ET",
                fkey,
                line.size,
                left,
                y + lh - line.size,
                text
            ));
        }
        pages.into_iter().map(|cmds| cmds.join("\n")).collect()
    }

    /// Write the whole PDF file bytes.
    pub fn to_pdf(&self) -> Vec<u8> {
        let fonts = load_print_fonts();
        let pages = self.pages(fonts.as_ref().map(|(r, b)| (r, b)));
        let n_pages = pages.len();
        // objects (1-based): 1 catalog, 2 pages, then fonts (4 objects
        // per face), then page+content pairs
        let mut objs: Vec<String> = Vec::new();
        objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
        // object 2 = the Pages tree — a PLACEHOLDER now (the Kids
        // list is only known after the page objects are laid out);
        // without it the first font object would sit at index 1 and
        // be OVERWRITTEN by the Pages entry below
        objs.push(String::new());
        let mut kids = String::new();
        let first_page_obj;
        let mut font_refs: Vec<PdfFont> = Vec::new();
        {
            let mut next = 3;
            for (label, f) in [("F1", fonts.as_ref().map(|f| &f.0)), ("F2", fonts.as_ref().map(|f| &f.1))] {
                if let Some(f) = f {
                    let t0 = next;
                    let cid = next + 1;
                    let desc = next + 2;
                    let file = next + 3;
                    next += 4;
                    font_refs.push(PdfFont {
                        objs: [t0, cid, desc, file],
                    });
                    let base = f.name.replace(' ', "");
                    let w: Vec<String> = f
                        .cmap
                        .values()
                        .collect::<std::collections::HashSet<_>>()
                        .iter()
                        .map(|g| format!("{} [{}]", g, f.width1000(**g)))
                        .collect();
                    objs.push(format!(
                        "<< /Type /Font /Subtype /Type0 /BaseFont /{} /Encoding /Identity-H /DescendantFonts [{} 0 R] >>",
                        base, cid
                    ));
                    objs.push(format!(
                        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 600 /CIDToGIDMap /Identity /W [{}] >>",
                        base, desc, w.join(" ")
                    ));
                    objs.push(format!(
                        "<< /Type /FontDescriptor /FontName /{} /Flags 32 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {} 0 R >>",
                        base,
                        f.bbox.0,
                        f.bbox.1,
                        f.bbox.2,
                        f.bbox.3,
                        f.ascent,
                        f.descent,
                        f.ascent,
                        file
                    ));
                    // ONE object: the stream dict + the raw font
                    // bytes spliced in by the writer below (a marker
                    // object — the bytes are not valid UTF-8 text)
                    objs.push(format!(
                        "FONTFILE:{}/{}",
                        f.name,
                        f.data.len()
                    ));
                    let _ = label;
                } else {
                    // WinAnsi core font fallback
                    let (base, subtype) = if label == "F2" {
                        ("Helvetica-Bold", "WinAnsi")
                    } else {
                        ("Helvetica", "WinAnsi")
                    };
                    objs.push(format!(
                        "<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /{}Encoding >>",
                        base, subtype
                    ));
                    font_refs.push(PdfFont { objs: [0; 4] });
                }
            }
            first_page_obj = next;
            // the pages tree Kids list: INDIRECT references
            // («N 0 R»), never bare integers — poppler rejects a
            // bare number as a kid
            for i in 0..n_pages {
                if i > 0 {
                    kids.push(' ');
                }
                kids.push_str(&format!("{} 0 R", first_page_obj + 2 * i));
            }
            objs[1] = format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                kids, n_pages
            );
        }
        let f1 = font_refs[0].objs[0];
        let f2 = font_refs[1].objs[0];
        for (i, content) in pages.iter().enumerate() {
            let page_obj = first_page_obj + 2 * i;
            let content_obj = page_obj + 1;
            objs.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R /Resources << /Font << /F1 {} 0 R /F2 {} 0 R >> >> >>",
                content_obj, f1, f2
            ));
            objs.push(format!(
                "<< /Length {} >>\nstream\n{}\nendstream",
                content.len(),
                content
            ));
        }
        // assemble the file: text objects with a possible raw-font
        // binary stream spliced in
        let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
        let mut xref: Vec<(usize, usize)> = Vec::new();
        let fonts_by_name = fonts.as_ref().map(|(r, b)| {
            let mut m = std::collections::HashMap::new();
            m.insert(r.name.clone(), r.data.clone());
            m.insert(b.name.clone(), b.data.clone());
            m
        });
        for (i, obj) in objs.iter().enumerate() {
            let off = out.len();
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            if let Some(rest) = obj.strip_prefix("FONTFILE:") {
                // "name/len" — the FontFile2 object: dict + the raw
                // TTF bytes as the stream content
                if let Some((name, len)) = rest.rsplit_once('/') {
                    if let Some(data) = fonts_by_name
                        .as_ref()
                        .and_then(|m| m.get(name))
                    {
                        out.extend_from_slice(
                            format!(
                                "<< /Length {} /Length1 {} >>\nstream\n",
                                len, len
                            )
                            .as_bytes(),
                        );
                        out.extend_from_slice(data);
                        out.extend_from_slice(b"\nendstream\nendobj\n");
                    }
                }
            } else {
                out.extend_from_slice(obj.as_bytes());
                out.extend_from_slice(b"\nendobj\n");
            }
            xref.push((i + 1, off));
        }
        let xref_off = out.len();
        let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
        for (_num, off) in &xref {
            tail.push_str(&format!("{:010} 00000 n \n", off));
        }
        tail.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objs.len() + 1,
            xref_off
        ));
        out.extend_from_slice(tail.as_bytes());
        out
    }
}

/// Print / PDF-export entry point: save the report as a .pdf file.
pub fn export_pdf(
    doc: &Document,
    path: &std::path::Path,
    group_field: Option<&str>,
) -> Result<usize, String> {
    let report = PrintReport::from_document(doc, group_field);
    let bytes = report.to_pdf();
    let n = pages_count(&report);
    std::fs::write(path, bytes)
        .map_err(|e| format!("could not write {}: {}", path.display(), e))?;
    Ok(n)
}

fn pages_count(report: &PrintReport) -> usize {
    report.pages(None).len()
}

#[allow(dead_code)]
/// The cover image field of a collection, if any.
pub fn cover_field(coll: &Collection) -> Option<String> {
    coll.fields
        .iter()
        .find(|f| f.borrow().field_type == FieldType::Image)
        .map(|f| f.borrow().name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::collection::CollectionType;
    use crate::data::entry::Entry;

    fn doc_with_books() -> Document {
        let mut doc = Document::new(CollectionType::Book);
        for (title, author, year) in [
            ("B1", "A. One", "1990"),
            ("B2", "B. Two", "1991"),
            ("B3", "A. One", "1992"),
        ] {
            let id = doc.alloc_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, false);
            e.set_field("author", author, false);
            e.set_field("pub_year", year, false);
            doc.cur_mut().add_entry(e);
        }
        doc
    }

    #[test]
    fn pdf_bytes_valid() {
        let doc = doc_with_books();
        let bytes = PrintReport::from_document(&doc, None).to_pdf();
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let s = String::from_utf8_lossy(&bytes);
        let pages = s.matches("/Type /Page ").count();
        assert!(pages >= 1, "at least one page");
    }

    #[test]
    fn pdf_file_written() {
        let doc = doc_with_books();
        let tmp = std::env::temp_dir().join("tellico-print-test.pdf");
        let n = export_pdf(&doc, &tmp, None).unwrap();
        assert!(n >= 1);
        let data = std::fs::read(&tmp).unwrap();
        assert!(data.len() > 500);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn escape_specials() {
        assert_eq!(pdf_escape("a(b)\\c"), "a\\(b\\)\\\\c");
        assert_eq!(pdf_escape("héllo"), "héllo"); // Latin-1 kept
        assert_eq!(pdf_escape("日本"), "??"); // not representable
    }

    /// Этап 35: the embedded font path writes RUSSIAN text as glyph
    /// ids (readable Cyrillic), not as "?" — the font embeds when a
    /// system DejaVu/Liberation face exists.
    #[test]
    fn strip_emoji_removes_faces() {
        let s = PrintReport::strip_emoji("Книга 🔥 одна \u{2764} zwei");
        assert_eq!(s, "Книга  одна  zwei");
        // a plain Cyrillic/latin line is untouched
        assert_eq!(
            PrintReport::strip_emoji("Книга одна"),
            "Книга одна"
        );
    }

    #[test]
    fn embedded_font_keeps_cyrillic() {
        if let Some((reg, _bold)) = load_print_fonts() {
            assert!(reg.glyph('К') != 0, "К has a glyph");
            assert!(reg.glyph('я') != 0, "я has a glyph");
            assert!(reg.glyph('A') != 0);
            let doc = doc_with_books();
            let mut report = PrintReport::from_document(&doc, None);
            report.title = "Книга одна".into();
            let bytes = report.to_pdf();
            let s = String::from_utf8_lossy(&bytes);
            // the embedded CIDFontType2 font + raw TrueType stream
            assert!(s.contains("/Subtype /CIDFontType2"), "CID font");
            assert!(s.contains("/FontFile2"), "the font file embeds");
            assert!(s.contains("/BaseFont /PrintFont"));
            assert!(bytes.len() > 700_000, "the font bytes are inside");
            // no question-mark runs in the content streams (the old
            // WinAnsi path wrote (?????) for Cyrillic)
            assert!(
                !s.contains("(?????)"),
                "no ???-mangling of the Cyrillic title"
            );
        }
    }

    /// ЭТАП 39: the report header carries the grouping next to the
    /// collection name in parentheses, and the "Title" column header
    /// line is gone — the preview and the PDF say what is grouped by.
    #[test]
    fn grouped_header_label_and_no_title_line() {
        let doc = doc_with_books();
        let coll_title = doc.cur().title.clone();
        let field_title = doc
            .cur()
            .field_by_name("author")
            .map(|f| f.borrow().title.clone())
            .unwrap_or_default();
        // grouped: "Коллекция (Группировка)"
        let report = PrintReport::from_document(&doc, Some("author"));
        let lines = report.preview_lines();
        assert_eq!(
            lines[0].0,
            format!("{} ({})", coll_title, field_title),
            "the header carries the grouping in parentheses"
        );
        assert!(
            lines.iter().all(|(t, _, _)| t != "Title"),
            "the Title column header must not be printed anymore"
        );
        // ungrouped: just the collection name, no parentheses
        let plain = PrintReport::from_document(&doc, None);
        let lines = plain.preview_lines();
        assert_eq!(lines[0].0, doc.cur().title);
        assert!(lines.iter().all(|(t, _, _)| t != "Title"));
    }

    #[test]
    fn dump_visual_pdf() {
        let mut doc = doc_with_books();
        doc.cur_mut().title = "Библиотека научной фантастики".into();
        {
            let id = doc.alloc_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", "Тёмная башня", false);
            e.set_field("author", "Стивен Кинг", false);
            e.set_field("year", "1982", false);
            doc.cur_mut().add_entry(e);
        }
        let report = PrintReport::from_document(&doc, None);
        let _ = std::fs::write("/tmp/tellico-visual.pdf", report.to_pdf());
    }

    /// The WinAnsi fallback transliterates Russian instead of "?".
    #[test]
    fn translit_fallback() {
        assert_eq!(translit("Книга"), "Kniga");
        assert_eq!(translit("я"), "ya");
    }
}
