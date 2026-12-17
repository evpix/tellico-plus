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
    for field in &link_fields {
        // current value after the save — the anchor's own list, stored
        // VERBATIM as the user arranged it (the entry itself is in it
        // only when the user added it by hand — no automatic self-row)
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
        if cur.is_empty() {
            // The anchor EXITS its group: every member loses only the
            // anchor, the remaining members keep their links among
            // themselves (their group lives on without the anchor).
            for m in oldv.iter().filter(|m| **m != id) {
                if let Some(entry) = coll.entries.iter().find(|e| e.borrow().id == *m) {
                    let mut list = entry.borrow().link_ids(field);
                    list.retain(|x| *x != id);
                    entry.borrow_mut().set_link_ids(field, &list);
                }
            }
            continue; // the anchor's own stored list is already empty
        }
        // The group before/after the edit. The anchor is a member of
        // both — its own list defines the group.
        let g_old: Vec<i64> = {
            let mut g = oldv.clone();
            if !g.contains(&id) {
                g.push(id);
            }
            g
        };
        let g_new: Vec<i64> = {
            let mut g = cur.clone();
            if !g.contains(&id) {
                g.push(id);
            }
            g
        };
        // Every touched member (unique): a member that LEAVES loses
        // the whole old group (a link group is all-or-nothing —
        // removing an entry from the list severs its every link to
        // the group); a member that STAYS or JOINS keeps its
        // not-group links and gains the new group's members it does
        // not list yet, in the anchor's arrangement.
        let mut members: Vec<i64> = Vec::new();
        for m in g_old.iter().chain(g_new.iter()) {
            if *m != id && !members.contains(m) {
                members.push(*m);
            }
        }
        for m in members {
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
        // The anchor's own list stays EXACTLY as the user arranged it
        // in the editor (cur, including a manually added self-row).
    }
    // Group completeness: within a connected component every member
    // lists every other member — a link added through ANY member
    // completes the group (like the C++ LinkSync group). Each member
    // keeps its own list order; members it did not know yet are
    // appended. A manually added self-row is never touched.
    for field in &link_fields {
        normalize_group(coll, field);
    }
}

/// Make the link lists of one field complete: every member of a
/// connected component lists every other member (minus itself), in
/// its OWN stored order with the members it lacked appended.
fn normalize_group(coll: &mut Collection, field: &str) {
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
    // connected components over the undirected graph, visited in
    // DOCUMENT order so the appended members follow a deterministic
    // order between frames and saves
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
            // a lone entry: its list can only be empty or hold a
            // manually added self-row — leave it exactly as is
            continue;
        }
        // completeness in the member's own order, missing members
        // appended (a legal self-row stays)
        for m in &component {
            if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == *m) {
                let mut list = e.borrow().link_ids(field);
                let mut changed = false;
                for x in &component {
                    if x != m && !list.contains(x) {
                        list.push(*x);
                        changed = true;
                    }
                }
                if changed {
                    e.borrow_mut().set_link_ids(field, &list);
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

    /// The linked entries form ONE group: every member lists every
    /// OTHER member (its own list holds no automatic self-row).
    #[test]
    fn links_stay_symmetric() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        // 1) A links to B and C: A lists B and C; B lists A and C;
        // C lists A and B — no automatic self-row anywhere
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[b, c]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, c], "A lists the others, not itself");
        // the anchor sits at the END of the members' lists (its own
        // list names the others in its arrangement)
        assert_eq!(ids_of(&coll, b, &lf), vec![c, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, a]);

        // 2) B rearranges its own list verbatim — B keeps its
        // arrangement, the others follow the anchor's order
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == b) {
            e.borrow_mut().set_link_ids(&lf, &[c, a]);
        }
        apply(&mut coll, b, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![c, a], "B's arrangement is verbatim");
        assert_eq!(ids_of(&coll, a, &lf), vec![c, b]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a, b]);

        // 3) A removes B: B LEAVES the group entirely (a link group
        // is all-or-nothing) — B loses both A and C
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![c, b])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[c]);
        }
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, b, &lf).is_empty(), "B left the group entirely");
        assert_eq!(ids_of(&coll, a, &lf), vec![c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a]);

        // 4) A empties its list: A exits, the remaining members keep
        // their group among themselves
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![c])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[]);
        }
        apply(&mut coll, a, &old, None);
        assert!(ids_of(&coll, a, &lf).is_empty(), "A left the group");
        assert!(ids_of(&coll, c, &lf).is_empty(), "C is alone now");

        // 5) a NEW entry D links to B — D gains B
        let d = add(&mut coll, "D");
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == d) {
            e.borrow_mut().set_link_ids(&lf, &[b]);
        }
        apply(&mut coll, d, &[], None);
        assert_eq!(ids_of(&coll, d, &lf), vec![b]);
        assert_eq!(ids_of(&coll, b, &lf), vec![d]);

        // 6) joining THROUGH a member: E links to B (which is grouped
        // with D) — the whole group {B, D, E} merges: everyone lists
        // the other two
        let e_id = add(&mut coll, "E");
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == e_id) {
            e.borrow_mut().set_link_ids(&lf, &[b]);
        }
        apply(&mut coll, e_id, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![d, e_id]);
        assert_eq!(ids_of(&coll, d, &lf), vec![b, e_id]);
        assert_eq!(ids_of(&coll, e_id, &lf), vec![b, d]);
    }

    /// The entry itself is in its own link list only when the user
    /// adds it BY HAND (via the picker): the manual self-row is kept
    /// verbatim, others are unaffected by it, and removing it is
    /// purely cosmetic.
    #[test]
    fn link_manual_self_row() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        // A links to B AND adds ITSELF by hand
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[a, b]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b], "the manual self-row is kept verbatim");
        assert_eq!(ids_of(&coll, b, &lf), vec![a], "B lists A only");

        // deleting the manual self-row is cosmetic: A stays linked
        let old: Vec<(EntryId, String, Vec<i64>)> = vec![(a, lf.clone(), vec![a, b])];
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[b]);
        }
        apply(&mut coll, a, &old, None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a]);

        // re-adding it by hand works too
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[b, a]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, a]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a]);
    }

    /// The arrangement the user built in the editor survives a
    /// re-save that does not touch the field.
    #[test]
    fn link_order_is_stable() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_link_ids(&lf, &[c, b]);
        }
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c, b]);

        // B saves without touching its links: nothing changes
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == b) {
            e.borrow_mut().set_link_ids(&lf, &[c, a]);
        }
        apply(&mut coll, b, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![c, b], "A's order is untouched");
        assert_eq!(ids_of(&coll, b, &lf), vec![c, a]);
        assert_eq!(ids_of(&coll, c, &lf).len(), 2);
        assert!(ids_of(&coll, c, &lf).contains(&a) && ids_of(&coll, c, &lf).contains(&b));
    }
}
