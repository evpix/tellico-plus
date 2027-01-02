// SPDX-License-Identifier: GPL-2.0-or-later
//! Bibtex importer — a hand-written parser replacing the C++ btparse
//! dependency (src/translators/bibteximporter.cpp). Parses
//! @entry{key, field = value, …}, @string{name = value},
//! @preamble{…} and concatenations with '#'.

use std::collections::HashMap;

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::data::field::{Field, FieldFormatType};
use crate::collections::add_default_fields;
use crate::utils::bibtex;

/// A parsed bibtex value: a list of parts, each either literal text or
/// a macro reference (BTAST_MACRO in btparse terms).
#[derive(Debug, Clone)]
pub enum ValuePart {
    Literal(String),
    Macro(String),
}

#[derive(Debug, Default)]
pub struct BibtexFile {
    /// (type, key, fields in order, entry text) — text kept for fidelity
    pub entries: Vec<BibtexEntry>,
    pub macros: Vec<(String, String)>,
    pub preamble: String,
}

#[derive(Debug, Default, Clone)]
pub struct BibtexEntry {
    pub entry_type: String,
    pub key: String,
    /// field name -> raw value parts
    pub fields: Vec<(String, Vec<ValuePart>)>,
}

/// Parse a whole .bib text into a BibtexFile.
pub fn parse(text: &str) -> BibtexFile {
    let mut out = BibtexFile::default();
    // normalize line endings
    let text = text.replace("\r\n", "\n");
    let bytes: Vec<char> = text.chars().collect();
    let n = bytes.len();
    let mut i = 0usize;

    // resolve macros at the end, so forward references work
    let mut entry_texts: Vec<BibtexEntry> = Vec::new();

    while i < n {
        // find the next '@'
        match bytes[i..].iter().position(|&c| c == '@') {
            None => break,
            Some(rel) => i += rel,
        }
        if i >= n {
            break;
        }
        // type name up to '{' or '('
        let start = i + 1;
        let mut j = start;
        while j < n && bytes[j] != '{' && bytes[j] != '(' && !bytes[j].is_whitespace() {
            j += 1;
        }
        let entry_type: String = bytes[start..j].iter().collect();
        if j >= n || (bytes[j] != '{' && bytes[j] != '(') {
            i = j;
            continue;
        }
        let open = bytes[j];
        let close = if open == '{' { '}' } else { ')' };
        // find the matching close brace, respecting nested braces
        let mut depth = 1;
        let mut k = j + 1;
        let mut in_quotes = false;
        while k < n {
            let c = bytes[k];
            if c == '"' && bytes.get(k.wrapping_sub(1)) != Some(&'\\') {
                in_quotes = !in_quotes;
            }
            if !in_quotes {
                if c == open && open == '{' {
                    depth += 1;
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                } else if open == '{' && c == '(' {
                    // ignore
                }
            }
            k += 1;
        }
        if k >= n {
            break; // unbalanced; bail out of the rest
        }
        let body: String = bytes[j + 1..k].iter().collect();
        i = k + 1;

        match entry_type.to_lowercase().as_str() {
            "comment" => continue, // @comment is ignored
            "string" | "macro" => {
                // name = value
                if let Some(eq) = body.find('=') {
                    let name = body[..eq].trim().to_string();
                    let value = parse_value(body[eq + 1..].trim(), &HashMap::new());
                    let literal = join_parts(&value, &HashMap::new());
                    out.macros.push((name, literal));
                }
            }
            "preamble" => {
                let value = parse_value(body.trim(), &HashMap::new());
                out.preamble = join_parts(&value, &HashMap::new());
            }
            _ => {
                // an entry: key then , fields
                let mut be = BibtexEntry::default();
                be.entry_type = entry_type.to_lowercase();
                let mut rest = body.as_str();
                if let Some(comma) = rest.find(',') {
                    be.key = rest[..comma].trim().to_string();
                    rest = &rest[comma + 1..];
                } else {
                    be.key = rest.trim().to_string();
                    rest = "";
                }
                // fields
                while !rest.trim().is_empty() {
                    let rest_trim = rest.trim_start();
                    // field name = value
                    let eq = match rest_trim.find('=') {
                        Some(e) => e,
                        None => break,
                    };
                    let name = rest_trim[..eq].trim().to_string();
                    let after = rest_trim[eq + 1..].trim_start();
                    // value: quoted, braced, number or macro, maybe with #
                    let (value_parts, consumed) = parse_value_scoped(after);
                    be.fields.push((name, value_parts));
                    // skip trailing comma
                    let mut tail = &after[consumed..];
                    tail = tail.trim_start();
                    if tail.starts_with(',') {
                        tail = &tail[1..];
                    }
                    rest = tail;
                }
                entry_texts.push(be);
            }
        }
    }
    out.entries = entry_texts;
    out
}

/// Parse a complete value expression (no trailing context).
fn parse_value(text: &str, macros: &HashMap<String, String>) -> Vec<ValuePart> {
    let (parts, _) = parse_value_scoped(text);
    // resolve macros for immediate use (string definitions)
    parts
        .into_iter()
        .map(|p| match p {
            ValuePart::Macro(m) => match macros.get(&m.to_lowercase()) {
                Some(v) => ValuePart::Literal(v.clone()),
                None => ValuePart::Macro(m),
            },
            l => l,
        })
        .collect()
}

/// Parse a value expression, returning (parts, chars consumed).
/// Handles: {braced}, "quoted", numbers, macros, and #-concatenation.
/// Stops at the end of the value (a ',' or a closing '}' of the entry).
fn parse_value_scoped(text: &str) -> (Vec<ValuePart>, usize) {
    let mut parts: Vec<ValuePart> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let n = chars.len();
    while i < n {
        // skip whitespace
        while i < n && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= n {
            break;
        }
        match chars[i] {
            // end of the field list or of the entry body
            ',' | '}' => break,
            '{' => {
                // find matching }
                let mut depth = 1;
                let mut j = i + 1;
                while j < n && depth > 0 {
                    if chars[j] == '{' {
                        depth += 1;
                    } else if chars[j] == '}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    j += 1;
                }
                let literal: String = chars[i + 1..j.min(n)].iter().collect();
                parts.push(ValuePart::Literal(literal));
                i = (j + 1).min(n);
            }
            '"' => {
                let mut j = i + 1;
                let mut literal = String::new();
                while j < n && chars[j] != '"' {
                    if chars[j] == '\\' && j + 1 < n {
                        literal.push(chars[j]);
                        j += 1;
                    }
                    literal.push(chars[j]);
                    j += 1;
                }
                parts.push(ValuePart::Literal(literal));
                i = (j + 1).min(n);
            }
            '#' => {
                i += 1;
            }
            _ => {
                // number or macro name
                let mut j = i;
                while j < n
                    && (chars[j].is_alphanumeric() || chars[j] == '-' || chars[j] == '_'
                        || chars[j] == ':' || chars[j] == '.')
                {
                    j += 1;
                }
                if j == i {
                    // an unrecognized character: skip it to make progress
                    i += 1;
                    continue;
                }
                let token: String = chars[i..j].iter().collect();
                if token.chars().all(|c| c.is_ascii_digit()) {
                    parts.push(ValuePart::Literal(token));
                } else {
                    parts.push(ValuePart::Macro(token));
                }
                i = j;
            }
        }
    }
    // W57-3: the caller slices the &str by BYTES — `i` counts chars,
    // and a non-ASCII value before the next field panicked ("byte
    // index N is not a char boundary")
    let consumed_bytes: usize = chars[..i].iter().map(|c| c.len_utf8()).sum();
    (parts, consumed_bytes)
}

/// Join value parts into one string, resolving macros (like the btparse
/// walk in BibtexImporter).
pub fn join_parts(parts: &[ValuePart], macros: &HashMap<String, String>) -> String {
    let mut s = String::new();
    let mut end_macro = false;
    for p in parts {
        match p {
            ValuePart::Literal(l) => {
                s.push_str(&bibtex::import_text(l));
                // simplified(): collapse whitespace
                end_macro = false;
            }
            ValuePart::Macro(m) => {
                match macros.get(&m.to_lowercase()) {
                    Some(v) => s.push_str(v),
                    None => s.push_str(m),
                }
                end_macro = true;
            }
        }
    }
    if end_macro && !s.is_empty() && !parts.is_empty() {
        // the C++ code leaves a trailing '#' for macro ends; we skip it
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Build a Bibtex collection from parsed entries — port of
/// BibtexImporter::readCollection field mapping.
pub fn to_collection(file: &BibtexFile) -> Collection {
    let mut coll = Collection::new(CollectionType::Bibtex);
    add_default_fields(&mut coll);
    // make sure there are fields for everything we import
    let macros: HashMap<String, String> = file
        .macros
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .collect();

    for be in &file.entries {
        let id = coll.next_entry_id();
        let mut e = Entry::new(id);
        // entry type and key are special
        let type_field = coll
            .field_by_name("entry-type")
            .map(|f| f.borrow().name.clone())
            .unwrap_or_default();
        if !type_field.is_empty() {
            e.set_field(&type_field, &be.entry_type, false);
        }
        let key_field = coll
            .field_by_name("bibtex-key")
            .map(|f| f.borrow().name.clone())
            .unwrap_or_default();
        if !key_field.is_empty() && !be.key.is_empty() {
            e.set_field(&key_field, &be.key, false);
        }
        for (name, parts) in &be.fields {
            let mut value = join_parts(parts, &macros);
            // author and editor use "and" as the separator
            if name == "author" || name == "editor" {
                value = value
                    .split(" and ")
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("; ");
            }
            // map the bibtex field name to the Tellico field with that
            // bibtex property, or create a line field on the fly
            let fname = coll
                .fields
                .iter()
                .find(|f| {
                    let fb = f.borrow();
                    fb.property("bibtex").map(|s| s.as_str()) == Some(name.as_str())
                })
                .map(|f| f.borrow().name.clone());
            match fname {
                Some(f) => e.set_field(&f, &value, false),
                None => {
                    // unknown bibtex field: keep it as its own field
                    if coll.field_by_name(name).is_none() {
                        let mut nf = Field::new(name, name);
                        nf.category = "General".into();
                        nf.format = FieldFormatType::Plain;
                        nf.set_property("bibtex", name);
                        coll.add_field(nf);
                    }
                    e.set_field(name, &value, false);
                }
            }
        }
        coll.add_entry(e);
    }
    coll
}

/// Read a .bib file into a Collection.
#[allow(dead_code)]
pub fn import_bibtex(text: &str) -> Collection {
    to_collection(&parse(text))
}

/// Read .bib text and return (collection, macros, preamble) for the
/// document (macros/preamble are stored on the collection itself).
pub fn import_full(text: &str) -> (Collection, Vec<(String, String)>, String) {
    let f = parse(text);
    let coll = to_collection(&f);
    (coll, f.macros, f.preamble)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
@comment{Generated by Tellico}

@preamble{ "\newcommand{\noopsort}[1]{} " }

@string{acm = "Association of Computing Machinery"}

@book{Gettys90,
  author = {Jim Gettys and Phil Karlton and Scott McGregor},
  title = "{X Window System}",
  publisher = acm,
  year = "1990",
  isbn = "1-55558-088-2"
}

@article{Small73,
  author = "Small, D.",
  title = "An Experimental System for Animation of Freehand Drawings",
  journal = "SIGGRAPH",
  volume = "8",
  pages = "264-272",
  month = "January",
  year = 1973
}
"#;

    #[test]
    fn parse_entries() {
        let f = parse(SAMPLE);
        assert_eq!(f.entries.len(), 2);
        assert_eq!(f.entries[0].entry_type, "book");
        assert_eq!(f.entries[0].key, "Gettys90");
        assert_eq!(f.macros.len(), 1);
        assert_eq!(f.macros[0].0, "acm");
        assert_eq!(f.preamble.len() > 0, true);

        // field of first entry: author
        let author = f.entries[0]
            .fields
            .iter()
            .find(|(n, _)| n == "author")
            .map(|(_, v)| v.clone())
            .unwrap();
        let macros: HashMap<String, String> =
            f.macros.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect();
        let joined = join_parts(&author, &macros);
        assert!(joined.contains("Jim Gettys"));
    }

    #[test]
    fn import_collection() {
        let coll = import_bibtex(SAMPLE);
        assert_eq!(coll.coll_type, CollectionType::Bibtex);
        assert_eq!(coll.entry_count(), 2);
        let e = coll.entries[0].borrow();
        // author "and" -> "; "
        assert_eq!(e.field("author"), "Jim Gettys; Phil Karlton; Scott McGregor");
        // publisher resolved from the macro
        assert_eq!(e.field("publisher"), "Association of Computing Machinery");
        assert_eq!(e.field("year"), "1990");
        assert_eq!(e.field("bibtex-key"), "Gettys90");
        // entry-type via property
        let et = coll
            .field_by_name("entry-type")
            .map(|f| f.borrow().name.clone())
            .unwrap();
        assert_eq!(e.field(&et), "book");
    }

    #[test]
    fn braces_and_quotes() {
        let f = parse(r#"@book{K1, title = {A {Braced} Title}, note = "Quoted \"note\""}"#);
        assert_eq!(f.entries.len(), 1);
        // nested braces are preserved (only all-caps {X} protection is stripped)
        let title = join_parts(&f.entries[0].fields[0].1, &HashMap::new());
        assert_eq!(title, "A {Braced} Title");
        let note = join_parts(&f.entries[0].fields[1].1, &HashMap::new());
        assert!(note.contains("Quoted"));
    }

    /// W57-3: non-ASCII values must not panic the parser.
    #[test]
    fn non_ascii_values_parse() {
        let text = "@book{k,\n  title = {Братья Карамазовы},\n  year = {1866}\n}";
        let coll = import_bibtex(text);
        assert_eq!(coll.entries.len(), 1);
        let e = coll.entries[0].borrow();
        assert!(e.field("title").contains("Карамазовы"), "{:?}", e.field("title"));
        assert!(e.field("year").contains("1866"), "{:?}", e.field("year"));
    }
}
