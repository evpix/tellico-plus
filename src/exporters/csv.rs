// SPDX-License-Identifier: GPL-2.0-or-later
//! CSV export/import — port of src/translators/csvexporter.cpp /
//! csvimporter.cpp (the simple variant).

use std::io::Write;

use crate::app::TellicoApp;
use crate::data::document::Document;

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Export all entries to CSV (headers = field titles).
pub fn export_csv(doc: &Document, path: &std::path::Path) -> Result<usize, String> {
    let file = std::fs::File::create(path)
        .map_err(|e| format!("could not create {}: {}", path.display(), e))?;
    let mut out = std::io::BufWriter::new(file);
    // header
    let titles: Vec<String> = doc
        .cur()
        .fields
        .iter()
        .map(|f| f.borrow().title.clone())
        .collect();
    let line = titles.iter().map(|t| csv_escape(t)).collect::<Vec<_>>().join(",");
    writeln!(out, "{}", line).map_err(|e| e.to_string())?;
    let mut n = 0;
    for e in &doc.cur().entries {
        let vals: Vec<String> = doc
            .cur()
            .fields
            .iter()
            .map(|f| {
                let fb = f.borrow();
                // a link field holds the «gN» group reference —
                // export the resolved member list instead (
                if fb.field_type == crate::data::field::FieldType::Link {
                    crate::data::links::export_value(&doc, e.borrow().id, &fb.name)
                } else {
                    e.borrow().field(&fb.name)
                }
            })
            .collect();
        let line = vals.iter().map(|v| csv_escape(v)).collect::<Vec<_>>().join(",");
        writeln!(out, "{}", line).map_err(|e| e.to_string())?;
        n += 1;
    }
    out.flush().map_err(|e| e.to_string())?;
    Ok(n)
}

/// Parse a CSV line honoring quoted fields.
#[allow(dead_code)]
fn parse_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                fields.push(cur.clone());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

/// W57-3: split CSV text into logical records. A quoted value may
/// contain line breaks (the exporter quotes such values), so a record
/// ends only at a line break OUTSIDE quotes — the line-by-line
/// importers used to turn every paragraph of a note into a bogus entry.
pub fn split_records(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in text.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                cur.push(ch);
            }
            '\n' if !in_quotes => out.push(std::mem::take(&mut cur)),
            '\r' if !in_quotes => {}
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

#[allow(dead_code)]
/// Import CSV into the current collection: the first line is the header
/// with field titles; values are added as new entries. Returns count.
pub fn import_csv(app: &mut TellicoApp, path: &std::path::Path) -> usize {
    // W57-3: the whole file at once — records with line breaks inside
    // quotes stay together, and a non-UTF-8 file is not imported halfway
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return 0,
    };
    let mut lines = split_records(&text).into_iter();
    let header: Vec<String> = match lines.next() {
        Some(l) => parse_line(&l),
        None => return 0,
    };
    // map header titles to field names
    let title_to_name: Vec<(String, String)> = {
        let coll = app.doc.cur();
        header
            .iter()
            .map(|h| {
                let name = coll
                    .fields
                    .iter()
                    .find(|f| f.borrow().title.eq_ignore_ascii_case(h))
                    .map(|f| f.borrow().name.clone())
                    .unwrap_or_default();
                (h.clone(), name)
            })
            .collect()
    };
    let mut count = 0;
    while let Some(l) = lines.next() {
        let vals = parse_line(&l);
        if vals.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let id = app.doc.alloc_entry_id();
        let mut e = crate::data::entry::Entry::new(id);
        for (i, v) in vals.iter().enumerate() {
            let (_, fname) = &title_to_name[i.min(title_to_name.len() - 1)];
            if !fname.is_empty() && !v.trim().is_empty() {
                e.set_field(fname, v.trim(), false);
            }
        }
        e.cdate = Some(crate::data::entry::today());
        app.doc.cur_mut().add_entry(e);
        count += 1;
    }
    if count > 0 {
        app.doc.dirty = true;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    /// W57-3: a value with paragraphs stays ONE record — the
    /// line-by-line importers used to turn every paragraph into a
    /// bogus entry.
    #[test]
    fn multi_line_values_round_trip() {
        let mut doc = crate::data::document::Document::new_named(
            crate::data::collection::CollectionType::Book,
            "Books",
        );
        let id = doc.alloc_entry_id();
        let mut e = crate::data::entry::Entry::new(id);
        e.set_field("title", "Книга", true);
        e.set_field("comments", "Первая строка\n\nВторая, строка", false);
        doc.cur_mut().add_entry(e);
        let dir = std::env::temp_dir().join(format!("csv-ml-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("t.csv");
        export_csv(&doc, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let mut coll = crate::data::collection::Collection::new(
            crate::data::collection::CollectionType::Book,
        );
        crate::collections::add_default_fields(&mut coll);
        let n = crate::translators::csv_import::import_csv_text(&mut coll, &text).unwrap();
        assert_eq!(n, 1, "one record, not three");
        assert_eq!(
            coll.entries[0].borrow().field("comments"),
            "Первая строка\n\nВторая, строка"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
