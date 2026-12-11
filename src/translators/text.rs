// SPDX-License-Identifier: GPL-2.0-or-later
//! Plain-text list exporter — port of src/translators/textexporter.cpp:
//! "Title by Author (Year)" grouped, a simple column list.

use std::fmt::Write as _;

use crate::data::collection::Collection;
use crate::data::document::Document;

/// Export a simple text report, grouped by the first groupable field
/// like the C++ text exporter's default grouping.
pub fn export_text(doc: &Document, grouped: bool) -> Result<String, String> {
    let coll = &doc.collection;
    let mut w = String::new();
    let _ = writeln!(w, "{}", coll.title);
    let _ = writeln!(w, "{}", "-".repeat(coll.title.chars().count().max(4)));
    let _ = writeln!(w);

    if grouped {
        let group_field = coll
            .fields
            .iter()
            .find(|f| f.borrow().allows_grouped())
            .map(|f| f.borrow().name.clone())
            .unwrap_or_default();
        if !group_field.is_empty() {
            for (gname, entries) in coll.group_by_field(&group_field) {
                let _ = writeln!(w, "{} ({})", gname, entries.len());
                for e in &entries {
                    write_entry_line(&mut w, &e.borrow().clone(), coll);
                }
                let _ = writeln!(w);
            }
            return Ok(w);
        }
    }
    for e in &coll.entries {
        write_entry_line(&mut w, &e.borrow().clone(), coll);
    }
    Ok(w)
}

fn write_entry_line(w: &mut String, e: &crate::data::entry::Entry, coll: &Collection) {
    // formatted values, like the C++ text exporter
    let title = coll
        .field_by_name("title")
        .map(|f| e.formatted_field(&f.borrow()))
        .unwrap_or_else(|| e.field("title"));
    let author_field = coll
        .field_by_name("author")
        .or_else(|| coll.field_by_name("artist"))
        .or_else(|| coll.field_by_name("director"))
        .map(|f| f.borrow().name.clone());
    let author = author_field
        .and_then(|f| coll.field_by_name(&f).map(|ff| e.formatted_field(&ff.borrow())))
        .filter(|s| !s.is_empty())
        .unwrap_or_default();
    let year = {
        let y = e.field("year");
        let y = if y.is_empty() { e.field("pub_year") } else { y };
        y.split(';').next().unwrap_or("").to_string()
    };
    if !author.is_empty() && !year.is_empty() {
        let _ = writeln!(w, "{} by {} ({})", title, author, year);
    } else if !author.is_empty() {
        let _ = writeln!(w, "{} by {}", title, author);
    } else if !year.is_empty() {
        let _ = writeln!(w, "{} ({})", title, year);
    } else {
        let _ = writeln!(w, "{}", title);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::collection::CollectionType;
    use crate::data::entry::Entry;

    #[test]
    fn text_export() {
        let mut doc = Document::new(CollectionType::Book);
        let id = doc.collection.next_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", "A Book", false);
        e.set_field("author", "Doe, John", false);
        e.set_field("pub_year", "1990", false);
        doc.collection.add_entry(e);
        let t = export_text(&doc, false).unwrap();
        // title has Title format ("A" shifts): author Name format
        assert!(t.contains("Book, A by John Doe (1990)"));
    }
}
