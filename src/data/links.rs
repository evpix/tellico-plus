// SPDX-License-Identifier: GPL-2.0-or-later
//! Невидимые группы связей (
//! записях, а в ОТДЕЛЬНОЙ группе — [`LinkGroup`] — существующей
//! независимо от записей, пока в ней хотя бы два участника. Запись
//! — участник группы хранит в поле связей ТОЛЬКО ссылку на группу
//! («gN»); все добавления и удаления происходят исключительно в
//! группе, и каждый участник отображает список своей группы. Запись,
//! удалённая из группы, теряет ссылку и не отображает списка
//! связей; добавить запись в имеющуюся группу можно, только
//! отредактировав запись, уже входящую в неё. Группа обнуляется,
//! когда в ней остаётся меньше двух записей.
//!
//!
//! участников может ОБЪЕДИНЯТЬ ЗАПИСИ РАЗНЫХ КОЛЛЕКЦИЙ — id записей
//! уникальны во всём файле. Запись из чужой коллекции, получившая
//! ссылку на группу, получает и само поле связей в свою коллекцию
//! (автоматически созданное), так что обратный список отображается
//! и у неё.

use super::collection::Collection;
use super::document::Document;
use super::entry::EntryId;

/// Одна невидимая группа связей: единственный источник правды о
/// списке связей. Поле `members` — порядок рядов, который выстроил
/// пользователь (его собственный ✓-ряд — там, куда он его поставил).
#[derive(Debug, Clone, PartialEq)]
pub struct LinkGroup {
    pub id: i64,
    pub field: String,
    pub members: Vec<EntryId>,
    /// a CUSTOM display name of the link typed in the entry editor
    /// (
    pub label: String,
}

/// The link fields of a collection.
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

/// The raw stored value of entry `id`'s link field. The entry may
/// live in ANY collection of the file (
fn raw_of(doc: &Document, id: EntryId, field: &str) -> String {
    doc.find_entry(id)
        .map(|(_, e)| e.borrow().field(field))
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

///
/// list of its invisible group. A bare-id legacy value (a file from
/// before
pub fn member_ids(doc: &Document, id: EntryId, field: &str) -> Vec<EntryId> {
    let raw = raw_of(doc, id, field);
    if raw.is_empty() {
        return Vec::new();
    }
    if let Some(gid) = group_ref(&raw) {
        return doc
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
/// the pre-rewrite format).
pub fn export_value(doc: &Document, id: EntryId, field: &str) -> String {
    member_ids(doc, id, field)
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}

/// The group an entry belongs to BY MEMBERSHIP (the registry is the
/// truth: the entry's field may hold the editor buffer mid-save).
fn group_holding<'a>(doc: &'a Document, id: EntryId, field: &str) -> Option<&'a LinkGroup> {
    doc.link_groups
        .iter()
        .find(|g| g.field == field && g.members.contains(&id))
}

/// Make sure the entry's collection HAS the link field `field` — a
/// cross-collection member (
/// back-list display. The definition is copied from a same-named
/// field of another collection (the group's home), so the title and
/// the flags stay consistent across the file.
fn ensure_link_field(doc: &mut Document, coll_idx: usize, field: &str) {
    if doc.collections[coll_idx].field_by_name(field).is_some() {
        return;
    }
    let proto = doc
        .collections
        .iter()
        .find_map(|c| c.field_by_name(field))
        .map(|f| f.borrow().clone())
        .unwrap_or_else(|| {
            super::field::Field::new_typed(field, "Связи записей", super::field::FieldType::Link)
        });
    doc.collections[coll_idx].add_field(proto);
}

/// Set (or clear) an entry's group reference. An EMPTY group means
/// no membership at all — the field key is removed completely, and
/// an unchanged value is never rewritten (no mdate churn).
fn set_ref(doc: &mut Document, id: EntryId, field: &str, gid: Option<i64>) {
    let coll_idx = match doc.collection_of(id) {
        Some(i) => i,
        None => return,
    };
    if gid.is_some() {
        ensure_link_field(doc, coll_idx, field);
    }
    let want = gid.map(|g| format!("g{}", g)).unwrap_or_default();
    let e = doc.collections[coll_idx]
        .entries
        .iter()
        .find(|e| e.borrow().id == id)
        .cloned();
    if let Some(e) = e {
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

fn new_group(doc: &mut Document, field: &str, members: Vec<EntryId>) -> i64 {
    let id = doc.next_link_group_id;
    doc.next_link_group_id += 1;
    doc.link_groups.push(LinkGroup {
        id,
        field: field.to_string(),
        members,
        label: String::new(),
    });
    id
}

/// The custom display name of the link group the entry belongs to
/// through `field` (
pub fn group_label(doc: &Document, id: EntryId, field: &str) -> String {
    doc.link_groups
        .iter()
        .find(|g| g.field == field && g.members.contains(&id))
        .map(|g| g.label.clone())
        .unwrap_or_default()
}

/// Set the custom display name of the entry's link group through
/// `field`; an empty string clears it back to the field's own title
/// (
pub fn set_group_label(doc: &mut Document, id: EntryId, field: &str, label: &str) {
    if let Some(g) = doc
        .link_groups
        .iter_mut()
        .find(|g| g.field == field && g.members.contains(&id))
    {
        g.label = label.trim().to_string();
    }
}

/// Dissolve a group completely: every member loses the reference
/// and stops displaying the list («группа обнуляется»).
fn dissolve_group(doc: &mut Document, gid: i64, field: &str) {
    if let Some(pos) = doc.link_groups.iter().position(|g| g.id == gid) {
        let members = doc.link_groups.remove(pos).members;
        for m in members {
            if group_ref(&raw_of(doc, m, field)) == Some(gid) {
                set_ref(doc, m, field, None);
            }
        }
    }
}

/// Convert legacy bare-id link lists (files saved before
/// записи ссылались друг на друга) into invisible groups. The
/// entries then hold only «gN» references. Idempotent: a file saved
/// with groups holds references already. `skip` — the entry being
/// edited mid-save (its raw field holds the editor buffer — it is
/// neither read as a legacy list nor rewritten).
pub fn normalize(doc: &mut Document) {
    normalize_skipping(doc, None);
}

fn normalize_skipping(doc: &mut Document, skip: Option<EntryId>) {
    for ci in 0..doc.collections.len() {
        for field in link_fields(&doc.collections[ci]) {
            // holders with legacy lists (skipping the edited entry)
            let mut holders: Vec<(EntryId, Vec<i64>)> = Vec::new();
            for e in &doc.collections[ci].entries {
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
            // union-find: x lists y → one group (the pre-rewrite model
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
                    let gid = new_group(doc, &field, members.clone());
                    for m in &members {
                        if Some(*m) == skip {
                            continue;
                        }
                        set_ref(doc, *m, &field, Some(gid));
                    }
                }
            }
        }
    }
}

/// Apply the link edit of entry `id` — the INVISIBLE-GROUP model
/// (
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
///
///
/// the group joins them the same way, and their collections get
/// the link field for the back-list display.
pub fn apply(
    doc: &mut Document,
    id: EntryId,
    _old: &[(EntryId, String, Vec<i64>)],
    new_ids: Option<&[(String, Vec<i64>)]>,
) {
    let home = match doc.collection_of(id) {
        Some(i) => i,
        None => return,
    };
    let link_fields = link_fields(&doc.collections[home]);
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
                let raw = raw_of(doc, id, field);
                match group_ref(&raw) {
                    Some(gid) => doc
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
        normalize_skipping(doc, Some(id));
        // the group the edited entry belongs to — by membership
        let g_old_id = group_holding(doc, id, field).map(|g| g.id);
        let old_members: Vec<i64> = group_holding(doc, id, field)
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
            if let Some(h) = doc
                .link_groups
                .iter()
                .find(|g| g.field == *field && g.members.contains(m))
            {
                let hid = h.id;
                let mut hm = h.members.clone();
                hm.retain(|x| *x != *m);
                if hm.len() < 2 {
                    dissolve_group(doc, hid, field);
                } else if let Some(g) = doc.link_groups.iter_mut().find(|g| g.id == hid) {
                    g.members = hm;
                }
            }
        }

        if members_new.len() < 2 {
            // «если остаётся одна запись в списке связей группы, то
            // группа связей обнуляется» — no member keeps a list
            if let Some(gid) = g_old_id {
                dissolve_group(doc, gid, field);
            }
            set_ref(doc, id, field, None);
            continue;
        }

        // the group survives (the same id) or is created; every
        // member references it, the leavers lose the reference
        let gid = match g_old_id {
            Some(gid) => {
                if let Some(g) = doc.link_groups.iter_mut().find(|g| g.id == gid) {
                    g.members = members_new.clone();
                }
                gid
            }
            None => new_group(doc, field, members_new.clone()),
        };
        for m in members_new.iter() {
            set_ref(doc, *m, field, Some(gid));
        }
        for m in old_members.iter() {
            if !members_new.contains(m) && group_ref(&raw_of(doc, *m, field)) == Some(gid) {
                set_ref(doc, *m, field, None);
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
            set_ref(doc, id, field, None);
        }
    }
}

/// An entry is being DELETED: it leaves every group it belongs to.
/// The group keeps the remaining members and they load the updated
/// list; fewer than two left — the whole group zeroes.
pub fn entry_removed(doc: &mut Document, id: EntryId) {
    let gids: Vec<(i64, String)> = doc
        .link_groups
        .iter()
        .filter(|g| g.members.contains(&id))
        .map(|g| (g.id, g.field.clone()))
        .collect();
    for (gid, field) in gids {
        let mut rest: Vec<i64> = doc
            .link_groups
            .iter()
            .find(|g| g.id == gid)
            .map(|g| g.members.clone())
            .unwrap_or_default();
        rest.retain(|m| *m != id);
        if rest.len() < 2 {
            dissolve_group(doc, gid, &field);
        } else if let Some(g) = doc.link_groups.iter_mut().find(|g| g.id == gid) {
            g.members = rest;
        }
    }
}

///
/// link entries BETWEEN the removed and the remaining collections
/// vanish: every group loses every member of the removed collection,
/// the groups that drop below two members zero out (the remaining
/// members lose the reference and display no list), and the
/// surviving groups keep only their own collections' entries. The
/// collection itself is removed from the file and the active index
/// is adjusted.
pub fn collection_removed(doc: &mut Document, coll_idx: usize) {
    if coll_idx >= doc.collections.len() {
        return;
    }
    let ids: Vec<i64> = doc.collections[coll_idx]
        .entries
        .iter()
        .map(|e| e.borrow().id)
        .collect();
    for id in ids {
        entry_removed(doc, id);
    }
    doc.collections.remove(coll_idx);
    if doc.collections.is_empty() {
        return;
    }
    // ПЕРЕКЛЮЧЕНИЕ НА СЛЕДУЮЩУЮ ПО СПИСКУ — только когда удалили
    // АКТИВНУЮ коллекцию: её место занимает соседка (тот же индекс,
    // кламп к концу списка; удалена последняя — активная = новая
    // последняя).
    // W56-9: при удалении НЕ активной коллекции показ остаётся на
    // выбранной пользователем коллекции (прежде безусловный
    // «active = coll_idx» переключал показ на чужую коллекцию);
    // если удалённая стояла РАНЬШЕ активной — показ просто сдвигается
    // на индекс вниз (это та же самая коллекция).
    if coll_idx == doc.active {
        doc.active = doc.active.min(doc.collections.len() - 1);
    } else if coll_idx < doc.active {
        doc.active -= 1;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn two_member_group_lists_both() {
        // панель «Детали»: у записи 1 с raw "1; 2" группа содержит
        // ОБЕ записи — рисуются две строки, без налезания
        let mut doc = crate::data::document::Document::new(
            crate::data::collection::CollectionType::Book,
        );
        let mut f = crate::data::field::Field::new("related", "Связи");
        f.field_type = crate::data::field::FieldType::Link;
        doc.cur_mut().add_field(f);
        let mut e1 = crate::data::entry::Entry::new(1);
        e1.set_field("title", "Книга одна", false);
        doc.cur_mut().add_entry(e1);
        let mut e2 = crate::data::entry::Entry::new(2);
        e2.set_field("title", "Книга две", false);
        doc.cur_mut().add_entry(e2);
        // simulate update_entry: raw set + apply(None)
        doc.cur_mut().entries[0].borrow_mut().set_field("related", "1; 2", true);
        apply(&mut doc, 1, &[], None);
        let ids = member_ids(&doc, 1, "related");
        assert_eq!(ids, vec![1, 2], "members = {:?}", ids);
    }

    use super::*;
    use crate::collections::add_default_fields;
    use crate::data::collection::{Collection, CollectionType};
    use crate::data::entry::Entry;
    use crate::data::field::{Field, FieldType};

    /// A document with ONE book collection carrying a Link field
    /// «related» (like the user's demo library).
    fn book_collection() -> Document {
        let mut doc = Document::new(CollectionType::Book);
        doc.cur_mut()
            .add_field(Field::new_typed("related", "Связи записей", FieldType::Link));
        doc
    }

    fn link_field_name(_doc: &Document) -> String {
        "related".to_string()
    }

    /// Add an entry titled `title` to the ACTIVE collection.
    fn add(doc: &mut Document, title: &str) -> EntryId {
        let id = doc.alloc_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", title, true);
        doc.cur_mut().add_entry(e);
        id
    }

    /// Add an entry titled `title` to collection `ci` (any index).
    fn add_to(doc: &mut Document, ci: usize, title: &str) -> EntryId {
        let id = doc.alloc_entry_id();
        let mut e = Entry::new(id);
        e.set_field("title", title, true);
        doc.collections[ci].add_entry(e);
        id
    }

    /// Add a SECOND collection (comics, WITHOUT its own link field —
    /// cross-collection members get it auto-added on demand).
    fn add_comics(doc: &mut Document, name: &str) -> usize {
        let mut c = Collection::new(CollectionType::ComicBook);
        add_default_fields(&mut c);
        c.title = name.to_string();
        doc.add_collection(c)
    }

    fn set_ids(doc: &mut Document, id: EntryId, field: &str, ids: &[i64]) {
        if let Some((_, e)) = doc.find_entry(id) {
            e.borrow_mut().set_link_ids(field, ids);
        }
    }

    fn ids_of(doc: &Document, id: EntryId, field: &str) -> Vec<i64> {
        member_ids(doc, id, field)
    }

    fn raw(doc: &Document, id: EntryId, field: &str) -> String {
        raw_of(doc, id, field)
    }

    fn has_key(doc: &Document, id: EntryId, field: &str) -> bool {
        doc.find_entry(id)
            .map(|(_, e)| e.borrow().has_field(field))
            .unwrap_or(false)
    }

    #[test]
    fn first_link_creates_a_separate_group() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups.len(), 1);
        assert_eq!(doc.link_groups[0].members, vec![b, a]);
        assert_eq!(ids_of(&doc, a, &lf), vec![b, a]);
        assert_eq!(ids_of(&doc, b, &lf), vec![b, a]);
    }

    #[test]
    fn group_is_the_single_source_of_truth() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups.len(), 1, "one group only");
        // every member displays the same list
        for x in [a, b, c] {
            assert_eq!(ids_of(&doc, x, &lf), vec![b, c, a]);
        }
    }

    #[test]
    fn one_member_left_zeros_the_group() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        // the editor keeps the own ✓ row: A removes C — two remain
        set_ids(&mut doc, a, &lf, &[b, a]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups.len(), 1);
        assert!(doc.link_groups[0].members.contains(&a));
        // A removes B too — a single member left zeroes the group
        set_ids(&mut doc, a, &lf, &[a]);
        apply(&mut doc, a, &[], None);
        assert!(doc.link_groups.is_empty(), "the group zeroed out");
        assert!(!has_key(&doc, a, &lf));
    }

    #[test]
    fn all_removed_zeros_the_group() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        set_ids(&mut doc, a, &lf, &[]);
        apply(&mut doc, a, &[], None);
        assert!(doc.link_groups.is_empty());
        assert!(!has_key(&doc, a, &lf), "no field key at all");
        assert!(!has_key(&doc, b, &lf));
    }

    #[test]
    fn only_a_member_edit_grows_the_group() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let d = add(&mut doc, "D");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        // a NON-member's edit with a non-empty list creates a NEW
        // group (the entry joins at the end), it never grows the
        // existing one silently
        set_ids(&mut doc, c, &lf, &[d]);
        apply(&mut doc, c, &[], None);
        assert_eq!(doc.link_groups.len(), 2);
    }

    #[test]
    fn removed_entry_displays_nothing_and_never_returns() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        // B's editor removes A (the own ✓ row stays in the buffer)
        set_ids(&mut doc, b, &lf, &[c, b]);
        apply(&mut doc, b, &[], None);
        assert!(ids_of(&doc, a, &lf).is_empty(), "A is out");
        assert_eq!(doc.link_groups[0].members, vec![c, b]);
        // A saves anything: its empty list never rejoins the group
        set_ids(&mut doc, a, &lf, &[]);
        apply(&mut doc, a, &[], None);
        assert!(ids_of(&doc, a, &lf).is_empty());
        assert_eq!(doc.link_groups[0].members, vec![c, b]);
    }

    #[test]
    fn unchanged_resave_is_stable() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        let before_groups = doc.link_groups.clone();
        for _ in 0..3 {
            apply(&mut doc, a, &[], None);
        }
        assert_eq!(doc.link_groups, before_groups, "no churn");
    }

    #[test]
    fn legacy_lists_normalize_into_groups() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b]);
        set_ids(&mut doc, b, &lf, &[a]);
        normalize(&mut doc);
        assert_eq!(doc.link_groups.len(), 1);
        assert!(raw(&doc, a, &lf).starts_with('g'), "a holds a reference");
        assert_eq!(ids_of(&doc, a, &lf), ids_of(&doc, b, &lf));
    }

    #[test]
    fn deleted_entry_leaves_its_groups() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        entry_removed(&mut doc, c);
        assert_eq!(doc.link_groups[0].members, vec![b, a]);
        entry_removed(&mut doc, b);
        assert!(doc.link_groups.is_empty(), "fewer than two — zeroed");
        assert!(!has_key(&doc, a, &lf));
    }

    #[test]
    fn own_row_order_persists_across_save() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        // the own row moved to the TOP by the user
        set_ids(&mut doc, a, &lf, &[a, b, c]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups[0].members, vec![a, b, c]);
        assert_eq!(ids_of(&doc, b, &lf), vec![a, b, c]);
    }

    #[test]
    fn third_party_not_pulled_in() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let d = add(&mut doc, "D");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        set_ids(&mut doc, c, &lf, &[d]);
        apply(&mut doc, c, &[], None);
        // A pulls C: C leaves ITS group, D is NOT pulled in
        set_ids(&mut doc, a, &lf, &[b, a, c]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups.len(), 1);
        assert_eq!(doc.link_groups[0].members, vec![b, a, c]);
        assert!(ids_of(&doc, d, &lf).is_empty(), "D stays out");
    }

    #[test]
    fn delete_add_delete_in_one_session() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        // delete everything, then re-add in the SAME editor session
        set_ids(&mut doc, a, &lf, &[]);
        apply(&mut doc, a, &[], None);
        assert!(doc.link_groups.is_empty());
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups.len(), 1);
        assert_eq!(doc.link_groups[0].members, vec![b, a]);
    }

    #[test]
    fn remove_everything_then_start_fresh() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let d = add(&mut doc, "D");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b, c, d]);
        apply(&mut doc, a, &[], None);
        set_ids(&mut doc, a, &lf, &[]);
        apply(&mut doc, a, &[], None);
        assert!(doc.link_groups.is_empty());
        assert!(!has_key(&doc, b, &lf), "the others lost the list too");
        // a fresh group forms from A
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups.len(), 1);
    }

    #[test]
    fn all_links_removed_leaves_no_data() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        set_ids(&mut doc, a, &lf, &[]);
        apply(&mut doc, a, &[], None);
        assert!(doc.link_groups.is_empty());
        assert!(!has_key(&doc, a, &lf));
        assert!(!has_key(&doc, b, &lf));
    }

    #[test]
    fn link_sync_never_touches_other_fields() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let lf = link_field_name(&doc);
        doc.find_entry(a).unwrap().1.borrow_mut().set_field("title", "Не тронь", false);
        set_ids(&mut doc, a, &lf, &[b]);
        apply(&mut doc, a, &[], None);
        assert_eq!(
            doc.find_entry(a).unwrap().1.borrow().field("title"),
            "Не тронь"
        );
    }

    #[test]
    fn add_entry_with_links_forms_the_group() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let lf = link_field_name(&doc);
        // a NEW entry created with a picked list (add_entry path)
        apply(&mut doc, a, &[], Some(&[(lf.clone(), vec![b])]));
        assert_eq!(doc.link_groups[0].members, vec![b, a]);
        assert_eq!(ids_of(&doc, b, &lf), vec![b, a]);
    }

    #[test]
    fn one_way_legacy_link_survives_load() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b]);
        normalize(&mut doc);
        // a one-way legacy link stays raw (no user data dropped)
        assert!(doc.link_groups.is_empty());
        assert_eq!(ids_of(&doc, a, &lf), vec![b]);
        assert!(ids_of(&doc, b, &lf).is_empty());
        // editing A into a real group works from there
        apply(&mut doc, a, &[], None);
        assert_eq!(ids_of(&doc, a, &lf), vec![b, a]);
        assert_eq!(ids_of(&doc, b, &lf), vec![b, a]);
    }

    ///
    /// the group COMPLETELY — the raw editor buffer must not linger
    /// in its field.
    #[test]
    fn self_row_deletion_fully_leaves_the_group() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let d = add(&mut doc, "D");
        let lf = link_field_name(&doc);

        for x in [a, b, c, d] {
            set_ids(&mut doc, x, &lf, &[a, b, c, d]);
        }
        // A's editor: the own ✓ row is deleted, the rest stays
        set_ids(&mut doc, a, &lf, &[b, c, d]);
        apply(&mut doc, a, &[], None);
        // the group keeps the remaining three
        assert_eq!(doc.link_groups.len(), 1);
        assert_eq!(doc.link_groups[0].members, vec![b, c, d]);
        for x in [b, c, d] {
            assert_eq!(ids_of(&doc, x, &lf), vec![b, c, d]);
        }
        // A removed itself COMPLETELY: no key, no raw buffer, no list
        assert!(!has_key(&doc, a, &lf), "no field key at all");
        assert_eq!(raw(&doc, a, &lf), "", "no raw buffer ids linger");
        assert!(ids_of(&doc, a, &lf).is_empty(), "A displays no links");
    }

    ///
    #[test]
    fn leaver_stays_out_on_its_own_resave() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let c = add(&mut doc, "C");
        let d = add(&mut doc, "D");
        let lf = link_field_name(&doc);

        for x in [a, b, c, d] {
            set_ids(&mut doc, x, &lf, &[a, b, c, d]);
        }
        set_ids(&mut doc, a, &lf, &[b, c, d]);
        apply(&mut doc, a, &[], None);
        assert!(ids_of(&doc, a, &lf).is_empty());
        assert_eq!(doc.link_groups[0].members, vec![b, c, d]);
        set_ids(&mut doc, a, &lf, &[]);
        apply(&mut doc, a, &[], None);
        assert!(ids_of(&doc, a, &lf).is_empty(), "still out");
        assert!(!has_key(&doc, a, &lf));
        assert_eq!(doc.link_groups.len(), 1, "the members' group survives");
        assert_eq!(doc.link_groups[0].members, vec![b, c, d]);
        for x in [b, c, d] {
            assert_eq!(ids_of(&doc, x, &lf), vec![b, c, d]);
        }
    }

    ///
    /// same group; the foreign entry's collection receives the link
    /// FIELD automatically, so its own list displays too.
    #[test]
    fn cross_collection_link_joins_both_entries() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let ci = add_comics(&mut doc, "Комиксы");
        doc.active = 0;
        let c = add_to(&mut doc, ci, "C");
        let lf = link_field_name(&doc);

        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        // one group, members of BOTH collections
        assert_eq!(doc.link_groups.len(), 1);
        assert_eq!(doc.link_groups[0].members, vec![b, c, a]);
        assert_eq!(ids_of(&doc, a, &lf), vec![b, c, a]);
        // the comics entry displays the SAME list
        assert_eq!(ids_of(&doc, c, &lf), vec![b, c, a]);
        // and its collection got the link field auto-added
        assert!(
            link_fields(&doc.collections[ci]).contains(&lf),
            "the foreign collection gained the link field"
        );
    }

    /// удалённая коллекция заменяется СЛЕДУЮЩЕЙ по списку: активной
    /// становится та, что заняла её место (или бывшая последняя,
    /// если удаляли хвостовую); записи показываются ЕЁ — не «первой»
    #[test]
    fn collection_removed_activates_next_in_list() {
        // [Books, Комиксы 1, Комиксы 2, Комиксы 3]
        let fresh = || {
            let mut doc = book_collection();
            add_comics(&mut doc, "Комиксы 1");
            add_comics(&mut doc, "Комиксы 2");
            add_comics(&mut doc, "Комиксы 3");
            doc
        };
        // W56-9: удалили НЕ активную — показ остаётся на своей
        // коллекции (прежде он «перепрыгивал» на чужую, вставшую на тот
        // же индекс)
        let mut doc = fresh();
        let books_title = doc.collections[0].title.clone();
        doc.active = 0;
        collection_removed(&mut doc, 1);
        assert_eq!(doc.active, 0, "не активную удалили — показ не меняется");
        assert_eq!(doc.collections[doc.active].title, books_title);
        collection_removed(&mut doc, 2);
        assert_eq!(doc.active, 0);
        // удалили АКТИВНУЮ, последнюю в списке — активной становится
        // соседка, занявшая её место (новая последняя)
        let mut doc = fresh();
        doc.active = doc.collections.len() - 1;
        let a = doc.active;
        collection_removed(&mut doc, a);
        assert_eq!(doc.active, doc.collections.len() - 1);
        assert_eq!(doc.collections[doc.active].title, "Комиксы 2");
        // удалили РАНЬШЕ активной — показ остаётся на ТОЙ ЖЕ коллекции
        // (её индекс просто сдвинулся вниз)
        let mut doc = fresh();
        doc.active = 2;
        let shown = doc.collections[doc.active].title.clone();
        collection_removed(&mut doc, 0);
        assert_eq!(doc.active, 1, "индекс показа сдвинулся вниз");
        assert_eq!(doc.collections[doc.active].title, shown);
        // удалили АКТИВНУЮ в середине — её место занимает соседка
        let mut doc = fresh();
        doc.active = 1;
        collection_removed(&mut doc, 1);
        assert_eq!(doc.active, 1);
        assert_eq!(doc.collections[doc.active].title, "Комиксы 2");
    }

    ///
    /// between it and the remaining ones — the surviving group keeps
    /// only its own members.
    #[test]
    fn collection_removed_drops_cross_links() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let ci = add_comics(&mut doc, "Комиксы");
        doc.active = 0;
        let c = add_to(&mut doc, ci, "C");
        let d = add_to(&mut doc, ci, "D");
        let lf = link_field_name(&doc);

        set_ids(&mut doc, a, &lf, &[b, c, d]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups[0].members, vec![b, c, d, a]);
        collection_removed(&mut doc, ci);
        assert_eq!(doc.collections.len(), 1);
        // the remaining pair keeps its own group
        assert_eq!(doc.link_groups.len(), 1);
        assert_eq!(doc.link_groups[0].members, vec![b, a]);
        assert_eq!(ids_of(&doc, a, &lf), vec![b, a]);
        assert_eq!(ids_of(&doc, b, &lf), vec![b, a]);
    }

    ///
    /// group, removing the collection ZEROES the group — the
    /// remaining entry loses the reference and displays nothing.
    #[test]
    fn collection_removed_zeroes_when_below_two() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let ci = add_comics(&mut doc, "Комиксы");
        doc.active = 0;
        let b = add_to(&mut doc, ci, "B");
        let c = add_to(&mut doc, ci, "C");
        let lf = link_field_name(&doc);

        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups[0].members, vec![b, c, a]);
        collection_removed(&mut doc, ci);
        assert!(doc.link_groups.is_empty(), "zeroed");
        assert!(!has_key(&doc, a, &lf), "A displays no links");
        assert!(ids_of(&doc, a, &lf).is_empty());
    }
    ///
    /// delete the comics collection AFTER a cross-collection group
    /// formed; the books' own pair keeps its group.
    #[test]
    fn repro_crossview_delete_keeps_books_pair() {
        let mut doc = book_collection();
        let a = add(&mut doc, "A");
        let b = add(&mut doc, "B");
        let ci = add_comics(&mut doc, "Комиксы");
        doc.active = 0;
        let c = add_to(&mut doc, ci, "C");
        let lf = link_field_name(&doc);
        set_ids(&mut doc, a, &lf, &[b, c]);
        apply(&mut doc, a, &[], None);
        assert_eq!(doc.link_groups[0].members, vec![b, c, a]);
        collection_removed(&mut doc, ci);
        assert_eq!(doc.collections.len(), 1);
        assert_eq!(doc.link_groups[0].members, vec![b, a], "the pair keeps its group");
        assert_eq!(ids_of(&doc, a, &lf), vec![b, a]);
        assert_eq!(ids_of(&doc, b, &lf), vec![b, a]);
    }
}
