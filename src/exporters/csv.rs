// SPDX-License-Identifier: GPL-2.0-or-later
//! CSV export/import — port of src/translators/csvexporter.cpp /
//! csvimporter.cpp (the simple variant).

use std::io::{BufRead, BufReader, Write};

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
        .collection
        .fields
        .iter()
        .map(|f| f.borrow().title.clone())
        .collect();
    let line = titles.iter().map(|t| csv_escape(t)).collect::<Vec<_>>().join(",");
    writeln!(out, "{}", line).map_err(|e| e.to_string())?;
    let mut n = 0;
    for e in &doc.collection.entries {
        let vals: Vec<String> = doc
            .collection
            .fields
            .iter()
            .map(|f| {
                let fb = f.borrow();
                // a link field holds the «gN» group reference —
                // export the resolved member list instead (этап 32)
                if fb.field_type == crate::data::field::FieldType::Link {
                    crate::data::links::export_value(&doc.collection, e.borrow().id, &fb.name)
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

#[allow(dead_code)]
/// Import CSV into the current collection: the first line is the header
/// with field titles; values are added as new entries. Returns count.
pub fn import_csv(app: &mut TellicoApp, path: &std::path::Path) -> usize {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return 0,
    };
    let reader = BufReader::new(file);
    let mut lines = reader.lines().map_while(Result::ok);
    let header: Vec<String> = match lines.next() {
        Some(l) => parse_line(&l),
        None => return 0,
    };
    // map header titles to field names
    let title_to_name: Vec<(String, String)> = {
        let coll = &app.doc.collection;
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
        let id = app.doc.collection.next_entry_id();
        let mut e = crate::data::entry::Entry::new(id);
        for (i, v) in vals.iter().enumerate() {
            let (_, fname) = &title_to_name[i.min(title_to_name.len() - 1)];
            if !fname.is_empty() && !v.trim().is_empty() {
                e.set_field(fname, v.trim(), false);
            }
        }
        e.cdate = Some(crate::data::entry::today());
        app.doc.collection.add_entry(e);
        count += 1;
    }
    if count > 0 {
        app.doc.dirty = true;
    }
    count
}
