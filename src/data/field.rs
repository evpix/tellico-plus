// SPDX-License-Identifier: GPL-2.0-or-later
//! Field definition — port of src/field.h / field.cpp
//! A field describes one attribute of an entry (title, author, year…).

use std::collections::HashMap;

/// Field types, values match the C++ enum and the XML DTD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldType {
    Undef,
    Line,       // 1
    Para,       // 2
    Choice,     // 3
    Bool,       // 4
    ReadOnly,   // 5 deprecated
    Number,     // 6
    Url,        // 7
    Table,      // 8
    Table2,     // 9 deprecated (use prop "columns")
    Image,      // 10
    Dependent,  // 11 deprecated (use flag Derived)
    Date,       // 12
    Rating,     // 14
    Link,       // 100
}

impl FieldType {
    pub fn from_int(v: i64) -> FieldType {
        match v {
            1 => FieldType::Line,
            2 => FieldType::Para,
            3 => FieldType::Choice,
            4 => FieldType::Bool,
            5 => FieldType::ReadOnly,
            6 => FieldType::Number,
            7 => FieldType::Url,
            8 => FieldType::Table,
            9 => FieldType::Table2,
            10 => FieldType::Image,
            11 => FieldType::Dependent,
            12 => FieldType::Date,
            14 => FieldType::Rating,
            100 => FieldType::Link,
            _ => FieldType::Undef,
        }
    }
    pub fn to_int(self) -> i64 {
        match self {
            FieldType::Undef => 0,
            FieldType::Line => 1,
            FieldType::Para => 2,
            FieldType::Choice => 3,
            FieldType::Bool => 4,
            FieldType::ReadOnly => 5,
            FieldType::Number => 6,
            FieldType::Url => 7,
            FieldType::Table => 8,
            FieldType::Table2 => 9,
            FieldType::Image => 10,
            FieldType::Dependent => 11,
            FieldType::Date => 12,
            FieldType::Rating => 14,
            FieldType::Link => 100,
        }
    }
}

/// Bit flags, matching C++ FieldFlag.
pub const ALLOW_MULTIPLE: u64 = 1 << 0;
pub const ALLOW_GROUPED: u64 = 1 << 1;
pub const ALLOW_COMPLETION: u64 = 1 << 2;
#[allow(dead_code)]
pub const NO_DELETE: u64 = 1 << 3;
pub const NO_EDIT: u64 = 1 << 4;
pub const DERIVED: u64 = 1 << 5;

/// Value formatting (capitalization rules), matching C++ FormatFlag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldFormatType {
    Plain, // 0
    Title, // 1
    Name,  // 2
    Date,  // 3
    None,  // 4
}

impl FieldFormatType {
    pub fn from_int(v: i64) -> FieldFormatType {
        match v {
            1 => FieldFormatType::Title,
            2 => FieldFormatType::Name,
            3 => FieldFormatType::Date,
            4 => FieldFormatType::None,
            _ => FieldFormatType::Plain,
        }
    }
    pub fn to_int(self) -> i64 {
        match self {
            FieldFormatType::Plain => 0,
            FieldFormatType::Title => 1,
            FieldFormatType::Name => 2,
            FieldFormatType::Date => 3,
            FieldFormatType::None => 4,
        }
    }
}

/// A single field of a collection.
#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub title: String,
    pub category: String,
    pub field_type: FieldType,
    pub flags: u64,
    pub format: FieldFormatType,
    /// Allowed values for Choice/Rating fields, semicolon-separated in XML.
    pub allowed: Vec<String>,
    pub description: String,
    pub default_value: String,
    pub properties: HashMap<String, String>,
}

impl Field {
    pub fn new(name: &str, title: &str) -> Field {
        Field {
            name: name.to_string(),
            title: title.to_string(),
            category: "General".to_string(),
            field_type: FieldType::Line,
            flags: 0,
            format: FieldFormatType::Title,
            allowed: Vec::new(),
            description: String::new(),
            default_value: String::new(),
            properties: HashMap::new(),
        }
    }

    pub fn new_typed(name: &str, title: &str, ft: FieldType) -> Field {
        let mut f = Field::new(name, title);
        f.field_type = ft;
        if ft == FieldType::Choice || ft == FieldType::Rating {
            f.format = FieldFormatType::None;
        }
        f
    }

    pub fn allows_completion(&self) -> bool {
        self.flags & ALLOW_COMPLETION != 0
    }

    pub fn allows_multiple(&self) -> bool {
        self.flags & ALLOW_MULTIPLE != 0
    }
    pub fn allows_grouped(&self) -> bool {
        self.flags & ALLOW_GROUPED != 0
    }
    pub fn is_derived(&self) -> bool {
        self.flags & DERIVED != 0
    }

    pub fn property(&self, key: &str) -> Option<&String> {
        self.properties.get(key)
    }
    pub fn set_property(&mut self, key: &str, value: &str) {
        self.properties.insert(key.to_string(), value.to_string());
    }
}
