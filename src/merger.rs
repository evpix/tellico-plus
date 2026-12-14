// SPDX-License-Identifier: GPL-2.0-or-later
//! Entry merger — port of src/entrymerger.cpp + utils/mergeconflictresolver.cpp:
//! merge selected entries: fills empty fields from the others,
//! conflicts resolved by keep-first (the C++ default is ask-user; we
//! keep the first non-empty value and report what was merged).

use crate::data::collection::Collection;


/// The outcome of a merge.
#[derive(Debug, Default)]
pub struct MergeReport {
    /// entries removed (merged into the kept one)
    pub removed: usize,
    /// fields filled from other entries: (field, from_id, into_id)
    pub filled: Vec<(String, i64, i64)>,
    /// conflicting values skipped: (field, loser_value)
    pub conflicts: Vec<(String, String)>,
}

/// Merge entries with the given ids into the first one. Empty fields
/// of the target are filled from the others; multi-value fields are
/// unioned; the rest keep the target's value.
pub fn merge_entries(coll: &mut Collection, ids: &[i64]) -> Result<MergeReport, String> {
    if ids.len() < 2 {
        return Err("select at least two entries to merge".into());
    }
    let targets: Vec<_> = coll
        .entries
        .iter()
        .filter(|e| ids.contains(&e.borrow().id))
        .cloned()
        .collect();
    if targets.len() != ids.len() {
        return Err("not all selected entries exist".into());
    }

    let mut report = MergeReport::default();
    let target_id = targets[0].borrow().id;

    // snapshot the other entries' fields
    let others: Vec<(i64, Vec<(String, String)>)> = targets[1..]
        .iter()
        .map(|e| {
            let eb = e.borrow();
            (
                eb.id,
                eb.fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            )
        })
        .collect();

    // field names of the collection
    let field_names: Vec<String> = coll.field_names();

    for e in &targets[1..] {
        let id = e.borrow().id;
        let _ = id;
    }

    // fill empty fields in the target
    for (oid, fields) in &others {
        for (name, value) in fields {
            if !field_names.contains(name) {
                continue;
            }
            let cur = targets[0].borrow().field(name);
            if cur.is_empty() && !value.is_empty() {
                targets[0].borrow_mut().set_field(name, value, true);
                report.filled.push((name.clone(), *oid, target_id));
            } else if !cur.is_empty() && !value.is_empty() && cur != *value {
                report.conflicts.push((name.clone(), value.clone()));
            }
        }
    }
    // multi-value union for fields allowing multiple values
    for name in &field_names {
        let allows = coll
            .field_by_name(name)
            .map(|f| f.borrow().allows_multiple())
            .unwrap_or(false);
        if !allows {
            continue;
        }
        let mut union: Vec<String> = targets[0]
            .borrow()
            .field(name)
            .split(';')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        for (oid, fields) in &others {
            for (n, v) in fields {
                if n != name || v.is_empty() {
                    continue;
                }
                for part in v.split(';') {
                    let p = part.trim().to_string();
                    if !p.is_empty() && !union.contains(&p) {
                        union.push(p.clone());
                        report.filled.push((name.clone(), *oid, target_id));
                    }
                }
            }
        }
        if !union.is_empty() {
            targets[0].borrow_mut().set_field(name, &union.join("; "), true);
        }
    }

    // remove the merged-away entries
    for oid in ids[1..].iter() {
        coll.remove_entry(*oid);
        report.removed += 1;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::add_default_fields;
    use crate::data::entry::Entry;
    use crate::data::collection::{Collection, CollectionType};

    #[test]
    fn merge_fills_empty() {
        let mut coll = Collection::new(CollectionType::Book);
        add_default_fields(&mut coll);
        let id1 = coll.next_entry_id();
        let mut e1 = Entry::new(id1);
        e1.set_field("title", "A Book", false);
        e1.set_field("pub_year", "1990", false);
        let id2 = coll.next_entry_id();
        let mut e2 = Entry::new(id2);
        e2.set_field("title", "A Book", false);
        e2.set_field("publisher", "ACM", false);
        e2.set_field("keyword", "x", false);
        coll.add_entry(e1);
        coll.add_entry(e2);

        let r = merge_entries(&mut coll, &[id1, id2]).unwrap();
        assert_eq!(r.removed, 1);
        assert_eq!(coll.entry_count(), 1);
        let merged = coll.entries[0].borrow();
        // title from first, empty fields filled
        assert_eq!(merged.field("title"), "A Book");
        assert_eq!(merged.field("pub_year"), "1990");
        assert_eq!(merged.field("publisher"), "ACM");
    }

    #[test]
    fn merge_unions_multi() {
        let mut coll = Collection::new(CollectionType::Book);
        add_default_fields(&mut coll);
        let id1 = coll.next_entry_id();
        let mut e1 = Entry::new(id1);
        e1.set_field("title", "A Book", false);
        e1.set_field("author", "A. One", false);
        let id2 = coll.next_entry_id();
        let mut e2 = Entry::new(id2);
        e2.set_field("title", "A Book", false);
        e2.set_field("author", "B. Two", false);
        coll.add_entry(e1);
        coll.add_entry(e2);
        let r = merge_entries(&mut coll, &[id1, id2]).unwrap();
        assert_eq!(r.removed, 1);
        let merged = coll.entries[0].borrow();
        assert_eq!(merged.field("author"), "A. One; B. Two");
    }
}
