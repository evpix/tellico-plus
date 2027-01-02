// SPDX-License-Identifier: GPL-2.0-or-later
//! Collection — port of src/collection.h/cpp. A set of fields plus
//! the entries themselves.

use std::cell::RefCell;
use std::rc::Rc;

use super::entry::{Entry, EntryId};
use super::field::Field;
use super::field_format;
use super::filter::Filter;
use super::loan::Borrower;

pub type CollId = i64;

/// Collection types, matching the XML `collection@type` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionType {
    Base,
    Book,
    Video,
    Album,
    Bibtex,
    ComicBook,
    Wine,
    Coin,
    Stamp,
    Card,
    Game,
    File,
    BoardGame,
    /// anything user-defined, serialized as 101+
    Custom(i64),
}

impl CollectionType {
    pub fn from_int(v: i64) -> CollectionType {
        match v {
            1 => CollectionType::Base,
            2 => CollectionType::Book,
            3 => CollectionType::Video,
            4 => CollectionType::Album,
            5 => CollectionType::Bibtex,
            6 => CollectionType::ComicBook,
            7 => CollectionType::Wine,
            8 => CollectionType::Coin,
            9 => CollectionType::Stamp,
            10 => CollectionType::Card,
            11 => CollectionType::Game,
            12 => CollectionType::File,
            13 => CollectionType::BoardGame,
            n if n >= 101 => CollectionType::Custom(n),
            _ => CollectionType::Base,
        }
    }
    pub fn to_int(self) -> i64 {
        match self {
            CollectionType::Base => 1,
            CollectionType::Book => 2,
            CollectionType::Video => 3,
            CollectionType::Album => 4,
            CollectionType::Bibtex => 5,
            CollectionType::ComicBook => 6,
            CollectionType::Wine => 7,
            CollectionType::Coin => 8,
            CollectionType::Stamp => 9,
            CollectionType::Card => 10,
            CollectionType::Game => 11,
            CollectionType::File => 12,
            CollectionType::BoardGame => 13,
            CollectionType::Custom(n) => n,
        }
    }
    /// W57-5: the type name in the current UI language.
    pub fn title_i18n(self) -> String {
        crate::i18n::te(self.title())
    }

    pub fn title(self) -> &'static str {
        match self {
            CollectionType::Base => "Collection",
            CollectionType::Book => "Books",
            CollectionType::Video => "Videos",
            CollectionType::Album => "Albums",
            CollectionType::Bibtex => "Bibliography",
            CollectionType::ComicBook => "Comic Books",
            CollectionType::Wine => "Wines",
            CollectionType::Coin => "Coins",
            CollectionType::Stamp => "Stamps",
            CollectionType::Card => "Cards",
            CollectionType::Game => "Games",
            CollectionType::File => "Files",
            CollectionType::BoardGame => "Board Games",
            CollectionType::Custom(_) => "Custom Collection",
        }
    }
}

/// A collection: fields, entries, borrowers, filters.
#[derive(Debug)]
pub struct Collection {
    pub id: CollId,
    pub coll_type: CollectionType,
    pub title: String,
    /// what field to call the "title" of an entry, usually "title"
    pub entry_title: String,
    /// fields in order
    pub fields: Vec<Rc<RefCell<Field>>>,
    /// next entry id
    pub next_id: EntryId,
    pub entries: Vec<Rc<RefCell<Entry>>>,
    pub bibtex_preamble: String,
    pub macros: Vec<(String, String)>,
    pub borrowers: Vec<Borrower>,
    pub filters: Vec<Filter>,
}

impl Collection {
    pub fn new(coll_type: CollectionType) -> Collection {
        Collection {
            id: 1,
            coll_type,
            title: coll_type.title().to_string(),
            entry_title: "title".to_string(),
            fields: Vec::new(),
            next_id: 1,
            entries: Vec::new(),
            bibtex_preamble: String::new(),
            macros: Vec::new(),
            borrowers: Vec::new(),
            filters: Vec::new(),
        }
    }

    /// Add a field, returns index. In the C++ version `addField` also
    /// appends to field order; here order is the Vec order.
    pub fn add_field(&mut self, f: Field) {
        self.fields.push(Rc::new(RefCell::new(f)));
        // the auto-managed date fields stay at the very END of the
        // field list — a new field must not land after them
        self.pin_system_fields_to_end();
    }

    /// Keep the auto-managed date fields (cdate/mdate) at the very
    /// END of the field list — after every add, remove or move of
    /// collection fields — always in the same cdate-then-mdate
    /// order. They are hidden from the «Поля коллекции» editor but
    /// remain real fields: the entry VIEW shows them («Создано» /
    /// «Изменено») as the bottom-most rows, the entry editor does
    /// not show them at all.
    pub fn pin_system_fields_to_end(&mut self) {
        let mut cdate = None;
        let mut mdate = None;
        let mut rest: Vec<Rc<RefCell<Field>>> = Vec::with_capacity(self.fields.len());
        for f in self.fields.drain(..) {
            let name = f.borrow().name.clone();
            match name.as_str() {
                "cdate" => cdate = Some(f),
                "mdate" => mdate = Some(f),
                _ => rest.push(f),
            }
        }
        if let Some(f) = cdate {
            rest.push(f);
        }
        if let Some(f) = mdate {
            rest.push(f);
        }
        self.fields = rest;
    }

    /// Find a field by name.
    pub fn field_by_name(&self, name: &str) -> Option<Rc<RefCell<Field>>> {
        self.fields.iter().find(|f| f.borrow().name == name).cloned()
    }

    /// All field names in order.
    pub fn field_names(&self) -> Vec<String> {
        self.fields.iter().map(|f| f.borrow().name.clone()).collect()
    }

    /// Create an entry with the next available id.
    pub fn next_entry_id(&mut self) -> EntryId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Highest entry id seen (when loading a file).
    pub fn note_id(&mut self, id: EntryId) {
        if id >= self.next_id {
            self.next_id = id + 1;
        }
    }

    /// Add an entry (takes ownership).
    pub fn add_entry(&mut self, e: Entry) -> Rc<RefCell<Entry>> {
        let rc = Rc::new(RefCell::new(e));
        self.entries.push(rc.clone());
        rc
    }

    pub fn remove_entry(&mut self, id: EntryId) -> Option<Rc<RefCell<Entry>>> {
        let pos = self.entries.iter().position(|e| e.borrow().id == id)?;
        Some(self.entries.remove(pos))
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// Add a choice value to the allowed list if missing (like Collection::addAllowedValue).
    pub fn add_allowed_value(&mut self, field_name: &str, value: &str) {
        if let Some(f) = self.field_by_name(field_name) {
            let mut fb = f.borrow_mut();
            if !fb.allowed.iter().any(|a| a == value) {
                fb.allowed.push(value.to_string());
            }
        }
    }

    /// A copy with the same fields/filters/borrowers but empty entries —
    /// used by importers that build entries into a fresh list.
    pub fn clone_shallow(&self) -> Collection {
        let mut c = Collection::new(self.coll_type);
        c.title = self.title.clone();
        c.entry_title = self.entry_title.clone();
        // W57-3: DEEP copy — the shared Rc<Field>s made an imported
        // collection change whenever a field of its source was edited
        c.fields = self
            .fields
            .iter()
            .map(|f| Rc::new(RefCell::new(f.borrow().clone())))
            .collect();
        c.next_id = 1;
        c.bibtex_preamble = self.bibtex_preamble.clone();
        c.macros = self.macros.clone();
        c.borrowers = self.borrowers.clone();
        c.filters = self.filters.clone();
        c
    }

    /// Group entries by the values of a field, like Collection::groupByField.
    /// Returns sorted group names and entries per group.
    pub fn group_by_field(&self, field_name: &str) -> Vec<(String, Vec<Rc<RefCell<Entry>>>)> {
        let mut groups: Vec<(String, Vec<Rc<RefCell<Entry>>>)> = Vec::new();
        // W57-3: the groups are indexed by name — the linear scan
        // cost entries × groups on EVERY frame (the group panel is
        // redrawn continuously)
        let mut index: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        let empty_marker = "(empty)";
        for e in &self.entries {
            let values: Vec<String> = {
                let eb = e.borrow();
                if let Some(f) = self.field_by_name(field_name) {
                    let fb = f.borrow();
                    let raw = eb.field(&fb.name);
                    if raw.is_empty() {
                        vec![empty_marker.to_string()]
                    } else if fb.allows_multiple() {
                        field_format::split_multiple(&raw)
                    } else {
                        vec![raw]
                    }
                } else {
                    vec![empty_marker.to_string()]
                }
            };
            for v in values {
                match index.get(&v) {
                    Some(&i) => groups[i].1.push(e.clone()),
                    None => {
                        index.insert(v.clone(), groups.len());
                        groups.push((v, vec![e.clone()]));
                    }
                }
            }
        }
        groups.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(c: &Collection) -> Vec<String> {
        c.fields.iter().map(|f| f.borrow().name.clone()).collect()
    }

    /// The auto-managed cdate/mdate stay at the very END of the field
    /// list — after adding a field (add_field re-pins), after any
    /// manual reorder, and always in the same cdate-then-mdate order.
    #[test]
    fn system_fields_pinned_to_end() {
        let mut c = Collection::new(CollectionType::Book);
        crate::collections::add_default_fields(&mut c);
        // the defaults end with cdate, mdate
        let n = names(&c);
        assert_eq!(n[n.len() - 2], "cdate");
        assert_eq!(n[n.len() - 1], "mdate");

        // a NEW field never lands after them (add_field re-pins)
        let mut extra = Field::new("myfield", "My Field");
        extra.field_type = crate::data::field::FieldType::Line;
        c.add_field(extra);
        let n = names(&c);
        assert_eq!(n[n.len() - 3], "myfield", "the new field sits before them");
        assert_eq!(n[n.len() - 2], "cdate");
        assert_eq!(n[n.len() - 1], "mdate");

        // a manually broken order (fields moved in an older file) is
        // repaired by the pin: cdate first, mdate last, both at the end
        let cdate = c.fields.remove(c.fields.len() - 2);
        c.fields.insert(1, cdate);
        let mdate = c.fields.pop().unwrap();
        c.fields.insert(0, mdate);
        assert_eq!(names(&c)[0], "mdate");
        c.pin_system_fields_to_end();
        let n = names(&c);
        assert_eq!(n[n.len() - 2], "cdate");
        assert_eq!(n[n.len() - 1], "mdate");
        // everything else keeps its relative order
        assert!(!n[..n.len() - 2].contains(&"cdate".to_string()));
        assert!(!n[..n.len() - 2].contains(&"mdate".to_string()));
    }
}
