// SPDX-License-Identifier: GPL-2.0-or-later
//! HTML exporter — a native Rust implementation of the tellico2html.xsl
//! template output: an index grouped by the first groupable field
//! with entries and cover images, replacing the C++ libxslt pipeline.

use std::fmt::Write as _;

use crate::data::collection::Collection;
use crate::data::document::Document;
use crate::data::field::FieldType;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Export the collection as a standalone HTML page.
pub fn export_html(doc: &Document, grouped: bool) -> Result<String, String> {
    let coll = &doc.collection;
    let mut w = String::new();
    let _ = writeln!(w, "<!DOCTYPE html>");
    let _ = writeln!(w, "<html lang=\"en\">");
    let _ = writeln!(w, "<head>");
    let _ = writeln!(w, r#"<meta charset="utf-8">"#);
    let _ = writeln!(w, "<title>{}</title>", esc(&coll.title));
    let _ = writeln!(w, "<style>");
    let _ = writeln!(
        w,
        "body {{ font-family: sans-serif; margin: 2em; max-width: 60em; }}
         h1 {{ border-bottom: 2px solid #369; }}
         h2 {{ color: #369; margin-top: 1.5em; }}
         .entry {{ margin: 0.6em 0; }}
         .entry img {{ vertical-align: middle; margin-right: 0.8em; max-height: 60px; }}
         .meta {{ color: #666; }}"
    );
    let _ = writeln!(w, "</style>");
    let _ = writeln!(w, "</head>");
    let _ = writeln!(w, "<body>");
    let _ = writeln!(
        w,
        "<h1>{} <small>({} entries)</small></h1>",
        esc(&coll.title),
        coll.entry_count()
    );

    // find a cover image field
    let img_field = coll
        .fields
        .iter()
        .find(|f| f.borrow().field_type == FieldType::Image)
        .map(|f| f.borrow().name.clone());

    let render_entry = |w: &mut String, e: &crate::data::entry::Entry| {
        let _ = write!(w, r#"<div class="entry">"#);
        if let Some(ref ifn) = img_field {
            let img_id = e.field(ifn);
            if !img_id.is_empty() {
                if let Some(img) = doc.images.get(&img_id) {
                    let data_url = format!(
                        "data:image/{};base64,{}",
                        if img.format == "jpg" { "jpeg" } else { &img.format },
                        img.to_base64()
                    );
                    let _ = write!(w, r#"<img src="{}" alt="cover">"#, data_url);
                }
            }
        }
        let _ = write!(w, "<b>{}</b>", esc(&e.field("title")));
        // a couple of meta fields
        for fname in ["author", "artist", "director", "year", "pub_year"] {
            if let Some(f) = coll.field_by_name(fname) {
                let v = e.formatted_field(&f.borrow());
                if !v.is_empty() {
                    let _ = write!(w, r#" <span class="meta">— {}</span>"#, esc(&v));
                    break;
                }
            }
        }
        let year = e.field("year");
        if !year.is_empty() {
            let _ = write!(w, r#" <span class="meta">({})</span>"#, esc(&year));
        }
        let _ = writeln!(w, "</div>");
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
                let _ = writeln!(w, "<h2>{} <small>({})</small></h2>", esc(&gname), entries.len());
                for e in &entries {
                    render_entry(&mut w, &e.borrow().clone());
                }
            }
            let _ = writeln!(w, "</body></html>");
            return Ok(w);
        }
    }
    for e in &coll.entries {
        render_entry(&mut w, &e.borrow().clone());
    }
    let _ = writeln!(w, "</body></html>");
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::collection::CollectionType;
    use crate::data::entry::Entry;

    #[test]
    fn html_export() {
        let mut doc = Document::new(CollectionType::Book);
        let id = doc.collection.next_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", "A <Book>", false);
        e.set_field("author", "Doe, John", false);
        doc.collection.add_entry(e);
        let h = export_html(&doc, false).unwrap();
        assert!(h.contains("<b>A &lt;Book&gt;</b>"));
        assert!(h.contains("<h1>Books"));
        // author has Name format: "Doe, John" -> "John Doe"
        assert!(h.contains("— John Doe"));
    }
}
