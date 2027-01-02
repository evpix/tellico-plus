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
    // a legacy `.tc`/`.xml` export carries the ACTIVE collection
    // only — the original Tellico format has no notion of several
    // collections in one file (
    let coll = doc.cur();
    let mut w = String::new();
    let _ = writeln!(w, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    // both the public AND the system identifier are quoted — the
    // unquoted system URL broke the stricter quick-xml 0.43 parser
    let _ = writeln!(
        w,
        r#"<!DOCTYPE tellico PUBLIC '{}' '{}'>"#,
        DOCTYPE, DOCTYPE_URL
    );
    let _ = writeln!(
        w,
        r#"<tellico xmlns="http://periapsis.org/tellico/" syntaxVersion="{}">"#,
        SYNTAX_VERSION
    );
    write_collection_body(&mut w, coll, &doc.link_groups, Some(doc));
    let _ = writeln!(w, "</tellico>");
    Ok(w)
}

/// The `<fields>` block of a collection.
pub(crate) fn write_fields(w: &mut String, coll: &Collection) {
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
        // W57-3: the default value (edited in the Fields dialog) is
        // saved — it used to be silently dropped
        if !fb.default_value.is_empty() {
            let _ = write!(w, r#" default="{}""#, attr(&fb.default_value));
        }
        let _ = writeln!(w, r#" type="{}">"#, fb.field_type.to_int());
        for (k, v) in &fb.properties {
            let _ = writeln!(w, r#"    <prop name="{}">{}</prop>"#, attr(k), esc(v));
        }
        let _ = writeln!(w, "   </field>");
    }
    let _ = writeln!(w, "  </fields>");
}

/// The body of one `<collection>` element: fields, the link groups
/// visible to it, preamble/macros, entries. `doc_images` — the
/// document image store for the legacy single-collection export
/// (`None` in the `.tp` writer, which stores the images at the file
/// level itself).
pub(crate) fn write_collection_body(
    w: &mut String,
    coll: &Collection,
    doc_groups: &[crate::data::links::LinkGroup],
    doc_images: Option<&crate::data::document::Document>,
) {
    let _ = writeln!(
        w,
        r#" <collection type="{}" title="{}">"#,
        coll.coll_type.to_int(),
        attr(&coll.title)
    );
    if coll.entry_title != "title" {
        let _ = writeln!(w, r#"  <entryTitle>{}</entryTitle>"#, esc(&coll.entry_title));
    }
    write_fields(w, coll);

    // the invisible link groups (
    // truth of every link list, stored separately from the entries;
    // a member entry holds only the «gN» reference in its field.
    // In a legacy single-collection export the groups are filtered
    // to the members that live in THIS collection (a cross-
    // collection member cannot be represented in the format)
    let own: Vec<&crate::data::links::LinkGroup> = doc_groups
        .iter()
        .filter(|g| {
            g.field.is_empty()
                || coll.fields.iter().any(|f| f.borrow().name == g.field)
        })
        .collect();
    if !own.is_empty() {
        let _ = writeln!(w, "  <linkGroups>");
        for g in own {
            let members: Vec<String> = g
                .members
                .iter()
                .filter(|m| coll.entries.iter().any(|e| e.borrow().id == **m))
                .map(|m| m.to_string())
                .collect();
            if members.len() < 2 {
                continue;
            }
            let members = members.join(" ");
            // W57-3: the custom display name is written too (it was
            // lost on every legacy round trip)
            let label_attr = if g.label.is_empty() {
                String::new()
            } else {
                format!(r#" label="{}""#, attr(&g.label))
            };
            let _ = writeln!(
                w,
                r#"   <group id="{}" field="{}"{}>{}</group>"#,
                g.id,
                attr(&g.field),
                label_attr,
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
        write_entry(w, &snap, coll);
    }

    // images — the legacy export keeps them INSIDE the collection
    if let Some(doc) = doc_images {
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
    }
    // W57-3: borrowers and filters belong INSIDE <collection> (the
    // original Tellico format) — the `.tp` writer uses the same body,
    // and loans/filters used to vanish from every `.tp` file
    write_borrowers(w, coll);
    write_filters(w, coll);
    let _ = writeln!(w, " </collection>");
}

/// The `<borrowers>` block.
pub(crate) fn write_borrowers(w: &mut String, coll: &Collection) {
    if coll.borrowers.is_empty() {
        return;
    }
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

/// The `<filters>` block.
pub(crate) fn write_filters(w: &mut String, coll: &Collection) {
    if coll.filters.is_empty() {
        return;
    }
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

/// The document-level `<images>` block (the.tp format,
pub(crate) fn write_images(w: &mut String, images: &crate::data::image::ImageStore) {
    if images.is_empty() {
        return;
    }
    let _ = writeln!(w, "  <images>");
    for img in images.iter() {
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
                // a member of an invisible link group (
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
pub(crate) fn plural_of(name: &str) -> String {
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
        let id = doc.cur_mut().next_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", "A Test Book", true);
        e.set_field("author", "Author One; Author Two", false);
        doc.cur_mut().add_entry(e);
        let xml = write_document(&doc).unwrap();
        assert!(xml.contains(r#"<entry id="1">"#));
        // round-trip
        let (coll, _images, _g, _n) = crate::xml::read::read_document(&xml).unwrap();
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
        doc.cur_mut().add_field(lf);
        for title in ["First Entry", "Second Entry"] {
            let id = doc.cur_mut().next_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, true);
            doc.cur_mut().add_entry(e);
        }
        // entry #1 links to entry #2
        if let Some(e) = doc.cur().entries.first() {
            e.borrow_mut().set_field("related", "2", true);
        }
        let xml = write_document(&doc).unwrap();
        assert!(
            xml.contains(r#"<related id="2">Second Entry</related>"#),
            "link export must carry the id attribute and the title text:             {xml}"
        );
        // round-trip: the id attribute wins over the text
        let (coll, _images, _g, _n) = crate::xml::read::read_document(&xml).unwrap();
        let e = coll.entries.first().unwrap().borrow();
        assert_eq!(e.field("related"), "2");
    }

    ///
    /// <linkGroups> element and the member entries hold only the
    /// «gN» references — the round-trip restores the identical group.
    #[test]
    fn link_groups_roundtrip() {
        let mut doc = Document::new(CollectionType::Base);
        let mut lf = crate::data::field::Field::new("related", "Related");
        lf.field_type = FieldType::Link;
        doc.cur_mut().add_field(lf);
        for title in ["First Entry", "Second Entry", "Third Entry"] {
            let id = doc.cur_mut().next_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, true);
            doc.cur_mut().add_entry(e);
        }
        // a group of three (a real save path: the first link)
        doc.link_groups.push(crate::data::links::LinkGroup {
            label: String::new(),
            id: 7,
            field: "related".to_string(),
            members: vec![1, 2, 3],
        });
        doc.next_link_group_id = 8;
        for id in [1, 2, 3] {
            if let Some(e) = doc.cur().entries.iter().find(|e| e.borrow().id == id) {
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
        let (coll, _images, _groups, _ng) = crate::xml::read::read_document(&xml).unwrap();
        assert_eq!(_groups.len(), 1);
        assert_eq!(_groups[0].id, 7);
        assert_eq!(_groups[0].field, "related");
        assert_eq!(_groups[0].members, vec![1, 2, 3]);
        assert_eq!(_ng, 8, "the next group id continues");
        let doc = crate::data::document::Document {
            collections: vec![coll],
            active: 0,
            link_groups: _groups,
            next_link_group_id: _ng,
            next_entry_id: 1,
            images: _images,
            filename: None,
            dirty: false,
            imported: false,
        };
        for id in 1..=3 {
            let e = doc
                .cur()
                .entries
                .iter()
                .find(|e| e.borrow().id == id)
                .unwrap()
                .borrow();
            assert_eq!(e.field("related"), "g7");
            assert_eq!(
                crate::data::links::member_ids(&doc, id, "related"),
                vec![1, 2, 3],
                "every member displays the group's list"
            );
        }
    }
}
