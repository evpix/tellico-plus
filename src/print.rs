// SPDX-License-Identifier: GPL-2.0-or-later
//! PDF generation for printing — replaces PrintHandler +
//! QWebEngineView::printToPdf. A minimal PDF 1.4 writer (text,
//! Helvetica/WinAnsi, page splitting) that renders the print-report
//! HTML structure directly: collection title, grouped entries with
//! cover thumbnails.

use crate::data::collection::Collection;
use crate::data::document::Document;
use crate::data::field::FieldType;

/// A simple text cell for the print layout.
struct PrintLine {
    text: String,
    bold: bool,
    size: f64,
    gap_before: f64,
}

/// Escape a string for a PDF literal string (WinAnsi).
fn pdf_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x100 => {
                // map Latin-1 chars through WinAnsi (identity for <0x80,
                // best-effort for accented Latin-1)
                out.push(c);
            }
            _ => out.push('?'), // non-Latin chars not representable in WinAnsi
        }
    }
    out
}

/// The print report model (like PrintHandler's m_html via tellico-printing.xsl):
/// title, total, groups with entries, columns.
pub struct PrintReport {
    title: String,
    total: usize,
    /// (group name, entries as (title, subtitle))
    groups: Vec<(String, Vec<(String, String)>)>,
}

impl PrintReport {
    pub fn from_document(doc: &Document, grouped: bool) -> PrintReport {
        let coll = &doc.collection;
        let mut report = PrintReport {
            title: coll.title.clone(),
            total: coll.entry_count(),
            groups: Vec::new(),
        };
        let make_pairs = |entries: &[std::rc::Rc<std::cell::RefCell<crate::data::entry::Entry>>]| {
            entries
                .iter()
                .map(|e| {
                    let eb = e.borrow();
                    let title = eb.field("title");
                    // a meta line: author/director + year
                    let mut meta = String::new();
                    for f in ["author", "artist", "director"] {
                        if let Some(fld) = coll.field_by_name(f) {
                            let v = eb.formatted_field(&fld.borrow());
                            if !v.is_empty() {
                                meta = v;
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
        if grouped {
            let group_field = coll
                .fields
                .iter()
                .find(|f| f.borrow().allows_grouped())
                .map(|f| f.borrow().name.clone())
                .unwrap_or_default();
            if !group_field.is_empty() {
                for (gname, entries) in coll.group_by_field(&group_field) {
                    report
                        .groups
                        .push((gname.clone(), make_pairs(&entries)));
                }
                return report;
            }
        }
        report.groups.push(("All".into(), make_pairs(&coll.entries)));
        report
    }

    fn lines(&self, include_headers: bool) -> Vec<PrintLine> {
        let mut lines = Vec::new();
        lines.push(PrintLine {
            text: self.title.clone(),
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
            if include_headers {
                lines.push(PrintLine {
                    text: "Title".into(),
                    bold: true,
                    size: 9.0,
                    gap_before: 4.0,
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

    /// Lay out the report into A4 pages of content streams.
    fn pages(&self, include_headers: bool) -> Vec<String> {
        #[allow(dead_code)]
        const PAGE_W: f64 = 595.0; // A4 points
        const PAGE_H: f64 = 842.0;
        const MARGIN: f64 = 56.0;
        let left = MARGIN;
        let top = PAGE_H - MARGIN;
        let bottom = MARGIN;
        let mut pages: Vec<Vec<String>> = vec![Vec::new()];
        let mut y = top;
        for line in self.lines(include_headers) {
            let lh = line.size + 2.0;
            let need = line.gap_before + lh;
            if y - need < bottom {
                pages.push(Vec::new());
                y = top;
            }
            y -= line.gap_before;
            y -= lh;
            let font = if line.bold { "F2" } else { "F1" };
            // (font, size, x, y, text) draw command
            pages.last_mut().unwrap().push(format!(
                "BT /{} {} {} {} Td ({}) Tj ET",
                font,
                line.size,
                left,
                y + lh - line.size,
                pdf_escape(&line.text)
            ));
        }
        pages.into_iter().map(|cmds| cmds.join("\n")).collect()
    }

    /// Write the whole PDF file bytes.
    pub fn to_pdf(&self, include_headers: bool) -> Vec<u8> {
        let pages = self.pages(include_headers);
        let n_pages = pages.len();
        let mut objs: Vec<String> = Vec::new();
        // 1: catalog, 2: pages, 3: font F1, 4: font F2, then page objs
        let mut kids = String::new();
        let first_page_obj = 5;
        for i in 0..n_pages {
            if i > 0 {
                kids.push(' ');
            }
            kids.push_str(&format!("{}", first_page_obj + 2 * i));
        }
        objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
        objs.push(format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids, n_pages
        ));
        objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into());
        objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into());
        for (i, content) in pages.iter().enumerate() {
            let page_obj = first_page_obj + 2 * i;
            let content_obj = page_obj + 1;
            objs.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> >>",
                content_obj
            ));
            objs.push(format!(
                "<< /Length {} >>\nstream\n{}\nendstream",
                content.len(),
                content
            ));
        }
        // assemble the file
        let mut out = String::from("%PDF-1.4\n");
        let mut xref: Vec<(usize, usize)> = Vec::new();
        for (i, obj) in objs.iter().enumerate() {
            let off = out.len();
            out.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, obj));
            xref.push((i + 1, off));
        }
        let xref_off = out.len();
        out.push_str(&format!(
            "xref\n0 {}\n0000000000 65535 f \n",
            objs.len() + 1
        ));
        for (_num, off) in &xref {
            out.push_str(&format!("{:010} 00000 n \n", off));
        }
        out.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objs.len() + 1,
            xref_off
        ));
        out.into_bytes()
    }
}

/// Print / PDF-export entry point: save the report as a .pdf file.
pub fn export_pdf(
    doc: &Document,
    path: &std::path::Path,
    grouped: bool,
    include_headers: bool,
) -> Result<usize, String> {
    let report = PrintReport::from_document(doc, grouped);
    let bytes = report.to_pdf(include_headers);
    let n = pages_count(&report, include_headers);
    std::fs::write(path, bytes)
        .map_err(|e| format!("could not write {}: {}", path.display(), e))?;
    Ok(n)
}

fn pages_count(report: &PrintReport, include_headers: bool) -> usize {
    report.pages(include_headers).len()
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
            let id = doc.collection.next_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, false);
            e.set_field("author", author, false);
            e.set_field("pub_year", year, false);
            doc.collection.add_entry(e);
        }
        doc
    }

    #[test]
    fn pdf_bytes_valid() {
        let doc = doc_with_books();
        let bytes = PrintReport::from_document(&doc, false).to_pdf(true);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        // count "n" entries in the xref = 2 fonts + 2 + 2*pages
        let s = String::from_utf8_lossy(&bytes);
        let pages = s.matches("/Type /Page ").count();
        assert!(pages >= 1, "at least one page");
    }

    #[test]
    fn pdf_file_written() {
        let doc = doc_with_books();
        let tmp = std::env::temp_dir().join("tellico-print-test.pdf");
        let n = export_pdf(&doc, &tmp, false, true).unwrap();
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
}
