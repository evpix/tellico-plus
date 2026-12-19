// SPDX-License-Identifier: GPL-2.0-or-later
//! Невидимые группы связей (этап 32). Список связей живёт не в
//! записях, а в ОТДЕЛЬНОЙ группе — [`LinkGroup`] — существующей
//! независимо от записей, пока в ней хотя бы два участника. Запись
//! — участник группы хранит в поле связей ТОЛЬКО ссылку на группу
//! («gN»); все добавления и удаления происходят исключительно в
//! группе, и каждый участник отображает список своей группы. Запись,
//! удалённая из группы, теряет ссылку и не отображает списка
//! связей; добавить запись в имеющуюся группу можно, только
//! отредактировав запись, уже входящую в неё. Группа обнуляется,
//! когда в ней остаётся меньше двух записей.

use super::collection::Collection;
use super::entry::EntryId;

/// Одна невидимая группа связей: единственный источник правды о
/// списке связей. Поле `members` — порядок рядов, который выстроил
/// пользователь (его собственный ✓-ряд — там, куда он его поставил).
#[derive(Debug, Clone, PartialEq)]
pub struct LinkGroup {
    pub id: i64,
    pub field: String,
    pub members: Vec<EntryId>,
}

/// The link fields of the collection.
pub fn link_fields(coll: &Collection) -> Vec<String> {
    coll.fields
        .iter()
        .filter(|f| f.borrow().field_type == super::field::FieldType::Link)
        .map(|f| f.borrow().name.clone())
        .collect()
}

/// Parse a group reference «gN» → N.
fn group_ref(v: &str) -> Option<i64> {
    v.strip_prefix('g')?.parse::<i64>().ok()
}

/// The raw stored value of entry `id`'s link field.
fn raw_of(coll: &Collection, id: EntryId, field: &str) -> String {
    coll.entries
        .iter()
        .find(|e| e.borrow().id == id)
        .map(|e| e.borrow().field(field))
        .unwrap_or_default()
}

/// Deduplicate, drop non-positive ids, keep the user's order — the
/// id 0 is the editor's NEW-entry sentinel, never a member.
fn verbatim(raw: &[i64]) -> Vec<i64> {
    let mut g: Vec<i64> = Vec::new();
    for x in raw {
        if *x > 0 && !g.contains(x) {
            g.push(*x);
        }
    }
    g
}

/// Parse a raw «1; 2; 3» legacy value into ids.
fn parse_ids(raw: &str) -> Vec<i64> {
    verbatim(
        &raw
            .split(';')
            .filter_map(|p| p.trim().parse::<i64>().ok())
            .collect::<Vec<_>>(),
    )
}

/// Этап 32 API: the DISPLAYED link list of an entry — the member
/// list of its invisible group. A bare-id legacy value (a file from
/// before этап 32, not yet normalized) resolves to itself.
pub fn member_ids(coll: &Collection, id: EntryId, field: &str) -> Vec<EntryId> {
    let raw = raw_of(coll, id, field);
    if raw.is_empty() {
        return Vec::new();
    }
    if let Some(gid) = group_ref(&raw) {
        return coll
            .link_groups
            .iter()
            .find(|g| g.id == gid && g.field == field)
            .map(|g| g.members.clone())
            .unwrap_or_default();
    }
    parse_ids(&raw)
}

/// The EXPORT value of a link field: the group's member ids joined
/// «; » — never the internal «gN» reference (CSV/HTML/text keep
/// the pre-этап-32 format).
pub fn export_value(coll: &Collection, id: EntryId, field: &str) -> String {
    member_ids(coll, id, field)
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}

/// The group an entry belongs to BY MEMBERSHIP (the registry is the
/// truth: the entry's field may hold the editor buffer mid-save).
fn group_holding<'a>(coll: &'a Collection, id: EntryId, field: &str) -> Option<&'a LinkGroup> {
    coll.link_groups
        .iter()
        .find(|g| g.field == field && g.members.contains(&id))
}

/// Set (or clear) an entry's group reference. An EMPTY group means
/// no membership at all — the field key is removed completely, and
/// an unchanged value is never rewritten (no mdate churn).
fn set_ref(coll: &mut Collection, id: EntryId, field: &str, gid: Option<i64>) {
    if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == id) {
        let want = gid.map(|g| format!("g{}", g)).unwrap_or_default();
        if want.is_empty() {
            // no membership at all: the field key is removed — even
            // an empty-string value left by the editor write
            e.borrow_mut().set_link_ids(field, &[]);
            return;
        }
        if e.borrow().field(field) == want {
            return;
        }
        e.borrow_mut().set_field(field, &want, true);
    }
}

fn new_group(coll: &mut Collection, field: &str, members: Vec<EntryId>) -> i64 {
    let id = coll.next_link_group_id;
    coll.next_link_group_id += 1;
    coll.link_groups.push(LinkGroup {
        id,
        field: field.to_string(),
        members,
    });
    id
}

/// Dissolve a group completely: every member loses the reference
/// and stops displaying the list («группа обнуляется»).
fn dissolve_group(coll: &mut Collection, gid: i64, field: &str) {
    if let Some(pos) = coll.link_groups.iter().position(|g| g.id == gid) {
        let members = coll.link_groups.remove(pos).members;
        for m in members {
            if group_ref(&raw_of(coll, m, field)) == Some(gid) {
                set_ref(coll, m, field, None);
            }
        }
    }
}

/// Convert legacy bare-id link lists (files saved before этап 32 —
/// записи ссылались друг на друга) into invisible groups. The
/// entries then hold only «gN» references. Idempotent: a file saved
/// with groups holds references already. `skip` — the entry being
/// edited mid-save (its raw field holds the editor buffer — it is
/// neither read as a legacy list nor rewritten).
pub fn normalize(coll: &mut Collection) {
    normalize_skipping(coll, None);
}

fn normalize_skipping(coll: &mut Collection, skip: Option<EntryId>) {
    for field in link_fields(coll) {
        // holders with legacy lists (skipping the edited entry)
        let mut holders: Vec<(EntryId, Vec<i64>)> = Vec::new();
        for e in &coll.entries {
            let id = e.borrow().id;
            if Some(id) == skip {
                continue;
            }
            let raw = e.borrow().field(&field);
            if raw.is_empty() || group_ref(&raw).is_some() {
                continue;
            }
            let ids = parse_ids(&raw);
            if !ids.is_empty() {
                holders.push((id, ids));
            }
        }
        if holders.is_empty() {
            continue;
        }
        // union-find: x lists y → one group (the pre-этап-32 model
        // stored one identical roster on every member)
        let mut comps: Vec<Vec<(EntryId, Vec<i64>)>> = Vec::new();
        let mut used = vec![false; holders.len()];
        for i in 0..holders.len() {
            if used[i] {
                continue;
            }
            let mut comp: Vec<(EntryId, Vec<i64>)> = vec![holders[i].clone()];
            used[i] = true;
            let mut grew = true;
            while grew {
                grew = false;
                let known: Vec<i64> = comp
                    .iter()
                    .flat_map(|(_, ids)| ids.iter().copied())
                    .chain(comp.iter().map(|(h, _)| *h))
                    .collect();
                for j in 0..holders.len() {
                    if used[j] {
                        continue;
                    }
                    let (h, ids) = &holders[j];
                    if known.contains(h) || ids.iter().any(|x| known.contains(x)) {
                        comp.push(holders[j].clone());
                        used[j] = true;
                        grew = true;
                    }
                }
            }
            comps.push(comp);
        }
        // build one group per component
        for comp in comps {
            // a group forms only from MUTUAL references: at least two
            // holders. A one-way legacy link (one entry lists another,
            // the other lists nobody) stays raw — it displays through
            // the legacy path and becomes a group when its entry is
            // edited (no user data is ever dropped on load)
            if comp.len() < 2 {
                continue;
            }
            // the members: every id the component's lists mention,
            // in first-seen order (a skipped edited entry may be a
            // member too — it just gets no reference written)
            let mut members: Vec<i64> = Vec::new();
            for (_, ids) in &comp {
                for x in ids {
                    if !members.contains(x) {
                        members.push(*x);
                    }
                }
            }
            if members.len() >= 2 {
                let gid = new_group(coll, &field, members.clone());
                for m in &members {
                    if Some(*m) == skip {
                        continue;
                    }
                    set_ref(coll, *m, &field, Some(gid));
                }
            }
        }
    }
}

/// Apply the link edit of entry `id` — the INVISIBLE-GROUP model
/// (этап 32). `old` (the pre-edit snapshot) is unused: the group
/// registry IS the previous state; the parameter stays for the
/// callers' API.
///
/// The editor buffer (`new_ids`, or the entry's field written by
/// update_entry) IS the new member list: the user's row order
/// VERBATIM — its own ✓ row wherever the user moved it, a picked
/// entry at the END. A buffer without the own row means the user
/// deleted it: the entry LEAVES the group (and displays no list).
/// A non-member's first link appends the entry itself at the end.
/// Entries picked into the list leave their previous groups (no
/// automatic merging — only the manually picked entries come over);
/// the old group keeps the rest or dissolves. Fewer than two
/// members left — the whole group zeroes (no member keeps a list).
pub fn apply(
    coll: &mut Collection,
    id: EntryId,
    _old: &[(EntryId, String, Vec<i64>)],
    new_ids: Option<&[(String, Vec<i64>)]>,
) {
    let link_fields = link_fields(coll);
    if link_fields.is_empty() {
        return;
    }
    for field in &link_fields {
        // the editor buffer: update_entry wrote the raw ids into the
        // entry's field, or add_entry passes them explicitly; a
        // stored «gN» reference (an untouched save) resolves through
        // the group — an unchanged re-save is a no-op
        let buffer: Vec<i64> = match new_ids {
            None => {
                let raw = raw_of(coll, id, field);
                match group_ref(&raw) {
                    Some(gid) => coll
                        .link_groups
                        .iter()
                        .find(|g| g.id == gid && g.field == *field)
                        .map(|g| g.members.clone())
                        .unwrap_or_default(),
                    None => parse_ids(&raw),
                }
            }
            Some(pairs) => verbatim(
                &pairs
                    .iter()
                    .find(|(n, _)| n == field)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default(),
            ),
        };
        // normalize OTHER entries' legacy lists (the edited entry's
        // raw field IS the buffer right now — never touched here)
        normalize_skipping(coll, Some(id));
        // the group the edited entry belongs to — by membership
        let g_old_id = group_holding(coll, id, field).map(|g| g.id);
        let old_members: Vec<i64> = group_holding(coll, id, field)
            .map(|g| g.members.clone())
            .unwrap_or_default();

        // the new member list: the buffer verbatim; a NON-member's
        // first link appends the entry itself at the END
        let mut members_new = buffer;
        if !members_new.contains(&id) && !old_members.contains(&id) {
            members_new.push(id);
        }

        // picked entries leaving their previous groups: no automatic
        // merging — the old group keeps the rest or dissolves
        for m in members_new.iter() {
            if *m == id || old_members.contains(m) {
                continue;
            }
            if let Some(h) = coll
                .link_groups
                .iter()
                .find(|g| g.field == *field && g.members.contains(m))
            {
                let hid = h.id;
                let mut hm = h.members.clone();
                hm.retain(|x| *x != *m);
                if hm.len() < 2 {
                    dissolve_group(coll, hid, field);
                } else if let Some(g) = coll.link_groups.iter_mut().find(|g| g.id == hid) {
                    g.members = hm;
                }
            }
        }

        if members_new.len() < 2 {
            // «если остаётся одна запись в списке связей группы, то
            // группа связей обнуляется» — no member keeps a list
            if let Some(gid) = g_old_id {
                dissolve_group(coll, gid, field);
            }
            set_ref(coll, id, field, None);
            continue;
        }

        // the group survives (the same id) or is created; every
        // member references it, the leavers lose the reference
        let gid = match g_old_id {
            Some(gid) => {
                if let Some(g) = coll.link_groups.iter_mut().find(|g| g.id == gid) {
                    g.members = members_new.clone();
                }
                gid
            }
            None => new_group(coll, field, members_new.clone()),
        };
        for m in members_new.iter() {
            set_ref(coll, *m, field, Some(gid));
        }
        for m in old_members.iter() {
            if !members_new.contains(m) && group_ref(&raw_of(coll, *m, field)) == Some(gid) {
                set_ref(coll, *m, field, None);
            }
        }
        // the EDITED entry: when it deleted its own ✓ row it LEFT
        // the group. Its raw field still holds the EDITOR BUFFER
        // (update_entry wrote the ids before the sync) — not a «gN»
        // reference, so the leaver cleanup above never matches it.
        // It must remove itself from the group's list COMPLETELY:
        // no reference and no raw ids — the entry does not display
        // the links of the group it is no longer part of
        if !members_new.contains(&id) {
            set_ref(coll, id, field, None);
        }
    }
}

/// An entry is being DELETED: it leaves every group it belongs to.
/// The group keeps the remaining members and they load the updated
/// list; fewer than two left — the whole group zeroes.
pub fn entry_removed(coll: &mut Collection, id: EntryId) {
    for field in link_fields(coll) {
        let gids: Vec<i64> = coll
            .link_groups
            .iter()
            .filter(|g| g.field == field && g.members.contains(&id))
            .map(|g| g.id)
            .collect();
        for gid in gids {
            let mut rest: Vec<i64> = coll
                .link_groups
                .iter()
                .find(|g| g.id == gid)
                .map(|g| g.members.clone())
                .unwrap_or_default();
            rest.retain(|m| *m != id);
            if rest.len() < 2 {
                dissolve_group(coll, gid, &field);
            } else if let Some(g) = coll.link_groups.iter_mut().find(|g| g.id == gid) {
                g.members = rest;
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
        let mut coll = Collection::new(CollectionType::Book);
        add_default_fields(&mut coll);
        // guarantee a Link field even if the template has none
        if coll
            .fields
            .iter()
            .all(|f| f.borrow().field_type != crate::data::field::FieldType::Link)
        {
            let mut lf = crate::data::field::Field::new("links", "Связи записей");
            lf.field_type = crate::data::field::FieldType::Link;
            coll.fields.push(Rc::new(RefCell::new(lf)));
        }
        coll
    }

    fn add(coll: &mut Collection, title: &str) -> EntryId {
        let id = coll.next_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", title, false);
        coll.add_entry(e);
        id
    }

    /// The DISPLAYED link list of an entry (through its group).
    fn ids_of(coll: &Collection, id: EntryId, field: &str) -> Vec<i64> {
        member_ids(coll, id, field)
    }

    /// Write a RAW legacy list onto an entry — the pre-этап-32
    /// seeding (bare ids; apply normalizes it into a group). Also
    /// the editor's buffer write (update_entry does the same).
    fn set_ids(coll: &mut Collection, id: EntryId, field: &str, ids: &[i64]) {
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == id) {
            e.borrow_mut().set_link_ids(field, ids);
        }
    }

    fn link_field_name(coll: &Collection) -> String {
        coll.fields
            .iter()
            .find(|f| f.borrow().field_type == crate::data::field::FieldType::Link)
            .map(|f| f.borrow().name.clone())
            .unwrap()
    }

    /// The raw stored field value — «gN» for a member, "" for none.
    fn raw(coll: &Collection, id: EntryId, field: &str) -> String {
        raw_of(coll, id, field)
    }

    fn has_key(coll: &Collection, id: EntryId, field: &str) -> bool {
        coll.entries
            .iter()
            .find(|e| e.borrow().id == id)
            .map(|e| e.borrow().has_field(field))
            .unwrap_or(false)
    }

    // ==== THE GROUP LIFECYCLE (этап 32) ====

    /// The first link creates a SEPARATE invisible group: the
    /// entries hold only «gN» references — never member lists.
    #[test]
    fn first_link_creates_a_separate_group() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        // A's editor picks B: buffer [b] — a NON-member's first link
        // appends the entry itself at the END
        set_ids(&mut coll, a, &lf, &[b]);
        apply(&mut coll, a, &[], None);
        assert_eq!(coll.link_groups.len(), 1, "a separate group is created");
        let g = &coll.link_groups[0];
        assert_eq!(g.members, vec![b, a], "the anchor joins at the END");
        assert_eq!(g.field, lf);
        // the entries REFERENCE the group — no member lists stored
        assert!(raw(&coll, a, &lf).starts_with('g'), "A holds a group ref");
        assert!(raw(&coll, b, &lf).starts_with('g'), "B holds a group ref");
        assert_eq!(ids_of(&coll, a, &lf), vec![b, a]);
        assert_eq!(ids_of(&coll, b, &lf), vec![b, a]);
    }

    /// The group is the SINGLE source of truth: a change through one
    /// member updates only the group's member list — every member
    /// loads the updated list; a non-edited member's reference is
    /// not even touched.
    #[test]
    fn group_is_the_single_source_of_truth() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        set_ids(&mut coll, a, &lf, &[a, b, c, d]);
        apply(&mut coll, a, &[], None);
        assert_eq!(coll.link_groups.len(), 1);
        assert_eq!(
            coll.link_groups[0].members,
            vec![a, b, c, d],
            "only the GROUP's list changed"
        );
        // every member — including D — displays the updated list
        for x in [a, b, c, d] {
            assert_eq!(ids_of(&coll, x, &lf), vec![a, b, c, d]);
        }
        // the references of the non-edited members were not touched
        let b_ref = raw(&coll, b, &lf);
        let c_ref = raw(&coll, c, &lf);
        set_ids(&mut coll, b, &lf, &[b, c, d, a]);
        apply(&mut coll, b, &[], None);
        assert_eq!(raw(&coll, c, &lf), c_ref, "C's reference untouched");
        assert_eq!(raw(&coll, b, &lf), b_ref, "B keeps the same group ref");
        assert_eq!(
            coll.link_groups[0].members,
            vec![b, c, d, a],
            "the group's list re-ordered through B"
        );
    }

    /// «Если остаётся одна запись в списке связей группы, то группа
    /// связей обнуляется» — the registry drops the group; every
    /// member loses the reference (and the list).
    #[test]
    fn one_member_left_zeros_the_group() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        set_ids(&mut coll, a, &lf, &[a, b]);
        apply(&mut coll, a, &[], None);
        assert_eq!(
            coll.link_groups.iter().filter(|g| g.field == lf).count(),
            1,
            "two members left — the group survives"
        );
        set_ids(&mut coll, a, &lf, &[a]);
        apply(&mut coll, a, &[], None);
        assert_eq!(
            coll.link_groups.iter().filter(|g| g.field == lf).count(),
            0,
            "one member left — the group is gone"
        );
        for x in [a, b, c] {
            assert!(!has_key(&coll, x, &lf), "no reference anywhere");
            assert!(ids_of(&coll, x, &lf).is_empty());
        }
    }

    /// «Если все записи в списке группы удалены, то группа
    /// обнуляется» — the whole group zeroes, no member keeps a list.
    #[test]
    fn all_removed_zeros_the_group() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        set_ids(&mut coll, a, &lf, &[]);
        apply(&mut coll, a, &[], None);
        assert!(coll.link_groups.is_empty(), "the group is gone");
        for x in [a, b, c] {
            assert!(!has_key(&coll, x, &lf));
            assert!(ids_of(&coll, x, &lf).is_empty());
        }
    }

    /// «Добавить запись в имеющуюся группу можно только если
    /// отредактировать запись в которой уже есть список связей
    /// группы» — editing a NON-member entry never restructures an
    /// existing group: its first link creates a NEW group, and the
    /// picked entry moves over (its old group keeps the rest).
    #[test]
    fn only_a_member_edit_grows_the_group() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // D (a NON-member, empty list) picks B: a NEW group forms;
        // the old group keeps A and C untouched
        set_ids(&mut coll, d, &lf, &[b]);
        apply(&mut coll, d, &[], None);
        let groups: Vec<_> = coll.link_groups.iter().filter(|g| g.field == lf).collect();
        assert_eq!(groups.len(), 2, "two separate groups now");
        assert_eq!(ids_of(&coll, d, &lf), vec![b, d], "D's new group");
        assert_eq!(ids_of(&coll, b, &lf), vec![b, d], "B moved over");
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c], "the old group keeps A–C");
        assert_eq!(ids_of(&coll, c, &lf), vec![a, c]);
    }

    /// A removed entry never sees the list again — neither in the
    /// editor nor in the view — and never returns on later adds.
    #[test]
    fn removed_entry_displays_nothing_and_never_returns() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        set_ids(&mut coll, a, &lf, &[a, c]);
        apply(&mut coll, a, &[], None);
        assert!(!has_key(&coll, b, &lf), "B holds no reference");
        assert!(ids_of(&coll, b, &lf).is_empty(), "B displays no list");
        assert_eq!(ids_of(&coll, a, &lf), vec![a, c]);
        assert_eq!(ids_of(&coll, c, &lf), vec![a, c]);
        // a later add — even by ANOTHER member — never brings B back
        set_ids(&mut coll, c, &lf, &[c, a, d]);
        apply(&mut coll, c, &[], None);
        assert!(ids_of(&coll, b, &lf).is_empty());
        assert_eq!(ids_of(&coll, a, &lf), vec![c, a, d]);
        assert_eq!(ids_of(&coll, c, &lf), vec![c, a, d]);
    }

    /// An unchanged re-save is a NO-OP: the same group id, the same
    /// members, no reference churn.
    #[test]
    fn unchanged_resave_is_stable() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c, d] {
            set_ids(&mut coll, x, &lf, &[a, b, c, d]);
        }
        set_ids(&mut coll, a, &lf, &[a, b, d]);
        apply(&mut coll, a, &[], None);
        let gid = coll.link_groups[0].id;
        let a_ref = raw(&coll, a, &lf);
        let c_ref = raw(&coll, c, &lf);
        set_ids(&mut coll, a, &lf, &[a, b, d]);
        apply(&mut coll, a, &[], None);
        assert_eq!(coll.link_groups[0].id, gid, "the same group survives");
        assert_eq!(raw(&coll, a, &lf), a_ref);
        assert_eq!(raw(&coll, c, &lf), c_ref, "the removed C keeps no reference");
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, d]);
        assert_eq!(ids_of(&coll, c, &lf), Vec::<i64>::new());
    }

    /// Legacy files (bare id lists, the pre-этап-32 format) load into
    /// groups: normalize converts them; the display is unchanged.
    #[test]
    fn legacy_lists_normalize_into_groups() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        normalize(&mut coll);
        assert_eq!(coll.link_groups.len(), 1, "one group from the roster");
        assert_eq!(coll.link_groups[0].members, vec![a, b, c]);
        for x in [a, b, c] {
            assert!(raw(&coll, x, &lf).starts_with('g'));
            assert_eq!(ids_of(&coll, x, &lf), vec![a, b, c]);
        }
        normalize(&mut coll);
        assert_eq!(coll.link_groups.len(), 1, "idempotent");
    }

    /// Deleting an entry removes it from its groups: the rest keeps
    /// the group (and loads the updated list); fewer than two — the
    /// group dissolves.
    #[test]
    fn deleted_entry_leaves_its_groups() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        normalize(&mut coll);
        entry_removed(&mut coll, c);
        assert_eq!(coll.link_groups.len(), 1);
        assert_eq!(coll.link_groups[0].members, vec![a, b]);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b]);
        entry_removed(&mut coll, b);
        assert!(coll.link_groups.is_empty(), "one left — dissolved");
        assert!(!has_key(&coll, a, &lf));
    }

    // ==== THE ACCUMULATED BEHAVIOR (этапы 24–32) ====

    /// The own ✓ row keeps the position the user arranged: moving it
    /// DOWN (or anywhere) and saving keeps it there — the group's
    /// member list is the user's arrangement VERBATIM.
    #[test]
    fn own_row_order_persists_across_save() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // A moves its own row to the END of the list and saves
        set_ids(&mut coll, a, &lf, &[b, c, a]);
        apply(&mut coll, a, &[], None);
        assert_eq!(
            coll.link_groups[0].members,
            vec![b, c, a],
            "the ✓ row keeps its place — the group list is VERBATIM"
        );
        for x in [a, b, c] {
            assert_eq!(ids_of(&coll, x, &lf), vec![b, c, a]);
        }
    }

    /// NO automatic merging — adding B (a member of a group with D
    /// and E) to A's empty list does NOT pull D or E in: B moves to
    /// A's new group, D and E keep their own pair.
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
        // A adds ONLY B (its buffer holds no self row — the
        // empty-list picker flow)
        set_ids(&mut coll, a, &lf, &[b]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, a], "A lists B and itself");
        assert_eq!(ids_of(&coll, b, &lf), vec![b, a], "B holds the new group");
        assert_eq!(
            ids_of(&coll, d, &lf),
            vec![d, e_id],
            "D is not pulled in and keeps E"
        );
        assert_eq!(ids_of(&coll, e_id, &lf), vec![d, e_id]);
    }

    /// Variation: delete, add AND delete more rows in ONE editor
    /// session — the group's member list is exactly the buffer.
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
        set_ids(&mut coll, a, &lf, &[a, d]);
        apply(&mut coll, a, &[], None);
        assert_eq!(coll.link_groups[0].members, vec![a, d]);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, d]);
        assert_eq!(ids_of(&coll, d, &lf), vec![a, d], "D joined the group");
        assert!(!has_key(&coll, b, &lf), "B fully lost its links");
        assert!(!has_key(&coll, c, &lf), "C too — no B–C pair");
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
        // A deletes every row and saves — the group zeroes
        set_ids(&mut coll, a, &lf, &[]);
        apply(&mut coll, a, &[], None);
        assert!(coll.link_groups.is_empty());
        for x in [a, b, c] {
            assert!(!has_key(&coll, x, &lf));
        }
        // later A picks D from the empty list — a fresh group forms
        set_ids(&mut coll, a, &lf, &[d]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![d, a]);
        assert_eq!(ids_of(&coll, d, &lf), vec![d, a], "D learns the group");
        assert!(!has_key(&coll, b, &lf), "B is not pulled into the new group");
        assert!(!has_key(&coll, c, &lf), "C is not pulled in either");
    }

    /// The editor save path writes an EMPTY buffer value ("") — the
    /// group still zeroes with no field data left behind.
    #[test]
    fn all_links_removed_leaves_no_data() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let lf = link_field_name(&coll);

        for x in [a, b, c] {
            set_ids(&mut coll, x, &lf, &[a, b, c]);
        }
        // update_entry writes "" first, then the sync runs
        if let Some(e) = coll.entries.iter().find(|e| e.borrow().id == a) {
            e.borrow_mut().set_field(&lf, "", false);
        }
        apply(&mut coll, a, &[], None);
        assert!(coll.link_groups.is_empty(), "the group is gone");
        for x in [a, b, c] {
            assert!(!has_key(&coll, x, &lf), "no key, no empty string");
        }
    }

    /// Link edits must NEVER write one entry's data into another
    /// entry: only the LINK field of a directly touched member is
    /// synchronized; every other field stays exactly as it was.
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

        // ADD: A links B and C — they join the group
        set_ids(&mut coll, a, &lf, &[b, c]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, b, &lf), vec![b, c, a]);
        assert_eq!(ids_of(&coll, c, &lf), vec![b, c, a]);
        assert_eq!(field_of(&coll, b, "author"), "Автор Бов");
        assert_eq!(field_of(&coll, b, "cr_year"), "2001");
        assert_eq!(field_of(&coll, c, "author"), "Автор Вов");
        assert_eq!(field_of(&coll, b, "title"), "B");

        // REMOVE: A drops C — the group zeroes below two, B keeps
        // its own data
        set_ids(&mut coll, a, &lf, &[a, b]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b]);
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

    /// The add_entry path (new_ids, before the entry is stored):
    /// a new entry's links create the group the same way.
    #[test]
    fn add_entry_with_links_forms_the_group() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        // the NEW entry (not yet stored) lists A and B
        let nid = coll.next_entry_id();
        let mut e = Entry::new(nid);
        e.set_field("title", "New", false);
        let stored = coll.add_entry(e);
        apply(
            &mut coll,
            nid,
            &[],
            Some(&[(lf.clone(), vec![a, b])]),
        );
        assert_eq!(ids_of(&coll, nid, &lf), vec![a, b, nid], "appended at the END");
        assert_eq!(ids_of(&coll, a, &lf), vec![a, b, nid]);
        assert_eq!(ids_of(&coll, b, &lf), vec![a, b, nid]);
        assert_eq!(coll.link_groups.len(), 1);
        let _ = stored;
    }

    /// A one-way legacy link (one entry lists another, the other
    /// lists nobody — an old C++ file) survives the load unchanged:
    /// it displays through the legacy path and never loses data.
    #[test]
    fn one_way_legacy_link_survives_load() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let lf = link_field_name(&coll);

        set_ids(&mut coll, a, &lf, &[b]);
        normalize(&mut coll);
        assert!(coll.link_groups.is_empty(), "no mutual group — no group");
        assert_eq!(ids_of(&coll, a, &lf), vec![b], "the one-way link displays");
        assert_eq!(raw(&coll, a, &lf), b.to_string(), "kept as a raw list");
        assert!(!has_key(&coll, b, &lf));
        // editing A's entry turns it into a proper group
        set_ids(&mut coll, a, &lf, &[b]);
        apply(&mut coll, a, &[], None);
        assert_eq!(ids_of(&coll, a, &lf), vec![b, a], "now a real group");
        assert_eq!(ids_of(&coll, b, &lf), vec![b, a]);
    }

    /// Этап 33: a member that deletes its OWN ✓ row and saves leaves
    /// the group COMPLETELY — the raw editor buffer must not linger
    /// in its field (the entry displayed the group's list after the
    /// save, because update_entry writes the ids into the field
    /// before the sync runs and the leaver cleanup only matches
    /// «gN» references). It holds NO key, no raw ids, no display.
    #[test]
    fn self_row_deletion_fully_leaves_the_group() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c, d] {
            set_ids(&mut coll, x, &lf, &[a, b, c, d]);
        }
        // A's editor: the own ✓ row is deleted, the rest stays
        set_ids(&mut coll, a, &lf, &[b, c, d]);
        apply(&mut coll, a, &[], None);
        // the group keeps the remaining three
        assert_eq!(coll.link_groups.len(), 1);
        assert_eq!(coll.link_groups[0].members, vec![b, c, d]);
        for x in [b, c, d] {
            assert_eq!(ids_of(&coll, x, &lf), vec![b, c, d]);
        }
        // A removed itself COMPLETELY: no key, no raw buffer, no list
        assert!(!has_key(&coll, a, &lf), "no field key at all");
        assert_eq!(raw(&coll, a, &lf), "", "no raw buffer ids linger");
        assert!(ids_of(&coll, a, &lf).is_empty(), "A displays no links");
    }

    /// Этап 33: after the leave, re-saving the entry (the editor
    /// re-reads the truth after every save — an empty list now)
    /// keeps it OUT: its own empty save never touches the group of
    /// the members it left behind.
    #[test]
    fn leaver_stays_out_on_its_own_resave() {
        let mut coll = book_collection();
        let a = add(&mut coll, "A");
        let b = add(&mut coll, "B");
        let c = add(&mut coll, "C");
        let d = add(&mut coll, "D");
        let lf = link_field_name(&coll);

        for x in [a, b, c, d] {
            set_ids(&mut coll, x, &lf, &[a, b, c, d]);
        }
        set_ids(&mut coll, a, &lf, &[b, c, d]);
        apply(&mut coll, a, &[], None);
        assert!(ids_of(&coll, a, &lf).is_empty());
        assert_eq!(coll.link_groups[0].members, vec![b, c, d]);
        // A's editor after the save shows NO rows — saving that
        // unchanged (empty) state must not disturb the group
        set_ids(&mut coll, a, &lf, &[]);
        apply(&mut coll, a, &[], None);
        assert!(ids_of(&coll, a, &lf).is_empty(), "still out");
        assert!(!has_key(&coll, a, &lf));
        assert_eq!(coll.link_groups.len(), 1, "the members' group survives");
        assert_eq!(coll.link_groups[0].members, vec![b, c, d]);
        for x in [b, c, d] {
            assert_eq!(ids_of(&coll, x, &lf), vec![b, c, d]);
        }
    }
}
