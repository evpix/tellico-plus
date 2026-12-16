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
    // per-field anchor arrangement (the editor's buffer value) — used
    // as the canonical order in normalize below
    let mut anchors: Vec<(String, Vec<i64>)> = Vec::new();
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
        // the arrangement written by the editor for this field
        anchors.push((field.clone(), cur.clone()));
        // the group before the edit (the edited entry is a member of
        // it — with the self-inclusive storage its own id is in the
        // list)
        let g_old: Vec<i64> = {
            let mut g = oldv.clone();
            if !g.contains(&id) {
                g.push(id);
            }
            g
        };
        // the group after the edit: the edited entry is a member ONLY
        // if its own list still contains it. Deleting the ✓ self row
        // in the editor leaves `cur` without the anchor id — the
        // anchor LEAVES the group: its own field is cleared and it is
        // removed from every other member's list.
        let leaves_group = !cur.contains(&id);
        if leaves_group {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == id) {
                e.borrow_mut().set_link_ids(field, &[]);
            }
        }
        let g_new: Vec<i64> = cur.clone();
        // every touched member keeps links that are NOT part of the
        // old group and gains every member of the new group
        for m in g_old.iter().chain(g_new.iter()).filter(|m| **m != id) {
            let m = *m;
            if let Some(entry) = coll.entries.iter().find(|e| e.borrow().id == m) {
                let mut list = entry.borrow().link_ids(field);
                // strip the old group's other members
                let strip: Vec<i64> = g_old.iter().filter(|x| **x != m).copied().collect();
                list.retain(|x| !strip.contains(x));
                // add the new group's other members (keep order)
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
    }
    // normalization: one link field = one shared group. All members of
    // a connected component list every other member, so a link added
    // through ANY member shows the same list on every entry. The
    // edited entry's ORDER is canonical for its group — the order the
    // user arranged the links in is preserved on every member. The
    // anchor's arrangement is the value written by the editor (cur):
    // when the anchor LEFT its group (deleted itself) its former
    // arrangement still defines the order of the members it left.
    for field in &link_fields {
        let anchor = anchors
            .iter()
            .find(|(f, _)| f == field)
            .map(|(_, v)| (id, v.clone()))
            .or_else(|| {
                coll.entries
                    .iter()
                    .find(|e| e.borrow().id == id)
                    .map(|e| (id, e.borrow().link_ids(field)))
            });
        normalize_group(coll, field, anchor);
    }
}

/// Make the link lists of one field symmetric and complete: every
/// connected component behaves as one group whose members all list
/// each other.
fn normalize_group(coll: &mut Collection, field: &str, anchor: Option<(EntryId, Vec<EntryId>)>) {
    // adjacency: id -> the ids it links to
    let mut adj: std::collections::HashMap<EntryId, Vec<EntryId>> =
        std::collections::HashMap::new();
    for e in &coll.entries {
        let id = e.borrow().id;
        adj.entry(id).or_default();
    }
    for e in &coll.entries {
        let (id, targets) = {
            let eb = e.borrow();
            (eb.id, eb.link_ids(field))
        };
        for t in targets {
            adj.entry(id).or_default().push(t);
            adj.entry(t).or_default().push(id);
        }
    }
    // connected components over the undirected graph. The entries are
    // visited in DOCUMENT order (not the HashMap's random order), so
    // the group's canonical order is deterministic between frames and
    // saves — the user's arrangement never appears "sorted by id"
    let mut visited: std::collections::HashSet<EntryId> = std::collections::HashSet::new();
    let ids: Vec<EntryId> = coll.entries.iter().map(|e| e.borrow().id).collect();
    for start in ids {
        if visited.contains(&start) {
            continue;
        }
        // BFS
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
            // a lone entry: no links at all — clear a stale self-link
            // that may remain from a dissolved group
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == start) {
                if !e.borrow().link_ids(field).is_empty() {
                    e.borrow_mut().set_link_ids(field, &[]);
                }
            }
            continue;
        }
        // (no sort here: BFS from the document-order start already
        // yields a stable deterministic order)
        // the canonical member order of this group: the edited
        // entry's own order when it belongs to this component (the
        // user's arrangement), else the members' existing order
        let canonical: Vec<EntryId> = match &anchor {
            Some((a_id, a_list)) if component.contains(a_id) => {
                // the anchor's arrangement VERBATIM: the editor's list
                // IS the shared order, every entry keeps the exact
                // position it has there (the anchor is NOT force-moved
                // to the front — saving must not reshuffle the order).
                // Only when the anchor's list lacks the anchor itself
                // (a fresh link written directly, outside the editor)
                // does the anchor take the first slot.
                let mut order: Vec<EntryId> = Vec::new();
                if !a_list.is_empty() && !a_list.contains(a_id) {
                    order.push(*a_id);
                }
                for x in a_list {
                    if component.contains(x) && !order.contains(x) {
                        order.push(*x);
                    }
                }
                // members not mentioned by the anchor keep their
                // existing (document) order at the end
                for x in &component {
                    if !order.contains(x) {
                        order.push(*x);
                    }
                }
                order
            }
            // the anchor LEFT this component (deleted itself from its
            // own list): its former arrangement still defines the
            // order of the members it left
            Some((a_id, a_list))
                if !a_list.is_empty()
                    && a_list.iter().any(|x| component.contains(x)) =>
            {
                let mut order: Vec<EntryId> = a_list
                    .iter()
                    .filter(|x| component.contains(*x))
                    .copied()
                    .collect();
                for x in &component {
                    if !order.contains(x) {
                        order.push(*x);
                    }
                }
                order
            }
            _ => component.clone(),
        };
        // every member stores the SAME full canonical list INCLUDING
        // itself — the record stays in its own link list and every
        // member's list is identical (strict synchronization)
        for m in &canonical {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == *m) {
                let old_list = e.borrow().link_ids(field);
                if *canonical != old_list {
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

    /// The linked entries form ONE group: every member shows the SAME
    /// links (all the other members), no matter which entry the links
    /// were added in.
    #[test]
    fn links_stay_symmetric() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // 1) edit A: link to B and C — every member of the group
        // stores THE SAME full list, itself included (the record
        // stays in its own link list). The editor writes SELF-INCLUSIVE
        // buffers since the ✓-row model.
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, b, c]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b, c], "A keeps itself");
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, c], "B has the same list");
        assert_eq!(ids_of(&coll, c, &lf), vec![a, b, c], "C has the same list");

        // 2) B re-arranges its own list verbatim (the self row keeps
        // its position, only the others move) — the shared order
        // becomes EXACTLY B's arrangement on every member
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == b) {
            e.borrow_mut().set_link_ids(&lf, &[a, c, b]);
        }
        apply(&mut coll, b, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c, b]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, c, b]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a, c, b]);

        // 3) edit A: remove ALL its links — the group dissolves: every
        // member loses the others (B and C keep each other only if
        // they link each other themselves — here the group is gone)
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, c, b])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[]);
        }
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, a, &lf).is_empty());
        assert!(ids_of(&coll, b, &lf).is_empty(), "B loses the group");
        assert!(ids_of(&coll, c, &lf).is_empty(), "C loses the group");

        // 4) a NEW entry D created with links to B — B gains D, and
        // both store the same self-inclusive list (the editor's add
        // flow inserts the entry itself on the first link)
        let d = add(&mut coll, "D");
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == d) {
            e.borrow_mut().set_link_ids(&lf, &[d, b]);
        }
        apply(&mut coll, d, &[], None);
        assert_eq!(ids_of(&coll, d, &lf), vec![d, b]);
        assert_eq!(ids_of(&coll, b, &lf), vec![d, b]);

        // 5) joining THROUGH a member: E links to B (which is grouped
        // with D) — the whole group {B, D, E} shares one list with
        // the joiner E first (E's editor buffer is self-inclusive)
        let e_id = add(&mut coll, "E");
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == e_id) {
            e.borrow_mut().set_link_ids(&lf, &[e_id, b]);
        }
        apply(&mut coll, e_id, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![e_id, b, d], "B shares the group list");
        assert_eq!(ids_of(&coll, d, &lf), vec![e_id, b, d], "D shares the group list");
        assert_eq!(ids_of(&coll, e_id, &lf), vec![e_id, b, d], "E shares the group list");

        // 6) the ORDER the user arranged is preserved on EVERY member:
        // B re-arranges its list (the self row keeps its slot) — the
        // whole group follows B's arrangement verbatim
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == b) {
            e.borrow_mut().set_link_ids(&lf, &[d, b, e_id]);
        }
        apply(&mut coll, b, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![d, b, e_id]);
        assert_eq!(ids_of(&coll, d, &lf), vec![d, b, e_id], "D follows B's order");
        assert_eq!(ids_of(&coll, e_id, &lf), vec![d, b, e_id], "E follows B's order");
    }

    /// The user's link ORDER is identical on every member of the
    /// group (the arrangement set in the edited entry wins).
    #[test]
    fn link_order_is_shared() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // A adds C FIRST, then B — every member stores the same
        // self-inclusive list in A's order [A, C, B] (the editor's
        // buffer carries the ✓ self row at the anchor position)
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, c, b]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c, b]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, c, b], "B has A's order");
        assert_eq!(ids_of(&coll, c, &lf), vec![a, c, b], "C has A's order");

        // a save from ANOTHER member that does not touch the link
        // field must NOT reshuffle the shared order (the order stays
        // exactly as arranged, never re-sorted by id)
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == b) {
            e.borrow_mut().set_link_ids(&lf, &[a, c, b]);
        }
        apply(&mut coll, b, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c, b], "order is stable on B's save");
        assert_eq!(ids_of(&coll, b, &lf), vec![a, c, b]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a, c, b]);
    }

    /// Deleting the ✓ self row in the editor makes the entry LEAVE the
    /// link group: its own list becomes empty and it is removed from
    /// every other member's list; the remaining members keep their
    /// group (in the anchor's arrangement of it).
    #[test]
    fn link_self_deletion_leaves_group() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // the shared group [A, B, C]
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, b, c]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b, c]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, c]);

        // A deletes the ✓ self row in its editor: the buffer keeps
        // the OTHER members only. Saving makes A LEAVE the group —
        // A's own list becomes empty, the remaining members keep
        // their group in A's arrangement of it
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[c, b]);
        }
        apply(&mut coll, a, &[(a, lf.clone(), vec![a, b, c])], None);
        assert!(ids_of(&coll, a, &lf).is_empty(), "A left the group");
        assert_eq!(ids_of(&coll, b, &lf), vec![c, b], "B keeps the group in A's order");
        assert_eq!(ids_of(&coll, c, &lf), vec![c, b], "C keeps the group in A's order");

        // a re-save from a remaining member that does not touch the
        // field is stable
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == b) {
            e.borrow_mut().set_link_ids(&lf, &[c, b]);
        }
        apply(&mut coll, b, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![c, b]);
        assert_eq!(ids_of(&coll, c, &lf), vec![c, b]);
        assert!(ids_of(&coll, a, &lf).is_empty());

        // A can start a fresh group afterwards
        let d = add(&mut coll, "D");
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, d]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, d]);
        assert_eq!(ids_of(&coll, d, &lf), vec![a, d]);
    }
}
