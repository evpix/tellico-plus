// SPDX-License-Identifier: GPL-2.0-or-later
//! Entry — port of src/entry.h/cpp. One book, one CD… a single item
//! in a collection, holding field values.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::field::Field;
use super::field_format;

pub type EntryId = i64;

/// One entry of a collection.
#[derive(Debug, Clone)]
pub struct Entry {
    /// unique id inside the collection, as in the XML.
    pub id: EntryId,
    /// field name -> raw (unformatted) value
    pub fields: HashMap<String, String>,
    /// date the entry was created (yyyy-MM-dd), if known
    pub cdate: Option<String>,
    /// date the entry was last modified
    pub mdate: Option<String>,
}

impl Entry {
    pub fn new(id: EntryId) -> Entry {
        Entry {
            id,
            fields: HashMap::new(),
            cdate: None,
            mdate: None,
        }
    }

    /// Raw value of a field.
    pub fn field(&self, name: &str) -> String {
        self.fields.get(name).cloned().unwrap_or_default()
    }

    /// Entry ids contained in a link field, in the order the links
    /// were added (port of C++ Entry::linkIds, commit 69ccad2).
    /// A link field value is a semicolon-separated list of entry ids.
    pub fn link_ids(&self, name: &str) -> Vec<EntryId> {
        let value = self.field(name);
        if value.is_empty() {
            return Vec::new();
        }
        value
            .split(';')
            .filter_map(|p| p.trim().parse::<EntryId>().ok())
            // id 0 is the editor's NEW-ENTRY sentinel, never a real
            // entry — a phantom "0" never enters a link list
            .filter(|id| *id > 0)
            .collect()
    }

    /// Set a link field to the given list of entry ids. An EMPTY
    /// list removes the field from the entry completely — no trace of
    /// a link list is left in the data (the fields map holds no key,
    /// the exported XML/CSV shows no attribute).
    pub fn set_link_ids(&mut self, name: &str, ids: &[EntryId]) {
        if ids.is_empty() {
            if self.fields.remove(name).is_some() {
                self.mdate = Some(today());
            }
            return;
        }
        let value = ids
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        self.set_field(name, &value, true);
    }

    /// Whether the entry carries ANY value for a field (even an
    /// empty-string one — used to erase link fields completely).
    pub fn has_field(&self, name: &str) -> bool {
        self.fields.contains_key(name)
    }

    /// Set a field value; updates mdate when asked (mirrors C++ setField).
    pub fn set_field(&mut self, name: &str, value: &str, update_mdate: bool) {
        self.fields.insert(name.to_string(), value.to_string());
        if update_mdate {
            self.mdate = Some(today());
        }
    }

    /// Formatted value of a field (like Entry::formattedField).
    pub fn formatted_field(&self, f: &Field) -> String {
        let raw = self.field(&f.name);
        if raw.is_empty() {
            return String::new();
        }
        if f.field_type == super::field::FieldType::Bool {
            return if raw == "true" { "true".into() } else { "false".into() };
        }
        // link fields hold entry ids; display them as ids (the GUI
        // resolves them to titles where the collection is available)
        if f.field_type == super::field::FieldType::Link {
            return raw.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("; ");
        }
        if f.allows_multiple() {
            let parts: Vec<String> = raw
                .split(';')
                .map(|s| field_format::format_value(s.trim(), f.format))
                .collect();
            return parts.join("; ");
        }
        field_format::format_value(&raw, f.format)
    }

    /// The title of the entry — formatted if the title field says so.
    pub fn title(&self, fields: &[Rc<RefCell<Field>>]) -> String {
        if let Some(f) = fields.iter().find(|f| f.borrow().name == "title") {
            return self.formatted_field(&f.borrow());
        }
        self.field("title")
    }
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
