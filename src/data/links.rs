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
//!   VERBATIM — moving the own ✓ row down and saving keeps it down.
//! * DELETING the own ✓ row and saving KEEPS it deleted: the anchor
//!   leaves the group — the remaining members' shared roster simply
//!   lacks the anchor, and the anchor's own list keeps the remaining
//!   rows as its personal links. The anchor only ever JOINS
//!   (appended at the end, never at the front) while its list NEVER
//!   carried its own row — an empty list's first link, or a legacy
//!   self-less list whose group still references the anchor.
//! * A LEFT anchor's list is PERSONAL: no member references it
//!   anymore, so its edits are stored verbatim and NEVER
//!   restructure the group it left (removing or adding rows there
//!   must not rewrite the members' links — the synchronization
//!   runs only between the entries still linked among themselves).
//!   A deleted entry never comes back through a later add. The
//!   left anchor can rejoin any time: pick itself in the editor —
//!   the ✓ row returns to the buffer (kept open after a save, so a
//!   leave can be undone right after saving) and the next save
//!   broadcasts the roster to everyone again.
//! * When every link is removed, the link field is erased from the
//!   entry completely — no empty list data is left behind. A lone
//!   ✓ self row is not a group either — the entry is removed from
//!   the link list on save.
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
/// left the roster FULLY deletes its former links (этап 31) — it
/// sees no links at all, neither in the editor nor in the view,
/// while the staying members keep the shared roster among
/// themselves. An outsider whose link to a staying member dies (the
/// member's list is the roster now) loses the stale back-reference
/// symmetrically — no ghost links remain.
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
        // each id at its first position; id 0 is the new-entry
        // sentinel — never a member)
        let verbatim = |raw: &[i64]| -> Vec<i64> {
            let mut g: Vec<i64> = Vec::new();
            for x in raw {
                if *x > 0 && !g.contains(x) {
                    g.push(*x);
                }
            }
            g
        };
        let old_verbatim = verbatim(&old_raw);
        // The anchor's own ✓ row can be DELETED: when the old list
        // carried it and the new one does not, the user removed it —
        // the deletion sticks and the anchor stays OUT of the group
        // (its own list keeps the remaining rows it still links
        // to). The anchor only JOINS — appended at the END, like
        // every added entry, never at the front — while its list
        // NEVER carried its own row: an empty list's first link, or
        // a legacy self-less list whose group still knows the
        // anchor through a stored back-reference.
        let anchor_known = old_verbatim.is_empty() || {
            let mut known = false;
            for &m in &old_verbatim {
                if m != id && list_of(coll, m, field).contains(&id) {
                    known = true;
                    break;
                }
            }
            known
        };
        let cur_verbatim = verbatim(&cur_raw);
        // A LEFT anchor — its own ✓ row was deleted earlier (the old
        // list no longer carries it) and no member's list
        // references it anymore — keeps a PERSONAL bookmark list:
        // the buffer is stored VERBATIM and the members' group is
        // NOT restructured (removing or adding rows in a left
        // anchor's list must not rewrite the group it left — the
        // sync runs only between the entries that are still linked
        // among themselves). The left anchor can always come back:
        // pick itself in the editor — the row returns to the
        // buffer and the next save broadcasts the roster to
        // everyone again.
        if !cur_verbatim.is_empty()
            && !cur_verbatim.contains(&id)
            && !old_verbatim.contains(&id)
            && !anchor_known
        {
            store_list(coll, id, field, &cur_verbatim);
            continue;
        }
        let g_new = {
            let mut g = cur_verbatim;
            if !g.contains(&id) && !old_verbatim.contains(&id) && anchor_known {
                g.push(id);
            }
            g
        };
        // the OLD group always counts the anchor: its old list named
        // the group it belonged to (a legacy self-less list too)
        let g_old = {
            let mut g = old_verbatim.clone();
            if !g.contains(&id) {
                g.push(id);
            }
            g
        };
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
        // the edited entry stores the roster VERBATIM — including
        // when its own ✓ row was deleted (it then links to the group
        // without belonging to it). A lone self row is no group and
        // is cleaned at store time below.
        finals.push((id, g_new.clone()));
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
                // Этап 31: запись, удалённая из списка связей,
                // ПОЛНОСТЬЮ удаляет прежние связи с другими
                // записями — она больше не входит в список связей
                // и не видит никаких связей ни в режиме
                // редактирования, ни в просмотре (включая другие
                // удалённые записи). Оставшиеся в списке записи
                // сохраняют связи между собой — общий ростер выше.
                // Обратные ссылки на удалённую запись гасятся
                // симметрично — призраков не остаётся.
                for x in &lm {
                    if *x != m && *x != id {
                        ghosts.push((*x, m));
                    }
                }
                finals.push((m, vec![]));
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

    /// Этап 31: запись, удалённая из списка связей, ПОЛНОСТЬЮ
    /// удаляет прежние связи с другими записями — она не входит в
    /// список связей и не видит никаких связей (ни в редакторе, ни в
    /// просмотре). Удалённые ВМЕСТЕ тоже теряют связь друг с другом —
    /// прежних связей не остаётся вовсе.
    #[test]
    fn removed_members_fully_lose_their_links() {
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
        // A keeps only D (its own ✓ row deleted from the buffer —
        // the deletion sticks): B and C are out
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c, d])];
        set_ids(&mut coll, a, &lf, &[d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(
            ids_of(&coll, a, &lf),
            vec![d],
            "A links to D; its deleted own row does NOT come back"
        );
        assert!(
            ids_of(&coll, d, &lf).is_empty(),
            "D alone is no group — no list data"
        );
        assert!(
            !has_key(&coll, b, &lf),
            "B, removed from the list, FULLY loses its former links"
        );
        assert!(
            !has_key(&coll, c, &lf),
            "C — removed together with B — loses them too (no B–C pair)"
        );
    }

    /// Deleting the own ✓ row from the list and saving KEEPS it
    /// deleted: the anchor links to the remaining rows without
    /// belonging to the group, the other members' shared roster
    /// simply lacks the anchor — and a LATER save of the unchanged
    /// arrangement does not bring the row back either.
    #[test]
    fn self_row_deletion_sticks() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // a group of three
        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // the user deletes the ✓ row of A itself and saves
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[b, c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(
            ids_of(&coll, a, &lf),
            vec![b, c],
            "the deleted own row does NOT come back"
        );
        assert_eq!(
            ids_of(&coll, b, &lf),
            vec![b, c],
            "the group keeps the shared roster without A"
        );
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c]);

        // a later save of the same arrangement keeps it (A stays out)
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b, c])];
        set_ids(&mut coll, a, &lf, &[b, c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(
            ids_of(&coll, a, &lf),
            vec![b, c],
            "still out — the row never resurfaces"
        );
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c]);

        // A can REJOIN by picking itself again — the row returns at
        // the END, like every added entry
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b, c])];
        set_ids(&mut coll, a, &lf, &[b, c, a]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, c, a]);
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c, a]);
    }

    /// Deleting the own ✓ row from a PAIR: the anchor keeps pointing
    /// at the remaining entry (its list keeps the row), and the lone
    /// remaining entry has no group.
    #[test]
    fn self_row_deletion_from_a_pair() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        for x in [a, b] {
            set_ids(&mut coll, x, &lf, &[a, b]);
        }
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b])];
        set_ids(&mut coll, a, &lf, &[b]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b], "A still links to B");
        assert!(
            ids_of(&coll, b, &lf).is_empty(),
            "B alone is no group — no list data"
        );
    }

    /// R1: removing an entry from the list removes it from
    /// EVERYONE's list — the staying members get the roster without
    /// it and the removed entry loses the group completely.
    #[test]
    fn removed_entry_is_gone_from_everyone() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[a, c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c], "A's list lacks B");
        assert_eq!(ids_of(&coll, c, &lf), vec![a, c], "C's list lacks B too");
        assert!(
            ids_of(&coll, b, &lf).is_empty(),
            "the removed B has no list data at all"
        );
    }

    /// R3: an entry deleted from the list NEVER comes back through a
    /// later add — neither in the same session nor after saving and
    /// editing again.
    #[test]
    fn deleted_member_stays_out_on_later_adds() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // A removes B and saves
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[a, c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c]);

        // ... then adds D: B must not come back anywhere
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, c])];
        set_ids(&mut coll, a, &lf, &[a, c, d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(
            ids_of(&coll, a, &lf),
            vec![a, c, d],
            "B stays out of A's list"
        );
        assert!(!ids_of(&coll, a, &lf).contains(&b));
        assert_eq!(
            ids_of(&coll, c, &lf),
            vec![a, c, d],
            "C holds the new roster without B"
        );
        assert_eq!(ids_of(&coll, d, &lf), vec![a, c, d]);
        assert!(
            ids_of(&coll, b, &lf).is_empty(),
            "B never comes back on its own"
        );
    }

    /// R4/R5: a LEFT anchor (its own ✓ row deleted, no member
    /// references it) keeps a PERSONAL list — its edits never
    /// restructure the group it left; the shared link list lives on
    /// only among the still-linked entries. It can rejoin any time
    /// by picking itself: the next save syncs everyone again.
    #[test]
    fn left_anchor_list_is_personal() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // A deletes its own ✓ row and saves: A left, B–C stay a group
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[b, c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, c]);
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c]);

        // A (editor closed, later session) removes B from ITS list:
        // the B–C group must stay untouched
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b, c])];
        set_ids(&mut coll, a, &lf, &[c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c], "A's personal list");
        assert_eq!(
            ids_of(&coll, b, &lf),
            vec![b, c],
            "the group A left is NOT restructured by A's edit"
        );
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c]);

        // A adds D — still personal: D is not pulled into anything
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![c])];
        set_ids(&mut coll, a, &lf, &[c, d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c, d]);
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c], "group intact");
        assert!(
            ids_of(&coll, d, &lf).is_empty(),
            "D gains no back-reference from a personal list"
        );

        // A rejoins by picking itself: the roster syncs everyone again
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![c, d])];
        set_ids(&mut coll, a, &lf, &[c, d, a]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c, d, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![c, d, a]);
        assert_eq!(ids_of(&coll, d, &lf), vec![c, d, a]);
        assert!(
            ids_of(&coll, b, &lf).is_empty(),
            "C left the B–C group for A's roster, so B alone is no group"
        );
    }

    /// R2: a single link onto itself removes the entry from the
    /// link list on save (the lone ✓ row is no group) — the entry
    /// itself stores no list data at all.
    #[test]
    fn lone_self_row_is_removed_on_save() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        for x in [a, b] {
            set_ids(&mut coll, x, &lf, &[a, b]);
        }
        // B's editor keeps only its own ✓ row
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(b, lf.clone(), vec![a, b])];
        set_ids(&mut coll, b, &lf, &[b]);
        apply(&mut coll, b, &old, None);
        assert!(
            !has_key(&coll, b, &lf),
            "the lone self row leaves NO list data"
        );
        assert!(
            ids_of(&coll, a, &lf).is_empty(),
            "the group dissolved — A has no list either"
        );
    }

    /// Variation: delete, add AND delete more rows in ONE editor
    /// session — the saved roster is exactly the buffer, everyone
    /// syncs to it.
    #[test]
    fn delete_add_delete_in_one_session() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // the buffer: [a,b,c] - b + d - c = [a,d]
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[a, d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, d]);
        assert_eq!(ids_of(&coll, d, &lf), vec![a, d], "D joined the roster");
        assert!(
            !has_key(&coll, b, &lf),
            "B, removed from the list, fully loses its former links"
        );
        assert!(
            !has_key(&coll, c, &lf),
            "C — also removed — sees no links at all (no B–C pair)"
        );
    }

    /// Variation: every row deleted, then the emptied entry starts a
    /// fresh group with a later add.
    #[test]
    fn remove_everything_then_start_fresh() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // A deletes every row (its own ✓ included) and saves
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[]);
        apply(&mut coll, a, &old, None);
        assert!(!has_key(&coll, a, &lf), "A stores no list data");
        assert!(
            !has_key(&coll, b, &lf),
            "B, removed from the list, fully loses its former links"
        );
        assert!(!has_key(&coll, c, &lf), "C loses them too");

        // later A picks D from the empty list — a fresh group forms
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![])];
        set_ids(&mut coll, a, &lf, &[d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![d, a]);
        assert_eq!(ids_of(&coll, d, &lf), vec![d, a], "D learns the group");
        assert!(
            !has_key(&coll, b, &lf),
            "B is not pulled into the new group"
        );
        assert!(!has_key(&coll, c, &lf), "C is not pulled in either");
    }

    /// Этап 30, спека: запись, удалённая из списка связей, после
    /// сохранения НЕ ВИДИТ другие связи группы — она не входит в
    /// список связей (средний ряд в группе из четырёх).
    #[test]
    fn spec_removed_entry_sees_no_group_links() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c, d] {
            set_ids(&mut coll, x, &lf, &[a, b, c, d]);
        }
        // the edited entry removes C: [a,b,d]
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c, d])];
        set_ids(&mut coll, a, &lf, &[a, b, d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b, d]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, d]);
        assert_eq!(ids_of(&coll, d, &lf), vec![a, b, d]);
        assert!(
            ids_of(&coll, c, &lf).is_empty(),
            "the removed entry sees NO group links"
        );
        assert!(
            !has_key(&coll, c, &lf),
            "and stores no link-list data at all"
        );
    }

    /// Этап 31, спека: «запись, удалённая из списка связей, после
    /// сохранения не должна отображать другие связи в режиме
    /// редактирования и просмотра, так как не находится в списке
    /// связей, а удалённая запись полностью удаляет прежние связи с
    /// другими записями, но связанные записи в списке сохраняют
    /// связи между собой».
    #[test]
    fn spec_removed_entry_fully_loses_former_links() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c, d] {
            set_ids(&mut coll, x, &lf, &[a, b, c, d]);
        }
        // the edited entry removes B and C together: [a,d]
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c, d])];
        set_ids(&mut coll, a, &lf, &[a, d]);
        apply(&mut coll, a, &old, None);
        // the staying entries keep the links among themselves
        assert_eq!(
            ids_of(&coll, a, &lf),
            vec![a, d],
            "the staying members hold the shared roster"
        );
        assert_eq!(ids_of(&coll, d, &lf), vec![a, d]);
        // the removed entries see NOTHING — no data at all, so the
        // editor shows «Нет связи» and the details panel shows no
        // link section; even the two removed TOGETHER are not linked
        assert!(
            !has_key(&coll, b, &lf),
            "B fully deleted its former links (edit and view show none)"
        );
        assert!(
            !has_key(&coll, c, &lf),
            "C — removed together with B — is not linked to B either"
        );
    }

    /// Этап 30, спека: удалённая запись не добавляется в список
    /// связей при добавлении другой записи — даже когда добавляет
    /// ДРУГОЙ участник группы (не тот, кто удалял).
    #[test]
    fn spec_left_out_member_never_returns_on_other_saves() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // A removes B and saves
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[a, c]);
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, b, &lf).is_empty(), "B is out");

        // C (another member) adds D: B must not come back anywhere
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(c, lf.clone(), vec![a, c])];
        set_ids(&mut coll, c, &lf, &[a, c, d]);
        apply(&mut coll, c, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c, d]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a, c, d]);
        assert_eq!(ids_of(&coll, d, &lf), vec![a, c, d]);
        assert!(
            ids_of(&coll, b, &lf).is_empty(),
            "B never returns on ANOTHER member's add"
        );
    }

    /// Этап 30/31, спека: если в списке редактируемой записи удалены
    /// все связи кроме себя, то при сохранении ВЕСЬ список связей
    /// обнуляется — ни у редактируемой записи, ни у удалённых
    /// участников не остаётся данных списка.
    #[test]
    fn spec_all_except_self_zeros_the_list() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // A's editor: every row except its own ✓ removed
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[a]);
        apply(&mut coll, a, &old, None);
        assert!(
            !has_key(&coll, a, &lf),
            "the whole link list of the edited entry zeroes — no data"
        );
        assert!(
            !has_key(&coll, b, &lf),
            "B, removed from the list, fully loses its former links"
        );
        assert!(!has_key(&coll, c, &lf), "C loses them too");
    }

    /// Этап 30, спека: пара, в которой один удалил всё кроме себя —
    /// список обнуляется У ОБОИХ (больше никого нет, вся связь
    /// исчезает полностью).
    #[test]
    fn spec_pair_fully_dissolves() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        for x in [a, b] {
            set_ids(&mut coll, x, &lf, &[a, b]);
        }
        // A's editor keeps only its own ✓ row
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b])];
        set_ids(&mut coll, a, &lf, &[a]);
        apply(&mut coll, a, &old, None);
        assert!(!has_key(&coll, a, &lf), "A stores nothing");
        assert!(
            !has_key(&coll, b, &lf),
            "B has nobody else — the pair fully dissolves"
        );
    }

    /// Этап 30, спека: повторное сохранение НЕИЗМЕНЁННОГО списка
    /// ничего не меняет и не возвращает удалённую запись (стабильность
    /// после удаления).
    #[test]
    fn spec_unchanged_resave_is_stable() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c, d] {
            set_ids(&mut coll, x, &lf, &[a, b, c, d]);
        }
        // remove C
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c, d])];
        set_ids(&mut coll, a, &lf, &[a, b, d]);
        apply(&mut coll, a, &old, None);
        // A saves the UNCHANGED list again
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, d])];
        set_ids(&mut coll, a, &lf, &[a, b, d]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b, d]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, d]);
        assert_eq!(ids_of(&coll, d, &lf), vec![a, b, d]);
        assert!(
            !has_key(&coll, c, &lf),
            "the removed entry stays out on an unchanged re-save"
        );
    }

    /// Этап 31: если редактируемая запись удаляет ВСЕ свои связи
    /// (буфер пустой или только собственный ✓-ряд), то при
    /// сохранении растворяется ВСЯ группа: и сама запись, и удалённые
    /// из её списка участники полностью теряют данные списка.
    #[test]
    fn leaving_dissolves_the_whole_group() {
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
            assert!(
                !has_key(&coll, b, &lf),
                "buffer {:?}: B, removed from the list, fully loses its links",
                raw
            );
            assert!(
                !has_key(&coll, c, &lf),
                "buffer {:?}: C loses them too — the whole group dissolves",
                raw
            );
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

        // REMOVE: A drops B and its own ✓ row — A keeps pointing at
        // C, C alone is no group, B keeps its own data
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        set_ids(&mut coll, a, &lf, &[c]);
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c]);
        assert!(ids_of(&coll, c, &lf).is_empty());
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
