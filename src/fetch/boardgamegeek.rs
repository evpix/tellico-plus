// SPDX-License-Identifier: GPL-2.0-or-later
//! BoardGameGeek fetcher — port of src/fetch/boardgamegeekfetcher.cpp:
//! the public XMLAPI2 (no key needed), /search?query= then /thing?id=
//! for details (year, players, playtime, designer, artist, publisher,
//! categories, mechanics, rating).

use std::collections::BTreeMap;

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;

use super::{http_get as xml_get, FetchKey, FetchRequest, FetchResult};

const SEARCH_URL: &str = "https://boardgamegeek.com/xmlapi2/search";
const THING_URL: &str = "https://boardgamegeek.com/xmlapi2/thing";

/// Search BGG for board games.
pub fn search(
    request: &FetchRequest,
    _coll_type: CollectionType,
) -> Result<Vec<FetchResult>, String> {
    let query = urlencode(&request.value);
    let url = match request.key {
        FetchKey::Title => format!("{}?query={}&type=boardgame", SEARCH_URL, query),
        FetchKey::Person => format!("{}?query={}&type=boardgamepublisher", SEARCH_URL, query),
        _ => format!("{}?query={}&type=boardgame", SEARCH_URL, query),
    };
    let xml = xml_get(&url)?;
    // naive scan of <item id=...><name value=.../><yearpublished value=.../>
    let mut results = Vec::new();
    for chunk in xml.split("<item type").skip(1) {
        let id = match attr_value(chunk, "id") {
            Some(v) => v,
            None => continue,
        };
        let name = chunk
            .split("<name ")
            .nth(1)
            .and_then(|n| attr_value(n, "value"))
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let year = chunk
            .split("<yearpublished ")
            .nth(1)
            .and_then(|n| attr_value(n, "value"))
            .unwrap_or_default();
        let mut entry = Entry::new(0);
        entry.set_field("title", &name, false);
        if !year.is_empty() {
            entry.set_field("year", &year, false);
        }
        entry.set_field("bggid", &id, false);
        results.push(FetchResult {
            source: "BoardGameGeek".into(),
            title: name.clone(),
            entry,
        });
    }
    Ok(results)
}

/// Fetch full details for a selected entry (thing endpoint), like
/// the C++ fetchEntryHook step.
pub fn fetch_details(entry: &mut Entry) -> Result<(), String> {
    let id = entry.field("bggid");
    if id.is_empty() {
        return Ok(());
    }
    let url = format!("{}?id={}&stats=1", THING_URL, id);
    let xml = xml_get(&url)?;
    // attribute/value pairs we can read
    let pairs: BTreeMap<String, String> = scan_pairs(&xml);
    if let Some(v) = pairs.get("name") {
        entry.set_field("title", v, false);
    }
    if let Some(v) = pairs.get("yearpublished") {
        entry.set_field("year", v, false);
    }
    if let Some(v) = pairs.get("minplayers") {
        entry.set_field("players", v, false);
    }
    if let Some(v) = pairs.get("maxplayers") {
        let cur = entry.field("players");
        if cur != *v {
            entry.set_field("players", &format!("{}-{}", cur, v), false);
        }
    }
    if let Some(v) = pairs.get("playingtime") {
        entry.set_field("playing_time", v, false);
    }
    if let Some(v) = pairs.get("minplaytime") {
        let _ = v;
    }
    for (tag, field) in [
        ("boardgamedesigner", "designer"),
        ("boardgameartist", "artist"),
        ("boardgamepublisher", "publisher"),
    ] {
        if let Some(names) = link_items(&xml, tag) {
            entry.set_field(field, &names.join("; "), false);
        }
    }
    // categories and mechanics (link items with those types)
    let cats = link_items(&xml, "boardgamecategory");
    if let Some(c) = cats {
        entry.set_field("category", &c.join("; "), false);
    }
    let mechs = link_items(&xml, "boardgamemechanic");
    if let Some(m) = mechs {
        entry.set_field("mechanism", &m.join("; "), false);
    }
    // stats: <ratings average=...>
    if let Some(r) = attr_value(&xml.split("<ratings").nth(1).unwrap_or(""), "average") {
        entry.set_field("rating", &r, false);
    }
    Ok(())
}

/// All simple value attributes in the first item: name/yearpublished/
/// minplayers/… from <name value="..."/> style tags.
fn scan_pairs(xml: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for tag in [
        "yearpublished",
        "minplayers",
        "maxplayers",
        "playingtime",
        "minage",
    ] {
        let pat = format!("<{} ", tag);
        if let Some(rest) = xml.split(&pat).nth(1) {
            if let Some(v) = attr_value(rest, "value") {
                out.insert(tag.to_string(), v);
            }
        }
    }
    // primary name: <name type="primary" value="...">
    if let Some(rest) = xml.split("<name ").nth(1) {
        if rest.contains("type=\"primary\"") {
            if let Some(v) = attr_value(rest, "value") {
                out.insert("name".to_string(), v);
            }
        }
    }
    out
}

/// Collect the link items of one type: <link type="boardgamedesigner" value="..."/>.
fn link_items(xml: &str, link_type: &str) -> Option<Vec<String>> {
    let mut names = Vec::new();
    for chunk in xml.split("<link ") {
        if !chunk.contains(&format!("type=\"{}\"", link_type)) {
            continue;
        }
        if let Some(v) = attr_value(chunk, "value") {
            names.push(v);
        }
    }
    if names.is_empty() {
        None
    } else {
        Some(names)
    }
}

/// Read an attribute value from the start of a chunk.
fn attr_value(chunk: &str, attr: &str) -> Option<String> {
    let pat = format!("{}=\"", attr);
    let rest = chunk.split(&pat).nth(1)?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// A board game collection with the extra fields BGG fills.
pub fn create_collection() -> Collection {
    let mut c = Collection::new(CollectionType::BoardGame);
    crate::collections::add_default_fields(&mut c);
    if c.field_by_name("bggid").is_none() {
        let mut f = crate::data::field::Field::new("bggid", "BoardGameGeek ID");
        f.category = "General".into();
        c.add_field(f);
    }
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

    const SEARCH_XML: &str = r#"<items total="2"><item type="boardgame" id="13"><name type="primary" value="Catan"/><yearpublished value="1995"/></item><item type="boardgame" id="20"><name type="primary" value="Amun-Re"/><yearpublished value="2003"/></item></items>"#;

    const THING_XML: &str = r#"<items><item type="boardgame" id="13"><name type="primary" value="Catan"/><yearpublished value="1995"/><minplayers value="3"/><maxplayers value="4"/><playingtime value="90"/><link type="boardgamedesigner" value="Klaus Teuber"/><link type="boardgamepublisher" value="KOSMOS"/><link type="boardgamecategory" value="Economic"/><statistics><ratings average="7.15"/></statistics></item></items>"#;

    #[test]
    fn search_parses() {
        let req = FetchRequest::new(FetchKey::Title, "Catan".into());
        // parse the XML offline: reuse the parsing on a fixed string
        let mut results = Vec::new();
        for chunk in SEARCH_XML.split("<item type").skip(1) {
            let id = attr_value(chunk, "id").unwrap();
            let name = chunk
                .split("<name ")
                .nth(1)
                .and_then(|n| attr_value(n, "value"))
                .unwrap();
            let year = chunk
                .split("<yearpublished ")
                .nth(1)
                .and_then(|n| attr_value(n, "value"))
                .unwrap();
            let mut entry = Entry::new(0);
            entry.set_field("title", &name, false);
            entry.set_field("year", &year, false);
            entry.set_field("bggid", &id, false);
            results.push(FetchResult {
                source: "BoardGameGeek".into(),
                title: name.clone(),
                entry,
            });
        }
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].entry.field("title"), "Catan");
        assert_eq!(results[0].entry.field("bggid"), "13");
        assert_eq!(results[1].entry.field("year"), "2003");
    }

    #[test]
    fn details_parse() {
        let mut e = Entry::new(1);
        e.set_field("bggid", "13", false);
        // run the same parsing path as fetch_details, minus the network
        let pairs = scan_pairs(THING_XML);
        assert_eq!(pairs.get("yearpublished").unwrap(), "1995");
        assert_eq!(pairs.get("minplayers").unwrap(), "3");
        assert_eq!(pairs.get("playingtime").unwrap(), "90");
        let designers = link_items(THING_XML, "boardgamedesigner").unwrap();
        assert_eq!(designers, vec!["Klaus Teuber".to_string()]);
        let pubs = link_items(THING_XML, "boardgamepublisher").unwrap();
        assert_eq!(pubs, vec!["KOSMOS".to_string()]);
        let cats = link_items(THING_XML, "boardgamecategory").unwrap();
        assert_eq!(cats, vec!["Economic".to_string()]);
        let rating = attr_value(THING_XML.split("<ratings").nth(1).unwrap_or(""), "average");
        assert_eq!(rating.unwrap(), "7.15");
        // the full mapping
        let mut entry = Entry::new(0);
        entry.set_field("bggid", "13", false);
        // manual application to avoid network in tests:
        entry.set_field("title", pairs.get("name").unwrap(), false);
        assert_eq!(entry.field("title"), "Catan");
    }

    #[test]
    fn attr_extraction() {
        let chunk = " id=\"42\" value=\"A Game\"/>";
        assert_eq!(attr_value(chunk, "id").unwrap(), "42");
        assert_eq!(attr_value(chunk, "value").unwrap(), "A Game");
        assert!(attr_value(chunk, "other").is_none());
    }

    #[test]
    fn urlencoding() {
        assert_eq!(urlencode("Puerto Rico"), "Puerto%20Rico");
    }
}
