// SPDX-License-Identifier: GPL-2.0-or-later
//! OpenLibrary fetcher — port of src/fetch/openlibraryfetcher.cpp.
//! Uses the openlibrary.org/query.json API; populates the same fields
//! (title, binding, publisher, isbn, authors…) as the C++ version.

use serde_json::Value;

use crate::data::collection::{Collection, CollectionType};
use crate::data::entry::Entry;
use crate::data::field::Field;
use crate::data::field_format;
use crate::data::image::Image;
use crate::utils::json_utils::obj_path;
use crate::utils::isbn;

use super::{FetchKey, FetchRequest, FetchResult};

const QUERY_URL: &str = "https://openlibrary.org/query.json";

/// Search OpenLibrary. The C++ code splits ISBN/LCCN values and adds a
/// capitalized title variant; we do the same here.
pub fn search(request: &FetchRequest, coll_type: CollectionType) -> Result<Vec<FetchResult>, String> {
    let mut terms: Vec<String> = Vec::new();
    match request.key {
        FetchKey::ISBN | FetchKey::LCCN => {
            terms = field_format::split_multiple(&request.value);
        }
        FetchKey::Title => {
            terms.push(request.value.clone());
            let cap = crate::utils::json_utils::capitalize(&request.value);
            if cap != request.value {
                terms.push(cap);
            }
        }
        _ => terms.push(request.value.clone()),
    }
    let mut all = Vec::new();
    for term in terms {
        let results = do_search(&term, request, coll_type)?;
        all.extend(results);
    }
    Ok(all)
}

fn do_search(
    term: &str,
    request: &FetchRequest,
    coll_type: CollectionType,
) -> Result<Vec<FetchResult>, String> {
    // build the query
    let mut query: Vec<(String, String)> = vec![("type".into(), "/type/edition".into())];
    match request.key {
        FetchKey::Title => query.push(("title".into(), term.into())),
        FetchKey::Person => {
            // the C++ version resolves author keys first
            let author = get_author_key(term)?;
            if author.is_empty() {
                return Ok(Vec::new());
            }
            query.push(("authors".into(), format!("/authors/{}", author)));
        }
        FetchKey::ISBN => {
            let clean = isbn::clean_value(term);
            if clean.len() > 10 {
                query.push(("isbn_13".into(), clean));
            } else {
                query.push(("isbn_10".into(), clean));
            }
        }
        FetchKey::LCCN => query.push(("lccn".into(), term.into())),
        FetchKey::Raw => {
            // raw query string: "key=value&…"
            for pair in term.split('&') {
                let mut it = pair.splitn(2, '=');
                if let (Some(k), Some(v)) = (it.next(), it.next()) {
                    query.push((k.to_string(), v.to_string()));
                }
            }
        }
        _ => {
            return Ok(Vec::new());
        }
    }
    query.push(("*".into(), String::new()));

    let url = format!(
        "{}?{}",
        QUERY_URL,
        query
            .iter()
            .map(|(k, v)| format!("{}={}", k, urlencode(v)))
            .collect::<Vec<_>>()
            .join("&")
    );
    let body = super::http_get(&url)?;
    let json: Value = serde_json::from_str(&body)
        .map_err(|e| format!("invalid JSON from OpenLibrary: {}", e))?;
    let array = match json.as_array() {
        Some(a) => a.clone(),
        None => return Ok(Vec::new()),
    };

    let mut results = Vec::new();
    for obj in array {
        // for comic collections only accept comic physical formats
        if coll_type == CollectionType::ComicBook {
            let binding = obj_path(&obj, &["physical_format"]).to_lowercase();
            if !binding.is_empty() && binding != "comic" {
                continue;
            }
        }
        let mut entry = Entry::new(0);
        populate(&mut entry, &obj, coll_type);
        let title = entry.field("title");
        results.push(FetchResult {
            source: "OpenLibrary".into(),
            entry,
            title,
        });
    }
    Ok(results)
}

/// Resolve an author name to an OpenLibrary author key.
fn get_author_key(name: &str) -> Result<String, String> {
    let url = format!(
        "https://openlibrary.org/search/authors.json?q={}",
        urlencode(name)
    );
    let body = super::http_get(&url)?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid JSON: {}", e))?;
    Ok(obj_path(&json, &["docs", "0", "key"]).trim_start_matches("/authors/").to_string())
}

/// populate() — map the JSON edition object onto the entry fields,
/// like OpenLibraryFetcher::populate.
fn populate(entry: &mut Entry, obj: &Value, coll_type: CollectionType) {
    let year_rx = |s: &str| -> String {
        // first 4-digit run in the date
        let mut out = String::new();
        let mut digits = String::new();
        for c in s.chars() {
            if c.is_ascii_digit() {
                digits.push(c);
                if digits.len() == 4 {
                    out = digits.clone();
                }
                if digits.len() > 4 {
                    digits.remove(0);
                }
            } else {
                digits.clear();
            }
        }
        out
    };

    entry.set_field("title", &obj_path(obj, &["title"]), false);
    entry.set_field("subtitle", &obj_path(obj, &["subtitle"]), false);

    // binding normalized like the C++ code
    let binding_raw = obj_path(obj, &["physical_format"]);
    let bl = binding_raw.to_lowercase();
    let binding = if bl == "hardcover" {
        "Hardback"
    } else if bl == "ebook" {
        "E-Book"
    } else if bl.contains("paperback") {
        "Paperback"
    } else {
        binding_raw.as_str()
    };
    if !binding.is_empty() {
        entry.set_field("binding", binding, false);
    }

    let py = year_rx(&obj_path(obj, &["publish_date"]));
    if !py.is_empty() {
        entry.set_field("pub_year", &py, false);
    }
    let cy = year_rx(&obj_path(obj, &["copyright_date"]));
    if !cy.is_empty() {
        entry.set_field("cr_year", &cy, false);
    }

    let mut isbn_v = obj_path(obj, &["isbn_10"]);
    if isbn_v.is_empty() {
        isbn_v = obj_path(obj, &["isbn_13"]);
    }
    if !isbn_v.is_empty() {
        entry.set_field("isbn", &isbn_v, false);
    }
    entry.set_field("lccn", &obj_path(obj, &["lccn"]), false);
    entry.set_field("genre", &obj_path(obj, &["genres"]), false);
    entry.set_field("keyword", &obj_path(obj, &["subjects"]), false);
    entry.set_field("edition", &obj_path(obj, &["edition_name"]), false);
    entry.set_field("publisher", &obj_path(obj, &["publishers"]), false);
    entry.set_field("series", &obj_path(obj, &["series"]), false);
    entry.set_field("pages", &obj_path(obj, &["number_of_pages"]), false);

    let mut desc = obj_path(obj, &["description", "value"]);
    if desc.is_empty() {
        desc = obj_path(obj, &["description"]);
    }
    if !desc.is_empty() {
        entry.set_field("plot", &desc.replace('\n', "<br/>"), false);
    }
    let mut notes = obj_path(obj, &["notes", "value"]);
    if notes.is_empty() {
        notes = obj_path(obj, &["notes"]);
    }
    if !notes.is_empty() {
        entry.set_field("comments", &notes.replace('\n', "<br/>"), false);
    }

    // authors: [{key: "/authors/OL…"}] — keys only in the query API,
    // fetch names on demand
    if let Some(authors) = obj.get("authors").and_then(|a| a.as_array()) {
        let mut names: Vec<String> = Vec::new();
        for a in authors {
            let key = obj_path(a, &["key"]);
            if key.is_empty() {
                continue;
            }
            // try to get the name from the search result first
            let name = obj_path(a, &["name"]);
            if !name.is_empty() {
                names.push(name);
            } else if let Ok(n) = get_author_name(&key) {
                names.push(n);
            }
        }
        if !names.is_empty() {
            let author_field = if coll_type == CollectionType::ComicBook {
                "writer"
            } else {
                "author"
            };
            entry.set_field(author_field, &names.join("; "), false);
        }
    }
}

/// Fetch the display name of an author key.
fn get_author_name(key: &str) -> Result<String, String> {
    let url = format!("https://openlibrary.org{}.json", key);
    let body = super::http_get(&url)?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid JSON: {}", e))?;
    Ok(obj_path(&json, &["name"]))
}

/// Cover image URL for an OpenLibrary result (like fetchEntryHook).
pub fn cover_image(entry: &Entry) -> Option<Image> {
    let isbn_v = isbn::clean_value(&entry.field("isbn"));
    if isbn_v.is_empty() {
        return None;
    }
    let url = format!(
        "https://covers.openlibrary.org/b/isbn/{}-M.jpg?default=false",
        isbn_v
    );
    let data = super::http_get_bytes(&url).ok()?;
    if data.is_empty() {
        return None;
    }
    let format = if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if data.starts_with(&[0xFF, 0xD8]) {
        "jpeg"
    } else {
        return None;
    };
    let (w, h) = image::load_from_memory(&data)
        .ok()
        .map(|im| (im.width() as i64, im.height() as i64))
        .unwrap_or((0, 0));
    Some(Image {
        id: format!("ol-{}", isbn_v),
        format: format.to_string(),
        width: w,
        height: h,
        data,
    })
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

/// Make a book collection to hold the fetched entries (like
/// createCollection in the C++).
pub fn create_collection(coll_type: CollectionType) -> Collection {
    let mut c = Collection::new(coll_type);
    crate::collections::add_default_fields(&mut c);
    // OpenLibrary adds an openlibrary link field
    if c.field_by_name("openlibrary").is_none() {
        let mut f = Field::new("openlibrary", "OpenLibrary Link");
        f.category = "General".into();
        f.set_property("bibtex", "");
        c.add_field(f);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urlencoding() {
        assert_eq!(urlencode("A B+C"), "A%20B%2BC");
    }

    #[test]
    fn year_extraction() {
        // simulate year_rx logic through populate's closure indirectly:
        // 1974-02 in "February 1974" yields "1974"
        let s = "February 1974";
        let y: String = {
            let mut out = String::new();
            let mut digits = String::new();
            for c in s.chars() {
                if c.is_ascii_digit() {
                    digits.push(c);
                    if digits.len() == 4 {
                        out = digits.clone();
                    }
                    if digits.len() > 4 {
                        digits.remove(0);
                    }
                } else {
                    digits.clear();
                }
            }
            out
        };
        assert_eq!(y, "1974");
    }
}
