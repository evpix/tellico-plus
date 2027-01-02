// SPDX-License-Identifier: GPL-2.0-or-later
//! CSV importer with header mapping — port of
//! src/translators/csvimporter.cpp (quote-aware parser from
//! csvparser.cpp, field mapping by title or name).

use std::collections::HashMap;

use crate::data::collection::Collection;
use crate::data::entry::Entry;

/// Parse one CSV line honoring quoted fields, like CsvParser.
pub fn parse_line(line: &str) -> Vec<String> {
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

/// Import a CSV file into an existing collection (matching headers to
/// field titles first, then names). Returns the number of entries added.
#[allow(dead_code)]
pub fn import_csv_advanced(coll: &mut Collection, path: &std::path::Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("could not read {}: {}", path.display(), e))?;
    // W57-3: records with line breaks inside quotes stay together
    let mut lines = crate::exporters::csv::split_records(&text).into_iter();

    let header: Vec<String> = match lines.next() {
        Some(l) => parse_line(&l),
        None => return Err("empty CSV file".into()),
    };
    // map each header to a field name (by title, then by name)
    let mapping: Vec<Option<String>> = header
        .iter()
        .map(|h| {
            let h = h.trim();
            coll.fields
                .iter()
                .find(|f| f.borrow().title.eq_ignore_ascii_case(h))
                .map(|f| f.borrow().name.clone())
                .or_else(|| {
                    coll.fields
                        .iter()
                        .find(|f| f.borrow().name.eq_ignore_ascii_case(h))
                        .map(|f| f.borrow().name.clone())
                })
        })
        .collect();

    let mut count = 0usize;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let values = parse_line(&line);
        if values.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let id = coll.next_entry_id();
        let mut e = Entry::new(id);
        for (i, v) in values.iter().enumerate() {
            let fname = match mapping.get(i) {
                Some(Some(f)) => f.clone(),
                _ => continue,
            };
            let v = v.trim();
            if !v.is_empty() {
                // multi-value: existing value joins
                let existing = e.field(&fname);
                let new_value = if existing.is_empty() {
                    v.to_string()
                } else {
                    format!("{}; {}", existing, v)
                };
                e.set_field(&fname, &new_value, false);
            }
        }
        e.cdate = Some(crate::data::entry::today());
        coll.add_entry(e);
        count += 1;
    }
    Ok(count)
}

/// Import CSV text directly (for tests and fetch results).
pub fn import_csv_text(coll: &mut Collection, text: &str) -> Result<usize, String> {
    // W57-3: records with line breaks inside quotes stay together
    let mut lines = crate::exporters::csv::split_records(text).into_iter();
    let header: Vec<String> = match lines.next() {
        Some(l) => parse_line(&l),
        None => return Err("empty CSV text".into()),
    };
    let mapping: Vec<Option<String>> = header
        .iter()
        .map(|h| {
            let h = h.trim();
            coll.fields
                .iter()
                .find(|f| f.borrow().title.eq_ignore_ascii_case(h))
                .map(|f| f.borrow().name.clone())
                .or_else(|| {
                    coll.fields
                        .iter()
                        .find(|f| f.borrow().name.eq_ignore_ascii_case(h))
                        .map(|f| f.borrow().name.clone())
                })
        })
        .collect();
    let mut count = 0usize;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let values = parse_line(&line);
        if values.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let id = coll.next_entry_id();
        let mut e = Entry::new(id);
        for (i, v) in values.iter().enumerate() {
            let fname = match mapping.get(i) {
                Some(Some(f)) => f.clone(),
                _ => continue,
            };
            let v = v.trim();
            if !v.is_empty() {
                e.set_field(&fname, v, false);
            }
        }
        e.cdate = Some(crate::data::entry::today());
        coll.add_entry(e);
        count += 1;
    }
    Ok(count)
}

#[allow(dead_code)]
fn unused(_: &HashMap<String, String>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::add_default_fields;
    use crate::data::collection::CollectionType;

    #[test]
    fn parse_quoted() {
        let l = parse_line(r#""Doe, John",plain,"say ""hi""",last"#);
        assert_eq!(l, vec!["Doe, John", "plain", "say \"hi\"", "last"]);
    }

    #[test]
    fn import_by_title_and_name() {
        let mut coll = Collection::new(CollectionType::Book);
        add_default_fields(&mut coll);
        let n = import_csv_text(
            &mut coll,
            "Title,Author,Publication Year\n\"The Book\",Doe John,1990\n",
        )
        .unwrap();
        assert_eq!(n, 1);
        let e = coll.entries[0].borrow();
        assert_eq!(e.field("title"), "The Book");
        assert_eq!(e.field("author"), "Doe John");
        assert_eq!(e.field("pub_year"), "1990");
    }
}
