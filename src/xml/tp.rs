// SPDX-License-Identifier: GPL-2.0-or-later
//! The `.tp` (Tellico Plus) file format —
//! our own, independent of the original Tellico file format: one XML
//! document holds SEVERAL named collections, the file-level
//! link groups (a group may join entries of DIFFERENT collections)
//! and the image store. The field/entry XML inside a `<collection>`
//! is the same serialization the legacy writer produces, but the
//! container, the root element, the multi-collection layout and the
//! document-level link groups are ours.
//!
//! ```xml
//! <?xml version="1.0" encoding="UTF-8"?>
//! <tellico-plus syntaxVersion="1">
//!  <active>0</active>
//!  <collections>
//!   <collection type="2" title="Книги">…fields, entries…</collection>
//!   <collection type="6" title="Комиксы">…</collection>
//!  </collections>
//!  <linkGroups>
//!   <group id="1" field="related">3 7 12</group>
//!  </linkGroups>
//!  <images>…</images>
//! </tellico-plus>
//! ```
//!
//! Since stage 57 the `.tp` FILE is a zip archive holding this XML as
//! the entry `tellico-plus.xml` (deflate-compressed — the same kind of
//! container as the `.tc` files the program imports; see
//! `xml::zip::write_tp`). Plain-XML `.tp` files written by the earlier
//! versions are still opened: `Document::load` dispatches by content.
use quick_xml::events::Event;
use quick_xml::Reader;
use std::fmt::Write as _;

use crate::data::collection::Collection;
use crate::data::document::{Document, TP_SYNTAX_VERSION};

use super::read::State;
use super::write;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn attr(s: &str) -> String {
    esc(s)
}

/// Serialize the WHOLE document (all collections, the link groups,
/// the images) into the `.tp` XML.
pub fn write_tp(doc: &Document) -> Result<String, String> {
    let mut w = String::new();
    let _ = writeln!(w, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        w,
        r#"<tellico-plus syntaxVersion="{}">"#,
        TP_SYNTAX_VERSION
    );
    let _ = writeln!(w, " <active>{}</active>", doc.active);
    let _ = writeln!(w, " <collections>");
    for c in &doc.collections {
        // no per-collection link groups and no inline images here:
        // both live at the FILE level in this format
        write::write_collection_body(&mut w, c, &[], None);
    }
    let _ = writeln!(w, " </collections>");
    if !doc.link_groups.is_empty() {
        let _ = writeln!(w, " <linkGroups>");
        for g in &doc.link_groups {
            let members = g
                .members
                .iter()
                .map(|m| m.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            // the custom display name round-trips through the
            // optional label attribute (
            let label_attr = if g.label.is_empty() {
                String::new()
            } else {
                format!(r#" label="{}""#, attr(&g.label))
            };
            let _ = writeln!(
                w,
                r#"  <group id="{}" field="{}"{}>{}</group>"#,
                g.id,
                attr(&g.field),
                label_attr,
                members
            );
        }
        let _ = writeln!(w, " </linkGroups>");
    }
    write::write_images(&mut w, &doc.images);
    let _ = writeln!(w, "</tellico-plus>");
    Ok(w)
}

/// Parse the `.tp` XML back into a [`Document`]. The link groups are
/// read as stored (the entries hold their «gN» references); a
/// safety `normalize` pass converts any bare-id legacy list that
/// may have slipped in, exactly like the legacy reader does.
pub fn read_tp(xml: &str) -> Result<Document, String> {
    let mut reader = Reader::from_str(xml);
    // W57-3: NO trimming of text events — with it quick-xml also
    // strips the spaces next to an entity reference (`Tom &amp; Jerry`
    // came back as `Tom&Jerry`); the consumers trim where needed
    reader.config_mut().trim_text(false);

    let mut collections: Vec<Collection> = Vec::new();
    let mut groups_st = State::new();
    let mut images_st = State::new();
    let mut active: usize = 0;
    let mut in_active = false;

    // the current <collection> subtree is fed to its own State
    let mut coll_st: Option<State> = None;
    let mut coll_depth: i64 = 0;
    // which file-level section a text event belongs to
    let mut in_group = false;
    let mut in_image = false;

    let mut buf = Vec::new();
    loop {
        let ev = reader.read_event_into(&mut buf);
        match ev {
            Ok(Event::Start(e)) => {
                let name = e.local_name().to_string();
                let attrs = super::read::collect_attrs_pub(&e);
                if let Some(st) = coll_st.as_mut() {
                    coll_depth += 1;
                    st.start(&name, &attrs);
                } else {
                    match name.as_str() {
                        "collection" => {
                            let mut st = State::new();
                            st.start(&name, &attrs);
                            coll_st = Some(st);
                            coll_depth = 1;
                        }
                        "group" => {
                            in_group = true;
                            groups_st.start(&name, &attrs);
                        }
                        "image" => {
                            in_image = true;
                            images_st.start(&name, &attrs);
                        }
                        "active" => in_active = true,
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().to_string();
                if let Some(st) = coll_st.as_mut() {
                    st.end(&name);
                    coll_depth -= 1;
                    if coll_depth == 0 {
                        let st = coll_st.take().unwrap();
                        if let Some(c) = st.coll {
                            collections.push(c);
                        }
                    }
                } else {
                    match name.as_str() {
                        "active" => in_active = false,
                        "group" => {
                            in_group = false;
                            groups_st.end(&name);
                        }
                        "image" => {
                            in_image = false;
                            images_st.end(&name);
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.local_name().to_string();
                let attrs = super::read::collect_attrs_pub(&e);
                if let Some(st) = coll_st.as_mut() {
                    st.start(&name, &attrs);
                    st.end(&name);
                }
            }
            Ok(Event::Text(e)) => {
                let t = e.as_ref().to_string();
                if let Some(st) = coll_st.as_mut() {
                    st.text(&t);
                } else if in_active {
                    active = t.trim().parse::<usize>().unwrap_or(0);
                } else if in_group {
                    groups_st.text(&t);
                } else if in_image {
                    images_st.text(&t);
                }
            }
            Ok(Event::CData(e)) => {
                let t = e.as_ref().to_string();
                if let Some(st) = coll_st.as_mut() {
                    st.text(&t);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                // W57-3: `&amp;`, `&lt;`, … are separate events (see read.rs)
                let t = super::read::resolve_general_ref(e.as_ref());
                if let Some(st) = coll_st.as_mut() {
                    st.text(&t);
                } else if in_group {
                    groups_st.text(&t);
                } else if in_image {
                    images_st.text(&t);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error: {}", e)),
            _ => {}
        }
        buf.clear();
    }
    if collections.is_empty() {
        return Err("no <collection> element found".to_string());
    }
    let active = active.min(collections.len() - 1);
    let mut doc = Document {
        collections,
        active,
        link_groups: std::mem::take(&mut groups_st.link_groups),
        next_link_group_id: groups_st.next_link_group_id,
        next_entry_id: 1,
        images: std::mem::take(&mut images_st.images),
        filename: None,
        dirty: false,
        imported: false,
    };
    if doc.next_link_group_id <= 1 {
        let max = doc.link_groups.iter().map(|g| g.id).max().unwrap_or(0);
        doc.next_link_group_id = max + 1;
    }
    doc.next_entry_id = doc.max_entry_id().max(1);
    crate::data::links::normalize(&mut doc);
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::collection::CollectionType;
    use crate::data::entry::Entry;
    use crate::data::links::LinkGroup;
    use crate::data::field::{Field, FieldType};

    fn two_collections_doc() -> Document {
        let mut doc = Document::new_named(CollectionType::Book, "Книги");
        doc.cur_mut()
            .add_field(Field::new_typed("related", "Связи записей", FieldType::Link));
        // entries allocated from the FILE-WIDE counter: a=1, b=2
        for title in ["A", "B"] {
            let id = doc.alloc_entry_id();
            let mut e = Entry::new(id);
            e.set_field("title", title, true);
            doc.cur_mut().add_entry(e);
        }
        let mut c2 = Collection::new(CollectionType::ComicBook);
        crate::collections::add_default_fields(&mut c2);
        c2.title = "Комиксы".to_string();
        doc.add_collection(c2);
        doc.active = 0;
        // c joins with a GLOBAL id (3), disjoint from the books'
        let ci = 1;
        let id = doc.alloc_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", "C", true);
        doc.collections[ci].add_entry(e);
        let c = id;
        // a cross-collection group [2, 3, 1]
        doc.link_groups.push(LinkGroup {
            id: 5,
            field: "related".to_string(),
            members: vec![2, c, 1],
            label: String::new(),
        });
        doc.next_link_group_id = 6;
        doc.find_entry(1).unwrap().1.borrow_mut().set_field("related", "g5", true);
        doc.find_entry(2).unwrap().1.borrow_mut().set_field("related", "g5", true);
        doc.find_entry(c).unwrap().1.borrow_mut().set_field("related", "g5", true);
        doc
    }

    #[test]
    fn tp_roundtrip_keeps_everything() {
        let doc = two_collections_doc();
        let xml = write_tp(&doc).unwrap();
        let back = read_tp(&xml).unwrap();
        assert_eq!(back.collections.len(), 2);
        assert_eq!(back.collections[0].title, "Книги");
        assert_eq!(back.collections[0].coll_type, CollectionType::Book);
        assert_eq!(back.collections[1].title, "Комиксы");
        assert_eq!(back.collections[1].coll_type, CollectionType::ComicBook);
        assert_eq!(back.active, 0);
        // entries survived
        assert_eq!(back.collections[0].entries.len(), 2);
        assert_eq!(back.collections[1].entries.len(), 1);
        // the cross-collection group survived verbatim
        assert_eq!(back.link_groups.len(), 1);
        assert_eq!(back.link_groups[0].id, 5);
        assert_eq!(back.link_groups[0].field, "related");
        assert_eq!(back.link_groups[0].members, vec![2, 3, 1]);
        assert_eq!(back.next_link_group_id, 6);
        // the displayed lists resolve through the group
        let ids = crate::data::links::member_ids(&back, 1, "related");
        assert_eq!(ids, vec![2, 3, 1]);
    }

    #[test]
    fn tp_active_index_roundtrips() {
        let doc = two_collections_doc();
        let mut doc = doc;
        doc.active = 1;
        let xml = write_tp(&doc).unwrap();
        let back = read_tp(&xml).unwrap();
        assert_eq!(back.active, 1);
        assert_eq!(back.cur().title, "Комиксы");
    }

    #[test]
    fn tp_rejects_wrong_root() {
        assert!(read_tp("<?xml version=\"1.0\"?><tellico/>").is_err());
    }
}
