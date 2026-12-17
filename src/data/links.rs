// SPDX-License-Identifier: GPL-2.0-or-later
//! Symmetric PAIRWISE link synchronization.
//!
//! A link field of an entry lists ONLY the OTHER entries linked to it
//! (the entry's own id is never stored — the ✓ row is a display-only
//! marker in the editor). When an entry is saved, its link list is the
//! single authority for ITS OWN relations:
//!
//! * an entry that was added to the list gains the back-reference to
//!   the edited entry (symmetry, the user-requested behaviour);
//! * an entry that was removed from the list loses that
//!   back-reference — and NOTHING else: its links to THIRD entries
//!   stay untouched;
//! * an entry that is NOT in the list is never touched — linking to
//!   B does not pull B's other partners (D, E, …) into the edited
//!   entry's list. Only manually added entries appear in a list.
//! * when every link is removed, the link field is erased from the
//!   entry completely — no empty list data is left behind.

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

/// Write `ids` into entry `id`'s link field, but only when the
/// stored value actually differs. An EMPTY list REMOVES the field
/// from the entry completely — neither a `""` value nor a leftover
/// key may stay behind (no link-list data at all).
fn store_list(coll: &mut Collection, id: EntryId, field: &str, ids: &[EntryId]) {
    if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == id) {
        if ids.is_empty() {
            // an empty-string value (the editor saves "") is data
            // too — the field must be gone entirely
            if e.borrow().has_field(field) {
                e.borrow_mut().set_link_ids(field, &[]);
            }
        } else if e.borrow().link_ids(field) != ids {
            e.borrow_mut().set_link_ids(field, ids);
        }
    }
}

/// Apply the link delta for entry `id` — PAIRWISE semantics.
///
/// * `old` — the pre-edit snapshots `(id, field, ids)`; only the rows
///   of `id` are used.
/// * `new_ids` — the post-edit values; `None` reads them from the
///   stored entry (the normal save path). Used with an explicit value
///   from `add_entry`, before the entry is stored.
///
/// The edited entry's saved list (its own ✓ row stripped — the row is
/// a display-only marker) is written verbatim: it contains exactly
/// the entries the user arranged, in that order. Every DIRECT member
/// of the old or the new list is then synchronized pairwise: added
/// members gain the back-reference, removed members lose it, and the
/// members' own links to third entries are never touched.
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
        // the anchor's list AFTER the save. The editor buffer still
        // carries the visual ✓ self-row (the entry's own id) — the
        // stored list NEVER contains it.
        let cur_raw: Vec<i64> = match new_ids {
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
        let old_raw: Vec<i64> = old
            .iter()
            .find(|(eid, fname, _)| *eid == id && fname == field)
            .map(|(_, _, v)| v.clone())
            .unwrap_or_default();
        // pairwise storage: only OTHER entries, never self (also
        // strips a self id left over from older group-model files)
        let cur: Vec<i64> = cur_raw.iter().copied().filter(|x| *x != id).collect();
        let oldv: Vec<i64> = old_raw.iter().copied().filter(|x| *x != id).collect();
        // write the anchor's clean list — an empty list removes the
        // field completely; a legacy self-row is normalized away
        store_list(coll, id, field, &cur);
        if cur == oldv {
            continue; // the direct relations did not change
        }
        // pairwise sync of the DIRECT members (old ∪ new, no self)
        let mut members: Vec<i64> = Vec::new();
        for m in oldv.iter().chain(cur.iter()) {
            if *m != id && !members.contains(m) {
                members.push(*m);
            }
        }
        for m in members {
            if let Some(entry) = coll.entries.iter().find(|e| e.borrow().id == m) {
                let mut list = entry.borrow().link_ids(field);
                // a member never stores itself either (legacy files)
                list.retain(|x| *x != m);
                if cur.contains(&m) {
                    // an added/kept member gains the back-reference;
                    // its links to OTHER entries are not touched
                    if !list.contains(&id) {
                        list.push(id);
                    }
                } else {
                    // a removed member loses ONLY the back-reference
                    list.retain(|x| *x != id);
                }
                store_list(coll, m, field, &list);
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

    fn set_ids(coll: &mut Collection, id: EntryId, field: &str, ids: &[i64]) {
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == id) {
            e.borrow_mut().set_link_ids(field, ids);
        }
    }

    fn link_field_name(coll: &Collection) -> String {
        link_fields(coll)[0].clone()
    }

    /// Adding links is SYMMETRIC but pairwise: A listing B and C gives
    /// A=[B,C], B=[A], C=[A] — B and C do NOT gain each other (only
    /// manually added entries appear in a list; the editor's ✓ row of
    /// the entry itself is never stored).
    #[test]
    fn pairwise_symmetric_add() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // A's editor buffer lists itself (the ✓ row) plus B and C
        set_ids(&mut coll, a, &lf, &[a, b, c]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, c], "no self row stored");
        assert_eq!(ids_of(&coll, b, &lf), vec![a], "B gained only A");
        assert_eq!(ids_of(&coll, c, &lf), vec![a], "C gained only A");

        // A then adds D and drops C: C loses A, D gains A, B is kept
        let d = add(&mut coll, "D");
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[a, b, d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, d]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a], "B keeps A");
        assert!(ids_of(&coll, c, &lf).is_empty(), "C lost its only link");
        assert_eq!(ids_of(&coll, d, &lf), vec![a], "D gained only A");
    }

    /// A third entry is NEVER pulled in: linking A to B (which is
    /// linked to D and E) must not add D or E to A's list — and must
    /// not add A to D's or E's lists. Only manually added entries
    /// appear.
    #[test]
    fn third_party_not_pulled_in() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let d = add(&mut coll, "D");
        let e_id = add(&mut coll, "E");
        let lf = link_field_name(&coll);

        // B, D and E are linked among themselves (an older file)
        set_ids(&mut coll, b, &lf, &[b, d, e_id]);
        set_ids(&mut coll, d, &lf, &[b, d, e_id]);
        set_ids(&mut coll, e_id, &lf, &[b, d, e_id]);
        // A adds ONLY B
        set_ids(&mut coll, a, &lf, &[a, b]);
        apply(&mut coll, a, &[], None);
        assert_eq!(
            ids_of(&coll, a, &lf),
            vec![b],
            "A lists ONLY the manually added B"
        );
        assert_eq!(ids_of(&coll, b, &lf), vec![d, e_id, a], "B gained A, kept D and E");
        assert_eq!(
            ids_of(&coll, d, &lf),
            vec![b, d, e_id],
            "D is not a member of A's edit: it gains no A (its legacy \
             self row goes away with its own next save)"
        );
        assert!(!ids_of(&coll, d, &lf).contains(&a), "D did NOT gain A");
        assert_eq!(
            ids_of(&coll, e_id, &lf),
            vec![b, d, e_id],
            "E is not touched either: no A (legacy self row goes with its own save)"
        );
        assert!(!ids_of(&coll, e_id, &lf).contains(&a), "E did NOT gain A");

        // D's OWN next edit normalizes its legacy self row away and
        // leaves only its real partners
        let old_d: Vec<(EntryId, String, Vec<i64>)> = vec![(d, lf.clone(), vec![b, d, e_id])];
        set_ids(&mut coll, d, &lf, &[b, d, e_id]);
        apply(&mut coll, d, &old_d, None);
        assert_eq!(ids_of(&coll, d, &lf), vec![b, e_id], "self row gone");
        assert_eq!(ids_of(&coll, b, &lf), vec![d, e_id, a]);
    }

    /// Removing a link removes ONLY that relation: the removed entry
    /// keeps its links to third entries, and the third entries keep
    /// theirs.
    #[test]
    fn removal_keeps_third_party_links() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        // pairs A—B and B—D (each manually linked)
        set_ids(&mut coll, a, &lf, &[b]);
        set_ids(&mut coll, b, &lf, &[d, a]);
        set_ids(&mut coll, d, &lf, &[b]);
        // A drops B
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b])];
        set_ids(&mut coll, a, &lf, &[]);
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, a, &lf).is_empty());
        assert_eq!(
            ids_of(&coll, b, &lf),
            vec![d],
            "B lost only A, its link to D stays"
        );
        assert_eq!(ids_of(&coll, d, &lf), vec![b], "D—B is untouched");
    }

    /// When EVERY link is removed, NO link-list data stays behind:
    /// the field key is gone from the entries' data (not an empty
    /// string), on the edited entry and on the removed members.
    #[test]
    fn all_links_removed_leaves_no_data() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        set_ids(&mut coll, a, &lf, &[b, c]);
        set_ids(&mut coll, b, &lf, &[a]);
        set_ids(&mut coll, c, &lf, &[a]);
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b, c])];
        set_ids(&mut coll, a, &lf, &[]);
        apply(&mut coll, a, &old, None);

        let has_key = |coll: &Collection, id: EntryId| -> bool {
            coll.entries
                .iter()
                .find(|e| e.borrow().id == id)
                .map(|e| e.borrow().has_field(&lf))
                .unwrap_or(false)
        };
        assert!(!has_key(&coll, a), "A stores no list at all");
        assert!(!has_key(&coll, b), "B stores no list at all");
        assert!(!has_key(&coll, c), "C stores no list at all");
        assert!(ids_of(&coll, a, &lf).is_empty());
        assert!(ids_of(&coll, b, &lf).is_empty());
        assert!(ids_of(&coll, c, &lf).is_empty());

        // the REAL editor paths leave no data either: the save writes
        // the raw buffer first (an empty "" or a lone ✓ self row) and
        // apply() must erase the field completely after it
        for raw in ["", "1"] {
            set_ids(&mut coll, a, &lf, &[b, c]);
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
                e.borrow_mut().set_field(&lf, raw, false);
            }
            apply(&mut coll, a, &[(a, lf.clone(), vec![b, c])], None);
            assert!(
                !has_key(&coll, a),
                "buffer {:?}: no key, no empty value left",
                raw
            );
            assert!(!has_key(&coll, b), "buffer {:?}: B clean", raw);
            assert!(!has_key(&coll, c), "buffer {:?}: C clean", raw);
        }
    }

    /// A lone ✓ self row (the user deleted every other row) is NOT a
    /// link: the list is empty and the field holds no data. Legacy
    /// group-model lists (self stored inside) are normalized on the
    /// next save.
    #[test]
    fn self_only_and_legacy_self_rows_clear() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        // the buffer keeps only the ✓ self row
        set_ids(&mut coll, a, &lf, &[a]);
        apply(&mut coll, a, &[], None);
        assert!(ids_of(&coll, a, &lf).is_empty(), "a lone self row is no list");
        assert!(
            !coll
                .entries
                .iter()
                .find(|e| e.borrow().id == a)
                .map(|e| e.borrow().field(&lf) != "")
                .unwrap_or(false),
            "A stores no list data at all"
        );

        // a legacy file still stores each entry's own id — the next
        // save of A (adding C) strips A's self row and normalizes the
        // touched member B
        let c = add(&mut coll, "C");
        set_ids(&mut coll, a, &lf, &[a, b]);
        set_ids(&mut coll, b, &lf, &[a, b]);
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b])];
        set_ids(&mut coll, a, &lf, &[a, b, c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, c], "self stripped, B and C kept");
        assert_eq!(ids_of(&coll, b, &lf), vec![a], "B: legacy self row gone, A kept");
        assert_eq!(ids_of(&coll, c, &lf), vec![a]);
    }

    /// Link edits must NEVER write one entry's data into another
    /// entry: only the LINK field of a directly touched member is
    /// synchronized; every other field of every other entry stays
    /// exactly as it was (both when links are added and when they are
    /// removed).
    #[test]
    fn link_sync_never_touches_other_fields() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // B and C carry their OWN data in ordinary fields
        for (id, author, year) in [(b, "Автор Бов", "2001"), (c, "Автор Вов", "2002")] {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == id) {
                let mut eb = e.borrow_mut();
                eb.set_field("author", author, false);
                eb.set_field("cr_year", year, false);
            }
        }
        let field_of = |coll: &Collection, id: EntryId, name: &str| -> String {
            coll.entries
                .iter()
                .find(|e| e.borrow().id == id)
                .map(|e| e.borrow().field(name).to_string())
                .unwrap_or_default()
        };

        // ADD: A links B and C — they gain ONLY the back-reference
        set_ids(&mut coll, a, &lf, &[a, b, c]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a]);
        assert_eq!(field_of(&coll, b, "author"), "Автор Бов");
        assert_eq!(field_of(&coll, b, "cr_year"), "2001");
        assert_eq!(field_of(&coll, c, "author"), "Автор Вов");
        assert_eq!(field_of(&coll, c, "cr_year"), "2002");
        assert_eq!(field_of(&coll, b, "title"), "B");
        assert_eq!(field_of(&coll, c, "title"), "C");

        // REMOVE: A drops B — B loses the link (no list left) but
        // keeps ALL its own data
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b, c])];
        set_ids(&mut coll, a, &lf, &[c]);
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, b, &lf).is_empty());
        assert_eq!(ids_of(&coll, a, &lf), vec![c]);
        assert_eq!(field_of(&coll, b, "author"), "Автор Бов");
        assert_eq!(field_of(&coll, b, "cr_year"), "2001");
        assert_eq!(field_of(&coll, b, "title"), "B");

        // no duplicates can appear in any entry's list either
        for id in [a, b, c] {
            let ids = ids_of(&coll, id, &lf);
            let mut uniq = ids.clone();
            uniq.sort();
            uniq.dedup();
            assert_eq!(ids.len(), uniq.len(), "duplicates in {:?} of {}", ids, id);
        }
    }
}
