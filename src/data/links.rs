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

/// Apply the link delta for entry `id` — GROUP semantics.
///
/// The linked entries form one group: after the edit EVERY member of
/// the group shows the SAME set of links (all the other members),
/// no matter in which of the entries the links were added. Adding
/// a link from A to B and C gives A=[B,C], B=[A,C], C=[A,B].
///
/// * `old` — the pre-edit snapshots `(id, field, ids)`; only the rows
///   of `id` are used.
/// * `new_ids` — the post-edit values; `None` reads them from the
///   stored entry (the normal save path). Used with an explicit value
///   from `add_entry`, before the entry is stored.
///
/// Steps: the edited entry's list is authoritative; direct members
/// gain/lose their group links; a final normalization pass spreads
/// the group to INDIRECT members (an entry that joins a group through
/// one member is linked with all of them) and repairs any leftover
/// asymmetry.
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
    // per-field anchor arrangement (the editor's buffer value) — the
    // canonical order of the group in normalize below
    let mut anchors: Vec<(String, Vec<i64>)> = Vec::new();
    for field in &link_fields {
        // current value after the save — the anchor's buffer list
        // (normally contains the anchor itself: a group list includes
        // EVERY member, so every member's own ✓ row is in its list)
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
        anchors.push((field.clone(), cur.clone()));
        // the group before the edit: the old list's members plus the
        // anchor (legacy self-less lists get the anchor added — a
        // group always contains every member, incl. itself)
        let g_old: Vec<i64> = {
            let mut g = oldv.clone();
            if !g.contains(&id) {
                g.push(id);
            }
            g
        };
        // Did the EDITED entry remove ITSELF from the list (its ✓ row
        // — or the whole list)? Then it LEAVES the group: its own
        // field is cleared and it is removed from every member's
        // list. The remaining members keep their group among
        // themselves — the new group is the old members minus the
        // anchor, so nothing else is lost.
        let anchor_left = !cur.contains(&id);
        if anchor_left {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == id) {
                e.borrow_mut().set_link_ids(field, &[]);
            }
        }
        let g_new: Vec<i64> = if anchor_left {
            // the group lives on without the anchor — the anchor's
            // buffer rows do not matter any more (it is out)
            oldv.iter().filter(|m| **m != id).copied().collect()
        } else {
            cur.clone()
        };
        // Every touched member (unique): one shared group list for
        // everyone. A member that stays in the new group keeps its
        // not-group links and gains the new group's members; a member
        // that left is stripped of the old group's members. The
        // normalize pass below then writes the identical final list
        // onto every member.
        let mut members: Vec<i64> = Vec::new();
        for m in g_old.iter().chain(g_new.iter()) {
            if *m != id && !members.contains(m) {
                members.push(*m);
            }
        }
        for m in members {
            if let Some(entry) = coll.entries.iter().find(|e| e.borrow().id == m) {
                let mut list = entry.borrow().link_ids(field);
                // strip the old group's other members (links outside
                // the group are untouched)
                let strip: Vec<i64> = g_old.iter().filter(|x| **x != m).copied().collect();
                list.retain(|x| !strip.contains(x));
                // a staying member gains the new group's other members
                if g_new.contains(&m) {
                    for x in g_new.iter().filter(|x| **x != m) {
                        if !list.contains(x) {
                            list.push(*x);
                        }
                    }
                }
                entry.borrow_mut().set_link_ids(field, &list);
            }
        }
        // the anchor's own list is exactly what the editor saved (the
        // buffer value); normalize may extend it with members of a
        // group it merged into
    }
    // normalization: one link field = ONE shared group list. Every
    // member of a connected component stores the IDENTICAL list with
    // EVERY member in it (including its own ✓ row) — a series of
    // books shows the same numbered list on every book. The edited
    // entry's ORDER is canonical for its group (its arrangement plus
    // the members it did not list yet, appended); untouched groups
    // keep their stored order (first member in document order wins).
    // No member ever vanishes from the list on its own — only an
    // explicit removal (or leaving the group) takes it out.
    for field in &link_fields {
        let anchor_cur = anchors
            .iter()
            .find(|(n, _)| n == field)
            .map(|(_, v)| v.clone());
        normalize_group(coll, field, anchor_cur);
    }
}

/// Make the link lists of one field fully shared: every member of a
/// connected component stores the identical member list (including
/// itself), in the component's canonical order.
fn normalize_group(coll: &mut Collection, field: &str, anchor_cur: Option<Vec<i64>>) {
    // adjacency: id -> the ids it links to
    let mut adj: std::collections::HashMap<EntryId, Vec<EntryId>> =
        std::collections::HashMap::new();
    for e in &coll.entries {
        adj.entry(e.borrow().id).or_default();
    }
    for e in &coll.entries {
        let (eid, targets) = {
            let eb = e.borrow();
            (eb.id, eb.link_ids(field))
        };
        for t in targets {
            adj.entry(eid).or_default().push(t);
            adj.entry(t).or_default().push(eid);
        }
    }
    let mut visited: std::collections::HashSet<EntryId> = std::collections::HashSet::new();
    let ids: Vec<EntryId> = coll.entries.iter().map(|e| e.borrow().id).collect();
    for start in ids {
        if visited.contains(&start) {
            continue;
        }
        // BFS over the undirected graph
        let mut component: Vec<EntryId> = Vec::new();
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(start);
        visited.insert(start);
        while let Some(n) = queue.pop_front() {
            component.push(n);
            for t in &adj[&n] {
                if !visited.contains(t) {
                    visited.insert(*t);
                    queue.push_back(*t);
                }
            }
        }
        if component.len() < 2 {
            // a lone entry holds NO group: clear a stale self-only
            // row (a group list exists only with other members)
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == start) {
                let list = e.borrow().link_ids(field);
                if !list.is_empty() {
                    e.borrow_mut().set_link_ids(field, &[]);
                }
            }
            continue;
        }
        // the canonical order: the edited entry's arrangement (plus
        // the members it did not list, appended in document order) —
        // for a group untouched by the edit, the first member's
        // stored list (document order) wins
        let stored = coll
            .entries
            .iter()
            .find(|e| e.borrow().id == component[0])
            .map(|e| e.borrow().link_ids(field))
            .unwrap_or_default();
        let mut canonical: Vec<i64> = match &anchor_cur {
            Some(cur) if cur.iter().any(|m| component.contains(m)) => {
                let mut c = cur.clone();
                for m in &component {
                    if !c.contains(m) {
                        c.push(*m);
                    }
                }
                c
            }
            _ => {
                let mut c = stored;
                for m in &component {
                    if !c.contains(m) {
                        c.push(*m);
                    }
                }
                c
            }
        };
        canonical.retain(|m| component.contains(m));
        if canonical.len() < 2 {
            continue;
        }
        // EVERY member stores the identical list, itself included
        for m in &component {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == *m) {
                let old = e.borrow().link_ids(field);
                if old != canonical {
                    e.borrow_mut().set_link_ids(field, &canonical);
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

    /// One link group = ONE shared self-inclusive list: every member
    /// stores the IDENTICAL list with EVERY member in it (its own ✓
    /// row included) — the same numbered list on every book of a
    /// series.
    #[test]
    fn links_share_identical_list() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // A's editor buffer lists the whole group incl. itself
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, b, c]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b, c]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, c], "B stores the same list, itself included");
        assert_eq!(ids_of(&coll, c, &lf), vec![a, b, c], "C stores the same list, itself included");

        // the ORDER the user arranged is canonical for the whole group
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[c, a, b]);
        }
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c, a, b]);
        assert_eq!(ids_of(&coll, b, &lf), vec![c, a, b], "the order is shared");
        assert_eq!(ids_of(&coll, c, &lf), vec![c, a, b]);
    }

    /// Removing a member from the edited list removes it from the
    /// SHARED list: it disappears from every member's list and its
    /// own list becomes empty. The remaining members lose nothing.
    #[test]
    fn removed_member_disappears_everywhere() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for e_id in [a, b, c] {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == e_id) {
                e.borrow_mut().set_link_ids(&lf, &[a, b, c]);
            }
        }
        // A's editor drops B
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, c]);
        }
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, b, &lf).is_empty(), "B is out of the group");
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a, c], "C keeps the shared list with A");
    }

    /// Deleting the EDITED entry's own ✓ row makes IT leave the group:
    /// it disappears from every member's list; the remaining members
    /// keep their group (nothing else is lost).
    #[test]
    fn self_row_deletion_leaves_everywhere() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for e_id in [a, b, c] {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == e_id) {
                e.borrow_mut().set_link_ids(&lf, &[a, b, c]);
            }
        }
        // A deletes its own row (and even the whole rest of the list)
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[]);
        }
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, a, &lf).is_empty(), "the edited entry left");
        assert_eq!(
            ids_of(&coll, b, &lf),
            vec![b, c],
            "the rest keep their group, identical and self-inclusive"
        );
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c]);

        // deleting ONLY the ✓ row (keeping the other rows in the
        // buffer) has the same effect: the anchor is out, the rest
        // keep the group
        for e_id in [a, b, c] {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == e_id) {
                e.borrow_mut().set_link_ids(&lf, &[a, b, c]);
            }
        }
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[b, c]);
        }
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, a, &lf).is_empty(), "the edited entry left (kept rows do not matter)");
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c]);
    }

    /// Joining a group through one of its members merges the groups:
    /// EVERY member (old and new) ends with the identical shared
    /// list — no entry is lost.
    #[test]
    fn merge_loses_nothing() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let d = add(&mut coll, "D");
        let e_id = add(&mut coll, "E");
        let lf = link_field_name(&coll);

        // B already groups with D and E
        for x in [b, d, e_id] {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == x) {
                e.borrow_mut().set_link_ids(&lf, &[b, d, e_id]);
            }
        }
        // A links to B — the whole group merges, nothing vanishes
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, b]);
        }
        apply(&mut coll, a, &[], None);
        let expect = vec![a, b, d, e_id];
        for x in [a, b, d, e_id] {
            assert_eq!(
                ids_of(&coll, x, &lf),
                expect,
                "every member stores the identical merged list (x={})",
                x
            );
        }
    }

    /// A legacy self-less list (written by the stage-21 build) joins
    /// the group normally once the editor saves it with its ✓ row.
    #[test]
    fn legacy_selfless_list_joins() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        // the old build stored the list WITHOUT the anchor itself
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[b]);
        }
        // the editor (begin_edit re-adds the ✓ row) saves [a, b]
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![b])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, b]);
        }
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b]);
    }

    /// Deleting every OTHER row leaves the edited entry's own ✓ row
    /// only. A lone self-row is NOT a link — the list becomes EMPTY
    /// (the entry does not stay linked to / duplicated onto itself).
    #[test]
    fn self_only_list_clears() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for e_id in [a, b, c] {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == e_id) {
                e.borrow_mut().set_link_ids(&lf, &[a, b, c]);
            }
        }
        // A's editor deletes B and C: only A's own row stays
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a]);
        }
        apply(&mut coll, a, &old, None);
        assert!(
            ids_of(&coll, a, &lf).is_empty(),
            "a self-only list is no list at all: {:?}",
            ids_of(&coll, a, &lf)
        );
        assert!(ids_of(&coll, b, &lf).is_empty());
        assert!(ids_of(&coll, c, &lf).is_empty());
    }

    /// Link edits must NEVER write one entry's data into another
    /// entry: only the LINK field of a group member is synchronized;
    /// every other field of every other entry stays exactly as it
    /// was (both when links are added and when they are removed).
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

        // ADD: A links the group — B and C get ONLY the shared link
        // list, nothing else changes
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, b, c]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, c]);
        assert_eq!(field_of(&coll, b, "author"), "Автор Бов");
        assert_eq!(field_of(&coll, b, "cr_year"), "2001");
        assert_eq!(field_of(&coll, c, "author"), "Автор Вов");
        assert_eq!(field_of(&coll, c, "cr_year"), "2002");
        assert_eq!(field_of(&coll, b, "title"), "B");
        assert_eq!(field_of(&coll, c, "title"), "C");

        // REMOVE: A drops B from the group — B loses the link (its
        // whole list becomes empty, it is out) but keeps all its data
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b, c])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, c]);
        }
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, b, &lf).is_empty());
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c]);
        assert_eq!(field_of(&coll, b, "author"), "Автор Бов");
        assert_eq!(field_of(&coll, b, "cr_year"), "2001");
        assert_eq!(field_of(&coll, b, "title"), "B");

        // no duplicates can appear in any member's list either
        for id in [a, b, c] {
            let ids = ids_of(&coll, id, &lf);
            let mut uniq = ids.clone();
            uniq.sort();
            uniq.dedup();
            assert_eq!(ids.len(), uniq.len(), "duplicates in {:?} of {}", ids, id);
        }
    }
}
