// SPDX-License-Identifier: GPL-2.0-or-later
//! SRU fetcher — port of src/fetch/srufetcher.cpp: a Library of
//! Congress SRU 1.1 endpoint (searchRetrieve via GET, no key),
//! response as LOC's MARC-in-XML records. Only for book collections,
//! like the C++ loC SRU source.

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;

use super::{FetchKey, FetchRequest, FetchResult};

const ENDPOINT: &str = "https://z3950.loc.gov:7090/voyager";

/// Search the LoC catalog via SRU.
pub fn search(
    request: &FetchRequest,
    coll_type: CollectionType,
) -> Result<Vec<FetchResult>, String> {
    if coll_type != CollectionType::Book && coll_type != CollectionType::Bibtex {
        return Err("LoC SRU search only works for book collections.".into());
    }
    let (index, value) = match request.key {
        // C++ maps title/author/isbn to the LOC query indexes
        FetchKey::Title => ("bath", request.value.clone()),
        FetchKey::Person => ("dc.author", request.value.clone()),
        FetchKey::ISBN => ("bath.ISBN", request.value.clone()),
        FetchKey::Keyword => ("dc.title", request.value.clone()),
        _ => ("bath", request.value.clone()),
    };
    let query = format!("{} all \"{}\"", index, value.replace('\"', ""));
    let url = format!(
        "{}?version=1.1&operation=searchRetrieve&query={}&maximumRecords=25&recordSchema=mods",
        ENDPOINT,
        urlencode(&query)
    );
    let xml = super::http_get(&url)?;
    // MODS records: <mods><titleInfo><title>…</title>…
    let mut results = Vec::new();
    for record in xml.split("<mods ").skip(1) {
        let mut entry = Entry::new(0);
        let title = tag_text(record, "title");
        if title.is_empty() {
            continue;
        }
        entry.set_field("title", &title, false);
        let authors = tag_texts(record, "namePart");
        let role_author: Vec<String> = record
            .split("<personal") // personal name blocks
            .skip(1)
            .map(|chunk| tag_text(chunk, "namePart"))
            .filter(|s| !s.is_empty())
            .collect();
        let picked = if !role_author.is_empty() {
            role_author
        } else {
            authors
        };
        if !picked.is_empty() {
            // family, given -> keep as-is joined with ;
            entry.set_field("author", &picked.join("; "), false);
        }
        let isbn = tag_text(record, "identifier") // first identifier
            ;
        if isbn.starts_with("978") || isbn.starts_with("9") || isbn.replace('-', "").len() >= 10 {
            if isbn.replace('-', "").chars().all(|c| c.is_ascii_digit()) {
                entry.set_field("isbn", &isbn, false);
            }
        }
        let publisher = tag_text(record, "publisher");
        if !publisher.is_empty() {
            entry.set_field("publisher", &publisher, false);
        }
        let year = tag_text(record, "dateIssued");
        if year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()) {
            entry.set_field("pub_year", &year, false);
        }
        let lang = tag_text(record, "languageTerm");
        if !lang.is_empty() {
            entry.set_field("language", &lang, false);
        }
        results.push(FetchResult {
            source: "LoC SRU".into(),
            title,
            entry,
        });
    }
    Ok(results)
}

/// The char after a tag-name match must end the name (space, '>', '/'),
/// so <title> does not match <titleInfo>.
fn is_tag_boundary(after: &str) -> bool {
    match after.chars().next() {
        Some(' ') | Some('>') | Some('/') | Some('\n') | Some('\t') => true,
        _ => false,
    }
}

/// The first text of a tag, tolerating attributes on the open tag:
/// <title>text</title> or <identifier type="isbn">text</identifier>.
fn tag_text(xml: &str, tag: &str) -> String {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        let after_open = &rest[i + open.len()..];
        if !is_tag_boundary(after_open) {
            // a longer tag name (e.g. <titleInfo> for <title>); skip it
            rest = &rest[i + 1..];
            continue;
        }
        let tag_end = match after_open.find('>') {
            Some(e) => e + 1,
            None => return String::new(),
        };
        let body = &after_open[tag_end..];
        if let Some(e) = body.find(&close) {
            let t = body[..e].trim().to_string();
            // skip empty or self-closed/attribute-only matches
            if !t.is_empty() {
                return t;
            }
        }
        rest = body;
    }
    String::new()
}

/// All texts of a tag (attributes tolerated on the open tag).
fn tag_texts(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        let after_open = &rest[i + open.len()..];
        if !is_tag_boundary(after_open) {
            rest = &rest[i + 1..];
            continue;
        }
        let tag_end = match after_open.find('>') {
            Some(e) => e + 1,
            None => break,
        };
        let body = &after_open[tag_end..];
        match body.find(&close) {
            Some(e) => {
                let t = body[..e].trim().to_string();
                if !t.is_empty() {
                    out.push(t);
                }
                rest = &body[e + close.len()..];
            }
            None => break,
        }
    }
    out
}

/// A book collection ready for SRU results.
pub fn create_collection() -> Collection {
    let mut c = Collection::new(CollectionType::Book);
    crate::collections::add_default_fields(&mut c);
    c
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODS: &str = r#"<mods version="3.4"><titleInfo><title>A Study of History</title></titleInfo><name type="personal"><namePart>Toynbee, Arnold J.</namePart><role><roleTerm>creator</roleTerm></role></name><typeOfResource>text</typeOfResource><originInfo><place><placeTerm>Oxford</placeTerm></place><publisher>Prentice Hall</publisher><dateIssued>1961</dateIssued></originInfo><language><languageTerm>eng</languageTerm></language><identifier type="isbn">9780333036541</identifier></mods>"#;

    #[test]
    fn mods_mapping() {
        let mut e = Entry::new(0);
        e.set_field("title", &tag_text(MODS, "title"), false);
        let personal = MODS
            .split("<personal")
            .skip(1)
            .map(|c| tag_text(c, "namePart"))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        // fallback path: namePart texts
        let parts = tag_texts(MODS, "namePart");
        let picked: Vec<String> = if personal.is_empty() {
            parts
        } else {
            personal
        };
        e.set_field("author", &picked.join("; "), false);
        e.set_field("publisher", &tag_text(MODS, "publisher"), false);
        e.set_field("pub_year", &tag_text(MODS, "dateIssued"), false);
        e.set_field("language", &tag_text(MODS, "languageTerm"), false);
        let isbn = tag_text(MODS, "identifier");
        if isbn.replace('-', "").chars().all(|c| c.is_ascii_digit()) {
            e.set_field("isbn", &isbn, false);
        }
        assert_eq!(e.field("title"), "A Study of History");
        assert_eq!(e.field("author"), "Toynbee, Arnold J.");
        assert_eq!(e.field("publisher"), "Prentice Hall");
        assert_eq!(e.field("pub_year"), "1961");
        assert_eq!(e.field("language"), "eng");
        assert_eq!(e.field("isbn"), "9780333036541");
    }

    #[test]
    fn only_books() {
        let req = FetchRequest::new(FetchKey::Title, "x".into());
        assert!(search(&req, CollectionType::Video).is_err());
    }

    #[test]
    fn tag_tools() {
        assert_eq!(tag_text("<a><b> X </b><b>Y</b></a>", "b"), "X");
        assert_eq!(tag_texts("<a><b>1</b><b>2</b></a>", "b"), vec!["1", "2"]);
        assert_eq!(tag_text("<a></a>", "b"), "");
    }
}
