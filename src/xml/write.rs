// SPDX-License-Identifier: GPL-2.0-or-later
//! XML writer for the tellico XML v11 format — port of
//! src/translators/tellicoxmlexporter.cpp (valueToXML).

use std::fmt::Write as _;

use crate::data::collection::Collection;
use crate::data::document::{DOCTYPE, DOCTYPE_URL, SYNTAX_VERSION};
use crate::data::entry::Entry;
use crate::data::field::FieldType;

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn attr(s: &str) -> String {
    esc(s)
}

/// Serialize a full document: collection + images.
pub fn write_document(doc: &crate::data::document::Document) -> Result<String, String> {
    let coll = &doc.collection;
    let mut w = String::new();
    let _ = writeln!(w, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(w, r#"<!DOCTYPE tellico PUBLIC '{}' {}'>"#, DOCTYPE, DOCTYPE_URL);
    let _ = writeln!(
        w,
        r#"<tellico xmlns="http://periapsis.org/tellico/" syntaxVersion="{}">"#,
        SYNTAX_VERSION
    );

    // <collection>
    let _ = writeln!(
        w,
        r#" <collection type="{}" title="{}">"#,
        coll.coll_type.to_int(),
        attr(&coll.title)
    );
    if coll.entry_title != "title" {
        let _ = writeln!(w, r#"  <entryTitle>{}</entryTitle>"#, esc(&coll.entry_title));
    }

    // <fields>
    let _ = writeln!(w, "  <fields>");
    for f in &coll.fields {
        let fb = f.borrow();
        let _ = write!(w, "   <field");
        let _ = write!(w, r#" name="{}""#, attr(&fb.name));
        let _ = write!(w, r#" title="{}""#, attr(&fb.title));
        let _ = write!(w, r#" category="{}""#, attr(&fb.category));
        if !fb.allowed.is_empty() {
            let _ = write!(w, r#" allowed="{}""#, attr(&fb.allowed.join(";")));
        }
        if fb.flags != 0 {
            let _ = write!(w, r#" flags="{}""#, fb.flags);
        }
        // format type
        let ft = fb.format.to_int();
        let _ = write!(w, r#" format="{}""#, ft);
        if !fb.description.is_empty() {
            let _ = write!(w, r#" description="{}""#, attr(&fb.description));
        }
        let _ = writeln!(w, r#" type="{}">"#, fb.field_type.to_int());
        for (k, v) in &fb.properties {
            let _ = writeln!(w, r#"    <prop name="{}">{}</prop>"#, attr(k), esc(v));
        }
        let _ = writeln!(w, "   </field>");
    }
    let _ = writeln!(w, "  </fields>");

    // the invisible link groups (этап 32): the single source of
    // truth of every link list, stored separately from the entries;
    // a member entry holds only the «gN» reference in its field
    if !coll.link_groups.is_empty() {
        let _ = writeln!(w, "  <linkGroups>");
        for g in &coll.link_groups {
            let members = g
                .members
                .iter()
                .map(|m| m.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let _ = writeln!(
                w,
                r#"   <group id="{}" field="{}">{}</group>"#,
                g.id,
                attr(&g.field),
                members
            );
        }
        let _ = writeln!(w, "  </linkGroups>");
    }

    // bibtex preamble / macros (bibliography collections)
    if !coll.bibtex_preamble.is_empty() {
        let _ = writeln!(
            w,
            "  <bibtex-preamble>{}</bibtex-preamble>",
            esc(&coll.bibtex_preamble)
        );
    }
    if !coll.macros.is_empty() {
        let _ = writeln!(w, "  <macros>");
        for (name, value) in &coll.macros {
            let _ = writeln!(
                w,
                r#"   <macro name="{}">{}</macro>"#,
                attr(name),
                esc(value)
            );
        }
        let _ = writeln!(w, "  </macros>");
    }

    // entries
    for e in &coll.entries {
        let snap = e.borrow().clone();
        write_entry(&mut w, &snap, coll);
    }

    // images
    if !doc.images.is_empty() {
        let _ = writeln!(w, "  <images>");
        for img in doc.images.iter() {
            let _ = write!(
                w,
                r#"   <image format="{}" id="{}""#,
                attr(&img.format),
                attr(&img.id)
            );
            if img.width > 0 {
                let _ = write!(w, r#" width="{}""#, img.width);
            }
            if img.height > 0 {
                let _ = write!(w, r#" height="{}""#, img.height);
            }
            let _ = writeln!(w, ">{}</image>", img.to_base64());
        }
        let _ = writeln!(w, "  </images>");
    }
    let _ = writeln!(w, " </collection>");

    // borrowers
    if !coll.borrowers.is_empty() {
        let _ = writeln!(w, " <borrowers>");
        for b in &coll.borrowers {
            let _ = write!(
                w,
                r#"  <borrower name="{}" uid="{}">"#,
                attr(&b.name),
                attr(&b.uid)
            );
            for l in &b.loans {
                let _ = writeln!(
                    w,
                    r#"   <loan uid="{}" loanDate="{}" dueDate="{}" entryRef="{}"></loan>"#,
                    attr(&l.uid),
                    attr(&l.loan_date),
                    attr(&l.due_date),
                    l.entry_id
                );
            }
            let _ = writeln!(w, "  </borrower>");
        }
        let _ = writeln!(w, " </borrowers>");
    }

    // filters
    if !coll.filters.is_empty() {
        let _ = writeln!(w, " <filters>");
        for f in &coll.filters {
            let _ = writeln!(
                w,
                r#"  <filter name="{}" match="{}">"#,
                attr(&f.name),
                if f.match_all { "all" } else { "any" }
            );
            for r in &f.rules {
                let _ = writeln!(
                    w,
                    r#"   <rule field="{}" function="{}" pattern="{}"/>"#,
                    attr(&r.field_name),
                    r.function.clone().to_str(),
                    attr(&r.pattern)
                );
            }
            let _ = writeln!(w, "  </filter>");
        }
        let _ = writeln!(w, " </filters>");
    }

    let _ = writeln!(w, "</tellico>");
    Ok(w)
}

/// Write a single entry, like XMLExporter::writeEntry.
fn write_entry(w: &mut String, e: &Entry, coll: &Collection) {
    let _ = writeln!(w, r#"  <entry id="{}">"#, e.id);
    for f in &coll.fields {
        let fb = f.borrow();
        let value = e.field(&fb.name);
        match fb.field_type {
            FieldType::Date => {
                // dates are written as <year><month><day>
                if !value.is_empty() {
                    let (y, m, d) = split_date(&value);
                    let _ = writeln!(
                        w,
                        r#"   <{} calendar="gregorian"><year>{}</year><month>{}</month><day>{}</day></{}>"#,
                        fb.name, y, m, d, fb.name
                    );
                }
            }
            FieldType::Bool => {
                if !value.is_empty() {
                    let _ = writeln!(w, "   <{}>{}</{}>", fb.name, esc(&value), fb.name);
                }
            }
            FieldType::Link => {
                // entry links are exported with an explicit id
                // attribute; the text is the linked entry title for
                // readability of older Tellico versions (C++ 69ccad2)
                if value.is_empty() {
                    continue;
                }
                // a member of an invisible link group (этап 32)
                // stores the «gN» group reference — export it as is;
                // the group's member list lives in <linkGroups>
                if let Some(gid) = value.strip_prefix('g') {
                    if gid.parse::<i64>().is_ok() {
                        let title = coll
                            .entries
                            .iter()
                            .find(|x| x.borrow().id == e.id)
                            .map(|x| x.borrow().field("title"))
                            .unwrap_or_default();
                        let _ = writeln!(
                            w,
                            r#"   <{} id="{}">{}</{}>"#,
                            fb.name,
                            attr(&value),
                            esc(&title),
                            fb.name
                        );
                        continue;
                    }
                }
                for id_str in value.split(';') {
                    let id_str = id_str.trim();
                    if id_str.is_empty() {
                        continue;
                    }
                    if let Ok(id) = id_str.parse::<i64>() {
                        let title = coll
                            .entries
                            .iter()
                            .find(|e| e.borrow().id == id)
                            .map(|e| e.borrow().field("title"))
                            .unwrap_or_default();
                        let _ = writeln!(
                            w,
                            r#"   <{} id="{}">{}</{}>"#,
                            fb.name,
                            id,
                            esc(&title),
                            fb.name
                        );
                    }
                }
            }
            _ => {
                if value.is_empty() {
                    continue;
                }
                if fb.allows_multiple() && value.contains(';') {
                    // multi-value fields are written as
                    // <authors><author>…</author><author>…</author></authors>
                    let plural = plural_of(&fb.name);
                    let singular = fb.name.clone();
                    let _ = writeln!(w, "   <{}>", plural);
                    for part in value.split(';') {
                        let p = part.trim();
                        if !p.is_empty() {
                            let _ = writeln!(w, "    <{}>{}</{}>", singular, esc(p), singular);
                        }
                    }
                    let _ = writeln!(w, "   </{}>", plural);
                } else {
                    let _ = writeln!(w, "   <{}>{}</{}>", fb.name, esc(&value), fb.name);
                }
            }
        }
    }
    let _ = writeln!(w, "  </entry>");
}

/// <authors> for <author>, <genres> for <genre> — matching the C++
/// FieldFormat::pluralFieldName.
fn plural_of(name: &str) -> String {
    if name.ends_with('y') && name.len() > 2 {
        let stem = &name[..name.len() - 1];
        format!("{}ies", stem)
    } else if name.ends_with('s') || name.ends_with("ch") || name.ends_with("sh") {
        format!("{}es", name)
    } else {
        format!("{}s", name)
    }
}

/// Split "yyyy-MM-dd" into parts (year, month, day) with defaults.
fn split_date(value: &str) -> (String, String, String) {
    let parts: Vec<&str> = value.split('-').collect();
    let y = parts.first().copied().unwrap_or("2000").to_string();
    let m = parts.get(1).copied().unwrap_or("1").to_string();
    let d = parts.get(2).copied().unwrap_or("1").to_string();
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::collection::CollectionType;
    use crate::data::document::Document;

    #[test]
    fn roundtrip() {
        let mut doc = Document::new(CollectionType::Book);
        let id = doc.collection.next_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", "A Test Book", true);
        e.set_field("author", "Author One; Author Two", false);
        doc.collection.add_entry(e);
        let xml = write_document(&doc).unwrap();
        assert!(xml.contains(r#"<entry id="1">"#));
        // round-trip
        let (coll, _) = crate::xml::read::read_document(&xml).unwrap();
        assert_eq!(coll.entry_count(), 1);
        let e = coll.entries[0].borrow();
        assert_eq!(e.field("title"), "A Test Book");
        assert_eq!(e.field("author"), "Author One; Author Two");
    }

    #[test]
    fn link_roundtrip_with_id_attribute() {
        // port of the C++ 69ccad2 XML behavior: link fields export as
        // <related id="2">Title</related> and the id is authoritative
        let mut doc = Document::new(CollectionType::Base);
        let mut lf = crate::data::field::Field::new("related", "Related");
        lf.field_type = FieldType::Link;
        doc.collection.add_field(lf);
        for title in ["First Entry", "Second Entry"] {
            let id = doc.collection.next_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, true);
            doc.collection.add_entry(e);
        }
        // entry #1 links to entry #2
        if let Some(e) = doc.collection.entries.first() {
            e.borrow_mut().set_field("related", "2", true);
        }
        let xml = write_document(&doc).unwrap();
        assert!(
            xml.contains(r#"<related id="2">Second Entry</related>"#),
            "link export must carry the id attribute and the title text:             {xml}"
        );
        // round-trip: the id attribute wins over the text
        let (coll, _) = crate::xml::read::read_document(&xml).unwrap();
        let e = coll.entries.first().unwrap().borrow();
        assert_eq!(e.field("related"), "2");
    }

    /// Этап 32: the invisible link groups are saved as a separate
    /// <linkGroups> element and the member entries hold only the
    /// «gN» references — the round-trip restores the identical group.
    #[test]
    fn link_groups_roundtrip() {
        let mut doc = Document::new(CollectionType::Base);
        let mut lf = crate::data::field::Field::new("related", "Related");
        lf.field_type = FieldType::Link;
        doc.collection.add_field(lf);
        for title in ["First Entry", "Second Entry", "Third Entry"] {
            let id = doc.collection.next_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, true);
            doc.collection.add_entry(e);
        }
        // a group of three (a real save path: the first link)
        doc.collection.link_groups.push(crate::data::links::LinkGroup {
            id: 7,
            field: "related".to_string(),
            members: vec![1, 2, 3],
        });
        doc.collection.next_link_group_id = 8;
        for id in [1, 2, 3] {
            if let Some(e) = doc.collection.entries.iter().find(|e| e.borrow().id == id) {
                e.borrow_mut().set_field("related", "g7", true);
            }
        }
        let xml = write_document(&doc).unwrap();
        assert!(
            xml.contains(r#"<group id="7" field="related">1 2 3</group>"#),
            "the group's member list is a separate element: {xml}"
        );
        assert!(
            xml.contains(r#"<related id="g7">"#),
            "the member holds the group reference: {xml}"
        );
        // round-trip: the identical group + references back
        let (coll, _) = crate::xml::read::read_document(&xml).unwrap();
        assert_eq!(coll.link_groups.len(), 1);
        assert_eq!(coll.link_groups[0].id, 7);
        assert_eq!(coll.link_groups[0].field, "related");
        assert_eq!(coll.link_groups[0].members, vec![1, 2, 3]);
        assert_eq!(coll.next_link_group_id, 8, "the next group id continues");
        for id in 1..=3 {
            let e = coll
                .entries
                .iter()
                .find(|e| e.borrow().id == id)
                .unwrap()
                .borrow();
            assert_eq!(e.field("related"), "g7");
            assert_eq!(
                crate::data::links::member_ids(&coll, id, "related"),
                vec![1, 2, 3],
                "every member displays the group's list"
            );
        }
    }
}
