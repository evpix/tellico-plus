// SPDX-License-Identifier: GPL-2.0-or-later
//! Derived field values — port of src/derivedvalue.cpp.
//! A derived field's value is computed from a template like
//! "%{year} %{author}", substituting other field values of the same
//! entry. Special key "@id" is the entry id; a key may carry a value
//! index ("%{author:-2}") and, for table fields, the first column is
//! used.

use crate::data::collection::Collection;
use crate::data::entry::Entry;
use crate::data::field::{FieldType};

/// Compute derived values for all derived fields of the collection
/// (called after an entry is saved; like EntryEditDialog →
/// modifyentries + derivedvalue).
pub fn update_derived_values(coll: &mut Collection, entry_id: i64) {
    let templates: Vec<(String, String)> = coll
        .fields
        .iter()
        .filter(|f| f.borrow().is_derived())
        .map(|f| {
            let fb = f.borrow();
            (fb.name.clone(), fb.property("template").cloned().unwrap_or_default())
        })
        .collect();
    if templates.is_empty() {
        return;
    }
    let entry = match coll.entries.iter().find(|e| e.borrow().id == entry_id) {
        Some(e) => e.clone(),
        None => return,
    };
    for (name, template) in templates {
        let value = derive_value(coll, &entry, &template);
        entry.borrow_mut().set_field(&name, &value, false);
    }
}

/// Evaluate a template against an entry (DerivedValue::value).
pub fn derive_value(coll: &Collection, entry: &std::rc::Rc<std::cell::RefCell<Entry>>, template: &str) -> String {
    let mut result = String::with_capacity(64);
    let mut rest = template;
    while let Some(pct) = rest.find('%') {
        // copy everything before the marker
        result.push_str(&rest[..pct]);
        let after = &rest[pct + 1..];
        if after.starts_with('{') {
            if let Some(end) = after.find('}') {
                let key = &after[1..end];
                result.push_str(&template_key_value(coll, entry, key));
                rest = &after[end + 1..];
                continue;
            }
        }
        // a lone % is copied as-is
        result.push('%');
        rest = &rest[pct + 1..];
    }
    result.push_str(rest);
    // simplify whitespace, like QString::simplified
    result.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Field names referenced by a template (DerivedValue::templateFields).
#[allow(dead_code)]
pub fn template_fields(template: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(pct) = rest.find("%{") {
        let after = &rest[pct + 2..];
        if let Some(end) = after.find('}') {
            let key = &after[..end];
            // strip an optional ":index/words" part
            let field = key.split(':').next().unwrap_or(key);
            if !field.is_empty() {
                out.push(field.to_string());
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    out
}

#[allow(dead_code)]
/// Whether a template recursively references its own field
/// (DerivedValue::isRecursive).
pub fn is_recursive(coll: &Collection, template: &str, own_name: &str) -> bool {
    let mut seen: Vec<String> = vec![own_name.to_string()];
    let mut to_check = template_fields(template);
    while let Some(name) = to_check.pop() {
        let f = coll.field_by_name(&name).or_else(|| coll.fields.iter().find(|f| f.borrow().title == name).cloned());
        let f = match f {
            Some(f) => f,
            None => continue,
        };
        let fname = f.borrow().name.clone();
        if seen.contains(&fname) {
            return true; // recursion
        }
        seen.push(fname);
        if f.borrow().is_derived() {
            if let Some(t) = f.borrow().property("template").cloned() {
                to_check.extend(template_fields(&t));
            }
        }
    }
    false
}

fn template_key_value(coll: &Collection, entry: &std::rc::Rc<std::cell::RefCell<Entry>>, key: &str) -> String {
    // @id is the entry id
    if key == "@id" {
        return entry.borrow().id.to_string();
    }
    // "field", "field:2", "field:-1/words", "field:/words"
    let (field_part, spec) = match key.find(':') {
        Some(i) => (&key[..i], &key[i + 1..]),
        None => (key, ""),
    };
    let field = coll.field_by_name(field_part).or_else(|| coll.fields.iter().find(|f| f.borrow().title == field_part).cloned());
    let field = match field {
        Some(f) => f,
        None => {
            if field_part == "id" {
                return entry.borrow().id.to_string();
            }
            return format!("%{{{}}}", key);
        }
    };
    let fb = field.borrow().clone();
    let raw = entry.borrow().field(&fb.name);
    // optional index part before a '/'
    let (idx_part, _words) = match spec.find('/') {
        Some(i) => (&spec[..i], &spec[i + 1..]),
        None => (spec, ""),
    };
    let pos: i64 = idx_part.parse().unwrap_or(0);
    if pos == 0 {
        return raw;
    }
    // split the value into parts
    let values: Vec<String> = if fb.field_type == FieldType::Table || fb.field_type == FieldType::Table2 {
        // for tables, only the first column
        raw.split('\u{2028}')
            .filter_map(|row| row.split("::").next().map(|s| s.trim().to_string()))
            .collect()
    } else {
        raw.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    };
    let mut idx = pos;
    if idx < 0 {
        idx += values.len() as i64;
        if idx < 0 {
            idx = 0;
        }
    } else if idx > 0 {
        idx -= 1; // a position of 1 is index 0
    }
    values
        .get(idx as usize)
        .cloned()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::collection::CollectionType;
    use crate::data::field::{Field, FieldType};
    use crate::data::field_format::SPLIT_STR;

    #[test]
    fn template_substitution() {
        let mut coll = crate::data::collection::Collection::new(CollectionType::Base);
        coll.add_field(Field::new("title", "Title"));
        coll.add_field(Field::new("year", "Year"));
        let e = std::rc::Rc::new(std::cell::RefCell::new(Entry::new(7)));
        e.borrow_mut().set_field("title", "My Book", false);
        e.borrow_mut().set_field("year", "2001", false);
        coll.add_entry(Entry::new(7));
        let out = derive_value(&coll, &e, "%{year}: %{title} by #%{@id}");
        assert_eq!(out, "2001: My Book by #7");
        // unknown keys survive as-is
        let out2 = derive_value(&coll, &e, "%{nope}");
        assert_eq!(out2, "%{nope}");
    }

    #[test]
    fn value_indexing() {
        let mut coll = crate::data::collection::Collection::new(CollectionType::Base);
        let mut f = Field::new("authors", "Authors");
        f.flags = crate::data::field::ALLOW_MULTIPLE;
        f.field_type = FieldType::Line;
        coll.add_field(f);
        let e = std::rc::Rc::new(std::cell::RefCell::new(Entry::new(1)));
        e.borrow_mut()
            .set_field("authors", &format!("Alpha{}Beta{}Gamma", SPLIT_STR, SPLIT_STR), false);
        // 1st, 2nd and last value
        assert_eq!(template_key_value(&coll, &e, "authors:1"), "Alpha");
        assert_eq!(template_key_value(&coll, &e, "authors:2"), "Beta");
        assert_eq!(template_key_value(&coll, &e, "authors:-1"), "Gamma");
    }

    #[test]
    fn template_fields_extraction() {
        let t = "%{year} — %{author:-1} and %{publisher}";
        assert_eq!(template_fields(t), vec!["year", "author", "publisher"]);
    }

    #[test]
    fn update_derived_on_save() {
        let mut coll = crate::data::collection::Collection::new(CollectionType::Base);
        coll.add_field(Field::new("title", "Title"));
        coll.add_field(Field::new("year", "Year"));
        let mut dv = Field::new("citekey", "Cite Key");
        dv.field_type = FieldType::Line;
        dv.flags = crate::data::field::DERIVED;
        dv.set_property("template", "%{title} %{year}");
        coll.add_field(dv);
        let e = Entry::new(1);
        let ec = std::rc::Rc::new(std::cell::RefCell::new(e));
        ec.borrow_mut().set_field("title", "Book", false);
        ec.borrow_mut().set_field("year", "1999", false);
        coll.entries.push(ec.clone());
        update_derived_values(&mut coll, 1);
        assert_eq!(ec.borrow().field("citekey"), "Book 1999");
    }
}
