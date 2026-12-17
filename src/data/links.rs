// SPDX-License-Identifier: GPL-2.0-or-later
//! Shared-group link synchronization with pairwise protections.
//!
//! A link field is ONE shared roster of a group: every member of the
//! group stores the IDENTICAL list — every member's id, the entry
//! itself included (its row shows the ✓ marker). The list the user
//! arranged in the edited entry IS the group: what you see in the
//! editor is exactly what every member shows, in the same order and
//! numbering.
//!
//! Protections carried over from the pairwise model:
//!
//! * NO automatic merging — adding B (a member of another group with
//!   D and E) does NOT pull D or E into the group: only manually
//!   added entries appear in a list. The roster is exactly the
//!   edited entry's arrangement.
//! * REMOVED members keep their links to entries that are NOT in the
//!   new group (two entries removed together stay linked; a member's
//!   outsider link survives its removal).
//! * Adding an entry APPENDS it at the end of the shared roster (the
//!   editor appends the picked entry; the back-references follow the
//!   edited arrangement). The roster keeps the user's arrangement
//!   VERBATIM — moving the own ✓ row down and saving keeps it down;
//!   the anchor only ever JOINS at the end (a legacy self-less list
//!   gets it appended, never inserted at the front).
//! * When every link is removed, the link field is erased from the
//!   entry completely — no empty list data is left behind. A lone
//!   ✓ self row is not a group either.
//! * The edited entry is never added to its own list by picking one:
//!   the group marker joins the roster on SAVE, not in the editor.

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

/// Read a member's stored list.
fn list_of(coll: &Collection, id: EntryId, field: &str) -> Vec<i64> {
    coll.entries
        .iter()
        .find(|e| e.borrow().id == id)
        .map(|e| e.borrow().link_ids(field))
        .unwrap_or_default()
}

/// Apply the link delta for entry `id` — SHARED-GROUP semantics.
///
/// * `old` — the pre-edit snapshots `(id, field, ids)`; only the rows
///   of `id` are used.
/// * `new_ids` — the post-edit values; `None` reads them from the
///   stored entry (the normal save path). Used with an explicit value
///   from `add_entry`, before the entry is stored.
///
/// The new group roster is EXACTLY the edited entry's arrangement,
/// VERBATIM — the user's row order survives a save untouched (the
/// own ✓ row stays wherever the user moved it; it is never forced
/// back to the top). A missing anchor is APPENDED at the end (it
/// joins its group like any other added entry). Duplicates are
/// dropped. The
/// roster is written verbatim onto the edited entry and onto every
/// staying member: one identical list on all members. A member that
/// left the roster keeps its links to entries outside the new group.
/// An outsider whose link to a staying member dies (the member's list
/// is the roster now) loses the stale back-reference symmetrically —
/// no ghost links remain.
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
        // the anchor's list AFTER the save (the editor buffer — it
        // may or may not carry the anchor's own ✓ row; adding to an
        // empty list does not add one)
        let cur_raw: Vec<i64> = match new_ids {
            None => list_of(coll, id, field),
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
        // the roster: the user's arrangement VERBATIM (deduplicated,
        // each id at its first position). The anchor's own row stays
        // exactly where the user put it; a legacy list that lacks it
        // gets it APPENDED at the end — never inserted at the front
        // (id 0 is the new-entry sentinel — never a member)
        let roster = |raw: &[i64]| -> Vec<i64> {
            let mut g: Vec<i64> = Vec::new();
            for x in raw {
                if *x > 0 && !g.contains(x) {
                    g.push(*x);
                }
            }
            if !g.contains(&id) {
                g.push(id);
            }
            g
        };
        let g_new = roster(&cur_raw);
        let g_old = roster(&old_raw);
        // every direct member of the old or the new group
        let mut members: Vec<i64> = Vec::new();
        for m in g_old.iter().chain(g_new.iter()) {
            if *m != id && !members.contains(m) {
                members.push(*m);
            }
        }
        // the final lists, then the symmetric cleanups
        let mut finals: Vec<(EntryId, Vec<i64>)> = Vec::new();
        // (x, m): x loses the stale back-reference to m
        let mut ghosts: Vec<(EntryId, i64)> = Vec::new();
        // the edited entry stores the shared roster — a self-only
        // roster is NO group: nothing is stored at all
        finals.push((id, if g_new.len() > 1 { g_new.clone() } else { vec![] }));
        for &m in &members {
            let lm = list_of(coll, m, field);
            if g_new.contains(&m) {
                // a staying member stores the shared roster verbatim
                finals.push((m, g_new.clone()));
                // the member's links to entries OUTSIDE the group
                // end: those entries lose the back-reference
                for x in &lm {
                    if *x != m && *x != id && !g_new.contains(x) {
                        ghosts.push((*x, m));
                    }
                }
            } else {
                // a removed member keeps its own row and every link
                // that is NOT part of the new group (removed entries
                // stay linked among themselves)
                let keep: Vec<i64> = lm
                    .into_iter()
                    .filter(|x| *x == m || !g_new.contains(x))
                    .collect();
                finals.push((m, keep));
            }
        }
        // resolve the ghost cleanups against the finals
        let mut extra: Vec<(EntryId, Vec<i64>)> = Vec::new();
        for (x, m) in ghosts {
            if let Some((_, v)) = finals.iter_mut().find(|(e, _)| *e == x) {
                v.retain(|y| *y != m);
            } else {
                let mut v = list_of(coll, x, field);
                v.retain(|y| *y != m);
                extra.push((x, v));
            }
        }
        // store everything; a lone self row is NO data
        for (e, v) in finals.into_iter().chain(extra.into_iter()) {
            let clean = if v.len() == 1 && v[0] == e { vec![] } else { v };
            store_list(coll, e, field, &clean);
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
        list_of(coll, id, field)
    }

    fn set_ids(coll: &mut Collection, id: EntryId, field: &str, ids: &[i64]) {
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == id) {
            e.borrow_mut().set_link_ids(field, ids);
        }
    }

    fn link_field_name(coll: &Collection) -> String {
        link_fields(coll)[0].clone()
    }

    fn has_key(coll: &Collection, id: EntryId, field: &str) -> bool {
        coll.entries
            .iter()
            .find(|e| e.borrow().id == id)
            .map(|e| e.borrow().has_field(field))
            .unwrap_or(false)
    }

    /// The edited list IS the group: one identical shared roster —
    /// self row included — on every member, in the edited entry's
    /// order. The buffer does NOT need the anchor's own ✓ row (adding
    /// to an empty list does not add one): the roster adds the anchor
    /// on save.
    #[test]
    fn shared_roster_on_every_member() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // A's editor buffer holds ONLY the picked entries (no ✓ row) —
        // the anchor JOINS at the END, like every added entry
        set_ids(&mut coll, a, &lf, &[b, c]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, c, a], "anchor appended at the end");
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c, a], "identical roster, self included");
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c, a]);

        // the edited entry's arrangement is the group's order VERBATIM
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b, c, a])];
        set_ids(&mut coll, a, &lf, &[c, b, a]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c, b, a]);
        assert_eq!(ids_of(&coll, b, &lf), vec![c, b, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![c, b, a]);
    }

    /// The own ✓ row keeps the position the user arranged: moving it
    /// DOWN (or anywhere) and saving keeps it there — it is never
    /// forced back to the top of the list.
    #[test]
    fn own_row_order_persists_across_save() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // the group exists; A moves its own row DOWN between B and C
        set_ids(&mut coll, a, &lf, &[b, a, c]);
        apply(&mut coll, a, &[], None);
        assert_eq!(
            ids_of(&coll, a, &lf),
            vec![b, a, c],
            "the own row stays in the middle, not forced to the top"
        );
        assert_eq!(ids_of(&coll, b, &lf), vec![b, a, c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, a, c]);

        // A moves its own row to the very END and saves
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b, a, c])];
        set_ids(&mut coll, a, &lf, &[b, c, a]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, c, a], "stays at the end");
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c, a]);

        // removing ONE of two links keeps the remaining order — the
        // list never comes back reordered
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b, c, a])];
        set_ids(&mut coll, a, &lf, &[c, a]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![c, a]);
        assert!(ids_of(&coll, b, &lf).is_empty());

        // the LAST remaining link removed leaves the ✓ self row
        // alone — it is no group: NO list data at all
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![c, a])];
        set_ids(&mut coll, a, &lf, &[a]);
        apply(&mut coll, a, &old, None);
        assert!(!has_key(&coll, a, &lf), "a lone self row is removed on save");
        assert!(!has_key(&coll, c, &lf));
        assert!(ids_of(&coll, a, &lf).is_empty(), "the list is empty after that");
    }

    /// A picked entry lands at the END of the shared roster — never
    /// before the rows the user already arranged.
    #[test]
    fn added_entry_lands_at_the_end() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        set_ids(&mut coll, a, &lf, &[a, b]);
        apply(&mut coll, a, &[], None);
        // the user adds C in A's editor: the buffer appends it
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b])];
        set_ids(&mut coll, a, &lf, &[a, b, c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b, c], "C appended at the end");
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a, b, c]);
    }

    /// NO automatic merging: linking A to B (B is grouped with D and
    /// E) does NOT pull D or E into A's list. B's list becomes the
    /// shared roster of the new group; the stale back-references on D
    /// and E are removed symmetrically (no ghost links).
    #[test]
    fn third_party_not_pulled_in() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let d = add(&mut coll, "D");
        let e_id = add(&mut coll, "E");
        let lf = link_field_name(&coll);

        // B, D, E are one group (an older file)
        for x in [b, d, e_id] {
            set_ids(&mut coll, x, &lf, &[b, d, e_id]);
        }
        // A adds ONLY B (its buffer holds no self row — the empty-list
        // picker flow)
        set_ids(&mut coll, a, &lf, &[b]);
        apply(&mut coll, a, &[], None);
        assert_eq!(
            ids_of(&coll, a, &lf),
            vec![b, a],
            "A lists only the manually added B and itself (appended at the end)"
        );
        assert_eq!(ids_of(&coll, b, &lf), vec![b, a], "B holds the shared roster");
        assert_eq!(
            ids_of(&coll, d, &lf),
            vec![d, e_id],
            "D is not pulled into the group and keeps E (its own partner)"
        );
        assert!(
            !ids_of(&coll, d, &lf).contains(&b),
            "D's stale link to B is gone (B left for A's group)"
        );
        assert_eq!(
            ids_of(&coll, e_id, &lf),
            vec![d, e_id],
            "E is not pulled in either; D—E survives"
        );
        assert!(!ids_of(&coll, e_id, &lf).contains(&b));
    }

    /// Removed members keep the links that are NOT part of the new
    /// group: two entries removed together stay linked, and a member
    /// that leaves keeps its outsider link.
    #[test]
    fn removed_members_keep_their_own_links() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        // one group of four
        for x in [a, b, c, d] {
            set_ids(&mut coll, x, &lf, &[a, b, c, d]);
        }
        // A keeps only D: B and C are out but keep each other
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c, d])];
        set_ids(&mut coll, a, &lf, &[d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![d, a]);
        assert_eq!(ids_of(&coll, d, &lf), vec![d, a]);
        assert_eq!(
            ids_of(&coll, b, &lf),
            vec![b, c],
            "B and C, removed together, stay linked"
        );
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c]);
    }

    /// The edited entry that removes EVERY link (or saves only its
    /// own ✓ row) leaves the group: it stores NO list data at all,
    /// and the remaining members keep their group among themselves.
    #[test]
    fn leaving_leaves_no_data_and_keeps_the_rest() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        for raw in [vec![], vec![a]] {
            // the buffer either holds nothing or only the ✓ self row
            let old: Vec<(EntryId, String, Vec<i64>)> =
                vec![(a, lf.clone(), vec![a, b, c])];
            set_ids(&mut coll, a, &lf, &raw);
            apply(&mut coll, a, &old, None);
            assert!(
                !has_key(&coll, a, &lf),
                "buffer {:?}: A stores no list at all",
                raw
            );
            assert_eq!(
                ids_of(&coll, b, &lf),
                vec![b, c],
                "the rest keep their group"
            );
            assert_eq!(ids_of(&coll, c, &lf), vec![b, c]);
        }
    }

    /// When every link of the group is gone, NO link-list data stays
    /// behind: the field key is gone from every entry (not an empty
    /// string), including the real editor save paths (an empty buffer
    /// value "" written by update_entry).
    #[test]
    fn all_links_removed_leaves_no_data() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        set_ids(&mut coll, a, &lf, &[a, b]);
        set_ids(&mut coll, b, &lf, &[a, b]);
        // A saves an empty buffer: update_entry writes "" first, then
        // the sync runs
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_field(&lf, "", false);
        }
        apply(&mut coll, a, &[(a, lf.clone(), vec![a, b])], None);
        assert!(!has_key(&coll, a, &lf), "A stores no list at all");
        assert!(!has_key(&coll, b, &lf), "B stores no list at all");
        assert!(ids_of(&coll, a, &lf).is_empty());
        assert!(ids_of(&coll, b, &lf).is_empty());
    }

    /// Link edits must NEVER write one entry's data into another
    /// entry: only the LINK field of a directly touched member is
    /// synchronized; every other field of every other entry stays
    /// exactly as it was, on add and on removal.
    #[test]
    fn link_sync_never_touches_other_fields() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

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

        // ADD: A links B and C — they gain the shared roster only
        set_ids(&mut coll, a, &lf, &[b, c]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c, a]);
        assert_eq!(field_of(&coll, b, "author"), "Автор Бов");
        assert_eq!(field_of(&coll, b, "cr_year"), "2001");
        assert_eq!(field_of(&coll, c, "author"), "Автор Вов");
        assert_eq!(field_of(&coll, c, "cr_year"), "2002");
        assert_eq!(field_of(&coll, b, "title"), "B");
        assert_eq!(field_of(&coll, c, "title"), "C");

        // REMOVE: A drops B — B keeps its own data, its list is gone
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![c, a]);
        assert!(ids_of(&coll, b, &lf).is_empty());
        assert_eq!(field_of(&coll, b, "author"), "Автор Бов");
        assert_eq!(field_of(&coll, b, "cr_year"), "2001");
        assert_eq!(field_of(&coll, b, "title"), "B");

        // no duplicates in any list
        for id in [a, b, c] {
            let ids = ids_of(&coll, id, &lf);
            let mut uniq = ids.clone();
            uniq.sort();
            uniq.dedup();
            assert_eq!(ids.len(), uniq.len());
        }
    }
}
