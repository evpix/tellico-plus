// SPDX-License-Identifier: GPL-2.0-or-later
//! Symmetric link synchronization (port of the C++ LinkSync::apply,
//! commit 69ccad2).
//!
//! After an entry was saved, the link lists of the entries it points
//! to are updated so the relation stays symmetric in BOTH
//! directions, no matter which of the two entries the link was added
//! in: removing a link on one entry removes the back-reference on
//! the other; adding one appends the back-reference at the end of the
//! other list, preserving order.

use crate::data::collection::Collection;
use crate::data::entry::EntryId;
use crate::data::field::FieldType;

/// The link fields of the collection.
pub fn link_fields(coll: &Collection) -> Vec<String> {
    coll.fields
        .iter()
        .filter(|f| f.borrow().field_type == FieldType::Link)
        .map(|f| f.borrow().name.clone())
        .collect()
}

/// Apply the LinkSync delta for entry `id`.
///
/// * `old` — the pre-edit snapshots `(id, field, ids)`; only the rows
///   of `id` are used.
/// * `new_ids` — the post-edit values; `None` reads them from the
///   stored entry (the normal save path). Used with an explicit value
///   from `add_entry`, before the entry is stored.
///
/// Every added id gets a back-reference appended on its target (if
/// missing); every removed id loses its back-reference.
pub fn apply(
    coll: &mut Collection,
    id: EntryId,
    old: &[(EntryId, String, Vec<i64>)],
    new_ids: Option<&[(String, Vec<i64>)]>,
) {
    let link_fields = link_fields(coll);
    if link_fields.is_empty() {
        return;
    }
    for field in &link_fields {
        // current value after the save
        let cur: Vec<i64> = match new_ids {
            None => coll
                .entries
                .iter()
                .find(|e| e.borrow().id == id)
                .map(|e| e.borrow().link_ids(field))
                .unwrap_or_default(),
            Some(pairs) => pairs
                .iter()
                .find(|(n, _)| n == field)
                .map(|(_, v)| v.clone())
                .unwrap_or_default(),
        };
        let oldv: Vec<i64> = old
            .iter()
            .find(|(eid, fname, _)| *eid == id && fname == field)
            .map(|(_, _, v)| v.clone())
            .unwrap_or_default();
        if cur == oldv {
            continue; // nothing changed
        }
        // ids removed and added by this edit
        for gone in oldv.iter().filter(|i| !cur.contains(i)) {
            if *gone == id {
                continue; // no self-links
            }
            if let Some(target) = coll.entries.iter().find(|e| e.borrow().id == *gone) {
                let mut back: Vec<i64> = target.borrow().link_ids(field);
                back.retain(|b| *b != id);
                target.borrow_mut().set_link_ids(field, &back);
            }
        }
        for added in cur.iter().filter(|i| !oldv.contains(i)) {
            if *added == id {
                continue;
            }
            if let Some(target) = coll.entries.iter().find(|e| e.borrow().id == *added) {
                let mut back: Vec<i64> = target.borrow().link_ids(field);
                if !back.contains(&id) {
                    back.push(id);
                    target.borrow_mut().set_link_ids(field, &back);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::add_default_fields;
    use crate::data::collection::CollectionType;
    use crate::data::entry::Entry;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn book_collection() -> Collection {
        let mut c = Collection::new(CollectionType::Book);
        add_default_fields(&mut c);
        // guarantee a Link field even if the template has none
        if c
            .fields
            .iter()
            .all(|f| f.borrow().field_type != FieldType::Link)
        {
            let mut lf = crate::data::field::Field::new("links", "Связи записей");
            lf.field_type = FieldType::Link;
            c.fields.push(Rc::new(RefCell::new(lf)));
        }
        c
    }

    fn add(coll: &mut Collection, title: &str) -> EntryId {
        let id = coll.next_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", title, false);
        e.cdate = Some(crate::data::entry::today());
        coll.add_entry(e);
        id
    }

    fn ids_of(coll: &Collection, id: EntryId, field: &str) -> Vec<i64> {
        coll.entries
            .iter()
            .find(|e| e.borrow().id == id)
            .map(|e| e.borrow().link_ids(field))
            .unwrap_or_default()
    }

    fn link_field_name(coll: &Collection) -> String {
        link_fields(coll)[0].clone()
    }

    /// Links added on ONE side must appear as back-references on the
    /// other side, and removing them must remove the back-references —
    /// whatever entry the edit happened in.
    #[test]
    fn links_stay_symmetric() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // 1) edit A: link to B and C — both get back-references to A
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[b, c]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![a], "B must point back to A");
        assert_eq!(ids_of(&coll, c, &lf), vec![a], "C must point back to A");

        // 2) edit B: also link to C — A keeps its links, C gains B
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == b) {
            e.borrow_mut().set_link_ids(&lf, &[a, c]);
        }
        apply(&mut coll, b, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a, b]);

        // 3) edit A: remove ALL its links — the back-references on B
        // and C disappear; the links B/C made THEMSELVES stay
        let old: Vec<(EntryId, String, Vec<i64>)> =
            vec![(a, lf.clone(), vec![b, c])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[]);
        }
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, a, &lf).is_empty());
        assert_eq!(ids_of(&coll, b, &lf), vec![c], "B keeps only its own link to C");
        assert_eq!(ids_of(&coll, c, &lf), vec![b], "C keeps only its own link to B");

        // 4) a NEW entry D created with links to B — B gains the
        // back-reference even though the link was added in D
        let d = add(&mut coll, "D");
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == d) {
            e.borrow_mut().set_link_ids(&lf, &[b]);
        }
        apply(&mut coll, d, &[], None);
        assert_eq!(ids_of(&coll, d, &lf), vec![b]);
        assert_eq!(
            ids_of(&coll, b, &lf),
            vec![c, d],
            "B must end up with C (its own) and D (the backref)"
        );
    }
}
