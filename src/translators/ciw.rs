// SPDX-License-Identifier: GPL-2.0-or-later
//! CIW importer — port of src/translators/ciwimporter.cpp: the Web of
//! Science plain-text export (tag-per-line: TI/AU/SO/PY/UT…), a
//! bibtex-adjacent format. Maps onto bibliography fields.

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::collections::add_default_fields;

/// CIW tag -> our field name mapping, like the C++ tag map.
fn tag_field(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "TI" => "title",
        "AU" => "author",
        "SO" => "journal", // publication source
        "PU" => "publisher",
        "PY" => "year",
        "VL" => "volume",
        "IS" => "number",
        "BP" => "pages",
        "AB" => "abstract",
        "DE" => "keywords",
        "LA" => "language",
        "PT" => "entry-type",
        "DO" => "doi",
        "UT" => "url",
        "CR" => "cited-references",
        "ID" => "keywords",
        _ => return None,
    })
}

/// Parse a .ciw/.txt export into a bibliography collection.
pub fn import_ciw(text: &str) -> Result<Collection, String> {
    let mut coll = Collection::new(CollectionType::Bibtex);
    add_default_fields(&mut coll);
    let mut entry = Entry::new(0);
    let mut started = false;
    // multi-line fields (AU continues with "   " lines)
    let mut last_field: Option<String> = None;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        // a new record separator: the "FN ..." line followed by "VR 1.0"
        if line.starts_with("FN ") || line.starts_with("VR ") {
            if started && (!entry.field("title").is_empty() || !entry.field("author").is_empty())
            {
                push(&mut coll, &mut entry);
            }
            entry = Entry::new(0);
            started = true;
            last_field = None;
            continue;
        }
        // continuation line: starts with whitespace (indented)
        if line.starts_with(' ') || line.starts_with('\t') {
            let cont = line.trim();
            if let Some(f) = last_field.clone() {
                let existing = entry.field(&f);
                let joined = if existing.is_empty() {
                    cont.to_string()
                } else if f == "author" {
                    format!("{}; {}", existing, cont)
                } else {
                    format!("{} {}", existing, cont)
                };
                entry.set_field(&f, &joined, false);
            }
            continue;
        }
        // tag line: "XX value" with a two-letter tag
        let (tag, value) = match line.split_once(' ') {
            Some((t, v)) => (t.to_string(), v.trim().to_string()),
            None => (line.to_string(), String::new()),
        };
        let field = tag_field(&tag);
        if let Some(f) = field {
            entry.set_field(f, &value, false);
            last_field = Some(f.to_string());
        }
    }
    if started && (!entry.field("title").is_empty() || !entry.field("author").is_empty()) {
        push(&mut coll, &mut entry);
    }
    if coll.entry_count() == 0 {
        return Err("no CIW records found in the file".into());
    }
    Ok(coll)
}

fn push(coll: &mut Collection, entry: &mut Entry) {
    entry.id = coll.next_entry_id();
    entry.cdate = Some(crate::data::entry::today());
    coll.add_entry(std::mem::replace(entry, Entry::new(0)));
}

/// Import a file.
pub fn import_file(path: &std::path::Path) -> Result<Collection, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("can't open {}: {}", path.display(), e))?;
    import_ciw(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "FN Thomson Reuters Web of Science\nVR 1.0\nPT J\nAU Smith, J\n   Lee, K\nTI A Study of Everything\nSO Journal of Everything\nPY 2020\nVL 5\nBP 100-110\nAB This paper studies everything.\nDE science; everything\nLA English\nDO 10.1000/x1\nER\n\nFN Thomson Reuters Web of Science\nVR 1.0\nAU Doe, A\nTI Another Paper\nPY 2021\nER\n";

    #[test]
    fn parses_two_records() {
        let coll = import_ciw(SAMPLE).unwrap();
        assert_eq!(coll.entry_count(), 2);
        let e = coll.entries[0].borrow();
        assert_eq!(e.field("title"), "A Study of Everything");
        assert_eq!(e.field("author"), "Smith, J; Lee, K");
        assert_eq!(e.field("journal"), "Journal of Everything");
        assert_eq!(e.field("year"), "2020");
        assert_eq!(e.field("pages"), "100-110");
        assert_eq!(e.field("doi"), "10.1000/x1");
        assert_eq!(e.field("keywords"), "science; everything");
        let e2 = coll.entries[1].borrow();
        assert_eq!(e2.field("title"), "Another Paper");
        assert_eq!(e2.field("author"), "Doe, A");
    }

    #[test]
    fn empty_fails() {
        assert!(import_ciw("nothing here").is_err());
    }

    #[test]
    fn file_import() {
        let tmp = std::env::temp_dir().join("tellico-ciw-test.txt");
        std::fs::write(&tmp, SAMPLE).unwrap();
        let coll = import_file(&tmp).unwrap();
        assert_eq!(coll.entry_count(), 2);
        let _ = std::fs::remove_file(&tmp);
    }
}
