// SPDX-License-Identifier: GPL-2.0-or-later
//! RIS importer — port of src/translators/risimporter.cpp.
//! Reads "TY  - BOOK\nTI  - title…" tag-per-line files into a
//! Bibtex collection.

use std::collections::HashMap;

use crate::data::collection::{Collection, CollectionType};
use crate::collections::add_default_fields;
use crate::data::entry::Entry;
use crate::utils::isbn;

fn tag_map() -> HashMap<&'static str, &'static str> {
    [
        ("TI", "title"),
        ("T2", "booktitle"),
        ("A1", "author"),
        ("AU", "author"),
        ("ED", "editor"),
        ("YR", "year"),
        ("PY", "year"),
        ("Y1", "year"),
        ("N1", "note"),
        ("AB", "abstract"),
        ("N2", "abstract"),
        ("KW", "keyword"),
        ("JF", "journal"),
        ("JO", "journal"),
        ("JA", "journal"),
        ("VL", "volume"),
        ("IS", "number"),
        ("PB", "publisher"),
        ("SN", "isbn"),
        ("AD", "address"),
        ("CY", "address"),
        ("UR", "url"),
        ("L1", "pdf"),
        ("T3", "series"),
        ("EP", "pages"),
        ("DO", "doi"),
    ]
    .into_iter()
    .collect()
}

fn type_map() -> HashMap<&'static str, &'static str> {
    [
        ("ABST", "Abstract"),
        ("ADVS", "Audiovisual material"),
        ("ART", "Art Work"),
        ("BILL", "Bill/Resolution"),
        ("BOOK", "book"),
        ("CASE", "Case"),
        ("CHAP", "inbook"),
        ("COMP", "Computer program"),
        ("CONF", "inproceedings"),
        ("CTLG", "Catalog"),
        ("DATA", "Data file"),
        ("ELEC", "Electronic Citation"),
        ("GEN", "Generic"),
        ("HEAR", "Hearing"),
        ("ICOMM", "Internet Communication"),
        ("INPR", "In Press"),
        ("JFULL", "Journal (full)"),
        ("JOUR", "article"),
        ("MAP", "Map"),
        ("MGZN", "article"),
        ("MPCT", "Motion picture"),
        ("MUSIC", "Music score"),
        ("NEWS", "Newspaper"),
        ("PAMP", "Pamphlet"),
        ("PAT", "Patent"),
        ("PCOMM", "Personal communication"),
        ("RPRT", "Report"),
        ("SER", "Serial (BookMonograph)"),
        ("SLIDE", "Slide"),
        ("SOUND", "Sound recording"),
        ("STAT", "Statute"),
        ("THES", "phdthesis"),
        ("UNBILL", "Unenacted bill/resolution"),
        ("UNPB", "unpublished"),
        ("VIDEO", "Video recording"),
    ]
    .into_iter()
    .collect()
}

/// Parse RIS text into a Bibtex collection.
pub fn import_ris(text: &str) -> Result<Collection, String> {
    let tags = tag_map();
    let types = type_map();
    let mut coll = Collection::new(CollectionType::Bibtex);
    add_default_fields(&mut coll);
    // field name lookup by bibtex property (like risFields)
    let bib_to_field: HashMap<String, String> = coll
        .fields
        .iter()
        .map(|f| {
            let fb = f.borrow();
            (
                fb.property("bibtex").cloned().unwrap_or_default(),
                fb.name.clone(),
            )
        })
        .collect();

    let mut entry = Entry::new(coll.next_entry_id());
    let mut sp = String::new();
    let mut ep = String::new();
    let mut count = 0usize;

    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let line = line.trim_end();
        // "TAG  - value" with any amount of space around the hyphen
        if line.len() < 5 {
            continue;
        }
        let tag: String = line.chars().take(2).collect();
        // W57-3: ASCII tags only — a line starting with a multi-byte
        // letter used to panic on the byte slice below
        if tag.len() != 2 || !tag.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let rest = &line[2..];
        let rest = rest.trim_start();
        let value = match rest.strip_prefix('-') {
            Some(v) => v.trim().to_string(),
            None => continue,
        };
        let mut value = value;
        // continuation lines: no tag, append
        while let Some(next) = lines.peek() {
            let n = next.trim();
            if n.is_empty()
                || (n.len() >= 2 && n.as_bytes()[2..].iter().any(|c| *c == b'-'))
                || n.len() < 2
            {
                break;
            }
            // a continuation line does not look like "XX  - ..."
            let first2: String = n.chars().take(2).collect();
            if first2.chars().all(|c| c.is_alphanumeric()) && n.chars().nth(2) == Some(' ') {
                // looks like a tag line
                break;
            }
            value.push_str(&n.trim());
            lines.next();
        }

        // map the tag to a field name
        let mut field_name: Option<String> = None;
        let mut tag = tag.as_str();
        match tag {
            "ER" => {
                // finish entry
                coll.add_entry(entry);
                entry = Entry::new(coll.next_entry_id());
                count += 1;
                continue;
            }
            "TY" => {
                if let Some(t) = types.get(value.as_str()) {
                    let f = bib_to_field.get("entry-type").cloned().unwrap_or_default();
                    if !f.is_empty() {
                        entry.set_field(&f, t, false);
                    }
                }
                continue;
            }
            "SN" => {
                // validate the ISBN; skip if invalid
                if !isbn::is_valid(&value) {
                    continue;
                }
            }
            "SP" => {
                sp = value;
                if !ep.is_empty() {
                    value = join_pages(&sp, &ep);
                } else {
                    continue;
                }
            }
            "EP" => {
                ep = value;
                if !sp.is_empty() {
                    value = join_pages(&sp, &ep);
                    sp.clear();
                    ep.clear();
                } else {
                    continue;
                }
            }
            _ => {
                // year: grab the first part before '/'
                if tags.get(tag) == Some(&"year") {
                    value = value.split('/').next().unwrap_or("").to_string();
                }
            }
        }
        if tag == "SP" && !sp.is_empty() {
            // after joining, clear
            sp.clear();
            tag = "EP";
        }
        // "BT": primary title for books, secondary otherwise
        if tag == "BT" {
            let etype_field = bib_to_field.get("entry-type").cloned().unwrap_or_default();
            let etype = entry.field(&etype_field);
            field_name = Some(if etype == "book" {
                "title".to_string()
            } else {
                "booktitle".to_string()
            });
        } else if let Some(f) = tags.get(tag) {
            field_name = bib_to_field.get(*f).cloned().filter(|s| !s.is_empty());
            if field_name.is_none() {
                // fall back to a field literally named like the bibtex name
                if coll.field_by_name(*f).is_some() {
                    field_name = Some(f.to_string());
                }
            }
        }
        let fname = match field_name {
            Some(f) => f,
            None => continue,
        };
        // multi-value fields join with "; "
        let existing = entry.field(&fname);
        let new_value = if existing.is_empty() {
            value
        } else {
            format!("{}; {}", existing, value)
        };
        entry.set_field(&fname, &new_value, false);
    }
    if count == 0 {
        return Err("no valid RIS entries were found".into());
    }
    Ok(coll)
}

/// Combine SP/EP into a range; if end < start it's really a page count.
fn join_pages(sp: &str, ep: &str) -> String {
    let start: i64 = sp.trim().parse().unwrap_or(0);
    let end: i64 = ep.trim().parse().unwrap_or(0);
    let end = if end > 0 && end < start { start + end } else { end };
    format!("{}-{}", sp.trim(), end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "TY  - BOOK\nTI  - The X Window System\nAU  - Gettys, Jim\nAU  - Karlton, Phil\nPY  - 1990/\nPB  - Digital Press\nSN  - 1-55558-088-2\nER  - \n";

    #[test]
    fn parse_ris() {
        let coll = import_ris(SAMPLE).unwrap();
        assert_eq!(coll.entry_count(), 1);
        let e = coll.entries[0].borrow();
        assert_eq!(e.field("title"), "The X Window System");
        // multiple AU lines join
        assert_eq!(e.field("author"), "Gettys, Jim; Karlton, Phil");
        // year: first part before /
        assert_eq!(e.field("year"), "1990");
        // publisher via tag map -> field with bibtex= "publisher"
        assert_eq!(e.field("publisher"), "Digital Press");
        // entry type
        let etf = coll
            .fields
            .iter()
            .find(|f| f.borrow().property("bibtex").map(|s| s.as_str()) == Some("entry-type"))
            .map(|f| f.borrow().name.clone())
            .unwrap();
        assert_eq!(e.field(&etf), "book");
    }

    #[test]
    fn pages() {
        assert_eq!(join_pages("12", "24"), "12-24");
        // end < start means page count
        assert_eq!(join_pages("100", "8"), "100-108");
    }
}
